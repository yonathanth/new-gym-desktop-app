//! Payroll lives on the website: pay setup, revenue shares, calculation and paying.
//! This app collects what was paid (staff_payout_record) and books each payment as a
//! "Salaries & commissions" expense, which syncs to the website like any other. It also
//! captures who was assigned when each payment was made (payment_staff, synced), which
//! the website pays shares by, and runs the personal-training rule that makes a PT
//! add-on's trainer the member's.

use chrono::{Local, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use sqlx::{Row, SqlitePool};

use crate::repository::RepositoryContext;

#[derive(Debug, thiserror::Error)]
pub enum PayrollError {
    #[error("{0}")]
    Validation(String),
    #[error("not found")]
    NotFound,
    #[error("database: {0}")]
    Database(String),
}

impl From<sqlx::Error> for PayrollError {
    fn from(e: sqlx::Error) -> Self {
        PayrollError::Database(e.to_string())
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PayoutLine {
    /// base | deduction | commission
    pub kind: String,
    pub label: String,
    pub amount: f64,
}

/// A payout the website marked paid, as this app keeps it.
#[derive(Debug, Clone, Serialize)]
pub struct PaidPayout {
    pub id: i64,
    pub staff_id: i64,
    pub staff_name: String,
    pub period_start: String,
    pub period_last: String,
    pub calculated_amount: f64,
    pub lines: Vec<PayoutLine>,
    pub paid_amount: f64,
    pub paid_date: String,
    pub payment_method: Option<String>,
    pub note: Option<String>,
    pub paid_by_name: Option<String>,
    pub paid_at: Option<String>,
    /// The expense it is booked as, if any
    pub transaction_id: Option<i64>,
}

/// A paid payout as the website sends it. `paid: false` means the payment was undone
/// there, so the copy here goes.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WebPayout {
    pub id: i64,
    pub revision: i64,
    pub paid: bool,
    pub staff_local_id: i64,
    pub staff_name: String,
    pub period_start: String,
    pub period_last: String,
    #[serde(default)]
    pub calculated_amount: f64,
    #[serde(default)]
    pub lines: Vec<PayoutLine>,
    pub paid_amount: Option<f64>,
    pub paid_date: Option<String>,
    pub payment_method: Option<String>,
    pub note: Option<String>,
    pub paid_by_name: Option<String>,
    pub paid_at: Option<String>,
}

// ---- Paid payouts from the website -----------------------------------------------

/// Stores one payout from the website and books it as an expense, or, if the payment
/// was undone there, removes both. Applying the same revision again changes nothing.
pub async fn apply_web_payout(repo: &RepositoryContext, p: &WebPayout) -> Result<(), PayrollError> {
    let pool = &repo.pool;
    let (Some(amount), Some(date), true) = (p.paid_amount, p.paid_date.as_deref(), p.paid) else {
        let booked: Option<i64> = sqlx::query_scalar("SELECT transaction_id FROM staff_payout_record WHERE id = ?")
            .bind(p.id)
            .fetch_optional(pool)
            .await?
            .flatten();
        if let Some(tx) = booked {
            remove_expense(repo, tx).await?;
        }
        sqlx::query("DELETE FROM staff_payout_record WHERE id = ?").bind(p.id).execute(pool).await?;
        return Ok(());
    };
    sqlx::query(
        "INSERT INTO staff_payout_record (id, staff_id, staff_name, period_start, period_last, calculated_amount, lines,
                                          paid_amount, paid_date, payment_method, note, paid_by_name, paid_at, revision)
         VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)
         ON CONFLICT(id) DO UPDATE SET staff_id = excluded.staff_id, staff_name = excluded.staff_name,
           period_start = excluded.period_start, period_last = excluded.period_last,
           calculated_amount = excluded.calculated_amount, lines = excluded.lines, paid_amount = excluded.paid_amount,
           paid_date = excluded.paid_date, payment_method = excluded.payment_method, note = excluded.note,
           paid_by_name = excluded.paid_by_name, paid_at = excluded.paid_at, revision = excluded.revision,
           received_at = CURRENT_TIMESTAMP",
    )
    .bind(p.id)
    .bind(p.staff_local_id)
    .bind(&p.staff_name)
    .bind(&p.period_start)
    .bind(&p.period_last)
    .bind(p.calculated_amount)
    .bind(serde_json::to_string(&p.lines).unwrap_or_else(|_| "[]".into()))
    .bind(amount)
    .bind(date)
    .bind(&p.payment_method)
    .bind(&p.note)
    .bind(&p.paid_by_name)
    .bind(&p.paid_at)
    .bind(p.revision)
    .execute(pool)
    .await?;
    book_payout(repo, p.id).await
}

