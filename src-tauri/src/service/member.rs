use serde::{Deserialize, Serialize};
use chrono::{DateTime, Utc};
use tauri::{AppHandle, Emitter};

use crate::repository::{member as repo, service as service_repo, financial as financial_repo, RepositoryContext};
use crate::service::financial::CreateTransactionInput;

#[derive(Debug, Serialize)]
pub struct MemberDto {
    pub id: i64,
    pub full_name: String,
    pub phone_number: String,
    pub email: Option<String>,
    pub first_registered_at: DateTime<Utc>,
    pub membership_tier: Option<String>,
    pub profile_image_url: Option<String>,
    pub fingerprint_template: Option<Vec<u8>>,
    pub subscription_start_date: DateTime<Utc>,
    pub subscription_end_date: DateTime<Utc>,
    pub subscription_used_count: i64,
    pub subscription_status: String,
    pub frozen: i64,
    pub frozen_start_date: Option<DateTime<Utc>>,
    pub frozen_until_date: Option<DateTime<Utc>>,
    pub frozen_reason: Option<String>,
    pub freeze_duration_requested: Option<i64>,
    pub status: String,
    pub service_id: Option<i64>,
    pub goals: Option<String>,
    pub blood_type: Option<String>,
    pub age: Option<i64>,
    pub height: Option<String>,
    pub telegram_username: Option<String>,
    pub remark: Option<String>,
    pub objective: Option<String>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Serialize)]
pub struct MemberSummaryDto {
    pub id: i64,
    pub full_name: String,
    pub phone_number: String,
    pub subscription_start_date: DateTime<Utc>,
    pub service_name: Option<String>,
    pub status: String,
    pub due: i64, // days left
    pub has_fingerprint: bool,
    pub fingerprint_corrupted: bool,
}

#[derive(Debug, Serialize)]
pub struct PaginatedMemberListDto {
    pub data: Vec<MemberSummaryDto>,
    pub total: i64,
    pub page: i64,
    pub limit: i64,
}

#[derive(Debug, Serialize)]
pub struct MemberCountsDto {
    pub total: i64,
    pub active: i64,
    pub inactive: i64,
    pub frozen: i64,
    pub pending: i64,
}

