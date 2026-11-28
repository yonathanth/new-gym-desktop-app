use crate::api::error::ApiError;
use crate::service::sync::{
    reset_for_new_site, same_site, sync_all, test_connection,
    SyncConnectionTestResult, SyncError, SyncResult,
};
use crate::service::ServiceContext;
use tauri::State;

#[tauri::command]
pub async fn api_sync_trigger(svc: State<'_, ServiceContext>) -> Result<SyncResult, ApiError> {
    sync_all(&svc.repo).await.map_err(ApiError::from)
}

/// Sends everything to the website again, for a website that lost or never had it.
#[tauri::command]
pub async fn api_sync_resend_all(svc: State<'_, ServiceContext>) -> Result<(), ApiError> {
    crate::api::error::require_perm(&svc, "settings.sync")?;
    reset_for_new_site(&svc.repo.pool)
        .await
        .map_err(|e| ApiError::Database(format!("Failed to queue everything again: {}", e)))?;
    crate::service::audit::record(
        &svc,
        crate::service::audit::Entry {
            area: crate::service::audit::AREA_SETTINGS,
            action: "update",
            entity_type: Some("system_settings"),
            entity_id: None,
            summary: "Queued all data to be sent to the website again".to_string(),
            detail: None,
        },
    )
    .await;
    Ok(())
}

#[tauri::command]
pub async fn api_sync_status(
    svc: State<'_, ServiceContext>,
) -> Result<serde_json::Value, ApiError> {
    use sqlx::Row;

    let row = sqlx::query(
        "SELECT last_successful_sync, last_attempted_sync, sync_in_progress, last_error
         FROM sync_state WHERE id = 1",
    )
    .fetch_optional(&svc.repo.pool)
    .await
    .map_err(|e| ApiError::Database(e.to_string()))?;

    if let Some(row) = row {
        Ok(serde_json::json!({
            "last_successful_sync": row.get::<Option<String>, _>(0),
            "last_attempted_sync": row.get::<Option<String>, _>(1),
            "sync_in_progress": row.get::<i64, _>(2) != 0,
            "last_error": row.get::<Option<String>, _>(3),
        }))
    } else {
        Ok(serde_json::json!({
            "last_successful_sync": null,
            "last_attempted_sync": null,
            "sync_in_progress": false,
            "last_error": null,
        }))
    }
}

#[tauri::command]
pub async fn api_sync_test_connection(
    svc: State<'_, ServiceContext>,
) -> Result<SyncConnectionTestResult, ApiError> {
    crate::api::error::require_perm(&svc, "settings.sync")?;
    test_connection(&svc.repo).await.map_err(ApiError::from)
}

/// The sync settings as the Settings page sees them. The website API key is never
/// sent back to the UI: `has_key` says whether one is saved, and the page sends a
/// key only when the user types a new one (a missing key leaves the saved one).
#[derive(serde::Serialize)]
pub struct SyncConfigView {
    pub enabled: bool,
    pub api_url: String,
    pub has_key: bool,
}

#[tauri::command]
pub async fn api_sync_config_get(svc: State<'_, ServiceContext>) -> Result<SyncConfigView, ApiError> {
    crate::api::error::require_perm(&svc, "settings.sync")?;
    let cfg = crate::service::sync::get_sync_config_raw(&svc.repo)
        .await
        .map_err(|e| ApiError::Database(e.to_string()))?;
    Ok(SyncConfigView {
        enabled: cfg.enabled,
        has_key: !cfg.api_key.trim().is_empty(),
        api_url: cfg.api_url,
    })
}