async fn remove_expense(repo: &RepositoryContext, transaction_id: i64) -> Result<(), PayrollError> {
    match crate::service::financial::delete_transaction(repo, transaction_id).await {
        Ok(()) | Err(crate::service::financial::FinancialError::NotFound) => Ok(()),
        Err(e) => Err(PayrollError::Database(e.to_string())),
    }
}

/// Makes one paid payout's expense match it: created, updated, or (paid nothing)
/// removed. The expense is dated the day it was paid.
pub async fn book_payout(repo: &RepositoryContext, id: i64) -> Result<(), PayrollError> {
    use crate::service::financial::{self, CreateTransactionInput, UpdateTransactionInput};
    let pool = &repo.pool;
    let Some(r) = sqlx::query(
        "SELECT staff_name, period_start, period_last, paid_amount, paid_date, payment_method, note, paid_by_name, transaction_id
           FROM staff_payout_record WHERE id = ?",
    )
    .bind(id)
    .fetch_optional(pool)
    .await?
    else {
        return Err(PayrollError::NotFound);
    };
    let staff_name: String = r.get(0);
    let amount = round2(r.get::<f64, _>(3));
    let paid_date: String = r.get(4);
    let method: Option<String> = r.get(5);
    let note: Option<String> = r.get(6);
    let paid_by: Option<String> = r.get(7);
    let booked: Option<i64> = r.get(8);
    let exists = match booked {
        Some(tx) => sqlx::query_scalar::<_, i64>("SELECT id FROM \"transaction\" WHERE id = ?")
            .bind(tx)
            .fetch_optional(pool)
            .await?
            .is_some(),
        None => false,
    };

    if amount <= 0.0 {
        if let (Some(tx), true) = (booked, exists) {
            remove_expense(repo, tx).await?;
        }
        sqlx::query("UPDATE staff_payout_record SET transaction_id = NULL WHERE id = ?").bind(id).execute(pool).await?;
        return Ok(());
    }

    let when = NaiveDate::parse_from_str(&paid_date, "%Y-%m-%d")
        .ok()
        .and_then(|d| d.and_hms_opt(12, 0, 0))
        .and_then(|d| d.and_local_timezone(Local).single())
        .map(|d| d.with_timezone(&Utc))
        .unwrap_or_else(Utc::now);
    let description = format!("Payout to {} for {} to {}", staff_name, r.get::<String, _>(1), r.get::<String, _>(2));
    let notes = format!(
        "Paid on the website{}{}",
        paid_by.map(|n| format!(" by {}", n)).unwrap_or_default(),
        note.map(|n| format!(": {}", n)).unwrap_or_default()
    );
    let category: Option<i64> = sqlx::query_scalar("SELECT id FROM expense_category WHERE name = 'Salaries & commissions'")
        .fetch_optional(pool)
        .await?;
    let method_id: Option<i64> = match method.as_deref().map(str::trim).filter(|m| !m.is_empty()) {
        Some(m) => sqlx::query_scalar("SELECT id FROM payment_method WHERE LOWER(name) = LOWER(?)")
            .bind(m)
            .fetch_optional(pool)
            .await?,
        None => None,
    };

    let tx = match (booked, exists) {
        (Some(tx), true) => {
            financial::update_transaction(
                repo,
                tx,
                UpdateTransactionInput {
                    transaction_type: None,
                    amount: Some(amount),
                    transaction_date: Some(when),
                    description: Some(description),
                    member_id: None,
                    service_id: None,
                    payment_method_id: None,
                    income_category_id: None,
                    payment_status: None,
                    subscription_period_start: None,
                    subscription_period_end: None,
                    expense_category_id: category,
                    vendor: Some(staff_name.clone()),
                    receipt_url: None,
                    notes: Some(notes),
                    reference_transaction_id: None,
                },
            )
            .await
            .map_err(|e| PayrollError::Database(e.to_string()))?;
            // The method may have been cleared, which an update leaves alone.
            sqlx::query("UPDATE \"transaction\" SET payment_method_id = ? WHERE id = ?")
                .bind(method_id)
                .bind(tx)
                .execute(pool)
                .await?;
            tx
        }
        _ => {
            financial::create_transaction(
                repo,
                CreateTransactionInput {
                    transaction_type: "expense".into(),
                    amount,
                    transaction_date: when,
                    description,
                    member_id: None,
                    service_id: None,
                    payment_method_id: method_id,
                    income_category_id: None,
                    payment_status: Some("paid".into()),
                    subscription_period_start: None,
                    subscription_period_end: None,
                    expense_category_id: category,
                    vendor: Some(staff_name),
                    receipt_url: None,
                    notes: Some(notes),
                    reference_transaction_id: None,
                    original_amount: None,
                    discount_amount: None,
                    discount_id: None,
                    discount_code: None,
                    additional_service_id: None,
                    usage_service_id: None,
                },
            )
            .await
            .map_err(|e| PayrollError::Database(e.to_string()))?
            .id
        }
    };
    sqlx::query("UPDATE staff_payout_record SET transaction_id = ? WHERE id = ?").bind(tx).bind(id).execute(pool).await?;
    Ok(())
}