#[derive(Debug, Deserialize)]
pub struct CreateMemberInput {
    pub full_name: String,
    pub service_id: i64,
    pub phone_number: String,
    pub email: Option<String>,
    pub profile_image_url: Option<String>,
    pub fingerprint_template: Option<Vec<u8>>,
    pub status: Option<String>, // defaults to "pending"
    pub subscription_start_date: Option<DateTime<Utc>>,
    pub payment_method_id: Option<i64>,
    pub registration_fee_amount: Option<f64>,
    /// Not stored on member; used for trainer income transaction notes when applicable.
    pub includes_trainer: Option<bool>,
    pub trainer_add_on_amount: Option<f64>,
    /// Whether to book the income now, independently of the status being set.
    ///
    /// A member registered as pending has always recorded nothing, so someone who
    /// paid on the day they signed up only appeared in the books when they were
    /// activated — often a different day, sometimes a different month. Absent keeps
    /// the old rule: money is booked when, and only when, they start active.
    pub record_payment: Option<bool>,
    pub goals: Option<String>,
    pub blood_type: Option<String>,
    pub age: Option<i64>,
    pub height: Option<String>,
    pub telegram_username: Option<String>,
    pub remark: Option<String>,
    pub objective: Option<String>,
    #[serde(default)]
    pub discount_code: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct UpdateMemberInput {
    pub full_name: String,
    pub service_id: Option<i64>,
    pub phone_number: String,
    pub email: Option<String>,
    pub profile_image_url: Option<String>,
    pub fingerprint_template: Option<Vec<u8>>,
    // status is not set directly from members feature
    pub subscription_start_date: Option<DateTime<Utc>>,
    pub subscription_used_count: Option<i64>,
    pub freeze_duration_requested: Option<i64>,
    pub frozen_start_date: Option<DateTime<Utc>>,
    pub frozen_reason: Option<String>,
    pub payment_method_id: Option<i64>,
    pub goals: Option<String>,
    pub blood_type: Option<String>,
    pub age: Option<i64>,
    pub height: Option<String>,
    pub telegram_username: Option<String>,
    pub remark: Option<String>,
    pub objective: Option<String>,
    /// Why the plan, start date or visit count was changed by hand. Required for those
    /// changes, which only admins and supervisors may make: a payment explains every
    /// other change to a period, so this is what explains these.
    #[serde(default)]
    pub change_reason: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct MemberListParams {
    pub search: Option<String>,
    pub service_filter: Option<i64>,
    pub status_filter: Option<String>,
    /// The combined filter from the members page's Filters dialog.
    #[serde(default)]
    pub filter: Option<repo::MemberFilter>,
    pub sort_by: Option<String>,
    pub sort_order: Option<String>,
    pub limit: Option<i64>,
    pub offset: Option<i64>,
}

#[derive(Debug, thiserror::Error, Serialize)]
pub enum MemberError {
    #[error("validation_failed: {0}")]
    Validation(String),
    #[error("not_found")]
    NotFound,
    #[error("conflict: {0}")]
    Conflict(String),
    #[error("database_error")]
    Database,
}

impl From<sqlx::Error> for MemberError {
    fn from(e: sqlx::Error) -> Self {
        match e {
            sqlx::Error::RowNotFound => MemberError::NotFound,
            _ => MemberError::Database,
        }
    }
}

fn validate_email(email: &str) -> bool {
    // Simple email validation
    email.contains('@') && email.contains('.') && email.len() > 5
}

fn validate_phone(phone: &str) -> bool {
    // Strict validation: exactly 10 digits and starts with 09 or 07
    if !phone.chars().all(|c| c.is_ascii_digit()) {
        return false;
    }
    if phone.len() != 10 {
        return false;
    }
    phone.starts_with("09") || phone.starts_with("07")
}

/// Whether a plan is a group plan, which only the group flows may hand out: one
/// person alone on it would pay a group's price or a share nobody else is paying.
pub(crate) async fn is_group_plan(pool: &sqlx::SqlitePool, service_id: i64) -> Result<bool, sqlx::Error> {
    let found: Option<bool> =
        sqlx::query_scalar("SELECT group_size IS NOT NULL FROM service WHERE id = ?")
            .bind(service_id)
            .fetch_optional(pool)
            .await?;
    Ok(found.unwrap_or(false))
}

pub(crate) const GROUP_PLAN_REFUSAL: &str =
    "This is a group plan. Its members are registered, activated and renewed together from the Groups page.";

pub(crate) async fn validate_create_input(
    repo_ctx: &RepositoryContext,
    input: &CreateMemberInput,
    allow_group_plan: bool,
) -> Result<(), MemberError> {
    // Validate required fields
    if input.full_name.trim().is_empty() {
        return Err(MemberError::Validation("full_name is required".into()));
    }
    
    if input.phone_number.trim().is_empty() {
        return Err(MemberError::Validation("phone_number is required".into()));
    }
    
    if !validate_phone(&input.phone_number) {
        return Err(MemberError::Validation("phone number must start with 09 or 07 and be exactly 10 digits".into()));
    }
    
    // Phone numbers are deliberately not unique.
    //
    // A parent registers two children, a couple shares a line. Refusing the duplicate
    // only taught the desk to invent a fake number, which is worse: the gym then holds
    // no working contact for either person and the duplication is hidden. Members who
    // share a number can be linked to each other instead - see `member_relation`.
    
    // Validate email if provided
    if let Some(email) = &input.email {
        if !email.trim().is_empty() && !validate_email(email) {
            return Err(MemberError::Validation("invalid email format".into()));
        }
    }
    
    // Validate service exists and is active
    let service_exists = sqlx::query_scalar::<_, bool>(
        "SELECT EXISTS(SELECT 1 FROM service WHERE id = ? AND status = 'active')"
    )
    .bind(input.service_id)
    .fetch_one(&repo_ctx.pool)
    .await?;
    
    if !service_exists {
        return Err(MemberError::Validation("service not found or inactive".into()));
    }

    if !allow_group_plan && is_group_plan(&repo_ctx.pool, input.service_id).await? {
        return Err(MemberError::Validation(GROUP_PLAN_REFUSAL.into()));
    }
    
    // Validate status if provided
    if let Some(status) = &input.status {
        if !["pending", "active", "inactive", "frozen"].contains(&status.as_str()) {
            return Err(MemberError::Validation("invalid status".into()));
        }
    }

    // Validate registration_fee_amount if provided
    if let Some(fee) = input.registration_fee_amount {
        if fee < 0.0 {
            return Err(MemberError::Validation("registration_fee_amount must be non-negative".into()));
        }
    }

    if let Some(a) = input.trainer_add_on_amount {
        if a < 0.0 || !a.is_finite() {
            return Err(MemberError::Validation("trainer_add_on_amount must be a non-negative finite number".into()));
        }
    }
    
    Ok(())
}

async fn validate_update_input(
    repo_ctx: &RepositoryContext,
    id: i64,
    input: &UpdateMemberInput,
) -> Result<(), MemberError> {
    // Validate required fields
    if input.full_name.trim().is_empty() {
        return Err(MemberError::Validation("full_name is required".into()));
    }
    
    if input.phone_number.trim().is_empty() {
        return Err(MemberError::Validation("phone_number is required".into()));
    }
    
    if !validate_phone(&input.phone_number) {
        return Err(MemberError::Validation("phone number must start with 09 or 07 and be exactly 10 digits".into()));
    }
    
    // Phone numbers are deliberately not unique.
    //
    // A parent registers two children, a couple shares a line. Refusing the duplicate
    // only taught the desk to invent a fake number, which is worse: the gym then holds
    // no working contact for either person and the duplication is hidden. Members who
    // share a number can be linked to each other instead - see `member_relation`.
    
    // Validate email if provided
    if let Some(email) = &input.email {
        if !email.trim().is_empty() && !validate_email(email) {
            return Err(MemberError::Validation("invalid email format".into()));
        }
    }
    
    // Validate subscription_used_count if provided
    if let Some(used) = input.subscription_used_count {
        if used < 0 {
            return Err(MemberError::Validation("subscription_used_count must be >= 0".into()));
        }
    }

    // Validate service if provided
    if let Some(service_id) = input.service_id {
        let service_exists = sqlx::query_scalar::<_, bool>(
            "SELECT EXISTS(SELECT 1 FROM service WHERE id = ? AND status = 'active')"
        )
        .bind(service_id)
        .fetch_one(&repo_ctx.pool)
        .await?;
        
        if !service_exists {
            return Err(MemberError::Validation("service not found or inactive".into()));
        }

        // Keeping a group plan a member already has is fine; moving someone onto one
        // alone is not.
        let current: Option<i64> =
            sqlx::query_scalar("SELECT service_id FROM member WHERE id = ?")
                .bind(id)
                .fetch_optional(&repo_ctx.pool)
                .await?
                .flatten();
        if current != Some(service_id) && is_group_plan(&repo_ctx.pool, service_id).await? {
            return Err(MemberError::Validation(GROUP_PLAN_REFUSAL.into()));
        }
    }
    
    // status not accepted from this flow
    
    Ok(())
}

/// What the desk charged at registration, beyond the plan itself.
pub(crate) struct RegistrationCharges<'a> {
    pub payment_method_id: Option<i64>,
    /// The discount on the plan, as checked and priced by the server.
    pub discount: Option<&'a crate::service::discount::AppliedDiscount>,
    pub registration_fee: Option<f64>,
    pub trainer_amount: Option<f64>,
    pub includes_trainer: Option<bool>,
}

/// The payments a new member's registration books: the plan, the registration fee and
/// the trainer add-on. Amounts of nothing are left for `book_payments` to skip.
pub(crate) async fn registration_payments(
    repo_ctx: &RepositoryContext,
    member: &repo::MemberRecord,
    c: &RegistrationCharges<'_>,
) -> Result<Vec<CreateTransactionInput>, String> {
    let blank = |amount: f64, description: String, category_id: Option<i64>| CreateTransactionInput {
        transaction_type: "income".to_string(),
        amount,
        transaction_date: Utc::now(),
        description,
        member_id: Some(member.id),
        service_id: None,
        payment_method_id: c.payment_method_id,
        income_category_id: category_id,
        payment_status: Some("paid".to_string()),
        subscription_period_start: None,
        subscription_period_end: None,
        expense_category_id: None,
        vendor: None,
        receipt_url: None,
        notes: None,
        reference_transaction_id: None,
        original_amount: None,
        discount_amount: None,
        discount_id: None,
        discount_code: None,
        additional_service_id: None,
        usage_service_id: None,
    };
    let category = |name: &'static str| async move {
        financial_repo::get_income_category_by_name(&repo_ctx.pool, name)
            .await
            .ok()
            .flatten()
            .map(|c| c.id)
    };

