use crate::service::ServiceContext;
use base64::Engine;
use once_cell::sync::Lazy;
use std::io::Write;
use std::sync::Mutex;
use tauri::{AppHandle, Emitter, State};

#[tauri::command]
pub async fn api_fingerprint_enroll_request(
    app: tauri::AppHandle,
    _svc: State<'_, ServiceContext>,
) -> Result<bool, String> {
    let ok = crate::service::FingerprintManagerHandle::request_enroll();
    if ok {
        let _ = app.emit("fingerprint:prompt", true);
    }
    Ok(ok)
}

#[tauri::command]
pub async fn api_fingerprint_start() -> Result<bool, String> {
    if let Some(stdin_arc) = crate::service::FP_STDIN.get() {
        if let Some(ref mut sin) = *stdin_arc.lock().map_err(|_| "lock_error".to_string())? {
            let msg = serde_json::json!({"type":"start"});
            let line = serde_json::to_string(&msg).unwrap();
            writeln!(sin, "{}", line).map_err(|e| e.to_string())?;
            return Ok(true);
        }
    }
    Err("not_ready".into())
}

#[tauri::command]
pub async fn api_fingerprint_stop() -> Result<bool, String> {
    if let Some(stdin_arc) = crate::service::FP_STDIN.get() {
        if let Some(ref mut sin) = *stdin_arc.lock().map_err(|_| "lock_error".to_string())? {
            let msg = serde_json::json!({"type":"stop"});
            let line = serde_json::to_string(&msg).unwrap();
            writeln!(sin, "{}", line).map_err(|e| e.to_string())?;
            return Ok(true);
        }
    }
    Err("not_ready".into())
}

#[tauri::command]
pub async fn api_fingerprint_health() -> Result<serde_json::Value, String> {
    if let Some(stdin_arc) = crate::service::FP_STDIN.get() {
        if let Some(ref mut sin) = *stdin_arc.lock().map_err(|_| "lock_error".to_string())? {
            let msg = serde_json::json!({"type":"health"});
            let line = serde_json::to_string(&msg).unwrap();
            let _ = writeln!(sin, "{}", line).map_err(|e| e.to_string())?;
        }
    }
    // Return last known status; sidecar also emits a health line asynchronously
    crate::api::fingerprint_status_get().await
}

#[tauri::command]
pub async fn api_fingerprint_is_ready() -> Result<bool, String> {
    Ok(crate::service::FP_STDIN
        .get()
        .and_then(|arc| arc.lock().ok())
        .and_then(|mut o| o.as_mut().map(|_| ()))
        .is_some())
}

#[tauri::command]
pub async fn api_fingerprint_debug_ping(app: tauri::AppHandle) -> Result<bool, String> {
    let _ = app.emit("fingerprint:ready", serde_json::json!({"mode":"test"}));
    Ok(true)
}

#[tauri::command]
pub async fn api_fingerprint_reload_templates(
    svc: State<'_, ServiceContext>,
) -> Result<String, String> {
    let member_rows =
        match crate::repository::member::list_active_member_templates(&svc.repo.pool).await {
            Ok(r) => r,
            Err(e) => {
                log::error!("Failed to load member templates: {:?}", e);
                return Err(format!("Failed to load member templates: {}", e));
            }
        };
    let staff_rows = match crate::repository::staff::list_staff_templates(&svc.repo.pool).await {
        Ok(r) => r,
        Err(e) => {
            log::warn!("Failed to load staff templates: {}", e);
            vec![]
        }
    };

    let mut all_items: Vec<serde_json::Value> =
        Vec::with_capacity(member_rows.len() + staff_rows.len());
    for r in &member_rows {
        let b64 = base64::engine::general_purpose::STANDARD.encode(&r.fingerprint_template);
        all_items.push(serde_json::json!({"id": r.id, "kind": "member", "template": b64}));
    }
    for r in &staff_rows {
        let b64 = base64::engine::general_purpose::STANDARD.encode(&r.fingerprint_template);
        all_items.push(serde_json::json!({"id": r.id, "kind": "staff", "template": b64}));
    }
    log::info!(
        "Reloading {} member + {} staff templates (total: {})",
        member_rows.len(),
        staff_rows.len(),
        all_items.len()
    );

    if let Some(stdin_arc) = crate::service::FP_STDIN.get() {
        if let Some(ref mut sin) = *stdin_arc.lock().map_err(|_| "lock_error".to_string())? {
            let total_sent = all_items.len();
            let msg = serde_json::json!({"type":"reload","items": all_items});
            let line = serde_json::to_string(&msg).unwrap();
            writeln!(sin, "{}", line).map_err(|e| e.to_string())?;
            log::info!("Sent {} templates to sidecar", total_sent);
            return Ok(format!(
                "Sent {} templates (members + staff) to sidecar",
                total_sent
            ));
        }
    }
    Err("Sidecar not available".into())
}

#[tauri::command]
pub async fn api_fingerprint_retry_device(
    app: AppHandle,
    svc: State<'_, ServiceContext>,
) -> Result<bool, String> {
    // Serialize retries to avoid overlapping respawns.
    static RETRY_LOCK: Lazy<Mutex<()>> = Lazy::new(|| Mutex::new(()));
    {
        let _lock = RETRY_LOCK.lock().unwrap();
        // Kill existing sidecar instance while holding the lock
        if let Some(child_arc) = crate::service::SIDECAR_CHILD.get() {
            if let Ok(mut guard) = child_arc.lock() {
                if let Some(mut child) = guard.take() {
                    let _ = child.kill();
                    let _ = child.wait();
                }
            }
        }
        // Clear FP_STDIN handle so new spawn reinitializes it
        if let Some(stdin_arc) = crate::service::FP_STDIN.get() {
            if let Ok(mut guard) = stdin_arc.lock() {
                *guard = None;
            }
        }
        // _lock dropped here before we await
    }

    // Respawn the sidecar cleanly
    log::info!("Retry requested: respawning fingerprint sidecar");
    crate::service::FingerprintManagerHandle::spawn_and_load_templates(&app, &svc.repo).await;
    Ok(true)
}
