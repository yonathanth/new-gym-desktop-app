//! SMS to prospects (potential_customer): people who asked about joining but have not.
//!
//! - By hand: from the SMS page (a filtered list) or the Prospects page (selected
//!   rows). Prospects who already joined are never texted from here.
//! - Automatic, switched on in Settings → SMS, for prospects still waiting to join:
//!   a welcome soon after they sign up, and a follow-up for each number of days after
//!   signing up the gym picked (e.g. 1, 3, 7). Each step reaches a prospect at most once
//!   and only while it is fresh (up to `GRACE_DAYS` late, if the app was closed), so
//!   switching it on does not text old prospects. A prospect gets at most one automatic
//!   message a day, and none once they join, are marked not interested, or share a phone
//!   number with a member.
//!
//! Every message is recorded in `sms_message` with `potential_customer_id` set; the
//! automatic ones carry a campaign id naming their step, which is how a step is known
//! to be done.

use crate::repository::RepositoryContext;
use crate::service::sms::{format_template, load_api_key, normalize_phone, send_and_record, BatchResult, SmsError};
use chrono::{Local, Timelike, Utc};
use serde::{Deserialize, Serialize};
use sqlx::{QueryBuilder, Row, SqlitePool};
use std::collections::HashMap;

pub const DEFAULT_WELCOME_TEMPLATE: &str =
    "Hi {name}, thank you for your interest in {gym}! We'd love to see you. Visit us anytime to get started.";
pub const DEFAULT_FOLLOWUP_TEMPLATE: &str =
    "Hi {name}, you asked about joining {gym} {days} days ago. We're ready when you are! Come in and start your journey.";
/// The message offered for a hand-sent SMS before staff change it.
pub const DEFAULT_MANUAL_TEMPLATE: &str = "Hi {name}, this is {gym}. ";

/// Automatic sending happens only between these local hours, so nobody is texted at
/// night; a prospect who signs up later is welcomed the next morning.
const SEND_FROM_HOUR: u32 = 9;
const SEND_UNTIL_HOUR: u32 = 20;
/// A step still goes out this many days after it fell due (the app was closed).
pub const GRACE_DAYS: i64 = 2;
/// Failed automatic attempts allowed per prospect per day before waiting for tomorrow.
const MAX_FAILED_PER_DAY: i64 = 3;
/// Campaign ids of automatic messages.
const TAG_PREFIX: &str = "prospect-auto-";
/// Pause between messages, to stay under the provider's rate limit.
const PAUSE: std::time::Duration = std::time::Duration::from_millis(150);

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProspectSmsConfig {
    pub welcome_enabled: bool,
    pub welcome_template: Option<String>,
    pub followup_enabled: bool,
    pub followup_days: Vec<i64>,
    pub followup_template: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProspectCandidate {
    pub id: i64,
    pub full_name: String,
    pub phone_number: String,
    pub service_name: Option<String>,
    pub status: String,
    /// Whole days (local time) since they were added.
    pub days: i64,
    /// When they were last sent an SMS that did not fail (ISO, UTC).
    pub last_sms_at: Option<String>,
    /// SMS sent to them that did not fail.
    pub sms_count: i64,
}

/// Who to list for a hand-sent SMS.
#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProspectAudience {
    /// "pending" (the default), "ignored" or "all"; joined prospects are never listed.
    pub status: Option<String>,
    pub service_id: Option<i64>,
    /// Added at least / at most this many days ago.
    pub min_days: Option<i64>,
    pub max_days: Option<i64>,
    /// Leave out anyone texted within this many days.
    pub not_texted_days: Option<i64>,
}

fn parse_days(json: Option<&str>) -> Vec<i64> {
    clean_days(json.and_then(|s| serde_json::from_str::<Vec<i64>>(s).ok()).unwrap_or_default())
}

fn clean_days(days: Vec<i64>) -> Vec<i64> {
    let mut d: Vec<i64> = days.into_iter().filter(|d| *d > 0).collect();
    d.sort_unstable();
    d.dedup();
    d
}

fn blank_to_none(t: Option<String>) -> Option<String> {
    t.and_then(|s| (!s.trim().is_empty()).then(|| s.trim().to_string()))
}

