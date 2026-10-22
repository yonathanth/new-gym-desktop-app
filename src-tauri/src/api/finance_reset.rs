//! Clearing the finance ledger so the gym can start fresh.
//!
//! Admin only, and only with the signed-in admin's own PIN. The screen exports the
//! records first and passes the highest id it exported; only records up to that id
//! are deleted, so anything recorded while the export was being saved survives.
//! Payment methods, categories, finance cuts and discounts are settings and stay.

use serde::Serialize;
use tauri::State;

use crate::api::error::{require_admin, ApiError};
use crate::service::financial::{get_transaction, TransactionDto};
use crate::service::{audit, user as user_svc, ServiceContext};

fn db(e: sqlx::Error) -> ApiError {
    ApiError::Database(e.to_string())
}

/// What a reset would remove, shown before anyone confirms.
#[derive(Debug, Serialize)]
pub struct FinanceResetSummary {
    pub count: i64,
    pub income_count: i64,
    pub expense_count: i64,
    pub reversal_count: i64,
    pub income_total: f64,
    pub expense_total: f64,
    pub first_date: Option<String>,
    pub last_date: Option<String>,
    /// The highest id right now; the reset deletes up to the id the export covered.
    pub max_id: Option<i64>,
}

/// Checks the PIN of whoever is signed in, without touching the session: a wrong
/// PIN here must not sign the admin out the way a failed login does.
async fn verify_own_pin(svc: &ServiceContext, pin: &str) -> Result<(), ApiError> {
    require_admin(svc)?;
    let session = svc
        .session()
        .ok_or_else(|| ApiError::Unauthorized("Sign in again to continue".into()))?;
    let ok = user_svc::authenticate(
        &svc.repo,
        user_svc::AuthenticateInput { username: session.username.clone(), pin: pin.to_string() },
    )
    .await
    .map(|u| u.id == session.user_id)
    .unwrap_or(false);
    if !ok {
        audit::record(
            svc,
            audit::Entry {
                area: audit::AREA_FINANCE,
                action: "login_failed",
                entity_type: None,
                entity_id: None,
                summary: "Wrong PIN when confirming a finance reset".into(),
                detail: None,
            },
        )
        .await;
        return Err(ApiError::Unauthorized("That PIN is not correct".into()));
    }
    Ok(())
}

#[tauri::command]
pub async fn api_finance_reset_summary(svc: State<'_, ServiceContext>) -> Result<FinanceResetSummary, ApiError> {
    require_admin(&svc)?;
    let row: (i64, i64, i64, i64, f64, f64, Option<String>, Option<String>, Option<i64>) = sqlx::query_as(
        "SELECT COUNT(*), \
                COALESCE(SUM(transaction_type = 'income'), 0), \
                COALESCE(SUM(transaction_type = 'expense'), 0), \
                COALESCE(SUM(transaction_type IN ('positive_return', 'negative_return')), 0), \
                CAST(COALESCE(SUM(CASE WHEN transaction_type = 'income' THEN amount END), 0) AS REAL), \
                CAST(COALESCE(SUM(CASE WHEN transaction_type = 'expense' THEN amount END), 0) AS REAL), \
                CAST(MIN(transaction_date) AS TEXT), CAST(MAX(transaction_date) AS TEXT), MAX(id) \
           FROM \"transaction\"",
    )
    .fetch_one(&svc.repo.pool)
    .await
    .map_err(db)?;
    Ok(FinanceResetSummary {
        count: row.0,
        income_count: row.1,
        expense_count: row.2,
        reversal_count: row.3,
        income_total: row.4,
        expense_total: row.5,
        first_date: row.6,
        last_date: row.7,
        max_id: row.8,
    })
}

/// Confirms the PIN before the export starts, so a typo is caught before the
/// save dialog rather than after.
#[tauri::command]
pub async fn api_finance_reset_verify_pin(svc: State<'_, ServiceContext>, pin: String) -> Result<(), ApiError> {
    verify_own_pin(&svc, &pin).await
}

/// Every finance record with names filled in, oldest first, for the export file.
#[tauri::command]
pub async fn api_finance_export_all(svc: State<'_, ServiceContext>) -> Result<Vec<TransactionDto>, ApiError> {
    require_admin(&svc)?;
    let ids: Vec<(i64,)> = sqlx::query_as("SELECT id FROM \"transaction\" ORDER BY id ASC")
        .fetch_all(&svc.repo.pool)
        .await
        .map_err(db)?;
    let mut out = Vec::with_capacity(ids.len());
    for (id,) in ids {
        out.push(get_transaction(&svc.repo, id).await.map_err(ApiError::from)?);
    }
    Ok(out)
}

/// Deletes every finance record up to `up_to_id` (the last one exported). Drop-in
/// records keep their history and simply lose the link to the deleted payment.
#[tauri::command]
pub async fn api_finance_reset(svc: State<'_, ServiceContext>, pin: String, up_to_id: i64) -> Result<u64, ApiError> {
    verify_own_pin(&svc, &pin).await?;
    let deleted = sqlx::query("DELETE FROM \"transaction\" WHERE id <= ?")
        .bind(up_to_id)
        .execute(&svc.repo.pool)
        .await
        .map_err(db)?
        .rows_affected();
    // Remembered so the finance page can say its records start here.
    let _ = crate::repository::settings::get_or_init(&svc.repo.pool).await;
    sqlx::query("UPDATE system_settings SET finance_cleared_at = ? WHERE id = (SELECT id FROM system_settings LIMIT 1)")
        .bind(chrono::Utc::now())
        .execute(&svc.repo.pool)
        .await
        .map_err(db)?;
    audit::record(
        &svc,
        audit::Entry {
            area: audit::AREA_FINANCE,
            action: "delete",
            entity_type: Some("transaction"),
            entity_id: None,
            summary: format!("Cleared all finance records ({} deleted, exported first)", deleted),
            detail: Some(serde_json::json!({ "deleted": deleted, "up_to_id": up_to_id })),
        },
    )
    .await;
    Ok(deleted)
}

/// Where the finance records on file begin: the earliest one, and when older ones were
/// last exported and cleared, if ever.
#[derive(Debug, Serialize)]
pub struct FinanceDataSince {
    pub first_date: Option<chrono::DateTime<chrono::Utc>>,
    pub cleared_at: Option<chrono::DateTime<chrono::Utc>>,
}

#[tauri::command]
pub async fn api_finance_data_since(svc: State<'_, ServiceContext>) -> Result<FinanceDataSince, ApiError> {
    let _ = crate::repository::settings::get_or_init(&svc.repo.pool).await.map_err(db)?;
    let (first_date,): (Option<chrono::DateTime<chrono::Utc>>,) =
        sqlx::query_as("SELECT MIN(transaction_date) FROM \"transaction\"")
            .fetch_one(&svc.repo.pool)
            .await
            .map_err(db)?;
    let (cleared_at,): (Option<chrono::DateTime<chrono::Utc>>,) =
        sqlx::query_as("SELECT finance_cleared_at FROM system_settings LIMIT 1")
            .fetch_one(&svc.repo.pool)
            .await
            .map_err(db)?;
    Ok(FinanceDataSince { first_date, cleared_at })
}
