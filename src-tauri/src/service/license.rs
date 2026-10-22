use serde::{Deserialize, Serialize};
use chrono::{DateTime, Utc};

use crate::repository::{settings as settings_repo, RepositoryContext};
use base64::Engine;

#[derive(Debug, thiserror::Error, Serialize)]
pub enum LicenseError {
    #[error("validation_failed: {0}")]
    Validation(String),
    #[error("database_error")]
    Database,
}

impl From<sqlx::Error> for LicenseError { fn from(_: sqlx::Error) -> Self { LicenseError::Database } }

#[derive(Debug, Serialize)]
pub struct LicenseStatusDto {
    pub licensed: bool,
    pub mode: Option<String>,
    pub expires_at: Option<DateTime<Utc>>, // only for periodic
    pub installation_code: String,
    pub gym_name: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct LicenseDto { pub token: String }

// Minimal base64url decode (no padding)
fn b64u_decode(s: &str) -> Result<Vec<u8>, LicenseError> {
    let pad = "=".repeat((4 - (s.len() % 4)) % 4);
    let b64 = s.replace('-', "+").replace('_', "/") + &pad;
    base64::engine::general_purpose::STANDARD
        .decode(b64.as_bytes())
        .map_err(|_| LicenseError::Validation("invalid base64".into()))
}

#[derive(Deserialize)]
struct Header { alg: String, kid: String }

#[derive(Deserialize)]
struct Payload {
    v: u32,
    #[serde(rename = "type")] type_: String,
    did: String,
    iat: String,
    #[serde(default)] mode: Option<String>,
    #[serde(default)] exp: Option<String>,
    #[serde(default)] note: Option<String>,
}

fn get_public_key() -> Result<ed25519_dalek::VerifyingKey, LicenseError> {
    // Embedded public key (base64/base64url, 32 bytes)
    const EMBEDDED_PK_B64: &str = "gXhoWl2ds5Oup3/ygy3LI7ZN2X14/KoE5sddUvlAYio=";
    let raw = b64u_decode(EMBEDDED_PK_B64)?;
    let vk = ed25519_dalek::VerifyingKey::from_bytes(
        &raw.try_into().map_err(|_| LicenseError::Validation("invalid public key".into()))?
    ).map_err(|_| LicenseError::Validation("invalid public key".into()))?;
    Ok(vk)
}

fn verify_token(token: &str) -> Result<Payload, LicenseError> {
    let parts: Vec<&str> = token.split('.').collect();
    if parts.len() != 3 { return Err(LicenseError::Validation("invalid token format".into())); }
    let header_bytes = b64u_decode(parts[0])?;
    let payload_bytes = b64u_decode(parts[1])?;
    let sig_bytes = b64u_decode(parts[2])?;

    let header: Header = serde_json::from_slice(&header_bytes).map_err(|_| LicenseError::Validation("invalid header".into()))?;
    if header.alg != "Ed25519" { return Err(LicenseError::Validation("unsupported alg".into())); }
    let payload: Payload = serde_json::from_slice(&payload_bytes).map_err(|_| LicenseError::Validation("invalid payload".into()))?;

    let message = [parts[0].as_bytes(), b".", parts[1].as_bytes()].concat();
    let sig = ed25519_dalek::Signature::from_slice(&sig_bytes).map_err(|_| LicenseError::Validation("invalid signature".into()))?;
    let vk = get_public_key()?;
    vk.verify_strict(&message, &sig).map_err(|_| LicenseError::Validation("signature verification failed".into()))?;

    Ok(payload)
}

pub async fn get_status(repo_ctx: &RepositoryContext) -> Result<LicenseStatusDto, LicenseError> {
    let rec = settings_repo::get_or_init(&repo_ctx.pool).await?;
    let token = rec.license_token;
    if let Some(token) = token {
        if token == "ROOT:UNLICENSED" {
            return Ok(LicenseStatusDto {
                licensed: false,
                mode: None,
                expires_at: None,
                installation_code: rec.installation_code,
                gym_name: rec.gym_name,
            });
        }
        if token == "ROOT:unlimited" {
            return Ok(LicenseStatusDto {
                licensed: true,
                mode: Some("unlimited".into()),
                expires_at: None,
                installation_code: rec.installation_code,
                gym_name: rec.gym_name,
            });
        }
        if token.starts_with("ROOT:periodic:") {
            let exp_str = token.trim_start_matches("ROOT:periodic:");
            if let Ok(exp_dt) = exp_str.parse::<DateTime<Utc>>() {
                let now = Utc::now();
                if exp_dt <= now {
                    // Periodic license expired! Invalidate installation code so previous tokens cannot be reused
                    let new_code = format!("GYM-{}", Utc::now().timestamp());
                    let _ = sqlx::query("UPDATE system_settings SET license_token = 'ROOT:UNLICENSED', installation_code = ?, updated_at = CURRENT_TIMESTAMP WHERE id = (SELECT id FROM system_settings LIMIT 1)")
                        .bind(&new_code)
                        .execute(&repo_ctx.pool)
                        .await;

                    return Ok(LicenseStatusDto {
                        licensed: false,
                        mode: None,
                        expires_at: Some(exp_dt),
                        installation_code: new_code,
                        gym_name: rec.gym_name,
                    });
                }
                return Ok(LicenseStatusDto {
                    licensed: true,
                    mode: Some("periodic".into()),
                    expires_at: Some(exp_dt),
                    installation_code: rec.installation_code,
                    gym_name: rec.gym_name,
                });
            }
        }
        if let Ok(payload) = verify_token(&token) {
            let now = Utc::now();
            if let Some(exp) = payload.exp.as_deref() {
                if let Ok(exp_dt) = exp.parse::<DateTime<Utc>>() {
                    if exp_dt < now {
                        let new_code = format!("GYM-{}", Utc::now().timestamp());
                        let _ = sqlx::query("UPDATE system_settings SET license_token = 'ROOT:UNLICENSED', installation_code = ?, updated_at = CURRENT_TIMESTAMP WHERE id = (SELECT id FROM system_settings LIMIT 1)")
                            .bind(&new_code)
                            .execute(&repo_ctx.pool)
                            .await;

                        return Ok(LicenseStatusDto {
                            licensed: false,
                            mode: None,
                            expires_at: Some(exp_dt),
                            installation_code: new_code,
                            gym_name: rec.gym_name,
                        });
                    }
                    return Ok(LicenseStatusDto { licensed: true, mode: payload.mode.clone(), expires_at: Some(exp_dt), installation_code: rec.installation_code, gym_name: rec.gym_name });
                }
            }
            return Ok(LicenseStatusDto { licensed: true, mode: payload.mode.clone(), expires_at: None, installation_code: rec.installation_code, gym_name: rec.gym_name });
        }
    }
    Ok(LicenseStatusDto { licensed: false, mode: None, expires_at: None, installation_code: rec.installation_code, gym_name: rec.gym_name })
}

pub async fn root_set_license(
    repo_ctx: &RepositoryContext,
    licensed: bool,
    mode: &str,
    expires_at: Option<String>,
) -> Result<LicenseStatusDto, LicenseError> {
    let new_code = format!("GYM-{}", Utc::now().timestamp());
    if !licensed {
        // Regenerate installation code to invalidate all previously issued tokens for this machine
        sqlx::query("UPDATE system_settings SET license_token = 'ROOT:UNLICENSED', installation_code = ?, updated_at = CURRENT_TIMESTAMP WHERE id = (SELECT id FROM system_settings LIMIT 1)")
            .bind(new_code)
            .execute(&repo_ctx.pool)
            .await?;
    } else {
        let token_val = if mode == "periodic" {
            let exp_str = expires_at.unwrap_or_else(|| {
                (Utc::now() + chrono::Duration::days(30)).to_rfc3339()
            });
            format!("ROOT:periodic:{}", exp_str)
        } else {
            "ROOT:unlimited".to_string()
        };

        // When updating license configuration in root, rotate installation_code to invalidate old tokens
        sqlx::query("UPDATE system_settings SET license_token = ?, installation_code = ?, updated_at = CURRENT_TIMESTAMP WHERE id = (SELECT id FROM system_settings LIMIT 1)")
            .bind(token_val)
            .bind(new_code)
            .execute(&repo_ctx.pool)
            .await?;
    }

    get_status(repo_ctx).await
}

pub async fn apply_license(repo_ctx: &RepositoryContext, token: &str) -> Result<LicenseDto, LicenseError> {
    let rec = settings_repo::get_or_init(&repo_ctx.pool).await?;
    let payload = verify_token(token)?;
    // did must match installation_code
    if payload.did != rec.installation_code { return Err(LicenseError::Validation("device code mismatch".into())); }
    // type must be license
    if payload.type_ != "license" { return Err(LicenseError::Validation("not a license token".into())); }
    // if periodic, ensure exp parses and is future
    if let Some(exp) = payload.exp.as_deref() {
        let exp_dt = exp.parse::<DateTime<Utc>>().map_err(|_| LicenseError::Validation("invalid expiry".into()))?;
        if exp_dt <= Utc::now() { return Err(LicenseError::Validation("license expired".into())); }
    }
    // persist token
    sqlx::query("UPDATE system_settings SET license_token = ?, updated_at = CURRENT_TIMESTAMP WHERE id = (SELECT id FROM system_settings LIMIT 1)")
        .bind(token)
        .execute(&repo_ctx.pool)
        .await?;
    Ok(LicenseDto { token: token.to_string() })
}

pub async fn clear_license(repo_ctx: &RepositoryContext) -> Result<LicenseStatusDto, LicenseError> {
    let new_code = format!("GYM-{}", Utc::now().timestamp());
    sqlx::query("UPDATE system_settings SET license_token = NULL, installation_code = ?, updated_at = CURRENT_TIMESTAMP WHERE id = (SELECT id FROM system_settings LIMIT 1)")
        .bind(new_code)
        .execute(&repo_ctx.pool)
        .await?;
    get_status(repo_ctx).await
}

pub async fn apply_recovery(repo_ctx: &RepositoryContext, token: &str) -> Result<bool, LicenseError> {
    let rec = settings_repo::get_or_init(&repo_ctx.pool).await?;
    let payload = verify_token(token)?;
    if payload.type_ != "recovery" { return Err(LicenseError::Validation("not a recovery token".into())); }
    if payload.did != rec.installation_code { return Err(LicenseError::Validation("device code mismatch".into())); }
    // must have exp and be in the future
    let exp = payload.exp.as_deref().ok_or_else(|| LicenseError::Validation("recovery token missing exp".into()))?;
    let exp_dt = exp.parse::<DateTime<Utc>>().map_err(|_| LicenseError::Validation("invalid expiry".into()))?;
    if exp_dt <= Utc::now() { return Err(LicenseError::Validation("recovery token expired".into())); }

    // Clear PIN by disabling it and wiping app_user pin
    sqlx::query("UPDATE system_settings SET pin_enabled = 0, updated_at = CURRENT_TIMESTAMP WHERE id = (SELECT id FROM system_settings LIMIT 1)")
        .execute(&repo_ctx.pool)
        .await?;
    // Optional: clear app_user pin row
    let _ = sqlx::query("UPDATE app_user SET pin = '' WHERE username = 'admin'")
        .execute(&repo_ctx.pool).await;
    Ok(true)
}