#[tauri::command]
pub async fn api_sync_config_update(
    svc: State<'_, ServiceContext>,
    enabled: bool,
    api_url: Option<String>,
    api_key: Option<String>,
) -> Result<(), ApiError> {
    crate::api::error::require_perm(&svc, "settings.sync")?;
    log::info!("Updating sync config: enabled={}", enabled);
    log::info!(
        "[SYNC] api_sync_config_update input: has_api_url={}, has_api_key={}, api_url_len={}, api_key_len={}",
        api_url.as_ref().map(|s| !s.is_empty()).unwrap_or(false),
        api_key.as_ref().map(|s| !s.is_empty()).unwrap_or(false),
        api_url.as_ref().map(|s| s.len()).unwrap_or(0),
        api_key.as_ref().map(|s| s.len()).unwrap_or(0)
    );

    if let Some(url) = api_url {
        let cleaned = url.trim().to_string();
        if !cleaned.is_empty() && !crate::service::sync::is_secure_url(&cleaned) {
            return Err(ApiError::Validation(
                "The sync API URL must start with https:// (the API key is sent with every request)".to_string(),
            ));
        }
        log::debug!("Updating sync API URL");
        let previous: Option<String> = sqlx::query_scalar(
            "SELECT sync_api_url FROM system_settings WHERE id = (SELECT id FROM system_settings LIMIT 1)",
        )
        .fetch_optional(&svc.repo.pool)
        .await
        .map_err(|e| ApiError::Database(format!("Failed to read API URL: {}", e)))?
        .flatten();
        // Another website has none of what was synced to the last one.
        let moving = previous
            .as_deref()
            .map_or(false, |old| !old.trim().is_empty() && !same_site(old, &cleaned));
        let result = sqlx::query(
            "UPDATE system_settings SET sync_api_url = ?, updated_at = CURRENT_TIMESTAMP WHERE id = (SELECT id FROM system_settings LIMIT 1)"
        )
            .bind(&cleaned)
            .execute(&svc.repo.pool)
            .await
            .map_err(|e| {
                log::error!("Failed to update sync API URL: {}", e);
                ApiError::Database(format!("Failed to update API URL: {}", e))
            })?;
        if result.rows_affected() == 0 {
            return Err(ApiError::Database(
                "Could not save sync API URL (system_settings row not found)".to_string(),
            ));
        }
        if moving {
            log::info!("[SYNC] Sync API URL changed to another website; everything will be sent again");
            reset_for_new_site(&svc.repo.pool)
                .await
                .map_err(|e| ApiError::Database(format!("Failed to prepare the new website's sync: {}", e)))?;
        }
    }

    if let Some(key) = api_key {
        let cleaned = key.trim().to_string();
        log::debug!("Updating sync API key");
        let result = sqlx::query(
            "UPDATE system_settings SET sync_api_key = ?, updated_at = CURRENT_TIMESTAMP WHERE id = (SELECT id FROM system_settings LIMIT 1)"
        )
            .bind(&cleaned)
            .execute(&svc.repo.pool)
            .await
            .map_err(|e| {
                log::error!("Failed to update sync API key: {}", e);
                ApiError::Database(format!("Failed to update API key: {}", e))
            })?;
        if result.rows_affected() == 0 {
            return Err(ApiError::Database(
                "Could not save sync API key (system_settings row not found)".to_string(),
            ));
        }
    }

    if enabled {
        // Validate persisted values before enabling sync.
        let row: Option<(Option<String>, Option<String>)> = sqlx::query_as(
            "SELECT sync_api_url, sync_api_key FROM system_settings WHERE id = (SELECT id FROM system_settings LIMIT 1)"
        )
        .fetch_optional(&svc.repo.pool)
        .await
        .map_err(|e| ApiError::Database(format!("Failed to validate sync settings: {}", e)))?;
        let (saved_url, saved_key) = row.ok_or_else(|| {
            ApiError::Database(
                "Could not validate sync settings (system_settings row not found)".to_string(),
            )
        })?;
        if saved_url.unwrap_or_default().trim().is_empty() {
            return Err(ApiError::Validation(
                "Sync API URL is required before enabling sync".to_string(),
            ));
        }
        if saved_key.unwrap_or_default().trim().is_empty() {
            return Err(ApiError::Validation(
                "Sync API key is required before enabling sync".to_string(),
            ));
        }
    }

    log::debug!("Updating sync enabled status to: {}", enabled);
    let result = sqlx::query(
        "UPDATE system_settings SET sync_enabled = ?, updated_at = CURRENT_TIMESTAMP WHERE id = (SELECT id FROM system_settings LIMIT 1)"
    )
        .bind(if enabled { 1i64 } else { 0i64 })
        .execute(&svc.repo.pool)
        .await
        .map_err(|e| {
            log::error!("Failed to update sync enabled status: {}", e);
            ApiError::Database(format!("Failed to update sync enabled status: {}", e))
        })?;
    if result.rows_affected() == 0 {
        return Err(ApiError::Database(
            "Could not save sync enabled status (system_settings row not found)".to_string(),
        ));
    }
    let post: Option<(i64, Option<String>, Option<String>, i64)> = sqlx::query_as(
        "SELECT id, sync_api_url, sync_api_key, sync_enabled FROM system_settings WHERE id = (SELECT id FROM system_settings LIMIT 1)"
    )
    .fetch_optional(&svc.repo.pool)
    .await
    .map_err(|e| ApiError::Database(format!("Failed to verify sync config after save: {}", e)))?;
    if let Some((id, url, key, enabled_flag)) = post {
        log::info!(
            "[SYNC] api_sync_config_update persisted: row_id={}, enabled={}, url_empty={}, key_empty={}, url_len={}, key_len={}",
            id,
            enabled_flag != 0,
            url.as_deref().unwrap_or("").trim().is_empty(),
            key.as_deref().unwrap_or("").trim().is_empty(),
            url.as_deref().unwrap_or("").len(),
            key.as_deref().unwrap_or("").len()
        );
    } else {
        log::warn!(
            "[SYNC] api_sync_config_update persisted: no system_settings row found after save"
        );
    }

    log::info!("Sync config updated successfully");
    Ok(())
}

impl From<SyncError> for ApiError {
    fn from(e: SyncError) -> Self {
        match e {
            SyncError::SyncDisabled => {
                log::debug!("Sync error: Sync is disabled");
                ApiError::Business("Sync is disabled".to_string())
            }
            SyncError::ConfigMissing(msg) => {
                log::error!("Sync error: Config missing - {}", msg);
                ApiError::Validation(msg)
            }
            SyncError::Network(msg) => {
                log::error!("Sync error: Network - {}", msg);
                ApiError::Network(msg)
            }
            SyncError::Database(msg) => {
                log::error!("Sync error: Database - {}", msg);
                ApiError::Database(msg)
            }
            SyncError::Validation(msg) => {
                log::error!("Sync error: Validation - {}", msg);
                ApiError::Validation(msg)
            }
        }
    }
}