    let mut out = Vec::new();
    if let Some(service_id) = member.service_id {
        let service = service_repo::get_service_by_id(&repo_ctx.pool, service_id)
            .await
            .map_err(|_| "The plan could not be found, so its payment could not be recorded. Nothing was changed.".to_string())?;
        let code = c.discount.map(|d| d.code.as_str());
        let discount_amt = c.discount.map_or(0.0, |d| d.amount.clamp(0.0, service.price.max(0.0)));
        let mut p = blank(
            (service.price - discount_amt).max(0.0),
            match code {
                Some(code) => format!("Subscription payment for {} (Discount: {})", service.name, code),
                None => format!("Subscription payment for {}", service.name),
            },
            category("Subscription").await,
        );
        p.service_id = Some(service_id);
        p.subscription_period_start = Some(member.subscription_start_date);
        p.subscription_period_end = Some(member.subscription_end_date);
        if let Some(code) = code {
            p.notes = Some(format!(
                "Discount applied: {} (-{:.2} ETB), Original: {:.2} ETB",
                code, discount_amt, service.price
            ));
            p.original_amount = Some(service.price);
            p.discount_amount = Some(discount_amt);
            p.discount_code = Some(code.to_string());
            p.discount_id = c.discount.map(|d| d.id);
        }
        out.push(p);
    }

