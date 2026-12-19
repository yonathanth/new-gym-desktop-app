use chrono::{DateTime, Utc};
use serde::Serialize;
use sqlx::{FromRow, Row, SqlitePool};

use crate::repository::settings;

/// SMS config as stored in the single system_settings row.
#[derive(Debug, Clone, Serialize)]
pub struct SmsConfigRecord {
    /// SMS Ethiopia API key (the column name predates the switch from AfroMessage).
    pub sms_afro_token: Option<String>,
    pub sms_auto_send_enabled: i64,
    pub sms_reminder_days: Option<String>,
    pub sms_renewal_template: Option<String>,
    pub sms_registration_template: Option<String>,
    pub sms_renewal_thank_you_template: Option<String>,
    pub sms_measurement_progress_template: Option<String>,
    pub sms_welcome_enabled: i64,
    pub sms_thank_you_enabled: i64,
    pub sms_progress_enabled: i64,
    pub sms_renewal_last_run: Option<String>,
}

pub async fn get_sms_config(pool: &SqlitePool) -> Result<SmsConfigRecord, sqlx::Error> {
    let settings_row = settings::get_or_init(pool).await?;
    let row = sqlx::query(
        "SELECT sms_afro_token, sms_auto_send_enabled, sms_reminder_days, sms_renewal_template,
                sms_registration_template, sms_renewal_thank_you_template, sms_measurement_progress_template,
                sms_welcome_enabled, sms_thank_you_enabled, sms_progress_enabled, sms_renewal_last_run
           FROM system_settings WHERE id = ?",
    )
    .bind(settings_row.id)
    .fetch_one(pool)
    .await?;

    Ok(SmsConfigRecord {
        sms_afro_token: row.get("sms_afro_token"),
        sms_auto_send_enabled: row
            .get::<Option<i64>, _>("sms_auto_send_enabled")
            .unwrap_or(0),
        sms_reminder_days: row.get("sms_reminder_days"),
        sms_renewal_template: row.get("sms_renewal_template"),
        sms_registration_template: row.get("sms_registration_template"),
        sms_renewal_thank_you_template: row.get("sms_renewal_thank_you_template"),
        sms_measurement_progress_template: row.get("sms_measurement_progress_template"),
        sms_welcome_enabled: row.get("sms_welcome_enabled"),
        sms_thank_you_enabled: row.get("sms_thank_you_enabled"),
        sms_progress_enabled: row.get("sms_progress_enabled"),
        sms_renewal_last_run: row.get("sms_renewal_last_run"),
    })
}

/// The on/off switch and template of each kind of message, as saved from Settings.
pub struct SmsConfigUpdate<'a> {
    pub auto_send_enabled: bool,
    pub reminder_days: Option<&'a str>,
    pub renewal_template: Option<&'a str>,
    pub registration_template: Option<&'a str>,
    pub renewal_thank_you_template: Option<&'a str>,
    pub measurement_progress_template: Option<&'a str>,
    pub welcome_enabled: bool,
    pub thank_you_enabled: bool,
    pub progress_enabled: bool,
}

/// Update non-token SMS config (token updated separately so we don't clear it when omitted).
pub async fn update_sms_config(pool: &SqlitePool, c: &SmsConfigUpdate<'_>) -> Result<(), sqlx::Error> {
    let settings_row = settings::get_or_init(pool).await?;
    let result = sqlx::query(
        "UPDATE system_settings SET sms_auto_send_enabled = ?, sms_reminder_days = ?, sms_renewal_template = ?,
                sms_registration_template = ?, sms_renewal_thank_you_template = ?, sms_measurement_progress_template = ?,
                sms_welcome_enabled = ?, sms_thank_you_enabled = ?, sms_progress_enabled = ?,
                updated_at = CURRENT_TIMESTAMP
          WHERE id = ?",
    )
    .bind(c.auto_send_enabled as i64)
    .bind(c.reminder_days)
    .bind(c.renewal_template)
    .bind(c.registration_template)
    .bind(c.renewal_thank_you_template)
    .bind(c.measurement_progress_template)
    .bind(c.welcome_enabled as i64)
    .bind(c.thank_you_enabled as i64)
    .bind(c.progress_enabled as i64)
    .bind(settings_row.id)
    .execute(pool)
    .await?;
    if result.rows_affected() == 0 {
        return Err(sqlx::Error::RowNotFound);
    }
    Ok(())
}

