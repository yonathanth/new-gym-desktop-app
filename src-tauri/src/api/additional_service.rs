use tauri::State;

use super::error::ApiError;
use crate::service::additional_service::{
    cancel_member_additional_subscription, create_additional_service, create_member_subscription,
    delete_additional_service, freeze_member_subscription, get_additional_service,
    list_additional_services, list_member_subscriptions, renew_member_subscription,
    unfreeze_member_subscription, update_additional_service, AdditionalServiceDto,
    CreateAdditionalServiceInput, CreateMemberSubscriptionInput, FreezeMemberSubscriptionInput,
    MemberAdditionalSubscriptionDto, RenewMemberSubscriptionInput, UpdateAdditionalServiceInput,
    Authority, CorrectMemberSubscriptionInput,
};
use crate::service::ServiceContext;
use crate::service::audit;

// ---------------------------------------------------------------------------
// Catalog Tauri Commands
// ---------------------------------------------------------------------------

#[tauri::command]
pub async fn api_additional_service_list(
    svc: State<'_, ServiceContext>,
    category: Option<String>,
    status: Option<String>,
) -> Result<Vec<AdditionalServiceDto>, ApiError> {
    list_additional_services(&svc.repo, category, status)
        .await
        .map_err(ApiError::from)
}

#[tauri::command]
pub async fn api_additional_service_get(
    svc: State<'_, ServiceContext>,
    id: i64,
) -> Result<AdditionalServiceDto, ApiError> {
    get_additional_service(&svc.repo, id)
        .await
        .map_err(ApiError::from)
}

#[tauri::command]
pub async fn api_additional_service_create(
    svc: State<'_, ServiceContext>,
    input: CreateAdditionalServiceInput,
) -> Result<AdditionalServiceDto, ApiError> {
    crate::api::error::require_perm(&svc, "services.create")?;
    let created = create_additional_service(&svc.repo, input)
        .await
        .map_err(ApiError::from)?;
    audit::log(
        &svc,
        audit::AREA_ADDON,
        "create",
        "additional_service",
        created.id,
        format!("Created add-on '{}' ({})", created.name, created.variants.iter().filter(|v| v.status == "active").map(|v| format!("{} {}d {} ETB", v.name, v.period_days, v.price)).collect::<Vec<_>>().join(", ")),
    )
    .await;
    Ok(created)
}

#[tauri::command]
pub async fn api_additional_service_update(
    svc: State<'_, ServiceContext>,
    id: i64,
    input: UpdateAdditionalServiceInput,
) -> Result<AdditionalServiceDto, ApiError> {
    crate::api::error::require_perm(&svc, "services.edit")?;
    let before = get_additional_service(&svc.repo, id).await.ok();
    let updated = update_additional_service(&svc.repo, id, input)
        .await
        .map_err(ApiError::from)?;
    // Only what changed goes in the detail, variants included.
    let snapshot = |d: &AdditionalServiceDto| {
        serde_json::json!({
            "name": d.name,
            "category": d.category,
            "status": d.status,
            "variants": d.variants.iter().filter(|v| v.status == "active").map(|v| format!("{} {}d {} ETB", v.name, v.period_days, v.price)).collect::<Vec<_>>().join(", "),
        })
    };
    audit::record(
        &svc,
        audit::Entry {
            area: audit::AREA_ADDON,
            action: if before.as_ref().map(|b| b.status != updated.status).unwrap_or(false) {
                "status_change"
            } else {
                "update"
            },
            entity_type: Some("additional_service"),
            entity_id: Some(id),
            summary: format!("Edited add-on '{}'", updated.name),
            detail: before.as_ref().and_then(|b| audit::diff(&snapshot(b), &snapshot(&updated))),
        },
    )
    .await;
    Ok(updated)
}

#[tauri::command]
pub async fn api_additional_service_delete(
    svc: State<'_, ServiceContext>,
    id: i64,
) -> Result<(), ApiError> {
    crate::api::error::require_perm(&svc, "services.delete")?;
    let name = get_additional_service(&svc.repo, id).await.map(|d| d.name).unwrap_or_default();
    delete_additional_service(&svc.repo, id)
        .await
        .map_err(ApiError::from)?;
    audit::log(&svc, audit::AREA_ADDON, "delete", "additional_service", id, format!("Deleted add-on '{}'", name)).await;
    Ok(())
}

