use tauri::State;

use crate::service::staff::{
    self as svc_staff,
    CreateStaffInput,
    StaffDto,
    StaffError,
    StaffListParams,
    StaffAttendanceRecordDto,
    StaffAttendanceDaysDto,
    UpdateStaffInput,
};
use crate::service::ServiceContext;
use super::error::ApiError;
use crate::service::audit;

impl From<StaffError> for ApiError {
    fn from(e: StaffError) -> Self {
        match e {
            StaffError::Validation(msg) => ApiError::Validation(msg),
            StaffError::NotFound => ApiError::NotFound,
            StaffError::Database => ApiError::Database("Database error".to_string()),
            StaffError::Late(expected) => ApiError::Validation(format!("You're late. Expected check-in by {}.", expected)),
        }
    }
}

#[tauri::command]
pub async fn api_staff_list(
    svc: State<'_, ServiceContext>,
    params: StaffListParams,
) -> Result<Vec<StaffDto>, ApiError> {
    crate::api::error::require_perm(&svc, "staff.view")?;
    svc_staff::list_staff(&svc.repo, params).await.map_err(ApiError::from)
}

#[tauri::command]
pub async fn api_staff_count(svc: State<'_, ServiceContext>, search: Option<String>) -> Result<i64, ApiError> {
    svc_staff::count_staff(&svc.repo, search).await.map_err(ApiError::from)
}

#[tauri::command]
pub async fn api_staff_get_by_id(svc: State<'_, ServiceContext>, id: i64) -> Result<StaffDto, ApiError> {
    crate::api::error::require_perm(&svc, "staff.view")?;
    svc_staff::get_staff_by_id(&svc.repo, id).await.map_err(ApiError::from)
}

#[tauri::command]
pub async fn api_staff_create(
    svc: State<'_, ServiceContext>,
    input: CreateStaffInput,
) -> Result<StaffDto, ApiError> {
    crate::api::error::require_perm(&svc, "staff.manage")?;
    let created = svc_staff::create_staff(&svc.repo, input)
        .await
        .map_err(ApiError::from)?;
    audit::log(
        &svc,
        audit::AREA_STAFF,
        "create",
        "staff",
        created.id,
        format!("Added staff {} (#{})", created.full_name, created.id),
    )
    .await;
    Ok(created)
}

#[tauri::command]
pub async fn api_staff_update(
    svc: State<'_, ServiceContext>,
    id: i64,
    input: UpdateStaffInput,
) -> Result<StaffDto, ApiError> {
    crate::api::error::require_perm(&svc, "staff.manage")?;
    let updated = svc_staff::update_staff(&svc.repo, id, input)
        .await
        .map_err(ApiError::from)?;
    audit::log(
        &svc,
        audit::AREA_STAFF,
        "update",
        "staff",
        id,
        format!("Edited staff {} (#{})", updated.full_name, id),
    )
    .await;
    Ok(updated)
}

/// Sets employment status: active, suspended or terminated.
///
/// Separate from the general update so revoking door access is a deliberate act
/// rather than a side effect of editing a phone number.
#[tauri::command]
pub async fn api_staff_set_status(
    svc: State<'_, ServiceContext>,
    id: i64,
    status: String,
) -> Result<StaffDto, ApiError> {
    crate::api::error::require_perm(&svc, "staff.manage")?;
    let updated = svc_staff::set_staff_status(&svc.repo, id, &status)
        .await
        .map_err(ApiError::from)?;
    // Worth its own entry: this is what takes someone's door access away.
    audit::log(
        &svc,
        audit::AREA_STAFF,
        "status_change",
        "staff",
        id,
        format!("Set staff {} (#{}) to {}", updated.full_name, id, status),
    )
    .await;
    Ok(updated)
}

#[tauri::command]
pub async fn api_staff_delete(svc: State<'_, ServiceContext>, id: i64) -> Result<(), ApiError> {
    crate::api::error::require_perm(&svc, "staff.delete")?;
    let before = svc_staff::get_staff_by_id(&svc.repo, id).await.ok();
    svc_staff::delete_staff(&svc.repo, id)
        .await
        .map_err(ApiError::from)?;
    audit::log(
        &svc,
        audit::AREA_STAFF,
        "delete",
        "staff",
        id,
        match before {
            Some(st) => format!("Deleted staff {} (#{})", st.full_name, id),
            None => format!("Deleted staff #{}", id),
        },
    )
    .await;
    Ok(())
}

#[tauri::command]
pub async fn api_staff_attendance_record_scan(
    svc: State<'_, ServiceContext>,
    staff_id: i64,
) -> Result<svc_staff::StaffScanResultDto, ApiError> {
    svc_staff::record_staff_scan(&svc.repo, staff_id).await.map_err(ApiError::from)
}

#[tauri::command]
pub async fn api_staff_attendance_list_by_staff_and_range(
    svc: State<'_, ServiceContext>,
    staff_id: i64,
    from_date: String,
    to_date: String,
) -> Result<Vec<StaffAttendanceRecordDto>, ApiError> {
    crate::api::error::require_perm(&svc, "staff.view")?;
    svc_staff::list_staff_attendance_by_staff_and_range(&svc.repo, staff_id, from_date, to_date)
        .await
        .map_err(ApiError::from)
}

#[tauri::command]
pub async fn api_staff_attendance_list_by_date(
    svc: State<'_, ServiceContext>,
    date: String,
) -> Result<Vec<StaffAttendanceRecordDto>, ApiError> {
    crate::api::error::require_perm(&svc, "staff.view")?;
    svc_staff::list_staff_attendance_by_date(&svc.repo, date).await.map_err(ApiError::from)
}

#[tauri::command]
pub async fn api_staff_attendance_days_in_range(
    svc: State<'_, ServiceContext>,
    staff_id: i64,
    from_date: String,
    to_date: String,
) -> Result<StaffAttendanceDaysDto, ApiError> {
    crate::api::error::require_perm(&svc, "staff.view")?;
    svc_staff::staff_attendance_days_in_range(&svc.repo, staff_id, from_date, to_date)
        .await
        .map_err(ApiError::from)
}
