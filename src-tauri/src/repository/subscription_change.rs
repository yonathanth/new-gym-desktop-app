//! Renewals paid ahead, add-on periods, and hand-made corrections to either.
//!
//! The three things that answer "where did this member's days come from": a payment
//! (a queued renewal or an add-on period, each linked to its transaction), or a
//! correction someone signed with a reason.

use chrono::{DateTime, Utc};
use serde::Serialize;
use sqlx::{FromRow, SqlitePool};

// ---------------------------------------------------------------------------
// Renewals paid ahead
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize, FromRow)]
pub struct QueuedPlan {
    pub member_id: i64,
    pub service_id: i64,
    pub service_name: String,
    pub period_days: i64,
    pub transaction_id: Option<i64>,
    pub trainer_transaction_id: Option<i64>,
    /// What was paid, while the payment is still on the books.
    pub amount_paid: Option<f64>,
    pub queued_by: Option<String>,
    pub created_at: DateTime<Utc>,
}

pub async fn queued_plan(pool: &SqlitePool, member_id: i64) -> Result<Option<QueuedPlan>, sqlx::Error> {
    sqlx::query_as::<_, QueuedPlan>(
        "SELECT q.member_id, q.service_id, s.name AS service_name, s.period AS period_days, \
                q.transaction_id, q.trainer_transaction_id, t.amount AS amount_paid, q.queued_by, q.created_at \
           FROM member_queued_plan q \
           JOIN service s ON s.id = q.service_id \
           LEFT JOIN \"transaction\" t ON t.id = q.transaction_id \
          WHERE q.member_id = ?",
    )
    .bind(member_id)
    .fetch_optional(pool)
    .await
}

pub async fn insert_queued_plan(
    pool: &SqlitePool,
    member_id: i64,
    service_id: i64,
    queued_by: Option<&str>,
) -> Result<(), sqlx::Error> {
    sqlx::query("INSERT INTO member_queued_plan (member_id, service_id, queued_by) VALUES (?, ?, ?)")
        .bind(member_id)
        .bind(service_id)
        .bind(queued_by)
        .execute(pool)
        .await?;
    Ok(())
}

pub async fn link_queued_payments(
    pool: &SqlitePool,
    member_id: i64,
    transaction_id: Option<i64>,
    trainer_transaction_id: Option<i64>,
) -> Result<(), sqlx::Error> {
    sqlx::query("UPDATE member_queued_plan SET transaction_id = ?, trainer_transaction_id = ? WHERE member_id = ?")
        .bind(transaction_id)
        .bind(trainer_transaction_id)
        .bind(member_id)
        .execute(pool)
        .await?;
    Ok(())
}

pub async fn delete_queued_plan(pool: &SqlitePool, member_id: i64) -> Result<u64, sqlx::Error> {
    Ok(sqlx::query("DELETE FROM member_queued_plan WHERE member_id = ?")
        .bind(member_id)
        .execute(pool)
        .await?
        .rows_affected())
}

/// Starts the queued period: the member moves onto it from `start`, with a fresh
/// visit count, and the renewal is taken off the queue. One transaction, so a member
/// is never left on the new plan with the renewal still waiting, or the reverse.
pub async fn start_queued_plan(
    pool: &SqlitePool,
    member_id: i64,
    service_id: i64,
    start: DateTime<Utc>,
    end: DateTime<Utc>,
) -> Result<bool, sqlx::Error> {
    let mut tx = pool.begin().await?;
    let gone = sqlx::query("DELETE FROM member_queued_plan WHERE member_id = ?")
        .bind(member_id)
        .execute(&mut *tx)
        .await?
        .rows_affected();
    if gone == 0 {
        // Someone else started or cancelled it first.
        return Ok(false);
    }
    sqlx::query(
        "UPDATE member SET status = 'active', service_id = ?, subscription_start_date = ?, \
                subscription_end_date = ?, subscription_used_count = 0, subscription_status = 'active', \
                updated_at = CURRENT_TIMESTAMP \
          WHERE id = ?",
    )
    .bind(service_id)
    .bind(start)
    .bind(end)
    .bind(member_id)
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(true)
}

/// Moves a payment's period to the dates it ended up covering. A renewal paid ahead
/// is booked against the period it was expected to cover; a freeze in between, or
/// visits running out early, moves when that period really began.
pub async fn set_transaction_period(
    pool: &SqlitePool,
    transaction_id: i64,
    start: DateTime<Utc>,
    end: DateTime<Utc>,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "UPDATE \"transaction\" SET subscription_period_start = ?, subscription_period_end = ?, \
                updated_at = CURRENT_TIMESTAMP WHERE id = ?",
    )
    .bind(start)
    .bind(end)
    .bind(transaction_id)
    .execute(pool)
    .await?;
    Ok(())
}

// ---------------------------------------------------------------------------
// Add-on periods
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize, FromRow)]
pub struct AddonPeriod {
    pub id: i64,
    pub subscription_id: i64,
    pub member_id: i64,
    pub additional_service_id: Option<i64>,
    pub service_name: String,
    pub variant_name: Option<String>,
    pub start_date: DateTime<Utc>,
    pub end_date: DateTime<Utc>,
    pub price_paid: f64,
    pub transaction_id: Option<i64>,
    pub created_at: DateTime<Utc>,
}

