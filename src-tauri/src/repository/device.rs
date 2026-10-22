use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use sqlx::{FromRow, SqlitePool};

#[derive(Debug, Clone, Serialize, Deserialize, FromRow)]
pub struct DeviceTerminalRecord {
    pub id: i64,
    pub name: String,
    pub kind: String,
    pub enabled: i64,
    pub transport: String,
    pub ip_address: Option<String>,
    pub port: i64,
    pub serial_number: Option<String>,
    pub comm_key: Option<String>,
    pub push_server_port: i64,
    pub unlock_duration_ms: i64,
    pub last_seen_at: Option<DateTime<Utc>>,
    pub last_error: Option<String>,
    pub last_roster_query_at: Option<DateTime<Utc>>,
    /// Halts all outbound roster commands. Inbound scans keep working, because the
    /// terminal decides entry by itself and losing attendance would be worse.
    pub sync_paused: i64,
    /// Template version the terminal reported (~ZKFPVersion), echoed back on
    /// fingerprint write-backs because those uploads carry no version of their own.
    pub fp_version: Option<String>,
    pub is_primary: i64,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

const TERMINAL_SELECT: &str = "SELECT id, name, kind, enabled, transport, ip_address, port, \
     serial_number, comm_key, push_server_port, unlock_duration_ms, last_seen_at, last_error, \
     last_roster_query_at, sync_paused, fp_version, is_primary, created_at, updated_at FROM device_terminal";

/// Records the template version the device announced at registration.
pub async fn set_fp_version(
    pool: &SqlitePool,
    id: i64,
    version: &str,
) -> Result<(), sqlx::Error> {
    sqlx::query("UPDATE device_terminal SET fp_version = ? WHERE id = ?")
        .bind(version)
        .bind(id)
        .execute(pool)
        .await?;
    Ok(())
}

/// Stops or resumes outbound roster commands.
pub async fn set_sync_paused(
    pool: &SqlitePool,
    id: i64,
    paused: bool,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "UPDATE device_terminal SET sync_paused = ?, updated_at = CURRENT_TIMESTAMP WHERE id = ?",
    )
    .bind(if paused { 1i64 } else { 0i64 })
    .bind(id)
    .execute(pool)
    .await?;
    Ok(())
}

/// Returns the primary terminal, creating the seed row if a pre-0035 database is missing it.
pub async fn get_or_init_primary(pool: &SqlitePool) -> Result<DeviceTerminalRecord, sqlx::Error> {
    if let Some(rec) = get_primary(pool).await? {
        return Ok(rec);
    }

    // Defaults to the USB reader: that is what the installed base runs, and the
    // member form picks its enrolment UI from this field.
    sqlx::query(
        "INSERT INTO device_terminal (name, kind, enabled, is_primary) VALUES (?, ?, 0, 1)",
    )
    .bind("Main Entrance")
    .bind("zk9500")
    .execute(pool)
    .await?;

    get_primary(pool)
        .await?
        .ok_or(sqlx::Error::RowNotFound)
}

pub async fn get_primary(pool: &SqlitePool) -> Result<Option<DeviceTerminalRecord>, sqlx::Error> {
    sqlx::query_as::<_, DeviceTerminalRecord>(&format!(
        "{} WHERE is_primary = 1 ORDER BY id ASC LIMIT 1",
        TERMINAL_SELECT
    ))
    .fetch_optional(pool)
    .await
}

pub async fn get_by_id(
    pool: &SqlitePool,
    id: i64,
) -> Result<Option<DeviceTerminalRecord>, sqlx::Error> {
    sqlx::query_as::<_, DeviceTerminalRecord>(&format!("{} WHERE id = ?", TERMINAL_SELECT))
        .bind(id)
        .fetch_optional(pool)
        .await
}

/// Connection fields owned by the settings screen. Liveness columns
/// (`last_seen_at`, `last_error`) are deliberately excluded — the device layer owns those.
pub struct TerminalConnectionUpdate<'a> {
    pub name: &'a str,
    pub kind: &'a str,
    pub enabled: bool,
    pub transport: &'a str,
    pub ip_address: Option<&'a str>,
    pub port: i64,
    pub serial_number: Option<&'a str>,
    pub comm_key: Option<&'a str>,
    pub push_server_port: i64,
    pub unlock_duration_ms: i64,
}

pub async fn update_connection(
    pool: &SqlitePool,
    id: i64,
    update: TerminalConnectionUpdate<'_>,
) -> Result<DeviceTerminalRecord, sqlx::Error> {
    let result = sqlx::query(
        "UPDATE device_terminal SET name = ?, kind = ?, enabled = ?, transport = ?, \
         ip_address = ?, port = ?, serial_number = ?, comm_key = ?, push_server_port = ?, \
         unlock_duration_ms = ?, updated_at = CURRENT_TIMESTAMP WHERE id = ?",
    )
    .bind(update.name)
    .bind(update.kind)
    .bind(if update.enabled { 1i64 } else { 0i64 })
    .bind(update.transport)
    .bind(update.ip_address)
    .bind(update.port)
    .bind(update.serial_number)
    .bind(update.comm_key)
    .bind(update.push_server_port)
    .bind(update.unlock_duration_ms)
    .bind(id)
    .execute(pool)
    .await?;

    if result.rows_affected() == 0 {
        return Err(sqlx::Error::RowNotFound);
    }

    get_by_id(pool, id).await?.ok_or(sqlx::Error::RowNotFound)
}

/// Records that the terminal was heard from. Called by the device layer, not the UI.
pub async fn mark_seen(pool: &SqlitePool, id: i64) -> Result<(), sqlx::Error> {
    sqlx::query(
        "UPDATE device_terminal SET last_seen_at = CURRENT_TIMESTAMP, last_error = NULL, \
         updated_at = CURRENT_TIMESTAMP WHERE id = ?",
    )
    .bind(id)
    .execute(pool)
    .await?;
    Ok(())
}

/// Records the most recent communication failure for display in settings.
pub async fn mark_error(pool: &SqlitePool, id: i64, message: &str) -> Result<(), sqlx::Error> {
    sqlx::query(
        "UPDATE device_terminal SET last_error = ?, updated_at = CURRENT_TIMESTAMP WHERE id = ?",
    )
    .bind(message)
    .bind(id)
    .execute(pool)
    .await?;
    Ok(())
}
