use serde::{Deserialize, Serialize};
use chrono::{DateTime, Utc};
use tauri::{AppHandle, Emitter};
use log;

use crate::repository::{status as repo, member as repo_member, service as service_repo, financial as financial_repo, RepositoryContext};
use crate::service::member::{get_member_by_id, MemberDto, MemberError};
use crate::service::financial::CreateTransactionInput;

#[derive(Debug, Serialize)]
pub struct StatusEngineResult {
    pub transitions_processed: i32,
    pub members_updated: i32,
    pub errors: Vec<String>,
}

#[derive(Debug, Deserialize)]
pub struct ActivateMemberInput {
    pub subscription_start_date: DateTime<Utc>,
    pub payment_method_id: Option<i64>,
    #[serde(default)]
    pub includes_trainer: Option<bool>,
    #[serde(default)]
    pub trainer_add_on_amount: Option<f64>,
    /// Whether to take a *further* subscription payment at activation.
    ///
    /// Only consulted when the books already show one. A member with nothing on record
    /// is charged here regardless, because registration and activation are the only two
    /// moments the subscription can be booked and this is the last of them — so the
    /// charge lands exactly once across the pair, never zero times.
    #[serde(default)]
    pub record_payment: Option<bool>,
    /// A discount on the subscription payment taken here.
    #[serde(default)]
    pub discount_code: Option<String>,
}

mod flexible_date_opt {
    use chrono::{DateTime, NaiveDate, NaiveDateTime, Utc};
    use serde::{self, Deserialize, Deserializer};

    pub fn deserialize<'de, D>(deserializer: D) -> Result<Option<DateTime<Utc>>, D::Error>
    where
        D: Deserializer<'de>,
    {
        let opt = Option::<String>::deserialize(deserializer)?;
        match opt {
            None => Ok(None),
            Some(s) if s.trim().is_empty() => Ok(None),
            Some(s) => {
                if let Ok(dt) = DateTime::parse_from_rfc3339(&s) {
                    return Ok(Some(dt.with_timezone(&Utc)));
                }
                if let Ok(d) = NaiveDate::parse_from_str(&s, "%Y-%m-%d") {
                    let naive_dt = d.and_hms_opt(0, 0, 0).unwrap();
                    return Ok(Some(DateTime::<Utc>::from_naive_utc_and_offset(naive_dt, Utc)));
                }
                if let Ok(naive_dt) = NaiveDateTime::parse_from_str(&s, "%Y-%m-%d %H:%M:%S") {
                    return Ok(Some(DateTime::<Utc>::from_naive_utc_and_offset(naive_dt, Utc)));
                }
                Err(serde::de::Error::custom(format!("Invalid date format '{}', expected YYYY-MM-DD or RFC 3339", s)))
            }
        }
    }
}

