use crate::api::error::ApiError;
use crate::service::device::{
    get_device_config, test_connection, update_device_config, DeviceConfig, DeviceConfigInput,
    DeviceConnectionTestResult, DeviceError,
};
use crate::service::ServiceContext;
use tauri::State;

#[tauri::command]
pub async fn api_device_config_get(
    svc: State<'_, ServiceContext>,
) -> Result<DeviceConfig, ApiError> {
    // Every signed-in screen reads the device kind and status, but only people who
    // can change the settings need the terminal's communication password back.
    crate::api::error::require_session(&svc)?;
    let mut cfg = get_device_config(&svc.repo).await.map_err(ApiError::from)?;
    if !svc.has_perm("devices.configure") {
        cfg.comm_key.clear();
    }
    Ok(cfg)
}

#[tauri::command]
#[allow(clippy::too_many_arguments)]
pub async fn api_device_config_update(
    svc: State<'_, ServiceContext>,
    name: String,
    kind: String,
    enabled: bool,
    transport: String,
    ip_address: Option<String>,
    port: Option<i64>,
    serial_number: Option<String>,
    comm_key: Option<String>,
    push_server_port: Option<i64>,
    unlock_duration_ms: Option<i64>,
) -> Result<DeviceConfig, ApiError> {
    crate::api::error::require_perm(&svc, "devices.configure")?;
    let before = get_device_config(&svc.repo).await.ok();
    let saved = update_device_config(
        &svc.repo,
        DeviceConfigInput {
            name,
            kind,
            enabled,
            transport,
            ip_address,
            port,
            serial_number,
            comm_key,
            push_server_port,
            unlock_duration_ms,
        },
    )
    .await
    .map_err(ApiError::from)?;
    let snap = |c: &DeviceConfig| {
        serde_json::json!({
            "name": c.name, "kind": c.kind, "enabled": c.enabled, "ip": c.ip_address,
            "port": c.port, "push_port": c.push_server_port, "unlock_ms": c.unlock_duration_ms,
        })
    };
    crate::service::audit::record(
        &svc,
        crate::service::audit::Entry {
            area: crate::service::audit::AREA_DEVICE,
            action: "update",
            entity_type: Some("device_terminal"),
            entity_id: Some(saved.id),
            summary: format!("Door device settings saved ({})", saved.name),
            detail: before.as_ref().and_then(|b| crate::service::audit::diff(&snap(b), &snap(&saved))),
        },
    )
    .await;
    Ok(saved)
}

/// Recent device activity, newest first. Backs the settings diagnostics panel so
/// commissioning does not require digging through rotating log files.
#[tauri::command]
pub async fn api_device_activity_log(
    svc: State<'_, ServiceContext>,
    limit: Option<usize>,
) -> Result<Vec<crate::service::device_log::DeviceLogEntry>, ApiError> {
    // Shown on the Access Device tab, which queue managers see too.
    if !svc.has_perm("devices.queue.manage") {
        crate::api::error::require_perm(&svc, "devices.configure")?;
    }
    Ok(crate::service::device_log::tail(limit.unwrap_or(150)))
}

/// Starts a raw TCP capture on a spare port.
///
/// Used when the activity log stays empty: it separates "nothing arrives" from
/// "something arrives but the HTTP layer rejects it", which look identical otherwise.
#[tauri::command]
pub async fn api_device_raw_capture_start(
    svc: State<'_, ServiceContext>,
    port: Option<u16>,
) -> Result<bool, ApiError> {
    crate::api::error::require_perm(&svc, "devices.configure")?;
    crate::service::device_diag::start(port.unwrap_or(8091))
        .map(|_| true)
        .map_err(ApiError::Business)
}

#[tauri::command]
pub async fn api_device_raw_capture_stop(svc: State<'_, ServiceContext>) -> Result<bool, ApiError> {
    crate::api::error::require_perm(&svc, "devices.configure")?;
    crate::service::device_diag::stop();
    Ok(true)
}

#[tauri::command]
pub async fn api_device_raw_capture_running() -> Result<bool, ApiError> {
    Ok(crate::service::device_diag::is_running())
}

/// This PC's LAN address, for typing into the terminal's cloud-server setting.
#[tauri::command]
pub async fn api_device_host_ip(
    svc: State<'_, ServiceContext>,
) -> Result<Option<String>, ApiError> {
    // Route toward the configured terminal rather than the internet: on a machine
    // with WiFi plus a dedicated link to the door, those are different adapters.
    let device_ip = crate::repository::device::get_primary(&svc.repo.pool)
        .await
        .map_err(|e| ApiError::Database(e.to_string()))?
        .and_then(|t| t.ip_address);
    Ok(crate::service::device::host_ip_for_device(device_ip.as_deref()))
}

/// Whether the PUSH listener actually bound its port.
#[tauri::command]
pub async fn api_device_listener_port() -> Result<Option<u16>, ApiError> {
    Ok(crate::service::device_push::listening_port())
}

#[tauri::command]
pub async fn api_device_test_connection(
    svc: State<'_, ServiceContext>,
) -> Result<DeviceConnectionTestResult, ApiError> {
    test_connection(&svc.repo).await.map_err(ApiError::from)
}

impl From<DeviceError> for ApiError {
    fn from(e: DeviceError) -> Self {
        match e {
            DeviceError::Validation(m) => {
                log::warn!("Device config validation error: {}", m);
                ApiError::Validation(m)
            }
            DeviceError::Database(m) => {
                log::error!("Device config database error: {}", m);
                ApiError::Database(m)
            }
        }
    }
}

/// Opens a short window in which the next unknown terminal that calls in is adopted
/// as this gym's terminal. Returns how many seconds the window lasts.
#[tauri::command]
pub async fn api_device_pairing_open(svc: State<'_, ServiceContext>) -> Result<u64, ApiError> {
    crate::api::error::require_perm(&svc, "devices.configure")?;
    crate::service::device_push::open_pairing();
    crate::service::audit::log(
        &svc,
        crate::service::audit::AREA_DEVICE,
        "pairing_open",
        "device_terminal",
        0,
        "Opened terminal pairing".to_string(),
    )
    .await;
    Ok(crate::service::device_push::PAIRING_WINDOW_SECS)
}