// ---------------------------------------------------------------------------
// Member Subscriptions Tauri Commands
// ---------------------------------------------------------------------------

#[tauri::command]
pub async fn api_member_subscription_list(
    svc: State<'_, ServiceContext>,
    member_id: i64,
) -> Result<Vec<MemberAdditionalSubscriptionDto>, ApiError> {
    list_member_subscriptions(&svc.repo, member_id)
        .await
        .map_err(ApiError::from)
}

#[tauri::command]
pub async fn api_member_subscription_create(
    svc: State<'_, ServiceContext>,
    input: CreateMemberSubscriptionInput,
) -> Result<MemberAdditionalSubscriptionDto, ApiError> {
    crate::api::error::require_perm(&svc, "members.renew")?;
    crate::api::service::require_sponsored_assign(&svc, crate::service::sponsored::Kind::Addon, input.additional_service_id).await?;
    let by = crate::api::subscription_change::signed_in_name(&svc);
    let who = Authority {
        can_override: svc.has_perm("members.override"),
        can_change_start: svc.has_perm("members.start_date.change"),
        by: by.as_deref(),
    };
    let created = create_member_subscription(&svc.repo, input, who)
        .await
        .map_err(ApiError::from)?;
    audit::log(
        &svc,
        audit::AREA_ADDON,
        "create",
        "member_additional_subscription",
        created.id,
        format!(
            "Subscribed {} to {}{} until {}",
            created.member_name,
            created.service_name,
            created.variant_name.as_deref().map(|v| format!(" ({})", v)).unwrap_or_default(),
            created.end_date.get(..10).unwrap_or(&created.end_date)
        ),
    )
    .await;
    Ok(created)
}

#[tauri::command]
pub async fn api_member_subscription_renew(
    svc: State<'_, ServiceContext>,
    id: i64,
    input: RenewMemberSubscriptionInput,
) -> Result<MemberAdditionalSubscriptionDto, ApiError> {
    crate::api::error::require_perm(&svc, "members.renew")?;
    if let Some(addon) = crate::service::sponsored::addon_of_subscription(&svc.repo.pool, id)
        .await
        .map_err(|e| ApiError::Database(e.to_string()))?
    {
        crate::api::service::require_sponsored_assign(&svc, crate::service::sponsored::Kind::Addon, addon).await?;
    }
    let by = crate::api::subscription_change::signed_in_name(&svc);
    let who = Authority {
        can_override: svc.has_perm("members.override"),
        can_change_start: svc.has_perm("members.start_date.change"),
        by: by.as_deref(),
    };
    let renewed = renew_member_subscription(&svc.repo, id, input, who)
        .await
        .map_err(ApiError::from)?;
    audit::log(
        &svc,
        audit::AREA_ADDON,
        "renew",
        "member_additional_subscription",
        id,
        format!(
            "Renewed {} for {}{} until {}",
            renewed.service_name,
            renewed.member_name,
            renewed.variant_name.as_deref().map(|v| format!(" ({})", v)).unwrap_or_default(),
            renewed.end_date.get(..10).unwrap_or(&renewed.end_date)
        ),
    )
    .await;
    Ok(renewed)
}

/// Moves an add-on's dates by hand. Admins and supervisors only, with a reason.
#[tauri::command]
pub async fn api_member_subscription_correct(
    svc: State<'_, ServiceContext>,
    id: i64,
    input: CorrectMemberSubscriptionInput,
) -> Result<MemberAdditionalSubscriptionDto, ApiError> {
    crate::api::error::require_perm(&svc, "members.start_date.change")?;
    let reason = input.reason.trim().to_string();
    let by = crate::api::subscription_change::signed_in_name(&svc);
    let corrected = crate::service::additional_service::correct_member_subscription(&svc.repo, id, input, by.as_deref())
        .await
        .map_err(ApiError::from)?;
    audit::log(
        &svc,
        audit::AREA_ADDON,
        "correct",
        "member_additional_subscription",
        id,
        format!(
            "Changed the dates of {} for {} to {} → {}: {}",
            corrected.service_name,
            corrected.member_name,
            corrected.start_date.get(..10).unwrap_or(&corrected.start_date),
            corrected.end_date.get(..10).unwrap_or(&corrected.end_date),
            reason
        ),
    )
    .await;
    Ok(corrected)
}

