use tauri::State;
use crate::service::user as user_svc;
use crate::service::ServiceContext;
use super::error::ApiError;
use super::error::{require_admin, require_perm, require_root};
use crate::service::{audit, permissions};

impl From<user_svc::UserError> for ApiError {
    fn from(e: user_svc::UserError) -> Self {
        match e {
            user_svc::UserError::Validation(m) => ApiError::Validation(m),
            user_svc::UserError::NotFound(m) => ApiError::Business(m),
            user_svc::UserError::Unauthorized(m) => ApiError::Validation(m),
            user_svc::UserError::Database(m) => ApiError::Database(m),
        }
    }
}

/// Supervisors manage the floor's accounts, never an administrator's.
///
/// The account screen already hides admins from supervisors and only offers the admin
/// role to admins, but the commands were reachable directly: a supervisor could
/// promote themselves or rewrite an admin's PIN. `target_role` is the account being
/// touched (if any) and `new_role` the role being handed out (if any).
fn require_admin_for_admin_accounts(
    svc: &ServiceContext,
    target_role: Option<&str>,
    new_role: Option<&str>,
) -> Result<(), ApiError> {
    if svc.is_admin() {
        return Ok(());
    }
    let touches_admin = |r: Option<&str>| r.map(|r| r.trim().eq_ignore_ascii_case("admin")).unwrap_or(false);
    if touches_admin(target_role) || touches_admin(new_role) {
        return Err(ApiError::Unauthorized(
            "Only an administrator can manage administrator accounts".to_string(),
        ));
    }
    Ok(())
}

#[tauri::command]
pub async fn api_user_list(
    svc: State<'_, ServiceContext>,
) -> Result<Vec<user_svc::UserDto>, ApiError> {
    require_perm(&svc, "users.manage")?;
    user_svc::list_users(&svc.repo).await.map_err(ApiError::from)
}

/// Accounts offered on the sign-in screen.
///
/// Runs before anyone is signed in, so it cannot sit behind the manager check that
/// guards `api_user_list`. It returns only what the picker shows (id and username)
/// and never the root account.
#[tauri::command]
pub async fn api_user_login_accounts(
    svc: State<'_, ServiceContext>,
) -> Result<Vec<user_svc::LoginAccount>, ApiError> {
    let users = user_svc::list_users(&svc.repo).await.map_err(ApiError::from)?;
    // Blocked accounts are not offered at all.
    Ok(users
        .into_iter()
        .filter(|u| !u.login_disabled)
        .map(|u| user_svc::LoginAccount { id: u.id, username: u.username })
        .collect())
}

#[tauri::command]
pub async fn api_user_list_all_root(
    svc: State<'_, ServiceContext>,
) -> Result<Vec<user_svc::UserDto>, ApiError> {
    require_root(&svc)?;
    user_svc::list_all_users_root(&svc.repo).await.map_err(ApiError::from)
}

#[tauri::command]
pub async fn api_user_get_by_id(
    svc: State<'_, ServiceContext>,
    id: i64,
) -> Result<user_svc::UserDto, ApiError> {
    user_svc::get_user_by_id(&svc.repo, id).await.map_err(ApiError::from)
}

#[tauri::command]
pub async fn api_user_create(
    svc: State<'_, ServiceContext>,
    input: user_svc::CreateUserInput,
) -> Result<user_svc::UserDto, ApiError> {
    require_perm(&svc, "users.manage")?;
    require_admin_for_admin_accounts(&svc, None, input.role.as_deref())?;
    let created = user_svc::create_user(&svc.repo, input)
        .await
        .map_err(ApiError::from)?;
    audit::log(
        &svc,
        audit::AREA_USER,
        "create",
        "app_user",
        created.id,
        format!("Created account '{}' as {}", created.username, created.role),
    )
    .await;
    Ok(created)
}

