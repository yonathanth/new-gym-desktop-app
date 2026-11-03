use tauri::State;

use super::error::{require_admin, ApiError};
use crate::service::payroll::{self, PaidPayout, PayrollError};
use crate::service::ServiceContext;

impl From<PayrollError> for ApiError {
    fn from(e: PayrollError) -> Self {
        match e {
            PayrollError::Validation(m) => ApiError::Validation(m),
            PayrollError::NotFound => ApiError::NotFound,
            PayrollError::Database(m) => ApiError::Database(m),
        }
    }
}

/// Payouts paid on the website: everyone's, or one member of staff's. Each is booked
/// as a "Salaries & commissions" expense when it is collected.
#[tauri::command]
pub async fn api_payroll_paid(svc: State<'_, ServiceContext>, staff_id: Option<i64>) -> Result<Vec<PaidPayout>, ApiError> {
    require_admin(&svc)?;
    Ok(payroll::list_paid(&svc.repo.pool, staff_id).await?)
}

/// Collects payouts paid on the website now instead of at the next check.
#[tauri::command]
pub async fn api_payroll_collect_paid(svc: State<'_, ServiceContext>) -> Result<usize, ApiError> {
    require_admin(&svc)?;
    Ok(payroll::collect_paid(&svc.repo).await?)
}