pub async fn get_config(pool: &SqlitePool) -> Result<ProspectSmsConfig, SmsError> {
    crate::repository::settings::get_or_init(pool).await?;
    let row = sqlx::query(
        "SELECT sms_prospect_welcome_enabled, sms_prospect_welcome_template,
                sms_prospect_followup_enabled, sms_prospect_followup_days, sms_prospect_followup_template
           FROM system_settings LIMIT 1",
    )
    .fetch_one(pool)
    .await?;
    Ok(ProspectSmsConfig {
        welcome_enabled: row.get::<i64, _>(0) != 0,
        welcome_template: row.get(1),
        followup_enabled: row.get::<i64, _>(2) != 0,
        followup_days: parse_days(row.get::<Option<String>, _>(3).as_deref()),
        followup_template: row.get(4),
    })
}

pub async fn update_config(pool: &SqlitePool, input: ProspectSmsConfig) -> Result<(), SmsError> {
    let days = clean_days(input.followup_days);
    if input.followup_enabled && days.is_empty() {
        return Err(SmsError::Config("Prospect follow-ups: enter at least one number of days".into()));
    }
    crate::repository::settings::get_or_init(pool).await?;
    sqlx::query(
        "UPDATE system_settings SET
            sms_prospect_welcome_enabled = ?, sms_prospect_welcome_template = ?,
            sms_prospect_followup_enabled = ?, sms_prospect_followup_days = ?,
            sms_prospect_followup_template = ?, updated_at = CURRENT_TIMESTAMP
          WHERE id = (SELECT id FROM system_settings LIMIT 1)",
    )
    .bind(input.welcome_enabled as i64)
    .bind(blank_to_none(input.welcome_template))
    .bind(input.followup_enabled as i64)
    .bind(serde_json::to_string(&days).unwrap_or_else(|_| "[]".into()))
    .bind(blank_to_none(input.followup_template))
    .execute(pool)
    .await?;
    Ok(())
}

/// Columns of a `ProspectCandidate`, from `potential_customer pc LEFT JOIN service s`.
const CANDIDATE_COLUMNS: &str = "SELECT pc.id, pc.full_name, pc.phone_number, s.name, pc.status,
        CAST(julianday(date('now', 'localtime')) - julianday(date(pc.registered_at, 'localtime')) AS INTEGER),
        (SELECT strftime('%Y-%m-%dT%H:%M:%SZ', MAX(m.created_at)) FROM sms_message m
          WHERE m.potential_customer_id = pc.id AND m.status <> 'failed'),
        (SELECT COUNT(*) FROM sms_message m WHERE m.potential_customer_id = pc.id AND m.status <> 'failed')
   FROM potential_customer pc LEFT JOIN service s ON s.id = pc.service_id
  WHERE pc.status <> 'converted' AND TRIM(COALESCE(pc.phone_number, '')) <> ''";

fn to_candidate(r: &sqlx::sqlite::SqliteRow) -> ProspectCandidate {
    ProspectCandidate {
        id: r.get(0),
        full_name: r.get(1),
        phone_number: r.get(2),
        service_name: r.get(3),
        status: r.get(4),
        days: r.get::<Option<i64>, _>(5).unwrap_or(0).max(0),
        last_sms_at: r.get(6),
        sms_count: r.get(7),
    }
}

/// Prospects who could be texted by hand, newest first.
pub async fn candidates(pool: &SqlitePool, a: &ProspectAudience) -> Result<Vec<ProspectCandidate>, SmsError> {
    if let (Some(min), Some(max)) = (a.min_days, a.max_days) {
        if max < min {
            return Err(SmsError::Config("The range of days ends before it starts".into()));
        }
    }
    let mut qb = QueryBuilder::new(CANDIDATE_COLUMNS);
    match a.status.as_deref().unwrap_or("pending") {
        "all" => {}
        "ignored" => {
            qb.push(" AND pc.status = 'ignored'");
        }
        _ => {
            qb.push(" AND pc.status = 'pending'");
        }
    }
    if let Some(sid) = a.service_id {
        qb.push(" AND pc.service_id = ").push_bind(sid);
    }
    qb.push(" ORDER BY pc.registered_at DESC");
    let rows = qb.build().fetch_all(pool).await?;
    let cutoff = a.not_texted_days.filter(|d| *d > 0).map(|d| Utc::now() - chrono::Duration::days(d));
    Ok(rows
        .iter()
        .map(to_candidate)
        .filter(|c| a.min_days.map_or(true, |min| c.days >= min))
        .filter(|c| a.max_days.map_or(true, |max| c.days <= max))
        .filter(|c| match (cutoff, c.last_sms_at.as_deref()) {
            (Some(cut), Some(last)) => chrono::DateTime::parse_from_rfc3339(last)
                .map(|t| t.with_timezone(&Utc) < cut)
                .unwrap_or(true),
            _ => true,
        })
        .collect())
}

