use crate::repository::member::MemberRenewalRecord;
use crate::repository::sms::{get_sms_config, insert_sms_message, list_sms_messages, update_sms_config, update_sms_token, SmsMessageRecord};
use crate::repository::RepositoryContext;
use chrono::{Local, TimeZone, Utc};
use serde::{Deserialize, Serialize};

const AFRO_BASE_URL: &str = "https://api.afromessage.com/api";

#[derive(Debug, Clone, Serialize)]
pub struct SmsConfigDto {
    pub reminder_days: Vec<i64>,
    pub sender_name: Option<String>,
    pub identifier_id: Option<String>,
    pub auto_send_enabled: bool,
    /// True if token is set (value never returned to frontend).
    pub has_token: bool,
    /// Renewal reminder template. Placeholders: {name}, {expiry_date}, {days_left}, {service}.
    pub renewal_template: Option<String>,
    /// Registration welcome template. Placeholder: {name}.
    pub registration_template: Option<String>,
    /// Renewal thank-you template (on subscription extend). Placeholders: {name}, {service}.
    pub renewal_thank_you_template: Option<String>,
    /// Measurement progress template. Placeholders: {name}, {weight_change}, {bmi_change}, {body_fat_change}, {muscle_mass_change}, {bmr_change}, {visceral_fat_change}, {protein_change}, {subcutaneous_fat_change}.
    pub measurement_progress_template: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct SmsHistoryItem {
    pub id: i64,
    pub phone_number: String,
    pub message: String,
    pub status: String,
    pub sent_at: Option<String>,
    pub member_id: Option<i64>,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct RenewalCandidateDto {
    pub id: i64,
    pub full_name: String,
    pub phone_number: String,
    pub subscription_end_date: String,
    pub remaining_days: i64,
}

#[derive(Debug, thiserror::Error)]
pub enum SmsError {
    #[error("config: {0}")]
    Config(String),
    #[error("api: {0}")]
    Api(String),
    #[error("database: {0}")]
    Database(String),
}

impl From<sqlx::Error> for SmsError {
    fn from(e: sqlx::Error) -> Self {
        SmsError::Database(e.to_string())
    }
}

#[derive(Debug, Deserialize)]
struct AfroResponse {
    acknowledge: Option<String>,
    response: Option<AfroResponseBody>,
}

#[derive(Debug, Deserialize)]
struct AfroResponseBody {
    message_id: Option<String>,
    campaign_id: Option<String>,
    /// Send response: e.g. "Send is in progress..."
    status: Option<String>,
    /// Send response: message content echo
    message: Option<String>,
    /// Send response: recipient echo (e.g. "+251993971420")
    to: Option<String>,
    /// Balance response; API returns number or string. Missing in send response.
    #[serde(default, deserialize_with = "deserialize_balance")]
    balance: Option<String>,
    #[serde(default, rename = "estimatedMessages", deserialize_with = "deserialize_estimated_messages")]
    estimated_messages: Option<u64>,
    errors: Option<Vec<String>>,
    description: Option<String>,
}

fn deserialize_balance<'de, D>(deserializer: D) -> Result<Option<String>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    #[derive(serde::Deserialize)]
    #[serde(untagged)]
    enum Balance {
        Num(f64),
        Str(String),
    }
    let opt = Option::<Balance>::deserialize(deserializer)?;
    Ok(opt.map(|b| match b {
        Balance::Num(n) => n.to_string(),
        Balance::Str(s) => s,
    }))
}

fn deserialize_estimated_messages<'de, D>(deserializer: D) -> Result<Option<u64>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    #[derive(serde::Deserialize)]
    #[serde(untagged)]
    enum Num {
        F(f64),
        U(u64),
    }
    let opt = Option::<Num>::deserialize(deserializer)?;
    Ok(opt.map(|n| match n {
        Num::F(f) => f.round() as u64,
        Num::U(u) => u,
    }))
}

fn parse_reminder_days(json: Option<&str>) -> Vec<i64> {
    let s = match json {
        Some(s) if !s.is_empty() => s,
        _ => return vec![],
    };
    serde_json::from_str::<Vec<i64>>(s).unwrap_or_default()
}

