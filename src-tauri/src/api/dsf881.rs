//! Settings commands for the DS-F881 terminals.

use crate::api::error::ApiError;
use crate::service::dsf881_terminals::{self, Dsf881TerminalInput, Dsf881Terminal, Dsf881TestResult};
use crate::service::ServiceContext;
use tauri::State;

#[tauri::command]
pub async fn api_dsf881_terminals_list(
    svc: State<'_, ServiceContext>,
) -> Result<Vec<Dsf881Terminal>, ApiError> {
    dsf881_terminals::list(&svc.repo).await.map_err(ApiError::from)
}

#[tauri::command]
pub async fn api_dsf881_terminal_save(
    svc: State<'_, ServiceContext>,
    id: Option<i64>,
    name: String,
    ip_address: String,
    port: Option<i64>,
    password: Option<String>,
) -> Result<Dsf881Terminal, ApiError> {
    crate::api::error::require_perm(&svc, "devices.configure")?;
    let is_new = id.is_none();
    let password_changed = password.as_deref().map(|p| !p.trim().is_empty()).unwrap_or(false);
    let saved = dsf881_terminals::save(
        &svc.repo,
        Dsf881TerminalInput {
            id,
            name,
            ip_address,
            port,
            password,
        },
    )
    .await
    .map_err(ApiError::from)?;

    crate::service::audit::record(
        &svc,
        crate::service::audit::Entry {
            area: crate::service::audit::AREA_DEVICE,
            action: if is_new { "create" } else { "update" },
            entity_type: Some("device_terminal"),
            entity_id: Some(saved.id),
            summary: format!(
                "DS-F881 terminal {} ({}){}",
                if is_new { "added" } else { "saved" },
                saved.name,
                if password_changed { ", password changed" } else { "" }
            ),
            detail: Some(serde_json::json!({ "ip": saved.ip_address, "port": saved.port })),
        },
    )
    .await;
    Ok(saved)
}

#[tauri::command]
pub async fn api_dsf881_terminal_remove(
    svc: State<'_, ServiceContext>,
    id: i64,
) -> Result<(), ApiError> {
    crate::api::error::require_perm(&svc, "devices.configure")?;
    dsf881_terminals::remove(&svc.repo, id)
        .await
        .map_err(ApiError::from)?;
    crate::service::audit::record(
        &svc,
        crate::service::audit::Entry {
            area: crate::service::audit::AREA_DEVICE,
            action: "delete",
            entity_type: Some("device_terminal"),
            entity_id: Some(id),
            summary: "DS-F881 terminal removed".to_string(),
            detail: None,
        },
    )
    .await;
    Ok(())
}

#[tauri::command]
pub async fn api_dsf881_terminal_test(
    svc: State<'_, ServiceContext>,
    id: i64,
) -> Result<Dsf881TestResult, ApiError> {
    dsf881_terminals::test(&svc.repo, id)
        .await
        .map_err(ApiError::from)
}

// --- people on the terminals ---------------------------------------------------------

use crate::service::dsf881_sync::{self, EnrollOutcome, SubjectAccess};

/// Which terminals hold this person, and with which access methods.
#[tauri::command]
pub async fn api_dsf881_subject_access(
    svc: State<'_, ServiceContext>,
    subject_type: String,
    subject_id: i64,
) -> Result<SubjectAccess, ApiError> {
    dsf881_sync::subject_access(&svc.repo, &subject_type, subject_id)
        .await
        .map_err(ApiError::from)
}

/// The photo a terminal holds of this person, or null. Read straight from the
/// terminals each time; nothing is stored.
#[tauri::command]
pub async fn api_dsf881_subject_photo(
    svc: State<'_, ServiceContext>,
    subject_type: String,
    subject_id: i64,
) -> Result<Option<dsf881_sync::SubjectPhoto>, ApiError> {
    dsf881_sync::subject_photo(&svc.repo, &subject_type, subject_id)
        .await
        .map_err(ApiError::from)
}

/// Captures a face or fingerprint at one terminal (the default one when none is
/// given) and copies it to the rest. Returns once the person has presented, or the
/// terminal gave up.
#[tauri::command]
pub async fn api_dsf881_enroll(
    app: tauri::AppHandle,
    svc: State<'_, ServiceContext>,
    subject_type: String,
    subject_id: i64,
    terminal_id: Option<i64>,
    method: String,
    finger_index: Option<i64>,
) -> Result<EnrollOutcome, ApiError> {
    let terminal_id = match terminal_id {
        Some(id) => id,
        None => dsf881_sync::default_terminal(&svc.repo)
            .await
            .map_err(|e| ApiError::Database(e.to_string()))?
            .map(|t| t.id)
            .ok_or_else(|| ApiError::Business("Add a terminal in Settings → Access Device first".to_string()))?,
    };
    let outcome = dsf881_sync::enroll(
        &svc.repo,
        Some(&app),
        &subject_type,
        subject_id,
        terminal_id,
        &method,
        finger_index.unwrap_or(0),
    )
    .await
    .map_err(ApiError::from)?;
    if outcome.ok {
        crate::service::audit::record(
            &svc,
            crate::service::audit::Entry {
                area: crate::service::audit::AREA_DEVICE,
                action: "enroll",
                entity_type: Some(match subject_type.as_str() {
                    "staff" => "staff",
                    // A visitor's pass: the entry is about the drop-in it was bought on.
                    crate::service::device_sync::SUBJECT_DAY_PASS => "service_usage",
                    _ => "member",
                }),
                entity_id: Some(subject_id),
                summary: outcome.message.clone(),
                detail: Some(serde_json::json!({ "method": method, "terminal_id": terminal_id })),
            },
        )
        .await;
    }
    Ok(outcome)
}