#[tauri::command]
pub async fn api_user_update(
    svc: State<'_, ServiceContext>,
    id: i64,
    input: user_svc::UpdateUserInput,
) -> Result<user_svc::UserDto, ApiError> {
    require_perm(&svc, "users.manage")?;
    let before = user_svc::get_user_by_id(&svc.repo, id).await.ok();
    require_admin_for_admin_accounts(
        &svc,
        before.as_ref().map(|b| b.role.as_str()),
        input.role.as_deref(),
    )?;
    let changing_pin = input.pin.is_some();
    let updated = user_svc::update_user(&svc.repo, id, input)
        .await
        .map_err(ApiError::from)?;

    // Someone who changed their own account's role works under the new one at once.
    if let Some(s) = svc.session().filter(|s| s.user_id == updated.id) {
        let granted = permissions::load(&svc.repo.pool, updated.id, &updated.role).await;
        svc.sign_in(crate::service::Session {
            role: updated.role.clone(),
            username: updated.username.clone(),
            permissions: granted,
            ..s
        });
    }

    let role_note = match before.as_ref().map(|b| b.role.as_str()) {
        Some(old) if old != updated.role => format!(", role {} to {}", old, updated.role),
        _ => String::new(),
    };
    audit::log(
        &svc,
        audit::AREA_USER,
        "update",
        "app_user",
        updated.id,
        format!(
            "Updated account '{}'{}{}",
            updated.username,
            role_note,
            if changing_pin { ", PIN changed" } else { "" }
        ),
    )
    .await;
    Ok(updated)
}

/// Allows or blocks an account's sign-in: admins for supervisors and staff,
/// supervisors for staff.
#[tauri::command]
pub async fn api_user_set_sign_in_allowed(
    svc: State<'_, ServiceContext>,
    id: i64,
    allowed: bool,
) -> Result<user_svc::UserDto, ApiError> {
    // Who may block whom (admins: supervisors and staff; supervisors: staff) is
    // decided in the service; this is the permission to manage accounts at all.
    require_perm(&svc, "users.manage")?;
    let session = svc
        .session()
        .ok_or_else(|| ApiError::Unauthorized("Sign in first".to_string()))?;
    let updated = user_svc::set_sign_in_allowed(&svc.repo, session.user_id, &session.role, id, allowed)
        .await
        .map_err(ApiError::from)?;
    audit::log(
        &svc,
        audit::AREA_USER,
        if allowed { "allow_sign_in" } else { "block_sign_in" },
        "app_user",
        updated.id,
        format!(
            "{} account '{}' ({}) {} signing in",
            if allowed { "Allowed" } else { "Blocked" },
            updated.username,
            updated.role,
            if allowed { "to resume" } else { "from" },
        ),
    )
    .await;
    Ok(updated)
}

#[tauri::command]
pub async fn api_user_update_root(
    svc: State<'_, ServiceContext>,
    id: i64,
    username: String,
    pin: Option<String>,
) -> Result<user_svc::UserDto, ApiError> {
    require_root(&svc)?;
    user_svc::update_user_root(&svc.repo, id, username, pin).await.map_err(ApiError::from)
}

#[tauri::command]
pub async fn api_user_delete(
    svc: State<'_, ServiceContext>,
    id: i64,
) -> Result<bool, ApiError> {
    require_perm(&svc, "users.manage")?;
    // Read the name first: once the row is gone the entry could only say "user 4".
    let before = user_svc::get_user_by_id(&svc.repo, id).await.ok();
    require_admin_for_admin_accounts(&svc, before.as_ref().map(|b| b.role.as_str()), None)?;
    let deleted = user_svc::delete_user(&svc.repo, id)
        .await
        .map_err(ApiError::from)?;
    if deleted {
        audit::log(
            &svc,
            audit::AREA_USER,
            "delete",
            "app_user",
            id,
            match before {
                Some(u) => format!("Deleted account '{}' ({})", u.username, u.role),
                None => format!("Deleted account #{}", id),
            },
        )
        .await;
    }
    Ok(deleted)
}

