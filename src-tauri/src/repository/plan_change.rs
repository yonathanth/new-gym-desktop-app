//! Mid-period plan changes: the admin's downgrade policy, the log of every change, and
//! the lookups that say what the current period is worth.

use chrono::{DateTime, Utc};
use serde::Serialize;
use sqlx::{FromRow, SqlitePool};

pub const DOWNGRADE_MODES: &[&str] = &["off", "days", "refund", "choice"];

pub async fn downgrade_mode(pool: &SqlitePool) -> Result<String, sqlx::Error> {
    let row: Option<(String,)> = sqlx::query_as("SELECT downgrade_mode FROM plan_change_policy WHERE id = 1")
        .fetch_optional(pool)
        .await?;
    Ok(row.map(|(m,)| m).unwrap_or_else(|| "off".to_string()))
}

pub async fn set_downgrade_mode(pool: &SqlitePool, mode: &str) -> Result<(), sqlx::Error> {
    sqlx::query(
        "INSERT INTO plan_change_policy (id, downgrade_mode, updated_at) VALUES (1, ?, CURRENT_TIMESTAMP) \
         ON CONFLICT(id) DO UPDATE SET downgrade_mode = excluded.downgrade_mode, updated_at = CURRENT_TIMESTAMP",
    )
    .bind(mode)
    .execute(pool)
    .await?;
    Ok(())
}

/// A payment (bound first) with everything that hangs off it: its reversals, the
/// records that undid those, their own reversals, and so on.
const PAYMENT_FAMILY: &str = "WITH RECURSIVE family(id) AS ( \
         SELECT id FROM \"transaction\" WHERE id = ? AND transaction_type = 'income' \
         UNION SELECT c.id FROM \"transaction\" c JOIN family f ON c.reference_transaction_id = f.id) ";

/// What a payment still holds once the returns against it are taken off, and any of
/// those that were undone are put back.
pub async fn net_of_returns(pool: &SqlitePool, transaction_id: i64) -> Result<Option<f64>, sqlx::Error> {
    let (held,): (Option<f64>,) = sqlx::query_as(&format!(
        "{PAYMENT_FAMILY} SELECT CAST(SUM(CASE WHEN t.transaction_type IN ('positive_return', 'negative_return') \
                THEN -t.amount ELSE t.amount END) AS REAL) \
           FROM \"transaction\" t WHERE t.id IN (SELECT id FROM family)",
    ))
    .bind(transaction_id)
    .fetch_one(pool)
    .await?;
    Ok(held)
}

/// The incomes that hold a payment's money, with what each can still take back: the
/// payment itself, and any record that undid a reversal of it.
/// (id, left, payment method, description)
pub async fn payment_parts(
    pool: &SqlitePool,
    transaction_id: i64,
) -> Result<Vec<(i64, f64, Option<i64>, String)>, sqlx::Error> {
    sqlx::query_as(&format!(
        "{PAYMENT_FAMILY} SELECT t.id, CAST(t.amount - COALESCE((SELECT SUM(r.amount) FROM \"transaction\" r \
                 WHERE r.reference_transaction_id = t.id \
                   AND r.transaction_type IN ('positive_return', 'negative_return')), 0) AS REAL), \
                t.payment_method_id, t.description \
           FROM \"transaction\" t WHERE t.id IN (SELECT id FROM family) AND t.transaction_type = 'income' ORDER BY t.id",
    ))
    .bind(transaction_id)
    .fetch_all(pool)
    .await
}

/// What the member's current period is worth, and where that figure came from.
///
/// The period on record carries it: any credit a plan change brought into it, plus
/// what its linked payment still holds after returns. Corrections to the plan or start
/// keep both, so a corrected period is worth what was paid for it.
///
/// A period with neither (a member who paid at registration and was activated later,
/// before payments were linked at activation) falls back to the newest plan payment
/// not linked to any period, taken around the time the period began. `None` when
/// nothing on record says what was paid.
pub async fn current_period_value(pool: &SqlitePool, member_id: i64) -> Result<Option<(f64, &'static str)>, sqlx::Error> {
    let Some(period) = crate::repository::plan_history::latest(pool, member_id).await? else {
        return Ok(None);
    };
    let paid = match period.transaction_id {
        Some(tx) => net_of_returns(pool, tx).await?.unwrap_or(0.0).max(0.0),
        None => 0.0,
    };
    if period.credit_value > 0.005 {
        return Ok(Some((period.credit_value + paid, "plan change")));
    }
    if period.transaction_id.is_some() {
        return Ok(Some((paid, "payment")));
    }
    if let Some(tx) = unlinked_plan_payment(pool, member_id, period.start_date, period.end_date).await? {
        if let Some(v) = net_of_returns(pool, tx).await? {
            return Ok(Some((v.max(0.0), "payment")));
        }
    }
    // Every period that is sold carries its payment, so a period without one, made
    // while a paid one was still running, was made by moving that one: a start date
    // pushed past its end, before corrections kept the period whole. What was paid for
    // that one is what this one is worth. Not for a free plan, which is worth nothing.
    let earlier: Option<(Option<i64>, f64)> = sqlx::query_as(
        "SELECT h.transaction_id, h.credit_value FROM member_plan_history h           WHERE h.member_id = ? AND h.id < ? AND (h.transaction_id IS NOT NULL OR h.credit_value > 0)             AND julianday(h.end_date) > julianday((SELECT created_at FROM member_plan_history WHERE id = ?))             AND COALESCE((SELECT s.price FROM service s                            JOIN member_plan_history c ON c.service_id = s.id WHERE c.id = ?), 0) > 0           ORDER BY h.id DESC LIMIT 1",
    )
    .bind(member_id)
    .bind(period.id)
    .bind(period.id)
    .bind(period.id)
    .fetch_optional(pool)
    .await?;
    if let Some((tx, credit)) = earlier {
        let paid = match tx {
            Some(t) => net_of_returns(pool, t).await?.unwrap_or(0.0).max(0.0),
            None => 0.0,
        };
        if credit + paid > 0.005 {
            return Ok(Some((credit + paid, if credit > 0.005 { "plan change" } else { "payment" })));
        }
    }
    Ok(None)
}