    let fee = c.registration_fee.unwrap_or(0.0);
    if fee > 0.0 {
        out.push(blank(fee, "Registration fee".to_string(), category("Registration fee").await));
    }

    let trainer = c.trainer_amount.unwrap_or(0.0);
    if trainer > 0.0 {
        let mut p = blank(trainer, "Trainer add-on".to_string(), category("Trainer add-on").await);
        if c.includes_trainer == Some(true) {
            p.notes = Some("Subscription period includes trainer".to_string());
        }
        out.push(p);
    }
    Ok(out)
}

/// Links the plan's payment, among those just booked, to the period it paid for.
pub(crate) async fn link_period_payment(
    repo_ctx: &RepositoryContext,
    member_id: i64,
    booked: &[crate::service::financial::TransactionDto],
) {
    if let Some(t) = booked.iter().find(|t| t.service_id.is_some()) {
        crate::repository::plan_history::attach_payment(&repo_ctx.pool, member_id, t.id).await;
    }
}

pub async fn create_member(
    repo_ctx: &RepositoryContext,
    app: Option<&AppHandle>,
    input: CreateMemberInput,
) -> Result<MemberDto, MemberError> {
    validate_create_input(repo_ctx, &input, false).await?;
    create_member_validated(repo_ctx, app, input).await
}

/// Registers someone who is joining a group. Only the group flow calls this, since it
/// is the one place a group plan may be given out; that flow validates every person
/// before creating any of them.
pub(crate) async fn create_member_for_group(
    repo_ctx: &RepositoryContext,
    input: CreateMemberInput,
) -> Result<MemberDto, MemberError> {
    validate_create_input(repo_ctx, &input, true).await?;
    create_member_validated(repo_ctx, None, input).await
}

