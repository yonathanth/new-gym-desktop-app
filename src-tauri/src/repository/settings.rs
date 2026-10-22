use chrono::{DateTime, Utc};
use serde::Serialize;
use sqlx::{FromRow, SqlitePool};

#[derive(Debug, Clone, Serialize, FromRow)]
pub struct SystemSettingsRecord {
    pub id: i64,
    pub installation_code: String,
    pub gym_name: Option<String>,
    pub website_url: Option<String>,
    pub calendar_system: String,
    pub license_token: Option<String>,
    pub pin_enabled: i64,
    pub attendance_session_timeout_minutes: i64,
    pub trainer_add_on_default_amount: f64,
    pub registration_fee_default_amount: f64,
    #[sqlx(default)]
    pub group_assign_enabled: i64,
    #[sqlx(default)]
    pub relink_enabled: i64,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

pub async fn get_current(pool: &SqlitePool) -> Result<SystemSettingsRecord, sqlx::Error> {
    crate::db::ensure_attendance_session_timeout_column(pool).await?;
    crate::db::ensure_trainer_add_on_default_amount_column(pool).await?;
    crate::db::ensure_registration_fee_default_amount_column(pool).await?;
    sqlx::query_as::<_, SystemSettingsRecord>(
        "SELECT id, installation_code, gym_name, website_url, calendar_system, license_token, pin_enabled, attendance_session_timeout_minutes, trainer_add_on_default_amount, registration_fee_default_amount, group_assign_enabled, relink_enabled, created_at, updated_at FROM system_settings LIMIT 1",
    )
    .fetch_one(pool)
    .await
}

pub async fn get_or_init(pool: &SqlitePool) -> Result<SystemSettingsRecord, sqlx::Error> {
    match get_current(pool).await {
        Ok(row) => Ok(row),
        Err(sqlx::Error::RowNotFound) => {
            // Generate a simple installation code without extra deps
            let code = format!("GYM-{}", Utc::now().timestamp());
            sqlx::query(
                "INSERT INTO system_settings (installation_code, gym_name, website_url, calendar_system) VALUES (?, NULL, NULL, 'gc')",
            )
            .bind(code)
            .execute(pool)
            .await?;
            get_current(pool).await
        }
        Err(e) => Err(e),
    }
}

pub async fn update_calendar_system(
    pool: &SqlitePool,
    system: &str,
) -> Result<SystemSettingsRecord, sqlx::Error> {
    // Ensure row exists
    let _ = get_or_init(pool).await?;
    sqlx::query(
        "UPDATE system_settings SET calendar_system = ?, updated_at = CURRENT_TIMESTAMP WHERE id = (SELECT id FROM system_settings LIMIT 1)",
    )
    .bind(system)
    .execute(pool)
    .await?;
    get_current(pool).await
}

pub async fn update_gym_name(
    pool: &SqlitePool,
    gym_name: &str,
) -> Result<SystemSettingsRecord, sqlx::Error> {
    // Ensure row exists
    let _ = get_or_init(pool).await?;
    sqlx::query(
        "UPDATE system_settings SET gym_name = ?, updated_at = CURRENT_TIMESTAMP WHERE id = (SELECT id FROM system_settings LIMIT 1)",
    )
    .bind(gym_name)
    .execute(pool)
    .await?;
    get_current(pool).await
}

/// Minutes after check-in after which a visit is treated as "likely left" (floor session).
pub async fn get_attendance_session_timeout_minutes(pool: &SqlitePool) -> Result<i64, sqlx::Error> {
    let _ = get_or_init(pool).await?;
    let (m,): (i64,) = sqlx::query_as(
        "SELECT attendance_session_timeout_minutes FROM system_settings LIMIT 1",
    )
    .fetch_one(pool)
    .await?;
    Ok(m)
}

pub async fn update_attendance_session_timeout_minutes(
    pool: &SqlitePool,
    minutes: i64,
) -> Result<SystemSettingsRecord, sqlx::Error> {
    let _ = get_or_init(pool).await?;
    sqlx::query(
        "UPDATE system_settings SET attendance_session_timeout_minutes = ?, updated_at = CURRENT_TIMESTAMP WHERE id = (SELECT id FROM system_settings LIMIT 1)",
    )
    .bind(minutes)
    .execute(pool)
    .await?;
    get_current(pool).await
}

pub async fn update_trainer_add_on_default_amount(
    pool: &SqlitePool,
    amount: f64,
) -> Result<SystemSettingsRecord, sqlx::Error> {
    let _ = get_or_init(pool).await?;
    sqlx::query(
        "UPDATE system_settings SET trainer_add_on_default_amount = ?, updated_at = CURRENT_TIMESTAMP WHERE id = (SELECT id FROM system_settings LIMIT 1)",
    )
    .bind(amount)
    .execute(pool)
    .await?;
    get_current(pool).await
}

pub async fn update_registration_fee_default_amount(
    pool: &SqlitePool,
    amount: f64,
) -> Result<SystemSettingsRecord, sqlx::Error> {
    let _ = get_or_init(pool).await?;
    sqlx::query(
        "UPDATE system_settings SET registration_fee_default_amount = ?, updated_at = CURRENT_TIMESTAMP WHERE id = (SELECT id FROM system_settings LIMIT 1)",
    )
    .bind(amount)
    .execute(pool)
    .await?;
    get_current(pool).await
}

pub async fn update_group_assign_enabled(
    pool: &SqlitePool,
    enabled: bool,
) -> Result<SystemSettingsRecord, sqlx::Error> {
    let _ = get_or_init(pool).await?;
    sqlx::query(
        "UPDATE system_settings SET group_assign_enabled = ?, updated_at = CURRENT_TIMESTAMP WHERE id = (SELECT id FROM system_settings LIMIT 1)",
    )
    .bind(enabled as i64)
    .execute(pool)
    .await?;
    get_current(pool).await
}

/// Whether grouping members who are already registered is switched on.
pub async fn group_assign_enabled(pool: &SqlitePool) -> Result<bool, sqlx::Error> {
    Ok(get_or_init(pool).await?.group_assign_enabled != 0)
}

pub async fn update_relink_enabled(
    pool: &SqlitePool,
    enabled: bool,
) -> Result<SystemSettingsRecord, sqlx::Error> {
    let _ = get_or_init(pool).await?;
    sqlx::query(
        "UPDATE system_settings SET relink_enabled = ?, updated_at = CURRENT_TIMESTAMP WHERE id = (SELECT id FROM system_settings LIMIT 1)",
    )
    .bind(enabled as i64)
    .execute(pool)
    .await?;
    get_current(pool).await
}

/// Whether "Relink all" is switched on.
pub async fn relink_enabled(pool: &SqlitePool) -> Result<bool, sqlx::Error> {
    Ok(get_or_init(pool).await?.relink_enabled != 0)
}