#[derive(Debug, Deserialize)]
pub struct FreezeMemberInput {
    #[serde(default)]
    pub freeze_type: Option<String>,
    #[serde(default)]
    pub freeze_duration_days: Option<i64>,
    #[serde(default, deserialize_with = "flexible_date_opt::deserialize")]
    pub frozen_start_date: Option<DateTime<Utc>>,
    #[serde(default, deserialize_with = "flexible_date_opt::deserialize")]
    pub frozen_until_date: Option<DateTime<Utc>>,
    #[serde(default)]
    pub reason: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct UnfreezeMemberInput {
    pub extend_subscription: bool,
}

#[derive(Debug, Deserialize)]
pub struct DeactivateMemberInput {
    pub reason: String,
}

#[derive(Debug, Deserialize)]
pub struct ReactivateMemberInput {
    pub new_service_id: i64,
    pub subscription_start_date: DateTime<Utc>,
    pub payment_method_id: Option<i64>,
    #[serde(default)]
    pub includes_trainer: Option<bool>,
    #[serde(default)]
    pub trainer_add_on_amount: Option<f64>,
    /// A discount on the renewal payment.
    #[serde(default)]
    pub discount_code: Option<String>,
    /// Set only by the online payments inbox: the renewal was already paid online, so
    /// that payment is recorded instead of a new charge. Never read from the screen.
    #[serde(skip)]
    pub prepaid: Option<Prepaid>,
}

/// A renewal a member already paid online, applied by staff from the inbox.
#[derive(Debug, Clone)]
pub struct Prepaid {
    pub amount: f64,
    pub paid_at: DateTime<Utc>,
    pub payment_method_id: Option<i64>,
    /// SantimPay reference and how they paid, kept on the payment's notes
    pub note: String,
}

impl Prepaid {
    /// The charge as it was paid: no discount, whatever the plan costs today.
    pub(crate) fn charge(&self) -> DiscountedCharge {
        DiscountedCharge {
            amount: self.amount,
            original_amount: None,
            discount_amount: None,
            discount_id: None,
            discount_code: None,
        }
    }
}

/// A subscription charge with an optional discount: what is actually paid, and the
/// transaction fields that record the discount so finance and the discount's usage
/// both see it. Counts one use of the discount when one applies.
pub(crate) struct DiscountedCharge {
    pub(crate) amount: f64,
    pub(crate) original_amount: Option<f64>,
    pub(crate) discount_amount: Option<f64>,
    pub(crate) discount_id: Option<i64>,
    pub(crate) discount_code: Option<String>,
}

///
/// The discount is checked and priced here, for the plan being sold; a code that
/// cannot be used on it refuses the charge with the reason.
pub(crate) async fn discounted_charge(
    repo_ctx: &RepositoryContext,
    price: f64,
    code: Option<&str>,
    service_id: i64,
) -> Result<DiscountedCharge, String> {
    let applied =
        crate::service::discount::apply(repo_ctx, code, Some(("membership", service_id)), price).await?;
    Ok(match applied {
        Some(d) => {
            // Never more than the price, never negative.
            let off = d.amount.clamp(0.0, price.max(0.0));
            DiscountedCharge {
                amount: (price - off).max(0.0),
                original_amount: Some(price),
                discount_amount: Some(off),
                discount_id: Some(d.id),
                discount_code: Some(d.code),
            }
        }
        None => DiscountedCharge {
            amount: price,
            original_amount: None,
            discount_amount: None,
            discount_id: None,
            discount_code: None,
        },
    })
}

#[derive(Debug, thiserror::Error, Serialize)]
pub enum StatusError {
    #[error("validation_failed: {0}")]
    Validation(String),
    #[error("not_found")]
    NotFound,
    #[error("invalid_transition: {0}")]
    InvalidTransition(String),
    #[error("database_error")]
    Database,
}

// Helper function to emit both notification and count change event
async fn emit_status_change_notification(
    repo_ctx: &RepositoryContext,
    app: &AppHandle,
    title: &str,
    message: &str,
    notif_type: &str,
) {
    // Insert notification with proper error handling
    match crate::repository::notification::insert_notification(
        &repo_ctx.pool,
        title,
        message,
        notif_type,
    ).await {
        Ok(_) => {
            log::info!("Successfully created notification: {}", title);
        }
        Err(e) => {
            log::error!("Failed to create notification '{}': {:?}", title, e);
        }
    }
    
    // Emit notification count change event
    match crate::service::notification::count_unread_notifications(repo_ctx).await {
        Ok(count) => {
            let _ = app.emit("notification:count_changed", serde_json::json!({"count": count}));
        }
        Err(e) => {
            log::error!("Failed to get unread notification count for status change event: {:?}", e);
        }
    }
    
    // Also emit a status change event for the UI
    let _ = app.emit("member:status_changed", serde_json::json!({
        "title": title,
        "message": message,
        "type": notif_type
    }));
}

// Helper function to create warning notifications for members approaching expiration
async fn check_and_create_warning_notifications(
    repo_ctx: &RepositoryContext,
    app: &AppHandle,
    member: &repo::MemberStatusInfo,
    days_left: i64,
) {
    // Only create warnings for active members
    if member.status != "active" {
        return;
    }

    // Check for 5-day warning
    if days_left == 5 {
        let notification_type = "5_days_warning";
        match crate::repository::notification::has_recent_warning_notification(
            &repo_ctx.pool,
            member.id,
            notification_type,
        ).await {
            Ok(false) => {
                log::info!("Creating 5-day warning notification for member {}", member.id);
                emit_status_change_notification(
                    repo_ctx,
                    app,
                    &format!("Member {} (#{member_id}) - 5 days remaining", member.full_name, member_id = member.id),
                    &format!("Subscription for {} (#{}) will expire in 5 days. Consider contacting them for renewal.", member.full_name, member.id),
                    notification_type,
                ).await;
            }
            Ok(true) => {
                log::debug!("5-day warning already sent for member {}", member.id);
            }
            Err(e) => {
                log::error!("Failed to check existing 5-day warning for member {}: {:?}", member.id, e);
            }
        }
    }

    // Check for 1-day warning
    if days_left == 1 {
        let notification_type = "1_day_warning";
        match crate::repository::notification::has_recent_warning_notification(
            &repo_ctx.pool,
            member.id,
            notification_type,
        ).await {
            Ok(false) => {
                log::info!("Creating 1-day warning notification for member {}", member.id);
                emit_status_change_notification(
                    repo_ctx,
                    app,
                    &format!("Member {} (#{member_id}) - 1 day remaining", member.full_name, member_id = member.id),
                    &format!("Subscription for {} (#{}) will expire tomorrow. Urgent renewal needed!", member.full_name, member.id),
                    notification_type,
                ).await;
            }
            Ok(true) => {
                log::debug!("1-day warning already sent for member {}", member.id);
            }
            Err(e) => {
                log::error!("Failed to check existing 1-day warning for member {}: {:?}", member.id, e);
            }
        }
    }
}

impl From<sqlx::Error> for StatusError {
    fn from(e: sqlx::Error) -> Self {
        match e {
            sqlx::Error::RowNotFound => StatusError::NotFound,
            _ => StatusError::Database,
        }
    }
}

impl From<MemberError> for StatusError {
    fn from(e: MemberError) -> Self {
        match e {
            MemberError::NotFound => StatusError::NotFound,
            MemberError::Validation(msg) => StatusError::Validation(msg),
            _ => StatusError::Database,
        }
    }
}

// Calculate days left for a member
fn calculate_days_left(member: &repo::MemberStatusInfo) -> i64 {
    let now = Utc::now();
    let days_until_end = (member.subscription_end_date - now).num_days();
    
    match member.service_max_usage {
        Some(max_usage) => {
            let usage_left = max_usage - member.subscription_used_count;
            std::cmp::min(days_until_end, usage_left)
        }
        None => days_until_end,
    }
}

// Determine what status a member should have
fn compute_target_status(member: &repo::MemberStatusInfo) -> String {
    let now = Utc::now();
    let days_left = calculate_days_left(member);
    
    match member.status.as_str() {
        "active" => {
            if days_left <= 0 {
                "inactive".to_string()
            } else {
                "active".to_string()
            }
        }
        "frozen" => {
            let freeze_expired = match member.frozen_until_date {
                Some(until) => now > until,
                None => false, // Indefinite freeze: stays frozen until manually unfrozen
            };
            
            if freeze_expired {
                if days_left > 0 && member.subscription_status == "active" {
                    "active".to_string()
                } else {
                    "inactive".to_string()
                }
            } else {
                "frozen".to_string()
            }
        }
        _ => member.status.clone(), // pending, inactive - no auto change
    }
}

fn compute_membership_tier(first_registered_at: DateTime<Utc>) -> Option<String> {
    let now = Utc::now();
    let days = (now - first_registered_at).num_days();
    // Approximate months by 30 days; thresholds are 4/8/12/18 months.
    let months = days / 30;
    if months >= 18 {
        Some("bright".to_string())
    } else if months >= 12 {
        Some("platinum".to_string())
    } else if months >= 8 {
        Some("gold".to_string())
    } else if months >= 4 {
        Some("silver".to_string())
    } else {
        None
    }
}

async fn update_member_tier_if_needed(
    repo_ctx: &RepositoryContext,
    member: &repo::MemberStatusInfo,
) -> Result<bool, StatusError> {
    let target_tier = compute_membership_tier(member.first_registered_at);
    if target_tier.as_deref() == member.membership_tier.as_deref() {
        return Ok(false);
    }
    let affected = crate::repository::member::update_member_membership_tier(
        &repo_ctx.pool,
        member.id,
        target_tier.as_deref(),
    )
    .await?;
    if affected > 0 {
        let _ = crate::service::sync::mark_for_sync(&repo_ctx.pool, "member", member.id).await;
        crate::service::device_sync::queue_subject_sync_quiet(repo_ctx, "member", member.id).await;
        Ok(true)
    } else {
        Ok(false)
    }
}

// Run status check for a single member
pub async fn check_single_member_status(
    repo_ctx: &RepositoryContext,
    app: Option<&AppHandle>,
    member_id: i64,
) -> Result<bool, StatusError> {
    // Fetch only the single member we need
    let member_opt = repo::get_member_for_status_check(&repo_ctx.pool, member_id).await?;
    let Some(member) = member_opt else {
        return Ok(false); // Member not found or not eligible for status checks
    };

    // Update tier opportunistically whenever we check a member
    let _ = update_member_tier_if_needed(repo_ctx, &member).await;

    let days_left = calculate_days_left(&member);
    let target_status = compute_target_status(&member);
    
    // Check for warning notifications before status transitions
    if let Some(app) = app {
        check_and_create_warning_notifications(repo_ctx, app, &member, days_left).await;
    }
    
    // A renewal paid ahead takes over here, where the member would otherwise lapse.
    if member.status == "active" && target_status == "inactive" {
        match crate::service::renewal::start_due_renewal(repo_ctx, member.id).await {
            Ok(true) => return Ok(true),
            Ok(false) => {}
            Err(e) => log::warn!("Renewal paid ahead for member {} not started: {:?}", member.id, e),
        }
    }

    if target_status != member.status {
        match target_status.as_str() {
            "active" => {
                // Unfreeze to active and extend subscription by elapsed frozen time
                match repo::unfreeze_member(&repo_ctx.pool, member.id, true).await {
                    Ok(affected) if affected > 0 => {
                        // Mark for sync
                        let _ = crate::service::sync::mark_for_sync(&repo_ctx.pool, "member", member.id).await;
                        crate::service::device_sync::queue_subject_sync_quiet(repo_ctx, "member", member.id).await;

                        // Notification: member automatically unfrozen
                        if let Some(app) = app {
                            emit_status_change_notification(
                                repo_ctx,
                                app,
                                &format!("Member {} (#{member_id}) unfrozen", member.full_name, member_id = member.id),
                                &format!("{} (#{}) was automatically unfrozen and returned to active status.", member.full_name, member.id),
                                "member_unfrozen",
                            ).await;
                        }
                        Ok(true)
                    }
                    _ => Ok(false)
                }
            }
            "inactive" => {
                // Deactivate
                match repo::update_member_status(&repo_ctx.pool, member.id, "inactive").await {
                    Ok(affected) if affected > 0 => {
                        // Mark for sync
                        let _ = crate::service::sync::mark_for_sync(&repo_ctx.pool, "member", member.id).await;
                        crate::service::device_sync::queue_subject_sync_quiet(repo_ctx, "member", member.id).await;
                        
                        // Notification: member has been inactive
                        if let Some(app) = app {
                            emit_status_change_notification(
                                repo_ctx,
                                app,
                                &format!("Member {} (#{member_id}) became inactive", member.full_name, member_id = member.id),
                                &format!("{} (#{}) transitioned to inactive status (subscription ended).", member.full_name, member.id),
                                "member_inactive",
                            ).await;
                        }
                        Ok(true)
                    }
                    _ => Ok(false)
                }
            }
            _ => Ok(false)
        }
    } else {
        Ok(false) // No status change needed
    }
}

// Run automatic status transitions for all members
pub async fn run_automatic_status_transitions(
    repo_ctx: &RepositoryContext,
    app: Option<&AppHandle>,
) -> Result<StatusEngineResult, StatusError> {
    log::info!("Starting automatic status transitions");
    let members = repo::get_all_members_for_status_check(&repo_ctx.pool).await?;
    log::info!("Found {} members to check for status transitions", members.len());
    
    let mut transitions_processed = 0;
    let mut members_updated = 0;
    let mut errors = Vec::new();
    
    for member in members {
        // Keep membership tier fresh as part of the same engine
        match update_member_tier_if_needed(repo_ctx, &member).await {
            Ok(true) => {
                members_updated += 1;
            }
            Ok(false) => {}
            Err(e) => {
                errors.push(format!("Failed to update membership tier for member {}: {}", member.id, e));
            }
        }

        let days_left = calculate_days_left(&member);
        let target_status = compute_target_status(&member);
        
        // Check for warning notifications before status transitions
        if let Some(app) = app {
            check_and_create_warning_notifications(repo_ctx, app, &member, days_left).await;
        }
        
        // A renewal paid ahead takes over here, where the member would otherwise lapse.
        if member.status == "active" && target_status == "inactive" {
            match crate::service::renewal::start_due_renewal(repo_ctx, member.id).await {
                Ok(true) => {
                    transitions_processed += 1;
                    members_updated += 1;
                    continue;
                }
                Ok(false) => {}
                Err(e) => errors.push(format!("Failed to start the renewal paid ahead for member {}: {:?}", member.id, e)),
            }
        }

        if target_status != member.status {
            log::info!("Member {} needs status transition from '{}' to '{}'",
                      member.id, member.status, target_status);
            match target_status.as_str() {
                "active" => {
                    // Unfreeze to active and extend subscription by elapsed frozen time
                    match repo::unfreeze_member(&repo_ctx.pool, member.id, true).await {
                        Ok(affected) if affected > 0 => {
                            transitions_processed += 1;
                            members_updated += 1;
                            
                            // Mark for sync
                            let _ = crate::service::sync::mark_for_sync(&repo_ctx.pool, "member", member.id).await;
                            crate::service::device_sync::queue_subject_sync_quiet(repo_ctx, "member", member.id).await;
                            
                            // Notification: member automatically unfrozen
                            if let Some(app) = app {
                                log::info!("Creating notification for member {} unfreeze", member.id);
                                emit_status_change_notification(
                                    repo_ctx,
                                    app,
                                    &format!("Member {} (#{member_id}) unfrozen", member.full_name, member_id = member.id),
                                    &format!("{} (#{}) was automatically unfrozen and returned to active status.", member.full_name, member.id),
                                    "member_unfrozen",
                                ).await;
                            }
                        }
                        Ok(_) => {
                            errors.push(format!("Member {} not found or unchanged", member.id));
                        }
                        Err(e) => {
                            errors.push(format!("Failed to activate member {}: {}", member.id, e));
                        }
                    }
                }
                 "inactive" => {
                    // Deactivate
                     match repo::update_member_status(&repo_ctx.pool, member.id, "inactive").await {
                        Ok(affected) if affected > 0 => {
                            transitions_processed += 1;
                            members_updated += 1;
                            
                            // Mark for sync
                            let _ = crate::service::sync::mark_for_sync(&repo_ctx.pool, "member", member.id).await;
                            crate::service::device_sync::queue_subject_sync_quiet(repo_ctx, "member", member.id).await;
                            
                             // Notification: member has been inactive
                             if let Some(app) = app {
                                 log::info!("Creating notification for member {} becoming inactive", member.id);
                                 emit_status_change_notification(
                                     repo_ctx,
                                     app,
                                     &format!("Member {} (#{member_id}) became inactive", member.full_name, member_id = member.id),
                                     &format!("{} (#{}) transitioned to inactive status (subscription ended).", member.full_name, member.id),
                                     "member_inactive",
                                 ).await;
                             }
                        }
                        Ok(_) => {
                            errors.push(format!("Member {} not found or unchanged", member.id));
                        }
                        Err(e) => {
                            errors.push(format!("Failed to deactivate member {}: {}", member.id, e));
                        }
                    }
                }
                _ => {}
            }
        }
    }
    
    // Add-on subscriptions get the same treatment as memberships: a freeze whose
    // period is over ends, and a lapsed one is marked expired in the database, not
    // only on screen, so lists, filters and badges agree without anyone opening
    // each member first.
    match crate::service::additional_service::sweep_subscription_states(repo_ctx).await {
        Ok((unfrozen, expired)) => {
            transitions_processed += (unfrozen + expired) as i32;
            if unfrozen + expired > 0 {
                log::info!("Add-on subscriptions: {} unfrozen, {} marked expired", unfrozen, expired);
            }
        }
        Err(e) => errors.push(format!("Failed to update add-on subscriptions: {}", e)),
    }

    log::info!("Status engine completed: {} transitions processed, {} members updated, {} errors", 
              transitions_processed, members_updated, errors.len());
    
    Ok(StatusEngineResult {
        transitions_processed,
        members_updated,
        errors,
    })
}

pub(crate) fn validate_trainer_add_on_amount(amt: Option<f64>) -> Result<(), StatusError> {
    if let Some(a) = amt {
        if !a.is_finite() || a < 0.0 {
            return Err(StatusError::Validation(
                "trainer_add_on_amount must be a non-negative finite number".to_string(),
            ));
        }
    }
    Ok(())
}

/// The trainer add-on payment, when the desk charged one.
pub(crate) async fn trainer_add_on_payment(
    repo_ctx: &RepositoryContext,
    member_id: i64,
    payment_method_id: Option<i64>,
    includes_trainer: Option<bool>,
    trainer_add_on_amount: Option<f64>,
) -> Option<CreateTransactionInput> {
    let trainer_amount = trainer_add_on_amount.unwrap_or(0.0);
    if trainer_amount <= 0.0 {
        return None;
    }
    let category_id = financial_repo::get_income_category_by_name(
        &repo_ctx.pool,
        "Trainer add-on",
    )
    .await
    .ok()
    .flatten()
    .map(|c| c.id);
    let notes = match includes_trainer {
        Some(true) => Some("Subscription period includes trainer".to_string()),
        _ => None,
    };
    Some(CreateTransactionInput {
        transaction_type: "income".to_string(),
        amount: trainer_amount,
        transaction_date: Utc::now(),
        description: "Trainer add-on".to_string(),
        member_id: Some(member_id),
        service_id: None,
        payment_method_id,
        income_category_id: category_id,
        payment_status: Some("paid".to_string()),
        subscription_period_start: None,
        subscription_period_end: None,
        expense_category_id: None,
        vendor: None,
        receipt_url: None,
        notes,
        reference_transaction_id: None,
        original_amount: None,
        discount_amount: None,
        discount_id: None,
        discount_code: None,
        additional_service_id: None,
        usage_service_id: None,
    })
}

/// Books the payments for a period just started, or puts the member back as they were.
///
/// The member row changes first because the period's dates come from it; if the money
/// then cannot be recorded, the change is undone so no one is left active with nothing
/// in the books to show for it.
async fn book_or_undo(
    repo_ctx: &RepositoryContext,
    member_id: i64,
    snapshot: &repo_member::MemberSnapshot,
    payments: Vec<CreateTransactionInput>,
) -> Result<(), StatusError> {
    let discounts: Vec<i64> = payments.iter().filter_map(|p| p.discount_id).collect();
    match crate::service::financial::book_payments(repo_ctx, payments).await {
        Ok(txs) => {
            crate::service::member::link_period_payment(repo_ctx, member_id, &txs).await;
            Ok(())
        }
        Err(e) => {
            for id in discounts {
                let _ = crate::repository::discount::decrement_discount_usage(&repo_ctx.pool, id).await;
            }
            repo_member::restore_member(&repo_ctx.pool, snapshot).await?;
            Err(StatusError::Validation(crate::service::financial::payment_failed_message(&e)))
        }
    }
}

// Manual status transitions
pub async fn activate_pending_member(
    repo_ctx: &RepositoryContext,
    member_id: i64,
    input: ActivateMemberInput,
) -> Result<MemberDto, StatusError> {
    // Validate member exists and is pending
    let member = get_member_by_id(repo_ctx, member_id).await?;
    
    if member.status != "pending" {
        return Err(StatusError::InvalidTransition(
            "Only pending members can be activated".to_string()
        ));
    }
    
    if member.service_id.is_none() {
        return Err(StatusError::Validation(
            "Member must have a service assigned before activation".to_string()
        ));
    }
    if let Some(sid) = member.service_id {
        if crate::service::member::is_group_plan(&repo_ctx.pool, sid).await? {
            return Err(StatusError::Validation(
                crate::service::member::GROUP_PLAN_REFUSAL.to_string(),
            ));
        }
    }

    validate_trainer_add_on_amount(input.trainer_add_on_amount)?;

    let snapshot = repo_member::snapshot_member(&repo_ctx.pool, member_id).await?;
    let affected = repo::activate_pending_member(
        &repo_ctx.pool,
        member_id,
        input.subscription_start_date,
    ).await?;

    if affected == 0 {
        return Err(StatusError::NotFound);
    }

    let updated = get_member_by_id(repo_ctx, member_id).await.map_err(StatusError::from)?;

    // Book the subscription income for this activation, unless it was already taken
    // when the member registered.
    //
    // The guarantee is "recorded once": the default is computed from what is actually
    // in the books rather than assumed, so a member who paid at the desk on signup day
    // is not charged again a week later, and one who paid nothing then is still
    // charged now. An explicit choice from the desk still wins over both.
    let already_paid = financial_repo::find_subscription_payment(&repo_ctx.pool, member_id)
        .await
        .unwrap_or(None);
    let record_payment = match (already_paid.is_some(), input.record_payment) {
        // Nothing on record yet. Registration is the only other moment this could have
        // been taken, and it was not, so it is booked here whatever the request says;
        // otherwise a member starts an active subscription having paid nothing, and the
        // takings are short with nothing to show which member it was.
        (false, _) => true,
        // Already booked at registration. Only a deliberate yes takes more money.
        (true, choice) => choice.unwrap_or(false),
    };
    let mut payments = Vec::new();
    if let (true, Some(service_id)) = (record_payment, updated.service_id) {
        let service = match service_repo::get_service_by_id(&repo_ctx.pool, service_id).await {
            Ok(s) => s,
            Err(_) => {
                repo_member::restore_member(&repo_ctx.pool, &snapshot).await?;
                return Err(StatusError::Validation(
                    "The plan could not be found, so its payment could not be recorded. Nothing was changed.".into(),
                ));
            }
        };
        let category_id = financial_repo::get_income_category_by_name(
            &repo_ctx.pool,
            "Subscription"
        ).await.ok().flatten().map(|c| c.id);
        let charge = match discounted_charge(
            repo_ctx,
            service.price,
            input.discount_code.as_deref(),
            service_id,
        )
        .await
        {
            Ok(c) => c,
            Err(msg) => {
                repo_member::restore_member(&repo_ctx.pool, &snapshot).await?;
                return Err(StatusError::Validation(msg));
            }
        };
        payments.push(CreateTransactionInput {
            transaction_type: "income".to_string(),
            amount: charge.amount,
            transaction_date: Utc::now(),
            description: format!("Subscription payment for {}", service.name),
            member_id: Some(member_id),
            service_id: Some(service_id),
            payment_method_id: input.payment_method_id,
            income_category_id: category_id,
            payment_status: Some("paid".to_string()),
            subscription_period_start: Some(input.subscription_start_date),
            subscription_period_end: Some(updated.subscription_end_date),
            expense_category_id: None,
            vendor: None,
            receipt_url: None,
            notes: None,
            reference_transaction_id: None,
            original_amount: charge.original_amount,
            discount_amount: charge.discount_amount,
            discount_id: charge.discount_id,
            discount_code: charge.discount_code,
            additional_service_id: None,
            usage_service_id: None,
        });
    }
    payments.extend(
        trainer_add_on_payment(
            repo_ctx,
            member_id,
            input.payment_method_id,
            input.includes_trainer,
            input.trainer_add_on_amount,
        )
        .await,
    );
    book_or_undo(repo_ctx, member_id, &snapshot, payments).await?;

    // Paid at registration and not charged again: that payment is what this period
    // was bought with, so it is linked to it, and the period keeps its worth for a
    // later plan change.
    if !record_payment {
        if let Ok(Some(tx)) = crate::repository::plan_change::unlinked_plan_payment(
            &repo_ctx.pool,
            member_id,
            updated.subscription_start_date,
            updated.subscription_end_date,
        )
        .await
        {
            crate::repository::plan_history::attach_payment(&repo_ctx.pool, member_id, tx).await;
        }
    }

    // Mark for sync
    let _ = crate::service::sync::mark_for_sync(&repo_ctx.pool, "member", member_id).await;
    crate::service::device_sync::queue_subject_sync_quiet(repo_ctx, "member", member_id).await;

    // No notification for manual activation
    Ok(updated)
}

pub async fn freeze_member(
    repo_ctx: &RepositoryContext,
    member_id: i64,
    input: FreezeMemberInput,
) -> Result<MemberDto, StatusError> {
    // Validate member exists and is active
    let member = get_member_by_id(repo_ctx, member_id).await?;
    
    if member.status != "active" {
        return Err(StatusError::InvalidTransition(
            "Only active members can be frozen".to_string()
        ));
    }
    
    let freeze_type = input.freeze_type.as_deref().unwrap_or("period");
    let start_date = input.frozen_start_date.unwrap_or_else(Utc::now);

    let (until_date, duration_requested) = match freeze_type {
        "period" => {
            let days = input.freeze_duration_days.unwrap_or(30);
            if days <= 0 || days > 365 {
                return Err(StatusError::Validation(
                    "Freeze duration must be between 1 and 365 days".to_string(),
                ));
            }
            let until = start_date + chrono::Duration::days(days);
            (Some(until), Some(days))
        }
        "date_range" => {
            let until = input.frozen_until_date.ok_or_else(|| {
                StatusError::Validation("Freeze end date is required for date range freeze".into())
            })?;
            if until <= start_date {
                return Err(StatusError::Validation(
                    "Freeze end date must be after freeze start date".into(),
                ));
            }
            let days = (until - start_date).num_days();
            (Some(until), Some(days))
        }
        "indefinite" => (None, None),
        _ => {
            let days = input.freeze_duration_days.unwrap_or(30);
            let until = start_date + chrono::Duration::days(days);
            (Some(until), Some(days))
        }
    };

    let reason_val = input.reason.unwrap_or_else(|| {
        if freeze_type == "indefinite" {
            "Indefinite freeze".to_string()
        } else {
            "Member freeze".to_string()
        }
    });

    let affected = repo::freeze_member(
        &repo_ctx.pool,
        member_id,
        start_date,
        until_date,
        duration_requested,
        &reason_val,
    ).await?;
    
    if affected == 0 {
        return Err(StatusError::NotFound);
    }
    
    // Mark for sync
    let _ = crate::service::sync::mark_for_sync(&repo_ctx.pool, "member", member_id).await;
    crate::service::device_sync::queue_subject_sync_quiet(repo_ctx, "member", member_id).await;
    
    get_member_by_id(repo_ctx, member_id).await.map_err(StatusError::from)
}

pub async fn unfreeze_member(
    repo_ctx: &RepositoryContext,
    member_id: i64,
    _input: UnfreezeMemberInput,
) -> Result<MemberDto, StatusError> {
    // Validate member exists and is frozen
    let member = get_member_by_id(repo_ctx, member_id).await?;
    
    if member.status != "frozen" {
        return Err(StatusError::InvalidTransition(
            "Only frozen members can be unfrozen".to_string()
        ));
    }
    
    // Always extend subscription by actual frozen period
    let affected = repo::unfreeze_member(&repo_ctx.pool, member_id, true).await?;
    
    if affected == 0 {
        return Err(StatusError::NotFound);
    }
    
    // Mark for sync
    let _ = crate::service::sync::mark_for_sync(&repo_ctx.pool, "member", member_id).await;
    crate::service::device_sync::queue_subject_sync_quiet(repo_ctx, "member", member_id).await;
    
    let updated = get_member_by_id(repo_ctx, member_id).await.map_err(StatusError::from)?;
    // No notification for manual unfreeze
    Ok(updated)
}

pub async fn deactivate_member(
    repo_ctx: &RepositoryContext,
    member_id: i64,
    input: DeactivateMemberInput,
) -> Result<MemberDto, StatusError> {
    // Validate member exists
    let member = get_member_by_id(repo_ctx, member_id).await?;
    
    if member.status == "inactive" {
        return Err(StatusError::InvalidTransition(
            "Member is already inactive".to_string()
        ));
    }
    // A period they have paid for is waiting; ending the membership would keep the
    // money and drop the period without anything on record saying so.
    if crate::repository::subscription_change::queued_plan(&repo_ctx.pool, member_id).await?.is_some() {
        return Err(StatusError::InvalidTransition(
            "This member has a renewal paid ahead. Cancel it (which refunds it) before deactivating.".to_string()
        ));
    }

    let affected = repo::deactivate_member(
        &repo_ctx.pool,
        member_id,
        &input.reason,
    ).await?;
    
    if affected == 0 {
        return Err(StatusError::NotFound);
    }
    
    // Mark for sync
    let _ = crate::service::sync::mark_for_sync(&repo_ctx.pool, "member", member_id).await;
    crate::service::device_sync::queue_subject_sync_quiet(repo_ctx, "member", member_id).await;
    
    get_member_by_id(repo_ctx, member_id).await.map_err(StatusError::from)
}

pub async fn reactivate_member(
    repo_ctx: &RepositoryContext,
    member_id: i64,
    input: ReactivateMemberInput,
) -> Result<MemberDto, StatusError> {
    // Validate member exists
    let member = get_member_by_id(repo_ctx, member_id).await?;
    
    if member.status == "active" {
        return Err(StatusError::InvalidTransition(
            "Member is already active".to_string()
        ));
    }
    if crate::repository::subscription_change::queued_plan(&repo_ctx.pool, member_id).await?.is_some() {
        return Err(StatusError::InvalidTransition(
            "This member already has a renewal paid ahead; it starts when the current period ends.".to_string()
        ));
    }

    // Validate service exists
    let service_exists = sqlx::query_scalar::<_, bool>(
        "SELECT EXISTS(SELECT 1 FROM service WHERE id = ? AND status = 'active')"
    )
    .bind(input.new_service_id)
    .fetch_one(&repo_ctx.pool)
    .await?;
    
    if !service_exists {
        return Err(StatusError::Validation(
            "Service not found or inactive".to_string()
        ));
    }

    if crate::service::member::is_group_plan(&repo_ctx.pool, input.new_service_id).await? {
        return Err(StatusError::Validation(
            crate::service::member::GROUP_PLAN_REFUSAL.to_string(),
        ));
    }

    validate_trainer_add_on_amount(input.trainer_add_on_amount)?;
    let service = service_repo::get_service_by_id(&repo_ctx.pool, input.new_service_id).await?;

    let snapshot = repo_member::snapshot_member(&repo_ctx.pool, member_id).await?;
    let affected = repo::reactivate_member(
        &repo_ctx.pool,
        member_id,
        input.new_service_id,
        input.subscription_start_date,
    ).await?;

    if affected == 0 {
        return Err(StatusError::NotFound);
    }

    let updated = get_member_by_id(repo_ctx, member_id).await.map_err(StatusError::from)?;

    // The renewal's payment, booked before anything else follows from the renewal.
    let category_id = financial_repo::get_income_category_by_name(
        &repo_ctx.pool,
        "Renewal"
    ).await.ok().flatten().map(|c| c.id);
    let charge = match &input.prepaid {
        Some(p) => p.charge(),
        None => match discounted_charge(
            repo_ctx,
            service.price,
            input.discount_code.as_deref(),
            input.new_service_id,
        )
        .await
        {
            Ok(c) => c,
            Err(msg) => {
                repo_member::restore_member(&repo_ctx.pool, &snapshot).await?;
                return Err(StatusError::Validation(msg));
            }
        },
    };
    let description = match (&input.prepaid, &charge.discount_code) {
        (Some(_), _) => format!("Online renewal payment for {}", service.name),
        (None, Some(code)) => format!("Renewal payment for {} (Discount: {})", service.name, code),
        (None, None) => format!("Renewal payment for {}", service.name),
    };
    let mut payments = vec![CreateTransactionInput {
        transaction_type: "income".to_string(),
        amount: charge.amount,
        transaction_date: input.prepaid.as_ref().map_or_else(Utc::now, |p| p.paid_at),
        description,
        member_id: Some(member_id),
        service_id: Some(input.new_service_id),
        payment_method_id: input.prepaid.as_ref().map_or(input.payment_method_id, |p| p.payment_method_id),
        income_category_id: category_id,
        payment_status: Some("paid".to_string()),
        subscription_period_start: Some(input.subscription_start_date),
        subscription_period_end: Some(updated.subscription_end_date),
        expense_category_id: None,
        vendor: None,
        receipt_url: None,
        notes: input.prepaid.as_ref().map(|p| p.note.clone()),
        reference_transaction_id: None,
        original_amount: charge.original_amount,
        discount_amount: charge.discount_amount,
        discount_id: charge.discount_id,
        discount_code: charge.discount_code,
        additional_service_id: None,
        usage_service_id: None,
    }];
    payments.extend(
        trainer_add_on_payment(
            repo_ctx,
            member_id,
            input.payment_method_id,
            input.includes_trainer,
            input.trainer_add_on_amount,
        )
        .await,
    );
    book_or_undo(repo_ctx, member_id, &snapshot, payments).await?;

    // Renewing on an individual plan is how someone carries on alone: they leave
    // whatever group they started with, which keeps its history.
    let _ = crate::repository::member_group::leave_current_group(&repo_ctx.pool, member_id).await;

    // Mark for sync
    let _ = crate::service::sync::mark_for_sync(&repo_ctx.pool, "member", member_id).await;
    crate::service::device_sync::queue_subject_sync_quiet(repo_ctx, "member", member_id).await;

    Ok(updated)
}

#[cfg(test)]
mod activation_payment_tests {
    /// The rule activation uses to decide whether to book the subscription income.
    ///
    /// Mirrors `activate_pending_member`. Written as a function so the guarantee can
    /// be stated as a test rather than only as a comment beside the call.
    fn should_charge(record_payment: Option<bool>, already_paid: bool) -> bool {
        match (already_paid, record_payment) {
            (false, _) => true,
            (true, choice) => choice.unwrap_or(false),
        }
    }

    #[test]
    fn a_member_who_paid_at_registration_is_not_charged_again() {
        assert!(
            !should_charge(None, true),
            "activating someone who already paid must not take their money twice"
        );
    }

    #[test]
    fn a_member_who_paid_nothing_yet_is_charged_on_activation() {
        assert!(
            should_charge(None, false),
            "the subscription has to be booked at least once"
        );
    }

    #[test]
    fn the_desk_can_take_a_further_payment() {
        // A second, genuine payment on activation day.
        assert!(should_charge(Some(true), true));
    }

    #[test]
    fn the_charge_cannot_be_skipped_when_nothing_was_ever_recorded() {
        // Registration and activation are the only two moments the subscription can be
        // booked. Declining at both would start an active member who has paid nothing,
        // leaving the takings short with no record of whose money is missing.
        assert!(
            should_charge(Some(false), false),
            "refusing at activation must not leave the subscription unpaid"
        );
    }
}
