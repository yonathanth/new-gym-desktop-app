use argon2::{Argon2, PasswordHasher, PasswordHash, PasswordVerifier};
use argon2::password_hash::SaltString;
use rand_core::OsRng;
use crate::repository::{settings as settings_repo, RepositoryContext};

#[derive(Debug, thiserror::Error, serde::Serialize)]
pub enum PinError {
    #[error("validation_failed: {0}")]
    Validation(String),
    #[error("database_error")]
    Database,
}

impl From<sqlx::Error> for PinError { fn from(_: sqlx::Error) -> Self { PinError::Database } }

pub async fn is_enabled(repo_ctx: &RepositoryContext) -> Result<bool, PinError> {
    let rec = settings_repo::get_or_init(&repo_ctx.pool).await?;
    Ok(rec.pin_enabled != 0)
}

pub async fn enable(repo_ctx: &RepositoryContext, pin: &str) -> Result<bool, PinError> {
    if pin.trim().len() < 4 { return Err(PinError::Validation("PIN must be at least 4 digits".into())); }
    let salt = SaltString::generate(&mut OsRng);
    let argon2 = Argon2::default();
    let hash = argon2.hash_password(pin.as_bytes(), &salt)
        .map_err(|_| PinError::Validation("failed to hash pin".into()))?
        .to_string();
    // Upsert admin row
    sqlx::query("INSERT INTO app_user (username, pin) VALUES ('admin', ?) ON CONFLICT(username) DO UPDATE SET pin = excluded.pin, updated_at = CURRENT_TIMESTAMP")
        .bind(hash)
        .execute(&repo_ctx.pool)
        .await?;
    sqlx::query("UPDATE system_settings SET pin_enabled = 1, updated_at = CURRENT_TIMESTAMP WHERE id = (SELECT id FROM system_settings LIMIT 1)")
        .execute(&repo_ctx.pool)
        .await?;
    Ok(true)
}

pub async fn disable(repo_ctx: &RepositoryContext) -> Result<bool, PinError> {
    sqlx::query("UPDATE system_settings SET pin_enabled = 0, updated_at = CURRENT_TIMESTAMP WHERE id = (SELECT id FROM system_settings LIMIT 1)")
        .execute(&repo_ctx.pool)
        .await?;
    Ok(true)
}

pub async fn verify(repo_ctx: &RepositoryContext, pin: &str) -> Result<bool, PinError> {
    if pin.trim().is_empty() { return Err(PinError::Validation("PIN required".into())); }
    let row: Option<(String,)> = sqlx::query_as("SELECT pin FROM app_user WHERE username = 'admin'")
        .fetch_optional(&repo_ctx.pool)
        .await?;
    let Some((stored,)) = row else { return Ok(false) };
    let parsed = PasswordHash::new(&stored).map_err(|_| PinError::Database)?;
    let argon2 = Argon2::default();
    Ok(argon2.verify_password(pin.as_bytes(), &parsed).is_ok())
}


