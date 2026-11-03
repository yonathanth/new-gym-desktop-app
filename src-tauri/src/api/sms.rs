use serde::Deserialize;
use tauri::State;
use crate::service::ServiceContext;
use crate::service::audit;
use crate::service::sms_outreach;
use crate::service::sms::{
    sms_balance, sms_config_get, sms_config_update, sms_history, sms_renewal_candidates,
    sms_send_bulk, sms_send_personalized, sms_send_renewal_to_members, sms_send_single,
    sms_send_registration_welcome, sms_send_renewal_thank_you, sms_send_measurement_progress,
    PersonalizedRecipient, RenewalCandidateDto, SmsConfigDto, SmsError, SmsHistoryItem,
};
use crate::repository::sms::SmsMessageRecord;
use crate::api::error::ApiError;

impl From<SmsError> for ApiError {
    fn from(e: SmsError) -> Self {
        match e {
            SmsError::Config(m) => ApiError::Validation(m),
            SmsError::Api(m) => ApiError::Network(m),
            SmsError::Database(m) => ApiError::Database(m),
        }
    }
}

#[tauri::command]
pub async fn api_sms_config_get(svc: State<'_, ServiceContext>) -> Result<SmsConfigDto, ApiError> {
    sms_config_get(&svc.repo).await.map_err(ApiError::from)
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct SmsConfigUpdatePayload {
    token: Option<String>,
    sender_name: Option<String>,
    identifier_id: Option<String>,
    auto_send_enabled: bool,
    reminder_days: Vec<i64>,
    renewal_template: Option<String>,
    registration_template: Option<String>,
    renewal_thank_you_template: Option<String>,
    measurement_progress_template: Option<String>,
}

#[tauri::command]
pub async fn api_sms_config_update(
    svc: State<'_, ServiceContext>,
    payload: SmsConfigUpdatePayload,
) -> Result<(), ApiError> {
    crate::api::error::require_perm(&svc, "settings.manage")?;
    let SmsConfigUpdatePayload {
        token,
        sender_name,
        identifier_id,
        auto_send_enabled,
        reminder_days,
        renewal_template,
        registration_template,
        renewal_thank_you_template,
        measurement_progress_template,
    } = payload;
    log::debug!(
        "[SMS] config update: sender_name={:?}, identifier_id={:?}, auto_send_enabled={}, reminder_days={:?}, has_token={}",
        sender_name.as_deref(),
        identifier_id.as_deref(),
        auto_send_enabled,
        reminder_days,
        token.as_ref().map(|t| !t.is_empty()).unwrap_or(false)
    );
    sms_config_update(
        &svc.repo,
        token,
        sender_name,
        identifier_id,
        auto_send_enabled,
        reminder_days,
        renewal_template,
        registration_template,
        renewal_thank_you_template,
        measurement_progress_template,
    )
    .await
    .map_err(|e| {
        log::error!("[SMS] config update failed: {:?}", e);
        ApiError::from(e)
    })
}

#[tauri::command]
pub async fn api_sms_send_single(
    svc: State<'_, ServiceContext>,
    phone: String,
    message: String,
    member_id: Option<i64>,
) -> Result<SmsMessageRecord, ApiError> {
    crate::api::error::require_perm(&svc, "sms.send")?;
    let sent = sms_send_single(&svc.repo, phone.clone(), message, member_id)
        .await
        .map_err(ApiError::from)?;
    // The message body is not copied here: it can carry personal detail, and who sent
    // one to whom is what an audit needs.
    audit::log(
        &svc,
        audit::AREA_SMS,
        "send",
        "sms_message",
        sent.id,
        format!("Sent SMS to {}", phone),
    )
    .await;
    Ok(sent)
}

#[tauri::command]
pub async fn api_sms_send_bulk(
    svc: State<'_, ServiceContext>,
    phones: Vec<String>,
    message: String,
    campaign: Option<String>,
) -> Result<(Option<String>, usize), ApiError> {
    crate::api::error::require_perm(&svc, "sms.bulk")?;
    sms_send_bulk(&svc.repo, phones, message, campaign)
        .await
        .map_err(ApiError::from)
}

#[tauri::command]
pub async fn api_sms_send_personalized(
    svc: State<'_, ServiceContext>,
    recipients: Vec<PersonalizedRecipient>,
    campaign: Option<String>,
) -> Result<(Option<String>, usize), ApiError> {
    crate::api::error::require_perm(&svc, "sms.bulk")?;
    sms_send_personalized(&svc.repo, recipients, campaign)
        .await
        .map_err(ApiError::from)
}

#[tauri::command]
pub async fn api_sms_balance(svc: State<'_, ServiceContext>) -> Result<(String, u64), ApiError> {
    sms_balance(&svc.repo).await.map_err(ApiError::from)
}

#[tauri::command]
pub async fn api_sms_history(
    svc: State<'_, ServiceContext>,
    days: Option<i64>,
    limit: Option<i64>,
    offset: Option<i64>,
) -> Result<(Vec<SmsHistoryItem>, i64), ApiError> {
    crate::api::error::require_perm(&svc, "sms.history.view")?;
    let limit = limit.unwrap_or(100).clamp(1, 500);
    let offset = offset.unwrap_or(0).max(0);
    sms_history(&svc.repo, days, limit, offset)
        .await
        .map_err(ApiError::from)
}

#[tauri::command]
pub async fn api_sms_renewal_candidates(
    svc: State<'_, ServiceContext>,
    reminder_days: Option<Vec<i64>>,
) -> Result<Vec<RenewalCandidateDto>, ApiError> {
    crate::api::error::require_perm(&svc, "sms.bulk")?;
    sms_renewal_candidates(&svc.repo, reminder_days)
        .await
        .map_err(ApiError::from)
}

#[tauri::command]
pub async fn api_sms_send_renewal_to_members(
    svc: State<'_, ServiceContext>,
    member_ids: Vec<i64>,
) -> Result<(usize, usize), ApiError> {
    crate::api::error::require_perm(&svc, "sms.bulk")?;
    sms_send_renewal_to_members(&svc.repo, member_ids)
        .await
        .map_err(ApiError::from)
}

#[tauri::command]
pub async fn api_sms_send_registration_welcome(
    svc: State<'_, ServiceContext>,
    member_id: i64,
) -> Result<SmsMessageRecord, ApiError> {
    sms_send_registration_welcome(&svc.repo, member_id)
        .await
        .map_err(|e| {
            log::error!("[SMS] Registration welcome failed for member_id={}: {:?}", member_id, e);
            ApiError::from(e)
        })
}

#[tauri::command]
pub async fn api_sms_send_renewal_thank_you(
    svc: State<'_, ServiceContext>,
    member_id: i64,
) -> Result<SmsMessageRecord, ApiError> {
    sms_send_renewal_thank_you(&svc.repo, member_id)
        .await
        .map_err(|e| {
            log::error!("[SMS] Renewal thank-you failed for member_id={}: {:?}", member_id, e);
            ApiError::from(e)
        })
}

#[tauri::command]
pub async fn api_sms_send_measurement_progress(
    svc: State<'_, ServiceContext>,
    member_id: i64,
) -> Result<SmsMessageRecord, ApiError> {
    sms_send_measurement_progress(&svc.repo, member_id)
        .await
        .map_err(|e| {
            log::error!("[SMS] Measurement progress failed for member_id={}: {:?}", member_id, e);
            ApiError::from(e)
        })
}

#[tauri::command]
pub async fn api_sms_outreach_config_get(
    svc: State<'_, ServiceContext>,
) -> Result<sms_outreach::OutreachConfig, ApiError> {
    sms_outreach::get_config(&svc.repo.pool).await.map_err(ApiError::from)
}

#[tauri::command]
pub async fn api_sms_outreach_config_update(
    svc: State<'_, ServiceContext>,
    input: sms_outreach::OutreachConfigInput,
) -> Result<(), ApiError> {
    crate::api::error::require_perm(&svc, "settings.manage")?;
    let summary = format!(
        "SMS to absent members {} (days {:?}); to inactive members {} ({}, {})",
        if input.absence_enabled { "on" } else { "off" },
        input.absence_days,
        if input.inactive_enabled { "on" } else { "off" },
        input.inactive_frequency,
        match (input.inactive_min_days, input.inactive_max_days) {
            (None, None) => "all".to_string(),
            (Some(min), None) => format!("inactive {}+ days", min),
            (min, Some(max)) => format!("inactive {}-{} days", min.unwrap_or(0), max),
        },
    );
    sms_outreach::update_config(&svc.repo.pool, input)
        .await
        .map_err(ApiError::from)?;
    audit::record(
        &svc,
        audit::Entry {
            area: audit::AREA_SMS,
            action: "update",
            entity_type: Some("system_settings"),
            entity_id: None,
            summary,
            detail: None,
        },
    )
    .await;
    Ok(())
}

/// Who would be texted: absent members for the given day counts, or inactive members
/// for at least `min_days` (all when omitted).
#[tauri::command]
pub async fn api_sms_outreach_candidates(
    svc: State<'_, ServiceContext>,
    kind: String,
    days: Option<Vec<i64>>,
    min_days: Option<i64>,
    max_days: Option<i64>,
) -> Result<Vec<sms_outreach::OutreachCandidate>, ApiError> {
    crate::api::error::require_perm(&svc, "sms.bulk")?;
    let list = match kind.as_str() {
        sms_outreach::KIND_ABSENT => {
            sms_outreach::absent_candidates(&svc.repo.pool, &days.unwrap_or_default()).await
        }
        sms_outreach::KIND_INACTIVE => {
            sms_outreach::inactive_candidates(&svc.repo.pool, min_days, max_days).await
        }
        _ => return Err(ApiError::Validation(format!("Unknown kind: {}", kind))),
    };
    list.map_err(ApiError::from)
}

/// Sends now to the chosen members of a list. Members no longer on it are skipped, so
/// a stale screen cannot text someone who has since come back.
#[tauri::command]
pub async fn api_sms_outreach_send(
    svc: State<'_, ServiceContext>,
    kind: String,
    member_ids: Vec<i64>,
    days: Option<Vec<i64>>,
    min_days: Option<i64>,
    max_days: Option<i64>,
    template: Option<String>,
) -> Result<(usize, usize), ApiError> {
    crate::api::error::require_perm(&svc, "sms.bulk")?;
    let list = api_sms_outreach_candidates(svc.clone(), kind.clone(), days, min_days, max_days).await?;
    let chosen: Vec<_> = list.into_iter().filter(|c| member_ids.contains(&c.id)).collect();
    let (sent, failed) =
        sms_outreach::send_to(&svc.repo, &kind, template.as_deref(), &chosen).await;
    audit::record(
        &svc,
        audit::Entry {
            area: audit::AREA_SMS,
            action: "send",
            entity_type: None,
            entity_id: None,
            summary: format!(
                "Sent SMS to {} {} member(s) ({} failed)",
                sent,
                if kind == sms_outreach::KIND_ABSENT { "absent" } else { "inactive" },
                failed
            ),
            detail: None,
        },
    )
    .await;
    Ok((sent, failed))
}