/// Sets a card number or PIN on every terminal.
#[tauri::command]
pub async fn api_dsf881_set_value(
    svc: State<'_, ServiceContext>,
    subject_type: String,
    subject_id: i64,
    method: String,
    value: String,
) -> Result<String, ApiError> {
    dsf881_sync::set_value_credential(&svc.repo, &subject_type, subject_id, &method, &value)
        .await
        .map_err(ApiError::from)
}

/// Removes one access method from every terminal.
#[tauri::command]
pub async fn api_dsf881_remove_credential(
    svc: State<'_, ServiceContext>,
    subject_type: String,
    subject_id: i64,
    method: String,
    finger_index: Option<i64>,
) -> Result<bool, ApiError> {
    let removed = dsf881_sync::remove_credential(
        &svc.repo,
        &subject_type,
        subject_id,
        &method,
        finger_index.unwrap_or(0),
    )
    .await
    .map_err(ApiError::from)?;
    crate::service::audit::record(
        &svc,
        crate::service::audit::Entry {
            area: crate::service::audit::AREA_DEVICE,
            action: "remove_credential",
            entity_type: Some(if subject_type == "staff" { "staff" } else { "member" }),
            entity_id: Some(subject_id),
            summary: format!("Removed {} from all terminals", method),
            detail: None,
        },
    )
    .await;
    Ok(removed)
}

/// Re-sends one person's record to every terminal now, clearing any stopped retries.
#[tauri::command]
pub async fn api_dsf881_resync_subject(
    svc: State<'_, ServiceContext>,
    subject_type: String,
    subject_id: i64,
) -> Result<(), ApiError> {
    let all = dsf881_sync::terminals(&svc.repo)
        .await
        .map_err(|e| ApiError::Database(e.to_string()))?;
    for t in all {
        dsf881_sync::retry_subject(&svc.repo, t.id, &subject_type, subject_id)
            .await
            .map_err(ApiError::from)?;
    }
    Ok(())
}

// --- terminals -----------------------------------------------------------------------

/// Makes one terminal the default for enrolment.
#[tauri::command]
pub async fn api_dsf881_set_enroll_default(
    svc: State<'_, ServiceContext>,
    id: i64,
) -> Result<(), ApiError> {
    crate::api::error::require_perm(&svc, "devices.configure")?;
    crate::repository::device::set_enroll_default(&svc.repo.pool, id, crate::service::device::KIND_DSF881)
        .await
        .map_err(|e| ApiError::Database(e.to_string()))
}

/// Queues everyone onto one terminal: for a terminal added later, replaced or reset.
#[tauri::command]
pub async fn api_dsf881_load_terminal(
    svc: State<'_, ServiceContext>,
    id: i64,
) -> Result<i64, ApiError> {
    crate::api::error::require_perm(&svc, "devices.configure")?;
    let count = dsf881_sync::load_terminal(&svc.repo, id)
        .await
        .map_err(ApiError::from)?;
    crate::service::audit::record(
        &svc,
        crate::service::audit::Entry {
            area: crate::service::audit::AREA_DEVICE,
            action: "load_terminal",
            entity_type: Some("device_terminal"),
            entity_id: Some(id),
            summary: format!("Queued {} people onto a DS-F881 terminal", count),
            detail: None,
        },
    )
    .await;
    Ok(count)
}

/// Opens one terminal's door. The actor comes from the session, never the caller.
#[tauri::command]
pub async fn api_dsf881_unlock(
    svc: State<'_, ServiceContext>,
    terminal_id: Option<i64>,
) -> Result<String, ApiError> {
    let actor_user_id = svc
        .session()
        .map(|s| s.user_id)
        .ok_or_else(|| ApiError::Unauthorized("Sign in to open the gate".to_string()))?;
    let name = dsf881_sync::unlock(&svc.repo, terminal_id, Some(actor_user_id))
        .await
        .map_err(ApiError::from)?;
    crate::service::audit::log(
        &svc,
        crate::service::audit::AREA_DEVICE,
        "unlock",
        "device_terminal",
        terminal_id.unwrap_or(0),
        &format!("Opened {} from the app", name),
    )
    .await;
    Ok(name)
}

// --- audit ---------------------------------------------------------------------------

