use tauri::State;
use crate::service::user as user_svc;
use crate::service::ServiceContext;
use super::error::ApiError;
use super::error::{require_root, require_staff_manager};
use crate::service::audit;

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

#[tauri::command]
pub async fn api_user_list(
    svc: State<'_, ServiceContext>,
) -> Result<Vec<user_svc::UserDto>, ApiError> {
    require_staff_manager(&svc)?;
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
    require_staff_manager(&svc)?;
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
    require_staff_manager(&svc)?;
    let before = user_svc::get_user_by_id(&svc.repo, id).await.ok();
    let changing_pin = input.pin.is_some();
    let updated = user_svc::update_user(&svc.repo, id, input)
        .await
        .map_err(ApiError::from)?;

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
    require_staff_manager(&svc)?;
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
    require_staff_manager(&svc)?;
    // Read the name first: once the row is gone the entry could only say "user 4".
    let before = user_svc::get_user_by_id(&svc.repo, id).await.ok();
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
    let user = match user_svc::authenticate(&svc.repo, input).await {
        Ok(u) => u,
        Err(e) => {
            // A failed PIN is worth seeing: several in a row on one account is how a
            // guessed PIN shows up.
            svc.sign_out();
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

    // The backend now knows who is at the till, so guards have something to ask.
    svc.sign_in(crate::service::Session {
        user_id: user.id,
        username: user.username.clone(),
        role: user.role.clone(),
    });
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
    Ok(())
}

#[tauri::command]
pub async fn api_user_update_self(
    svc: State<'_, ServiceContext>,
    user_id: i64,
    input: user_svc::UpdateSelfInput,
) -> Result<user_svc::UserDto, ApiError> {
    user_svc::update_self(&svc.repo, user_id, input).await.map_err(ApiError::from)
}