#[tauri::command]
pub async fn api_member_subscription_freeze(
    svc: State<'_, ServiceContext>,
    id: i64,
    input: FreezeMemberSubscriptionInput,
) -> Result<MemberAdditionalSubscriptionDto, ApiError> {
    crate::api::error::require_perm(&svc, "members.freeze")?;
    let frozen = freeze_member_subscription(&svc.repo, id, input)
        .await
        .map_err(ApiError::from)?;
    audit::log(
        &svc,
        audit::AREA_ADDON,
        "freeze",
        "member_additional_subscription",
        id,
        format!(
            "Froze {} for {}{}",
            frozen.service_name,
            frozen.member_name,
            frozen
                .freeze_duration_requested
                .map(|d| format!(" for {} days", d))
                .unwrap_or_else(|| " indefinitely".to_string())
        ),
    )
    .await;
    Ok(frozen)
}

#[tauri::command]
pub async fn api_member_subscription_unfreeze(
    svc: State<'_, ServiceContext>,
    id: i64,
) -> Result<MemberAdditionalSubscriptionDto, ApiError> {
    crate::api::error::require_perm(&svc, "members.freeze")?;
    let unfrozen = unfreeze_member_subscription(&svc.repo, id)
        .await
        .map_err(ApiError::from)?;
    audit::log(
        &svc,
        audit::AREA_ADDON,
        "unfreeze",
        "member_additional_subscription",
        id,
        format!("Unfroze {} for {}", unfrozen.service_name, unfrozen.member_name),
    )
    .await;
    Ok(unfrozen)
}

#[tauri::command]
pub async fn api_member_subscription_cancel(
    svc: State<'_, ServiceContext>,
    id: i64,
    reason: Option<String>,
) -> Result<MemberAdditionalSubscriptionDto, ApiError> {
    let cancelled = cancel_member_additional_subscription(&svc.repo, id, reason.clone())
        .await
        .map_err(ApiError::from)?;
    audit::log(
        &svc,
        audit::AREA_ADDON,
        "status_change",
        "member_additional_subscription",
        id,
        match reason.as_deref().map(str::trim).filter(|r| !r.is_empty()) {
            Some(r) => format!("Cancelled add-on #{}: {}", id, r),
            None => format!("Cancelled add-on #{}", id),
        },
    )
    .await;
    Ok(cancelled)
}

#[tauri::command]
pub async fn api_member_subscription_set_trainer(
    svc: State<'_, ServiceContext>,
    id: i64,
    trainer_staff_id: Option<i64>,
) -> Result<MemberAdditionalSubscriptionDto, ApiError> {
    let updated = crate::service::additional_service::set_member_subscription_trainer(&svc.repo, id, trainer_staff_id)
        .await
        .map_err(ApiError::from)?;
    audit::log(
        &svc,
        audit::AREA_ADDON,
        "update",
        "member_additional_subscription",
        id,
        match updated.trainer_name.as_deref() {
            Some(t) => format!("Trainer for {}'s {} set to {}", updated.member_name, updated.service_name, t),
            None => format!("Trainer removed from {}'s {}", updated.member_name, updated.service_name),
        },
    )
    .await;
    Ok(updated)
}

/// Add-on badges for the members shown on one page of the members list.
#[tauri::command]
pub async fn api_member_addon_badges(
    svc: State<'_, ServiceContext>,
    member_ids: Vec<i64>,
) -> Result<Vec<crate::service::additional_service::MemberAddonBadgeDto>, ApiError> {
    crate::service::additional_service::member_addon_badges(&svc.repo, member_ids)
        .await
        .map_err(ApiError::from)
}