/// The newest plan payment for this member that no period claims, booked from a
/// couple of months before the period began up to its end.
pub async fn unlinked_plan_payment(
    pool: &SqlitePool,
    member_id: i64,
    start: DateTime<Utc>,
    end: DateTime<Utc>,
) -> Result<Option<i64>, sqlx::Error> {
    let row: Option<(i64,)> = sqlx::query_as(
        "SELECT t.id FROM \"transaction\" t \
          WHERE t.member_id = ? AND t.transaction_type = 'income' AND t.service_id IS NOT NULL \
            AND t.reference_transaction_id IS NULL \
            AND t.additional_service_id IS NULL AND t.usage_service_id IS NULL \
            AND COALESCE(t.payment_status, 'paid') NOT IN ('cancelled', 'refunded') \
            AND julianday(t.transaction_date) BETWEEN julianday(?) - 60 AND julianday(?) \
            AND NOT EXISTS (SELECT 1 FROM member_plan_history h WHERE h.transaction_id = t.id) \
            AND NOT EXISTS (SELECT 1 FROM member_queued_plan q WHERE q.transaction_id = t.id) \
          ORDER BY t.transaction_date DESC, t.id DESC LIMIT 1",
    )
    .bind(member_id)
    .bind(start)
    .bind(end)
    .fetch_optional(pool)
    .await?;
    Ok(row.map(|(id,)| id))
}

/// Sets what the period on record carries: the credit brought into it and, when
/// given, the payment it is linked to (replacing any link it had).
pub async fn set_latest_period_value(
    pool: &SqlitePool,
    member_id: i64,
    credit_value: f64,
    transaction_id: Option<i64>,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "UPDATE member_plan_history SET credit_value = ?, transaction_id = COALESCE(?, transaction_id), \
                updated_at = CURRENT_TIMESTAMP \
          WHERE id = (SELECT id FROM member_plan_history WHERE member_id = ? ORDER BY id DESC LIMIT 1)",
    )
    .bind(credit_value)
    .bind(transaction_id)
    .bind(member_id)
    .execute(pool)
    .await?;
    Ok(())
}

/// The member's plan payments that can still take a return, newest first, with how
/// much each can take. A refund is spread over these so no payment goes below zero.
pub async fn refundable_plan_payments(pool: &SqlitePool, member_id: i64) -> Result<Vec<(i64, f64, Option<i64>)>, sqlx::Error> {
    let rows: Vec<(i64, f64, Option<i64>)> = sqlx::query_as(
        "SELECT t.id, t.amount - COALESCE((SELECT SUM(r.amount) FROM \"transaction\" r \
                 WHERE r.reference_transaction_id = t.id \
                   AND r.transaction_type IN ('positive_return', 'negative_return')), 0) AS room, \
                t.payment_method_id \
           FROM \"transaction\" t \
          WHERE t.member_id = ? AND t.transaction_type = 'income' AND t.service_id IS NOT NULL \
            AND t.additional_service_id IS NULL AND t.usage_service_id IS NULL \
            AND COALESCE(t.payment_status, 'paid') NOT IN ('cancelled', 'refunded') \
          ORDER BY t.transaction_date DESC, t.id DESC",
    )
    .bind(member_id)
    .fetch_all(pool)
    .await?;
    Ok(rows.into_iter().filter(|(_, room, _)| *room > 0.005).collect())
}

