use crate::db::sync_triggers::{
    is_sent, record_filter, record_key, table_columns, CORE_TABLES, INVENTORY_TABLES, RECORD_TABLES,
};
use crate::repository::RepositoryContext;
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use sqlx::SqlitePool;
use std::collections::{HashMap, HashSet};
use std::time::Instant;

/// The payload version this build sends at most. 2 adds generic records, deletions,
/// lead statuses and the newer columns of the core tables; 3 adds notification events;
/// 4 adds inventory, sent as records the API files in its own tables; 5 adds a plan's
/// sponsored flag (an older API refuses fields it does not know).
/// An API that does not report a version gets version 1, which it is known to accept.
pub const SYNC_PROTOCOL: u32 = 5;

/// Unsent notification events older than this are dropped: news that old is no longer
/// worth a notification, and an API that never takes events must not grow the queue.
const EVENT_MAX_AGE_DAYS: i64 = 14;

/// How often the background task looks for waiting notifications, so they reach the
/// website within seconds instead of at the next full sync.
const EVENT_CHECK_SECS: u64 = 20;
/// The full sync interval.
const FULL_SYNC_SECS: u64 = 300;
/// After a failed sync, how long early (notification-driven) syncs wait before trying again.
const RETRY_AFTER_FAILURE_SECS: u64 = 120;

/// Events ready to send. The audit entry naming who made a change is written just
/// after the change itself (service::audit links the event then), so an event without
/// one waits a few seconds for it. One still without it after that was made by the app
/// on its own, such as a check-in starting a pending membership.
const EVENT_READY: &str = "audit_id IS NOT NULL OR occurred_at <= datetime('now', '-10 seconds')";

/// Rows of one generic-record table sent per batch.
const RECORD_BATCH: i64 = 200;

/// Queues a row to be sent again. The sync triggers already do this for any change to
/// a column the website shows; this is for callers that want it regardless.
pub async fn mark_for_sync(pool: &SqlitePool, table: &str, id: i64) -> Result<(), sqlx::Error> {
    // Only known table names reach the query text
    if !CORE_TABLES.iter().any(|(t, _)| *t == table) && !RECORD_TABLES.contains(&table) {
        return Err(sqlx::Error::Protocol("Invalid table name".into()));
    }
    // The revision bump keeps a copy already on its way from marking this change as sent.
    let query = format!(
        "UPDATE \"{}\" SET sync_status = 'pending', sync_rev = sync_rev + 1 WHERE \"{}\" = ?",
        table,
        record_key(table)
    );
    sqlx::query(&query).bind(id).execute(pool).await?;
    Ok(())
}

/// The same website whatever the spelling: case, a trailing slash or `/api` aside.
/// Whether the website URL keeps the API key encrypted in transit: https, or plain
/// http only to this machine (for a local test server).
pub fn is_secure_url(url: &str) -> bool {
    let url = url.trim().to_ascii_lowercase();
    if url.starts_with("https://") {
        return true;
    }
    let Some(rest) = url.strip_prefix("http://") else { return false };
    let host = rest.split(['/', '?', '#']).next().unwrap_or("");
    let host = host.rsplit_once(':').map_or(host, |(h, port)| {
        if port.chars().all(|c| c.is_ascii_digit()) { h } else { host }
    });
    matches!(host, "localhost" | "127.0.0.1" | "[::1]")
}

pub fn same_site(a: &str, b: &str) -> bool {
    let norm = |s: &str| {
        let s = s.trim().trim_end_matches('/').to_lowercase();
        s.strip_suffix("/api").map(str::to_string).unwrap_or(s)
    };
    norm(a) == norm(b)
}

/// Treats the configured website as new: what was synced counts as not yet sent.
///
/// Which rows are synced is kept per row, not per website, so after pointing the app
/// at another website (or that website's database being emptied) nothing would be
/// sent again, and the next edit would arrive referring to a plan or member the
/// website never got. This sends everything once more, oldest first as on a first
/// sync. Deletions and lead statuses waiting for the old website are dropped: the new
/// one never had those rows, and its leads have ids of their own.
pub async fn reset_for_new_site(pool: &SqlitePool) -> Result<(), sqlx::Error> {
    let mut tx = pool.begin().await?;
    let tables = CORE_TABLES.iter().map(|(t, _)| *t).chain(RECORD_TABLES.iter().copied());
    for table in tables {
        // The revision bump keeps a batch still on its way to the old website from
        // marking these rows sent when it returns.
        sqlx::query(&format!(
            "UPDATE \"{}\" SET sync_status = 'pending', last_synced_at = NULL, sync_rev = sync_rev + 1",
            table
        ))
        .execute(&mut *tx)
        .await?;
    }
    sqlx::query("DELETE FROM sync_deletion").execute(&mut *tx).await?;
    sqlx::query("UPDATE potential_customer SET cloud_status_pushed = status")
        .execute(&mut *tx)
        .await?;
    sqlx::query("UPDATE sync_state SET last_error = NULL WHERE id = 1")
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    log::info!("[SYNC] Everything will be sent again to the configured website");
    Ok(())
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SyncConfig {
    pub enabled: bool,
    pub api_url: String,
    pub api_key: String,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StaffSyncData {
    pub id: i64,
    pub full_name: String,
    pub phone_number: Option<String>,
    pub role: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub status: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub access_valid_to: Option<String>,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StaffAttendanceSyncData {
    pub id: i64,
    pub staff_id: i64,
    pub scanned_at: String,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SyncPayload {
    pub timestamp: String,
    pub services: Vec<ServiceSyncData>,
    pub members: Vec<MemberSyncData>,
    pub attendance: Vec<AttendanceSyncData>,
    pub transactions: Vec<TransactionSyncData>,
    pub payment_methods: Vec<PaymentMethodSyncData>,
    pub health_metrics: Vec<HealthMetricSyncData>,
    pub staff: Vec<StaffSyncData>,
    pub staff_attendance: Vec<StaffAttendanceSyncData>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub records: Vec<RecordSyncData>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub deletions: Vec<DeletionSyncData>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub prospect_statuses: Vec<ProspectStatusSyncData>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub events: Vec<EventSyncData>,
    /// sync_rev of every collected row, by table and id: a row is marked synced only
    /// if it has not changed since it was collected.
    #[serde(skip)]
    pub revs: HashMap<String, HashMap<i64, i64>>,
}

impl SyncPayload {
    fn row_count(&self) -> usize {
        self.services.len()
            + self.members.len()
            + self.attendance.len()
            + self.transactions.len()
            + self.health_metrics.len()
            + self.staff.len()
            + self.staff_attendance.len()
            + self.records.len()
            + self.deletions.len()
            + self.prospect_statuses.len()
            + self.events.len()
    }

    /// Drops what a protocol 1 API would reject as unknown fields.
    fn strip_to_protocol_1(&mut self) {
        self.records.clear();
        self.deletions.clear();
        self.prospect_statuses.clear();
        self.events.clear();
        for s in &mut self.services {
            s.color = None;
            s.freeze_max_days = None;
            s.freeze_min_days = None;
            s.freeze_max_count = None;
            s.freeze_rule_mode = None;
            s.group_size = None;
            s.group_pricing = None;
        }
        for m in &mut self.members {
            m.trainer_staff_id = None;
        }
        for st in &mut self.staff {
            st.status = None;
            st.access_valid_to = None;
        }
        for t in &mut self.transactions {
            t.original_amount = None;
            t.discount_amount = None;
            t.discount_id = None;
            t.discount_code = None;
            t.additional_service_id = None;
            t.usage_service_id = None;
            t.member_group_id = None;
        }
    }
}

/// A row of a table without its own payload field, sent with every column.
#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RecordSyncData {
    pub entity: String,
    pub id: i64,
    pub data: serde_json::Value,
}

/// A row deleted here after it had reached the website.
#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DeletionSyncData {
    pub queue_id: i64,
    pub entity: String,
    pub id: i64,
}

/// Something the website should notify about (protocol 3).
#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EventSyncData {
    pub uid: String,
    #[serde(rename = "type")]
    pub event_type: String,
    pub member_id: Option<i64>,
    pub transaction_id: Option<i64>,
    pub occurred_at: String,
    pub data: serde_json::Value,
}

/// Per-row results keyed by text ids (event uids).
#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UidResultData {
    pub successful: Vec<String>,
    pub failed: Vec<String>,
}

