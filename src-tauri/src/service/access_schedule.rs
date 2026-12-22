//! Restricted-hours plans, such as off-peak memberships.
//!
//! A schedule is a weekly set of time ranges, up to three a day, during which people on
//! a plan that uses it may pass the door. Each schedule is one of the ZKTeco terminal's
//! numbered Time Rules (2 and up; rule 1 stays the built-in always-open rule). The app
//! writes the rule to the terminal and authorises each member against their plan's
//! rule, so the terminal turns them away outside the hours by its own clock, with no
//! setup on the terminal itself and even while this computer is off.
//!
//! The terminal only decides entry: someone who comes in at 15:55 on a rule ending at
//! 16:00 is not thrown out at 16:00.

use serde::{Deserialize, Serialize};
use sqlx::SqlitePool;

use crate::repository::RepositoryContext;

/// Rule 1 is the always-open rule everyone else uses.
pub const FIRST_RULE: i64 = 2;
/// The terminal holds 50 Time Rules.
pub const MAX_RULE: i64 = 50;
/// The terminal stores three ranges per day.
pub const MAX_RANGES_PER_DAY: usize = 3;
/// The latest end a range can have, 23:59: the terminal counts in HHMM.
pub const LAST_MINUTE: u16 = 23 * 60 + 59;

/// Seven days, Sunday first; each a list of `[start, end]` in minutes after midnight.
pub type Windows = Vec<Vec<[u16; 2]>>;

#[derive(Debug, Clone, Serialize)]
pub struct AccessScheduleDto {
    pub id: i64,
    pub name: String,
    /// The terminal's Time Rule number this schedule is written to.
    pub time_rule_id: i64,
    pub windows: Windows,
    /// When the terminal last accepted it. None: not yet confirmed.
    pub terminal_synced_at: Option<String>,
    /// What the terminal said when it refused it.
    pub terminal_error: Option<String>,
    /// Plans that use it.
    pub service_ids: Vec<i64>,
    /// "Mon-Fri 06:00-16:00; Sat 13:00-18:00".
    pub summary: String,
}

#[derive(Debug, Deserialize)]
pub struct AccessScheduleInput {
    pub name: String,
    pub windows: Windows,
}

#[derive(Debug, thiserror::Error)]
pub enum AccessScheduleError {
    #[error("{0}")]
    Validation(String),
    #[error("not found")]
    NotFound,
    #[error("database: {0}")]
    Database(String),
}

impl From<sqlx::Error> for AccessScheduleError {
    fn from(e: sqlx::Error) -> Self {
        AccessScheduleError::Database(e.to_string())
    }
}

const DAY_NAMES: [&str; 7] = ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"];

fn hhmm(m: u16) -> String {
    format!("{:02}:{:02}", m / 60, m % 60)
}

/// Checks a week and returns it with each day's ranges in order.
pub fn validate_windows(windows: &Windows) -> Result<Windows, AccessScheduleError> {
    let bad = |m: String| Err(AccessScheduleError::Validation(m));
    if windows.len() != 7 {
        return bad("hours need all seven days of the week".into());
    }
    let mut out = Vec::with_capacity(7);
    for (i, day) in windows.iter().enumerate() {
        if day.len() > MAX_RANGES_PER_DAY {
            return bad(format!(
                "{} has {} time ranges; the door terminal holds at most {} a day",
                DAY_NAMES[i],
                day.len(),
                MAX_RANGES_PER_DAY
            ));
        }
        let mut ranges = day.clone();
        ranges.sort_by_key(|r| r[0]);
        for r in &ranges {
            if r[1] > LAST_MINUTE || r[0] >= r[1] {
                return bad(format!(
                    "{} {}-{} is not a valid range: it must end after it starts, by 23:59",
                    DAY_NAMES[i],
                    hhmm(r[0].min(LAST_MINUTE)),
                    hhmm(r[1].min(LAST_MINUTE))
                ));
            }
        }
        for pair in ranges.windows(2) {
            if pair[1][0] < pair[0][1] {
                return bad(format!("{} has overlapping time ranges", DAY_NAMES[i]));
            }
        }
        out.push(ranges);
    }
    if out.iter().all(|d| d.is_empty()) {
        return bad("add at least one time range, or nobody on the plan could get in".into());
    }
    Ok(out)
}

