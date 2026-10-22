//! Every freeze, for memberships and add-ons alike.
//!
//! Opened and closed from the repository functions that change a freeze, not from
//! the screens, so no path (manual, automatic, reactivation, renewal) can skip it.

use chrono::{DateTime, Utc};
use serde::Serialize;
use sqlx::{FromRow, SqlitePool};

#[derive(Debug, Clone, Serialize, FromRow)]
pub struct FreezeHistoryRecord {
    pub id: i64,
    pub member_id: i64,
    pub kind: String,
    pub subscription_id: Option<i64>,
    pub plan_id: Option<i64>,
    pub plan_name: Option<String>,
    pub start_date: DateTime<Utc>,
    pub planned_until: Option<DateTime<Utc>>,
    pub planned_days: Option<i64>,
    pub ended_at: Option<DateTime<Utc>>,
    pub reason: Option<String>,
}

const SELECT: &str = "SELECT id, member_id, kind, subscription_id, plan_id, plan_name, start_date, \
     planned_until, planned_days, ended_at, reason FROM freeze_history";

/// Starts a membership freeze record from the member row as it now stands.
pub async fn open_membership(pool: &SqlitePool, member_id: i64) -> Result<(), sqlx::Error> {
    close_membership(pool, member_id).await?;
    sqlx::query(
        "INSERT INTO freeze_history (member_id, kind, plan_id, plan_name, start_date, planned_until, planned_days, reason) \
         SELECT m.id, 'membership', m.service_id, s.name, COALESCE(m.frozen_start_date, CURRENT_TIMESTAMP), \
                m.frozen_until_date, m.freeze_duration_requested, m.frozen_reason \
           FROM member m LEFT JOIN service s ON s.id = m.service_id WHERE m.id = ?",
    )
    .bind(member_id)
    .execute(pool)
    .await?;
    Ok(())
}

/// Ends any open membership freeze record for the member.
pub async fn close_membership(pool: &SqlitePool, member_id: i64) -> Result<(), sqlx::Error> {
    sqlx::query(
        "UPDATE freeze_history SET ended_at = CURRENT_TIMESTAMP \
          WHERE member_id = ? AND kind = 'membership' AND ended_at IS NULL",
    )
    .bind(member_id)
    .execute(pool)
    .await?;
    Ok(())
}

/// Starts an add-on freeze record from the subscription row as it now stands.
pub async fn open_addon(pool: &SqlitePool, subscription_id: i64) -> Result<(), sqlx::Error> {
    close_addon(pool, subscription_id).await?;
    sqlx::query(
        "INSERT INTO freeze_history (member_id, kind, subscription_id, plan_id, plan_name, start_date, planned_until, planned_days, reason) \
         SELECT mas.member_id, 'addon', mas.id, mas.additional_service_id, ads.name, \
                COALESCE(mas.frozen_start_date, CURRENT_TIMESTAMP), mas.frozen_until_date, \
                mas.freeze_duration_requested, mas.frozen_reason \
           FROM member_additional_subscription mas \
           JOIN additional_service ads ON ads.id = mas.additional_service_id \
          WHERE mas.id = ?",
    )
    .bind(subscription_id)
    .execute(pool)
    .await?;
    Ok(())
}

pub async fn close_addon(pool: &SqlitePool, subscription_id: i64) -> Result<(), sqlx::Error> {
    sqlx::query(
        "UPDATE freeze_history SET ended_at = CURRENT_TIMESTAMP \
          WHERE kind = 'addon' AND subscription_id = ? AND ended_at IS NULL",
    )
    .bind(subscription_id)
    .execute(pool)
    .await?;
    Ok(())
}

/// A member's whole freeze history, newest first.
pub async fn list_for_member(pool: &SqlitePool, member_id: i64) -> Result<Vec<FreezeHistoryRecord>, sqlx::Error> {
    sqlx::query_as::<_, FreezeHistoryRecord>(&format!(
        "{} WHERE member_id = ? ORDER BY start_date DESC, id DESC",
        SELECT
    ))
    .bind(member_id)
    .fetch_all(pool)
    .await
}

/// Freezes of one membership or one add-on subscription since `since`, newest first.
pub async fn list_in_period(
    pool: &SqlitePool,
    member_id: i64,
    subscription_id: Option<i64>,
    since: DateTime<Utc>,
) -> Result<Vec<FreezeHistoryRecord>, sqlx::Error> {
    match subscription_id {
        Some(sid) => {
            sqlx::query_as::<_, FreezeHistoryRecord>(&format!(
                "{} WHERE kind = 'addon' AND subscription_id = ? \
                   AND julianday(start_date) >= julianday(?) ORDER BY start_date DESC",
                SELECT
            ))
            .bind(sid)
            .bind(since)
            .fetch_all(pool)
            .await
        }
        None => {
            sqlx::query_as::<_, FreezeHistoryRecord>(&format!(
                "{} WHERE kind = 'membership' AND member_id = ? \
                   AND julianday(start_date) >= julianday(?) ORDER BY start_date DESC",
                SELECT
            ))
            .bind(member_id)
            .bind(since)
            .fetch_all(pool)
            .await
        }
    }
}

/// Days a freeze has taken so far: to its end, or to now while it is still on.
pub fn days_used(r: &FreezeHistoryRecord, now: DateTime<Utc>) -> i64 {
    let end = r.ended_at.unwrap_or(now);
    (end - r.start_date).num_days().max(0)
}