/// Books paid payouts that have no expense yet (collected before payouts were booked,
/// or a booking that failed). One whose expense was deleted here by hand stays deleted.
pub async fn book_unbooked(repo: &RepositoryContext) -> Result<usize, PayrollError> {
    let ids: Vec<i64> =
        sqlx::query_scalar("SELECT id FROM staff_payout_record WHERE transaction_id IS NULL AND paid_amount > 0 ORDER BY id")
            .fetch_all(&repo.pool)
            .await?;
    for id in &ids {
        book_payout(repo, *id).await?;
    }
    Ok(ids.len())
}

fn round2(v: f64) -> f64 {
    (v * 100.0).round() / 100.0
}

/// Paid payouts, newest first; for one member of staff, or everyone.
pub async fn list_paid(pool: &SqlitePool, staff_id: Option<i64>) -> Result<Vec<PaidPayout>, PayrollError> {
    let rows = sqlx::query(
        "SELECT r.id, r.staff_id, COALESCE(s.full_name, r.staff_name), r.period_start, r.period_last, r.calculated_amount,
                r.lines, r.paid_amount, r.paid_date, r.payment_method, r.note, r.paid_by_name, r.paid_at, r.transaction_id
           FROM staff_payout_record r LEFT JOIN staff s ON s.id = r.staff_id
          WHERE (? IS NULL OR r.staff_id = ?)
          ORDER BY r.paid_date DESC, r.period_start DESC LIMIT 500",
    )
    .bind(staff_id)
    .bind(staff_id)
    .fetch_all(pool)
    .await?;
    Ok(rows
        .into_iter()
        .map(|r| PaidPayout {
            id: r.get(0),
            staff_id: r.get(1),
            staff_name: r.get(2),
            period_start: r.get(3),
            period_last: r.get(4),
            calculated_amount: r.get(5),
            lines: serde_json::from_str(&r.get::<String, _>(6)).unwrap_or_default(),
            paid_amount: r.get(7),
            paid_date: r.get(8),
            payment_method: r.get(9),
            note: r.get(10),
            paid_by_name: r.get(11),
            paid_at: r.get(12),
            transaction_id: r.get(13),
        })
        .collect())
}