/// "Mon-Fri 06:00-16:00; Sat 13:00-18:00"; days without hours are left out.
pub fn summarize(windows: &Windows) -> String {
    let text = |ranges: &Vec<[u16; 2]>| {
        ranges
            .iter()
            .map(|r| format!("{}-{}", hhmm(r[0]), hhmm(r[1])))
            .collect::<Vec<_>>()
            .join(", ")
    };
    // Monday first reads naturally; runs of days with the same hours are joined.
    let order = [1usize, 2, 3, 4, 5, 6, 0];
    let mut parts: Vec<String> = Vec::new();
    let mut i = 0;
    while i < order.len() {
        let day = order[i];
        let ranges = windows.get(day).cloned().unwrap_or_default();
        let mut j = i;
        while j + 1 < order.len() && windows.get(order[j + 1]).cloned().unwrap_or_default() == ranges {
            j += 1;
        }
        if !ranges.is_empty() {
            let days = if i == j {
                DAY_NAMES[day].to_string()
            } else {
                format!("{}-{}", DAY_NAMES[day], DAY_NAMES[order[j]])
            };
            parts.push(format!("{} {}", days, text(&ranges)));
        }
        i = j + 1;
    }
    if parts.is_empty() {
        "no hours".into()
    } else {
        parts.join("; ")
    }
}

/// The week as the terminal protocol takes it.
pub fn to_week(windows: &Windows) -> [Vec<(u16, u16)>; 7] {
    let mut week: [Vec<(u16, u16)>; 7] = Default::default();
    for (i, day) in windows.iter().take(7).enumerate() {
        week[i] = day.iter().map(|r| (r[0], r[1])).collect();
    }
    week
}

fn parse_windows(raw: &str) -> Windows {
    let mut w: Windows = serde_json::from_str(raw).unwrap_or_default();
    w.resize(7, Vec::new());
    w
}

type Row = (i64, String, i64, String, Option<String>, Option<String>);

const SELECT: &str = "SELECT id, name, time_rule_id, windows, \
    CAST(terminal_synced_at AS TEXT), terminal_error FROM access_schedule";

async fn to_dto(pool: &SqlitePool, row: Row) -> Result<AccessScheduleDto, sqlx::Error> {
    let (id, name, time_rule_id, windows, terminal_synced_at, terminal_error) = row;
    let service_ids: Vec<i64> =
        sqlx::query_scalar("SELECT id FROM service WHERE access_schedule_id = ? ORDER BY name")
            .bind(id)
            .fetch_all(pool)
            .await?;
    let windows = parse_windows(&windows);
    Ok(AccessScheduleDto {
        id,
        name,
        time_rule_id,
        summary: summarize(&windows),
        windows,
        terminal_synced_at,
        terminal_error,
        service_ids,
    })
}

pub async fn list(repo: &RepositoryContext) -> Result<Vec<AccessScheduleDto>, AccessScheduleError> {
    let rows: Vec<Row> = sqlx::query_as(&format!("{} ORDER BY name", SELECT))
        .fetch_all(&repo.pool)
        .await?;
    let mut out = Vec::with_capacity(rows.len());
    for row in rows {
        out.push(to_dto(&repo.pool, row).await?);
    }
    Ok(out)
}

pub async fn get(repo: &RepositoryContext, id: i64) -> Result<AccessScheduleDto, AccessScheduleError> {
    let row: Option<Row> = sqlx::query_as(&format!("{} WHERE id = ?", SELECT))
        .bind(id)
        .fetch_optional(&repo.pool)
        .await?;
    match row {
        Some(r) => Ok(to_dto(&repo.pool, r).await?),
        None => Err(AccessScheduleError::NotFound),
    }
}

fn clean_name(name: &str) -> Result<String, AccessScheduleError> {
    let name = name.trim();
    if name.is_empty() {
        return Err(AccessScheduleError::Validation("give the hours a name, such as Off-peak".into()));
    }
    Ok(name.chars().take(60).collect())
}

pub async fn create(
    repo: &RepositoryContext,
    input: AccessScheduleInput,
) -> Result<AccessScheduleDto, AccessScheduleError> {
    let name = clean_name(&input.name)?;
    let windows = validate_windows(&input.windows)?;
    let used: Vec<i64> = sqlx::query_scalar("SELECT time_rule_id FROM access_schedule")
        .fetch_all(&repo.pool)
        .await?;
    let Some(rule) = (FIRST_RULE..=MAX_RULE).find(|r| !used.contains(r)) else {
        return Err(AccessScheduleError::Validation(format!(
            "the door terminal holds at most {} sets of hours",
            MAX_RULE - FIRST_RULE + 1
        )));
    };
    let id: i64 = sqlx::query_scalar(
        "INSERT INTO access_schedule (name, time_rule_id, windows) VALUES (?, ?, ?) RETURNING id",
    )
    .bind(&name)
    .bind(rule)
    .bind(serde_json::to_string(&windows).unwrap_or_default())
    .fetch_one(&repo.pool)
    .await?;
    crate::service::device_sync::queue_time_rule_quiet(repo, rule, &windows).await;
    get(repo, id).await
}

