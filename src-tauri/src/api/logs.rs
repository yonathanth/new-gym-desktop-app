use serde::{Deserialize, Serialize};
use tauri::State;

use crate::logging::{AppLogger, LogEntry, LogReader};

/// The logs hold device traffic and error detail, and `clear_old` destroys the
/// record, so all of these are for administrators only.
fn require_admin(svc: &crate::service::ServiceContext) -> Result<(), String> {
    crate::api::error::require_admin(svc).map_err(|_| "This needs a manager account".to_string())
}

#[derive(Debug, Deserialize)]
pub struct LogParams {
    pub limit: Option<usize>,
    pub error_id: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct LogsResponse {
    pub logs: Vec<LogEntry>,
    pub total_count: usize,
}

#[derive(Debug, Serialize)]
pub struct LogStatsResponse {
    pub total_logs: usize,
    pub error_logs: usize,
    pub log_directory: String,
    pub recent_errors: Vec<LogEntry>,
}

#[tauri::command]
pub async fn api_logs_get_recent(
    svc: State<'_, crate::service::ServiceContext>,
    logger: State<'_, AppLogger>,
    params: Option<LogParams>,
) -> Result<LogsResponse, String> {
    require_admin(&svc)?;
    let limit = params.as_ref().and_then(|p| p.limit).unwrap_or(100);
    
    let reader = LogReader::new(logger.get_log_dir().clone());
    let logs = reader.get_recent_logs(limit).await
        .map_err(|e| format!("Failed to read logs: {}", e))?;
    
    Ok(LogsResponse {
        total_count: logs.len(),
        logs,
    })
}

#[tauri::command]
pub async fn api_logs_get_errors(
    svc: State<'_, crate::service::ServiceContext>,
    logger: State<'_, AppLogger>,
    params: Option<LogParams>,
) -> Result<LogsResponse, String> {
    require_admin(&svc)?;
    let limit = params.as_ref().and_then(|p| p.limit).unwrap_or(50);
    
    let reader = LogReader::new(logger.get_log_dir().clone());
    let logs = reader.get_error_logs(limit).await
        .map_err(|e| format!("Failed to read error logs: {}", e))?;
    
    Ok(LogsResponse {
        total_count: logs.len(),
        logs,
    })
}

#[tauri::command]
pub async fn api_logs_search_by_error_id(
    svc: State<'_, crate::service::ServiceContext>,
    logger: State<'_, AppLogger>,
    error_id: String,
) -> Result<LogsResponse, String> {
    require_admin(&svc)?;
    let reader = LogReader::new(logger.get_log_dir().clone());
    let logs = reader.search_logs_by_error_id(&error_id).await
        .map_err(|e| format!("Failed to search logs: {}", e))?;
    
    Ok(LogsResponse {
        total_count: logs.len(),
        logs,
    })
}

#[tauri::command]
pub async fn api_logs_get_stats(
    svc: State<'_, crate::service::ServiceContext>,
    logger: State<'_, AppLogger>,
) -> Result<LogStatsResponse, String> {
    require_admin(&svc)?;
    let reader = LogReader::new(logger.get_log_dir().clone());
    
    // Get recent logs to count
    let recent_logs = reader.get_recent_logs(1000).await
        .map_err(|e| format!("Failed to read logs for stats: {}", e))?;
    
    // Get recent errors
    let recent_errors = reader.get_error_logs(10).await
        .map_err(|e| format!("Failed to read error logs for stats: {}", e))?;
    
    let error_count = recent_logs.iter()
        .filter(|log| log.level.to_lowercase() == "error")
        .count();
    
    Ok(LogStatsResponse {
        total_logs: recent_logs.len(),
        error_logs: error_count,
        log_directory: logger.get_log_dir().to_string_lossy().to_string(),
        recent_errors,
    })
}

#[tauri::command]
pub async fn api_logs_clear_old(
    svc: State<'_, crate::service::ServiceContext>,
    logger: State<'_, AppLogger>,
    days_to_keep: Option<u32>,
) -> Result<String, String> {
    require_admin(&svc)?;
    let days = days_to_keep.unwrap_or(30);
    let reader = LogReader::new(logger.get_log_dir().clone());
    
    reader.cleanup_old_logs(days).await
        .map_err(|e| format!("Failed to cleanup logs: {}", e))
}
