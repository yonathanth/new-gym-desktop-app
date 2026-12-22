use tauri::State;

use crate::service::analytics::{
    get_overall_stats, get_analytics, get_member_distribution_by_status, get_member_distribution_by_service, get_attendance_chart, get_overall_stats_for_period, get_hourly_attendance_chart,
    AnalyticsParams, OverallStatsDto, AnalyticsDataDto, AnalyticsError, StatusSliceDto, ServiceSliceDto, AttendanceParams, HourlyAttendanceParams, TimeCountDto,
};
use crate::service::ServiceContext;
use super::error::ApiError;

impl From<AnalyticsError> for ApiError {
    fn from(e: AnalyticsError) -> Self {
        match e {
            AnalyticsError::Validation(msg) => ApiError::Validation(msg),
            AnalyticsError::Database => ApiError::Database("Database error".to_string()),
        }
    }
}

#[tauri::command]
pub async fn api_analytics_overall_stats(
    svc: State<'_, ServiceContext>,
) -> Result<OverallStatsDto, ApiError> {
    crate::api::error::require_perm(&svc, "analytics.view")?;
    get_overall_stats(&svc.repo).await.map_err(ApiError::from)
}

#[tauri::command]
pub async fn api_analytics_get(
    svc: State<'_, ServiceContext>,
    params: AnalyticsParams,
) -> Result<AnalyticsDataDto, ApiError> {
    crate::api::error::require_perm(&svc, "analytics.view")?;
    get_analytics(&svc.repo, params).await.map_err(ApiError::from)
}

#[tauri::command]
pub async fn api_analytics_member_distribution_status(
    svc: State<'_, ServiceContext>,
) -> Result<Vec<StatusSliceDto>, ApiError> {
    crate::api::error::require_perm(&svc, "analytics.view")?;
    get_member_distribution_by_status(&svc.repo).await.map_err(ApiError::from)
}

#[tauri::command]
pub async fn api_analytics_member_distribution_service(
    svc: State<'_, ServiceContext>,
) -> Result<Vec<ServiceSliceDto>, ApiError> {
    crate::api::error::require_perm(&svc, "analytics.view")?;
    get_member_distribution_by_service(&svc.repo).await.map_err(ApiError::from)
}

#[tauri::command]
pub async fn api_analytics_attendance(
    svc: State<'_, ServiceContext>,
    params: AttendanceParams,
) -> Result<Vec<TimeCountDto>, ApiError> {
    crate::api::error::require_perm(&svc, "analytics.view")?;
    get_attendance_chart(&svc.repo, params).await.map_err(ApiError::from)
}

#[tauri::command]
pub async fn api_analytics_overall_for_period(
    svc: State<'_, ServiceContext>,
    period: String,
) -> Result<OverallStatsDto, ApiError> {
    crate::api::error::require_perm(&svc, "analytics.view")?;
    get_overall_stats_for_period(&svc.repo, period).await.map_err(ApiError::from)
}

#[tauri::command]
pub async fn api_analytics_hourly_attendance(
    svc: State<'_, ServiceContext>,
    params: HourlyAttendanceParams,
) -> Result<Vec<TimeCountDto>, ApiError> {
    crate::api::error::require_perm(&svc, "analytics.view")?;
    get_hourly_attendance_chart(&svc.repo, params).await.map_err(ApiError::from)
}



/// The Analytics dashboard for one date range (local `YYYY-MM-DD`, inclusive),
/// with the same-length period before it for comparison.
#[tauri::command]
pub async fn api_analytics_dashboard(
    svc: tauri::State<'_, crate::service::ServiceContext>,
    from: String,
    to: String,
) -> Result<serde_json::Value, crate::api::error::ApiError> {
    crate::api::error::require_perm(&svc, "analytics.view")?;
    let parse = |s: &str| {
        chrono::NaiveDate::parse_from_str(s.trim(), "%Y-%m-%d")
            .map_err(|_| crate::api::error::ApiError::Validation(format!("Invalid date '{}'", s)))
    };
    let (from, to) = (parse(&from)?, parse(&to)?);
    if (to - from).num_days().abs() > 800 {
        return Err(crate::api::error::ApiError::Validation("Pick a range of at most two years".into()));
    }
    crate::service::dashboard::dashboard(&svc.repo, from, to)
        .await
        .map_err(|e| crate::api::error::ApiError::Database(e.to_string()))
}

/// One page of members who joined (`kind = "new"`) or renewed (`kind = "renewed"`)
/// in a date range, for the Analytics page's member-movement lists.
#[tauri::command]
pub async fn api_analytics_people(
    svc: tauri::State<'_, crate::service::ServiceContext>,
    kind: String,
    from: String,
    to: String,
    q: Option<String>,
    plan: Option<i64>,
    source: Option<String>,
    page: Option<i64>,
    page_size: Option<i64>,
) -> Result<serde_json::Value, crate::api::error::ApiError> {
    crate::api::error::require_perm(&svc, "analytics.view")?;
    let parse = |s: &str| {
        chrono::NaiveDate::parse_from_str(s.trim(), "%Y-%m-%d")
            .map_err(|_| crate::api::error::ApiError::Validation(format!("Invalid date '{}'", s)))
    };
    if kind != "new" && kind != "renewed" {
        return Err(crate::api::error::ApiError::Validation("kind must be 'new' or 'renewed'".into()));
    }
    let (from, to) = (parse(&from)?, parse(&to)?);
    crate::service::dashboard::people(&svc.repo, &kind, from, to, q.as_deref(), plan, source.as_deref(), page.unwrap_or(1), page_size.unwrap_or(20))
        .await
        .map_err(|e| crate::api::error::ApiError::Database(e.to_string()))
}