pub async fn update(
    repo: &RepositoryContext,
    id: i64,
    input: AccessScheduleInput,
) -> Result<AccessScheduleDto, AccessScheduleError> {
    let name = clean_name(&input.name)?;
    let windows = validate_windows(&input.windows)?;
    let before = get(repo, id).await?;
    sqlx::query(
        "UPDATE access_schedule SET name = ?, windows = ?, terminal_synced_at = NULL, terminal_error = NULL, \
         updated_at = CURRENT_TIMESTAMP WHERE id = ?",
    )
    .bind(&name)
    .bind(serde_json::to_string(&windows).unwrap_or_default())
    .bind(id)
    .execute(&repo.pool)
    .await?;
    // The members already hold this rule number, so changing the hours is one write.
    crate::service::device_sync::queue_time_rule_quiet(repo, before.time_rule_id, &windows).await;
    get(repo, id).await
}

/// Removes a schedule no plan uses. Its rule on the terminal is emptied, so a stray
/// authorisation could never admit anyone by it.
pub async fn delete(repo: &RepositoryContext, id: i64) -> Result<(), AccessScheduleError> {
    let s = get(repo, id).await?;
    if !s.service_ids.is_empty() {
        return Err(AccessScheduleError::Validation(format!(
            "{} plan(s) use these hours. Set them to any hour first.",
            s.service_ids.len()
        )));
    }
    sqlx::query("DELETE FROM access_schedule WHERE id = ?")
        .bind(id)
        .execute(&repo.pool)
        .await?;
    crate::service::device_sync::queue_time_rule_quiet(repo, s.time_rule_id, &vec![Vec::new(); 7]).await;
    Ok(())
}

/// Puts a plan on a schedule (or back on any hour with None) and re-authorises the
/// people on it who are already on the terminal.
pub async fn set_for_service(
    repo: &RepositoryContext,
    service_id: i64,
    schedule_id: Option<i64>,
) -> Result<usize, AccessScheduleError> {
    if let Some(sid) = schedule_id {
        get(repo, sid).await?;
    }
    let current: Option<Option<i64>> =
        sqlx::query_scalar("SELECT access_schedule_id FROM service WHERE id = ?")
            .bind(service_id)
            .fetch_optional(&repo.pool)
            .await?;
    let Some(current) = current else {
        return Err(AccessScheduleError::NotFound);
    };
    if current == schedule_id {
        return Ok(0);
    }
    sqlx::query("UPDATE service SET access_schedule_id = ? WHERE id = ?")
        .bind(schedule_id)
        .bind(service_id)
        .execute(&repo.pool)
        .await?;

    // Only people already on the terminal: anyone else gets the right rule when they
    // are first sent, and pushing everyone on a plan would load people nobody asked for.
    let members: Vec<i64> = sqlx::query_scalar(
        "SELECT DISTINCT m.id FROM member m JOIN device_enrollment e \
           ON e.subject_type = 'member' AND e.subject_id = m.id \
         WHERE m.service_id = ?",
    )
    .bind(service_id)
    .fetch_all(&repo.pool)
    .await?;
    for id in &members {
        crate::service::device_sync::queue_subject_sync_quiet(repo, "member", *id).await;
    }
    Ok(members.len())
}

/// Re-sends everyone already on the terminal whose plan uses these hours, so each one
/// gets the schedule's rule as their only grant. For people sent before grants were
/// cleared, or while the terminal was offline. Bounded to the plans using this
/// schedule, never the whole roster.
pub async fn resend_members(repo: &RepositoryContext, schedule_id: i64) -> Result<usize, AccessScheduleError> {
    get(repo, schedule_id).await?;
    let members: Vec<i64> = sqlx::query_scalar(
        "SELECT DISTINCT m.id FROM member m \
           JOIN service s ON s.id = m.service_id \
           JOIN device_enrollment e ON e.subject_type = 'member' AND e.subject_id = m.id \
         WHERE s.access_schedule_id = ?",
    )
    .bind(schedule_id)
    .fetch_all(&repo.pool)
    .await?;
    for id in &members {
        crate::service::device_sync::queue_subject_sync_quiet(repo, "member", *id).await;
    }
    Ok(members.len())
}

/// The Time Rule a member's plan limits them to, if any.
pub async fn time_rule_for_member(pool: &SqlitePool, member_id: i64) -> Option<i64> {
    sqlx::query_scalar(
        "SELECT a.time_rule_id FROM member m JOIN service s ON s.id = m.service_id \
         JOIN access_schedule a ON a.id = s.access_schedule_id WHERE m.id = ?",
    )
    .bind(member_id)
    .fetch_optional(pool)
    .await
    .ok()
    .flatten()
}

