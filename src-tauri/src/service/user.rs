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
    /// Kept from signing in (and off the sign-in screen) by an admin or supervisor.
    #[sqlx(default)]
    #[serde(default)]
    pub login_disabled: bool,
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

/// Repairs a built-in account's PIN hash and puts its role back; when
/// `create_if_missing`, also creates it if it is gone.
async fn ensure_account_healthy(
    pool: &sqlx::SqlitePool,
    username: &str,
    default_pin: &str,
    role: &str,
    create_if_missing: bool,
) -> Result<(), UserError> {
    let row: Option<(i64, String)> = sqlx::query_as("SELECT id, pin FROM app_user WHERE LOWER(username) = LOWER(?)")
        .bind(username)
        .fetch_optional(pool)
        .await?;

    match row {
        None if !create_if_missing => {}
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
            // The name says the role; a built-in account never holds another.
            sqlx::query("UPDATE app_user SET role = ? WHERE id = ? AND role <> ?")
                .bind(role)
                .bind(id)
                .bind(role)
                .execute(pool)
                .await?;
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

/// The built-in accounts every installation starts with, all on PIN 0000: the
/// manager, the supervisor and the receptionist.
pub const DEFAULT_ACCOUNTS: &[(&str, &str)] =
    &[("shalops-ad", "admin"), ("shalops-sv", "supervisor"), ("shalops-st", "staff")];

/// The built-in manager account: always there, never deleted, renamed or demoted.
pub const DEFAULT_ADMIN: &str = "shalops-ad";

/// The role a built-in account is fixed to, if `username` is one.
pub fn default_account_role(username: &str) -> Option<&'static str> {
    DEFAULT_ACCOUNTS
        .iter()
        .find(|(name, _)| name.eq_ignore_ascii_case(username.trim()))
        .map(|(_, role)| *role)
}

/// Makes sure the built-in accounts exist and hold usable PIN hashes.
///
/// `shalops` / 4321 (developer) and `shalops-ad` are always kept. `shalops-sv` and
/// `shalops-st` are created once, on installation (and once more on the first start
/// of an older install, restoring them); after that a deleted one stays deleted.
/// Safe to call repeatedly.
pub async fn ensure_default_accounts(repo_ctx: &RepositoryContext) -> Result<(), UserError> {
    let pool = &repo_ctx.pool;
    let seeded: Option<String> =
        sqlx::query_scalar("SELECT step FROM setup_step WHERE step = 'default_accounts'")
            .fetch_optional(pool)
            .await?;
    let first_time = seeded.is_none();

    ensure_account_healthy(pool, "shalops", "4321", "root", true).await?;
    for (name, role) in DEFAULT_ACCOUNTS {
        ensure_account_healthy(pool, name, "0000", role, first_time || *name == DEFAULT_ADMIN).await?;
    }
    if first_time {
        sqlx::query("INSERT OR IGNORE INTO setup_step (step) VALUES ('default_accounts')")
            .execute(pool)
            .await?;
    }
    Ok(())
}

/// Regular user list (strictly hides root account from all users and admins)
pub async fn list_users(repo_ctx: &RepositoryContext) -> Result<Vec<UserDto>, UserError> {
    ensure_default_accounts(repo_ctx).await?;

    let rows: Vec<UserDto> = sqlx::query_as(
        "SELECT id, username, role, created_at, updated_at, login_disabled FROM app_user WHERE role != 'root' ORDER BY id ASC",
    )
    .fetch_all(&repo_ctx.pool)
    .await?;

    Ok(rows)
}

/// Root developer list (shows all accounts including root)
pub async fn list_all_users_root(repo_ctx: &RepositoryContext) -> Result<Vec<UserDto>, UserError> {
    ensure_default_accounts(repo_ctx).await?;

    let rows: Vec<UserDto> = sqlx::query_as(
        "SELECT id, username, role, created_at, updated_at, login_disabled FROM app_user ORDER BY id ASC",
    )
    .fetch_all(&repo_ctx.pool)
    .await?;

    Ok(rows)
}

pub async fn get_user_by_id(repo_ctx: &RepositoryContext, id: i64) -> Result<UserDto, UserError> {
    let row: Option<UserDto> = sqlx::query_as(
        "SELECT id, username, role, created_at, updated_at, login_disabled FROM app_user WHERE id = ?",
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

    // Built-in accounts keep their name and role; only their PIN changes.
    if let Some(fixed_role) = default_account_role(&existing.username) {
        let renamed = input
            .username
            .as_deref()
            .map(str::trim)
            .is_some_and(|u| !u.is_empty() && !u.eq_ignore_ascii_case(&existing.username));
        let recast = input
            .role
            .as_deref()
            .map(|r| r.trim().to_lowercase())
            .is_some_and(|r| r != fixed_role);
        if renamed || recast {
            return Err(UserError::Validation(format!(
                "{} is a built-in account: its name and role cannot change, only its PIN",
                existing.username
            )));
        }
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
        .filter(|r| is_assignable_role(r))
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

    // shalops-ad stays for good. shalops-sv and shalops-st go only once someone else
    // holds their role, so a new install always has one of each.
    if let Some(role) = default_account_role(&existing.username) {
        if existing.username.eq_ignore_ascii_case(DEFAULT_ADMIN) {
            return Err(UserError::Validation(format!(
                "{} is the built-in manager account and cannot be deleted",
                DEFAULT_ADMIN
            )));
        }
        let (others,): (i64,) = sqlx::query_as("SELECT COUNT(*) FROM app_user WHERE role = ? AND id != ?")
            .bind(role)
            .bind(id)
            .fetch_one(&repo_ctx.pool)
            .await?;
        if others == 0 {
            return Err(UserError::Validation(format!(
                "{} is a built-in account. Add another {} account before deleting it.",
                existing.username, role
            )));
        }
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

    // Stock is held in an account's name; the account goes only once nothing is.
    let (held, waiting): (i64, i64) = sqlx::query_as(
        "SELECT (SELECT COALESCE(SUM(qty_base), 0) FROM stock_balance WHERE holder_user_id = ?1), \
                (SELECT COUNT(*) FROM stock_assignment WHERE status = 'pending' AND (to_user_id = ?1 OR from_user_id = ?1))",
    )
    .bind(id)
    .fetch_one(&repo_ctx.pool)
    .await?;
    if held > 0 || waiting > 0 {
        return Err(UserError::Validation(
            "This account still holds inventory stock or has hand-overs waiting. Return or settle them first.".into(),
        ));
    }
    // Stock history names the account, and that history is what makes it accountable.
    let history: i64 = sqlx::query_scalar(
        "SELECT (SELECT COUNT(*) FROM stock_assignment WHERE ?1 IN (to_user_id, from_user_id, created_by)) \
              + (SELECT COUNT(*) FROM stock_count WHERE holder_user_id = ?1)",
    )
    .bind(id)
    .fetch_one(&repo_ctx.pool)
    .await?;
    if history > 0 {
        return Err(UserError::Validation(
            "This account appears in the inventory history, so it is kept. Change its PIN to lock it out instead.".into(),
        ));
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

    let row: Option<(i64, String, String, String, String, String, bool)> = sqlx::query_as(
        "SELECT id, username, pin, role, created_at, updated_at, login_disabled FROM app_user WHERE LOWER(username) = LOWER(?)",
    )
    .bind(username)
    .fetch_optional(&repo_ctx.pool)
    .await?;

    let Some((id, uname, stored_pin, role, created_at, updated_at, login_disabled)) = row else {
        return Err(UserError::Unauthorized("Invalid username or PIN".into()));
    };

    let parsed = PasswordHash::new(&stored_pin)
        .map_err(|_| UserError::Database("Corrupted PIN hash in database".into()))?;

    let argon2 = Argon2::default();
    if argon2.verify_password(pin.as_bytes(), &parsed).is_err() {
        return Err(UserError::Unauthorized("Invalid username or PIN".into()));
    }
    // Checked after the PIN, so only the account's holder learns it is blocked.
    if login_disabled {
        return Err(UserError::Unauthorized(
            "This account is not allowed to sign in. Ask a manager or supervisor.".into(),
        ));
    }

    Ok(UserDto {
        id,
        username: uname,
        role,
        created_at,
        updated_at,
        login_disabled,
    })
}

/// Whether `actor_role` may block or unblock an account with `target_role`: admins
/// manage supervisors and staff, supervisors manage staff.
pub fn may_set_sign_in(actor_role: &str, target_role: &str) -> bool {
    match actor_role {
        "admin" | "root" => matches!(target_role, "supervisor" | "staff"),
        "supervisor" => target_role == "staff",
        _ => false,
    }
}

/// Allows or blocks an account's sign-in.
pub async fn set_sign_in_allowed(
    repo_ctx: &RepositoryContext,
    actor_id: i64,
    actor_role: &str,
    target_id: i64,
    allowed: bool,
) -> Result<UserDto, UserError> {
    let target = get_user_by_id(repo_ctx, target_id).await?;
    if target.id == actor_id {
        return Err(UserError::Validation("You cannot block your own account".into()));
    }
    if !may_set_sign_in(actor_role, &target.role) {
        return Err(UserError::Unauthorized(match actor_role {
            "supervisor" => "Supervisors can block staff accounts only".into(),
            _ => "Admins can block supervisor and staff accounts only".into(),
        }));
    }
    sqlx::query("UPDATE app_user SET login_disabled = ?, updated_at = CURRENT_TIMESTAMP WHERE id = ?")
        .bind(!allowed)
        .bind(target_id)
        .execute(&repo_ctx.pool)
        .await?;
    get_user_by_id(repo_ctx, target_id).await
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
        .unwrap_or(existing.username.clone());
    if default_account_role(&existing.username).is_some() && !final_username.eq_ignore_ascii_case(&existing.username) {
        return Err(UserError::Validation(format!(
            "{} is a built-in account and keeps its name",
            existing.username
        )));
    }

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
mod default_account_tests {
    use super::*;

    fn block_on<F: std::future::Future>(fut: F) -> F::Output {
        tokio::runtime::Runtime::new().expect("tokio runtime").block_on(fut)
    }

    async fn id_of(ctx: &RepositoryContext, name: &str) -> Option<i64> {
        sqlx::query_scalar("SELECT id FROM app_user WHERE username = ?")
            .bind(name)
            .fetch_optional(&ctx.pool)
            .await
            .unwrap()
    }

    #[test]
    fn a_new_install_has_the_three_accounts_and_cannot_lose_them() {
        block_on(async {
            let ctx = RepositoryContext { pool: crate::db::test_pool().await };
            ensure_default_accounts(&ctx).await.unwrap();
            for (name, role) in DEFAULT_ACCOUNTS {
                let u = get_user_by_id(&ctx, id_of(&ctx, name).await.expect("seeded")).await.unwrap();
                assert_eq!(&u.role, role);
                // Nobody else holds the role yet, so none of them can go.
                assert!(delete_user(&ctx, u.id).await.is_err(), "{} deleted on a new install", name);
            }
        });
    }

    #[test]
    fn the_manager_account_stays_and_the_others_can_go_once_replaced() {
        block_on(async {
            let ctx = RepositoryContext { pool: crate::db::test_pool().await };
            ensure_default_accounts(&ctx).await.unwrap();
            for (name, role) in [("abel", "admin"), ("sara", "supervisor"), ("desk", "staff")] {
                create_user(&ctx, CreateUserInput { username: name.into(), pin: "1234".into(), role: Some(role.into()) })
                    .await
                    .unwrap();
            }

            let ad = id_of(&ctx, "shalops-ad").await.unwrap();
            assert!(delete_user(&ctx, ad).await.is_err(), "shalops-ad is never deleted");
            delete_user(&ctx, id_of(&ctx, "shalops-sv").await.unwrap()).await.unwrap();
            delete_user(&ctx, id_of(&ctx, "shalops-st").await.unwrap()).await.unwrap();

            // Signing in again does not bring them back; the manager account is kept.
            ensure_default_accounts(&ctx).await.unwrap();
            assert!(id_of(&ctx, "shalops-sv").await.is_none());
            assert!(id_of(&ctx, "shalops-st").await.is_none());
            sqlx::query("DELETE FROM app_user WHERE id = ?").bind(ad).execute(&ctx.pool).await.unwrap();
            ensure_default_accounts(&ctx).await.unwrap();
            assert!(id_of(&ctx, "shalops-ad").await.is_some());
        });
    }

    #[test]
    fn built_in_accounts_keep_their_name_and_role() {
        block_on(async {
            let ctx = RepositoryContext { pool: crate::db::test_pool().await };
            ensure_default_accounts(&ctx).await.unwrap();
            let sv = id_of(&ctx, "shalops-sv").await.unwrap();
            let rename = UpdateUserInput { username: Some("boss".into()), pin: None, role: None };
            assert!(update_user(&ctx, sv, rename).await.is_err());
            let recast = UpdateUserInput { username: None, pin: None, role: Some("staff".into()) };
            assert!(update_user(&ctx, sv, recast).await.is_err());
            let pin = UpdateUserInput { username: None, pin: Some("4321".into()), role: Some("supervisor".into()) };
            assert_eq!(update_user(&ctx, sv, pin).await.unwrap().role, "supervisor");

            // An ordinary account can be made a supervisor, which used to be dropped.
            let u = create_user(&ctx, CreateUserInput { username: "desk".into(), pin: "1234".into(), role: None })
                .await
                .unwrap();
            let promote = UpdateUserInput { username: None, pin: None, role: Some("supervisor".into()) };
            assert_eq!(update_user(&ctx, u.id, promote).await.unwrap().role, "supervisor");
        });
    }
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

#[cfg(test)]
mod sign_in_block_tests {
    use super::*;

    fn block_on<F: std::future::Future>(fut: F) -> F::Output {
        tokio::runtime::Runtime::new().expect("tokio runtime").block_on(fut)
    }

    #[test]
    fn admins_block_supervisors_and_staff_supervisors_block_staff() {
        assert!(may_set_sign_in("admin", "supervisor"));
        assert!(may_set_sign_in("admin", "staff"));
        assert!(!may_set_sign_in("admin", "admin"));
        assert!(may_set_sign_in("supervisor", "staff"));
        assert!(!may_set_sign_in("supervisor", "supervisor"));
        assert!(!may_set_sign_in("supervisor", "admin"));
        assert!(!may_set_sign_in("staff", "staff"));
        assert!(!may_set_sign_in("admin", "root"));
    }

    #[test]
    fn a_blocked_account_is_refused_and_can_be_allowed_again() {
        block_on(async {
            let ctx = RepositoryContext { pool: crate::db::test_pool().await };
            ensure_default_accounts(&ctx).await.unwrap();
            let boss = create_user(&ctx, CreateUserInput { username: "abel".into(), pin: "1234".into(), role: Some("admin".into()) })
                .await
                .unwrap();
            let desk = create_user(&ctx, CreateUserInput { username: "desk2".into(), pin: "5678".into(), role: Some("staff".into()) })
                .await
                .unwrap();
            let login = |name: &str, pin: &str| AuthenticateInput { username: name.into(), pin: pin.into() };

            assert!(set_sign_in_allowed(&ctx, boss.id, "admin", boss.id, false).await.is_err(), "not yourself");
            let blocked = set_sign_in_allowed(&ctx, boss.id, "admin", desk.id, false).await.unwrap();
            assert!(blocked.login_disabled);
            let err = authenticate(&ctx, login("desk2", "5678")).await.unwrap_err();
            assert!(err.to_string().contains("not allowed to sign in"));
            let listed = list_users(&ctx).await.unwrap();
            assert!(listed.iter().find(|u| u.id == desk.id).unwrap().login_disabled, "shown as blocked to managers");

            set_sign_in_allowed(&ctx, boss.id, "admin", desk.id, true).await.unwrap();
            assert!(authenticate(&ctx, login("desk2", "5678")).await.is_ok());
        });
    }
}
