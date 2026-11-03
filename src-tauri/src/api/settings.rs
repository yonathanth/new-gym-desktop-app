use tauri::State;

use crate::service::settings::{
    get_settings, update_attendance_session_timeout, update_calendar, update_gym_name,
    update_trainer_add_on_default, update_registration_fee_default, SettingsError, SystemSettingsDto,
    UpdateAttendanceSessionTimeoutInput, UpdateCalendarInput, UpdateGymNameInput,
    UpdateTrainerAddOnDefaultInput, UpdateRegistrationFeeDefaultInput,
    update_group_assign_enabled, UpdateGroupAssignInput,
    update_relink_enabled, UpdateRelinkInput,
};
use crate::service::ServiceContext;
use super::error::ApiError;
use crate::api::error::require_admin;
use crate::service::audit;

impl From<SettingsError> for ApiError {
    fn from(e: SettingsError) -> Self {
        match e {
            SettingsError::Validation(m) => ApiError::Validation(m),
            SettingsError::Database => ApiError::Database("Database error".to_string()),
        }
    }
}

#[tauri::command]
pub async fn api_settings_get(
    svc: State<'_, ServiceContext>,
) -> Result<SystemSettingsDto, ApiError> {
    get_settings(&svc.repo).await.map_err(ApiError::from)
}

#[tauri::command]
pub async fn api_settings_update_calendar(
    svc: State<'_, ServiceContext>,
    input: UpdateCalendarInput,
) -> Result<SystemSettingsDto, ApiError> {
    crate::api::error::require_perm(&svc, "settings.manage")?;
    let updated = update_calendar(&svc.repo, input)
        .await
        .map_err(ApiError::from)?;
    audit::log(&svc, audit::AREA_SETTINGS, "update", "system_settings", 1, "Changed calendar system").await;
    Ok(updated)
}

#[tauri::command]
pub async fn api_settings_update_gym_name(
    svc: State<'_, ServiceContext>,
    input: UpdateGymNameInput,
) -> Result<SystemSettingsDto, ApiError> {
    crate::api::error::require_perm(&svc, "settings.manage")?;
    let updated = update_gym_name(&svc.repo, input)
        .await
        .map_err(ApiError::from)?;
    audit::log(&svc, audit::AREA_SETTINGS, "update", "system_settings", 1, "Changed gym name").await;
    Ok(updated)
}

#[tauri::command]
pub async fn api_settings_update_attendance_session_timeout(
    svc: State<'_, ServiceContext>,
    input: UpdateAttendanceSessionTimeoutInput,
) -> Result<SystemSettingsDto, ApiError> {
    crate::api::error::require_perm(&svc, "settings.manage")?;
    let updated = update_attendance_session_timeout(&svc.repo, input)
        .await
        .map_err(ApiError::from)?;
    audit::log(&svc, audit::AREA_SETTINGS, "update", "system_settings", 1, "Changed attendance session timeout").await;
    Ok(updated)
}

#[tauri::command]
pub async fn api_settings_update_trainer_add_on_default(
    svc: State<'_, ServiceContext>,
    input: UpdateTrainerAddOnDefaultInput,
) -> Result<SystemSettingsDto, ApiError> {
    crate::api::error::require_perm(&svc, "settings.manage")?;
    let updated = update_trainer_add_on_default(&svc.repo, input)
        .await
        .map_err(ApiError::from)?;
    audit::log(&svc, audit::AREA_SETTINGS, "update", "system_settings", 1, "Changed default trainer add-on").await;
    Ok(updated)
}

#[tauri::command]
pub async fn api_settings_update_registration_fee_default(
    svc: State<'_, ServiceContext>,
    input: UpdateRegistrationFeeDefaultInput,
) -> Result<SystemSettingsDto, ApiError> {
    crate::api::error::require_perm(&svc, "settings.manage")?;
    let updated = update_registration_fee_default(&svc.repo, input)
        .await
        .map_err(ApiError::from)?;
    audit::log(&svc, audit::AREA_SETTINGS, "update", "system_settings", 1, "Changed default registration fee").await;
    Ok(updated)
}

/// Managers decide whether members already registered may be grouped. The feature
/// itself is then open to every role, which is why the switch is not.
#[tauri::command]
pub async fn api_settings_update_group_assign(
    svc: State<'_, ServiceContext>,
    input: UpdateGroupAssignInput,
) -> Result<SystemSettingsDto, ApiError> {
    require_admin(&svc)?;
    let enabled = input.group_assign_enabled;
    let updated = update_group_assign_enabled(&svc.repo, input)
        .await
        .map_err(ApiError::from)?;
    audit::record(
        &svc,
        audit::Entry {
            area: audit::AREA_SETTINGS,
            action: "status_change",
            entity_type: Some("system_settings"),
            entity_id: Some(1),
            summary: format!(
                "{} grouping of existing members",
                if enabled { "Enabled" } else { "Disabled" }
            ),
            detail: Some(serde_json::json!({ "group_assign_enabled": enabled })),
        },
    )
    .await;
    Ok(updated)
}

/// Managers only: whether "Relink all" is offered on the terminal audit page.
#[tauri::command]
pub async fn api_settings_update_relink(
    svc: State<'_, ServiceContext>,
    input: UpdateRelinkInput,
) -> Result<SystemSettingsDto, ApiError> {
    require_admin(&svc)?;
    let enabled = input.relink_enabled;
    let updated = update_relink_enabled(&svc.repo, input)
        .await
        .map_err(ApiError::from)?;
    audit::record(
        &svc,
        audit::Entry {
            area: audit::AREA_SETTINGS,
            action: "status_change",
            entity_type: Some("system_settings"),
            entity_id: Some(1),
            summary: format!("{} Relink all on the terminal audit page", if enabled { "Enabled" } else { "Disabled" }),
            detail: Some(serde_json::json!({ "relink_enabled": enabled })),
        },
    )
    .await;
    Ok(updated)
}
