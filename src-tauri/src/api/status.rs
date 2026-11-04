use tauri::State;

use crate::service::status::{
    run_automatic_status_transitions, activate_pending_member, freeze_member, unfreeze_member,
    deactivate_member, reactivate_member,
    ActivateMemberInput, FreezeMemberInput, UnfreezeMemberInput, DeactivateMemberInput, ReactivateMemberInput,
    StatusEngineResult, StatusError
};
use crate::service::member::MemberDto;
use crate::service::ServiceContext;
use crate::service::audit;
use super::error::ApiError;

impl From<StatusError> for ApiError {
    fn from(e: StatusError) -> Self {
        match e {
            StatusError::Validation(msg) => ApiError::Validation(msg),
            StatusError::NotFound => ApiError::NotFound,
            StatusError::InvalidTransition(msg) => ApiError::Conflict(msg),
            StatusError::Database => ApiError::Database("Database error".to_string()),
        }
    }
}

#[tauri::command]
pub async fn api_trigger_status_engine(
    app: tauri::AppHandle,
    svc: State<'_, ServiceContext>,
) -> Result<StatusEngineResult, ApiError> {
    run_automatic_status_transitions(&svc.repo, Some(&app))
        .await
        .map_err(ApiError::from)
}

#[tauri::command]
pub async fn api_activate_pending_member(
    svc: State<'_, ServiceContext>,
    member_id: i64,
    input: ActivateMemberInput,
) -> Result<MemberDto, ApiError> {
    crate::api::error::require_perm(&svc, "members.status")?;
    let result = activate_pending_member(&svc.repo, member_id, input)
        .await
        .map_err(ApiError::from)?;
    audit::log(
        &svc,
        audit::AREA_MEMBER,
        "status_change",
        "member",
        member_id,
        format!("Activated {} (#{}), subscription to {}", result.full_name, member_id, result.subscription_end_date.date_naive()),
    )
    .await;
    Ok(result)
}

#[tauri::command]
pub async fn api_freeze_member(
    svc: State<'_, ServiceContext>,
    member_id: i64,
    input: FreezeMemberInput,
) -> Result<MemberDto, ApiError> {
    crate::api::error::require_perm(&svc, "members.freeze")?;
    let result = freeze_member(&svc.repo, member_id, input)
        .await
        .map_err(ApiError::from)?;
    audit::log(
        &svc,
        audit::AREA_MEMBER,
        "status_change",
        "member",
        member_id,
        format!("Froze {} (#{})", result.full_name, member_id),
    )
    .await;
    Ok(result)
}

#[tauri::command]
pub async fn api_unfreeze_member(
    svc: State<'_, ServiceContext>,
    member_id: i64,
    input: UnfreezeMemberInput,
) -> Result<MemberDto, ApiError> {
    crate::api::error::require_perm(&svc, "members.freeze")?;
    let result = unfreeze_member(&svc.repo, member_id, input)
        .await
        .map_err(ApiError::from)?;
    audit::log(
        &svc,
        audit::AREA_MEMBER,
        "status_change",
        "member",
        member_id,
        format!("Unfroze {} (#{}), subscription to {}", result.full_name, member_id, result.subscription_end_date.date_naive()),
    )
    .await;
    Ok(result)
}

#[tauri::command]
pub async fn api_deactivate_member(
    svc: State<'_, ServiceContext>,
    member_id: i64,
    input: DeactivateMemberInput,
) -> Result<MemberDto, ApiError> {
    crate::api::error::require_perm(&svc, "members.status")?;
    let result = deactivate_member(&svc.repo, member_id, input)
        .await
        .map_err(ApiError::from)?;
    audit::log(
        &svc,
        audit::AREA_MEMBER,
        "status_change",
        "member",
        member_id,
        format!("Deactivated {} (#{})", result.full_name, member_id),
    )
    .await;
    Ok(result)
}

#[tauri::command]
pub async fn api_reactivate_member(
    svc: State<'_, ServiceContext>,
    member_id: i64,
    input: ReactivateMemberInput,
) -> Result<MemberDto, ApiError> {
    crate::api::error::require_perm(&svc, "members.status")?;
    crate::api::service::require_sponsored_assign(&svc, crate::service::sponsored::Kind::Plan, input.new_service_id).await?;
    // Renewing alone takes someone out of their group; note which one it was.
    let group = match crate::repository::member_group::current_group_of(&svc.repo.pool, member_id).await {
        Ok(Some(gid)) => crate::repository::member_group::get_group(&svc.repo.pool, gid).await.ok(),
        _ => None,
    };
    let result = reactivate_member(&svc.repo, member_id, input)
        .await
        .map_err(ApiError::from)?;
    audit::log(
        &svc,
        audit::AREA_MEMBER,
        "status_change",
        "member",
        member_id,
        format!(
            "Reactivated {} (#{}), subscription to {}{}",
            result.full_name,
            member_id,
            result.subscription_end_date.date_naive(),
            group.as_ref().map(|g| format!(", leaving group '{}'", g.name)).unwrap_or_default()
        ),
    )
    .await;
    if let Some(g) = group {
        audit::record(
            &svc,
            audit::Entry {
                area: audit::AREA_GROUP,
                action: "update",
                entity_type: Some("member_group"),
                entity_id: Some(g.id),
                summary: format!(
                    "{} (#{}) left group '{}' by renewing on their own",
                    result.full_name, member_id, g.name
                ),
                detail: Some(serde_json::json!({ "removed": format!("{} (#{})", result.full_name, member_id) })),
            },
        )
        .await;
    }
    Ok(result)
}

/// Whether a member's subscription has already been paid for.
///
/// The Activate modal asks before it opens, so the desk sees "already paid on the
/// 3rd" instead of being offered a charge that would be the second one. Activation
/// applies the same rule server-side, so the answer here is a courtesy to the
/// operator rather than the thing that enforces it.
#[tauri::command]
pub async fn api_member_subscription_payment(
    svc: State<'_, ServiceContext>,
    member_id: i64,
) -> Result<serde_json::Value, ApiError> {
    let found = crate::repository::financial::find_subscription_payment(&svc.repo.pool, member_id)
        .await
        .map_err(|e| ApiError::Database(e.to_string()))?;

    Ok(match found {
        Some((paid_at, amount)) => serde_json::json!({
            "recorded": true,
            "paid_at": paid_at.to_rfc3339(),
            "amount": amount,
        }),
        None => serde_json::json!({ "recorded": false }),
    })
}