/// Collects payouts paid (or un-paid) on the website since last time, books them as
/// expenses, and tells the website which revisions arrived. Returns how many changed.
pub async fn collect_paid(repo: &RepositoryContext) -> Result<usize, PayrollError> {
    let config = match crate::service::sync::get_sync_config(repo).await {
        Ok(c) => c,
        Err(_) => return Ok(0), // Sync is off: nothing to collect.
    };
    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(30))
        .build()
        .map_err(|e| PayrollError::Database(e.to_string()))?;
    let url = crate::service::sync::sync_api_url(&config.api_url, "payroll/paid/uncollected");
    let resp = client
        .get(&url)
        .header("Authorization", format!("Bearer {}", config.api_key))
        .header("X-API-Key", &config.api_key)
        .send()
        .await
        .map_err(|e| PayrollError::Database(format!("Could not reach the website: {}", e)))?;
    if !resp.status().is_success() {
        // A website without payroll yet: nothing to collect.
        return Ok(0);
    }
    let payouts: Vec<WebPayout> = resp.json().await.unwrap_or_default();
    let mut collected = Vec::new();
    for p in &payouts {
        match apply_web_payout(repo, p).await {
            Ok(()) => collected.push(serde_json::json!({ "id": p.id, "revision": p.revision })),
            Err(e) => log::warn!("[PAYROLL] Payout {} from the website not stored: {}", p.id, e),
        }
    }
    if let Err(e) = book_unbooked(repo).await {
        log::warn!("[PAYROLL] Booking paid payouts as expenses failed: {}", e);
    }
    if !collected.is_empty() {
        let ack_url = crate::service::sync::sync_api_url(&config.api_url, "payroll/paid/collected");
        let _ = client
            .post(&ack_url)
            .header("Authorization", format!("Bearer {}", config.api_key))
            .header("X-API-Key", &config.api_key)
            .json(&serde_json::json!({ "collected": collected }))
            .send()
            .await;
    }
    Ok(collected.len())
}

// ---- Personal-training add-ons and the member's trainer ---------------------------------

/// The active personal-training add-on that set a member's trainer, if any:
/// (subscription id, trainer staff id, end date).
pub async fn active_pt_lock(pool: &SqlitePool, member_id: i64) -> Result<Option<(i64, i64, String)>, PayrollError> {
    Ok(sqlx::query_as(
        "SELECT s.id, s.trainer_staff_id, s.end_date FROM member_additional_subscription s
           JOIN additional_service a ON a.id = s.additional_service_id
          WHERE s.member_id = ? AND a.category = 'personal_trainer' AND s.trainer_staff_id IS NOT NULL
            AND s.status IN ('active', 'frozen') AND julianday(s.end_date) >= julianday('now')
          ORDER BY s.id DESC LIMIT 1",
    )
    .bind(member_id)
    .fetch_optional(pool)
    .await?)
}

/// Before a personal-training add-on with this trainer starts: refused while another
/// one with a different trainer is still running.
pub async fn check_pt_trainer(pool: &SqlitePool, member_id: i64, trainer_staff_id: i64, except: Option<i64>) -> Result<(), PayrollError> {
    if let Some((id, trainer, end)) = active_pt_lock(pool, member_id).await? {
        if trainer != trainer_staff_id && Some(id) != except {
            return Err(PayrollError::Validation(format!(
                "This member already has personal training with another trainer until {}. Cancel that add-on first.",
                end.get(..10).unwrap_or(&end)
            )));
        }
    }
    Ok(())
}

/// A personal-training add-on makes its trainer the member's trainer.
pub async fn assign_pt_trainer(pool: &SqlitePool, member_id: i64, trainer_staff_id: i64, subscription_id: i64) -> Result<(), PayrollError> {
    sqlx::query("UPDATE member SET trainer_staff_id = ?, trainer_via_subscription_id = ? WHERE id = ?")
        .bind(trainer_staff_id)
        .bind(subscription_id)
        .bind(member_id)
        .execute(pool)
        .await?;
    Ok(())
}

/// Removes trainers that came from personal-training add-ons which have ended or
/// were cancelled. Returns how many members changed.
pub async fn release_ended_pt_trainers(pool: &SqlitePool) -> Result<u64, PayrollError> {
    let done = sqlx::query(
        "UPDATE member SET trainer_staff_id = NULL, trainer_via_subscription_id = NULL
          WHERE trainer_via_subscription_id IS NOT NULL
            AND NOT EXISTS (SELECT 1 FROM member_additional_subscription s
                             WHERE s.id = member.trainer_via_subscription_id
                               AND s.status IN ('active', 'frozen') AND julianday(s.end_date) >= julianday('now'))",
    )
    .execute(pool)
    .await?;
    Ok(done.rows_affected())
}