async fn create_member_validated(
    repo_ctx: &RepositoryContext,
    app: Option<&AppHandle>,
    input: CreateMemberInput,
) -> Result<MemberDto, MemberError> {
    
    let status = input.status.unwrap_or_else(|| "pending".to_string());
    let record_payment = input.record_payment.unwrap_or(status == "active");

    // The discount is checked and priced before anything is written, so a code that
    // cannot be used on this plan refuses the registration with the reason.
    let discount = if record_payment && input.discount_code.as_deref().is_some_and(|c| !c.trim().is_empty()) {
        let price = service_repo::get_service_by_id(&repo_ctx.pool, input.service_id)
            .await
            .map_err(|_| MemberError::Validation("The plan could not be found".into()))?
            .price;
        crate::service::discount::apply(
            repo_ctx,
            input.discount_code.as_deref(),
            Some(("membership", input.service_id)),
            price,
        )
        .await
        .map_err(MemberError::Validation)?
    } else {
        None
    };

    let member = match repo::insert_member(
        &repo_ctx.pool,
        &input.full_name.trim(),
        &input.phone_number.trim(),
        input.email.as_deref().map(|e| e.trim()).filter(|e| !e.is_empty()),
        input.profile_image_url.as_deref(),
        input.fingerprint_template.as_deref(),
        input.service_id,
        &status,
        input.subscription_start_date,
        input.goals.as_deref().map(|s| s.trim()).filter(|s| !s.is_empty()),
        input.blood_type.as_deref().map(|s| s.trim()).filter(|s| !s.is_empty()),
        input.age,
        input.height.as_deref().map(|s| s.trim()).filter(|s| !s.is_empty()),
        input.telegram_username.as_deref().map(|s| s.trim()).filter(|s| !s.is_empty()),
        input.remark.as_deref().map(|s| s.trim()).filter(|s| !s.is_empty()),
        input.objective.as_deref().map(|s| s.trim()).filter(|s| !s.is_empty()),
    )
    .await
    {
        Ok(m) => m,
        Err(e) => {
            crate::service::discount::release_use(repo_ctx, discount.as_ref()).await;
            return Err(e.into());
        }
    };

    // Book the income when the member starts active, or when the desk says they have
    // paid even though they are only pending. The payments come before anything else
    // is announced: if they cannot be recorded the registration is undone, so no one
    // walks away with a membership the books know nothing about.
    if record_payment {
        let charges = RegistrationCharges {
            payment_method_id: input.payment_method_id,
            discount: discount.as_ref(),
            registration_fee: input.registration_fee_amount,
            trainer_amount: input.trainer_add_on_amount,
            includes_trainer: input.includes_trainer,
        };
        let booked = match registration_payments(repo_ctx, &member, &charges).await {
            Ok(payments) => crate::service::financial::book_payments(repo_ctx, payments)
                .await
                .map_err(|e| crate::service::financial::payment_failed_message(&e)),
            Err(msg) => Err(msg),
        };
        match booked {
            Ok(txs) => link_period_payment(repo_ctx, member.id, &txs).await,
            Err(msg) => {
                crate::service::discount::release_use(repo_ctx, discount.as_ref()).await;
                let _ = repo::delete_member(&repo_ctx.pool, member.id).await;
                return Err(MemberError::Validation(msg));
            }
        }
    }

    // If fingerprint was provided, notify sidecar to add this single template
    if let Some(template) = &member.fingerprint_template {
        crate::service::FingerprintManagerHandle::add_single_template(
            member.id,
            template,
        );
    }
    
    // Check if member status should be updated after creation
    let _ = crate::service::status::check_single_member_status(repo_ctx, app, member.id).await;
    
    // Re-fetch member to get potentially updated status
    let updated_member = repo::get_member_by_id(&repo_ctx.pool, member.id).await
        .map_err(|_| MemberError::Database)?;
    
    // Mark for sync
    let _ = crate::service::sync::mark_for_sync(&repo_ctx.pool, "member", updated_member.id).await;
    crate::service::device_sync::queue_subject_sync_quiet(repo_ctx, "member", updated_member.id).await;
    
    Ok(MemberDto {
        id: updated_member.id,
        full_name: updated_member.full_name,
        phone_number: updated_member.phone_number,
        email: updated_member.email,
        first_registered_at: updated_member.first_registered_at,
        membership_tier: updated_member.membership_tier,
        profile_image_url: updated_member.profile_image_url,
        fingerprint_template: updated_member.fingerprint_template,
        subscription_start_date: updated_member.subscription_start_date,
        subscription_end_date: updated_member.subscription_end_date,
        subscription_used_count: updated_member.subscription_used_count,
        subscription_status: updated_member.subscription_status,
        frozen: updated_member.frozen,
        frozen_start_date: updated_member.frozen_start_date,
        frozen_until_date: updated_member.frozen_until_date,
        frozen_reason: updated_member.frozen_reason,
        freeze_duration_requested: updated_member.freeze_duration_requested,
        status: updated_member.status,
        service_id: updated_member.service_id,
        goals: updated_member.goals,
        blood_type: updated_member.blood_type,
        age: updated_member.age,
        height: updated_member.height.clone(),
        telegram_username: updated_member.telegram_username.clone(),
        remark: updated_member.remark.clone(),
        objective: updated_member.objective.clone(),
        created_at: updated_member.created_at,
        updated_at: updated_member.updated_at,
    })
}

pub async fn get_member_by_id(
    repo_ctx: &RepositoryContext,
    id: i64,
) -> Result<MemberDto, MemberError> {
    let member = repo::get_member_by_id(&repo_ctx.pool, id).await?;
    
    Ok(MemberDto {
        id: member.id,
        full_name: member.full_name,
        phone_number: member.phone_number,
        email: member.email,
        first_registered_at: member.first_registered_at,
        membership_tier: member.membership_tier,
        profile_image_url: member.profile_image_url,
        fingerprint_template: member.fingerprint_template,
        subscription_start_date: member.subscription_start_date,
        subscription_end_date: member.subscription_end_date,
        subscription_used_count: member.subscription_used_count,
        subscription_status: member.subscription_status,
        frozen: member.frozen,
        frozen_start_date: member.frozen_start_date,
        frozen_until_date: member.frozen_until_date,
        frozen_reason: member.frozen_reason,
        freeze_duration_requested: member.freeze_duration_requested,
        status: member.status,
        service_id: member.service_id,
        goals: member.goals,
        blood_type: member.blood_type,
        age: member.age,
        height: member.height.clone(),
        telegram_username: member.telegram_username.clone(),
        remark: member.remark.clone(),
        objective: member.objective.clone(),
        created_at: member.created_at,
        updated_at: member.updated_at,
    })
}