pub async fn sms_config_get(repo: &RepositoryContext) -> Result<SmsConfigDto, SmsError> {
    let rec = get_sms_config(&repo.pool).await?;
    Ok(SmsConfigDto {
        reminder_days: parse_reminder_days(rec.sms_reminder_days.as_deref()),
        sender_name: rec.sms_sender_name,
        identifier_id: rec.sms_identifier_id,
        auto_send_enabled: rec.sms_auto_send_enabled != 0,
        has_token: rec.sms_afro_token.as_ref().map(|t| !t.is_empty()).unwrap_or(false),
        renewal_template: rec.sms_renewal_template,
        registration_template: rec.sms_registration_template,
        renewal_thank_you_template: rec.sms_renewal_thank_you_template,
        measurement_progress_template: rec.sms_measurement_progress_template,
    })
}

pub async fn sms_config_update(
    repo: &RepositoryContext,
    token: Option<String>,
    sender_name: Option<String>,
    identifier_id: Option<String>,
    auto_send_enabled: bool,
    reminder_days: Vec<i64>,
    renewal_template: Option<String>,
    registration_template: Option<String>,
    renewal_thank_you_template: Option<String>,
    measurement_progress_template: Option<String>,
) -> Result<(), SmsError> {
    let reminder_days_json = if reminder_days.is_empty() {
        None
    } else {
        Some(serde_json::to_string(&reminder_days).map_err(|e| {
            log::error!("[SMS] failed to serialize reminder_days: {}", e);
            SmsError::Config(e.to_string())
        })?)
    };
    update_sms_config(
        &repo.pool,
        sender_name.as_deref(),
        identifier_id.as_deref(),
        auto_send_enabled,
        reminder_days_json.as_deref(),
        renewal_template.as_deref(),
        registration_template.as_deref(),
        renewal_thank_you_template.as_deref(),
        measurement_progress_template.as_deref(),
    )
    .await
    .map_err(|e| {
        log::error!("[SMS] update_sms_config DB error: {:?}", e);
        SmsError::Database(e.to_string())
    })?;
    if let Some(t) = token {
        update_sms_token(&repo.pool, Some(t.trim()))
            .await
            .map_err(|e| {
                log::error!("[SMS] update_sms_token DB error: {:?}", e);
                SmsError::Database(e.to_string())
            })?;
    }
    log::info!("[SMS] config updated successfully");
    Ok(())
}

async fn load_config_for_send(repo: &RepositoryContext) -> Result<(String, Option<String>, Option<String>), SmsError> {
    let rec = get_sms_config(&repo.pool).await?;
    let token = rec
        .sms_afro_token
        .filter(|t| !t.is_empty())
        .ok_or_else(|| SmsError::Config("SMS API token not configured".into()))?;
    Ok((
        token,
        rec.sms_sender_name.filter(|s| !s.is_empty()).map(|s| s.trim().to_string()),
        rec.sms_identifier_id.filter(|s| !s.is_empty()),
    ))
}

