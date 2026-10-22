use serde::Deserialize;
use tauri::State;

use crate::service::attendance::{self as svc_att, AttendanceResultDto, AttendanceError, AttendanceListParams, AttendanceListItemDto, AttendanceCountDto, AttendanceStatsParams, AttendanceStatsDto};
use crate::service::ServiceContext;
use super::error::ApiError;

impl From<AttendanceError> for ApiError {
    fn from(e: AttendanceError) -> Self {
        match e {
            AttendanceError::Validation(msg) => ApiError::Validation(msg),
            AttendanceError::NotFound => ApiError::NotFound,
            AttendanceError::Database => ApiError::Database("Database error".to_string()),
        }
    }
}

#[derive(Debug, Deserialize)]
pub struct CheckInByIdParams { pub member_id: i64 }

#[tauri::command]
pub async fn api_attendance_check_in_by_member_id(
    app: tauri::AppHandle,
    svc: State<'_, ServiceContext>,
    member_id: i64,
)
-> Result<AttendanceResultDto, ApiError> {
    svc_att::check_in_by_member_id(&svc.repo, Some(&app), member_id).await.map_err(ApiError::from)
}

#[tauri::command]
pub async fn api_attendance_list_by_date(
    svc: State<'_, ServiceContext>,
    params: AttendanceListParams,
)
-> Result<Vec<AttendanceListItemDto>, ApiError> {
    svc_att::list_attendance_by_date(&svc.repo, params).await.map_err(ApiError::from)
}

#[tauri::command]
pub async fn api_attendance_count_by_date(
    svc: State<'_, ServiceContext>,
    date: String,
    start_hour: Option<i64>,
    end_hour: Option<i64>,
    session_filter: Option<String>,
)
-> Result<AttendanceCountDto, ApiError> {
    svc_att::count_attendance_by_date(&svc.repo, date, start_hour, end_hour, session_filter)
        .await
        .map_err(ApiError::from)
}

#[tauri::command]
pub async fn api_attendance_stats_by_date(
    svc: State<'_, ServiceContext>,
    params: AttendanceStatsParams,
) -> Result<AttendanceStatsDto, ApiError> {
    svc_att::stats_by_date(&svc.repo, params).await.map_err(ApiError::from)
}