#[tauri::command]
pub async fn api_user_authenticate(
    svc: State<'_, ServiceContext>,
    input: user_svc::AuthenticateInput,
) -> Result<user_svc::UserDto, ApiError> {
    let attempted = input.username.clone();
    if let Some(wait) = svc.login_throttle.locked_for(&attempted, std::time::Instant::now()) {
        return Err(ApiError::Business(format!(
            "Too many wrong PINs for this account. Try again in {} seconds.",
            wait.as_secs().max(1)
        )));
    }
    let user = match user_svc::authenticate(&svc.repo, input).await {
        Ok(u) => u,
        Err(e) => {
            svc.login_throttle.record_failure(&attempted, std::time::Instant::now());
            // A failed PIN is worth seeing: several in a row on one account is how a
            // guessed PIN shows up.
            svc.sign_out();
            permissions::set_current_actor(&svc.repo.pool, None).await;
            audit::record(
                &svc,
                audit::Entry {
                    area: audit::AREA_USER,
                    action: "login_failed",
                    entity_type: Some("app_user"),
                    entity_id: None,
                    summary: format!("Failed sign-in as '{}'", attempted),
                    detail: None,
                },
            )
            .await;
            return Err(ApiError::from(e));
        }
    };

    svc.login_throttle.record_success(&attempted);

    // The backend now knows who is at the till, so guards have something to ask.
    let granted = permissions::load(&svc.repo.pool, user.id, &user.role).await;
    svc.sign_in(crate::service::Session {
        user_id: user.id,
        username: user.username.clone(),
        role: user.role.clone(),
        permissions: granted,
    });
    permissions::set_current_actor(&svc.repo.pool, Some(user.id)).await;
    audit::log(&svc, audit::AREA_USER, "login", "app_user", user.id, format!("{} signed in", user.username)).await;

    Ok(user)
}

/// Forgets the signed-in user.
///
/// Called when the app locks or the user logs out. Without it the backend would keep
/// honouring the last person's role after they walked away.
#[tauri::command]
pub async fn api_user_sign_out(svc: State<'_, ServiceContext>) -> Result<(), ApiError> {
    if let Some(s) = svc.session() {
        audit::log(&svc, audit::AREA_USER, "logout", "app_user", s.user_id, format!("{} signed out", s.username)).await;
    }
    svc.sign_out();
    permissions::set_current_actor(&svc.repo.pool, None).await;
    Ok(())
}

/// What the signed-in person may do, for the UI to show and hide things by. The
/// commands check again themselves; this only keeps the screens honest.
#[tauri::command]
pub async fn api_session_permissions(svc: State<'_, ServiceContext>) -> Result<Vec<String>, ApiError> {
    let mut keys: Vec<String> = svc.permissions().into_iter().collect();
    keys.sort();
    Ok(keys)
}

#[derive(serde::Serialize)]
pub struct UserPermissionRow {
    #[serde(flatten)]
    pub def: permissions::PermissionDef,
    /// What the person's role gives on its own.
    pub role_default: bool,
    /// "grant", "deny" or null for "use the role default".
    #[serde(rename = "override")]
    pub override_effect: Option<String>,
    /// The result: what they can actually do.
    pub effective: bool,
}

#[derive(serde::Serialize)]
pub struct UserPermissions {
    pub user_id: i64,
    pub username: String,
    pub role: String,
    pub rows: Vec<UserPermissionRow>,
}

async fn permissions_view(svc: &ServiceContext, user_id: i64) -> Result<UserPermissions, ApiError> {
    let user = user_svc::get_user_by_id(&svc.repo, user_id).await.map_err(ApiError::from)?;
    let overrides = permissions::overrides_for(&svc.repo.pool, user_id)
        .await
        .map_err(|e| ApiError::Database(e.to_string()))?;
    let defaults = permissions::role_defaults(&user.role);
    let effective = permissions::effective(&user.role, &overrides);
    // An exception carried over from a key that was split shows as that key's own.
    let carried = permissions::inherited(&overrides);
    let rows = permissions::CATALOG
        .iter()
        .map(|d| UserPermissionRow {
            def: *d,
            role_default: defaults.contains(d.key),
            override_effect: overrides
                .iter()
                .chain(carried.iter())
                .find(|(k, _)| k == d.key)
                .map(|(_, e)| e.clone()),
            effective: effective.contains(d.key),
        })
        .collect();
    Ok(UserPermissions { user_id: user.id, username: user.username, role: user.role, rows })
}

#[tauri::command]
pub async fn api_user_permissions_get(
    svc: State<'_, ServiceContext>,
    user_id: i64,
) -> Result<UserPermissions, ApiError> {
    require_admin(&svc)?;
    permissions_view(&svc, user_id).await
}

