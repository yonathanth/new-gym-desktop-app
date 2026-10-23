use tauri::State;

use super::error::{require_admin, ApiError};
use crate::service::audit;
use crate::service::payroll::{self, CommissionRule, PayProfile, Payout, PayrollError};
use crate::service::ServiceContext;

impl From<PayrollError> for ApiError {
    fn from(e: PayrollError) -> Self {
        match e {
            PayrollError::Validation(m) => ApiError::Validation(m),
            PayrollError::NotFound => ApiError::NotFound,
            PayrollError::Database(m) => ApiError::Database(m),
        }
    }
}

/// One member of staff's pay: profile, rules and recent payouts (refreshed first).
#[derive(serde::Serialize)]
pub struct StaffPay {
    pub profile: Option<PayProfile>,
    pub rules: Vec<CommissionRule>,
    pub payouts: Vec<Payout>,
}

#[tauri::command]
pub async fn api_payroll_staff_get(svc: State<'_, ServiceContext>, staff_id: i64) -> Result<StaffPay, ApiError> {
    require_admin(&svc)?;
    let pool = &svc.repo.pool;
    payroll::refresh_staff(pool, staff_id, chrono::Local::now().date_naive()).await?;
    Ok(StaffPay {
        profile: payroll::get_profile(pool, staff_id).await?,
        rules: payroll::list_rules(pool, Some(staff_id)).await?,
        payouts: payroll::list_payouts(pool, Some(staff_id), 24).await?,
    })
}

/// Pay setup is for managers only: it decides what people are paid.
#[tauri::command]
pub async fn api_payroll_profile_save(svc: State<'_, ServiceContext>, profile: PayProfile) -> Result<PayProfile, ApiError> {
    require_admin(&svc)?;
    let saved = payroll::save_profile(&svc.repo.pool, &profile).await?;
    payroll::refresh_staff(&svc.repo.pool, saved.staff_id, chrono::Local::now().date_naive()).await?;
    audit::log(
        &svc,
        audit::AREA_STAFF,
        "update",
        "staff_pay_profile",
        saved.staff_id,
        format!(
            "Pay set for staff #{}: {} {} base, {} cycle from {}{}",
            saved.staff_id,
            saved.base_amount,
            saved.base_type,
            if saved.cycle == "monthly" { "monthly".to_string() } else { format!("{}-day", saved.cycle_days) },
            saved.cycle_start,
            if saved.deduct_absence { ", absences deducted" } else { "" }
        ),
    )
    .await;
    Ok(saved)
}

#[tauri::command]
pub async fn api_payroll_rule_save(svc: State<'_, ServiceContext>, rule: CommissionRule) -> Result<i64, ApiError> {
    require_admin(&svc)?;
    let id = payroll::save_rule(&svc.repo.pool, &rule).await?;
    let described = payroll::list_rules(&svc.repo.pool, Some(rule.staff_id))
        .await?
        .into_iter()
        .find(|r| r.id == id)
        .map(|r| r.description)
        .unwrap_or_default();
    audit::log(
        &svc,
        audit::AREA_STAFF,
        if rule.id > 0 { "update" } else { "create" },
        "staff_commission_rule",
        id,
        format!("Revenue share for staff #{}: {}", rule.staff_id, described),
    )
    .await;
    Ok(id)
}

#[tauri::command]
pub async fn api_payroll_rule_delete(svc: State<'_, ServiceContext>, id: i64) -> Result<(), ApiError> {
    require_admin(&svc)?;
    payroll::delete_rule(&svc.repo.pool, id).await?;
    audit::log(&svc, audit::AREA_STAFF, "delete", "staff_commission_rule", id, format!("Removed revenue share #{}", id)).await;
    Ok(())
}

/// Revenue shares on one plan (plan), add-on (addon) or drop-in (drop_in).
#[tauri::command]
pub async fn api_payroll_service_shares(
    svc: State<'_, ServiceContext>,
    kind: String,
    target_id: i64,
) -> Result<Vec<CommissionRule>, ApiError> {
    require_admin(&svc)?;
    Ok(payroll::list_service_shares(&svc.repo.pool, &kind, target_id).await?)
}

/// Every recent payout, refreshed first: what is building, due for approval, or recorded.
#[tauri::command]
pub async fn api_payroll_payouts(svc: State<'_, ServiceContext>) -> Result<Vec<Payout>, ApiError> {
    require_admin(&svc)?;
    payroll::refresh_all(&svc.repo.pool).await?;
    Ok(payroll::list_payouts(&svc.repo.pool, None, 200).await?)
}

/// Collects approvals from the website now instead of at the next check.
#[tauri::command]
pub async fn api_payroll_pull_approvals(svc: State<'_, ServiceContext>) -> Result<usize, ApiError> {
    require_admin(&svc)?;
    Ok(payroll::pull_approvals(&svc.repo).await?)
}