pub async fn list_members(
    repo_ctx: &RepositoryContext,
    params: MemberListParams,
) -> Result<PaginatedMemberListDto, MemberError> {
    let page = params.offset.unwrap_or(0) / params.limit.unwrap_or(10);
    let limit = params.limit.unwrap_or(10);
    
    let filter = params.filter.clone().unwrap_or_default();

    // Get total count with same filters
    let total = repo::count_members_filtered(
        &repo_ctx.pool,
        params.search.as_deref(),
        params.service_filter,
        params.status_filter.as_deref(),
        &filter,
    )
    .await?;

    let members = repo::list_members(
        &repo_ctx.pool,
        params.search.as_deref(),
        params.service_filter,
        params.status_filter.as_deref(),
        &filter,
        params.sort_by.as_deref(),
        params.sort_order.as_deref(),
        params.limit,
        params.offset,
    )
    .await?;
    
    let data = members
        .into_iter()
        .map(|member| MemberSummaryDto {
            id: member.id,
            full_name: member.full_name,
            phone_number: member.phone_number,
            subscription_start_date: member.subscription_start_date,
            service_name: member.service_name,
            status: member.status,
            due: member.days_left,
            has_fingerprint: member.has_fingerprint,
            fingerprint_corrupted: member.fingerprint_corrupted,
        })
        .collect();
    
    Ok(PaginatedMemberListDto {
        data,
        total,
        page,
        limit,
    })
}

pub async fn get_member_counts(repo_ctx: &RepositoryContext) -> Result<MemberCountsDto, MemberError> {
    let c = repo::get_member_counts(&repo_ctx.pool).await?;
    Ok(MemberCountsDto { total: c.total, active: c.active, inactive: c.inactive, frozen: c.frozen, pending: c.pending })
}