async fn call_afro(
    method: &str,
    path: &str,
    token: &str,
    body: Option<serde_json::Value>,
) -> Result<AfroResponseBody, SmsError> {
    let url = format!("{}{}", AFRO_BASE_URL, path);
    let client = reqwest::Client::new();
    let mut req = match method {
        "GET" => client.get(&url),
        "POST" => client.post(&url),
        _ => return Err(SmsError::Api("invalid method".into())),
    };
    req = req
        .header("Content-Type", "application/json")
        .header("Accept", "application/json")
        .header("User-Agent", "BrightGym/1.0")
        .header("Authorization", format!("Bearer {}", token));

    let resp = if let Some(ref b) = body {
        req.json(b).send().await
    } else {
        req.send().await
    };
    let resp = resp.map_err(|e| SmsError::Api(e.to_string()))?;
    let status = resp.status();
    let text = resp.text().await.map_err(|e| SmsError::Api(e.to_string()))?;

    let parsed: AfroResponse = match serde_json::from_str(&text) {
        Ok(p) => p,
        Err(parse_err) => {
            if status.is_success() && text.contains("\"acknowledge\"") && text.contains("\"success\"") {
                log::warn!(
                    "[SMS] Afro API returned 200 and acknowledge success but parse failed: {}. Treating as success.",
                    parse_err
                );
                return Ok(AfroResponseBody {
                    message_id: None,
                    campaign_id: None,
                    status: Some("Send is in progress".into()),
                    message: None,
                    to: None,
                    balance: None,
                    estimated_messages: None,
                    errors: None,
                    description: None,
                });
            }
            log::error!("[SMS] Afro API response parse failed: {}", parse_err);
            return Err(SmsError::Api(format!(
                "Invalid API response (HTTP {}): {}",
                status,
                text.chars().take(200).collect::<String>()
            )));
        }
    };

    if parsed.acknowledge.as_deref() != Some("success") {
        let raw_msg = parsed
            .response
            .as_ref()
            .and_then(|r| r.errors.as_ref().and_then(|e| e.first().cloned()))
            .or_else(|| parsed.response.as_ref().and_then(|r| r.description.clone()));
        let msg = raw_msg
            .map(|m| {
                let lower = m.to_lowercase();
                if lower.contains("contact list") || lower.contains("not in any of your contact") {
                    format!(
                        "{}. On paid plans, add and verify recipient numbers in your Afro dashboard contact lists first, then send bulk. You can still send to any number using Single send.",
                        m.trim()
                    )
                } else if lower.contains("unverified contact") {
                    "Contact number is not verified. Add and verify contacts in the Afro dashboard before sending, or use Single send.".into()
                } else {
                    m
                }
            })
            .unwrap_or_else(|| {
                let snippet = text.trim();
                let is_server_error = !status.is_success();
                if is_server_error {
                    log::error!(
                        "[SMS] Afro API error: status={}, body (first 500 chars): '{}'",
                        status,
                        snippet.chars().take(500).collect::<String>()
                    );
                    if status.as_u16() == 500 && snippet.is_empty() {
                        log::error!(
                            "[SMS] Request was: {} {}, body: {:?}",
                            method,
                            path,
                            body.as_ref().map(|b| serde_json::to_string(b).unwrap_or_default())
                        );
                    }
                } else {
                    log::warn!(
                        "[SMS] Afro API unexpected response (status {}): {}",
                        status,
                        snippet.chars().take(200).collect::<String>()
                    );
                }
                if status.as_u16() == 500 && snippet.is_empty() {
                    "Server error (500) from Afro with no details. Check: 1) Phone number format (e.g. 2519XXXXXXXX for Ethiopia). 2) Sender name and Identifier ID match exactly what is in your Afro dashboard (Identifier ID is often a full UUID, e.g. 8-4-4-4-12 characters). 3) If it persists, contact Afro support.".into()
                } else {
                    format!(
                        "API error (HTTP {}). {}",
                        status,
                        if snippet.len() > 300 {
                            format!("{}...", snippet.chars().take(300).collect::<String>())
                        } else if snippet.is_empty() {
                            "No response body.".to_string()
                        } else {
                            snippet.to_string()
                        }
                    )
                }
            });
        return Err(SmsError::Api(msg));
    }
    let response = parsed.response.ok_or_else(|| SmsError::Api("No response body".into()))?;
    Ok(response)
}

pub async fn sms_send_single(
    repo: &RepositoryContext,
    phone: String,
    message: String,
    member_id: Option<i64>,
) -> Result<SmsMessageRecord, SmsError> {
    let (token, sender_name, identifier_id) = load_config_for_send(repo).await?;
    let mut body = serde_json::json!({
        "to": phone,
        "message": message
    });
    if let Some(s) = &sender_name {
        body["sender"] = serde_json::json!(s);
    }
    if let Some(id) = &identifier_id {
        body["from"] = serde_json::json!(id);
    }
    match call_afro("POST", "/send", &token, Some(body)).await {
        Ok(r) => {
            let message_id = r.message_id.clone();
            let now = Utc::now();
            let id = insert_sms_message(
                &repo.pool,
                message_id.as_deref(),
                member_id,
                &phone,
                &message,
                "queued",
                None,
                Some(now),
                None,
            )
            .await?;
            let row = crate::repository::sms::get_sms_message_by_id(&repo.pool, id)
                .await?
                .ok_or_else(|| SmsError::Database("Failed to read back inserted sms_message".into()))?;
            Ok(row)
        }
        Err(e) => {
            let err_msg = e.to_string();
            insert_sms_message(
                &repo.pool,
                None,
                member_id,
                &phone,
                &message,
                "failed",
                None,
                None,
                Some(&err_msg),
            )
            .await?;
            Err(e)
        }
    }
}

