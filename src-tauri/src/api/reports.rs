use tauri::State;

use crate::service::reports::{build_financial_reports, ReportSegmentInput, ReportTableDto, ReportsError};
use crate::service::ServiceContext;
use super::error::ApiError;

impl From<ReportsError> for ApiError {
    fn from(e: ReportsError) -> Self {
        match e {
            ReportsError::Validation(msg) => ApiError::Validation(msg),
            ReportsError::Database => ApiError::Database("Database error".to_string()),
        }
    }
}

#[tauri::command]
pub async fn api_reports_financial_tables(
    svc: State<'_, ServiceContext>,
    segments: Vec<ReportSegmentInput>,
) -> Result<Vec<ReportTableDto>, ApiError> {
    crate::api::error::require_perm(&svc, "reports.view")?;
    build_financial_reports(&svc.repo, segments)
        .await
        .map_err(ApiError::from)
}