/// "Off-peak: Mon-Fri 06:00-16:00" for a member whose plan has restricted hours.
pub async fn describe_for_member(pool: &SqlitePool, member_id: i64) -> Option<String> {
    let row: Option<(String, String)> = sqlx::query_as(
        "SELECT a.name, a.windows FROM member m JOIN service s ON s.id = m.service_id \
         JOIN access_schedule a ON a.id = s.access_schedule_id WHERE m.id = ?",
    )
    .bind(member_id)
    .fetch_optional(pool)
    .await
    .ok()
    .flatten();
    row.map(|(name, w)| format!("{}: {}", name, summarize(&parse_windows(&w))))
}

/// Every schedule with its rule number, for writing them all to a terminal.
pub async fn all_rules(pool: &SqlitePool) -> Result<Vec<(i64, Windows)>, sqlx::Error> {
    let rows: Vec<(i64, String)> =
        sqlx::query_as("SELECT time_rule_id, windows FROM access_schedule ORDER BY time_rule_id")
            .fetch_all(pool)
            .await?;
    Ok(rows.into_iter().map(|(r, w)| (r, parse_windows(&w))).collect())
}

/// The Time Rule number a `DATA UPDATE timezone` command writes.
pub fn rule_in_payload(payload: &str) -> Option<i64> {
    payload
        .strip_prefix("DATA UPDATE timezone ")?
        .split('\t')
        .find_map(|f| f.strip_prefix("TimezoneId="))
        .and_then(|v| v.trim().parse().ok())
}

/// Records what the terminal said about a written rule.
pub async fn record_terminal_result(pool: &SqlitePool, payload: &str, return_code: i64) {
    let Some(rule) = rule_in_payload(payload) else {
        return;
    };
    let result = if return_code == 0 {
        sqlx::query(
            "UPDATE access_schedule SET terminal_synced_at = CURRENT_TIMESTAMP, terminal_error = NULL \
             WHERE time_rule_id = ?",
        )
        .bind(rule)
        .execute(pool)
        .await
    } else {
        sqlx::query(
            "UPDATE access_schedule SET terminal_synced_at = NULL, terminal_error = ? WHERE time_rule_id = ?",
        )
        .bind(format!("the terminal refused these hours (code {})", return_code))
        .bind(rule)
        .execute(pool)
        .await
    };
    if let Err(e) = result {
        log::warn!("Could not record the terminal's answer for time rule {}: {}", rule, e);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn week(days: &[(usize, &[[u16; 2]])]) -> Windows {
        let mut w: Windows = vec![Vec::new(); 7];
        for (d, r) in days {
            w[*d] = r.to_vec();
        }
        w
    }

    #[test]
    fn windows_are_checked_and_sorted() {
        let ok = validate_windows(&week(&[(1, &[[19 * 60, 21 * 60], [15 * 60, 17 * 60]])])).unwrap();
        assert_eq!(ok[1], vec![[15 * 60, 17 * 60], [19 * 60, 21 * 60]]);

        assert!(validate_windows(&vec![Vec::new(); 6]).is_err(), "seven days");
        assert!(validate_windows(&vec![Vec::new(); 7]).is_err(), "at least one range");
        assert!(validate_windows(&week(&[(1, &[[600, 600]])])).is_err(), "empty range");
        assert!(validate_windows(&week(&[(1, &[[600, 1440]])])).is_err(), "past 23:59");
        assert!(validate_windows(&week(&[(1, &[[600, 700], [650, 800]])])).is_err(), "overlap");
        assert!(
            validate_windows(&week(&[(1, &[[60, 120], [180, 240], [300, 360], [420, 480]])])).is_err(),
            "four ranges"
        );
        // Touching ranges are fine.
        assert!(validate_windows(&week(&[(1, &[[600, 700], [700, 800]])])).is_ok());
    }

    #[test]
    fn summary_groups_days_with_the_same_hours() {
        let r: &[[u16; 2]] = &[[6 * 60, 16 * 60]];
        let w = week(&[(1, r), (2, r), (3, r), (4, r), (5, r), (6, &[[13 * 60, 18 * 60]])]);
        assert_eq!(summarize(&w), "Mon-Fri 06:00-16:00; Sat 13:00-18:00");
        let w = week(&[(1, &[[15 * 60, 17 * 60], [19 * 60, 21 * 60]]), (0, &[[600, 720]])]);
        assert_eq!(summarize(&w), "Mon 15:00-17:00, 19:00-21:00; Sun 10:00-12:00");
    }

    #[test]
    fn the_rule_number_is_read_back_from_a_command() {
        let cmd = crate::service::device_protocol::ac_timezone_upsert(7, &Default::default());
        assert_eq!(rule_in_payload(&cmd), Some(7));
        assert_eq!(rule_in_payload("DATA UPDATE user Pin=1"), None);
    }
}