pub async fn sms_send_bulk(
    repo: &RepositoryContext,
    phones: Vec<String>,
    message: String,
    campaign: Option<String>,
) -> Result<(Option<String>, usize), SmsError> {
    if phones.is_empty() {
        return Ok((None, 0));
    }
    let (token, sender_name, identifier_id) = load_config_for_send(repo).await?;
    let mut body = serde_json::json!({
        "to": phones,
        "message": message
    });
    if let Some(s) = &sender_name {
        body["sender"] = serde_json::json!(s);
    }
    if let Some(id) = &identifier_id {
        body["from"] = serde_json::json!(id);
    }
    if let Some(c) = &campaign {
        body["campaign"] = serde_json::json!(c);
    }
    let response = call_afro("POST", "/bulk_send", &token, Some(body)).await?;
    let campaign_id = response.campaign_id.clone();
    let now = Utc::now();
    for phone in &phones {
        let _ = insert_sms_message(
            &repo.pool,
            None,
            None,
            phone,
            &message,
            "queued",
            campaign_id.as_deref(),
            Some(now),
            None,
        )
        .await;
    }
    Ok((campaign_id, phones.len()))
}

#[derive(Debug, Clone, serde::Deserialize)]
pub struct PersonalizedRecipient {
    pub phone: String,
    pub message: String,
}

pub async fn sms_send_personalized(
    repo: &RepositoryContext,
    recipients: Vec<PersonalizedRecipient>,
    campaign: Option<String>,
) -> Result<(Option<String>, usize), SmsError> {
    if recipients.is_empty() {
        return Ok((None, 0));
    }
    let (token, sender_name, identifier_id) = load_config_for_send(repo).await?;
    let to_array: Vec<serde_json::Value> = recipients
        .iter()
        .map(|r| serde_json::json!({ "to": r.phone, "message": r.message }))
        .collect();
    let mut body = serde_json::json!({ "to": to_array });
    if let Some(s) = &sender_name {
        body["sender"] = serde_json::json!(s);
    }
    if let Some(id) = &identifier_id {
        body["from"] = serde_json::json!(id);
    }
    if let Some(c) = &campaign {
        body["campaign"] = serde_json::json!(c);
    }
    let response = call_afro("POST", "/bulk_send", &token, Some(body)).await?;
    let campaign_id = response.campaign_id.clone();
    let now = Utc::now();
    for r in &recipients {
        let _ = insert_sms_message(
            &repo.pool,
            None,
            None,
            &r.phone,
            &r.message,
            "queued",
            campaign_id.as_deref(),
            Some(now),
            None,
        )
        .await;
    }
    Ok((campaign_id, recipients.len()))
}

pub async fn sms_balance(repo: &RepositoryContext) -> Result<(String, u64), SmsError> {
    let (token, _, _) = load_config_for_send(repo).await?;
    let response = call_afro("GET", "/balance", &token, None).await?;
    let balance = response.balance.unwrap_or_else(|| "0".into());
    let estimated = response.estimated_messages.unwrap_or(0);
    Ok((balance, estimated))
}

pub async fn sms_history(
    repo: &RepositoryContext,
    days: Option<i64>,
    limit: i64,
    offset: i64,
) -> Result<(Vec<SmsHistoryItem>, i64), SmsError> {
    let cutoff = days.map(|d| Utc::now() - chrono::Duration::days(d as i64));
    let rows = list_sms_messages(&repo.pool, cutoff, limit, offset).await?;
    let total = crate::repository::sms::count_sms_messages(&repo.pool, cutoff).await?;
    let items: Vec<SmsHistoryItem> = rows
        .into_iter()
        .map(|r| {
            let phone = if r.phone_number.len() > 4 {
                format!("{}****{}", &r.phone_number[..3.min(r.phone_number.len())], &r.phone_number[r.phone_number.len().saturating_sub(4)..])
            } else {
                "****".into()
            };
            SmsHistoryItem {
                id: r.id,
                phone_number: phone,
                message: r.message,
                status: r.status,
                sent_at: r.sent_at,
                member_id: r.member_id,
                created_at: r.created_at,
            }
        })
        .collect();
    Ok((items, total))
}

