//! Which plan each member was on, and from when to when.
//!
//! Written from the repository functions that start or change a membership period,
//! like freeze history, so no path (registration, activation, renewal, groups, edits,
//! unfreezing) can skip it.

use chrono::{DateTime, Utc};
use serde::Serialize;
use sqlx::{FromRow, SqlitePool};

#[derive(Debug, Clone, Serialize, FromRow)]
pub struct PlanHistoryRecord {
    pub id: i64,
    pub member_id: i64,
    pub service_id: Option<i64>,
    pub service_name: String,
    pub start_date: DateTime<Utc>,
    pub end_date: DateTime<Utc>,
    pub transaction_id: Option<i64>,
    /// What was paid for the period, when its payment is still on the books.
    pub amount_paid: Option<f64>,
    pub created_at: DateTime<Utc>,
}

/// How a change to the member row relates to the period already on record.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PeriodChange {
    /// A period started: registration, activation, renewal, a group starting.
    Started,
    /// The period on record was moved (a freeze extending it).
    Adjusted,
    /// The period on record was fixed by hand: wrong plan, wrong start. However far
    /// the dates move it is still the period that was paid for, so it is updated in
    /// place and keeps its payment.
    Corrected,
}

#[derive(FromRow)]
struct Current {
    service_id: Option<i64>,
    service_name: Option<String>,
    status: String,
    subscription_start_date: DateTime<Utc>,
    subscription_end_date: DateTime<Utc>,
}

#[derive(Debug, Clone, FromRow)]
pub struct LatestRow {
    pub id: i64,
    pub service_id: Option<i64>,
    pub service_name: String,
    pub start_date: DateTime<Utc>,
    pub end_date: DateTime<Utc>,
    pub transaction_id: Option<i64>,
    /// Value carried into the period that is not a payment: a plan change's credit.
    pub credit_value: f64,
}

pub async fn latest(pool: &SqlitePool, member_id: i64) -> Result<Option<LatestRow>, sqlx::Error> {
    sqlx::query_as::<_, LatestRow>(
        "SELECT id, service_id, service_name, start_date, end_date, transaction_id, credit_value \
           FROM member_plan_history WHERE member_id = ? ORDER BY id DESC LIMIT 1",
    )
    .bind(member_id)
    .fetch_optional(pool)
    .await
}

/// Brings the history in line with the member row as it now stands.
///
/// A member who is only pending has no period yet and records nothing. A period that
/// is the same plan on the same start day as the last one on record is that period,
/// whatever `change` says: its end date is updated rather than a second row added.
pub async fn record(pool: &SqlitePool, member_id: i64, change: PeriodChange) -> Result<(), sqlx::Error> {
    let cur = sqlx::query_as::<_, Current>(
        "SELECT m.service_id, s.name AS service_name, m.status, m.subscription_start_date, m.subscription_end_date \
           FROM member m LEFT JOIN service s ON s.id = m.service_id WHERE m.id = ?",
    )
    .bind(member_id)
    .fetch_optional(pool)
    .await?;
    let Some(cur) = cur else { return Ok(()) };
    let (Some(service_id), Some(name)) = (cur.service_id, cur.service_name) else { return Ok(()) };
    if cur.status == "pending" {
        return Ok(());
    }

    let last = latest(pool, member_id).await?;
    let same_period = last.as_ref().map_or(false, |l| {
        l.service_id == Some(service_id)
            && l.start_date.date_naive() == cur.subscription_start_date.date_naive()
    });
    // Moving the start past the end of the period on record starts another one; it
    // cannot be a correction of a period that had already run out.
    let change = match &last {
        Some(l) if change == PeriodChange::Adjusted && cur.subscription_start_date >= l.end_date => {
            PeriodChange::Started
        }
        _ => change,
    };

    match (last, same_period, change) {
        (Some(l), true, _)
        | (Some(l), false, PeriodChange::Adjusted)
        | (Some(l), false, PeriodChange::Corrected) => {
            sqlx::query(
                "UPDATE member_plan_history SET service_id = ?, service_name = ?, start_date = ?, end_date = ?, \
                        updated_at = CURRENT_TIMESTAMP WHERE id = ?",
            )
            .bind(service_id)
            .bind(&name)
            .bind(cur.subscription_start_date)
            .bind(cur.subscription_end_date)
            .bind(l.id)
            .execute(pool)
            .await?;
        }
        _ => {
            sqlx::query(
                "INSERT INTO member_plan_history (member_id, service_id, service_name, start_date, end_date) \
                 VALUES (?, ?, ?, ?, ?)",
            )
            .bind(member_id)
            .bind(service_id)
            .bind(&name)
            .bind(cur.subscription_start_date)
            .bind(cur.subscription_end_date)
            .execute(pool)
            .await?;
        }
    }
    Ok(())
}

/// Logs rather than fails: the history must never stand in the way of the change it
/// describes.
pub async fn record_quiet(pool: &SqlitePool, member_id: i64, change: PeriodChange) {
    if let Err(e) = record(pool, member_id, change).await {
        log::warn!("plan history for member {} not updated: {}", member_id, e);
    }
}

/// Links the payment for the member's latest period to that period.
pub async fn attach_payment(pool: &SqlitePool, member_id: i64, transaction_id: i64) {
    let r = sqlx::query(
        "UPDATE member_plan_history SET transaction_id = ? \
          WHERE id = (SELECT id FROM member_plan_history WHERE member_id = ? ORDER BY id DESC LIMIT 1) \
            AND transaction_id IS NULL",
    )
    .bind(transaction_id)
    .bind(member_id)
    .execute(pool)
    .await;
    if let Err(e) = r {
        log::warn!("plan history for member {}: payment {} not linked: {}", member_id, transaction_id, e);
    }
}

/// Puts the history back as it was when `before` was read, for a change that was undone.
pub async fn undo_to(pool: &SqlitePool, member_id: i64, before: Option<&LatestRow>) -> Result<(), sqlx::Error> {
    sqlx::query("DELETE FROM member_plan_history WHERE member_id = ? AND id > ?")
        .bind(member_id)
        .bind(before.map_or(0, |b| b.id))
        .execute(pool)
        .await?;
    if let Some(b) = before {
        sqlx::query(
            "UPDATE member_plan_history SET service_id = ?, service_name = ?, start_date = ?, end_date = ?, \
                    transaction_id = ?, credit_value = ? WHERE id = ?",
        )
        .bind(b.service_id)
        .bind(&b.service_name)
        .bind(b.start_date)
        .bind(b.end_date)
        .bind(b.transaction_id)
        .bind(b.credit_value)
        .bind(b.id)
        .execute(pool)
        .await?;
    }
    Ok(())
}

/// A member's periods, newest first.
pub async fn list_for_member(pool: &SqlitePool, member_id: i64) -> Result<Vec<PlanHistoryRecord>, sqlx::Error> {
    sqlx::query_as::<_, PlanHistoryRecord>(
        "SELECT h.id, h.member_id, h.service_id, h.service_name, h.start_date, h.end_date, h.transaction_id, \
                t.amount AS amount_paid, h.created_at \
           FROM member_plan_history h LEFT JOIN \"transaction\" t ON t.id = h.transaction_id \
          WHERE h.member_id = ? ORDER BY h.start_date DESC, h.id DESC",
    )
    .bind(member_id)
    .fetch_all(pool)
    .await
}
