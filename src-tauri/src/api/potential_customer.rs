use tauri::State;

use crate::service::potential_customer::{
    self as svc_pc,
    PotentialCustomerError,
    PotentialCustomerListParams,
    ConvertToMemberInput,
};
use crate::service::ServiceContext;
use super::error::ApiError;

impl From<PotentialCustomerError> for ApiError {
    fn from(e: PotentialCustomerError) -> Self {
        match e {
            PotentialCustomerError::Validation(msg) => ApiError::Validation(msg),
            PotentialCustomerError::NotFound => ApiError::NotFound,
            PotentialCustomerError::Database => ApiError::Database("Database error".to_string()),
            PotentialCustomerError::Network(msg) => ApiError::Database(format!("Network error: {}", msg)),
            PotentialCustomerError::SyncDisabled => ApiError::Validation("Sync is disabled".to_string()),
        }
    }
}

#[tauri::command]
pub async fn api_potential_customer_fetch(
    svc: State<'_, ServiceContext>,
) -> Result<usize, ApiError> {
    let customers = svc_pc::fetch_from_cloud(&svc.repo).await.map_err(ApiError::from)?;
    let count = svc_pc::store_potential_customers(&svc.repo.pool, customers).await.map_err(ApiError::from)?;
    Ok(count)
}

#[tauri::command]
pub async fn api_potential_customer_list(
    svc: State<'_, ServiceContext>,
    params: PotentialCustomerListParams,
) -> Result<Vec<svc_pc::PotentialCustomerDto>, ApiError> {
    svc_pc::list_potential_customers(&svc.repo, params).await.map_err(ApiError::from)
}

#[tauri::command]
pub async fn api_potential_customer_delete(
    svc: State<'_, ServiceContext>,
    id: i64,
) -> Result<(), ApiError> {
    crate::api::error::require_perm(&svc, "prospects.delete")?;
    svc_pc::delete_potential_customer(&svc.repo, id).await.map_err(ApiError::from)
}

#[tauri::command]
pub async fn api_potential_customer_convert(
    svc: State<'_, ServiceContext>,
    input: ConvertToMemberInput,
) -> Result<crate::service::member::MemberDto, ApiError> {
    let member_record = svc_pc::convert_to_member(&svc.repo, input).await.map_err(ApiError::from)?;
    
    // Convert to DTO
    let member = crate::repository::member::get_member_by_id(&svc.repo.pool, member_record.id).await
        .map_err(|_| ApiError::Database("Failed to fetch created member".to_string()))?;
    
    Ok(crate::service::member::MemberDto {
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
        heard_from: member.heard_from.clone(),
        created_at: member.created_at,
        updated_at: member.updated_at,
    })
}


/// Adds a lead from the desk, alongside the ones fetched from the website.
#[tauri::command]
pub async fn api_potential_customer_create(
    svc: State<'_, ServiceContext>,
    input: svc_pc::LocalLeadInput,
) -> Result<svc_pc::PotentialCustomerDto, ApiError> {
    svc_pc::create_local(&svc.repo, input).await.map_err(ApiError::from)
}

#[tauri::command]
pub async fn api_potential_customer_update(
    svc: State<'_, ServiceContext>,
    id: i64,
    input: svc_pc::LocalLeadInput,
) -> Result<svc_pc::PotentialCustomerDto, ApiError> {
    svc_pc::update_lead(&svc.repo, id, input).await.map_err(ApiError::from)
}

/// "pending" (still interested) or "ignored" (not interested).
#[tauri::command]
pub async fn api_potential_customer_set_status(
    svc: State<'_, ServiceContext>,
    id: i64,
    status: String,
) -> Result<svc_pc::PotentialCustomerDto, ApiError> {
    svc_pc::set_status(&svc.repo, id, &status).await.map_err(ApiError::from)
}

#[tauri::command]
pub async fn api_potential_customer_counts(
    svc: State<'_, ServiceContext>,
    filter: Option<crate::repository::potential_customer::LeadFilter>,
) -> Result<svc_pc::LeadCounts, ApiError> {
    svc_pc::counts(&svc.repo, &filter.unwrap_or_default()).await.map_err(ApiError::from)
}