const DEFAULT_RENEWAL_TEMPLATE: &str =
    "Hi {name}, your subscription expires on {expiry_date}. You have {days_left} day(s) left. Please renew to continue enjoying {service}!";

const DEFAULT_REGISTRATION_TEMPLATE: &str = "Welcome {name}! Thank you for joining us. We're excited to have you!";
const DEFAULT_RENEWAL_THANK_YOU_TEMPLATE: &str = "Hi {name}, thank you for renewing! We appreciate your continued trust. Enjoy {service}!";
const DEFAULT_MEASUREMENT_PROGRESS_TEMPLATE: &str = "Hi {name}, your measurement progress: Weight {weight_change}, BMI {bmi_change}, Body fat {body_fat_change}, Muscle mass {muscle_mass_change}, BMR {bmr_change}, Visceral fat {visceral_fat_change}, Protein {protein_change}, Subcutaneous fat {subcutaneous_fat_change}.";

pub(crate) fn format_template(template: Option<&str>, default: &str, replacements: &[(&str, &str)]) -> String {
    let t = template
        .and_then(|s| if s.trim().is_empty() { None } else { Some(s.trim()) })
        .unwrap_or(default);
    let mut out = t.to_string();
    for (k, v) in replacements {
        out = out.replace(&format!("{{{}}}", k), v);
    }
    out
}

fn format_renewal_message(
    template: Option<&str>,
    name: &str,
    expiry_date: &str,
    days_left: i64,
    service_name: &str,
) -> String {
    let service = if service_name.is_empty() {
        "our services"
    } else {
        service_name
    };
    let t = template
        .and_then(|s| if s.trim().is_empty() { None } else { Some(s.trim()) })
        .unwrap_or(DEFAULT_RENEWAL_TEMPLATE);
    let mut out = t.to_string();
    out = out.replace("{name}", name);
    out = out.replace("{expiry_date}", expiry_date);
    out = out.replace("{days_left}", &days_left.to_string());
    out = out.replace("{service}", service);
    out
}

pub async fn sms_renewal_candidates(
    repo: &RepositoryContext,
    reminder_days_list: Option<Vec<i64>>,
) -> Result<Vec<RenewalCandidateDto>, SmsError> {
    let days_list = if let Some(list) = reminder_days_list {
        list
    } else {
        let config = get_sms_config(&repo.pool).await?;
        parse_reminder_days(config.sms_reminder_days.as_deref())
    };
    if days_list.is_empty() {
        return Ok(vec![]);
    }
    let members = crate::repository::member::list_active_members_for_renewal(&repo.pool).await?;
    let now = Utc::now();
    let candidates: Vec<RenewalCandidateDto> = members
        .into_iter()
        .filter_map(|m| {
            let remaining = (m.subscription_end_date - now).num_days();
            if days_list.contains(&remaining) {
                Some(RenewalCandidateDto {
                    id: m.id,
                    full_name: m.full_name,
                    phone_number: m.phone_number,
                    subscription_end_date: m.subscription_end_date.format("%Y-%m-%d").to_string(),
                    remaining_days: remaining,
                })
            } else {
                None
            }
        })
        .collect();
    Ok(candidates)
}

/// Sends renewal reminder SMS to the given members. Used by both manual (user-selected) and
/// automatic (scheduled) renewal sending; same template, reminder-days logic, and single-send path.
pub async fn sms_send_renewal_to_members(
    repo: &RepositoryContext,
    member_ids: Vec<i64>,
) -> Result<(usize, usize), SmsError> {
    let (_token, _sender_name, _identifier_id) = load_config_for_send(repo).await?;
    let config = get_sms_config(&repo.pool).await?;
    let days_list = parse_reminder_days(config.sms_reminder_days.as_deref());
    let all = crate::repository::member::list_active_members_for_renewal(&repo.pool).await?;
    let now = Utc::now();
    let to_send: Vec<&MemberRenewalRecord> = all
        .iter()
        .filter(|m| member_ids.contains(&m.id))
        .filter(|m| {
            let remaining = (m.subscription_end_date - now).num_days();
            days_list.is_empty() || days_list.contains(&remaining)
        })
        .collect();
    let mut success = 0usize;
    let mut failed = 0usize;
    let template = config.sms_renewal_template.as_deref();
    for m in to_send {
        let remaining = (m.subscription_end_date - now).num_days();
        let expiry_str = m.subscription_end_date.format("%B %d, %Y").to_string();
        let svc_name = m.service_name.as_deref().unwrap_or("");
        let msg = format_renewal_message(template, &m.full_name, &expiry_str, remaining, svc_name);
        match sms_send_single(repo, m.phone_number.clone(), msg, Some(m.id)).await {
            Ok(_) => success += 1,
            Err(_) => failed += 1,
        }
    }
    Ok((success, failed))
}

