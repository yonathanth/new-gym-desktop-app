//! Restricted-hours schedules (off-peak plans). See `service::access_schedule`.

use tauri::State;

use super::error::ApiError;
use crate::service::access_schedule::{self as sched, AccessScheduleDto, AccessScheduleError, AccessScheduleInput};
use crate::service::audit;
use crate::service::ServiceContext;

impl From<AccessScheduleError> for ApiError {
    fn from(e: AccessScheduleError) -> Self {
        match e {
            AccessScheduleError::Validation(m) => ApiError::Validation(m),
            AccessScheduleError::NotFound => ApiError::NotFound,
            AccessScheduleError::Database(m) => ApiError::Database(m),
        }
    }
}

#[tauri::command]
pub async fn api_access_schedule_list(svc: State<'_, ServiceContext>) -> Result<Vec<AccessScheduleDto>, ApiError> {
    crate::api::error::require_perm(&svc, "services.view")?;
    Ok(sched::list(&svc.repo).await?)
}

#[tauri::command]
pub async fn api_access_schedule_create(
    svc: State<'_, ServiceContext>,
    input: AccessScheduleInput,
) -> Result<AccessScheduleDto, ApiError> {
    crate::api::error::require_perm(&svc, "services.edit")?;
    let created = sched::create(&svc.repo, input).await?;
    audit::log(
        &svc,
        audit::AREA_SERVICE,
        "create",
        "access_schedule",
        created.id,
        format!("Added door hours '{}' ({})", created.name, created.summary),
    )
    .await;
    Ok(created)
}

#[tauri::command]
pub async fn api_access_schedule_update(
    svc: State<'_, ServiceContext>,
    id: i64,
    input: AccessScheduleInput,
) -> Result<AccessScheduleDto, ApiError> {
    crate::api::error::require_perm(&svc, "services.edit")?;
    let before = sched::get(&svc.repo, id).await?;
    let updated = sched::update(&svc.repo, id, input).await?;
    audit::log(
        &svc,
        audit::AREA_SERVICE,
        "update",
        "access_schedule",
        id,
        format!(
            "Changed door hours '{}' from {} to {}",
            updated.name, before.summary, updated.summary
        ),
    )
    .await;
    Ok(updated)
}

#[tauri::command]
pub async fn api_access_schedule_delete(svc: State<'_, ServiceContext>, id: i64) -> Result<(), ApiError> {
    crate::api::error::require_perm(&svc, "services.edit")?;
    let before = sched::get(&svc.repo, id).await?;
    sched::delete(&svc.repo, id).await?;
    audit::log(
        &svc,
        audit::AREA_SERVICE,
        "delete",
        "access_schedule",
        id,
        format!("Removed door hours '{}'", before.name),
    )
    .await;
    Ok(())
}

/// Re-sends everyone on the terminal whose plan uses these hours. Returns how many.
#[tauri::command]
pub async fn api_access_schedule_resend(svc: State<'_, ServiceContext>, id: i64) -> Result<usize, ApiError> {
    crate::api::error::require_perm(&svc, "services.edit")?;
    let s = sched::get(&svc.repo, id).await?;
    let count = sched::resend_members(&svc.repo, id).await?;
    audit::log(
        &svc,
        audit::AREA_SERVICE,
        "update",
        "access_schedule",
        id,
        format!("Re-sent {} people on door hours '{}' to the door terminal", count, s.name),
    )
    .await;
    Ok(count)
}

/// Puts a plan on restricted hours, or back on any hour with `schedule_id` null.
/// Returns how many people on the terminal were re-sent with the new hours.
#[tauri::command]
pub async fn api_service_set_access_schedule(
    svc: State<'_, ServiceContext>,
    service_id: i64,
    schedule_id: Option<i64>,
) -> Result<usize, ApiError> {
    crate::api::error::require_perm(&svc, "services.edit")?;
    let name = match schedule_id {
        Some(id) => Some(sched::get(&svc.repo, id).await?.name),
        None => None,
    };
    let resent = sched::set_for_service(&svc.repo, service_id, schedule_id).await?;
    audit::log(
        &svc,
        audit::AREA_SERVICE,
        "update",
        "service",
        service_id,
        match name {
            Some(n) => format!("Plan limited to door hours '{}'", n),
            None => "Plan set to any hour at the door".to_string(),
        },
    )
    .await;
    Ok(resent)
}