/// Ends the period on record at `at`, for a plan replaced part way through.
pub async fn close_latest_period(pool: &SqlitePool, member_id: i64, at: DateTime<Utc>) -> Result<(), sqlx::Error> {
    sqlx::query(
        "UPDATE member_plan_history SET end_date = ?, updated_at = CURRENT_TIMESTAMP \
          WHERE id = (SELECT id FROM member_plan_history WHERE member_id = ? ORDER BY id DESC LIMIT 1)",
    )
    .bind(at)
    .bind(member_id)
    .execute(pool)
    .await?;
    Ok(())
}

/// Puts the member on the new plan from `start`. A plan started today begins with a
/// fresh visit count; one re-priced from the original start keeps the visits used.
pub async fn switch_plan(
    pool: &SqlitePool,
    member_id: i64,
    service_id: i64,
    start: DateTime<Utc>,
    end: DateTime<Utc>,
    reset_visits: bool,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "UPDATE member SET service_id = ?, subscription_start_date = ?, subscription_end_date = ?, \
                subscription_used_count = CASE WHEN ? THEN 0 ELSE subscription_used_count END, \
                status = 'active', subscription_status = 'active', \
                updated_at = CURRENT_TIMESTAMP \
          WHERE id = ?",
    )
    .bind(service_id)
    .bind(start)
    .bind(end)
    .bind(reset_visits)
    .bind(member_id)
    .execute(pool)
    .await?;
    Ok(())
}

#[derive(Debug, Clone, Serialize, FromRow)]
pub struct PlanChangeRecord {
    pub id: i64,
    pub member_id: i64,
    pub from_service_id: Option<i64>,
    pub from_service_name: String,
    pub to_service_id: Option<i64>,
    pub to_service_name: String,
    pub paid_basis: f64,
    pub unused_fraction: f64,
    pub credit: f64,
    pub new_charge: f64,
    pub settlement: String,
    pub amount_paid: f64,
    pub amount_refunded: f64,
    pub extra_days: i64,
    pub period_start: DateTime<Utc>,
    pub period_value: f64,
    pub transaction_id: Option<i64>,
    pub refund_transaction_id: Option<i64>,
    pub changed_by: Option<String>,
    pub created_at: DateTime<Utc>,
    /// "today" or "original".
    pub start_mode: String,
}

pub struct NewPlanChange<'a> {
    pub member_id: i64,
    pub from_service_id: i64,
    pub from_service_name: &'a str,
    pub to_service_id: i64,
    pub to_service_name: &'a str,
    pub paid_basis: f64,
    pub unused_fraction: f64,
    pub credit: f64,
    pub new_charge: f64,
    pub settlement: &'a str,
    pub amount_paid: f64,
    pub amount_refunded: f64,
    pub extra_days: i64,
    pub period_start: DateTime<Utc>,
    pub period_value: f64,
    pub transaction_id: Option<i64>,
    pub refund_transaction_id: Option<i64>,
    pub changed_by: Option<&'a str>,
    pub start_mode: &'a str,
}

pub async fn insert_plan_change(pool: &SqlitePool, c: NewPlanChange<'_>) -> Result<i64, sqlx::Error> {
    let r = sqlx::query(
        "INSERT INTO member_plan_change (member_id, from_service_id, from_service_name, to_service_id, to_service_name, \
                paid_basis, unused_fraction, credit, new_charge, settlement, amount_paid, amount_refunded, extra_days, \
                period_start, period_value, transaction_id, refund_transaction_id, changed_by, start_mode) \
         VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
    )
    .bind(c.member_id)
    .bind(c.from_service_id)
    .bind(c.from_service_name)
    .bind(c.to_service_id)
    .bind(c.to_service_name)
    .bind(c.paid_basis)
    .bind(c.unused_fraction)
    .bind(c.credit)
    .bind(c.new_charge)
    .bind(c.settlement)
    .bind(c.amount_paid)
    .bind(c.amount_refunded)
    .bind(c.extra_days)
    .bind(c.period_start)
    .bind(c.period_value)
    .bind(c.transaction_id)
    .bind(c.refund_transaction_id)
    .bind(c.changed_by)
    .bind(c.start_mode)
    .execute(pool)
    .await?;
    Ok(r.last_insert_rowid())
}

/// A member's plan changes, newest first.
pub async fn list_for_member(pool: &SqlitePool, member_id: i64) -> Result<Vec<PlanChangeRecord>, sqlx::Error> {
    sqlx::query_as::<_, PlanChangeRecord>(
        "SELECT id, member_id, from_service_id, from_service_name, to_service_id, to_service_name, paid_basis, \
                unused_fraction, credit, new_charge, settlement, amount_paid, amount_refunded, extra_days, \
                period_start, period_value, transaction_id, refund_transaction_id, changed_by, created_at, \
                start_mode \
           FROM member_plan_change WHERE member_id = ? ORDER BY created_at DESC, id DESC",
    )
    .bind(member_id)
    .fetch_all(pool)
    .await
}
