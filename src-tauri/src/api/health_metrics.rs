use serde::Deserialize;
use tauri::State;

use crate::service::health_metrics::{
    create_health_metric, get_member_health_metric_history, get_member_latest_health_metrics,
    get_health_metric_standards_list, create_health_metric_standard, update_health_metric_standard,
    should_show_reminder, get_members_due_for_reminder,
    CreateHealthMetricInput, UpdateHealthMetricStandardInput, HealthMetricError,
    HealthMetricHistoryDto, HealthMetricWithStatusDto, HealthMetricStandardDto,
};
use crate::service::ServiceContext;
use super::error::ApiError;

impl From<HealthMetricError> for ApiError {
    fn from(e: HealthMetricError) -> Self {
        match e {
            HealthMetricError::Validation(msg) => ApiError::Validation(msg),
            HealthMetricError::NotFound => ApiError::NotFound,
            HealthMetricError::Database => ApiError::Database("Database error".to_string()),
        }
    }
}

#[tauri::command]
pub async fn api_health_metric_create(
    svc: State<'_, ServiceContext>,
    input: CreateHealthMetricInput,
) -> Result<HealthMetricHistoryDto, ApiError> {
    create_health_metric(&svc.repo, input).await.map_err(ApiError::from)
}

#[derive(Debug, Deserialize)]
pub struct GetHistoryParams {
    pub member_id: i64,
    pub limit: Option<i64>,
    pub offset: Option<i64>,
}

#[tauri::command]
pub async fn api_health_metric_get_history(
    svc: State<'_, ServiceContext>,
    params: GetHistoryParams,
) -> Result<Vec<HealthMetricHistoryDto>, ApiError> {
    get_member_health_metric_history(
        &svc.repo,
        params.member_id,
        params.limit,
        params.offset,
    )
    .await
    .map_err(ApiError::from)
}

#[tauri::command]
pub async fn api_health_metric_get_latest(
    svc: State<'_, ServiceContext>,
    member_id: i64,
) -> Result<Option<HealthMetricWithStatusDto>, ApiError> {
    get_member_latest_health_metrics(&svc.repo, member_id)
        .await
        .map_err(ApiError::from)
}

#[tauri::command]
pub async fn api_health_metric_standard_list(
    svc: State<'_, ServiceContext>,
) -> Result<Vec<HealthMetricStandardDto>, ApiError> {
    get_health_metric_standards_list(&svc.repo)
        .await
        .map_err(ApiError::from)
}

#[derive(Debug, Deserialize)]
pub struct CreateStandardParams {
    pub metric_name: String,
    pub input: UpdateHealthMetricStandardInput,
}

#[tauri::command]
pub async fn api_health_metric_standard_create(
    svc: State<'_, ServiceContext>,
    params: CreateStandardParams,
) -> Result<HealthMetricStandardDto, ApiError> {
    crate::api::error::require_perm(&svc, "settings.manage")?;
    create_health_metric_standard(&svc.repo, params.metric_name, params.input)
        .await
        .map_err(ApiError::from)
}

#[tauri::command]
pub async fn api_health_metric_standard_update(
    svc: State<'_, ServiceContext>,
    id: i64,
    input: UpdateHealthMetricStandardInput,
) -> Result<HealthMetricStandardDto, ApiError> {
    crate::api::error::require_perm(&svc, "settings.manage")?;
    update_health_metric_standard(&svc.repo, id, input)
        .await
        .map_err(ApiError::from)
}

#[tauri::command]
pub async fn api_health_metric_should_remind(
    svc: State<'_, ServiceContext>,
    member_id: i64,
    reminder_type: String,
) -> Result<bool, ApiError> {
    should_show_reminder(&svc.repo, member_id, &reminder_type)
        .await
        .map_err(ApiError::from)
}

#[tauri::command]
pub async fn api_health_metric_members_due_for_reminder(
    svc: State<'_, ServiceContext>,
    reminder_type: String,
) -> Result<Vec<i64>, ApiError> {
    get_members_due_for_reminder(&svc.repo, &reminder_type)
        .await
        .map_err(ApiError::from)
}