/// Records a period for an add-on subscription as the subscription row now stands,
/// from `start` to its end date. Logs rather than fails, like plan history: the
/// record must never stand in the way of the sale it describes.
pub async fn record_addon_period(
    pool: &SqlitePool,
    subscription_id: i64,
    start: DateTime<Utc>,
    price_paid: f64,
    transaction_id: Option<i64>,
) {
    let r = sqlx::query(
        "INSERT INTO member_addon_period (subscription_id, member_id, additional_service_id, service_name, \
                                          variant_name, start_date, end_date, price_paid, transaction_id) \
         SELECT s.id, s.member_id, s.additional_service_id, a.name, v.name, ?, s.end_date, ?, ? \
           FROM member_additional_subscription s \
           JOIN additional_service a ON a.id = s.additional_service_id \
           LEFT JOIN additional_service_variant v ON v.id = s.variant_id \
          WHERE s.id = ?",
    )
    .bind(start)
    .bind(price_paid)
    .bind(transaction_id)
    .bind(subscription_id)
    .execute(pool)
    .await;
    if let Err(e) = r {
        log::warn!("add-on period for subscription {} not recorded: {}", subscription_id, e);
    }
}

/// Takes back a subscription that was just sold, when its payment could not be saved.
pub async fn delete_addon_subscription(pool: &SqlitePool, subscription_id: i64) -> Result<(), sqlx::Error> {
    sqlx::query("DELETE FROM member_additional_subscription WHERE id = ?")
        .bind(subscription_id)
        .execute(pool)
        .await?;
    Ok(())
}

/// Sets an add-on's dates by hand. Its status follows: a subscription moved back into
/// date is active again, one moved out of date has expired. A frozen one stays frozen.
pub async fn set_addon_dates(
    pool: &SqlitePool,
    subscription_id: i64,
    start: DateTime<Utc>,
    end: DateTime<Utc>,
) -> Result<(), sqlx::Error> {
    let status_if_unfrozen = if end > Utc::now() { "active" } else { "expired" };
    sqlx::query(
        "UPDATE member_additional_subscription \
            SET start_date = ?, end_date = ?, \
                status = CASE WHEN frozen = 1 THEN status ELSE ? END, \
                updated_at = CURRENT_TIMESTAMP \
          WHERE id = ?",
    )
    .bind(start)
    .bind(end)
    .bind(status_if_unfrozen)
    .bind(subscription_id)
    .execute(pool)
    .await?;
    Ok(())
}

/// A member's add-on periods, newest first.
///
/// The latest period of each subscription reads its end from the subscription itself,
/// so a freeze pushing the end out or a correction shows here without every one of
/// those paths having to update this table too. Its start too, while it is the only
/// period: after a renewal the subscription's start belongs to the newest period.
pub async fn addon_periods_for_member(pool: &SqlitePool, member_id: i64) -> Result<Vec<AddonPeriod>, sqlx::Error> {
    sqlx::query_as::<_, AddonPeriod>(
        "SELECT p.id, p.subscription_id, p.member_id, p.additional_service_id, p.service_name, p.variant_name, \
                CASE WHEN p.id = f.id AND f.id = l.id THEN s.start_date ELSE p.start_date END AS start_date, \
                CASE WHEN p.id = l.id THEN s.end_date ELSE p.end_date END AS end_date, \
                p.price_paid, p.transaction_id, p.created_at \
           FROM member_addon_period p \
           JOIN member_additional_subscription s ON s.id = p.subscription_id \
           JOIN (SELECT subscription_id, MIN(id) AS id FROM member_addon_period GROUP BY subscription_id) f \
             ON f.subscription_id = p.subscription_id \
           JOIN (SELECT subscription_id, MAX(id) AS id FROM member_addon_period GROUP BY subscription_id) l \
             ON l.subscription_id = p.subscription_id \
          WHERE p.member_id = ? ORDER BY start_date DESC, p.id DESC",
    )
    .bind(member_id)
    .fetch_all(pool)
    .await
}

// ---------------------------------------------------------------------------
// Corrections
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize, FromRow)]
pub struct Correction {
    pub id: i64,
    pub member_id: i64,
    pub kind: String,
    pub subscription_id: Option<i64>,
    pub summary: String,
    pub reason: String,
    pub detail: Option<String>,
    pub corrected_by: Option<String>,
    pub created_at: DateTime<Utc>,
}

pub struct NewCorrection<'a> {
    pub member_id: i64,
    /// "plan" or "addon".
    pub kind: &'a str,
    pub subscription_id: Option<i64>,
    pub summary: String,
    pub reason: &'a str,
    pub detail: Option<serde_json::Value>,
    pub corrected_by: Option<&'a str>,
}

pub async fn record_correction(pool: &SqlitePool, c: NewCorrection<'_>) -> Result<(), sqlx::Error> {
    sqlx::query(
        "INSERT INTO subscription_correction (member_id, kind, subscription_id, summary, reason, detail, corrected_by) \
         VALUES (?, ?, ?, ?, ?, ?, ?)",
    )
    .bind(c.member_id)
    .bind(c.kind)
    .bind(c.subscription_id)
    .bind(&c.summary)
    .bind(c.reason)
    .bind(c.detail.map(|d| d.to_string()))
    .bind(c.corrected_by)
    .execute(pool)
    .await?;
    Ok(())
}

/// A member's corrections, newest first.
pub async fn corrections_for_member(pool: &SqlitePool, member_id: i64) -> Result<Vec<Correction>, sqlx::Error> {
    sqlx::query_as::<_, Correction>(
        "SELECT id, member_id, kind, subscription_id, summary, reason, detail, corrected_by, created_at \
           FROM subscription_correction WHERE member_id = ? ORDER BY created_at DESC, id DESC",
    )
    .bind(member_id)
    .fetch_all(pool)
    .await
}
