//! SMS to members the gym has not seen lately.
//!
//! - Absent: active members whose last visit (or start date, if they have not come
//!   since) was exactly N days ago, for each N the gym picked (e.g. 3, 5, 7). Checked
//!   once a day, so each threshold reaches a member once per absence.
//! - Inactive: members whose membership lapsed at least N days ago (or all of them),
//!   texted once a week or once a month.
//!
//! The automatic runs happen from 9:00 local time, once per day or period, including
//! when the app is opened later in the day. The same lists can be previewed and sent
//! by hand from the SMS page.

use crate::repository::RepositoryContext;
use crate::service::sms::{format_template, sms_send_single, SmsError};
use chrono::{Datelike, Local, NaiveDate, Timelike};
use serde::{Deserialize, Serialize};
use sqlx::{Row, SqlitePool};

pub const KIND_ABSENT: &str = "absent";
pub const KIND_INACTIVE: &str = "inactive";

pub const DEFAULT_ABSENCE_TEMPLATE: &str =
    "Hi {name}, we haven't seen you at the gym for {days} days. We miss you! Come back and keep your progress going.";
pub const DEFAULT_INACTIVE_TEMPLATE: &str =
    "Hi {name}, we miss you at the gym! It's been {days} days since your membership ended. Come back and renew, we'd love to see you again.";