/// Sets one person's exceptions. `changes` maps a key to "grant", "deny" or null
/// (back to the role default). Only admins may, admins themselves can't be
/// restricted, and admin-only keys can't be handed out.
#[tauri::command]
pub async fn api_user_permissions_set(
    svc: State<'_, ServiceContext>,
    user_id: i64,
    changes: std::collections::HashMap<String, Option<String>>,
) -> Result<UserPermissions, ApiError> {
    require_admin(&svc)?;
    let user = user_svc::get_user_by_id(&svc.repo, user_id).await.map_err(ApiError::from)?;
    if matches!(user.role.as_str(), "admin" | "root") {
        return Err(ApiError::Validation(
            "Administrators always have every permission".to_string(),
        ));
    }
    let mut list: Vec<(String, Option<String>)> = Vec::new();
    for (key, effect) in changes {
        let def = permissions::find(&key)
            .ok_or_else(|| ApiError::Validation(format!("Unknown permission '{}'", key)))?;
        if def.admin_only {
            return Err(ApiError::Validation(format!("'{}' is for administrators only", def.label)));
        }
        if let Some(e) = &effect {
            if e != "grant" && e != "deny" {
                return Err(ApiError::Validation(format!("'{}' must be grant, deny or default", key)));
            }
        }
        list.push((key, effect));
    }
    if list.is_empty() {
        return permissions_view(&svc, user_id).await;
    }

    // Exceptions carried over from a split key (see `permissions::SPLITS`) are shown
    // as the new key's own, so saving has to keep them that way:
    // - a split key set back to "default" gets its role default written out, or the
    //   old key's exception would carry over to it again;
    // - changing the old key itself first pins what it was carrying to the split keys
    //   left alone, so they don't change behind the admin's back.
    let current = permissions::overrides_for(&svc.repo.pool, user_id)
        .await
        .map_err(|e| ApiError::Database(e.to_string()))?;
    let carried = permissions::inherited(&current);
    let defaults = permissions::role_defaults(&user.role);
    for (key, effect) in list.iter_mut() {
        if effect.is_none() && carried.iter().any(|(k, _)| k == key) {
            *effect = Some(if defaults.contains(key.as_str()) { "grant" } else { "deny" }.to_string());
        }
    }
    let touched_old: Vec<String> = list
        .iter()
        .filter(|(k, _)| permissions::SPLITS.iter().any(|(old, _)| old == k))
        .map(|(k, _)| k.clone())
        .collect();
    for (key, effect) in &carried {
        let from_touched = permissions::split_from(key).is_some_and(|old| touched_old.iter().any(|t| t == old));
        if from_touched && !list.iter().any(|(k, _)| k == key) {
            list.push((key.clone(), Some(effect.clone())));
        }
    }

    let by = svc.session().map(|s| s.user_id);
    permissions::set_overrides(&svc.repo.pool, user_id, &list, by)
        .await
        .map_err(|e| ApiError::Database(e.to_string()))?;

    list.sort();
    let summary = list
        .iter()
        .map(|(k, e)| format!("{} {}", k, e.as_deref().unwrap_or("default")))
        .collect::<Vec<_>>()
        .join(", ");
    audit::log(
        &svc,
        audit::AREA_USER,
        "permissions",
        "app_user",
        user_id,
        format!("Changed permissions for '{}': {}", user.username, summary),
    )
    .await;
    permissions_view(&svc, user_id).await
}

/// The permission list with each role's defaults, for the permission screen.
#[tauri::command]
pub async fn api_permission_catalog(
    svc: State<'_, ServiceContext>,
) -> Result<Vec<permissions::PermissionDef>, ApiError> {
    require_admin(&svc)?;
    Ok(permissions::CATALOG.to_vec())
}

#[tauri::command]
pub async fn api_user_update_self(
    svc: State<'_, ServiceContext>,
    user_id: i64,
    input: user_svc::UpdateSelfInput,
) -> Result<user_svc::UserDto, ApiError> {
    // "Self" means the person signed in. Taking user_id on trust let anyone rename any
    // account (only a PIN change asks for the old PIN).
    let session = svc.session().ok_or_else(|| {
        ApiError::Unauthorized("Sign in to change your account".to_string())
    })?;
    if session.user_id != user_id {
        return Err(ApiError::Unauthorized(
            "You can only change your own account".to_string(),
        ));
    }
    let updated = user_svc::update_self(&svc.repo, user_id, input)
        .await
        .map_err(ApiError::from)?;
    // Keep the session's name current so audit entries carry the new one.
    svc.sign_in(crate::service::Session {
        username: updated.username.clone(),
        ..session
    });
    Ok(updated)
}