/// The given prospects, if they have not joined.
async fn by_ids(pool: &SqlitePool, ids: &[i64]) -> Result<Vec<ProspectCandidate>, SmsError> {
    if ids.is_empty() {
        return Ok(Vec::new());
    }
    let mut qb = QueryBuilder::new(CANDIDATE_COLUMNS);
    qb.push(" AND pc.id IN (");
    let mut sep = qb.separated(", ");
    for id in ids {
        sep.push_bind(*id);
    }
    qb.push(") ORDER BY pc.registered_at DESC");
    Ok(qb.build().fetch_all(pool).await?.iter().map(to_candidate).collect())
}

/// How many SMS each prospect was sent (not failed), and when the last went out.
pub async fn contact_stats(pool: &SqlitePool, ids: &[i64]) -> Result<HashMap<i64, (i64, Option<String>)>, sqlx::Error> {
    if ids.is_empty() {
        return Ok(HashMap::new());
    }
    let mut qb = QueryBuilder::new(
        "SELECT potential_customer_id, COUNT(*), strftime('%Y-%m-%dT%H:%M:%SZ', MAX(created_at))
           FROM sms_message WHERE status <> 'failed' AND potential_customer_id IN (",
    );
    let mut sep = qb.separated(", ");
    for id in ids {
        sep.push_bind(*id);
    }
    qb.push(") GROUP BY potential_customer_id");
    let rows = qb.build().fetch_all(pool).await?;
    Ok(rows.iter().map(|r| (r.get::<i64, _>(0), (r.get::<i64, _>(1), r.get(2)))).collect())
}

async fn gym_name(pool: &SqlitePool) -> Option<String> {
    sqlx::query_scalar::<_, Option<String>>("SELECT gym_name FROM system_settings LIMIT 1")
        .fetch_optional(pool)
        .await
        .ok()
        .flatten()
        .flatten()
}

/// A prospect's message. Placeholders: {name}, {days}, {service}, {gym}.
pub fn render(template: Option<&str>, default: &str, c: &ProspectCandidate, gym: Option<&str>) -> String {
    let days = c.days.to_string();
    format_template(
        template,
        default,
        &[
            ("name", c.full_name.trim()),
            ("days", &days),
            ("service", c.service_name.as_deref().unwrap_or("a membership")),
            ("gym", gym.filter(|g| !g.trim().is_empty()).unwrap_or("our gym")),
        ],
    )
}

/// Sends `template` by hand to the chosen prospects, each with their own details filled
/// in. Prospects who joined meanwhile are skipped.
pub async fn send_manual(repo: &RepositoryContext, ids: &[i64], template: &str) -> Result<BatchResult, SmsError> {
    if template.trim().is_empty() {
        return Err(SmsError::Config("The message is empty".into()));
    }
    let api_key = load_api_key(repo).await?;
    let list = by_ids(&repo.pool, ids).await?;
    let gym = gym_name(&repo.pool).await;
    let batch = format!("prospect-{}", Utc::now().format("%Y%m%d%H%M%S"));
    let mut result = BatchResult { sent: 0, failed: 0, first_error: None };
    for (i, c) in list.iter().enumerate() {
        if i > 0 {
            tokio::time::sleep(PAUSE).await;
        }
        let msg = render(Some(template), DEFAULT_MANUAL_TEMPLATE, c, gym.as_deref());
        match send_and_record(repo, &api_key, &c.phone_number, &msg, None, Some(c.id), Some(&batch)).await {
            Ok(_) => result.sent += 1,
            Err(SmsError::Database(e)) => return Err(SmsError::Database(e)),
            Err(e) => {
                result.failed += 1;
                result.first_error.get_or_insert_with(|| e.to_string());
            }
        }
    }
    Ok(result)
}

/// Step 0 is the welcome; any other step is a follow-up that many days after signing up.
fn tag(step: i64) -> String {
    if step == 0 {
        format!("{}welcome", TAG_PREFIX)
    } else {
        format!("{}day-{}", TAG_PREFIX, step)
    }
}

fn step_of(tag: &str) -> Option<i64> {
    let rest = tag.strip_prefix(TAG_PREFIX)?;
    if rest == "welcome" {
        Some(0)
    } else {
        rest.strip_prefix("day-")?.parse().ok()
    }
}

/// The automatic step to send a prospect `days` after signing up, if any: the latest
/// step that is due and still fresh, later than any step already done. Earlier steps
/// that were missed are not sent after a later one.
pub fn pick_step(days: i64, steps: &[i64], done: &[i64]) -> Option<i64> {
    let latest_done = done.iter().copied().max();
    steps
        .iter()
        .copied()
        .filter(|s| *s <= days && days <= s + GRACE_DAYS)
        .filter(|s| latest_done.map_or(true, |d| *s > d))
        .max()
}

/// The steps switched on: 0 for the welcome, then the follow-up days.
fn active_steps(config: &ProspectSmsConfig) -> Vec<i64> {
    let mut steps = Vec::new();
    if config.welcome_enabled {
        steps.push(0);
    }
    if config.followup_enabled {
        steps.extend(config.followup_days.iter().copied().filter(|d| *d > 0));
    }
    steps
}

/// Whether a member has this phone number (compared on the last nine digits).
async fn is_member_phone(pool: &SqlitePool, phone: &str) -> Result<bool, sqlx::Error> {
    let digits: String = phone.chars().filter(|c| c.is_ascii_digit()).collect();
    if digits.len() < 9 {
        return Ok(false);
    }
    let tail = &digits[digits.len() - 9..];
    let found: Option<i64> = sqlx::query_scalar(
        "SELECT 1 FROM member
          WHERE replace(replace(replace(replace(phone_number, ' ', ''), '-', ''), '+', ''), '(', '') LIKE ?
          LIMIT 1",
    )
    .bind(format!("%{}", tail))
    .fetch_optional(pool)
    .await?;
    Ok(found.is_some())
}

/// Who gets which automatic message now: waiting prospects with a sendable number, not a
/// member, not already messaged automatically today, with a step due.
pub async fn due_now(pool: &SqlitePool, config: &ProspectSmsConfig) -> Result<Vec<(ProspectCandidate, i64)>, SmsError> {
    let steps = active_steps(config);
    let Some(oldest) = steps.iter().copied().max() else {
        return Ok(Vec::new());
    };
    let mut qb = QueryBuilder::new(CANDIDATE_COLUMNS);
    qb.push(" AND pc.status = 'pending' AND julianday(date(pc.registered_at, 'localtime')) >= julianday(date('now', 'localtime')) - ")
        .push_bind(oldest + GRACE_DAYS);
    let rows = qb.build().fetch_all(pool).await?;
    let mut out = Vec::new();
    for c in rows.iter().map(to_candidate) {
        if normalize_phone(&c.phone_number).is_err() {
            continue;
        }
        let msgs = sqlx::query(
            "SELECT campaign_id, status, date(created_at, 'localtime') = date('now', 'localtime')
               FROM sms_message WHERE potential_customer_id = ? AND campaign_id LIKE 'prospect-auto-%'",
        )
        .bind(c.id)
        .fetch_all(pool)
        .await?;
        let mut done = Vec::new();
        let (mut sent_today, mut failed_today) = (false, 0i64);
        for m in &msgs {
            let campaign: Option<String> = m.get(0);
            let status: String = m.get(1);
            let today: bool = m.get::<i64, _>(2) != 0;
            if status == "failed" {
                failed_today += today as i64;
            } else {
                sent_today |= today;
                if let Some(step) = campaign.as_deref().and_then(step_of) {
                    done.push(step);
                }
            }
        }
        if sent_today || failed_today >= MAX_FAILED_PER_DAY {
            continue;
        }
        let Some(step) = pick_step(c.days, &steps, &done) else {
            continue;
        };
        if is_member_phone(pool, &c.phone_number).await? {
            continue;
        }
        out.push((c, step));
    }
    Ok(out)
}

/// Sends whatever automatic prospect messages are due. A problem with the provider
/// (no internet, no credit) stops the run; it is tried again at the next check.
pub async fn run_due(repo: &RepositoryContext) -> Result<(), SmsError> {
    let hour = Local::now().hour();
    if !(SEND_FROM_HOUR..SEND_UNTIL_HOUR).contains(&hour) {
        return Ok(());
    }
    let config = get_config(&repo.pool).await?;
    if !config.welcome_enabled && !config.followup_enabled {
        return Ok(());
    }
    let due = due_now(&repo.pool, &config).await?;
    if due.is_empty() {
        return Ok(());
    }
    let api_key = match load_api_key(repo).await {
        Ok(k) => k,
        Err(_) => return Ok(()),
    };
    let gym = gym_name(&repo.pool).await;
    let (mut sent, mut failed) = (0usize, 0usize);
    for (i, (c, step)) in due.iter().enumerate() {
        if i > 0 {
            tokio::time::sleep(PAUSE).await;
        }
        let msg = if *step == 0 {
            render(config.welcome_template.as_deref(), DEFAULT_WELCOME_TEMPLATE, c, gym.as_deref())
        } else {
            render(config.followup_template.as_deref(), DEFAULT_FOLLOWUP_TEMPLATE, c, gym.as_deref())
        };
        match send_and_record(repo, &api_key, &c.phone_number, &msg, None, Some(c.id), Some(&tag(*step))).await {
            Ok(_) => sent += 1,
            Err(SmsError::Database(e)) => return Err(SmsError::Database(e)),
            Err(e @ SmsError::Api(_)) => {
                log::warn!("[SMS] prospect message to {} failed, stopping this run: {}", c.id, e);
                failed += 1;
                break;
            }
            Err(e) => {
                log::warn!("[SMS] prospect message to {} failed: {}", c.id, e);
                failed += 1;
            }
        }
    }
    log::info!("[SMS] Prospect messages: {} sent, {} failed", sent, failed);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn block_on<F: std::future::Future>(fut: F) -> F::Output {
        tokio::runtime::Runtime::new().expect("tokio runtime").block_on(fut)
    }

    async fn exec(pool: &SqlitePool, sql: &str) {
        sqlx::query(sql).execute(pool).await.unwrap();
    }

    #[test]
    fn steps_go_out_once_while_fresh_and_never_backwards() {
        let steps = [0, 1, 3, 7];
        assert_eq!(pick_step(0, &steps, &[]), Some(0));
        // App closed on day 0: the welcome still goes on day 1 (the later step wins).
        assert_eq!(pick_step(1, &steps, &[]), Some(1));
        assert_eq!(pick_step(1, &steps, &[0]), Some(1));
        assert_eq!(pick_step(1, &steps, &[0, 1]), None);
        // Day 2: nothing new is due once day 1 went.
        assert_eq!(pick_step(2, &steps, &[0, 1]), None);
        // Day 3 after day 1: day 3. Day 1 is never sent after day 3.
        assert_eq!(pick_step(3, &steps, &[1]), Some(3));
        assert_eq!(pick_step(3, &steps, &[3]), None);
        // Too late for every step: an old prospect is left alone.
        assert_eq!(pick_step(30, &steps, &[]), None);
        assert_eq!(pick_step(10, &steps, &[]), None);
        assert_eq!(pick_step(9, &steps, &[3]), Some(7));
        assert_eq!(pick_step(0, &[], &[]), None);
    }

    #[test]
    fn tags_round_trip() {
        for s in [0, 1, 3, 14] {
            assert_eq!(step_of(&tag(s)), Some(s));
        }
        assert_eq!(step_of("batch-20260101"), None);
    }

    #[test]
    fn automatic_and_manual_lists() {
        block_on(async {
            let pool = crate::db::test_pool().await;
            exec(&pool, "INSERT INTO system_settings (id, installation_code) SELECT 1, 'X' WHERE NOT EXISTS (SELECT 1 FROM system_settings)").await;
            exec(&pool, "INSERT INTO service (id, name, period, price, category, usage_type, status)
                         VALUES (1, 'Monthly', 30, 1000, 'gym', 'unlimited', 'active')").await;
            exec(&pool, "INSERT INTO potential_customer (id, cloud_id, full_name, phone_number, registered_at, status, service_id) VALUES
                (1, -1, 'New', '0911000001', datetime('now'), 'pending', 1),
                (2, -2, 'Three days', '0911000002', datetime('now', '-3 days'), 'pending', NULL),
                (3, -3, 'Old', '0911000003', datetime('now', '-60 days'), 'pending', NULL),
                (4, -4, 'Ignored', '0911000004', datetime('now'), 'ignored', NULL),
                (5, -5, 'Joined', '0911000005', datetime('now'), 'converted', NULL),
                (6, -6, 'Safaricom', '0711000006', datetime('now'), 'pending', NULL),
                (7, -7, 'Already member', '0911000007', datetime('now'), 'pending', NULL),
                (8, -8, 'Texted today', '0911000008', datetime('now'), 'pending', NULL)").await;
            exec(&pool, "INSERT INTO member (id, full_name, phone_number, subscription_start_date, subscription_end_date,
                                             subscription_status, status, service_id)
                         VALUES (1, 'M', '+251 911000007', datetime('now'), datetime('now', '+30 days'), 'active', 'active', 1)").await;
            exec(&pool, "INSERT INTO sms_message (potential_customer_id, phone_number, message, status, campaign_id)
                         VALUES (8, '251911000008', 'hi', 'queued', 'prospect-auto-welcome'),
                                (2, '251911000002', 'hi', 'delivered', 'prospect-123')").await;

            let config = ProspectSmsConfig {
                welcome_enabled: true,
                welcome_template: None,
                followup_enabled: true,
                followup_days: vec![3],
                followup_template: Some("Hi {name}, {days} days".into()),
            };
            update_config(&pool, config.clone()).await.unwrap();
            assert_eq!(get_config(&pool).await.unwrap().followup_days, vec![3]);

            let due = due_now(&pool, &config).await.unwrap();
            let got: Vec<(&str, i64)> = due.iter().map(|(c, s)| (c.full_name.as_str(), *s)).collect();
            // A hand-sent SMS does not count as a step: "Three days" still gets day 3.
            assert_eq!(got, vec![("New", 0), ("Three days", 3)]);
            assert_eq!(render(config.followup_template.as_deref(), DEFAULT_FOLLOWUP_TEMPLATE, &due[1].0, Some("FitLab")), "Hi Three days, 3 days");

            let off = ProspectSmsConfig { welcome_enabled: false, followup_enabled: false, ..config.clone() };
            assert!(due_now(&pool, &off).await.unwrap().is_empty());

            // By hand: waiting prospects by default, never the joined one.
            let waiting = candidates(&pool, &ProspectAudience::default()).await.unwrap();
            assert_eq!(waiting.len(), 6);
            assert!(waiting.iter().all(|c| c.status == "pending"));
            let all = candidates(&pool, &ProspectAudience { status: Some("all".into()), ..Default::default() }).await.unwrap();
            assert_eq!(all.len(), 7);
            let recent = candidates(&pool, &ProspectAudience { max_days: Some(5), not_texted_days: Some(7), ..Default::default() }).await.unwrap();
            assert!(recent.iter().all(|c| c.days <= 5 && c.sms_count == 0));
            assert!(!recent.iter().any(|c| c.id == 8 || c.id == 2));
            let plan = candidates(&pool, &ProspectAudience { service_id: Some(1), ..Default::default() }).await.unwrap();
            assert_eq!(plan.iter().map(|c| c.id).collect::<Vec<_>>(), vec![1]);

            let stats = contact_stats(&pool, &[2, 8, 1]).await.unwrap();
            assert_eq!(stats.get(&2).map(|s| s.0), Some(1));
            assert!(stats.get(&1).is_none());
            assert!(update_config(&pool, ProspectSmsConfig { followup_days: vec![], ..config }).await.is_err());
        });
    }
}