pub async fn update_member(
    repo_ctx: &RepositoryContext,
    app: Option<&AppHandle>,
    id: i64,
    input: UpdateMemberInput,
) -> Result<MemberDto, MemberError> {
    
    validate_update_input(repo_ctx, id, &input).await?;
    
    // Get the member before update to detect status changes
    let member_before = repo::get_member_by_id(&repo_ctx.pool, id).await
        .map_err(|_| MemberError::Database)?;
    // Taken whole so the edit can be put back if it reactivates the member and their
    // payment then cannot be recorded.
    let snapshot = repo::snapshot_member(&repo_ctx.pool, id).await?;
    
    
    // Handle fingerprint template clearing: empty array [] means "clear to null"
    let fingerprint_to_set = match &input.fingerprint_template {
        Some(template) if template.is_empty() => {
            Some(&[] as &[u8]) // Empty slice signals "clear to null"
        },
        Some(template) => {
            Some(template.as_slice())
        },
        None => {
            None
        }
    };
    
    let member = repo::update_member(
        &repo_ctx.pool,
        id,
        &input.full_name.trim(),
        &input.phone_number.trim(),
        input.email.as_deref().map(|e| e.trim()).filter(|e| !e.is_empty()),
        input.profile_image_url.as_deref(),
        fingerprint_to_set,
        input.service_id,
        input.subscription_start_date,
        input.subscription_used_count,
        input.goals.as_deref().map(|s| s.trim()).filter(|s| !s.is_empty()),
        input.blood_type.as_deref().map(|s| s.trim()).filter(|s| !s.is_empty()),
        input.age,
        input.height.as_deref().map(|s| s.trim()).filter(|s| !s.is_empty()),
        input.telegram_username.as_deref().map(|s| s.trim()).filter(|s| !s.is_empty()),
        input.remark.as_deref().map(|s| s.trim()).filter(|s| !s.is_empty()),
        input.objective.as_deref().map(|s| s.trim()).filter(|s| !s.is_empty()),
    )
    .await?;
    
    
    // Sync fingerprint sidecar with the database change
    match (&member_before.fingerprint_template, &member.fingerprint_template) {
        // Fingerprint was removed → delete from sidecar as well
        (Some(_), None) => {
            crate::service::FingerprintManagerHandle::delete_single_template(member.id);
        }
        // Fingerprint was added or updated → update/add in sidecar
        (_, Some(template)) => {
            crate::service::FingerprintManagerHandle::update_single_template(
                member.id,
                template,
            );
        }
        (None, None) => { /* no-op */ }
    }
    
    // If editing a frozen member and freeze fields provided, persist them via repository to keep service layer free of SQL
    if member.status == "frozen" {
        if input.frozen_start_date.is_some() || input.freeze_duration_requested.is_some() || input.frozen_reason.is_some() {
            use crate::repository::member as member_repo;
            member_repo::update_member_freeze_fields(
                &repo_ctx.pool,
                id,
                input.frozen_start_date,
                input.freeze_duration_requested,
                input.frozen_reason.as_deref(),
            ).await.map_err(|_| MemberError::Database)?;
        }
    }
    
    // Run status engine for any extra transitions (e.g., frozen expiry)
    let status_changed_by_engine = crate::service::status::check_single_member_status(repo_ctx, app, id).await;
    
    // Re-fetch member to get the final post-edit status
    let updated_member = repo::get_member_by_id(&repo_ctx.pool, id).await
        .map_err(|_| MemberError::Database)?;
    
    // Determine if this edit (directly or via engine) caused activation
    let direct_status_changed = updated_member.status != member_before.status;
    let engine_changed = matches!(status_changed_by_engine, Ok(true));
    // Only treat inactive -> active as an activation that should wire a payment
    let became_active = member_before.status == "inactive" && updated_member.status == "active";
    
    // If member became active, ensure there's an income transaction wired for this subscription
    if became_active {
        if let Some(service_id) = updated_member.service_id {
            // Check existing payment status for this subscription period
            let needs_payment = match financial_repo::get_payment_status_for_member(
                &repo_ctx.pool,
                updated_member.id,
                updated_member.subscription_start_date,
                updated_member.subscription_end_date,
            ).await {
                Ok((expected, paid, _status)) => paid < expected,
                Err(_) => true, // On error, be safe and attempt to create a transaction
            };
            
            if needs_payment {
                if let Ok(service) = service_repo::get_service_by_id(&repo_ctx.pool, service_id).await {
                    let category_id = financial_repo::get_income_category_by_name(
                        &repo_ctx.pool,
                        "Subscription"
                    ).await.ok().flatten().map(|c| c.id);
                    
                    let payment_input = CreateTransactionInput {
                        transaction_type: "income".to_string(),
                        amount: service.price,
                        transaction_date: Utc::now(),
                        description: format!("Automatic activation payment for {}", service.name),
                        member_id: Some(updated_member.id),
                        service_id: Some(service_id),
                        payment_method_id: input.payment_method_id,
                        income_category_id: category_id,
                        payment_status: Some("paid".to_string()),
                        subscription_period_start: Some(updated_member.subscription_start_date),
                        subscription_period_end: Some(updated_member.subscription_end_date),
                        expense_category_id: None,
                        vendor: None,
                        receipt_url: None,
                        notes: None,
                        reference_transaction_id: None,
                        original_amount: None,
                        discount_amount: None,
                        discount_id: None,
                        discount_code: None,
                        additional_service_id: None,
                        usage_service_id: None,
                    };
                    match crate::service::financial::book_payments(repo_ctx, vec![payment_input]).await {
                        Ok(txs) => link_period_payment(repo_ctx, updated_member.id, &txs).await,
                        Err(e) => {
                            repo::restore_member(&repo_ctx.pool, &snapshot).await?;
                            // The sidecar was told about the edited fingerprint above.
                            match &member_before.fingerprint_template {
                                Some(t) => crate::service::FingerprintManagerHandle::update_single_template(id, t),
                                None => crate::service::FingerprintManagerHandle::delete_single_template(id),
                            }
                            return Err(MemberError::Validation(
                                crate::service::financial::payment_failed_message(&e),
                            ));
                        }
                    }
                }
            }
        }
    }
    
    // Detect status changes directly from the edit OR via status engine
    if direct_status_changed || engine_changed {
        // Sync template with sidecar when status changes
        if let Some(template) = &updated_member.fingerprint_template {
            crate::service::FingerprintManagerHandle::update_single_template(
                updated_member.id,
                template,
            );
        }
        
        if let Some(app) = app {
            let old_status = member_before.status;
            let new_status = updated_member.status.clone();
            
            // Only show popup for specific status transitions as requested
            let should_show_popup = match (old_status.as_str(), new_status.as_str()) {
                ("active", "inactive") => true,  // Active member became inactive
                ("inactive", "active") => true,  // Inactive member became active  
                ("frozen", "active") => true,    // Frozen member became active
                _ => false
            };
            
            if should_show_popup {
                let title = format!("Member Status Changed");
                let message = format!(
                    "Member '{}' status changed from {} to {} due to routine validation. Please check the member's status and update it if necessary.",
                    updated_member.full_name,
                    old_status,
                    new_status
                );
                
                // Emit popup event
                let _ = app.emit("member:status_popup", serde_json::json!({
                    "title": title,
                    "message": message,
                    "member_id": updated_member.id,
                    "member_name": updated_member.full_name,
                    "old_status": old_status,
                    "new_status": new_status
                }));
            }
        }
    }
    
    // Mark for sync
    let _ = crate::service::sync::mark_for_sync(&repo_ctx.pool, "member", updated_member.id).await;
    crate::service::device_sync::queue_subject_sync_quiet(repo_ctx, "member", updated_member.id).await;
    
    Ok(MemberDto {
        id: updated_member.id,
        full_name: updated_member.full_name,
        phone_number: updated_member.phone_number,
        email: updated_member.email,
        first_registered_at: updated_member.first_registered_at,
        membership_tier: updated_member.membership_tier,
        profile_image_url: updated_member.profile_image_url,
        fingerprint_template: updated_member.fingerprint_template,
        subscription_start_date: updated_member.subscription_start_date,
        subscription_end_date: updated_member.subscription_end_date,
        subscription_used_count: updated_member.subscription_used_count,
        subscription_status: updated_member.subscription_status,
        frozen: updated_member.frozen,
        frozen_start_date: updated_member.frozen_start_date,
        frozen_until_date: updated_member.frozen_until_date,
        frozen_reason: updated_member.frozen_reason,
        freeze_duration_requested: updated_member.freeze_duration_requested,
        status: updated_member.status,
        service_id: updated_member.service_id,
        goals: updated_member.goals,
        blood_type: updated_member.blood_type,
        age: updated_member.age,
        height: updated_member.height.clone(),
        telegram_username: updated_member.telegram_username.clone(),
        remark: updated_member.remark.clone(),
        objective: updated_member.objective.clone(),
        created_at: updated_member.created_at,
        updated_at: updated_member.updated_at,
    })
}