/// Send welcome SMS on member registration. Placeholder: {name}.
pub async fn sms_send_registration_welcome(
    repo: &RepositoryContext,
    member_id: i64,
) -> Result<SmsMessageRecord, SmsError> {
    let member = crate::repository::member::get_member_by_id(&repo.pool, member_id)
        .await
        .map_err(|e| SmsError::Database(e.to_string()))?;
    let config = get_sms_config(&repo.pool).await?;
    let msg = format_template(
        config.sms_registration_template.as_deref(),
        DEFAULT_REGISTRATION_TEMPLATE,
        &[("name", &member.full_name)],
    );
    sms_send_single(repo, member.phone_number, msg, Some(member_id)).await
}

/// Send thank-you SMS when member renews (subscription extended). Placeholders: {name}, {service}.
pub async fn sms_send_renewal_thank_you(
    repo: &RepositoryContext,
    member_id: i64,
) -> Result<SmsMessageRecord, SmsError> {
    let member = crate::repository::member::get_member_by_id(&repo.pool, member_id)
        .await
        .map_err(|e| SmsError::Database(e.to_string()))?;
    let service_name = match member.service_id {
        Some(sid) => {
            let row: Option<(String,)> =
                sqlx::query_as("SELECT name FROM service WHERE id = ?")
                    .bind(sid)
                    .fetch_optional(&repo.pool)
                    .await
                    .map_err(|e| SmsError::Database(e.to_string()))?;
            row.map(|r| r.0).unwrap_or_default()
        }
        None => String::new(),
    };
    let config = get_sms_config(&repo.pool).await?;
    let msg = format_template(
        config.sms_renewal_thank_you_template.as_deref(),
        DEFAULT_RENEWAL_THANK_YOU_TEMPLATE,
        &[
            ("name", &member.full_name),
            ("service", &(if service_name.is_empty() {
                "our services".into()
            } else {
                service_name
            })),
        ],
    );
    sms_send_single(repo, member.phone_number, msg, Some(member_id)).await
}

/// Convert lbs to kg.
fn lbs_to_kg(lbs: f64) -> f64 {
    lbs * 0.453592
}

/// Format a metric change as "prev → curr" (both in metric). Uses "—" when value missing.
fn format_metric_change(prev: Option<f64>, curr: Option<f64>, fmt: impl Fn(f64) -> String) -> String {
    let p = prev.map(&fmt).unwrap_or_else(|| "—".into());
    let c = curr.map(&fmt).unwrap_or_else(|| "—".into());
    format!("{} → {}", p, c)
}