/// Every few minutes while the app is open: personal-training trainers that ended are
/// released, and payouts paid on the website collected.
pub async fn run_scheduler_loop(repo: RepositoryContext) {
    loop {
        if let Err(e) = release_ended_pt_trainers(&repo.pool).await {
            log::warn!("[PAYROLL] Releasing personal-training trainers failed: {}", e);
        }
        match collect_paid(&repo).await {
            Ok(n) if n > 0 => log::info!("[PAYROLL] Collected {} paid payout(s) from the website", n),
            Ok(_) => {}
            Err(e) => log::debug!("[PAYROLL] Paid payouts not collected: {}", e),
        }
        tokio::time::sleep(std::time::Duration::from_secs(600)).await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn web(id: i64, revision: i64, paid: bool, amount: f64) -> WebPayout {
        WebPayout {
            id,
            revision,
            paid,
            staff_local_id: 1,
            staff_name: "Hana".into(),
            period_start: "2026-09-01".into(),
            period_last: "2026-09-30".into(),
            calculated_amount: 5000.0,
            lines: vec![PayoutLine { kind: "base".into(), label: "Base pay".into(), amount: 5000.0 }],
            paid_amount: paid.then_some(amount),
            paid_date: paid.then(|| "2026-10-02".to_string()),
            payment_method: Some("Cash".into()),
            note: None,
            paid_by_name: Some("Admin".into()),
            paid_at: None,
        }
    }

    #[test]
    fn paid_payouts_are_booked_as_expenses_changed_and_removed() {
        tokio::runtime::Runtime::new().unwrap().block_on(async {
            let pool = crate::db::test_pool().await;
            let repo = RepositoryContext { pool: pool.clone() };
            sqlx::query("INSERT INTO staff (id, full_name) VALUES (1, 'Hana')").execute(&pool).await.unwrap();
            let expenses = "SELECT t.amount, t.vendor, c.name, m.name FROM \"transaction\" t
                              LEFT JOIN expense_category c ON c.id = t.expense_category_id
                              LEFT JOIN payment_method m ON m.id = t.payment_method_id
                             WHERE t.transaction_type = 'expense'";

            apply_web_payout(&repo, &web(7, 1, true, 4800.0)).await.unwrap();
            apply_web_payout(&repo, &web(7, 1, true, 4800.0)).await.unwrap();
            let rows: Vec<(f64, String, Option<String>, Option<String>)> = sqlx::query_as(expenses).fetch_all(&pool).await.unwrap();
            assert_eq!(
                rows,
                vec![(4800.0, "Hana".into(), Some("Salaries & commissions".into()), Some("Cash".into()))],
                "booked once, under the payroll category"
            );
            let list = list_paid(&repo.pool, Some(1)).await.unwrap();
            assert_eq!((list.len(), list[0].transaction_id.is_some()), (1, true));

            let mut changed = web(7, 2, true, 5000.0);
            changed.payment_method = None;
            apply_web_payout(&repo, &changed).await.unwrap();
            let rows: Vec<(f64, String, Option<String>, Option<String>)> = sqlx::query_as(expenses).fetch_all(&pool).await.unwrap();
            assert_eq!(rows.len(), 1, "changed, not booked twice");
            assert_eq!((rows[0].0, rows[0].3.clone()), (5000.0, None));

            apply_web_payout(&repo, &web(7, 3, false, 0.0)).await.unwrap();
            assert!(list_paid(&pool, None).await.unwrap().is_empty(), "undone on the website");
            let left: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM \"transaction\"").fetch_one(&pool).await.unwrap();
            assert_eq!(left, 0, "and its expense removed");

            apply_web_payout(&repo, &web(8, 1, true, 0.0)).await.unwrap();
            let none: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM \"transaction\"").fetch_one(&pool).await.unwrap();
            assert_eq!(none, 0, "nothing paid, nothing booked");
        });
    }

    #[test]
    fn payouts_collected_before_booking_are_booked_once() {
        tokio::runtime::Runtime::new().unwrap().block_on(async {
            let pool = crate::db::test_pool().await;
            let repo = RepositoryContext { pool: pool.clone() };
            sqlx::query(
                "INSERT INTO staff_payout_record (id, staff_id, staff_name, period_start, period_last, paid_amount, paid_date)
                 VALUES (3, 1, 'Hana', '2026-09-01', '2026-09-30', 2500, '2026-10-01')",
            )
            .execute(&pool)
            .await
            .unwrap();
            assert_eq!(book_unbooked(&repo).await.unwrap(), 1);
            assert_eq!(book_unbooked(&repo).await.unwrap(), 0);
            let n: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM \"transaction\" WHERE transaction_type = 'expense'")
                .fetch_one(&pool)
                .await
                .unwrap();
            assert_eq!(n, 1);
        });
    }

    #[test]
    fn who_was_assigned_when_paid_is_synced() {
        tokio::runtime::Runtime::new().unwrap().block_on(async {
            let pool = crate::db::test_pool().await;
            for sql in [
                "INSERT INTO staff (id, full_name) VALUES (1, 'Hana')",
                "INSERT INTO service (id, name, period, price, category, usage_type, status) VALUES (1, 'Monthly', 30, 1000, 'gym', 'unlimited', 'active')",
                "INSERT INTO member (id, full_name, phone_number, subscription_start_date, subscription_end_date, subscription_status, status, service_id, trainer_staff_id)
                 VALUES (1, 'Abebe', '0911', '2026-10-01', '2026-10-31', 'active', 'active', 1, 1)",
                "INSERT INTO \"transaction\" (id, transaction_type, amount, transaction_date, description, member_id, service_id) VALUES (9, 'income', 1000, '2026-10-10 09:00:00', 'x', 1, 1)",
            ] {
                sqlx::query(sql).execute(&pool).await.unwrap();
            }
            let row: (Option<i64>, Option<String>) =
                sqlx::query_as("SELECT member_trainer_id, sync_status FROM payment_staff WHERE transaction_id = 9")
                    .fetch_one(&pool)
                    .await
                    .unwrap();
            assert_eq!(row, (Some(1), Some("pending".into())), "captured and waiting to be sent");
            assert!(crate::db::sync_triggers::RECORD_TABLES.contains(&"payment_staff"));
        });
    }

    #[test]
    fn personal_training_sets_locks_and_releases_the_trainer() {
        tokio::runtime::Runtime::new().unwrap().block_on(async {
            let pool = crate::db::test_pool().await;
            for sql in [
                "INSERT INTO staff (id, full_name) VALUES (1, 'Hana'), (2, 'Kebede')",
                "INSERT INTO service (id, name, period, price, category, usage_type, status) VALUES (1, 'Monthly', 30, 1000, 'gym', 'unlimited', 'active')",
                "INSERT INTO member (id, full_name, phone_number, subscription_start_date, subscription_end_date, subscription_status, status, service_id)
                 VALUES (1, 'Abebe', '0911', '2026-10-01', '2099-10-31', 'active', 'active', 1)",
                "INSERT INTO additional_service (id, name, category, price, status) VALUES (1, 'PT 1 month', 'personal_trainer', 2000, 'active')",
                "INSERT INTO member_additional_subscription (id, member_id, additional_service_id, start_date, end_date, status, trainer_staff_id)
                 VALUES (7, 1, 1, '2026-10-01', '2099-11-01', 'active', 1)",
            ] {
                sqlx::query(sql).execute(&pool).await.unwrap();
            }
            assign_pt_trainer(&pool, 1, 1, 7).await.unwrap();
            assert!(check_pt_trainer(&pool, 1, 2, None).await.is_err(), "a second trainer waits");
            assert!(check_pt_trainer(&pool, 1, 1, None).await.is_ok(), "the same trainer is fine");
            assert_eq!(active_pt_lock(&pool, 1).await.unwrap().map(|l| l.1), Some(1));

            assert_eq!(release_ended_pt_trainers(&pool).await.unwrap(), 0, "still running");
            sqlx::query("UPDATE member_additional_subscription SET status = 'canceled' WHERE id = 7").execute(&pool).await.unwrap();
            assert_eq!(release_ended_pt_trainers(&pool).await.unwrap(), 1);
            let trainer: Option<i64> = sqlx::query_scalar("SELECT trainer_staff_id FROM member WHERE id = 1").fetch_one(&pool).await.unwrap();
            assert_eq!(trainer, None, "removed when the add-on ends");
        });
    }
}