/// Automatic runs start at this local hour.
const RUN_FROM_HOUR: u32 = 9;
/// How often the scheduler looks whether a run is due.
const CHECK_EVERY_SECS: u64 = 600;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OutreachConfig {
    pub absence_enabled: bool,
    pub absence_days: Vec<i64>,
    pub absence_template: Option<String>,
    pub absence_last_run: Option<String>,
    pub inactive_enabled: bool,
    /// "weekly" or "monthly"
    pub inactive_frequency: String,
    /// At least this many days since the membership ended; None: everyone inactive.
    pub inactive_min_days: Option<i64>,
    /// At most this many days; None: no upper limit.
    pub inactive_max_days: Option<i64>,
    pub inactive_template: Option<String>,
    pub inactive_last_run: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OutreachCandidate {
    pub id: i64,
    pub full_name: String,
    pub phone_number: String,
    pub service_name: Option<String>,
    /// Days since the last visit (absent) or since the membership ended (inactive).
    pub days: i64,
}

fn parse_days(json: Option<&str>) -> Vec<i64> {
    let mut days: Vec<i64> = json
        .and_then(|s| serde_json::from_str::<Vec<i64>>(s).ok())
        .unwrap_or_default()
        .into_iter()
        .filter(|d| *d > 0)
        .collect();
    days.sort_unstable();
    days.dedup();
    days
}

pub async fn get_config(pool: &SqlitePool) -> Result<OutreachConfig, SmsError> {
    crate::repository::settings::get_or_init(pool).await?;
    let row = sqlx::query(
        "SELECT sms_absence_enabled, sms_absence_days, sms_absence_template, sms_absence_last_run,
                sms_inactive_enabled, sms_inactive_frequency, sms_inactive_min_days,
                sms_inactive_template, sms_inactive_last_run, sms_inactive_max_days
           FROM system_settings LIMIT 1",
    )
    .fetch_one(pool)
    .await?;
    Ok(OutreachConfig {
        absence_enabled: row.get::<i64, _>(0) != 0,
        absence_days: parse_days(row.get::<Option<String>, _>(1).as_deref()),
        absence_template: row.get(2),
        absence_last_run: row.get(3),
        inactive_enabled: row.get::<i64, _>(4) != 0,
        inactive_frequency: row.get(5),
        inactive_min_days: row.get(6),
        inactive_max_days: row.get(9),
        inactive_template: row.get(7),
        inactive_last_run: row.get(8),
    })
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OutreachConfigInput {
    pub absence_enabled: bool,
    pub absence_days: Vec<i64>,
    pub absence_template: Option<String>,
    pub inactive_enabled: bool,
    pub inactive_frequency: String,
    pub inactive_min_days: Option<i64>,
    #[serde(default)]
    pub inactive_max_days: Option<i64>,
    pub inactive_template: Option<String>,
}

pub async fn update_config(pool: &SqlitePool, input: OutreachConfigInput) -> Result<(), SmsError> {
    if input.inactive_frequency != "weekly" && input.inactive_frequency != "monthly" {
        return Err(SmsError::Config("Frequency must be weekly or monthly".into()));
    }
    check_range(input.inactive_min_days, input.inactive_max_days)?;
    let days: Vec<i64> = {
        let mut d: Vec<i64> = input.absence_days.into_iter().filter(|d| *d > 0).collect();
        d.sort_unstable();
        d.dedup();
        d
    };
    if input.absence_enabled && days.is_empty() {
        return Err(SmsError::Config("Enter at least one number of days absent".into()));
    }
    let blank_to_none = |t: Option<String>| t.and_then(|s| (!s.trim().is_empty()).then(|| s.trim().to_string()));
    crate::repository::settings::get_or_init(pool).await?;
    sqlx::query(
        "UPDATE system_settings SET
            sms_absence_enabled = ?, sms_absence_days = ?, sms_absence_template = ?,
            sms_inactive_enabled = ?, sms_inactive_frequency = ?, sms_inactive_min_days = ?,
            sms_inactive_max_days = ?, sms_inactive_template = ?, updated_at = CURRENT_TIMESTAMP
          WHERE id = (SELECT id FROM system_settings LIMIT 1)",
    )
    .bind(input.absence_enabled as i64)
    .bind(serde_json::to_string(&days).unwrap_or_else(|_| "[]".into()))
    .bind(blank_to_none(input.absence_template))
    .bind(input.inactive_enabled as i64)
    .bind(&input.inactive_frequency)
    .bind(input.inactive_min_days)
    .bind(input.inactive_max_days)
    .bind(blank_to_none(input.inactive_template))
    .execute(pool)
    .await?;
    Ok(())
}

/// Active, unfrozen members with a phone, and how many whole days (local time) since
/// their last visit, or since their start date when they have not come since.
pub async fn absent_candidates(pool: &SqlitePool, days: &[i64]) -> Result<Vec<OutreachCandidate>, SmsError> {
    if days.is_empty() {
        return Ok(Vec::new());
    }
    let rows = sqlx::query(
        "WITH m2 AS (
           SELECT m.id, m.full_name, m.phone_number, s.name AS service_name,
                  julianday(date(m.subscription_start_date, 'localtime')) AS start_jd,
                  (SELECT MAX(julianday(date(a.date, 'localtime'))) FROM attendance a
                    WHERE a.member_id = m.id) AS visit_jd
             FROM member m LEFT JOIN service s ON s.id = m.service_id
            WHERE m.status = 'active' AND COALESCE(m.frozen, 0) = 0
              AND TRIM(COALESCE(m.phone_number, '')) <> ''
         )
         SELECT id, full_name, phone_number, service_name,
                CAST(julianday(date('now', 'localtime')) - MAX(COALESCE(visit_jd, start_jd), start_jd) AS INTEGER)
           FROM m2 WHERE start_jd IS NOT NULL
          ORDER BY full_name",
    )
    .fetch_all(pool)
    .await?;
    Ok(rows
        .into_iter()
        .map(|r| OutreachCandidate {
            id: r.get(0),
            full_name: r.get(1),
            phone_number: r.get(2),
            service_name: r.get(3),
            days: r.get(4),
        })
        .filter(|c| days.contains(&c.days))
        .collect())
}

/// A days-inactive range: neither end negative, and the end not before the start.
pub fn check_range(min_days: Option<i64>, max_days: Option<i64>) -> Result<(), SmsError> {
    if min_days.map_or(false, |d| d < 0) || max_days.map_or(false, |d| d < 0) {
        return Err(SmsError::Config("Days inactive cannot be negative".into()));
    }
    if let (Some(min), Some(max)) = (min_days, max_days) {
        if max < min {
            return Err(SmsError::Config(format!(
                "The range of days inactive ends ({}) before it starts ({})",
                max, min
            )));
        }
    }
    Ok(())
}

/// Inactive members with a phone whose membership ended between `min_days` and
/// `max_days` ago (either end open when None), and how many days ago that was.
pub async fn inactive_candidates(
    pool: &SqlitePool,
    min_days: Option<i64>,
    max_days: Option<i64>,
) -> Result<Vec<OutreachCandidate>, SmsError> {
    check_range(min_days, max_days)?;
    let rows = sqlx::query(
        "SELECT m.id, m.full_name, m.phone_number, s.name,
                CAST(julianday(date('now', 'localtime')) - MIN(
                  julianday(date(COALESCE(m.subscription_end_date, m.updated_at, m.created_at), 'localtime')),
                  julianday(date('now', 'localtime'))) AS INTEGER) AS days
           FROM member m LEFT JOIN service s ON s.id = m.service_id
          WHERE m.status = 'inactive' AND TRIM(COALESCE(m.phone_number, '')) <> ''
          ORDER BY days ASC, m.full_name",
    )
    .fetch_all(pool)
    .await?;
    Ok(rows
        .into_iter()
        .map(|r| OutreachCandidate {
            id: r.get(0),
            full_name: r.get(1),
            phone_number: r.get(2),
            service_name: r.get(3),
            days: r.get::<Option<i64>, _>(4).unwrap_or(0),
        })
        .filter(|c| min_days.map_or(true, |min| c.days >= min))
        .filter(|c| max_days.map_or(true, |max| c.days <= max))
        .collect())
}

/// The message a member gets. Placeholders: {name}, {days}, {service}, {gym}.
pub fn render(template: Option<&str>, kind: &str, c: &OutreachCandidate, gym: Option<&str>) -> String {
    let default = if kind == KIND_ABSENT { DEFAULT_ABSENCE_TEMPLATE } else { DEFAULT_INACTIVE_TEMPLATE };
    let days = c.days.to_string();
    format_template(
        template,
        default,
        &[
            ("name", c.full_name.trim()),
            ("days", &days),
            ("service", c.service_name.as_deref().unwrap_or("your membership")),
            ("gym", gym.filter(|g| !g.trim().is_empty()).unwrap_or("the gym")),
        ],
    )
}

async fn gym_name(pool: &SqlitePool) -> Option<String> {
    sqlx::query_scalar::<_, Option<String>>("SELECT gym_name FROM system_settings LIMIT 1")
        .fetch_optional(pool)
        .await
        .ok()
        .flatten()
        .flatten()
}

/// Sends to the given candidates, each with their own message. Returns (sent, failed).
pub async fn send_to(
    repo: &RepositoryContext,
    kind: &str,
    template: Option<&str>,
    candidates: &[OutreachCandidate],
) -> (usize, usize) {
    let gym = gym_name(&repo.pool).await;
    let (mut sent, mut failed) = (0, 0);
    for (i, c) in candidates.iter().enumerate() {
        if i > 0 {
            // Stay under the provider's rate limit.
            tokio::time::sleep(std::time::Duration::from_millis(150)).await;
        }
        let msg = render(template, kind, c, gym.as_deref());
        match sms_send_single(repo, c.phone_number.clone(), msg, Some(c.id)).await {
            Ok(_) => sent += 1,
            Err(e) => {
                log::warn!("[SMS] {} message to member {} failed: {}", kind, c.id, e);
                failed += 1
            }
        }
    }
    (sent, failed)
}

/// Whether an automatic run is due on `today`, given the last one.
pub fn is_due(kind: &str, frequency: &str, last_run: Option<&str>, today: NaiveDate) -> bool {
    let Some(last) = last_run.and_then(|s| NaiveDate::parse_from_str(s, "%Y-%m-%d").ok()) else {
        return true;
    };
    if kind == KIND_ABSENT {
        return last < today;
    }
    match frequency {
        "weekly" => today >= last + chrono::Duration::days(7),
        _ => {
            // Same day next month, or the month's last day when it has fewer days.
            let (y, m) = if last.month() == 12 { (last.year() + 1, 1) } else { (last.year(), last.month() + 1) };
            let next = (0..4)
                .find_map(|back| NaiveDate::from_ymd_opt(y, m, last.day() - back))
                .unwrap_or(today);
            today >= next
        }
    }
}

async fn mark_run(pool: &SqlitePool, column: &str, today: NaiveDate) -> Result<(), sqlx::Error> {
    // Only the two known columns reach the query text.
    debug_assert!(column == "sms_absence_last_run" || column == "sms_inactive_last_run");
    sqlx::query(&format!(
        "UPDATE system_settings SET {} = ? WHERE id = (SELECT id FROM system_settings LIMIT 1)",
        column
    ))
    .bind(today.format("%Y-%m-%d").to_string())
    .execute(pool)
    .await?;
    Ok(())
}

/// Runs whatever automatic sending is due now. A run counts as done once anything was
/// sent or nobody qualified; if every message failed (no internet, no credit), it is
/// tried again at the next check.
pub async fn run_due(repo: &RepositoryContext) -> Result<(), SmsError> {
    let now = Local::now();
    if now.hour() < RUN_FROM_HOUR {
        return Ok(());
    }
    let today = now.date_naive();
    let config = get_config(&repo.pool).await?;

    if config.absence_enabled && is_due(KIND_ABSENT, "", config.absence_last_run.as_deref(), today) {
        let list = absent_candidates(&repo.pool, &config.absence_days).await?;
        let (sent, failed) = send_to(repo, KIND_ABSENT, config.absence_template.as_deref(), &list).await;
        log::info!("[SMS] Absence messages: {} sent, {} failed", sent, failed);
        if sent > 0 || failed == 0 {
            mark_run(&repo.pool, "sms_absence_last_run", today).await?;
        }
    }

    if config.inactive_enabled
        && is_due(KIND_INACTIVE, &config.inactive_frequency, config.inactive_last_run.as_deref(), today)
    {
        let list =
            inactive_candidates(&repo.pool, config.inactive_min_days, config.inactive_max_days).await?;
        let (sent, failed) = send_to(repo, KIND_INACTIVE, config.inactive_template.as_deref(), &list).await;
        log::info!("[SMS] Inactive-member messages: {} sent, {} failed", sent, failed);
        if sent > 0 || failed == 0 {
            mark_run(&repo.pool, "sms_inactive_last_run", today).await?;
        }
    }
    Ok(())
}

/// Checks every few minutes while the app is open; automatic prospect messages
/// (`sms_prospects`) are checked on the same beat.
pub async fn run_scheduler_loop(repo: RepositoryContext) {
    loop {
        if let Err(e) = run_due(&repo).await {
            log::error!("[SMS] Absent/inactive messages failed: {}", e);
        }
        if let Err(e) = crate::service::sms_prospects::run_due(&repo).await {
            log::error!("[SMS] Prospect messages failed: {}", e);
        }
        tokio::time::sleep(std::time::Duration::from_secs(CHECK_EVERY_SECS)).await;
    }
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

    fn d(s: &str) -> NaiveDate {
        NaiveDate::parse_from_str(s, "%Y-%m-%d").unwrap()
    }

    #[test]
    fn runs_are_due_once_per_day_week_or_month() {
        assert!(is_due(KIND_ABSENT, "", None, d("2026-10-12")));
        assert!(!is_due(KIND_ABSENT, "", Some("2026-10-12"), d("2026-10-12")));
        assert!(is_due(KIND_ABSENT, "", Some("2026-10-11"), d("2026-10-12")));

        assert!(!is_due(KIND_INACTIVE, "weekly", Some("2026-10-06"), d("2026-10-12")));
        assert!(is_due(KIND_INACTIVE, "weekly", Some("2026-10-05"), d("2026-10-12")));

        assert!(!is_due(KIND_INACTIVE, "monthly", Some("2026-10-12"), d("2026-11-11")));
        assert!(is_due(KIND_INACTIVE, "monthly", Some("2026-10-12"), d("2026-11-12")));
        // 31 January: due on the last day of February.
        assert!(is_due(KIND_INACTIVE, "monthly", Some("2027-01-31"), d("2027-02-28")));
        assert!(is_due(KIND_INACTIVE, "monthly", Some("2026-12-15"), d("2027-01-15")));
    }

    #[test]
    fn absent_members_are_counted_from_their_last_visit_or_start() {
        block_on(async {
            let pool = crate::db::test_pool().await;
            exec(&pool, "INSERT INTO service (id, name, period, price, category, usage_type, status)
                         VALUES (1, 'Monthly', 30, 1000, 'gym', 'unlimited', 'active')").await;
            // Visited 8 days ago; started long before.
            exec(&pool, "INSERT INTO member (id, full_name, phone_number, subscription_start_date, subscription_end_date,
                                             subscription_status, status, service_id)
                         VALUES (1, 'Abebe', '0911', datetime('now', '-60 days'), datetime('now', '+30 days'), 'active', 'active', 1),
                                (2, 'Sara', '0922', datetime('now', '-5 days'), datetime('now', '+25 days'), 'active', 'active', 1),
                                (3, 'Kebede', '0933', datetime('now', '-60 days'), datetime('now', '+30 days'), 'active', 'active', 1),
                                (4, 'Frozen', '0944', datetime('now', '-60 days'), datetime('now', '+30 days'), 'active', 'active', 1),
                                (5, 'No phone', '', datetime('now', '-60 days'), datetime('now', '+30 days'), 'active', 'active', 1),
                                (6, 'Lapsed', '0966', datetime('now', '-90 days'), datetime('now', '-40 days'), 'active', 'inactive', 1)").await;
            exec(&pool, "UPDATE member SET frozen = 1 WHERE id = 4").await;
            exec(&pool, "INSERT INTO attendance (member_id, date) VALUES
                           (1, datetime('now', '-20 days')), (1, datetime('now', '-8 days')),
                           (3, datetime('now', '-1 days')),
                           (4, datetime('now', '-8 days'))").await;

            let got = absent_candidates(&pool, &[5, 8]).await.unwrap();
            let names: Vec<(&str, i64)> = got.iter().map(|c| (c.full_name.as_str(), c.days)).collect();
            // Sara has not come since starting 5 days ago; Kebede came yesterday.
            assert_eq!(names, vec![("Abebe", 8), ("Sara", 5)]);
            assert!(absent_candidates(&pool, &[]).await.unwrap().is_empty());

            let msg = render(Some("Hi {name}, {days} days at {gym}!"), KIND_ABSENT, &got[0], Some("FitLab"));
            assert_eq!(msg, "Hi Abebe, 8 days at FitLab!");
            assert!(render(None, KIND_ABSENT, &got[0], None).contains("for 8 days"));

            let inactive = inactive_candidates(&pool, Some(30), None).await.unwrap();
            assert_eq!(inactive.iter().map(|c| (c.full_name.as_str(), c.days)).collect::<Vec<_>>(), vec![("Lapsed", 40)]);
            assert!(inactive_candidates(&pool, Some(90), None).await.unwrap().is_empty());
            assert_eq!(inactive_candidates(&pool, None, None).await.unwrap().len(), 1);
            // A range: 40 days is inside 3-90 and 40-40, outside 3-39.
            assert_eq!(inactive_candidates(&pool, Some(3), Some(90)).await.unwrap().len(), 1);
            assert_eq!(inactive_candidates(&pool, Some(40), Some(40)).await.unwrap().len(), 1);
            assert!(inactive_candidates(&pool, Some(3), Some(39)).await.unwrap().is_empty());
            assert!(inactive_candidates(&pool, Some(90), Some(3)).await.is_err());
        });
    }

    #[test]
    fn settings_round_trip_and_are_checked() {
        block_on(async {
            let pool = crate::db::test_pool().await;
            exec(&pool, "INSERT INTO system_settings (id, installation_code) SELECT 1, 'X' WHERE NOT EXISTS (SELECT 1 FROM system_settings)").await;
            let input = |enabled: bool, days: Vec<i64>, freq: &str| OutreachConfigInput {
                absence_enabled: enabled,
                absence_days: days,
                absence_template: Some("  ".into()),
                inactive_enabled: true,
                inactive_frequency: freq.into(),
                inactive_min_days: Some(3),
                inactive_max_days: Some(90),
                inactive_template: Some("Come back {name}".into()),
            };
            update_config(&pool, input(true, vec![7, 3, 3, 0, 5], "weekly")).await.unwrap();
            let c = get_config(&pool).await.unwrap();
            assert_eq!(c.absence_days, vec![3, 5, 7]);
            assert_eq!(c.absence_template, None, "a blank template means the default");
            assert_eq!(c.inactive_frequency, "weekly");
            assert_eq!((c.inactive_min_days, c.inactive_max_days), (Some(3), Some(90)));

            assert!(update_config(&pool, input(true, vec![], "weekly")).await.is_err());
            assert!(update_config(&pool, input(false, vec![], "daily")).await.is_err());
            let mut backwards = input(false, vec![], "weekly");
            backwards.inactive_max_days = Some(2);
            assert!(update_config(&pool, backwards).await.is_err(), "a range must not end before it starts");
        });
    }
}