/// Send measurement progress SMS showing change from previous to current measurement.
/// Placeholders: {name}, {weight_change}, {bmi_change}, {body_fat_change}, {muscle_mass_change},
/// {bmr_change}, {visceral_fat_change}, {protein_change}, {subcutaneous_fat_change}.
pub async fn sms_send_measurement_progress(
    repo: &RepositoryContext,
    member_id: i64,
) -> Result<SmsMessageRecord, SmsError> {
    let history = crate::repository::health_metrics::get_health_metric_history_by_member(
        &repo.pool,
        member_id,
        Some(2),
        Some(0),
    )
    .await
    .map_err(|e| SmsError::Database(e.to_string()))?;
    let curr = history.get(0).ok_or_else(|| {
        SmsError::Config("No current measurement found for progress SMS".into())
    })?;
    let prev = history.get(1).ok_or_else(|| {
        SmsError::Config("No previous measurement found for progress SMS".into())
    })?;
    let member = crate::repository::member::get_member_by_id(&repo.pool, member_id)
        .await
        .map_err(|e| SmsError::Database(e.to_string()))?;

    let weight_change = format_metric_change(
        prev.weight.map(lbs_to_kg),
        curr.weight.map(lbs_to_kg),
        |v| format!("{:.1} kg", v),
    );
    let bmi_change = format_metric_change(prev.bmi, curr.bmi, |v| format!("{:.1}", v));
    let body_fat_change = format_metric_change(
        prev.body_fat_percent,
        curr.body_fat_percent,
        |v| format!("{:.1}%", v),
    );
    let muscle_mass_change = format_metric_change(
        prev.muscle_mass.map(lbs_to_kg),
        curr.muscle_mass.map(lbs_to_kg),
        |v| format!("{:.1} kg", v),
    );
    let bmr_change = format_metric_change(
        prev.bmr.map(|v| v as f64),
        curr.bmr.map(|v| v as f64),
        |v| format!("{:.0} kcal", v),
    );
    let visceral_fat_change = format_metric_change(
        prev.visceral_fat.map(|v| v as f64),
        curr.visceral_fat.map(|v| v as f64),
        |v| format!("{:.0}", v),
    );
    let protein_change = format_metric_change(
        prev.protein_percent,
        curr.protein_percent,
        |v| format!("{:.1}%", v),
    );
    let subcutaneous_fat_change = format_metric_change(
        prev.subcutaneous_fat_percent,
        curr.subcutaneous_fat_percent,
        |v| format!("{:.1}%", v),
    );

    let config = get_sms_config(&repo.pool).await?;
    let msg = format_template(
        config.sms_measurement_progress_template.as_deref(),
        DEFAULT_MEASUREMENT_PROGRESS_TEMPLATE,
        &[
            ("name", &member.full_name),
            ("weight_change", &weight_change),
            ("bmi_change", &bmi_change),
            ("body_fat_change", &body_fat_change),
            ("muscle_mass_change", &muscle_mass_change),
            ("bmr_change", &bmr_change),
            ("visceral_fat_change", &visceral_fat_change),
            ("protein_change", &protein_change),
            ("subcutaneous_fat_change", &subcutaneous_fat_change),
        ],
    );
    sms_send_single(repo, member.phone_number, msg, Some(member_id)).await
}

/// Run scheduled renewal reminders if auto_send is enabled. Called by the daily scheduler.
/// Uses the same sms_send_renewal_to_members path as manual renewal send (same template and logic).
pub async fn run_scheduled_renewal_if_enabled(repo: &RepositoryContext) -> Result<(usize, usize), SmsError> {
    let config = get_sms_config(&repo.pool).await?;
    if config.sms_auto_send_enabled == 0 {
        return Ok((0, 0));
    }
    let days_list = parse_reminder_days(config.sms_reminder_days.as_deref());
    if days_list.is_empty() {
        return Ok((0, 0));
    }
    let candidates = sms_renewal_candidates(repo, Some(days_list)).await?;
    let ids: Vec<i64> = candidates.into_iter().map(|c| c.id).collect();
    if ids.is_empty() {
        return Ok((0, 0));
    }
    sms_send_renewal_to_members(repo, ids).await
}

/// Loop: sleep until next 9:00 local, then run scheduled renewal if enabled. Runs while app is open.
pub async fn run_sms_scheduler_loop(repo: RepositoryContext) {
    loop {
        let now = Local::now();
        let naive_9 = now.date_naive().and_hms_opt(9, 0, 0).unwrap();
        let today_9 = match Local.from_local_datetime(&naive_9).single() {
            Some(dt) => dt,
            None => {
                log::warn!("SMS scheduler: could not compute 9:00 local, sleeping 1 hour");
                tokio::time::sleep(std::time::Duration::from_secs(3600)).await;
                continue;
            }
        };
        let next_9 = if now < today_9 {
            today_9
        } else {
            today_9 + chrono::Duration::days(1)
        };
        let secs = (next_9 - now).num_seconds().max(0) as u64;
        log::info!("SMS scheduler: next run at 9:00 local in {} seconds", secs);
        tokio::time::sleep(std::time::Duration::from_secs(secs)).await;
        if let Err(e) = run_scheduled_renewal_if_enabled(&repo).await {
            log::error!("SMS scheduled renewal failed: {}", e);
        } else {
            log::debug!("SMS scheduled renewal completed");
        }
    }
}
