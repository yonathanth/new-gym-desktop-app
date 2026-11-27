use tauri::State;

use super::error::ApiError;
use crate::repository::subscription_change as repo;
use crate::service::audit;
use crate::service::renewal::{self, QueuedPlanDto, RenewAheadInput};
use crate::service::ServiceContext;

/// Who is at the till, for the records that keep a name beyond the audit log's month.
pub(crate) fn signed_in_name(svc: &ServiceContext) -> Option<String> {
    svc.session().map(|s| s.username)
}

/// Takes a renewal from a member still on their current period.
#[tauri::command]
pub async fn api_member_renew_ahead(
    svc: State<'_, ServiceContext>,
    member_id: i64,
    input: RenewAheadInput,
) -> Result<QueuedPlanDto, ApiError> {
    crate::api::error::require_perm(&svc, "members.renew")?;
    crate::api::service::require_sponsored_assign(&svc, crate::service::sponsored::Kind::Plan, input.new_service_id).await?;
    let by = signed_in_name(&svc);
    let queued = renewal::renew_ahead(&svc.repo, member_id, input, by.as_deref())
        .await
        .map_err(ApiError::from)?;
    audit::log(
        &svc,
        audit::AREA_MEMBER,
        "renew_ahead",
        "member",
        member_id,
        format!(
            "Renewed member #{} ahead on {} ({} days), paid {:.2} ETB; starts {}",
            member_id,
            queued.plan.service_name,
            queued.plan.period_days,
            queued.plan.amount_paid.unwrap_or(0.0),
            queued.expected_start.date_naive()
        ),
    )
    .await;
    Ok(queued)
}

/// The renewal paid ahead that is waiting for this member, if any.
#[tauri::command]
pub async fn api_member_queued_plan(
    svc: State<'_, ServiceContext>,
    member_id: i64,
) -> Result<Option<QueuedPlanDto>, ApiError> {
    renewal::get_queued_plan(&svc.repo, member_id)
        .await
        .map_err(ApiError::from)
}

/// Cancels a renewal paid ahead and refunds it. Admins and supervisors only: it gives
/// money back.
#[tauri::command]
pub async fn api_member_cancel_renewal(
    svc: State<'_, ServiceContext>,
    member_id: i64,
    reason: String,
) -> Result<(), ApiError> {
    crate::api::error::require_perm(&svc, "members.override")?;
    let by = signed_in_name(&svc);
    renewal::cancel_renewal(&svc.repo, member_id, &reason, by.as_deref())
        .await
        .map_err(ApiError::from)?;
    audit::log(
        &svc,
        audit::AREA_MEMBER,
        "cancel_renewal",
        "member",
        member_id,
        format!("Cancelled and refunded the renewal paid ahead for member #{}: {}", member_id, reason.trim()),
    )
    .await;
    Ok(())
}

/// Hand-made changes to this member's plan and add-on periods, newest first.
#[tauri::command]
pub async fn api_member_corrections(
    svc: State<'_, ServiceContext>,
    member_id: i64,
) -> Result<Vec<repo::Correction>, ApiError> {
    repo::corrections_for_member(&svc.repo.pool, member_id)
        .await
        .map_err(|e| ApiError::Database(e.to_string()))
}

/// Every period of every add-on this member has had, newest first.
#[tauri::command]
pub async fn api_member_addon_periods(
    svc: State<'_, ServiceContext>,
    member_id: i64,
) -> Result<Vec<repo::AddonPeriod>, ApiError> {
    repo::addon_periods_for_member(&svc.repo.pool, member_id)
        .await
        .map_err(|e| ApiError::Database(e.to_string()))
}

// ---------------------------------------------------------------------------
// Changing plan part way through a period
// ---------------------------------------------------------------------------

/// How a downgrade's leftover credit is settled: "off", "days", "refund" or "choice".
#[tauri::command]
pub async fn api_plan_change_policy_get(svc: State<'_, ServiceContext>) -> Result<String, ApiError> {
    crate::repository::plan_change::downgrade_mode(&svc.repo.pool)
        .await
        .map_err(|e| ApiError::Database(e.to_string()))
}

/// Sets the downgrade policy. Admins only: it decides whether money goes back out.
#[tauri::command]
pub async fn api_plan_change_policy_set(svc: State<'_, ServiceContext>, mode: String) -> Result<String, ApiError> {
    super::error::require_admin(&svc)?;
    if !crate::repository::plan_change::DOWNGRADE_MODES.contains(&mode.as_str()) {
        return Err(ApiError::Validation(format!("Unknown downgrade setting '{}'", mode)));
    }
    crate::repository::plan_change::set_downgrade_mode(&svc.repo.pool, &mode)
        .await
        .map_err(|e| ApiError::Database(e.to_string()))?;
    audit::record(
        &svc,
        audit::Entry {
            area: audit::AREA_SETTINGS,
            action: "update",
            entity_type: Some("plan_change_policy"),
            entity_id: Some(1),
            summary: format!("Mid-period downgrades set to '{}'", mode),
            detail: Some(serde_json::json!({ "downgrade_mode": mode })),
        },
    )
    .await;
    Ok(mode)
}

/// What changing a member's plan now would come to. Writes nothing.
#[tauri::command]
pub async fn api_member_plan_change_quote(
    svc: State<'_, ServiceContext>,
    member_id: i64,
    new_service_id: i64,
    discount_code: Option<String>,
) -> Result<crate::service::plan_change::PlanChangeQuote, ApiError> {
    crate::service::plan_change::quote(&svc.repo, member_id, new_service_id, discount_code.as_deref())
        .await
        .map_err(ApiError::from)
}

/// Changes a member's plan now, crediting the unused part of the current one.
#[tauri::command]
pub async fn api_member_change_plan(
    svc: State<'_, ServiceContext>,
    member_id: i64,
    input: crate::service::plan_change::ChangePlanInput,
) -> Result<crate::repository::plan_change::PlanChangeRecord, ApiError> {
    crate::api::error::require_perm(&svc, "members.plan.change")?;
    crate::api::service::require_sponsored_assign(&svc, crate::service::sponsored::Kind::Plan, input.new_service_id).await?;
    let by = signed_in_name(&svc);
    let r = crate::service::plan_change::change_plan(&svc.repo, member_id, input, by.as_deref())
        .await
        .map_err(ApiError::from)?;
    let settled = match r.settlement.as_str() {
        "upgrade" => format!("paid {:.2} ETB", r.amount_paid),
        "refund" => format!("refunded {:.2} ETB", r.amount_refunded),
        "days" => format!("{} extra days", r.extra_days),
        _ => "nothing to pay".to_string(),
    };
    audit::log(
        &svc,
        audit::AREA_MEMBER,
        "plan_change",
        "member",
        member_id,
        format!(
            "Changed member #{} from {} to {}: credit {:.2} ETB, {}",
            member_id, r.from_service_name, r.to_service_name, r.credit, settled
        ),
    )
    .await;
    Ok(r)
}

/// A member's plan changes, newest first.
#[tauri::command]
pub async fn api_member_plan_changes(
    svc: State<'_, ServiceContext>,
    member_id: i64,
) -> Result<Vec<crate::repository::plan_change::PlanChangeRecord>, ApiError> {
    crate::repository::plan_change::list_for_member(&svc.repo.pool, member_id)
        .await
        .map_err(|e| ApiError::Database(e.to_string()))
}
