use tauri::State;

use crate::api::error::ApiError;
use crate::service::schedule::{
    self as service, CreateScheduleInput, CreateScheduleItemInput, DuplicateScheduleInput,
    ScheduleDto, ScheduleItemDto, UpdateScheduleInput, UpdateScheduleItemInput,
};
use crate::service::ServiceContext;

// ---------------------------------------------------------------------------
// Schedule Commands
// ---------------------------------------------------------------------------

#[tauri::command]
pub async fn api_schedule_list(
    svc: State<'_, ServiceContext>,
) -> Result<Vec<ScheduleDto>, ApiError> {
    service::list_schedules(&svc.repo)
        .await
        .map_err(ApiError::from)
}

#[tauri::command]
pub async fn api_schedule_get(
    svc: State<'_, ServiceContext>,
    id: i64,
) -> Result<ScheduleDto, ApiError> {
    service::get_schedule_by_id(&svc.repo, id)
        .await
        .map_err(ApiError::from)
}

#[tauri::command]
pub async fn api_schedule_get_main(
    svc: State<'_, ServiceContext>,
) -> Result<Option<ScheduleDto>, ApiError> {
    service::get_main_schedule(&svc.repo)
        .await
        .map_err(ApiError::from)
}

#[tauri::command]
pub async fn api_schedule_create(
    svc: State<'_, ServiceContext>,
    input: CreateScheduleInput,
) -> Result<ScheduleDto, ApiError> {
    service::create_schedule(&svc.repo, input)
        .await
        .map_err(ApiError::from)
}

#[tauri::command]
pub async fn api_schedule_update(
    svc: State<'_, ServiceContext>,
    id: i64,
    input: UpdateScheduleInput,
) -> Result<ScheduleDto, ApiError> {
    service::update_schedule(&svc.repo, id, input)
        .await
        .map_err(ApiError::from)
}

#[tauri::command]
pub async fn api_schedule_set_main(
    svc: State<'_, ServiceContext>,
    id: i64,
) -> Result<(), ApiError> {
    service::set_main_schedule(&svc.repo, id)
        .await
        .map_err(ApiError::from)
}

#[tauri::command]
pub async fn api_schedule_delete(
    svc: State<'_, ServiceContext>,
    id: i64,
) -> Result<(), ApiError> {
    service::delete_schedule(&svc.repo, id)
        .await
        .map_err(ApiError::from)
}

#[tauri::command]
pub async fn api_schedule_duplicate(
    svc: State<'_, ServiceContext>,
    source_id: i64,
    input: DuplicateScheduleInput,
) -> Result<ScheduleDto, ApiError> {
    service::duplicate_schedule(&svc.repo, source_id, input)
        .await
        .map_err(ApiError::from)
}

// ---------------------------------------------------------------------------
// Schedule Item Commands
// ---------------------------------------------------------------------------

#[tauri::command]
pub async fn api_schedule_item_list(
    svc: State<'_, ServiceContext>,
    schedule_id: i64,
    day_of_week: Option<i64>,
    time_period: Option<String>,
) -> Result<Vec<ScheduleItemDto>, ApiError> {
    service::list_schedule_items(&svc.repo, schedule_id, day_of_week, time_period)
        .await
        .map_err(ApiError::from)
}

#[tauri::command]
pub async fn api_schedule_item_create(
    svc: State<'_, ServiceContext>,
    input: CreateScheduleItemInput,
) -> Result<ScheduleItemDto, ApiError> {
    service::create_schedule_item(&svc.repo, input)
        .await
        .map_err(ApiError::from)
}

#[tauri::command]
pub async fn api_schedule_item_update(
    svc: State<'_, ServiceContext>,
    id: i64,
    input: UpdateScheduleItemInput,
) -> Result<ScheduleItemDto, ApiError> {
    service::update_schedule_item(&svc.repo, id, input)
        .await
        .map_err(ApiError::from)
}

#[tauri::command]
pub async fn api_schedule_item_delete(
    svc: State<'_, ServiceContext>,
    id: i64,
) -> Result<(), ApiError> {
    service::delete_schedule_item(&svc.repo, id)
        .await
        .map_err(ApiError::from)
}