/// Records the local date of the last automatic renewal-reminder run.
pub async fn set_renewal_last_run(pool: &SqlitePool, date: &str) -> Result<(), sqlx::Error> {
    sqlx::query("UPDATE system_settings SET sms_renewal_last_run = ? WHERE id = (SELECT id FROM system_settings LIMIT 1)")
        .bind(date)
        .execute(pool)
        .await?;
    Ok(())
}

/// Update SMS API token only (call when user explicitly sets/changes token).
pub async fn update_sms_token(
    pool: &SqlitePool,
    sms_afro_token: Option<&str>,
) -> Result<(), sqlx::Error> {
    let settings_row = settings::get_or_init(pool).await?;
    let result = sqlx::query("UPDATE system_settings SET sms_afro_token = ?, updated_at = CURRENT_TIMESTAMP WHERE id = ?")
        .bind(sms_afro_token)
        .bind(settings_row.id)
        .execute(pool)
        .await?;
    if result.rows_affected() == 0 {
        return Err(sqlx::Error::RowNotFound);
    }
    Ok(())
}

#[derive(Debug, Clone, Serialize, FromRow)]
pub struct SmsMessageRecord {
    pub id: i64,
    pub message_id: Option<String>,
    pub member_id: Option<i64>,
    pub phone_number: String,
    pub message: String,
    pub status: String,
    pub campaign_id: Option<String>,
    pub sent_at: Option<String>,
    pub delivered_at: Option<String>,
    pub error_message: Option<String>,
    pub created_at: String,
    /// The prospect it went to (0088); None for members and typed-in numbers.
    pub potential_customer_id: Option<i64>,
}

pub async fn insert_sms_message(
    pool: &SqlitePool,
    message_id: Option<&str>,
    member_id: Option<i64>,
    potential_customer_id: Option<i64>,
    phone_number: &str,
    message: &str,
    status: &str,
    campaign_id: Option<&str>,
    sent_at: Option<DateTime<Utc>>,
    error_message: Option<&str>,
) -> Result<i64, sqlx::Error> {
    let sent_at_str = sent_at.map(|t| t.to_rfc3339());
    let result = sqlx::query(
        "INSERT INTO sms_message (message_id, member_id, potential_customer_id, phone_number, message, status, campaign_id, sent_at, error_message) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?)",
    )
    .bind(message_id)
    .bind(member_id)
    .bind(potential_customer_id)
    .bind(phone_number)
    .bind(message)
    .bind(status)
    .bind(campaign_id)
    .bind(sent_at_str.as_deref())
    .bind(error_message)
    .execute(pool)
    .await?;
    Ok(result.last_insert_rowid())
}

pub async fn list_sms_messages(
    pool: &SqlitePool,
    created_after: Option<DateTime<Utc>>,
    limit: i64,
    offset: i64,
) -> Result<Vec<SmsMessageRecord>, sqlx::Error> {
    let limit = limit.clamp(1, 500);
    let offset = offset.max(0);

    let query = if let Some(cutoff) = created_after {
        sqlx::query_as::<_, SmsMessageRecord>(
            "SELECT id, message_id, member_id, phone_number, message, status, campaign_id, sent_at, delivered_at, error_message, created_at, potential_customer_id FROM sms_message WHERE created_at >= ? ORDER BY created_at DESC LIMIT ? OFFSET ?",
        )
        .bind(cutoff.to_rfc3339())
        .bind(limit)
        .bind(offset)
    } else {
        sqlx::query_as::<_, SmsMessageRecord>(
            "SELECT id, message_id, member_id, phone_number, message, status, campaign_id, sent_at, delivered_at, error_message, created_at, potential_customer_id FROM sms_message ORDER BY created_at DESC LIMIT ? OFFSET ?",
        )
        .bind(limit)
        .bind(offset)
    };

    let rows = query.fetch_all(pool).await?;
    Ok(rows)
}