pub async fn delete_member(
    repo_ctx: &RepositoryContext,
    id: i64,
) -> Result<u64, MemberError> {
    // Remove template from sidecar before deleting from database
    crate::service::FingerprintManagerHandle::delete_single_template(id);

    // Revoke on the terminal too. Deleting the row here without this would leave the
    // member's enrolled face still able to open the door, with no record of them left
    // in the app to explain who walked in.
    if let Err(e) =
        crate::service::device_sync::queue_subject_removal(repo_ctx, "member", id).await
    {
        log::warn!("Could not queue device removal for member {}: {}", id, e);
    }

    let affected = repo::delete_member(&repo_ctx.pool, id).await?;
    if affected == 0 {
        return Err(MemberError::NotFound);
    }
    Ok(affected)
}

#[cfg(test)]
mod payment_gate_tests {
    /// The rule that decides whether registering someone books income.
    ///
    /// Mirrors `create_member`: an explicit choice wins, and absent it the old
    /// behaviour holds — money is booked exactly when the member starts active.
    fn should_record(record_payment: Option<bool>, status: &str) -> bool {
        record_payment.unwrap_or(status == "active")
    }

    #[test]
    fn an_absent_choice_keeps_the_old_behaviour() {
        assert!(should_record(None, "active"), "activating still books the income");
        assert!(
            !should_record(None, "pending"),
            "a pending member must not be charged just for existing"
        );
    }

    #[test]
    fn a_pending_member_can_be_recorded_as_paid() {
        // Someone can pay on the day they sign up and start later. Without this the
        // money landed on the activation date, often in the wrong month.
        assert!(should_record(Some(true), "pending"));
    }

    #[test]
    fn an_explicit_choice_overrides_the_status() {
        // Registration is where "paid on signup day" is recorded; activation decides
        // separately, and refuses to charge a second time. See
        // `status::activation_payment_tests`.
        assert!(!should_record(Some(false), "active"));
    }
}
