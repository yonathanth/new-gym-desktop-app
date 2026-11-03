use tauri::State;

use super::error::{require_perm, ApiError};
use super::subscription_change::signed_in_name;
use crate::service::audit;
use crate::service::online_payment::{self, OnlinePayment, OnlinePaymentView};
use crate::service::ServiceContext;

/// The online payments inbox: waiting first, then rejected ones still to refund.
#[tauri::command]
pub async fn api_online_payments(
    svc: State<'_, ServiceContext>,
    status: Option<String>,
) -> Result<Vec<OnlinePaymentView>, ApiError> {
    Ok(online_payment::list(&svc.repo.pool, status.as_deref()).await?)
}

/// How many need someone: waiting to be applied, or rejected and not yet refunded.
#[tauri::command]
pub async fn api_online_payments_waiting(svc: State<'_, ServiceContext>) -> Result<i64, ApiError> {
    Ok(online_payment::waiting_count(&svc.repo.pool).await?)
}

/// Checks the website for new online payments now instead of at the next check.
#[tauri::command]
pub async fn api_online_payments_collect(svc: State<'_, ServiceContext>) -> Result<usize, ApiError> {
    online_payment::sync_with_website(&svc.repo)
        .await
        .map_err(|e| ApiError::Validation(format!("Could not reach the website: {}", e)))
}

/// Starts the renewal the member paid for online, or registers someone who joined
/// online. Same as doing it at the desk, with the online payment recorded instead of a
/// new charge.
#[tauri::command]
pub async fn api_online_payment_apply(svc: State<'_, ServiceContext>, id: i64) -> Result<OnlinePayment, ApiError> {
    let by = signed_in_name(&svc);
    let p = online_payment::apply(&svc.repo, id, by.as_deref()).await?;
    audit::log(
        &svc,
        audit::AREA_MEMBER,
        "online_payment_apply",
        "member",
        p.member_id.unwrap_or_default(),
        match (p.kind.as_str(), p.member_id) {
            ("join", Some(m)) => format!(
                "Applied online join payment {}: registered {} as member #{} on {} ({} days), {:.2} ETB",
                p.reference, p.member_name, m, p.service_name, p.service_period, p.amount
            ),
            _ => format!(
                "Applied online payment {} for member #{}: {} ({} days), {:.2} ETB",
                p.reference, p.member_id.unwrap_or_default(), p.service_name, p.service_period, p.amount
            ),
        },
    )
    .await;
    let _ = online_payment::sync_with_website(&svc.repo).await;
    Ok(p)
}

/// Turns an online payment down; the money is then refunded by hand.
#[tauri::command]
pub async fn api_online_payment_reject(
    svc: State<'_, ServiceContext>,
    id: i64,
    reason: String,
) -> Result<OnlinePayment, ApiError> {
    require_perm(&svc, "online_payments.manage")?;
    let by = signed_in_name(&svc);
    let p = online_payment::reject(&svc.repo.pool, id, &reason, by.as_deref()).await?;
    audit::log(
        &svc,
        audit::AREA_MEMBER,
        "online_payment_reject",
        "member",
        p.member_id.unwrap_or_default(),
        format!("Rejected online payment {} ({:.2} ETB) for {}: {}", p.reference, p.amount, p.member_name, reason.trim()),
    )
    .await;
    let _ = online_payment::sync_with_website(&svc.repo).await;
    Ok(p)
}

/// Records that a rejected payment's money was sent back.
#[tauri::command]
pub async fn api_online_payment_refunded(
    svc: State<'_, ServiceContext>,
    id: i64,
    note: Option<String>,
) -> Result<OnlinePayment, ApiError> {
    require_perm(&svc, "online_payments.manage")?;
    let by = signed_in_name(&svc);
    let p = online_payment::mark_refunded(&svc.repo.pool, id, note.as_deref(), by.as_deref()).await?;
    audit::log(
        &svc,
        audit::AREA_MEMBER,
        "online_payment_refunded",
        "member",
        p.member_id.unwrap_or_default(),
        format!("Refunded online payment {} ({:.2} ETB) by hand", p.reference, p.amount),
    )
    .await;
    let _ = online_payment::sync_with_website(&svc.repo).await;
    Ok(p)
}