pub async fn get_sms_message_by_id(
    pool: &SqlitePool,
    id: i64,
) -> Result<Option<SmsMessageRecord>, sqlx::Error> {
    let row = sqlx::query_as::<_, SmsMessageRecord>(
        "SELECT id, message_id, member_id, phone_number, message, status, campaign_id, sent_at, delivered_at, error_message, created_at, potential_customer_id FROM sms_message WHERE id = ?",
    )
    .bind(id)
    .fetch_optional(pool)
    .await?;
    Ok(row)
}

pub async fn count_sms_messages(
    pool: &SqlitePool,
    created_after: Option<DateTime<Utc>>,
) -> Result<i64, sqlx::Error> {
    let count: (i64,) = if let Some(cutoff) = created_after {
        sqlx::query_as("SELECT COUNT(*) FROM sms_message WHERE created_at >= ?")
            .bind(cutoff.to_rfc3339())
            .fetch_one(pool)
            .await?
    } else {
        sqlx::query_as("SELECT COUNT(*) FROM sms_message")
            .fetch_one(pool)
            .await?
    };
    Ok(count.0)
}

/// Messages the provider accepted recently whose delivery is not settled yet:
/// (row id, provider message id).
pub async fn list_unsettled_messages(pool: &SqlitePool, limit: i64) -> Result<Vec<(i64, String)>, sqlx::Error> {
    sqlx::query_as(
        "SELECT id, message_id FROM sms_message
          WHERE message_id IS NOT NULL AND message_id <> '' AND status IN ('queued', 'sent')
            AND created_at >= datetime('now', '-3 days')
          ORDER BY created_at DESC LIMIT ?",
    )
    .bind(limit)
    .fetch_all(pool)
    .await
}

/// Stores a delivery status reported by the provider.
pub async fn update_sms_status(pool: &SqlitePool, id: i64, status: &str) -> Result<(), sqlx::Error> {
    sqlx::query(
        "UPDATE sms_message SET status = ?,
                delivered_at = CASE WHEN ? = 'delivered' THEN COALESCE(delivered_at, ?) ELSE delivered_at END
          WHERE id = ? AND status <> ?",
    )
    .bind(status)
    .bind(status)
    .bind(Utc::now().to_rfc3339())
    .bind(id)
    .bind(status)
    .execute(pool)
    .await?;
    Ok(())
}

/// A membership package with its own renewal reminder days, if any (JSON list).
#[derive(Debug, Clone, FromRow)]
pub struct ServiceReminderDaysRecord {
    pub id: i64,
    pub name: String,
    pub period: i64,
    pub status: String,
    pub sms_reminder_days: Option<String>,
}

/// Every membership package with its reminder days, active ones first.
pub async fn list_service_reminder_days(pool: &SqlitePool) -> Result<Vec<ServiceReminderDaysRecord>, sqlx::Error> {
    sqlx::query_as::<_, ServiceReminderDaysRecord>(
        "SELECT id, name, period, status, sms_reminder_days FROM service \
          ORDER BY CASE WHEN status = 'active' THEN 0 ELSE 1 END, period, name",
    )
    .fetch_all(pool)
    .await
}

/// Sets one package's reminder days (JSON list), or clears them (None) so the gym-wide
/// list applies. Returns false when there is no such package.
pub async fn set_service_reminder_days(pool: &SqlitePool, service_id: i64, days_json: Option<&str>) -> Result<bool, sqlx::Error> {
    let res = sqlx::query("UPDATE service SET sms_reminder_days = ? WHERE id = ?")
        .bind(days_json)
        .bind(service_id)
        .execute(pool)
        .await?;
    Ok(res.rows_affected() > 0)
}