/// Reads one terminal's users and compares them with what the app expects. Read only.
#[tauri::command]
pub async fn api_dsf881_audit(
    svc: State<'_, ServiceContext>,
    terminal_id: i64,
) -> Result<crate::service::dsf881_audit::AuditResult, ApiError> {
    crate::service::dsf881_audit::audit(&svc.repo, terminal_id)
        .await
        .map_err(ApiError::from)
}

/// Removes, from one terminal, a user nobody in the app is linked to, including users
/// added on the terminal itself. A manager's explicit action; always logged.
#[tauri::command]
pub async fn api_dsf881_remove_stray(
    svc: State<'_, ServiceContext>,
    terminal_id: i64,
    device_pin: String,
    name: Option<String>,
) -> Result<(), ApiError> {
    crate::api::error::require_perm(&svc, "devices.configure")?;
    crate::service::dsf881_audit::remove_stray(&svc.repo, terminal_id, &device_pin)
        .await
        .map_err(ApiError::from)?;
    let who = name.filter(|n| !n.trim().is_empty()).map(|n| format!(" ({})", n.trim())).unwrap_or_default();
    crate::service::audit::log(
        &svc,
        crate::service::audit::AREA_DEVICE,
        "remove_stray",
        "device_terminal",
        terminal_id,
        format!("Removed terminal user {}{} not linked to anyone in the app", device_pin, who),
    )
    .await;
    Ok(())
}

/// How day passes open the door.
#[derive(Debug, serde::Serialize)]
pub struct DayPassSettings {
    /// Hours after purchase that a day pass opens the door.
    pub hours: i64,
    /// Digits in a walk-in's door PIN: 4 or 6.
    pub pin_length: i64,
}

async fn day_pass_settings(svc: &ServiceContext) -> DayPassSettings {
    DayPassSettings {
        hours: crate::repository::settings::day_pass_access_hours(&svc.repo.pool).await,
        pin_length: crate::repository::settings::day_pass_pin_length(&svc.repo.pool).await as i64,
    }
}

#[tauri::command]
pub async fn api_day_pass_settings_get(svc: State<'_, ServiceContext>) -> Result<DayPassSettings, ApiError> {
    Ok(day_pass_settings(&svc).await)
}

/// Sets how long a day pass opens the door and how long its PIN is. Passes already
/// sold follow the new length too (each pass's end is worked out from when it was
/// bought); PINs already given keep their digits.
#[tauri::command]
pub async fn api_day_pass_settings_set(
    svc: State<'_, ServiceContext>,
    hours: i64,
    pin_length: i64,
) -> Result<DayPassSettings, ApiError> {
    crate::api::error::require_perm(&svc, "devices.configure")?;
    let max = crate::repository::settings::DAY_PASS_HOURS_MAX;
    if !(1..=max).contains(&hours) {
        return Err(ApiError::Validation(format!("A day pass runs between 1 and {} hours", max)));
    }
    if pin_length != 4 && pin_length != 6 {
        return Err(ApiError::Validation("A day pass PIN is 4 or 6 digits".to_string()));
    }
    let before = day_pass_settings(&svc).await;
    crate::repository::settings::update_day_pass_access_hours(&svc.repo.pool, hours)
        .await
        .map_err(|e| ApiError::Database(e.to_string()))?;
    crate::repository::settings::update_day_pass_pin_length(&svc.repo.pool, pin_length)
        .await
        .map_err(|e| ApiError::Database(e.to_string()))?;
    crate::service::audit::log(
        &svc,
        crate::service::audit::AREA_DEVICE,
        "settings",
        "system_settings",
        1,
        format!(
            "Day passes: {} to {} hours, {} to {}-digit PINs",
            before.hours, hours, before.pin_length, pin_length
        ),
    )
    .await;
    Ok(day_pass_settings(&svc).await)
}

/// Removals from DS-F881 terminals still waiting (terminal offline, or the removal
/// failed). Read only.
#[tauri::command]
pub async fn api_dsf881_pending_removals(
    svc: State<'_, ServiceContext>,
) -> Result<Vec<crate::service::dsf881_audit::PendingRemoval>, ApiError> {
    crate::service::dsf881_audit::pending_removals(&svc.repo)
        .await
        .map_err(ApiError::from)
}

/// Removes a user ID the app issued but no longer links to anyone, from one terminal.
#[tauri::command]
pub async fn api_dsf881_remove_unlinked(
    svc: State<'_, ServiceContext>,
    terminal_id: i64,
    device_pin: String,
) -> Result<(), ApiError> {
    crate::api::error::require_perm(&svc, "devices.configure")?;
    crate::service::dsf881_audit::remove_unlinked(&svc.repo, terminal_id, &device_pin)
        .await
        .map_err(ApiError::from)?;
    crate::service::audit::log(
        &svc,
        crate::service::audit::AREA_DEVICE,
        "remove_unlinked",
        "device_terminal",
        terminal_id,
        format!("Removed unlinked terminal user {}", device_pin),
    )
    .await;
    Ok(())
}
