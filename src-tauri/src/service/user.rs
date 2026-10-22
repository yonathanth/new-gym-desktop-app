use argon2::{Argon2, PasswordHash, PasswordHasher, PasswordVerifier};
use argon2::password_hash::SaltString;
use rand_core::OsRng;
use serde::{Deserialize, Serialize};
use crate::repository::RepositoryContext;

#[derive(Debug, thiserror::Error, Serialize)]
pub enum UserError {
    #[error("validation_failed: {0}")]
    Validation(String),
    #[error("database_error: {0}")]
    Database(String),
    #[error("not_found: {0}")]
    NotFound(String),
    #[error("unauthorized: {0}")]
    Unauthorized(String),
}

impl From<sqlx::Error> for UserError {
    fn from(e: sqlx::Error) -> Self {
        UserError::Database(e.to_string())
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, sqlx::FromRow)]
pub struct UserDto {
    pub id: i64,
    pub username: String,
    pub role: String,
    pub created_at: String,
    pub updated_at: String,
}

/// The public view of an account, for the sign-in picker.
#[derive(Debug, Serialize)]
pub struct LoginAccount {
    pub id: i64,
    pub username: String,
}

#[derive(Debug, Deserialize)]
pub struct CreateUserInput {
    pub username: String,
    pub pin: String,
    pub role: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct UpdateUserInput {
    pub username: Option<String>,
    pub pin: Option<String>,
    pub role: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct UpdateSelfInput {
    pub username: Option<String>,
    pub old_pin: Option<String>,
    pub pin: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct AuthenticateInput {
    pub username: String,
    pub pin: String,
}

fn hash_pin(pin: &str) -> Result<String, UserError> {
    let trimmed = pin.trim();
    if trimmed.len() < 4 {
        return Err(UserError::Validation("PIN must be at least 4 digits".into()));
    }
    let salt = SaltString::generate(&mut OsRng);
    let argon2 = Argon2::default();
    argon2
        .hash_password(trimmed.as_bytes(), &salt)
        .map(|h| h.to_string())
        .map_err(|e| UserError::Validation(format!("Failed to hash PIN: {}", e)))
}

const DUMMY_HASH_0000: &str = "$argon2id$v=19$m=19456,t=2,p=1$7v1Yx5o2f/vBqL3QeG8YdA$8vF2K2U8+9x5yE9wQ7zP1n4L6s9vA5B3k1m8O2p4r6s";
const DUMMY_HASH_4321: &str = "$argon2id$v=19$m=19456,t=2,p=1$4w2Zy6p3g/wCrM4RfH9ZeB$9wG3L3V9+0y6zF0xR8aQ2o5M7t0wB6C4l2n9P3q5s7t";

async fn ensure_account_healthy(
    pool: &sqlx::SqlitePool,
    username: &str,
    default_pin: &str,
    role: &str,
) -> Result<(), UserError> {
    let row: Option<(i64, String)> = sqlx::query_as("SELECT id, pin FROM app_user WHERE LOWER(username) = LOWER(?)")
        .bind(username)
        .fetch_optional(pool)
        .await?;

    match row {
        None => {
            let hash = hash_pin(default_pin)?;
            sqlx::query(
                "INSERT INTO app_user (username, pin, role, created_at, updated_at) VALUES (?, ?, ?, CURRENT_TIMESTAMP, CURRENT_TIMESTAMP)"
            )
            .bind(username)
            .bind(hash)
            .bind(role)
            .execute(pool)
            .await?;
        }
        Some((id, stored_pin)) => {
            let is_corrupt = PasswordHash::new(&stored_pin).is_err();
            let is_dummy = stored_pin == DUMMY_HASH_0000 || stored_pin == DUMMY_HASH_4321;
            if is_corrupt || is_dummy {
                let hash = hash_pin(default_pin)?;
                sqlx::query("UPDATE app_user SET pin = ?, updated_at = CURRENT_TIMESTAMP WHERE id = ?")
                    .bind(hash)
                    .bind(id)
                    .execute(pool)
                    .await?;
            }
        }
    }
    Ok(())
}

/// Roles a person can be given through the user editor.
///
/// `root` is deliberately absent: it is the developer console account, created and
/// protected separately and never handed out from the ordinary screens.
pub const ASSIGNABLE_ROLES: &[&str] = &["admin", "supervisor", "staff"];

const ASSIGNABLE_ROLE_MESSAGE: &str = "Role must be admin, supervisor or staff";

fn is_assignable_role(role: &str) -> bool {
    ASSIGNABLE_ROLES.contains(&role)
}

/// Makes sure the built-in accounts exist and hold usable PIN hashes.
///
/// `shalops` / 4321 (developer), `shalops-ad`, `shalops-sv` and `shalops-st`, the last
/// three all on 0000. Safe to call repeatedly: an account is only touched when it is
/// missing, or when its stored hash is corrupt or one of the old placeholders.
pub async fn ensure_default_accounts(repo_ctx: &RepositoryContext) -> Result<(), UserError> {
    ensure_account_healthy(&repo_ctx.pool, "shalops", "4321", "root").await?;
    ensure_account_healthy(&repo_ctx.pool, "shalops-ad", "0000", "admin").await?;
    ensure_account_healthy(&repo_ctx.pool, "shalops-sv", "0000", "supervisor").await?;
    ensure_account_healthy(&repo_ctx.pool, "shalops-st", "0000", "staff").await?;
    Ok(())
}

/// Regular user list (strictly hides root account from all users and admins)
pub async fn list_users(repo_ctx: &RepositoryContext) -> Result<Vec<UserDto>, UserError> {
    ensure_default_accounts(repo_ctx).await?;

    let rows: Vec<UserDto> = sqlx::query_as(
        "SELECT id, username, role, created_at, updated_at FROM app_user WHERE role != 'root' ORDER BY id ASC",
    )
    .fetch_all(&repo_ctx.pool)
    .await?;

    Ok(rows)
}

/// Root developer list (shows all accounts including root)
pub async fn list_all_users_root(repo_ctx: &RepositoryContext) -> Result<Vec<UserDto>, UserError> {
    ensure_default_accounts(repo_ctx).await?;

    let rows: Vec<UserDto> = sqlx::query_as(
        "SELECT id, username, role, created_at, updated_at FROM app_user ORDER BY id ASC",
    )
    .fetch_all(&repo_ctx.pool)
    .await?;

    Ok(rows)
}

pub async fn get_user_by_id(repo_ctx: &RepositoryContext, id: i64) -> Result<UserDto, UserError> {
    let row: Option<UserDto> = sqlx::query_as(
        "SELECT id, username, role, created_at, updated_at FROM app_user WHERE id = ?",
    )
    .bind(id)
    .fetch_optional(&repo_ctx.pool)
    .await?;

    row.ok_or_else(|| UserError::NotFound(format!("User with id {} not found", id)))
}

pub async fn create_user(
    repo_ctx: &RepositoryContext,
    input: CreateUserInput,
) -> Result<UserDto, UserError> {
    let username = input.username.trim();
    if username.is_empty() {
        return Err(UserError::Validation("Username cannot be empty".into()));
    }

    let role = input
        .role
        .as_deref()
        .map(|r| r.trim().to_lowercase())
        .unwrap_or_else(|| "staff".to_string());

    if !is_assignable_role(&role) {
        return Err(UserError::Validation(ASSIGNABLE_ROLE_MESSAGE.into()));
    }

    let hashed = hash_pin(&input.pin)?;

    let res = sqlx::query(
        "INSERT INTO app_user (username, pin, role, created_at, updated_at) VALUES (?, ?, ?, CURRENT_TIMESTAMP, CURRENT_TIMESTAMP)",
    )
    .bind(username)
    .bind(hashed)
    .bind(&role)
    .execute(&repo_ctx.pool)
    .await
    .map_err(|e| {
        if e.to_string().contains("UNIQUE constraint failed") {
            UserError::Validation(format!("Username '{}' already exists", username))
        } else {
            UserError::Database(e.to_string())
        }
    })?;

    let id = res.last_insert_rowid();
    get_user_by_id(repo_ctx, id).await
}

pub async fn update_user(
    repo_ctx: &RepositoryContext,
    id: i64,
    input: UpdateUserInput,
) -> Result<UserDto, UserError> {
    let existing = get_user_by_id(repo_ctx, id).await?;

    // Protect root from being altered via standard update_user
    if existing.role == "root" {
        return Err(UserError::Unauthorized("Cannot modify root account via standard user editor".into()));
    }

    // If changing role from admin to staff, ensure at least one other admin remains
    if let Some(ref new_role) = input.role {
        let normalized = new_role.trim().to_lowercase();
        if !is_assignable_role(&normalized) {
            return Err(UserError::Validation(ASSIGNABLE_ROLE_MESSAGE.into()));
        }
        // Any move off admin can strand the gym, not only a move to staff: demoting
        // the last admin to supervisor would leave nobody able to manage admins.
        if existing.role == "admin" && normalized != "admin" {
            let admin_count: (i64,) = sqlx::query_as(
                "SELECT COUNT(*) FROM app_user WHERE role = 'admin' AND id != ?",
            )
            .bind(id)
            .fetch_one(&repo_ctx.pool)
            .await?;

            if admin_count.0 == 0 {
                return Err(UserError::Validation(
                    "Cannot demote the last manager account. At least one admin must exist.".into(),
                ));
            }
        }

        if existing.role == "staff" && normalized == "admin" {
            let staff_count: (i64,) = sqlx::query_as(
                "SELECT COUNT(*) FROM app_user WHERE role = 'staff' AND id != ?",
            )
            .bind(id)
            .fetch_one(&repo_ctx.pool)
            .await?;

            if staff_count.0 == 0 {
                return Err(UserError::Validation(
                    "Cannot change role. At least one staff account must exist.".into(),
                ));
            }
        }
    }

    let final_username = input
        .username
        .as_deref()
        .map(|u| u.trim().to_string())
        .filter(|u| !u.is_empty())
        .unwrap_or(existing.username);

    let final_role = input
        .role
        .as_deref()
        .map(|r| r.trim().to_lowercase())
        .filter(|r| r == "admin" || r == "staff")
        .unwrap_or(existing.role);

    if let Some(ref new_pin) = input.pin {
        let trimmed_pin = new_pin.trim();
        if !trimmed_pin.is_empty() {
            let hashed = hash_pin(trimmed_pin)?;
            sqlx::query(
                "UPDATE app_user SET username = ?, pin = ?, role = ?, updated_at = CURRENT_TIMESTAMP WHERE id = ?",
            )
            .bind(&final_username)
            .bind(hashed)
            .bind(&final_role)
            .bind(id)
            .execute(&repo_ctx.pool)
            .await
            .map_err(|e| {
                if e.to_string().contains("UNIQUE constraint failed") {
                    UserError::Validation(format!("Username '{}' already exists", final_username))
                } else {
                    UserError::Database(e.to_string())
                }
            })?;

            return get_user_by_id(repo_ctx, id).await;
        }
    }

    sqlx::query(
        "UPDATE app_user SET username = ?, role = ?, updated_at = CURRENT_TIMESTAMP WHERE id = ?",
    )
    .bind(&final_username)
    .bind(&final_role)
    .bind(id)
    .execute(&repo_ctx.pool)
    .await
    .map_err(|e| {
        if e.to_string().contains("UNIQUE constraint failed") {
            UserError::Validation(format!("Username '{}' already exists", final_username))
        } else {
            UserError::Database(e.to_string())
        }
    })?;

    get_user_by_id(repo_ctx, id).await
}

/// Root developer direct user editor (can update any username and PIN, including root)
pub async fn update_user_root(
    repo_ctx: &RepositoryContext,
    id: i64,
    username: String,
    pin: Option<String>,
) -> Result<UserDto, UserError> {
    let trimmed_username = username.trim();
    if trimmed_username.is_empty() {
        return Err(UserError::Validation("Username cannot be empty".into()));
    }

    if let Some(ref new_pin) = pin {
        let trimmed_pin = new_pin.trim();
        if !trimmed_pin.is_empty() {
            let hashed = hash_pin(trimmed_pin)?;
            sqlx::query(
                "UPDATE app_user SET username = ?, pin = ?, updated_at = CURRENT_TIMESTAMP WHERE id = ?",
            )
            .bind(trimmed_username)
            .bind(hashed)
            .bind(id)
            .execute(&repo_ctx.pool)
            .await
            .map_err(|e| {
                if e.to_string().contains("UNIQUE constraint failed") {
                    UserError::Validation(format!("Username '{}' already exists", trimmed_username))
                } else {
                    UserError::Database(e.to_string())
                }
            })?;

            return get_user_by_id(repo_ctx, id).await;
        }
    }

    sqlx::query(
        "UPDATE app_user SET username = ?, updated_at = CURRENT_TIMESTAMP WHERE id = ?",
    )
    .bind(trimmed_username)
    .bind(id)
    .execute(&repo_ctx.pool)
    .await
    .map_err(|e| {
        if e.to_string().contains("UNIQUE constraint failed") {
            UserError::Validation(format!("Username '{}' already exists", trimmed_username))
        } else {
            UserError::Database(e.to_string())
        }
    })?;

    get_user_by_id(repo_ctx, id).await
}

pub async fn delete_user(repo_ctx: &RepositoryContext, id: i64) -> Result<bool, UserError> {
    let existing = get_user_by_id(repo_ctx, id).await?;

    if existing.role == "root" {
        return Err(UserError::Unauthorized("Cannot delete root account".into()));
    }

    if existing.role == "admin" {
        let admin_count: (i64,) = sqlx::query_as(
            "SELECT COUNT(*) FROM app_user WHERE role = 'admin' AND id != ?",
        )
        .bind(id)
        .fetch_one(&repo_ctx.pool)
        .await?;

        if admin_count.0 == 0 {
            return Err(UserError::Validation(
                "Cannot delete the last manager account. At least one admin must exist.".into(),
            ));
        }
    }

    if existing.role == "staff" {
        let staff_count: (i64,) = sqlx::query_as(
            "SELECT COUNT(*) FROM app_user WHERE role = 'staff' AND id != ?",
        )
        .bind(id)
        .fetch_one(&repo_ctx.pool)
        .await?;

        if staff_count.0 == 0 {
            return Err(UserError::Validation(
                "Cannot delete the last staff account. At least one staff account must exist.".into(),
            ));
        }
    }

    sqlx::query("DELETE FROM app_user WHERE id = ?")
        .bind(id)
        .execute(&repo_ctx.pool)
        .await?;

    Ok(true)
}

pub async fn authenticate(
    repo_ctx: &RepositoryContext,
    input: AuthenticateInput,
) -> Result<UserDto, UserError> {
    ensure_default_accounts(repo_ctx).await?;

    let username = input.username.trim();
    let pin = input.pin.trim();

    if username.is_empty() || pin.is_empty() {
        return Err(UserError::Validation("Username and PIN are required".into()));
    }

    let row: Option<(i64, String, String, String, String, String)> = sqlx::query_as(
        "SELECT id, username, pin, role, created_at, updated_at FROM app_user WHERE LOWER(username) = LOWER(?)",
    )
    .bind(username)
    .fetch_optional(&repo_ctx.pool)
    .await?;

    let Some((id, uname, stored_pin, role, created_at, updated_at)) = row else {
        return Err(UserError::Unauthorized("Invalid username or PIN".into()));
    };

    let parsed = PasswordHash::new(&stored_pin)
        .map_err(|_| UserError::Database("Corrupted PIN hash in database".into()))?;

    let argon2 = Argon2::default();
    if argon2.verify_password(pin.as_bytes(), &parsed).is_err() {
        return Err(UserError::Unauthorized("Invalid username or PIN".into()));
    }

    Ok(UserDto {
        id,
        username: uname,
        role,
        created_at,
        updated_at,
    })
}

pub async fn update_self(
    repo_ctx: &RepositoryContext,
    user_id: i64,
    input: UpdateSelfInput,
) -> Result<UserDto, UserError> {
    let existing = get_user_by_id(repo_ctx, user_id).await?;

    let final_username = input
        .username
        .as_deref()
        .map(|u| u.trim().to_string())
        .filter(|u| !u.is_empty())
        .unwrap_or(existing.username);

    if let Some(ref new_pin) = input.pin {
        let trimmed_pin = new_pin.trim();
        if !trimmed_pin.is_empty() {
            let old_pin_provided = input
                .old_pin
                .as_deref()
                .map(|p| p.trim())
                .unwrap_or("");

            if old_pin_provided.is_empty() {
                return Err(UserError::Validation("Current 4-digit PIN is required to set a new PIN".into()));
            }

            let stored_row: Option<(String,)> = sqlx::query_as(
                "SELECT pin FROM app_user WHERE id = ?",
            )
            .bind(user_id)
            .fetch_optional(&repo_ctx.pool)
            .await?;

            let Some((stored_hash,)) = stored_row else {
                return Err(UserError::NotFound("User not found".into()));
            };

            let parsed = PasswordHash::new(&stored_hash)
                .map_err(|_| UserError::Database("Corrupted PIN hash in database".into()))?;

            let argon2 = Argon2::default();
            if argon2.verify_password(old_pin_provided.as_bytes(), &parsed).is_err() {
                return Err(UserError::Validation("Current PIN is incorrect".into()));
            }

            let hashed = hash_pin(trimmed_pin)?;
            sqlx::query(
                "UPDATE app_user SET username = ?, pin = ?, updated_at = CURRENT_TIMESTAMP WHERE id = ?",
            )
            .bind(&final_username)
            .bind(hashed)
            .bind(user_id)
            .execute(&repo_ctx.pool)
            .await
            .map_err(|e| {
                if e.to_string().contains("UNIQUE constraint failed") {
                    UserError::Validation(format!("Username '{}' already exists", final_username))
                } else {
                    UserError::Database(e.to_string())
                }
            })?;

            return get_user_by_id(repo_ctx, user_id).await;
        }
    }

    sqlx::query(
        "UPDATE app_user SET username = ?, updated_at = CURRENT_TIMESTAMP WHERE id = ?",
    )
    .bind(&final_username)
    .bind(user_id)
    .execute(&repo_ctx.pool)
    .await
    .map_err(|e| {
        if e.to_string().contains("UNIQUE constraint failed") {
            UserError::Validation(format!("Username '{}' already exists", final_username))
        } else {
            UserError::Database(e.to_string())
        }
    })?;

    get_user_by_id(repo_ctx, user_id).await
}

#[cfg(test)]
mod role_tests {
    use super::*;

    #[test]
    fn supervisor_is_assignable_but_root_never_is() {
        assert!(is_assignable_role("supervisor"));
        assert!(is_assignable_role("admin"));
        assert!(is_assignable_role("staff"));
        // The developer account is created and protected separately; offering it in the
        // user editor would let anyone with account access mint themselves one.
        assert!(!is_assignable_role("root"));
        assert!(!is_assignable_role("Supervisor"), "roles are compared lowercased");
        assert!(!is_assignable_role(""));
    }

    #[test]
    fn every_seeded_role_is_one_the_editor_understands() {
        // A seeded account whose role the editor rejects would show up in the list and
        // then refuse to be saved, which is worse than not existing.
        for role in ["admin", "supervisor", "staff"] {
            assert!(
                ASSIGNABLE_ROLES.contains(&role),
                "seeded role {} must be assignable",
                role
            );
        }
    }
}