/// What was done with a lead pulled from the website.
#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProspectStatusSyncData {
    pub cloud_id: i64,
    pub status: String,
    pub converted_to_member_id: Option<i64>,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ServiceSyncData {
    pub id: i64,
    pub name: String,
    pub period: i64,
    pub price: f64,
    pub category: String,
    pub description: Option<String>,
    pub max_usage_count: Option<i64>,
    pub usage_type: String,
    pub status: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub color: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub freeze_max_days: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub freeze_min_days: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub freeze_max_count: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub freeze_rule_mode: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub group_size: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub group_pricing: Option<String>,
    /// Protocol 5 only.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub is_sponsored: Option<bool>,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MemberSyncData {
    pub id: i64,
    pub full_name: String,
    pub phone_number: String,
    pub email: Option<String>,
    pub first_registered_at: String,
    pub profile_image_url: Option<String>,
    pub subscription_start_date: String,
    pub subscription_end_date: String,
    pub subscription_used_count: i64,
    pub subscription_status: String,
    pub frozen: i64,
    pub frozen_start_date: Option<String>,
    pub frozen_until_date: Option<String>,
    pub frozen_reason: Option<String>,
    pub freeze_duration_requested: Option<i64>,
    pub status: String,
    pub service_id: Option<i64>,
    pub external_member_id: Option<String>,
    pub date_of_birth: Option<String>,
    pub gender: Option<String>,
    pub organization_name: Option<String>,
    pub card_no: Option<String>,
    pub membership_tier: Option<String>,
    pub goals: Option<String>,
    pub blood_type: Option<String>,
    pub age: Option<i64>,
    pub height: Option<String>,
    pub telegram_username: Option<String>,
    pub remark: Option<String>,
    pub objective: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub trainer_staff_id: Option<i64>,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AttendanceSyncData {
    pub id: i64,
    pub member_id: i64,
    pub date: String,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TransactionSyncData {
    pub id: i64,
    pub transaction_type: String,
    pub amount: f64,
    pub transaction_date: String,
    pub description: String,
    pub member_id: Option<i64>,
    pub service_id: Option<i64>,
    pub payment_method_id: Option<i64>,
    pub income_category_id: Option<i64>,
    pub payment_status: String,
    pub subscription_period_start: Option<String>,
    pub subscription_period_end: Option<String>,
    pub expense_category_id: Option<i64>,
    pub vendor: Option<String>,
    pub receipt_url: Option<String>,
    pub notes: Option<String>,
    pub reference_transaction_id: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub original_amount: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub discount_amount: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub discount_id: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub discount_code: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub additional_service_id: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub usage_service_id: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub member_group_id: Option<i64>,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PaymentMethodSyncData {
    pub id: i64,
    pub name: String,
    pub description: Option<String>,
    pub is_active: bool,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HealthMetricSyncData {
    pub id: i64,
    pub member_id: i64,
    pub measured_at: String,
    pub weight: Option<f64>,
    pub bmi: Option<f64>,
    pub body_fat_percent: Option<f64>,
    pub heart_rate: Option<i64>,
    pub muscle_mass: Option<f64>,
    pub lean_body_mass: Option<f64>,
    pub bone_mass: Option<f64>,
    pub skeletal_muscle_mass: Option<f64>,
    pub visceral_fat: Option<i64>,
    pub subcutaneous_fat_percent: Option<f64>,
    pub protein_percent: Option<f64>,
    pub bmr: Option<i64>,
    pub body_age: Option<i64>,
    pub body_type: Option<String>,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SyncResultData {
    pub successful: Vec<i64>,
    pub failed: Vec<i64>,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DetailedSyncResults {
    pub services: Option<SyncResultData>,
    pub members: Option<SyncResultData>,
    pub attendance: Option<SyncResultData>,
    pub transactions: Option<SyncResultData>,
    pub health_metrics: Option<SyncResultData>,
    pub staff: Option<SyncResultData>,
    pub staff_attendance: Option<SyncResultData>,
    #[serde(default)]
    pub records: Option<HashMap<String, SyncResultData>>,
    #[serde(default)]
    pub deletions: Option<SyncResultData>,
    #[serde(default)]
    pub prospect_statuses: Option<SyncResultData>,
    #[serde(default)]
    pub events: Option<UidResultData>,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SyncResponse {
    pub success: bool,
    pub members_synced: i64,
    pub attendance_synced: i64,
    pub transactions_synced: i64,
    pub services_synced: i64,
    pub health_metrics_synced: i64,
    #[serde(default)]
    pub staff_synced: i64,
    #[serde(default)]
    pub staff_attendance_synced: i64,
    #[serde(default)]
    pub records_synced: i64,
    #[serde(default)]
    pub deletions_applied: i64,
    pub errors: Option<Vec<String>>,
    pub timestamp: String,
    pub results: Option<DetailedSyncResults>,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct SyncResult {
    pub success: bool,
    pub members_synced: i64,
    pub attendance_synced: i64,
    pub transactions_synced: i64,
    pub services_synced: i64,
    pub health_metrics_synced: i64,
    pub staff_synced: i64,
    pub staff_attendance_synced: i64,
    #[serde(default)]
    pub records_synced: i64,
    #[serde(default)]
    pub deletions_applied: i64,
    pub errors: Vec<String>,
    pub timestamp: DateTime<Utc>,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct SyncConnectionTestResult {
    pub success: bool,
    pub message: String,
    pub timestamp: DateTime<Utc>,
}

#[derive(Debug, thiserror::Error, Serialize)]
pub enum SyncError {
    #[error("sync_disabled")]
    SyncDisabled,
    #[error("config_missing: {0}")]
    ConfigMissing(String),
    #[error("network_error: {0}")]
    Network(String),
    #[error("database_error: {0}")]
    Database(String),
    #[error("validation_error: {0}")]
    Validation(String),
}

impl From<sqlx::Error> for SyncError {
    fn from(e: sqlx::Error) -> Self {
        let error_msg = format!("{}", e);
        log::error!("Database error: {}", error_msg);

        // Provide more helpful error messages for common issues
        let detailed_msg = if error_msg.contains("no such column") {
            format!("Database schema error: {}. Please ensure all migrations have been applied. Try restarting the application.", error_msg)
        } else if error_msg.contains("no such table") {
            format!("Database schema error: {}. The database may need to be initialized. Please restart the application.", error_msg)
        } else if error_msg.contains("UNIQUE constraint failed") {
            format!(
                "Database constraint error: {}. A record with this identifier already exists.",
                error_msg
            )
        } else if error_msg.contains("FOREIGN KEY constraint failed") {
            format!(
                "Database constraint error: {}. Referenced record does not exist.",
                error_msg
            )
        } else if error_msg.contains("database is locked") {
            format!(
                "Database locked: {}. Another process may be using the database.",
                error_msg
            )
        } else {
            format!("Database error: {}", error_msg)
        };

        SyncError::Database(detailed_msg)
    }
}

impl From<reqwest::Error> for SyncError {
    fn from(e: reqwest::Error) -> Self {
        SyncError::Network(e.to_string())
    }
}

/// The URL of an API route. The configured URL may or may not end in `/api`.
pub(crate) fn sync_api_url(api_url: &str, route: &str) -> String {
    let base = api_url.trim().trim_end_matches('/');
    let route = route.trim_start_matches('/');

    if base.ends_with("/api") {
        format!("{}/{}", base, route)
    } else {
        format!("{}/api/{}", base, route)
    }
}

// Get sync config without validation - always returns config even if disabled
pub async fn get_sync_config_raw(repo_ctx: &RepositoryContext) -> Result<SyncConfig, SyncError> {
    let settings_id: Option<i64> = sqlx::query_scalar("SELECT id FROM system_settings LIMIT 1")
        .fetch_optional(&repo_ctx.pool)
        .await?;
    log::info!(
        "[SYNC] get_sync_config_raw: settings_row_id={:?}",
        settings_id
    );

    let row: Option<(i64, Option<String>, Option<String>)> = sqlx::query_as(
        "SELECT sync_enabled, sync_api_url, sync_api_key FROM system_settings WHERE id = (SELECT id FROM system_settings LIMIT 1)"
    )
    .fetch_optional(&repo_ctx.pool)
    .await?;

    let (enabled, api_url, api_key) = match row {
        Some((enabled, url, key)) => (enabled != 0, url, key),
        None => return Err(SyncError::ConfigMissing("system_settings not found".into())),
    };
    let raw_url_len = api_url.as_ref().map(|s| s.len()).unwrap_or(0);
    let raw_key_len = api_key.as_ref().map(|s| s.len()).unwrap_or(0);
    log::info!(
        "[SYNC] get_sync_config_raw: enabled={}, raw_url_len={}, raw_key_len={}",
        enabled,
        raw_url_len,
        raw_key_len
    );

    Ok(SyncConfig {
        enabled,
        api_url: api_url.unwrap_or_default().trim().to_string(),
        api_key: api_key.unwrap_or_default().trim().to_string(),
    })
}

pub async fn get_sync_config(repo_ctx: &RepositoryContext) -> Result<SyncConfig, SyncError> {
    let config = get_sync_config_raw(repo_ctx).await?;
    log::info!(
        "[SYNC] get_sync_config validated input: enabled={}, url_empty={}, key_empty={}, url_len={}, key_len={}",
        config.enabled,
        config.api_url.is_empty(),
        config.api_key.is_empty(),
        config.api_url.len(),
        config.api_key.len()
    );

    if !config.enabled {
        return Err(SyncError::SyncDisabled);
    }

    if config.api_url.is_empty() {
        return Err(SyncError::ConfigMissing("sync_api_url not set".into()));
    }

    if config.api_key.is_empty() {
        return Err(SyncError::ConfigMissing("sync_api_key not set".into()));
    }

    Ok(config)
}

/// Remembers the revision a row had when it was collected.
fn note_rev(revs: &mut HashMap<String, HashMap<i64, i64>>, table: &str, id: i64, rev: i64) {
    revs.entry(table.to_string()).or_default().insert(id, rev);
}

pub async fn collect_pending_changes(
    repo_ctx: &RepositoryContext,
    protocol: u32,
) -> Result<SyncPayload, SyncError> {
    use sqlx::Row;

    let mut revs: HashMap<String, HashMap<i64, i64>> = HashMap::new();

    log::debug!("Collecting pending services");
    // Collect pending services (limit 100)
    let service_rows = sqlx::query(
        "SELECT id, name, period, price, category, description, max_usage_count, usage_type, status,
                color, freeze_max_days, freeze_min_days, freeze_max_count, freeze_rule_mode,
                group_size, group_pricing, sync_rev, is_sponsored
         FROM service
         WHERE sync_status = 'pending' OR last_synced_at IS NULL
         ORDER BY id
         LIMIT 100",
    )
    .fetch_all(&repo_ctx.pool)
    .await
    .map_err(|e| {
        log::error!("Failed to collect pending services: {}", e);
        SyncError::Database(format!("Failed to collect services: {}", e))
    })?;

    let services_data: Vec<ServiceSyncData> = service_rows
        .into_iter()
        .map(|row| {
            note_rev(&mut revs, "service", row.get(0), row.get(16));
            ServiceSyncData {
                id: row.get(0),
                name: row.get(1),
                period: row.get(2),
                price: row.get(3),
                category: row.get(4),
                description: row.get(5),
                max_usage_count: row.get(6),
                usage_type: row.get(7),
                status: row.get(8),
                color: row.get(9),
                freeze_max_days: row.get(10),
                freeze_min_days: row.get(11),
                freeze_max_count: row.get(12),
                freeze_rule_mode: row.get(13),
                group_size: row.get(14),
                group_pricing: row.get(15),
                is_sponsored: (protocol >= 5).then(|| row.get::<i64, _>(17) != 0),
            }
        })
        .collect();

    log::debug!("Collecting pending members");
    // Collect pending members (limit 100)
    let member_rows = sqlx::query(
        "SELECT id, full_name, phone_number, email, first_registered_at, profile_image_url,
                subscription_start_date, subscription_end_date, subscription_used_count, subscription_status,
                frozen, frozen_start_date, frozen_until_date, frozen_reason, freeze_duration_requested,
                status, service_id, external_member_id, date_of_birth, gender, organization_name, card_no, membership_tier,
                goals, blood_type, age, height, telegram_username, remark, objective,
                trainer_staff_id, sync_rev
         FROM member
         WHERE sync_status = 'pending' OR last_synced_at IS NULL
         ORDER BY id
         LIMIT 100"
    )
    .fetch_all(&repo_ctx.pool)
    .await
    .map_err(|e| {
        log::error!("Failed to collect pending members: {}", e);
        SyncError::Database(format!("Failed to collect members: {}. Please ensure all database migrations have been applied.", e))
    })?;

    let members_data: Vec<MemberSyncData> = member_rows
        .into_iter()
        .map(|row| {
            note_rev(&mut revs, "member", row.get(0), row.get(31));
            MemberSyncData {
                id: row.get(0),
                full_name: row.get(1),
                phone_number: row.get(2),
                email: row.get(3),
                first_registered_at: row.get::<String, _>(4),
                profile_image_url: row.get(5),
                subscription_start_date: row.get::<String, _>(6),
                subscription_end_date: row.get::<String, _>(7),
                subscription_used_count: row.get(8),
                subscription_status: row.get(9),
                frozen: row.get(10),
                frozen_start_date: row.get(11),
                frozen_until_date: row.get(12),
                frozen_reason: row.get(13),
                freeze_duration_requested: row.get(14),
                status: row.get(15),
                service_id: row.get(16),
                external_member_id: row.get(17),
                date_of_birth: row.get(18),
                gender: row.get(19),
                organization_name: row.get(20),
                card_no: row.get(21),
                membership_tier: row.get(22),
                goals: row.get(23),
                blood_type: row.get(24),
                age: row.get(25),
                height: row.get(26),
                telegram_username: row.get(27),
                remark: row.get(28),
                objective: row.get(29),
                trainer_staff_id: row.get(30),
            }
        })
        .collect();

    // Members and services the API already has (synced at least once, even if a newer
    // edit is waiting) or receives in this batch. Only rows referring to these are sent,
    // to avoid "missing member" errors.
    let synced_member_ids: Vec<i64> =
        sqlx::query_scalar("SELECT id FROM member WHERE last_synced_at IS NOT NULL")
            .fetch_all(&repo_ctx.pool)
            .await
            .unwrap_or_default();
    let synced_service_ids: Vec<i64> =
        sqlx::query_scalar("SELECT id FROM service WHERE last_synced_at IS NOT NULL")
            .fetch_all(&repo_ctx.pool)
            .await
            .unwrap_or_default();
    let allowed_member_ids: HashSet<i64> = members_data
        .iter()
        .map(|m| m.id)
        .chain(synced_member_ids)
        .collect();
    let allowed_service_ids: HashSet<i64> = services_data
        .iter()
        .map(|s| s.id)
        .chain(synced_service_ids)
        .collect();

    log::debug!("Collecting pending attendance");
    // Collect pending attendance (limit 500)
    let attendance_rows = sqlx::query(
        "SELECT id, member_id, date, sync_rev
         FROM attendance
         WHERE sync_status = 'pending' OR last_synced_at IS NULL
         ORDER BY id
         LIMIT 500",
    )
    .fetch_all(&repo_ctx.pool)
    .await
    .map_err(|e| {
        log::error!("Failed to collect pending attendance: {}", e);
        SyncError::Database(format!("Failed to collect attendance: {}", e))
    })?;

    let attendance_data: Vec<AttendanceSyncData> = attendance_rows
        .into_iter()
        .filter(|row| allowed_member_ids.contains(&row.get::<i64, _>(1)))
        .map(|row| {
            note_rev(&mut revs, "attendance", row.get(0), row.get(3));
            AttendanceSyncData {
                id: row.get(0),
                member_id: row.get(1),
                date: row.get::<String, _>(2),
            }
        })
        .collect();

    log::debug!("Collecting pending transactions");
    // Collect pending transactions (limit 200)
    let transaction_rows = sqlx::query(
        "SELECT id, transaction_type, amount, transaction_date, description,
                member_id, service_id, payment_method_id, income_category_id, payment_status,
                subscription_period_start, subscription_period_end, expense_category_id,
                vendor, receipt_url, notes, reference_transaction_id,
                original_amount, discount_amount, discount_id, discount_code,
                additional_service_id, usage_service_id, member_group_id, sync_rev
         FROM \"transaction\"
         WHERE sync_status = 'pending' OR last_synced_at IS NULL
         ORDER BY id
         LIMIT 200",
    )
    .fetch_all(&repo_ctx.pool)
    .await
    .map_err(|e| {
        log::error!("Failed to collect pending transactions: {}", e);
        SyncError::Database(format!("Failed to collect transactions: {}", e))
    })?;

    let transactions_data: Vec<TransactionSyncData> = transaction_rows
        .into_iter()
        .filter(|row| {
            let member_ok = row
                .get::<Option<i64>, _>(5)
                .map_or(true, |id| allowed_member_ids.contains(&id));
            let service_ok = row
                .get::<Option<i64>, _>(6)
                .map_or(true, |id| allowed_service_ids.contains(&id));
            member_ok && service_ok
        })
        .map(|row| {
            note_rev(&mut revs, "transaction", row.get(0), row.get(24));
            TransactionSyncData {
                id: row.get(0),
                transaction_type: row.get(1),
                amount: row.get(2),
                transaction_date: row.get::<String, _>(3),
                description: row.get(4),
                member_id: row.get(5),
                service_id: row.get(6),
                payment_method_id: row.get(7),
                income_category_id: row.get(8),
                payment_status: row.get(9),
                subscription_period_start: row.get(10),
                subscription_period_end: row.get(11),
                expense_category_id: row.get(12),
                vendor: row.get(13),
                receipt_url: row.get(14),
                notes: row.get(15),
                reference_transaction_id: row.get(16),
                original_amount: row.get(17),
                discount_amount: row.get(18),
                discount_id: row.get(19),
                discount_code: row.get(20),
                additional_service_id: row.get(21),
                usage_service_id: row.get(22),
                member_group_id: row.get(23),
            }
        })
        .collect();

    // Payment methods are a lookup table and currently do not have sync_status/last_synced_at columns.
    // Send all rows so the web API can resolve transaction payment_method_id -> human-readable name.
    log::debug!("Collecting payment methods");
    let payment_method_rows = sqlx::query(
        "SELECT id, name, description, is_active
         FROM payment_method
         ORDER BY id",
    )
    .fetch_all(&repo_ctx.pool)
    .await
    .map_err(|e| {
        log::error!("Failed to collect payment methods: {}", e);
        SyncError::Database(format!("Failed to collect payment methods: {}", e))
    })?;

    let payment_methods_data: Vec<PaymentMethodSyncData> = payment_method_rows
        .into_iter()
        .map(|row| PaymentMethodSyncData {
            id: row.get(0),
            name: row.get(1),
            description: row.get(2),
            is_active: row.get::<i64, _>(3) != 0,
        })
        .collect();

    log::debug!("Collecting pending health metrics");
    // Collect pending health metrics (limit 500)
    let health_metric_rows = sqlx::query(
        "SELECT id, member_id, measured_at, weight, bmi, body_fat_percent, heart_rate,
                muscle_mass, lean_body_mass, bone_mass, skeletal_muscle_mass,
                visceral_fat, subcutaneous_fat_percent, protein_percent,
                bmr, body_age, body_type, sync_rev
         FROM health_metric_history
         WHERE sync_status = 'pending' OR last_synced_at IS NULL
         ORDER BY id
         LIMIT 500",
    )
    .fetch_all(&repo_ctx.pool)
    .await
    .map_err(|e| {
        log::error!("Failed to collect pending health metrics: {}", e);
        SyncError::Database(format!("Failed to collect health metrics: {}", e))
    })?;

    let health_metrics_data: Vec<HealthMetricSyncData> = health_metric_rows
        .into_iter()
        .filter(|row| allowed_member_ids.contains(&row.get::<i64, _>(1)))
        .map(|row| {
            note_rev(&mut revs, "health_metric_history", row.get(0), row.get(17));
            HealthMetricSyncData {
                id: row.get(0),
                member_id: row.get(1),
                measured_at: row.get::<String, _>(2),
                weight: row.get(3),
                bmi: row.get(4),
                body_fat_percent: row.get(5),
                heart_rate: row.get(6),
                muscle_mass: row.get(7),
                lean_body_mass: row.get(8),
                bone_mass: row.get(9),
                skeletal_muscle_mass: row.get(10),
                visceral_fat: row.get(11),
                subcutaneous_fat_percent: row.get(12),
                protein_percent: row.get(13),
                bmr: row.get(14),
                body_age: row.get(15),
                body_type: row.get(16),
            }
        })
        .collect();

    log::debug!("Collecting pending staff");
    let staff_rows = sqlx::query(
        "SELECT id, full_name, phone_number, role, status, access_valid_to, sync_rev FROM staff
         WHERE sync_status = 'pending' OR last_synced_at IS NULL
         ORDER BY id LIMIT 500",
    )
    .fetch_all(&repo_ctx.pool)
    .await
    .map_err(|e| {
        log::error!("Failed to collect pending staff: {}", e);
        SyncError::Database(format!("Failed to collect staff: {}", e))
    })?;
    let staff_data: Vec<StaffSyncData> = staff_rows
        .into_iter()
        .map(|row| {
            note_rev(&mut revs, "staff", row.get(0), row.get(6));
            StaffSyncData {
                id: row.get(0),
                full_name: row.get(1),
                phone_number: row.get(2),
                role: row.get(3),
                status: row.get(4),
                access_valid_to: row.get(5),
            }
        })
        .collect();

    let synced_staff_ids: Vec<i64> =
        sqlx::query_scalar("SELECT id FROM staff WHERE last_synced_at IS NOT NULL")
            .fetch_all(&repo_ctx.pool)
            .await
            .unwrap_or_default();
    let allowed_staff_ids: HashSet<i64> = staff_data
        .iter()
        .map(|s| s.id)
        .chain(synced_staff_ids)
        .collect();

    log::debug!("Collecting pending staff attendance");
    let staff_attendance_rows = sqlx::query(
        "SELECT id, staff_id, scanned_at, sync_rev FROM staff_attendance
         WHERE sync_status = 'pending' OR last_synced_at IS NULL
         ORDER BY id LIMIT 500",
    )
    .fetch_all(&repo_ctx.pool)
    .await
    .map_err(|e| {
        log::error!("Failed to collect pending staff attendance: {}", e);
        SyncError::Database(format!("Failed to collect staff attendance: {}", e))
    })?;
    let staff_attendance_data: Vec<StaffAttendanceSyncData> = staff_attendance_rows
        .into_iter()
        .filter(|row| allowed_staff_ids.contains(&row.get::<i64, _>(1)))
        .map(|row| {
            note_rev(&mut revs, "staff_attendance", row.get(0), row.get(3));
            let scanned: DateTime<Utc> = row.get(2);
            StaffAttendanceSyncData {
                id: row.get(0),
                staff_id: row.get(1),
                scanned_at: scanned.to_rfc3339(),
            }
        })
        .collect();

    // Only an API that accepts them is sent the rest; otherwise they would count as
    // pending forever and keep the sync loop going.
    let (records, deletions, prospect_statuses) = if protocol >= 2 {
        (
            collect_records(&repo_ctx.pool, &mut revs, protocol).await?,
            collect_deletions(&repo_ctx.pool).await?,
            collect_prospect_statuses(&repo_ctx.pool).await?,
        )
    } else {
        (Vec::new(), Vec::new(), Vec::new())
    };
    let events = if protocol >= 3 {
        collect_events(&repo_ctx.pool).await?
    } else {
        Vec::new()
    };

    let mut payload = SyncPayload {
        timestamp: Utc::now().to_rfc3339(),
        services: services_data,
        members: members_data,
        attendance: attendance_data,
        transactions: transactions_data,
        payment_methods: payment_methods_data,
        health_metrics: health_metrics_data,
        staff: staff_data,
        staff_attendance: staff_attendance_data,
        records,
        deletions,
        prospect_statuses,
        events,
        revs,
    };
    if protocol < 2 {
        payload.strip_to_protocol_1();
    }
    Ok(payload)
}

/// Pending rows of the generic-record tables, every column under its own name.
async fn collect_records(
    pool: &SqlitePool,
    revs: &mut HashMap<String, HashMap<i64, i64>>,
    protocol: u32,
) -> Result<Vec<RecordSyncData>, SyncError> {
    use sqlx::Row;

    let mut out = Vec::new();
    for table in RECORD_TABLES {
        // An older API would file inventory as loose records and the rows would count
        // as sent; held back, they reach it once it can store them properly.
        if protocol < 4 && INVENTORY_TABLES.contains(table) {
            continue;
        }
        // json_object cannot hold binary data, and the sync's own columns and the
        // secrets listed in sync_triggers are not the website's.
        let fields: Vec<String> = table_columns(pool, table)
            .await?
            .into_iter()
            .filter(|(name, ty)| is_sent(table, name) && !ty.eq_ignore_ascii_case("BLOB"))
            .map(|(name, _)| format!("'{0}', \"{0}\"", name))
            .collect();
        if fields.is_empty() {
            continue;
        }
        let key = record_key(table);
        let sql = format!(
            "SELECT \"{key}\", sync_rev, json_object({fields}) FROM \"{table}\" \
              WHERE (sync_status = 'pending' OR last_synced_at IS NULL) AND ({filter}) \
              ORDER BY \"{key}\" LIMIT {batch}",
            fields = fields.join(", "),
            filter = record_filter(table).unwrap_or("1"),
            batch = RECORD_BATCH
        );
        let rows = sqlx::query(&sql).fetch_all(pool).await.map_err(|e| {
            log::error!("Failed to collect pending {}: {}", table, e);
            SyncError::Database(format!("Failed to collect {}: {}", table, e))
        })?;
        for row in rows {
            let id: i64 = row.get(0);
            let json: String = row.get(2);
            let data = serde_json::from_str(&json)
                .map_err(|e| SyncError::Database(format!("{} row {} is not valid JSON: {}", table, id, e)))?;
            note_rev(revs, table, id, row.get(1));
            out.push(RecordSyncData { entity: table.to_string(), id, data });
        }
    }
    Ok(out)
}

/// Queued deletions. A row deleted and then put back (restoring a backup) is on the
/// website already and gets its upsert instead, so its deletion is dropped first.
async fn collect_deletions(pool: &SqlitePool) -> Result<Vec<DeletionSyncData>, SyncError> {
    use sqlx::Row;

    let tables = CORE_TABLES.iter().map(|(t, _)| *t).chain(RECORD_TABLES.iter().copied());
    for table in tables {
        sqlx::query(&format!(
            "DELETE FROM sync_deletion WHERE entity = ? AND local_id IN (SELECT id FROM \"{}\")",
            table
        ))
        .bind(table)
        .execute(pool)
        .await?;
    }

    let rows = sqlx::query("SELECT id, entity, local_id FROM sync_deletion ORDER BY id LIMIT 500")
        .fetch_all(pool)
        .await?;
    Ok(rows
        .into_iter()
        .map(|row| DeletionSyncData {
            queue_id: row.get(0),
            entity: row.get(1),
            id: row.get(2),
        })
        .collect())
}

/// Waiting notification events, oldest first, after dropping any too old to matter.
async fn collect_events(pool: &SqlitePool) -> Result<Vec<EventSyncData>, SyncError> {
    use sqlx::Row;

    let pruned = sqlx::query("DELETE FROM sync_event WHERE occurred_at < datetime('now', ?)")
        .bind(format!("-{} days", EVENT_MAX_AGE_DAYS))
        .execute(pool)
        .await?
        .rows_affected();
    if pruned > 0 {
        log::warn!("[SYNC] Dropped {} notification events older than {} days", pruned, EVENT_MAX_AGE_DAYS);
    }

    let rows = sqlx::query(&format!(
        "SELECT uid, type, member_id, transaction_id, data,
                strftime('%Y-%m-%dT%H:%M:%SZ', occurred_at),
                audit_id, actor_username, actor_role
           FROM sync_event WHERE {} ORDER BY id LIMIT 200",
        EVENT_READY
    ))
    .fetch_all(pool)
    .await?;
    let mut out = Vec::with_capacity(rows.len());
    for row in rows {
        let uid: String = row.get(0);
        let json: String = row.get(4);
        let mut data = serde_json::from_str(&json).unwrap_or_else(|e| {
            // The notification still goes, with what can be said without its details.
            log::warn!("[SYNC] Event {} has unreadable data: {}", uid, e);
            serde_json::json!({})
        });
        // Who did it rides in data, which the API takes as it comes: an API that does
        // not know these keys still stores the notification.
        if let Some(obj) = data.as_object_mut() {
            let audit_id: Option<i64> = row.get(6);
            let actor: Option<String> = row.get(7);
            let role: Option<String> = row.get(8);
            if let Some(id) = audit_id {
                obj.insert("audit_id".into(), id.into());
            }
            if let Some(name) = actor {
                obj.insert("actor_username".into(), name.into());
                obj.insert("actor_role".into(), role.into());
            }
        }
        out.push(EventSyncData {
            uid,
            event_type: row.get(1),
            member_id: row.get(2),
            transaction_id: row.get(3),
            occurred_at: row.get(5),
            data,
        });
    }
    Ok(out)
}

/// Whether notifications are waiting for an API that takes them.
async fn events_waiting(pool: &SqlitePool) -> bool {
    sqlx::query_scalar::<_, i64>(
        &format!(
            "SELECT EXISTS (SELECT 1 FROM sync_event WHERE {})
                AND COALESCE((SELECT api_protocol FROM sync_state WHERE id = 1), 0) >= 3",
            EVENT_READY
        ),
    )
    .fetch_one(pool)
    .await
    .map(|v| v != 0)
    .unwrap_or(false)
}

/// Leads whose status here differs from what the website was last told. A conversion
/// waits until the new member is on the website, so it can be linked there.
async fn collect_prospect_statuses(pool: &SqlitePool) -> Result<Vec<ProspectStatusSyncData>, SyncError> {
    use sqlx::Row;

    let rows = sqlx::query(
        "SELECT cloud_id, status, converted_to_member_id FROM potential_customer pc
          WHERE status IN ('pending', 'converted', 'ignored')
            AND status IS NOT COALESCE(cloud_status_pushed, 'pending')
            AND (converted_to_member_id IS NULL
                 OR EXISTS (SELECT 1 FROM member m
                             WHERE m.id = pc.converted_to_member_id AND m.last_synced_at IS NOT NULL))
          ORDER BY id LIMIT 200",
    )
    .fetch_all(pool)
    .await?;
    Ok(rows
        .into_iter()
        .map(|row| ProspectStatusSyncData {
            cloud_id: row.get(0),
            status: row.get(1),
            converted_to_member_id: row.get(2),
        })
        .collect())
}

/// The highest payload version the API accepts, from GET /sync/status. An API that
/// answers without a version predates versions and accepts protocol 1. Failing to
/// reach it is an error rather than a guess: guessing 1 would send rows without their
/// newer columns and mark them sent.
pub async fn api_protocol(config: &SyncConfig) -> Result<u32, SyncError> {
    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(15))
        .build()
        .map_err(|e| SyncError::Network(format!("Failed to create HTTP client: {}", e)))?;
    let url = sync_api_url(&config.api_url, "sync/status");
    let response = client
        .get(&url)
        .header("Authorization", format!("Bearer {}", config.api_key))
        .header("X-API-Key", &config.api_key)
        .send()
        .await
        .map_err(|e| SyncError::Network(format!("Sync status check failed: {}", e)))?;
    let status = response.status();
    if !status.is_success() {
        let text = response.text().await.unwrap_or_default();
        return Err(SyncError::Network(format!("HTTP {}: {}", status.as_u16(), text)));
    }
    let body: serde_json::Value = response
        .json()
        .await
        .map_err(|e| SyncError::Network(format!("Failed to parse sync status: {}", e)))?;
    let offered = body.get("protocol").and_then(|v| v.as_u64()).unwrap_or(1) as u32;
    Ok(offered.min(SYNC_PROTOCOL))
}

/// Records the protocol in use. When it rises to 2, rows sent under 1 went without
/// their newer columns, so the core tables are queued to go again.
async fn note_protocol(pool: &SqlitePool, protocol: u32) -> Result<(), SyncError> {
    let previous: i64 = sqlx::query_scalar("SELECT api_protocol FROM sync_state WHERE id = 1")
        .fetch_optional(pool)
        .await?
        .unwrap_or(0);
    if previous == protocol as i64 {
        return Ok(());
    }
    let mut tx = pool.begin().await?;
    if previous == 1 && protocol >= 2 {
        log::info!("[SYNC] Website now accepts protocol {}; sending core tables again", protocol);
        for (table, _) in CORE_TABLES {
            sqlx::query(&format!(
                "UPDATE \"{}\" SET sync_status = 'pending', sync_rev = sync_rev + 1",
                table
            ))
            .execute(&mut *tx)
            .await?;
        }
    }
    // Plans marked sponsored before the website could take the flag went without it.
    if previous < 5 && protocol >= 5 {
        sqlx::query(
            "UPDATE service SET sync_status = 'pending', sync_rev = sync_rev + 1 WHERE is_sponsored = 1",
        )
        .execute(&mut *tx)
        .await?;
    }
    sqlx::query("UPDATE sync_state SET api_protocol = ? WHERE id = 1")
        .bind(protocol as i64)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    Ok(())
}

pub async fn push_to_api(
    config: &SyncConfig,
    payload: &SyncPayload,
) -> Result<SyncResponse, SyncError> {
    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(30))
        .build()
        .map_err(|e| {
            log::error!("Failed to create HTTP client: {}", e);
            SyncError::Network(format!("Failed to create HTTP client: {}", e))
        })?;

    let url = sync_api_url(&config.api_url, "sync");
    log::info!("[SYNC] Pushing to API: {} (payload: {} services, {} members, {} attendance, {} transactions, {} payment_methods, {} health_metrics, {} staff, {} staff_attendance)",
        url, payload.services.len(), payload.members.len(), payload.attendance.len(), payload.transactions.len(), payload.payment_methods.len(), payload.health_metrics.len(), payload.staff.len(), payload.staff_attendance.len());

    // Retry logic for transient network failures
    const MAX_RETRIES: u32 = 3;
    let mut last_error: Option<SyncError> = None;

    for attempt in 0..=MAX_RETRIES {
        if attempt > 0 {
            // Exponential backoff: 1s, 2s, 4s
            let delay_secs = 1u64 << (attempt - 1);
            log::info!(
                "[SYNC] Retrying sync request (attempt {}/{}), waiting {}s...",
                attempt + 1,
                MAX_RETRIES + 1,
                delay_secs
            );
            tokio::time::sleep(tokio::time::Duration::from_secs(delay_secs)).await;
        }

        let push_start = Instant::now();
        let response_result = client
            .post(&url)
            .header("Authorization", format!("Bearer {}", config.api_key))
            .header("X-API-Key", &config.api_key)
            .header("Content-Type", "application/json")
            .json(payload)
            .send()
            .await;

        let response = match response_result {
            Ok(r) => r,
            Err(e) => {
                let is_transient = e.is_timeout() || e.is_connect() || e.is_request();
                if is_transient && attempt < MAX_RETRIES {
                    last_error = Some(SyncError::Network(format!("Network request failed: {}", e)));
                    continue;
                }
                let error_msg = format!("Network request failed: {}", e);
                log::error!("{}", error_msg);
                return Err(SyncError::Network(error_msg));
            }
        };

        let status = response.status();
        log::debug!("API response status: {}", status.as_u16());

        // Check if it's a retryable error (5xx server errors)
        if status.is_server_error() && attempt < MAX_RETRIES {
            let text = response.text().await.unwrap_or_default();
            log::warn!(
                "API returned server error ({}), will retry: {}",
                status.as_u16(),
                text
            );
            last_error = Some(SyncError::Network(format!(
                "HTTP {}: {}",
                status.as_u16(),
                text
            )));
            continue;
        }

        if !status.is_success() {
            let text = response.text().await.unwrap_or_default();
            let error_msg = format!("HTTP {}: {}", status.as_u16(), text);
            log::error!("API returned error status: {}", error_msg);
            return Err(SyncError::Network(error_msg));
        }

        let sync_response: SyncResponse = response.json().await.map_err(|e| {
            let error_msg = format!("Failed to parse API response: {}", e);
            log::error!("{}", error_msg);
            SyncError::Network(error_msg)
        })?;

        log::info!(
            "[SYNC] API request completed in {:.2}s (success={})",
            push_start.elapsed().as_secs_f64(),
            sync_response.success
        );
        return Ok(sync_response);
    }

    // All retries exhausted
    Err(last_error
        .unwrap_or_else(|| SyncError::Network("All retry attempts exhausted".to_string())))
}

pub async fn test_connection(
    repo_ctx: &RepositoryContext,
) -> Result<SyncConnectionTestResult, SyncError> {
    let config = get_sync_config_raw(repo_ctx).await?;

    if config.api_url.is_empty() {
        return Err(SyncError::ConfigMissing("sync_api_url not set".into()));
    }

    if config.api_key.is_empty() {
        return Err(SyncError::ConfigMissing("sync_api_key not set".into()));
    }

    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(10))
        .build()
        .map_err(|e| SyncError::Network(format!("Failed to create HTTP client: {}", e)))?;

    let url = sync_api_url(&config.api_url, "sync/test");
    log::info!("[SYNC] Testing API connection: {}", url);

    let response = client
        .post(&url)
        .header("Authorization", format!("Bearer {}", config.api_key))
        .header("X-API-Key", &config.api_key)
        .send()
        .await
        .map_err(|e| SyncError::Network(format!("Connection test failed: {}", e)))?;

    let status = response.status();
    if !status.is_success() {
        let text = response.text().await.unwrap_or_default();
        return Err(SyncError::Network(format!(
            "HTTP {}: {}",
            status.as_u16(),
            text
        )));
    }

    #[derive(Deserialize)]
    struct ApiTestResponse {
        success: bool,
        message: String,
    }

    let body: ApiTestResponse = response
        .json()
        .await
        .map_err(|e| SyncError::Network(format!("Failed to parse test response: {}", e)))?;

    Ok(SyncConnectionTestResult {
        success: body.success,
        message: body.message,
        timestamp: Utc::now(),
    })
}

/// Ids of one table to mark synced: the API's own list when it gave one, otherwise the
/// whole batch if the count it reported matches, otherwise none.
fn ids_to_mark(result: Option<&SyncResultData>, sent: Vec<i64>, reported: i64, table: &str) -> Vec<i64> {
    match result {
        Some(r) => {
            if r.successful.len() as i64 != reported {
                log::warn!(
                    "{} detailed results count ({}) doesn't match API count ({}), using detailed results",
                    table,
                    r.successful.len(),
                    reported
                );
            }
            r.successful.clone()
        }
        None if reported as usize == sent.len() => sent,
        None => {
            log::warn!(
                "{} count mismatch: API reported {} synced but payload had {}",
                table,
                reported,
                sent.len()
            );
            Vec::new()
        }
    }
}

/// Marks rows synced, each only if it has not changed since it was collected: a newer
/// edit keeps the row pending so it goes in the next batch. Ids not in the batch are
/// ignored whatever the API says.
async fn mark_rows(
    tx: &mut sqlx::Transaction<'_, sqlx::Sqlite>,
    table: &str,
    ids: &[i64],
    revs: &HashMap<String, HashMap<i64, i64>>,
) -> Result<(), sqlx::Error> {
    let Some(table_revs) = revs.get(table) else {
        return Ok(());
    };
    let sql = format!(
        "UPDATE \"{}\" SET sync_status = 'synced', last_synced_at = CURRENT_TIMESTAMP \
          WHERE \"{}\" = ? AND sync_rev = ?",
        table,
        record_key(table)
    );
    for id in ids {
        if let Some(rev) = table_revs.get(id) {
            sqlx::query(&sql).bind(id).bind(rev).execute(&mut **tx).await?;
        }
    }
    Ok(())
}

pub async fn mark_synced(
    repo_ctx: &RepositoryContext,
    payload: &SyncPayload,
    response: &SyncResponse,
) -> Result<(), SyncError> {
    let results = response.results.as_ref();

    // Without per-row results, only counts that all match show every row arrived.
    if results.is_none() {
        let counts_ok = response.services_synced as usize == payload.services.len()
            && response.members_synced as usize == payload.members.len()
            && response.attendance_synced as usize == payload.attendance.len()
            && response.transactions_synced as usize == payload.transactions.len()
            && response.health_metrics_synced as usize == payload.health_metrics.len()
            && response.staff_synced as usize == payload.staff.len()
            && response.staff_attendance_synced as usize == payload.staff_attendance.len();
        if !counts_ok {
            log::error!("Response count verification failed - not marking records as synced to prevent data inconsistency");
            return Err(SyncError::Validation(
                "API response counts do not match payload sizes".to_string(),
            ));
        }
    }

    let core: [(&str, Option<&SyncResultData>, Vec<i64>, i64); 7] = [
        (
            "service",
            results.and_then(|r| r.services.as_ref()),
            payload.services.iter().map(|x| x.id).collect(),
            response.services_synced,
        ),
        (
            "member",
            results.and_then(|r| r.members.as_ref()),
            payload.members.iter().map(|x| x.id).collect(),
            response.members_synced,
        ),
        (
            "attendance",
            results.and_then(|r| r.attendance.as_ref()),
            payload.attendance.iter().map(|x| x.id).collect(),
            response.attendance_synced,
        ),
        (
            "transaction",
            results.and_then(|r| r.transactions.as_ref()),
            payload.transactions.iter().map(|x| x.id).collect(),
            response.transactions_synced,
        ),
        (
            "health_metric_history",
            results.and_then(|r| r.health_metrics.as_ref()),
            payload.health_metrics.iter().map(|x| x.id).collect(),
            response.health_metrics_synced,
        ),
        (
            "staff",
            results.and_then(|r| r.staff.as_ref()),
            payload.staff.iter().map(|x| x.id).collect(),
            response.staff_synced,
        ),
        (
            "staff_attendance",
            results.and_then(|r| r.staff_attendance.as_ref()),
            payload.staff_attendance.iter().map(|x| x.id).collect(),
            response.staff_attendance_synced,
        ),
    ];

    let mut tx = repo_ctx.pool.begin().await?;

    for (table, result, sent, reported) in core {
        if sent.is_empty() {
            continue;
        }
        let ids = ids_to_mark(result, sent, reported, table);
        mark_rows(&mut tx, table, &ids, &payload.revs).await?;
    }

    // Generic records: only per-table results can say which arrived. The table name
    // comes from the response, so only tables this build sends are touched.
    if let Some(records) = results.and_then(|r| r.records.as_ref()) {
        for (table, result) in records {
            if RECORD_TABLES.contains(&table.as_str()) {
                mark_rows(&mut tx, table, &result.successful, &payload.revs).await?;
            }
        }
    }

    if let Some(applied) = results.and_then(|r| r.deletions.as_ref()) {
        let sent: HashSet<i64> = payload.deletions.iter().map(|d| d.queue_id).collect();
        for queue_id in applied.successful.iter().filter(|id| sent.contains(id)) {
            sqlx::query("DELETE FROM sync_deletion WHERE id = ?")
                .bind(queue_id)
                .execute(&mut *tx)
                .await?;
        }
    }

    if let Some(updated) = results.and_then(|r| r.prospect_statuses.as_ref()) {
        for p in payload
            .prospect_statuses
            .iter()
            .filter(|p| updated.successful.contains(&p.cloud_id))
        {
            // Only the status that was sent: a newer change still goes next time.
            sqlx::query(
                "UPDATE potential_customer SET cloud_status_pushed = ? WHERE cloud_id = ? AND status = ?",
            )
            .bind(&p.status)
            .bind(p.cloud_id)
            .bind(&p.status)
            .execute(&mut *tx)
            .await?;
        }
    }

    if let Some(delivered) = results.and_then(|r| r.events.as_ref()) {
        let sent: HashSet<&str> = payload.events.iter().map(|e| e.uid.as_str()).collect();
        for uid in delivered.successful.iter().filter(|u| sent.contains(u.as_str())) {
            sqlx::query("DELETE FROM sync_event WHERE uid = ?")
                .bind(uid)
                .execute(&mut *tx)
                .await?;
        }
    }

    // Update sync_state. sync_in_progress stays set: sync_all clears it when the whole
    // run ends, and clearing it per batch let a second sync start mid-run.
    if response.success {
        sqlx::query(
            "UPDATE sync_state SET last_successful_sync = CURRENT_TIMESTAMP, last_attempted_sync = CURRENT_TIMESTAMP, last_error = NULL WHERE id = 1"
        )
        .execute(&mut *tx)
        .await?;
    } else {
        let error_msg = response
            .errors
            .as_ref()
            .map(|e| e.join("; "))
            .unwrap_or_else(|| "Unknown error".to_string());
        sqlx::query(
            "UPDATE sync_state SET last_attempted_sync = CURRENT_TIMESTAMP, last_error = ? WHERE id = 1"
        )
        .bind(&error_msg)
        .execute(&mut *tx)
        .await?;
    }

    tx.commit().await?;
    Ok(())
}

pub async fn sync_all(repo_ctx: &RepositoryContext) -> Result<SyncResult, SyncError> {
    let sync_start = Instant::now();
    log::info!("[SYNC] ========== Starting sync operation ==========");

    // Check if sync is enabled and load initial config
    let mut config = match get_sync_config(repo_ctx).await {
        Ok(c) => {
            log::info!("Sync is enabled, API URL: {}", c.api_url);
            c
        }
        Err(SyncError::SyncDisabled) => {
            log::info!("Sync is disabled, skipping sync operation");
            return Ok(SyncResult {
                success: true,
                members_synced: 0,
                attendance_synced: 0,
                transactions_synced: 0,
                services_synced: 0,
                health_metrics_synced: 0,
                staff_synced: 0,
                staff_attendance_synced: 0,
                records_synced: 0,
                deletions_applied: 0,
                errors: vec!["Sync is disabled".to_string()],
                timestamp: Utc::now(),
            });
        }
        Err(e) => {
            log::error!("Failed to get sync config: {}", e);
            return Err(e);
        }
    };

    log::info!("Checking for concurrent sync operations");
    // Atomically check and set sync_in_progress to prevent concurrent syncs
    let result = sqlx::query(
        "UPDATE sync_state SET sync_in_progress = 1 WHERE id = 1 AND sync_in_progress = 0",
    )
    .execute(&repo_ctx.pool)
    .await
    .map_err(|e| {
        log::error!("Failed to check sync state: {}", e);
        e
    })?;

    if result.rows_affected() == 0 {
        log::warn!("Sync already in progress, skipping this sync operation");
        return Ok(SyncResult {
            success: false,
            members_synced: 0,
            attendance_synced: 0,
            transactions_synced: 0,
            services_synced: 0,
            health_metrics_synced: 0,
            staff_synced: 0,
            staff_attendance_synced: 0,
            records_synced: 0,
            deletions_applied: 0,
            errors: vec!["Another sync operation is already in progress".to_string()],
            timestamp: Utc::now(),
        });
    }

    log::info!("Sync marked as in progress, proceeding with sync operation");

    // Which payload the website accepts decides what is collected for it.
    let protocol = match api_protocol(&config).await {
        Ok(p) => p,
        Err(e) => {
            let msg = format!("Could not reach the sync API: {}", e);
            log::error!("[SYNC] {}", msg);
            let _ = sqlx::query(
                "UPDATE sync_state SET last_attempted_sync = CURRENT_TIMESTAMP, sync_in_progress = 0, last_error = ? WHERE id = 1"
            )
            .bind(&msg)
            .execute(&repo_ctx.pool)
            .await;
            return Err(e);
        }
    };
    log::info!("[SYNC] API accepts sync protocol {}", protocol);
    if let Err(e) = note_protocol(&repo_ctx.pool, protocol).await {
        log::warn!("[SYNC] Could not record the API protocol: {}", e);
    }

    // Safety net: if we get stuck in the loop (e.g. API hang), reset flag after 5 minutes
    let pool_safety = repo_ctx.pool.clone();
    tokio::spawn(async move {
        tokio::time::sleep(tokio::time::Duration::from_secs(300)).await;
        let _ = sqlx::query(
            "UPDATE sync_state SET sync_in_progress = 0, last_error = 'Sync operation timed out (5+ minutes)' WHERE id = 1 AND sync_in_progress = 1"
        )
        .execute(&pool_safety)
        .await;
    });

    // Initialize accumulator for total synced counts
    let mut total_result = SyncResult {
        success: true,
        members_synced: 0,
        attendance_synced: 0,
        transactions_synced: 0,
        services_synced: 0,
        health_metrics_synced: 0,
        staff_synced: 0,
        staff_attendance_synced: 0,
        records_synced: 0,
        deletions_applied: 0,
        errors: vec![],
        timestamp: Utc::now(),
    };

    // Maximum iterations to prevent infinite loops (safety limit)
    const MAX_ITERATIONS: u32 = 5000;
    let mut iteration = 0;
    let mut has_errors = false;

    // Loop until all pending records are synced
    loop {
        iteration += 1;

        if iteration > MAX_ITERATIONS {
            let error_msg = format!(
                "Sync exceeded maximum iterations ({}) - possible infinite loop (elapsed {:.1}s)",
                MAX_ITERATIONS,
                sync_start.elapsed().as_secs_f64()
            );
            log::error!("[SYNC] {}", error_msg);
            total_result.errors.push(error_msg.clone());
            total_result.success = false;
            has_errors = true;
            break;
        }

        // Refresh config each iteration so changes to URL/API key or enabled status take effect
        match get_sync_config(repo_ctx).await {
            Ok(new_config) => {
                if new_config.api_url != config.api_url || new_config.api_key != config.api_key {
                    log::info!(
                        "[SYNC] Detected updated sync config during iteration {}. Using new API URL: {}",
                        iteration,
                        new_config.api_url
                    );
                }
                config = new_config;
            }
            Err(SyncError::SyncDisabled) => {
                let msg =
                    "Sync was disabled while a sync operation was running; stopping current sync";
                log::info!("[SYNC] {}", msg);
                total_result.errors.push(msg.to_string());
                total_result.success = false;
                has_errors = true;
                break;
            }
            Err(e) => {
                let msg = format!("Failed to refresh sync config during sync: {}", e);
                log::error!("[SYNC] {}", msg);
                total_result.errors.push(msg);
                total_result.success = false;
                has_errors = true;
                break;
            }
        }

        log::info!(
            "[SYNC] Iteration {} (elapsed {:.1}s): Collecting pending changes...",
            iteration,
            sync_start.elapsed().as_secs_f64()
        );
        let collect_start = Instant::now();

        // Collect pending changes for this batch
        let payload = match collect_pending_changes(repo_ctx, protocol).await {
            Ok(p) => p,
            Err(e) => {
                log::error!("[SYNC] Failed to collect pending changes: {}", e);
                total_result
                    .errors
                    .push(format!("Failed to collect pending changes: {}", e));
                total_result.success = false;
                has_errors = true;
                break;
            }
        };

        log::info!(
            "[SYNC] Collect took {:.2}s",
            collect_start.elapsed().as_secs_f64()
        );
        let batch_size = payload.row_count();

        log::info!(
            "[SYNC] Iteration {}: Found {} pending records ({} services, {} members, {} attendance, {} transactions, {} health metrics, {} staff, {} staff_attendance, {} other records, {} deletions, {} lead statuses, {} events)",
            iteration,
            batch_size,
            payload.services.len(),
            payload.members.len(),
            payload.attendance.len(),
            payload.transactions.len(),
            payload.health_metrics.len(),
            payload.staff.len(),
            payload.staff_attendance.len(),
            payload.records.len(),
            payload.deletions.len(),
            payload.prospect_statuses.len(),
            payload.events.len()
        );

        // If no pending records, we're done
        if batch_size == 0 {
            log::info!(
                "[SYNC] No more pending records after {} iterations (total elapsed {:.1}s)",
                iteration - 1,
                sync_start.elapsed().as_secs_f64()
            );
            break;
        }

        // Push this batch to API
        let push_start = Instant::now();
        let response = match push_to_api(&config, &payload).await {
            Ok(r) => {
                log::info!(
                    "[SYNC] Iteration {}: API responded in {:.2}s - success={}, services={}, members={}, attendance={}, transactions={}, health_metrics={}, staff={}, staff_attendance={}",
                    iteration,
                    push_start.elapsed().as_secs_f64(),
                    r.success,
                    r.services_synced,
                    r.members_synced,
                    r.attendance_synced,
                    r.transactions_synced,
                    r.health_metrics_synced,
                    r.staff_synced,
                    r.staff_attendance_synced
                );
                if let Some(ref errors) = r.errors {
                    if !errors.is_empty() {
                        log::warn!("Iteration {}: API returned errors: {:?}", iteration, errors);
                        total_result.errors.extend(errors.clone());
                    }
                }
                r
            }
            Err(e) => {
                let error_msg = format!("Iteration {}: Failed to push to API: {}", iteration, e);
                log::error!(
                    "[SYNC] {} (push took {:.2}s)",
                    error_msg,
                    push_start.elapsed().as_secs_f64()
                );
                total_result.errors.push(error_msg);
                total_result.success = false;
                has_errors = true;

                // The same pending records would be collected again, so stop and surface the error.
                break;
            }
        };

        // Mark as synced if successful
        if response.success {
            let mark_start = Instant::now();
            if let Err(e) = mark_synced(repo_ctx, &payload, &response).await {
                log::error!(
                    "Iteration {}: Failed to mark records as synced: {}",
                    iteration,
                    e
                );
                total_result.errors.push(format!(
                    "Iteration {}: Failed to mark records as synced: {}",
                    iteration, e
                ));
                total_result.success = false;
                has_errors = true;
                // Continue to next batch - don't break
                continue;
            }
            log::info!(
                "[SYNC] Iteration {}: mark_synced took {:.2}s",
                iteration,
                mark_start.elapsed().as_secs_f64()
            );

            // Accumulate successful sync counts
            total_result.members_synced += response.members_synced;
            total_result.attendance_synced += response.attendance_synced;
            total_result.transactions_synced += response.transactions_synced;
            total_result.services_synced += response.services_synced;
            total_result.health_metrics_synced += response.health_metrics_synced;
            total_result.staff_synced += response.staff_synced;
            total_result.staff_attendance_synced += response.staff_attendance_synced;
            total_result.records_synced += response.records_synced;
            total_result.deletions_applied += response.deletions_applied;

            log::info!(
                "Iteration {}: Successfully synced batch. Total so far: {} services, {} members, {} attendance, {} transactions, {} health metrics, {} staff, {} staff_attendance",
                iteration,
                total_result.services_synced,
                total_result.members_synced,
                total_result.attendance_synced,
                total_result.transactions_synced,
                total_result.health_metrics_synced,
                total_result.staff_synced,
                total_result.staff_attendance_synced
            );
        } else {
            log::warn!("Iteration {}: API returned success=false; stopping sync so the failed batch can be inspected", iteration);
            has_errors = true;
            total_result.success = false;
            break;
        }
    }

    // Normal cleanup path - always reset the flag
    if has_errors {
        let error_msg = if total_result.errors.is_empty() {
            "Sync completed with errors".to_string()
        } else {
            total_result.errors.join("; ")
        };
        let _ = sqlx::query(
            "UPDATE sync_state SET last_attempted_sync = CURRENT_TIMESTAMP, sync_in_progress = 0, last_error = ? WHERE id = 1"
        )
        .bind(&error_msg)
        .execute(&repo_ctx.pool)
        .await;
    } else {
        let _ = sqlx::query(
            "UPDATE sync_state SET last_successful_sync = CURRENT_TIMESTAMP, last_attempted_sync = CURRENT_TIMESTAMP, sync_in_progress = 0, last_error = NULL WHERE id = 1"
        )
        .execute(&repo_ctx.pool)
        .await;
    }

    let total_elapsed = sync_start.elapsed();
    if total_result.success {
        log::info!(
            "[SYNC] ========== Completed successfully in {:.1}s ({} iterations): {} services, {} members, {} attendance, {} transactions, {} health metrics, {} staff, {} staff_attendance synced",
            total_elapsed.as_secs_f64(),
            iteration - 1,
            total_result.services_synced,
            total_result.members_synced,
            total_result.attendance_synced,
            total_result.transactions_synced,
            total_result.health_metrics_synced,
            total_result.staff_synced,
            total_result.staff_attendance_synced
        );
    } else {
        log::warn!(
            "[SYNC] ========== Completed with errors in {:.1}s ({} iterations): {} services, {} members, {} attendance, {} transactions, {} health metrics, {} staff, {} staff_attendance. Errors: {:?}",
            total_elapsed.as_secs_f64(),
            iteration - 1,
            total_result.services_synced,
            total_result.members_synced,
            total_result.attendance_synced,
            total_result.transactions_synced,
            total_result.health_metrics_synced,
            total_result.staff_synced,
            total_result.staff_attendance_synced,
            total_result.errors
        );
    }

    Ok(total_result)
}

// Background sync manager
pub struct SyncManager {
    repo_ctx: RepositoryContext,
}

impl SyncManager {
    pub fn new(repo_ctx: RepositoryContext) -> Self {
        Self { repo_ctx }
    }

    pub fn start_background_sync(&self) {
        let repo_ctx = self.repo_ctx.clone();
        tauri::async_runtime::spawn(async move {
            // Clear any stale sync_in_progress from a previous run (e.g. app was closed during sync)
            if let Err(e) = sqlx::query("UPDATE sync_state SET sync_in_progress = 0 WHERE id = 1")
                .execute(&repo_ctx.pool)
                .await
            {
                log::warn!("Failed to reset sync_in_progress on startup: {}", e);
            } else {
                log::info!("[SYNC] Reset sync_in_progress flag on startup");
            }

            // A short tick: every FULL_SYNC_SECS a full sync runs as before, and in between a
            // sync starts as soon as notifications are waiting, so a payment reaches the
            // website's notifications within seconds.
            let mut tick = tokio::time::interval(tokio::time::Duration::from_secs(EVENT_CHECK_SECS));
            let full_every = std::time::Duration::from_secs(FULL_SYNC_SECS);
            let mut last_full: Option<Instant> = None;
            let mut quiet_until: Option<Instant> = None;

            loop {
                tick.tick().await;

                let full_due = last_full.map_or(true, |t| t.elapsed() >= full_every);
                if !full_due {
                    if quiet_until.map_or(false, |t| Instant::now() < t) {
                        continue;
                    }
                    if !events_waiting(&repo_ctx.pool).await {
                        continue;
                    }
                }

                // Check if sync is enabled
                let _config = match get_sync_config(&repo_ctx).await {
                    Ok(c) => c,
                    Err(SyncError::SyncDisabled) => {
                        log::debug!("Background sync skipped: sync is disabled");
                        last_full = Some(Instant::now());
                        continue;
                    }
                    Err(e) => {
                        log::warn!("Background sync skipped: {}", e);
                        last_full = Some(Instant::now());
                        continue;
                    }
                };

                // Check internet connectivity (simple check)
                if !Self::check_internet().await {
                    log::debug!("Background sync skipped: no internet connection");
                    last_full = Some(Instant::now());
                    quiet_until = Some(Instant::now() + std::time::Duration::from_secs(RETRY_AFTER_FAILURE_SECS));
                    continue;
                }

                log::info!(
                    "Starting background sync ({})",
                    if full_due { "scheduled" } else { "notifications waiting" }
                );
                last_full = Some(Instant::now());
                let ok = match sync_all(&repo_ctx).await {
                    Ok(result) => {
                        if result.success {
                            log::info!(
                                "Background sync successful: {} services, {} members, {} attendance, {} transactions, {} health metrics, {} staff, {} staff_attendance",
                                result.services_synced,
                                result.members_synced,
                                result.attendance_synced,
                                result.transactions_synced,
                                result.health_metrics_synced,
                                result.staff_synced,
                                result.staff_attendance_synced
                            );
                        } else {
                            log::warn!(
                                "Background sync completed with errors: {:?}",
                                result.errors
                            );
                        }
                        result.success
                    }
                    Err(e) => {
                        log::error!("Background sync failed: {}", e);
                        false
                    }
                };
                // A failing API is not retried every tick just because events wait.
                quiet_until = (!ok).then(|| Instant::now() + std::time::Duration::from_secs(RETRY_AFTER_FAILURE_SECS));
            }
        });
    }

    async fn check_internet() -> bool {
        // Simple connectivity check - try to connect to a reliable endpoint
        tokio::time::timeout(
            tokio::time::Duration::from_secs(3),
            reqwest::get("https://www.google.com"),
        )
        .await
        .is_ok()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_https_or_local_http_counts_as_secure() {
        assert!(is_secure_url("https://gym.example.com/api"));
        assert!(is_secure_url(" HTTPS://gym.example.com "));
        assert!(is_secure_url("http://localhost:4000/api"));
        assert!(is_secure_url("http://127.0.0.1/api"));
        assert!(!is_secure_url("http://gym.example.com/api"));
        assert!(!is_secure_url("http://localhost.evil.com/api"));
        assert!(!is_secure_url("ftp://gym.example.com"));
        assert!(!is_secure_url("gym.example.com"));
    }

    fn block_on<F: std::future::Future>(fut: F) -> F::Output {
        tokio::runtime::Runtime::new().expect("tokio runtime").block_on(fut)
    }

    /// What a protocol 2 API answers when it stored everything it was sent.
    pub(super) fn accept_all(payload: &SyncPayload) -> SyncResponse {
        let ok = |ids: Vec<i64>| Some(SyncResultData { successful: ids, failed: vec![] });
        let mut records: HashMap<String, SyncResultData> = HashMap::new();
        for r in &payload.records {
            records
                .entry(r.entity.clone())
                .or_insert_with(|| SyncResultData { successful: vec![], failed: vec![] })
                .successful
                .push(r.id);
        }
        SyncResponse {
            success: true,
            members_synced: payload.members.len() as i64,
            attendance_synced: payload.attendance.len() as i64,
            transactions_synced: payload.transactions.len() as i64,
            services_synced: payload.services.len() as i64,
            health_metrics_synced: payload.health_metrics.len() as i64,
            staff_synced: payload.staff.len() as i64,
            staff_attendance_synced: payload.staff_attendance.len() as i64,
            records_synced: payload.records.len() as i64,
            deletions_applied: payload.deletions.len() as i64,
            errors: None,
            timestamp: Utc::now().to_rfc3339(),
            results: Some(DetailedSyncResults {
                services: ok(payload.services.iter().map(|x| x.id).collect()),
                members: ok(payload.members.iter().map(|x| x.id).collect()),
                attendance: ok(payload.attendance.iter().map(|x| x.id).collect()),
                transactions: ok(payload.transactions.iter().map(|x| x.id).collect()),
                health_metrics: ok(payload.health_metrics.iter().map(|x| x.id).collect()),
                staff: ok(payload.staff.iter().map(|x| x.id).collect()),
                staff_attendance: ok(payload.staff_attendance.iter().map(|x| x.id).collect()),
                records: Some(records),
                deletions: ok(payload.deletions.iter().map(|d| d.queue_id).collect()),
                prospect_statuses: ok(payload.prospect_statuses.iter().map(|p| p.cloud_id).collect()),
                events: Some(UidResultData {
                    successful: payload.events.iter().map(|e| e.uid.clone()).collect(),
                    failed: vec![],
                }),
            }),
        }
    }

    /// Runs collect + mark until nothing is pending, as sync_all does against a happy API.
    async fn sync_everything(ctx: &RepositoryContext) {
        for _ in 0..50 {
            let payload = collect_pending_changes(ctx, 2).await.expect("collect");
            if payload.row_count() == 0 {
                return;
            }
            mark_synced(ctx, &payload, &accept_all(&payload)).await.expect("mark");
        }
        panic!("sync did not settle");
    }

    async fn seed(pool: &SqlitePool) -> (i64, i64) {
        let service: i64 = sqlx::query_scalar(
            "INSERT INTO service (name, period, price, category, usage_type, status)
             VALUES ('Monthly', 30, 1000, 'gym', 'unlimited', 'active') RETURNING id",
        )
        .fetch_one(pool)
        .await
        .unwrap();
        let member: i64 = sqlx::query_scalar(
            "INSERT INTO member (full_name, phone_number, subscription_start_date, subscription_end_date,
                                 subscription_status, status, service_id)
             VALUES ('Abebe', '0911', '2026-10-01 00:00:00', '2026-10-31 00:00:00', 'active', 'active', ?)
             RETURNING id",
        )
        .bind(service)
        .fetch_one(pool)
        .await
        .unwrap();
        (service, member)
    }

    async fn status_of(pool: &SqlitePool, table: &str, id: i64) -> (String, i64) {
        sqlx::query_as(&format!("SELECT sync_status, sync_rev FROM \"{}\" WHERE id = ?", table))
            .bind(id)
            .fetch_one(pool)
            .await
            .unwrap()
    }

    #[test]
    fn a_change_to_a_shown_column_is_sent_again_and_bookkeeping_is_not() {
        block_on(async {
            let pool = crate::db::test_pool().await;
            let ctx = RepositoryContext { pool: pool.clone() };
            let (_, member) = seed(&pool).await;
            sync_everything(&ctx).await;
            assert_eq!(status_of(&pool, "member", member).await.0, "synced");

            // updated_at is not sent, so touching it alone changes nothing.
            sqlx::query("UPDATE member SET updated_at = CURRENT_TIMESTAMP WHERE id = ?")
                .bind(member).execute(&pool).await.unwrap();
            assert_eq!(status_of(&pool, "member", member).await.0, "synced");

            // A renewal-style write that forgets mark_for_sync is still picked up.
            sqlx::query("UPDATE member SET subscription_end_date = '2026-12-31 00:00:00' WHERE id = ?")
                .bind(member).execute(&pool).await.unwrap();
            let (status, rev) = status_of(&pool, "member", member).await;
            assert_eq!(status, "pending");
            assert_eq!(rev, 1);
        });
    }

    #[test]
    fn an_edit_made_while_a_batch_is_in_flight_is_not_lost() {
        block_on(async {
            let pool = crate::db::test_pool().await;
            let ctx = RepositoryContext { pool: pool.clone() };
            let (_, member) = seed(&pool).await;

            let payload = collect_pending_changes(&ctx, 2).await.unwrap();
            sqlx::query("UPDATE member SET full_name = 'Abebe K.' WHERE id = ?")
                .bind(member).execute(&pool).await.unwrap();
            mark_synced(&ctx, &payload, &accept_all(&payload)).await.unwrap();

            assert_eq!(status_of(&pool, "member", member).await.0, "pending");
            let next = collect_pending_changes(&ctx, 2).await.unwrap();
            assert_eq!(next.members.len(), 1);
            assert_eq!(next.members[0].full_name, "Abebe K.");
        });
    }

    #[test]
    fn newer_tables_go_as_records_and_deletions_are_queued_once_synced() {
        block_on(async {
            let pool = crate::db::test_pool().await;
            let ctx = RepositoryContext { pool: pool.clone() };
            let (_, member) = seed(&pool).await;
            let addon: i64 = sqlx::query_scalar(
                "INSERT INTO additional_service (name, category, price) VALUES ('Sauna', 'recovery_wellness', 200)
                 RETURNING id",
            )
            .fetch_one(&pool).await.unwrap();

            let payload = collect_pending_changes(&ctx, 2).await.unwrap();
            let rec = payload
                .records
                .iter()
                .find(|r| r.entity == "additional_service" && r.id == addon)
                .expect("add-on sent as a record");
            assert_eq!(rec.data["name"], "Sauna");
            assert!(rec.data.get("sync_status").is_none(), "bookkeeping stays local");

            // A row the website never had leaves nothing to delete there.
            let unsynced: i64 = sqlx::query_scalar(
                "INSERT INTO usage_service (name, category, price) VALUES ('Day pass', 'daily_pass', 100) RETURNING id",
            )
            .fetch_one(&pool).await.unwrap();
            sqlx::query("DELETE FROM usage_service WHERE id = ?").bind(unsynced).execute(&pool).await.unwrap();
            let queued: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM sync_deletion").fetch_one(&pool).await.unwrap();
            assert_eq!(queued, 0);

            sync_everything(&ctx).await;
            sqlx::query("DELETE FROM attendance WHERE member_id = ?").bind(member).execute(&pool).await.unwrap();
            sqlx::query("DELETE FROM member WHERE id = ?").bind(member).execute(&pool).await.unwrap();

            let payload = collect_pending_changes(&ctx, 2).await.unwrap();
            assert!(payload.deletions.iter().any(|d| d.entity == "member" && d.id == member));
            mark_synced(&ctx, &payload, &accept_all(&payload)).await.unwrap();
            let left: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM sync_deletion").fetch_one(&pool).await.unwrap();
            assert_eq!(left, 0, "applied deletions leave the queue");
        });
    }

    #[test]
    fn sponsored_flag_goes_only_to_an_api_that_takes_it() {
        block_on(async {
            let pool = crate::db::test_pool().await;
            let ctx = RepositoryContext { pool: pool.clone() };
            let plan: i64 = sqlx::query_scalar(
                "INSERT INTO service (name, period, price, category, usage_type, status)
                 VALUES ('Partner plan', 30, 0, 'monthly', 'unlimited', 'active') RETURNING id",
            )
            .fetch_one(&pool).await.unwrap();
            let first = collect_pending_changes(&ctx, 5).await.unwrap();
            mark_synced(&ctx, &first, &accept_all(&first)).await.unwrap();
            assert_eq!(status_of(&pool, "service", plan).await.0, "synced");

            // Turning it on queues the plan again.
            crate::service::sponsored::set(&pool, crate::service::sponsored::Kind::Plan, plan, true)
                .await
                .unwrap();
            assert_eq!(status_of(&pool, "service", plan).await.0, "pending");

            // An API on protocol 4 would refuse the unknown field.
            let old = collect_pending_changes(&ctx, 4).await.unwrap();
            let sent = old.services.iter().find(|s| s.id == plan).unwrap();
            assert_eq!(sent.is_sponsored, None);
            assert!(!serde_json::to_string(sent).unwrap().contains("isSponsored"));

            let new = collect_pending_changes(&ctx, 5).await.unwrap();
            let sent = new.services.iter().find(|s| s.id == plan).unwrap();
            assert_eq!(sent.is_sponsored, Some(true));
            assert!(serde_json::to_string(sent).unwrap().contains("\"isSponsored\":true"));
        });
    }

    #[test]
    fn inventory_waits_for_an_api_that_files_it() {
        block_on(async {
            let pool = crate::db::test_pool().await;
            let ctx = RepositoryContext { pool: pool.clone() };
            let item: i64 = sqlx::query_scalar(
                "INSERT INTO inventory_item (name, unit_name, unit_price) VALUES ('Water', 'bottle', 25) RETURNING id",
            )
            .fetch_one(&pool).await.unwrap();

            // An API on protocol 3 would file it as a loose record and count it sent.
            let old = collect_pending_changes(&ctx, 3).await.unwrap();
            assert!(!old.records.iter().any(|r| r.entity == "inventory_item"));
            mark_synced(&ctx, &old, &accept_all(&old)).await.unwrap();
            assert_eq!(status_of(&pool, "inventory_item", item).await.0, "pending");

            let new = collect_pending_changes(&ctx, 4).await.unwrap();
            let rec = new
                .records
                .iter()
                .find(|r| r.entity == "inventory_item" && r.id == item)
                .expect("sent once the API takes inventory");
            assert_eq!(rec.data["name"], "Water");
            mark_synced(&ctx, &new, &accept_all(&new)).await.unwrap();
            assert_eq!(status_of(&pool, "inventory_item", item).await.0, "synced");
        });
    }

    #[test]
    fn protocol_1_gets_only_what_it_accepts() {
        block_on(async {
            let pool = crate::db::test_pool().await;
            let ctx = RepositoryContext { pool: pool.clone() };
            let (_, member) = seed(&pool).await;
            sqlx::query("INSERT INTO additional_service (name, category, price) VALUES ('Sauna', 'recovery_wellness', 200)")
                .execute(&pool).await.unwrap();
            sqlx::query("UPDATE service SET color = '#ff0000'").execute(&pool).await.unwrap();

            let payload = collect_pending_changes(&ctx, 1).await.unwrap();
            assert!(payload.records.is_empty());
            let json = serde_json::to_value(&payload).unwrap();
            assert!(json.get("records").is_none());
            assert!(json["services"][0].get("color").is_none());
            assert!(json["members"][0].get("trainerStaffId").is_none());
            assert_eq!(payload.members[0].id, member);
        });
    }

    #[test]
    fn a_lead_status_is_reported_once() {
        block_on(async {
            let pool = crate::db::test_pool().await;
            let ctx = RepositoryContext { pool: pool.clone() };
            sqlx::query(
                "INSERT INTO potential_customer (cloud_id, full_name, phone_number, registered_at, status, cloud_status_pushed)
                 VALUES (77, 'Lead', '0922', '2026-10-01 00:00:00', 'pending', 'pending')",
            )
            .execute(&pool).await.unwrap();
            sqlx::query("UPDATE potential_customer SET status = 'ignored' WHERE cloud_id = 77")
                .execute(&pool).await.unwrap();

            let payload = collect_pending_changes(&ctx, 2).await.unwrap();
            assert_eq!(payload.prospect_statuses.len(), 1);
            assert_eq!(payload.prospect_statuses[0].status, "ignored");
            mark_synced(&ctx, &payload, &accept_all(&payload)).await.unwrap();
            assert!(collect_pending_changes(&ctx, 2).await.unwrap().prospect_statuses.is_empty());

            // Deleting a lead tells the website to stop offering it as pending.
            sqlx::query("DELETE FROM potential_customer WHERE cloud_id = 77").execute(&pool).await.unwrap();
            let payload = collect_pending_changes(&ctx, 2).await.unwrap();
            assert!(payload.deletions.iter().any(|d| d.entity == "potential_customer" && d.id == 77));
        });
    }

    #[test]
    fn a_site_is_the_same_whatever_the_spelling() {
        assert!(same_site("https://api.gym.com", "https://API.gym.com/"));
        assert!(same_site("http://localhost:43124/api", "http://localhost:43124"));
        assert!(!same_site("http://localhost:43123", "http://localhost:43124"));
    }

    #[test]
    fn a_new_site_gets_everything_and_none_of_the_old_sites_queues() {
        block_on(async {
            let pool = crate::db::test_pool().await;
            let ctx = RepositoryContext { pool: pool.clone() };
            let exec = |sql: &'static str| {
                let pool = pool.clone();
                async move { sqlx::query(sql).execute(&pool).await.unwrap() }
            };
            exec("INSERT INTO service (id, name, period, price, category, usage_type, status)
                  VALUES (1, 'Monthly', 30, 1000, 'gym', 'unlimited', 'active')").await;
            exec("INSERT INTO member (id, full_name, phone_number, subscription_start_date, subscription_end_date,
                                      subscription_status, status, service_id)
                  VALUES (1, 'Abebe', '0911', '2026-10-01 00:00:00', '2026-10-31 00:00:00', 'active', 'active', 1),
                         (2, 'Sara', '0922', '2026-10-01 00:00:00', '2026-10-31 00:00:00', 'active', 'active', 1)").await;
            exec("INSERT INTO income_category (name) VALUES ('E2E fees')").await;
            exec("INSERT INTO potential_customer (cloud_id, full_name, phone_number, registered_at, status, cloud_status_pushed)
                  VALUES (77, 'Lead', '0933', '2026-10-01 00:00:00', 'ignored', 'pending')").await;

            // Everything reaches the first website, the lead status included.
            loop {
                let p = collect_pending_changes(&ctx, 3).await.unwrap();
                if p.row_count() == 0 { break; }
                mark_synced(&ctx, &p, &accept_all(&p)).await.unwrap();
            }
            // A deletion queued for that website.
            exec("DELETE FROM member WHERE id = 2").await;
            exec("UPDATE potential_customer SET status = 'converted' WHERE cloud_id = 77").await;
            let before = collect_pending_changes(&ctx, 3).await.unwrap();
            assert_eq!(before.deletions.len(), 1);
            assert_eq!(before.prospect_statuses.len(), 1);
            assert!(before.members.is_empty() && before.services.is_empty());

            reset_for_new_site(&pool).await.unwrap();

            let after = collect_pending_changes(&ctx, 3).await.unwrap();
            assert_eq!(after.services.len(), 1, "the plan goes again");
            assert_eq!(after.members.len(), 1, "the member goes again");
            assert!(after.records.iter().any(|r| r.entity == "income_category"), "records go again");
            assert!(after.deletions.is_empty(), "the new site never had the deleted member");
            assert!(after.prospect_statuses.is_empty(), "the old site's lead ids mean nothing there");

            // A batch the old site answers after the reset does not mark rows sent.
            mark_synced(&ctx, &before, &accept_all(&before)).await.unwrap();
            assert_eq!(collect_pending_changes(&ctx, 3).await.unwrap().members.len(), 1);
        });
    }
}

/// Runs the real sync against a running API. Not part of the normal run:
/// `FITLAB_SYNC_URL=http://localhost:43999 FITLAB_SYNC_KEY=... cargo test --lib live_api -- --ignored`
#[cfg(test)]
mod live_api {
    use super::*;

    #[test]
    #[ignore]
    fn live_api_round_trip() {
        let url = std::env::var("FITLAB_SYNC_URL").expect("FITLAB_SYNC_URL");
        let key = std::env::var("FITLAB_SYNC_KEY").expect("FITLAB_SYNC_KEY");
        tokio::runtime::Runtime::new().unwrap().block_on(async {
            let pool = crate::db::test_pool().await;
            let ctx = RepositoryContext { pool: pool.clone() };
            let exec = |sql: &'static str| {
                let pool = pool.clone();
                async move { sqlx::query(sql).execute(&pool).await.unwrap() }
            };
            crate::repository::settings::get_or_init(&pool).await.unwrap();
            sqlx::query("UPDATE system_settings SET sync_enabled = 1, sync_api_url = ?, sync_api_key = ?")
                .bind(&url).bind(&key).execute(&pool).await.unwrap();

            exec("INSERT INTO service (id, name, period, price, category, usage_type, status, color)
                  VALUES (1, 'Monthly', 30, 1000, 'gym', 'unlimited', 'active', '#00aa00')").await;
            exec("INSERT INTO staff (id, full_name, role, status) VALUES (1, 'Coach Dawit', 'Trainer', 'active')").await;
            exec("INSERT INTO member (id, full_name, phone_number, subscription_start_date, subscription_end_date,
                                      subscription_status, status, service_id, trainer_staff_id)
                  VALUES (1, 'Abebe', '0911', '2026-10-01 00:00:00', '2026-10-31 00:00:00', 'active', 'active', 1, 1),
                         (2, 'Sara', '0911', '2026-10-01 00:00:00', '2026-10-31 00:00:00', 'active', 'active', 1, NULL),
                         (3, 'Gone', '0933', '2026-10-01 00:00:00', '2026-10-31 00:00:00', 'active', 'active', 1, NULL)").await;
            exec("INSERT INTO member_relation (member_id, related_member_id, relation) VALUES (1, 2, 'spouse')").await;
            exec("INSERT INTO attendance (member_id, date) VALUES (1, '2026-10-08 07:00:00'), (3, '2026-10-08 08:00:00')").await;
            exec("INSERT INTO additional_service (id, name, category, price) VALUES (1, 'Sauna', 'recovery_wellness', 300)").await;
            exec("INSERT INTO member_additional_subscription (member_id, additional_service_id, variant_id, start_date, end_date, price_paid)
                  VALUES (1, 1, (SELECT id FROM additional_service_variant WHERE additional_service_id = 1 LIMIT 1),
                          '2026-10-01 00:00:00', '2026-10-31 00:00:00', 270)").await;
            exec("INSERT INTO usage_service (id, name, category, price) VALUES (1, 'Day pass', 'daily_pass', 150)").await;
            exec("INSERT INTO discount (id, code, name, discount_type, value) VALUES (1, 'TEN', 'Ten off', 'percentage', 10)").await;
            exec("INSERT INTO \"transaction\" (transaction_type, amount, transaction_date, description, member_id, service_id,
                                               payment_method_id, payment_status, original_amount, discount_amount, discount_id, discount_code)
                  VALUES ('income', 900, '2026-10-08 09:00:00', 'Monthly', 1, 1, (SELECT MIN(id) FROM payment_method), 'paid', 1000, 100, 1, 'TEN')").await;
            exec("INSERT INTO \"transaction\" (transaction_type, amount, transaction_date, description, member_id, additional_service_id, payment_status)
                  VALUES ('income', 270, '2026-10-08 09:05:00', 'Sauna', 1, 1, 'paid')").await;
            exec("INSERT INTO \"transaction\" (transaction_type, amount, transaction_date, description, usage_service_id, payment_status)
                  VALUES ('income', 150, '2026-10-08 09:10:00', 'Day pass', 1, 'paid')").await;
            exec("INSERT INTO \"transaction\" (id, transaction_type, amount, transaction_date, description, payment_status)
                  VALUES (100, 'income', 999, '2026-10-08 09:20:00', 'Old, to be cleared', 'paid')").await;
            exec("INSERT INTO freeze_history (member_id, kind, plan_name, start_date, reason)
                  VALUES (1, 'membership', 'Monthly', '2026-09-01 00:00:00', 'travel')").await;
            exec("INSERT INTO schedule_item (schedule_id, day_of_week, title, start_time, end_time, staff_id, room, color)
                  SELECT id, 1, 'Spinning', '06:00', '07:00', 1, 'Studio A', '#e11d48' FROM schedule LIMIT 1").await;
            exec("INSERT INTO member_group (id, name, service_id) VALUES (1, 'Family Abebe', 1)").await;
            exec("INSERT INTO member_group_member (group_id, member_id) VALUES (1, 1), (1, 2)").await;
            exec("INSERT INTO service_usage (usage_service_id, customer_type, member_id, customer_name, quantity, unit_price,
                                             total_amount, usage_date)
                  VALUES (1, 'member', 1, 'Abebe', 1, 150, 150, '2026-10-08 09:10:00')").await;

            let first = sync_all(&ctx).await.expect("first sync");
            println!("FIRST {:?}", first);
            assert!(first.success, "{:?}", first.errors);

            // Changes after the first sync: a renewal-style edit, a deleted member, a cleared payment.
            exec("UPDATE member SET subscription_end_date = '2026-11-30 00:00:00' WHERE id = 1").await;
            exec("DELETE FROM attendance WHERE member_id = 3").await;
            exec("DELETE FROM member WHERE id = 3").await;
            exec("DELETE FROM \"transaction\" WHERE id = 100").await;

            let second = sync_all(&ctx).await.expect("second sync");
            println!("SECOND {:?}", second);
            assert!(second.success, "{:?}", second.errors);
            assert!(second.deletions_applied >= 3, "{:?}", second);

            let left: i64 = sqlx::query_scalar(
                "SELECT (SELECT COUNT(*) FROM sync_deletion)
                      + (SELECT COUNT(*) FROM member WHERE sync_status <> 'synced')
                      + (SELECT COUNT(*) FROM member_additional_subscription WHERE sync_status <> 'synced')",
            )
            .fetch_one(&pool).await.unwrap();
            assert_eq!(left, 0, "everything settled");

            // A renewal after the fact reaches the website as its own notification.
            exec("UPDATE member SET subscription_start_date = '2026-11-30 00:00:00',
                                    subscription_end_date = '2026-12-30 00:00:00' WHERE id = 1").await;
            let third = sync_all(&ctx).await.expect("third sync");
            println!("THIRD {:?}", third);
            assert!(third.success, "{:?}", third.errors);
            let waiting: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM sync_event").fetch_one(&pool).await.unwrap();
            assert_eq!(waiting, 0, "delivered events leave the queue");
        });
    }
}

#[cfg(test)]
mod event_tests {
    use super::*;

    fn block_on<F: std::future::Future>(fut: F) -> F::Output {
        tokio::runtime::Runtime::new().expect("tokio runtime").block_on(fut)
    }

    async fn events(pool: &SqlitePool) -> Vec<(String, serde_json::Value)> {
        let rows: Vec<(String, String)> =
            sqlx::query_as("SELECT type, data FROM sync_event ORDER BY id").fetch_all(pool).await.unwrap();
        rows.into_iter().map(|(t, d)| (t, serde_json::from_str(&d).unwrap())).collect()
    }

    async fn exec(pool: &SqlitePool, sql: &str) {
        sqlx::query(sql).execute(pool).await.unwrap();
    }

    async fn seed(pool: &SqlitePool) {
        exec(pool, "INSERT INTO service (id, name, period, price, category, usage_type, status)
                    VALUES (1, 'Monthly', 30, 1000, 'gym', 'unlimited', 'active'),
                           (2, 'Quarterly', 90, 2700, 'gym', 'unlimited', 'active')").await;
        exec(pool, "INSERT INTO member (id, full_name, phone_number, subscription_start_date, subscription_end_date,
                                        subscription_status, status, service_id)
                    VALUES (1, 'Abebe', '0911', '2026-10-01 00:00:00', '2026-10-31 00:00:00', 'active', 'active', 1)").await;
    }

    #[test]
    fn a_paid_income_is_a_payment_and_nothing_else_is() {
        block_on(async {
            let pool = crate::db::test_pool().await;
            seed(&pool).await;
            exec(&pool, "INSERT INTO \"transaction\" (transaction_type, amount, transaction_date, description, member_id,
                                                      service_id, payment_method_id, payment_status)
                         VALUES ('income', 1000, '2026-10-08 09:00:00', 'Monthly', 1, 1, (SELECT MIN(id) FROM payment_method), 'paid')").await;
            exec(&pool, "INSERT INTO \"transaction\" (transaction_type, amount, transaction_date, description, payment_status)
                         VALUES ('expense', 300, '2026-10-08 09:00:00', 'Water', 'paid'),
                                ('negative_return', 100, '2026-10-08 09:00:00', 'Refund', 'paid')").await;
            let pending: i64 = sqlx::query_scalar(
                "INSERT INTO \"transaction\" (transaction_type, amount, transaction_date, description, member_id, payment_status)
                 VALUES ('income', 500, '2026-10-08 09:00:00', 'Later', 1, 'pending') RETURNING id",
            )
            .fetch_one(&pool).await.unwrap();

            let got = events(&pool).await;
            assert_eq!(got.len(), 1, "{:?}", got);
            assert_eq!(got[0].0, "payment");
            assert_eq!(got[0].1["amount"], 1000.0);
            assert_eq!(got[0].1["member_name"], "Abebe");
            assert_eq!(got[0].1["service_name"], "Monthly");
            assert!(got[0].1["payment_method"].is_string());

            // The pending invoice becomes a payment when it is paid, once.
            exec(&pool, &format!("UPDATE \"transaction\" SET payment_status = 'paid' WHERE id = {}", pending)).await;
            exec(&pool, &format!("UPDATE \"transaction\" SET notes = 'x' WHERE id = {}", pending)).await;
            let got = events(&pool).await;
            assert_eq!(got.len(), 2);
            assert_eq!(got[1].1["amount"], 500.0);
        });
    }

    #[test]
    fn a_plan_change_or_new_start_date_is_one_event() {
        block_on(async {
            let pool = crate::db::test_pool().await;
            seed(&pool).await;

            // Package change that also moves the dates: one event, the package change.
            exec(&pool, "UPDATE member SET service_id = 2, subscription_start_date = '2026-11-01 00:00:00',
                                           subscription_end_date = '2027-01-30 00:00:00' WHERE id = 1").await;
            // Same package, new start date (a renewal).
            exec(&pool, "UPDATE member SET subscription_start_date = '2027-01-30 00:00:00' WHERE id = 1").await;
            // Not changes worth a notification: the time of day, the end date, other fields.
            exec(&pool, "UPDATE member SET subscription_start_date = '2027-01-30 08:00:00' WHERE id = 1").await;
            exec(&pool, "UPDATE member SET subscription_end_date = '2027-05-01 00:00:00', full_name = 'Abebe K.' WHERE id = 1").await;

            let got = events(&pool).await;
            assert_eq!(got.len(), 2, "{:?}", got);
            assert_eq!(got[0].0, "package_changed");
            assert_eq!(got[0].1["old_service_name"], "Monthly");
            assert_eq!(got[0].1["new_service_name"], "Quarterly");
            assert_eq!(got[1].0, "start_date_changed");
            assert_eq!(got[1].1["old_start_date"], "2026-11-01 00:00:00");
            assert_eq!(got[1].1["new_start_date"], "2027-01-30 00:00:00");
        });
    }

    #[test]
    fn events_go_only_to_an_api_that_takes_them_and_leave_once_delivered() {
        block_on(async {
            let pool = crate::db::test_pool().await;
            let ctx = RepositoryContext { pool: pool.clone() };
            seed(&pool).await;
            exec(&pool, "UPDATE member SET service_id = 2 WHERE id = 1").await;
            // Past the wait for an audit entry naming who did it.
            exec(&pool, "UPDATE sync_event SET occurred_at = datetime('now', '-1 minutes')").await;

            assert!(collect_pending_changes(&ctx, 2).await.unwrap().events.is_empty());

            let payload = collect_pending_changes(&ctx, 3).await.unwrap();
            assert_eq!(payload.events.len(), 1);
            assert_eq!(payload.events[0].event_type, "package_changed");
            assert_eq!(payload.events[0].member_id, Some(1));
            assert!(payload.events[0].occurred_at.ends_with('Z'));
            let json = serde_json::to_value(&payload).unwrap();
            assert_eq!(json["events"][0]["type"], "package_changed");

            // Only what the API confirms leaves the queue.
            let mut response = super::tests::accept_all(&payload);
            response.results.as_mut().unwrap().events = Some(UidResultData { successful: vec![], failed: vec![] });
            mark_synced(&ctx, &payload, &response).await.unwrap();
            assert_eq!(events(&pool).await.len(), 1);
            mark_synced(&ctx, &payload, &super::tests::accept_all(&payload)).await.unwrap();
            assert_eq!(events(&pool).await.len(), 0);
        });
    }

    #[test]
    fn stale_events_are_dropped() {
        block_on(async {
            let pool = crate::db::test_pool().await;
            let ctx = RepositoryContext { pool: pool.clone() };
            exec(&pool, "INSERT INTO sync_event (uid, type, data, occurred_at)
                         VALUES ('old', 'payment', '{}', datetime('now', '-30 days')),
                                ('new', 'payment', '{}', datetime('now', '-1 days'))").await;
            let payload = collect_pending_changes(&ctx, 3).await.unwrap();
            assert_eq!(payload.events.iter().map(|e| e.uid.as_str()).collect::<Vec<_>>(), vec!["new"]);
        });
    }

    #[test]
    fn the_fast_path_waits_for_an_api_that_takes_events() {
        block_on(async {
            let pool = crate::db::test_pool().await;
            exec(&pool, "INSERT INTO sync_event (uid, type, data, occurred_at)
                         VALUES ('a', 'payment', '{}', datetime('now', '-1 minutes'))").await;
            exec(&pool, "UPDATE sync_state SET api_protocol = 2 WHERE id = 1").await;
            assert!(!events_waiting(&pool).await);
            exec(&pool, "UPDATE sync_state SET api_protocol = 3 WHERE id = 1").await;
            assert!(events_waiting(&pool).await);
        });
    }

    #[test]
    fn a_change_waits_for_its_audit_entry_and_names_who_made_it() {
        block_on(async {
            let pool = crate::db::test_pool().await;
            let ctx = RepositoryContext { pool: pool.clone() };
            let svc = crate::service::ServiceContext::new(ctx.clone());
            seed(&pool).await;
            exec(&pool, "UPDATE member SET service_id = 2 WHERE id = 1").await;
            exec(&pool, "UPDATE sync_state SET api_protocol = 3 WHERE id = 1").await;

            // Fresh and unclaimed: held back for the entry that is about to be written.
            assert!(collect_pending_changes(&ctx, 3).await.unwrap().events.is_empty());
            assert!(!events_waiting(&pool).await);

            svc.sign_in(crate::service::Session { user_id: 7, username: "nardo".into(), role: "admin".into(), permissions: Default::default() });
            crate::service::audit::log(&svc, "member", "plan_change", "member", 1, "Monthly -> Quarterly").await;
            assert!(events_waiting(&pool).await);

            let payload = collect_pending_changes(&ctx, 3).await.unwrap();
            assert_eq!(payload.events.len(), 1);
            let data = &payload.events[0].data;
            assert_eq!(data["actor_username"], "nardo");
            assert_eq!(data["actor_role"], "admin");
            let audit_id: i64 = sqlx::query_scalar("SELECT MAX(id) FROM audit_log").fetch_one(&pool).await.unwrap();
            assert_eq!(data["audit_id"], audit_id);
            assert_eq!(data["new_service_name"], "Quarterly", "the event's own data is kept");
        });
    }

    #[test]
    fn an_entry_about_something_else_claims_nothing() {
        block_on(async {
            let pool = crate::db::test_pool().await;
            let ctx = RepositoryContext { pool: pool.clone() };
            let svc = crate::service::ServiceContext::new(ctx.clone());
            seed(&pool).await;
            exec(&pool, "UPDATE member SET service_id = 2 WHERE id = 1").await;
            crate::service::audit::log(&svc, "member", "update", "member", 99, "someone else").await;
            crate::service::audit::log(&svc, "service", "update", "service", 1, "a price").await;

            let unclaimed: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM sync_event WHERE audit_id IS NULL")
                .fetch_one(&pool).await.unwrap();
            assert_eq!(unclaimed, 1);

            // After the wait it goes anyway, without a name: the app did it on its own.
            exec(&pool, "UPDATE sync_event SET occurred_at = datetime('now', '-1 minutes')").await;
            let payload = collect_pending_changes(&ctx, 3).await.unwrap();
            assert_eq!(payload.events.len(), 1);
            assert!(payload.events[0].data.get("actor_username").is_none());
        });
    }

    #[test]
    fn secrets_and_granted_scans_stay_here() {
        block_on(async {
            let pool = crate::db::test_pool().await;
            let ctx = RepositoryContext { pool: pool.clone() };
            exec(&pool, "INSERT INTO app_user (username, pin, role) VALUES ('cashier', '4321', 'staff')").await;
            exec(&pool, "INSERT INTO system_settings (id, installation_code) SELECT 1, 'INSTALL' WHERE NOT EXISTS (SELECT 1 FROM system_settings)").await;
            exec(&pool, "UPDATE system_settings SET license_token = 'LIC', sync_api_key = 'KEY', sms_afro_token = 'AFRO', gym_name = 'FitLab'").await;
            exec(&pool, "INSERT INTO device_terminal (name, kind, comm_key) VALUES ('Door', 'senseface_7a', 'SECRET')").await;
            exec(&pool, "INSERT INTO door_event_log (terminal_id, action, result)
                         VALUES ((SELECT MAX(id) FROM device_terminal), 'granted', 'ok'),
                                ((SELECT MAX(id) FROM device_terminal), 'denied', 'ok')").await;

            let payload = collect_pending_changes(&ctx, 3).await.unwrap();
            let rows = |entity: &str| payload.records.iter().filter(|r| r.entity == entity).collect::<Vec<_>>();

            let users = rows("app_user");
            assert!(users.iter().any(|r| r.data["username"] == "cashier"));
            assert!(users.iter().all(|r| r.data.get("pin").is_none()), "a login PIN must not leave");

            let settings = rows("system_settings");
            assert_eq!(settings.len(), 1);
            assert_eq!(settings[0].data["gym_name"], "FitLab");
            for secret in ["license_token", "sync_api_key", "sms_afro_token", "installation_code"] {
                assert!(settings[0].data.get(secret).is_none(), "{} must not leave", secret);
            }

            let terminals = rows("device_terminal");
            assert!(!terminals.is_empty());
            assert!(terminals.iter().all(|r| r.data.get("comm_key").is_none()));

            let doors = rows("door_event_log");
            assert_eq!(doors.len(), 1, "a granted scan is an attendance row already");
            assert_eq!(doors[0].data["action"], "denied");
            // Record tables now carry their timestamps.
            assert!(doors[0].data["created_at"].is_string());

            for local_only in ["device_credential", "device_enrollment", "device_command", "sync_event", "sync_deletion"] {
                assert!(rows(local_only).is_empty(), "{} is not synced", local_only);
            }
        });
    }

    #[test]
    fn a_queued_plan_is_keyed_by_its_member() {
        block_on(async {
            let pool = crate::db::test_pool().await;
            let ctx = RepositoryContext { pool: pool.clone() };
            seed(&pool).await;
            exec(&pool, "INSERT INTO member_queued_plan (member_id, service_id) VALUES (1, 2)").await;

            let payload = collect_pending_changes(&ctx, 3).await.unwrap();
            let queued: Vec<_> = payload.records.iter().filter(|r| r.entity == "member_queued_plan").collect();
            assert_eq!(queued.len(), 1);
            assert_eq!(queued[0].id, 1);

            mark_synced(&ctx, &payload, &super::tests::accept_all(&payload)).await.unwrap();
            let pending: i64 = sqlx::query_scalar(
                "SELECT COUNT(*) FROM member_queued_plan WHERE sync_status = 'pending' OR last_synced_at IS NULL",
            )
            .fetch_one(&pool).await.unwrap();
            assert_eq!(pending, 0);

            // A change sends it again; removing it queues a deletion by member.
            exec(&pool, "UPDATE member_queued_plan SET service_id = 1 WHERE member_id = 1").await;
            let again = collect_pending_changes(&ctx, 3).await.unwrap();
            assert!(again.records.iter().any(|r| r.entity == "member_queued_plan" && r.id == 1));
            exec(&pool, "DELETE FROM member_queued_plan WHERE member_id = 1").await;
            let gone: i64 = sqlx::query_scalar(
                "SELECT COUNT(*) FROM sync_deletion WHERE entity = 'member_queued_plan' AND local_id = 1",
            )
            .fetch_one(&pool).await.unwrap();
            assert_eq!(gone, 1);
        });
    }
}
