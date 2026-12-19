//! SMS through SMS Ethiopia (https://smsethiopia.com).
//!
//! Every message goes out one at a time through the v2 send endpoint, which answers
//! with a message id; delivery is looked up by that id every minute while a message is
//! unsettled, and whenever the history is opened. The sender name is not sent: it
//! belongs to the SMS Ethiopia campaign the API key was created under.
//!
//! Each kind of message is switched on or off in Settings. The automatic ones (renewal
//! reminders here, absent and inactive members in `sms_outreach`) run from 9:00 local
//! time while the app is open; the others are offered as a ticked box in the form that
//! triggers them.

use crate::repository::member::MemberRenewalRecord;
use crate::repository::sms::{
    get_sms_config, insert_sms_message, list_sms_messages, list_unsettled_messages, set_renewal_last_run,
    update_sms_config, update_sms_status, update_sms_token, SmsConfigUpdate, SmsMessageRecord,
};
use crate::repository::RepositoryContext;
use chrono::{DateTime, Local, NaiveDate, Timelike, Utc};
use once_cell::sync::Lazy;
use serde::{Deserialize, Serialize};
use std::time::Duration;

const SEND_URL: &str = "https://smsethiopia.com/api/v2/sms/send";
const STATUS_URL: &str = "https://smsethiopia.com/api/v2/sms/";

/// Pause between messages of one batch, to stay under the provider's rate limit.
const BATCH_PAUSE: Duration = Duration::from_millis(150);
/// Automatic runs start at this local hour.
const RUN_FROM_HOUR: u32 = 9;
/// How often the scheduler looks whether a run is due and refreshes delivery statuses.
/// Cheap when nothing is pending: no request is made then.
const CHECK_EVERY_SECS: u64 = 60;

static HTTP: Lazy<reqwest::Client> = Lazy::new(|| {
    reqwest::Client::builder()
        .timeout(Duration::from_secs(20))
        .build()
        .unwrap_or_default()
});

#[derive(Debug, Clone, Serialize)]
pub struct SmsConfigDto {
    pub reminder_days: Vec<i64>,
    /// Automatic renewal reminders.
    pub auto_send_enabled: bool,
    /// True if the API key is set (the value is never returned to the frontend).
    pub has_token: bool,
    /// Renewal reminder template. Placeholders: {name}, {expiry_date}, {days_left}, {service}.
    pub renewal_template: Option<String>,
    /// Registration welcome template. Placeholder: {name}.
    pub registration_template: Option<String>,
    /// Renewal thank-you template (on subscription extend). Placeholders: {name}, {service}.
    pub renewal_thank_you_template: Option<String>,
    /// Measurement progress template. Placeholders: {name}, {changes}, and per metric
    /// {weight_change}, {bmi_change}, {body_fat_change}, {muscle_mass_change}, {bmr_change},
    /// {visceral_fat_change}, {protein_change}, {subcutaneous_fat_change}.
    pub measurement_progress_template: Option<String>,
    /// Welcome SMS offered (box ticked) when registering a member.
    pub welcome_enabled: bool,
    /// Thank-you SMS offered when a member renews or pays.
    pub thank_you_enabled: bool,
    /// Progress SMS offered when a measurement is saved.
    pub progress_enabled: bool,
    pub renewal_last_run: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct SmsHistoryItem {
    pub id: i64,
    pub phone_number: String,
    pub message: String,
    pub status: String,
    pub sent_at: Option<String>,
    pub member_id: Option<i64>,
    /// Set when it went to a prospect rather than a member.
    pub potential_customer_id: Option<i64>,
    pub created_at: String,
    /// Why a failed message failed.
    pub error_message: Option<String>,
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
    #[error("{0}")]
    Config(String),
    #[error("{0}")]
    Api(String),
    #[error("database: {0}")]
    Database(String),
}

impl From<sqlx::Error> for SmsError {
    fn from(e: sqlx::Error) -> Self {
        SmsError::Database(e.to_string())
    }
}

fn parse_reminder_days(json: Option<&str>) -> Vec<i64> {
    let s = match json {
        Some(s) if !s.is_empty() => s,
        _ => return vec![],
    };
    serde_json::from_str::<Vec<i64>>(s).unwrap_or_default()
}

/// Furthest ahead a renewal reminder can go: about three months, for long plans.
pub const MAX_REMINDER_DAYS: i64 = 90;

/// Reminder days as stored: within 0..=MAX_REMINDER_DAYS, sorted, no repeats.
fn clean_reminder_days(days: Vec<i64>) -> Result<Vec<i64>, SmsError> {
    if let Some(bad) = days.iter().find(|d| !(0..=MAX_REMINDER_DAYS).contains(*d)) {
        return Err(SmsError::Config(format!(
            "Reminder days must be between 0 and {} ({} is not)",
            MAX_REMINDER_DAYS, bad
        )));
    }
    let mut days = days;
    days.sort_unstable();
    days.dedup();
    Ok(days)
}

/// The days a member's reminders go on: their package's own list when it has one, so
/// a yearly plan can be reminded a month ahead and a monthly one a few days ahead;
/// otherwise the gym-wide list.
fn member_reminder_days(m: &MemberRenewalRecord, gym_wide: &[i64]) -> Vec<i64> {
    let own = parse_reminder_days(m.service_reminder_days.as_deref());
    if own.is_empty() {
        gym_wide.to_vec()
    } else {
        own
    }
}

/// One membership package and the days its renewal reminders go on.
#[derive(Debug, Clone, Serialize)]
pub struct ServiceReminderDaysDto {
    pub service_id: i64,
    pub name: String,
    pub period_days: i64,
    pub status: String,
    /// None: the gym-wide days apply.
    pub reminder_days: Option<Vec<i64>>,
}

impl From<crate::repository::sms::ServiceReminderDaysRecord> for ServiceReminderDaysDto {
    fn from(r: crate::repository::sms::ServiceReminderDaysRecord) -> Self {
        let days = parse_reminder_days(r.sms_reminder_days.as_deref());
        Self {
            service_id: r.id,
            name: r.name,
            period_days: r.period,
            status: r.status,
            reminder_days: (!days.is_empty()).then_some(days),
        }
    }
}

pub async fn sms_service_reminder_days_list(repo: &RepositoryContext) -> Result<Vec<ServiceReminderDaysDto>, SmsError> {
    Ok(crate::repository::sms::list_service_reminder_days(&repo.pool)
        .await?
        .into_iter()
        .map(Into::into)
        .collect())
}

/// Sets one package's reminder days; None or an empty list goes back to the gym-wide days.
pub async fn sms_service_reminder_days_set(
    repo: &RepositoryContext,
    service_id: i64,
    days: Option<Vec<i64>>,
) -> Result<ServiceReminderDaysDto, SmsError> {
    let days = clean_reminder_days(days.unwrap_or_default())?;
    let json = (!days.is_empty()).then(|| serde_json::to_string(&days).unwrap_or_else(|_| "[]".into()));
    if !crate::repository::sms::set_service_reminder_days(&repo.pool, service_id, json.as_deref()).await? {
        return Err(SmsError::Config(format!("Package {} not found", service_id)));
    }
    sms_service_reminder_days_list(repo)
        .await?
        .into_iter()
        .find(|s| s.service_id == service_id)
        .ok_or_else(|| SmsError::Config(format!("Package {} not found", service_id)))
}

pub async fn sms_config_get(repo: &RepositoryContext) -> Result<SmsConfigDto, SmsError> {
    let rec = get_sms_config(&repo.pool).await?;
    Ok(SmsConfigDto {
        reminder_days: parse_reminder_days(rec.sms_reminder_days.as_deref()),
        auto_send_enabled: rec.sms_auto_send_enabled != 0,
        has_token: rec.sms_afro_token.as_ref().map(|t| !t.is_empty()).unwrap_or(false),
        renewal_template: rec.sms_renewal_template,
        registration_template: rec.sms_registration_template,
        renewal_thank_you_template: rec.sms_renewal_thank_you_template,
        measurement_progress_template: rec.sms_measurement_progress_template,
        welcome_enabled: rec.sms_welcome_enabled != 0,
        thank_you_enabled: rec.sms_thank_you_enabled != 0,
        progress_enabled: rec.sms_progress_enabled != 0,
        renewal_last_run: rec.sms_renewal_last_run,
    })
}

pub struct SmsConfigInput {
    pub token: Option<String>,
    pub auto_send_enabled: bool,
    pub reminder_days: Vec<i64>,
    pub renewal_template: Option<String>,
    pub registration_template: Option<String>,
    pub renewal_thank_you_template: Option<String>,
    pub measurement_progress_template: Option<String>,
    pub welcome_enabled: bool,
    pub thank_you_enabled: bool,
    pub progress_enabled: bool,
}

pub async fn sms_config_update(repo: &RepositoryContext, input: SmsConfigInput) -> Result<(), SmsError> {
    let days = clean_reminder_days(input.reminder_days)?;
    if input.auto_send_enabled && days.is_empty() {
        return Err(SmsError::Config("Enter at least one number of days before expiry for renewal reminders".into()));
    }
    let reminder_days_json = (!days.is_empty())
        .then(|| serde_json::to_string(&days).unwrap_or_else(|_| "[]".into()));
    let blank_to_none = |t: &Option<String>| t.as_deref().map(str::trim).filter(|s| !s.is_empty()).map(str::to_string);
    let (renewal, registration, thank_you, progress) = (
        blank_to_none(&input.renewal_template),
        blank_to_none(&input.registration_template),
        blank_to_none(&input.renewal_thank_you_template),
        blank_to_none(&input.measurement_progress_template),
    );
    update_sms_config(
        &repo.pool,
        &SmsConfigUpdate {
            auto_send_enabled: input.auto_send_enabled,
            reminder_days: reminder_days_json.as_deref(),
            renewal_template: renewal.as_deref(),
            registration_template: registration.as_deref(),
            renewal_thank_you_template: thank_you.as_deref(),
            measurement_progress_template: progress.as_deref(),
            welcome_enabled: input.welcome_enabled,
            thank_you_enabled: input.thank_you_enabled,
            progress_enabled: input.progress_enabled,
        },
    )
    .await
    .map_err(|e| {
        log::error!("[SMS] update_sms_config DB error: {:?}", e);
        SmsError::Database(e.to_string())
    })?;
    if let Some(t) = input.token.as_deref().map(str::trim).filter(|t| !t.is_empty()) {
        update_sms_token(&repo.pool, Some(t)).await.map_err(|e| {
            log::error!("[SMS] update_sms_token DB error: {:?}", e);
            SmsError::Database(e.to_string())
        })?;
    }
    log::info!("[SMS] config updated successfully");
    Ok(())
}

pub(crate) async fn load_api_key(repo: &RepositoryContext) -> Result<String, SmsError> {
    get_sms_config(&repo.pool)
        .await?
        .sms_afro_token
        .filter(|t| !t.trim().is_empty())
        .ok_or_else(|| SmsError::Config("SMS is not set up: enter the SMS Ethiopia API key in Settings → SMS".into()))
}

/// The number in the only form SMS Ethiopia accepts: 2519 and eight more digits.
/// Takes 09…, 9…, 2519… and +251 9…, with any spaces, dashes or brackets.
/// Safaricom numbers (07…) are refused: SMS Ethiopia delivers to Ethio Telecom only.
pub fn normalize_phone(raw: &str) -> Result<String, String> {
    let digits: String = raw.chars().filter(|c| c.is_ascii_digit()).collect();
    let local = if digits.len() == 12 && digits.starts_with("251") {
        &digits[3..]
    } else if digits.len() == 10 && digits.starts_with('0') {
        &digits[1..]
    } else if digits.len() == 9 {
        &digits[..]
    } else {
        return Err(format!("{} is not an Ethiopian mobile number", raw.trim()));
    };
    match local.as_bytes()[0] {
        b'9' => Ok(format!("251{}", local)),
        b'7' => Err(format!(
            "{} is a Safaricom number; SMS Ethiopia can only send to Ethio Telecom (09…) numbers",
            raw.trim()
        )),
        _ => Err(format!("{} is not an Ethiopian mobile number", raw.trim())),
    }
}

/// A plain-language reason for a refused request.
fn explain_error(status: u16, body: &str) -> String {
    let json: Option<serde_json::Value> = serde_json::from_str(body).ok();
    let error_message = json
        .as_ref()
        .and_then(|j| j.get("error_message"))
        .and_then(|v| v.as_str())
        .map(str::to_string);
    if let Some(msg) = error_message {
        let code = msg.rsplit("::").next().map(str::trim).unwrap_or("");
        return match code {
            "10000" => "The phone number was refused; it must be an Ethio Telecom number (09…)".into(),
            "10001" => "The message is empty".into(),
            "10002" => "Your SMS Ethiopia campaign is not active; contact SMS Ethiopia support".into(),
            "10005" => "Out of SMS: renew your package in the SMS Ethiopia dashboard".into(),
            "10006" => "Your sender name is not approved yet (Ethio Telecom approval takes 1-2 business days)".into(),
            "10007" => "This number is not verified for the free test campaign: verify it in the SMS Ethiopia dashboard, or buy a package to send to anyone".into(),
            _ => msg,
        };
    }
    match status {
        401 => "SMS Ethiopia refused the API key: check it in Settings → SMS, and that it is switched on in the SMS Ethiopia dashboard".into(),
        429 => "Too many messages at once; try again in a minute".into(),
        400 => {
            // Missing fields come back keyed by field name.
            let fields: Vec<String> = json
                .as_ref()
                .and_then(|j| j.as_object())
                .map(|o| o.values().filter_map(|v| v.as_str().map(str::to_string)).collect())
                .unwrap_or_default();
            if fields.is_empty() {
                format!("SMS Ethiopia refused the message: {}", snippet(body))
            } else {
                fields.join("; ")
            }
        }
        s if s >= 500 => format!("SMS Ethiopia is having problems (HTTP {}); try again later", s),
        s => format!("SMS Ethiopia error (HTTP {}): {}", s, snippet(body)),
    }
}

fn snippet(body: &str) -> String {
    let t = body.trim();
    if t.is_empty() {
        "no details".into()
    } else {
        t.chars().take(200).collect()
    }
}

/// Sends one message and returns the provider's message id. A 429 is retried twice.
async fn post_send(api_key: &str, msisdn: &str, text: &str) -> Result<String, SmsError> {
    let body = serde_json::json!({ "msisdn": msisdn, "text": text });
    let mut attempt = 0;
    loop {
        attempt += 1;
        let resp = HTTP
            .post(SEND_URL)
            .header("KEY", api_key)
            .header("Accept", "application/json")
            .json(&body)
            .send()
            .await
            .map_err(|e| SmsError::Api(format!("Could not reach SMS Ethiopia: {}", e)))?;
        let status = resp.status().as_u16();
        let text = resp.text().await.unwrap_or_default();
        if status == 429 && attempt < 3 {
            tokio::time::sleep(Duration::from_secs(attempt)).await;
            continue;
        }
        if !(200..300).contains(&status) {
            log::warn!("[SMS] send refused: HTTP {} {}", status, snippet(&text));
            return Err(SmsError::Api(explain_error(status, &text)));
        }
        let json: serde_json::Value = serde_json::from_str(&text).unwrap_or_default();
        if json.get("sent").and_then(|v| v.as_bool()) == Some(false) {
            let why = json.get("description").and_then(|v| v.as_str()).unwrap_or("not accepted");
            return Err(SmsError::Api(format!("SMS Ethiopia did not accept the message: {}", why)));
        }
        let id = match json.get("id") {
            Some(serde_json::Value::String(s)) => s.clone(),
            Some(serde_json::Value::Number(n)) => n.to_string(),
            _ => String::new(),
        };
        return Ok(id);
    }
}

/// Our status for one of SMS Ethiopia's: queued, sent, delivered or failed.
fn map_status(provider: &str) -> &'static str {
    match provider.to_ascii_uppercase().as_str() {
        "ACCEPTED" | "PENDING" => "queued",
        "SENT" => "sent",
        "DELIVERED" => "delivered",
        _ => "failed",
    }
}

/// Sends one message and records it in the history, sent or failed. `batch` is kept
/// as the message's campaign id.
pub(crate) async fn send_and_record(
    repo: &RepositoryContext,
    api_key: &str,
    phone: &str,
    message: &str,
    member_id: Option<i64>,
    prospect_id: Option<i64>,
    batch: Option<&str>,
) -> Result<SmsMessageRecord, SmsError> {
    let outcome = match normalize_phone(phone) {
        Ok(msisdn) if message.trim().is_empty() => Err((msisdn, SmsError::Config("The message is empty".into()))),
        Ok(msisdn) => match post_send(api_key, &msisdn, message).await {
            Ok(id) => Ok((msisdn, id)),
            Err(e) => Err((msisdn, e)),
        },
        Err(why) => Err((phone.trim().to_string(), SmsError::Config(why))),
    };
    match outcome {
        Ok((msisdn, id)) => {
            let row_id = insert_sms_message(
                &repo.pool,
                (!id.is_empty() && id != "0").then_some(id.as_str()),
                member_id,
                prospect_id,
                &msisdn,
                message,
                "queued",
                batch,
                Some(Utc::now()),
                None,
            )
            .await?;
            crate::repository::sms::get_sms_message_by_id(&repo.pool, row_id)
                .await?
                .ok_or_else(|| SmsError::Database("Failed to read back inserted sms_message".into()))
        }
        Err((number, e)) => {
            let err_msg = e.to_string();
            insert_sms_message(
                &repo.pool,
                None,
                member_id,
                prospect_id,
                &number,
                message,
                "failed",
                batch,
                None,
                Some(&err_msg),
            )
            .await?;
            Err(e)
        }
    }
}

pub async fn sms_send_single(
    repo: &RepositoryContext,
    phone: String,
    message: String,
    member_id: Option<i64>,
) -> Result<SmsMessageRecord, SmsError> {
    let api_key = load_api_key(repo).await?;
    send_and_record(repo, &api_key, &phone, &message, member_id, None, None).await
}

#[derive(Debug, Clone, Deserialize)]
pub struct PersonalizedRecipient {
    pub phone: String,
    pub message: String,
    #[serde(default)]
    pub member_id: Option<i64>,
}

/// How a batch went: how many went out, how many failed, and the first reason.
#[derive(Debug, Clone, Serialize)]
pub struct BatchResult {
    pub sent: usize,
    pub failed: usize,
    pub first_error: Option<String>,
}

/// Sends each recipient their own message, one after another, all tagged with one
/// batch id in the history.
pub async fn sms_send_batch(
    repo: &RepositoryContext,
    recipients: Vec<PersonalizedRecipient>,
) -> Result<BatchResult, SmsError> {
    let api_key = load_api_key(repo).await?;
    let batch = format!("batch-{}", Utc::now().format("%Y%m%d%H%M%S"));
    let mut result = BatchResult { sent: 0, failed: 0, first_error: None };
    for (i, r) in recipients.iter().enumerate() {
        if i > 0 {
            tokio::time::sleep(BATCH_PAUSE).await;
        }
        match send_and_record(repo, &api_key, &r.phone, &r.message, r.member_id, None, Some(&batch)).await {
            Ok(_) => result.sent += 1,
            Err(SmsError::Database(e)) => return Err(SmsError::Database(e)),
            Err(e) => {
                result.failed += 1;
                result.first_error.get_or_insert_with(|| e.to_string());
            }
        }
    }
    Ok(result)
}

/// The same message to every number.
pub async fn sms_send_bulk(
    repo: &RepositoryContext,
    phones: Vec<String>,
    message: String,
) -> Result<BatchResult, SmsError> {
    let recipients = phones
        .into_iter()
        .map(|phone| PersonalizedRecipient { phone, message: message.clone(), member_id: None })
        .collect();
    sms_send_batch(repo, recipients).await
}

pub async fn sms_history(
    repo: &RepositoryContext,
    days: Option<i64>,
    limit: i64,
    offset: i64,
) -> Result<(Vec<SmsHistoryItem>, i64), SmsError> {
    let cutoff = days.map(|d| Utc::now() - chrono::Duration::days(d));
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
                potential_customer_id: r.potential_customer_id,
                created_at: r.created_at,
                error_message: r.error_message,
            }
        })
        .collect();
    Ok((items, total))
}

/// Looks up the delivery of recent messages that have not settled yet.
pub async fn refresh_delivery_statuses(repo: &RepositoryContext) -> Result<usize, SmsError> {
    let pending = list_unsettled_messages(&repo.pool, 200).await?;
    if pending.is_empty() {
        return Ok(0);
    }
    let api_key = load_api_key(repo).await?;
    let mut updated = 0;
    for (row_id, message_id) in pending {
        let resp = match HTTP
            .get(format!("{}{}", STATUS_URL, message_id))
            .header("KEY", &api_key)
            .header("Accept", "application/json")
            .send()
            .await
        {
            Ok(r) => r,
            Err(e) => {
                log::debug!("[SMS] status lookup failed: {}", e);
                break; // Offline: try again at the next check.
            }
        };
        if !resp.status().is_success() {
            continue;
        }
        let json: serde_json::Value = resp.json().await.unwrap_or_default();
        if let Some(s) = json.get("status").and_then(|v| v.as_str()) {
            update_sms_status(&repo.pool, row_id, map_status(s)).await?;
            updated += 1;
        }
        tokio::time::sleep(BATCH_PAUSE).await;
    }
    Ok(updated)
}

const DEFAULT_RENEWAL_TEMPLATE: &str =
    "Hi {name}, your membership expires on {expiry_date} ({days_left} day(s) left). Renew to keep enjoying {service}!";
const DEFAULT_REGISTRATION_TEMPLATE: &str = "Welcome {name}! Thank you for joining us. We're excited to have you!";
const DEFAULT_RENEWAL_THANK_YOU_TEMPLATE: &str = "Hi {name}, thank you for renewing! We appreciate your continued trust. Enjoy {service}!";
const DEFAULT_MEASUREMENT_PROGRESS_TEMPLATE: &str = "Hi {name}, your progress since last time: {changes}. Keep it up!";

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

/// Whole calendar days, in local time, from `today` to the day the membership ends.
fn days_left(end: DateTime<Utc>, today: NaiveDate) -> i64 {
    (end.with_timezone(&Local).date_naive() - today).num_days()
}

fn renewal_message(template: Option<&str>, m: &MemberRenewalRecord, days: i64) -> String {
    let service = m.service_name.as_deref().filter(|s| !s.trim().is_empty()).unwrap_or("our services");
    let expiry = m.subscription_end_date.with_timezone(&Local).format("%B %d, %Y").to_string();
    format_template(
        template,
        DEFAULT_RENEWAL_TEMPLATE,
        &[
            ("name", m.full_name.trim()),
            ("expiry_date", &expiry),
            ("days_left", &days.to_string()),
            ("service", service),
        ],
    )
}

pub async fn sms_renewal_candidates(
    repo: &RepositoryContext,
    reminder_days_list: Option<Vec<i64>>,
) -> Result<Vec<RenewalCandidateDto>, SmsError> {
    // The gym-wide days (or the ones being tried out in Settings); a package with days
    // of its own uses those instead.
    let days_list = match reminder_days_list {
        Some(list) => list,
        None => parse_reminder_days(get_sms_config(&repo.pool).await?.sms_reminder_days.as_deref()),
    };
    let today = Local::now().date_naive();
    let members = crate::repository::member::list_active_members_for_renewal(&repo.pool).await?;
    Ok(members
        .into_iter()
        .filter_map(|m| {
            let remaining = days_left(m.subscription_end_date, today);
            member_reminder_days(&m, &days_list).contains(&remaining).then(|| RenewalCandidateDto {
                id: m.id,
                full_name: m.full_name,
                phone_number: m.phone_number,
                subscription_end_date: m.subscription_end_date.with_timezone(&Local).format("%Y-%m-%d").to_string(),
                remaining_days: remaining,
            })
        })
        .collect())
}

/// Sends renewal reminders to the given members, if they are still due one. Used by
/// both the manual send and the automatic run. Returns (sent, failed).
pub async fn sms_send_renewal_to_members(
    repo: &RepositoryContext,
    member_ids: Vec<i64>,
) -> Result<(usize, usize), SmsError> {
    let api_key = load_api_key(repo).await?;
    let config = get_sms_config(&repo.pool).await?;
    let days_list = parse_reminder_days(config.sms_reminder_days.as_deref());
    let today = Local::now().date_naive();
    let all = crate::repository::member::list_active_members_for_renewal(&repo.pool).await?;
    let (mut sent, mut failed) = (0usize, 0usize);
    for m in all.iter().filter(|m| member_ids.contains(&m.id)) {
        let remaining = days_left(m.subscription_end_date, today);
        let due_days = member_reminder_days(m, &days_list);
        if !due_days.is_empty() && !due_days.contains(&remaining) {
            continue;
        }
        let msg = renewal_message(config.sms_renewal_template.as_deref(), m, remaining);
        match send_and_record(repo, &api_key, &m.phone_number, &msg, Some(m.id), None, None).await {
            Ok(_) => sent += 1,
            Err(SmsError::Database(e)) => return Err(SmsError::Database(e)),
            Err(e) => {
                log::warn!("[SMS] renewal reminder to member {} failed: {}", m.id, e);
                failed += 1
            }
        }
        tokio::time::sleep(BATCH_PAUSE).await;
    }
    Ok((sent, failed))
}

fn require_enabled(enabled: i64, what: &str) -> Result<(), SmsError> {
    if enabled == 0 {
        return Err(SmsError::Config(format!("{} SMS is turned off in Settings → SMS", what)));
    }
    Ok(())
}

/// Send welcome SMS on member registration. Placeholder: {name}.
pub async fn sms_send_registration_welcome(
    repo: &RepositoryContext,
    member_id: i64,
) -> Result<SmsMessageRecord, SmsError> {
    let config = get_sms_config(&repo.pool).await?;
    require_enabled(config.sms_welcome_enabled, "Welcome")?;
    let member = crate::repository::member::get_member_by_id(&repo.pool, member_id)
        .await
        .map_err(|e| SmsError::Database(e.to_string()))?;
    let msg = format_template(
        config.sms_registration_template.as_deref(),
        DEFAULT_REGISTRATION_TEMPLATE,
        &[("name", member.full_name.trim())],
    );
    sms_send_single(repo, member.phone_number, msg, Some(member_id)).await
}

/// Send thank-you SMS when member renews (subscription extended). Placeholders: {name}, {service}.
pub async fn sms_send_renewal_thank_you(
    repo: &RepositoryContext,
    member_id: i64,
) -> Result<SmsMessageRecord, SmsError> {
    let config = get_sms_config(&repo.pool).await?;
    require_enabled(config.sms_thank_you_enabled, "Thank-you")?;
    let member = crate::repository::member::get_member_by_id(&repo.pool, member_id)
        .await
        .map_err(|e| SmsError::Database(e.to_string()))?;
    let service_name = match member.service_id {
        Some(sid) => {
            let row: Option<(String,)> = sqlx::query_as("SELECT name FROM service WHERE id = ?")
                .bind(sid)
                .fetch_optional(&repo.pool)
                .await?;
            row.map(|r| r.0).unwrap_or_default()
        }
        None => String::new(),
    };
    let service = if service_name.trim().is_empty() { "our services".to_string() } else { service_name };
    let msg = format_template(
        config.sms_renewal_thank_you_template.as_deref(),
        DEFAULT_RENEWAL_THANK_YOU_TEMPLATE,
        &[("name", member.full_name.trim()), ("service", &service)],
    );
    sms_send_single(repo, member.phone_number, msg, Some(member_id)).await
}

/// Convert lbs to kg.
fn lbs_to_kg(lbs: f64) -> f64 {
    lbs * 0.453592
}

/// "prev->curr" with plain characters ("n/a" when missing): any non-GSM character,
/// such as an arrow or a long dash, would make the whole SMS cost Unicode rates.
fn format_metric_change(prev: Option<f64>, curr: Option<f64>, fmt: &(dyn Fn(f64) -> String + Sync)) -> String {
    let p = prev.map(fmt).unwrap_or_else(|| "n/a".into());
    let c = curr.map(fmt).unwrap_or_else(|| "n/a".into());
    format!("{}->{}", p, c)
}

/// One metric of the progress SMS: label, previous and current value, formatter.
struct Metric<'a> {
    key: &'a str,
    label: &'a str,
    prev: Option<f64>,
    curr: Option<f64>,
    fmt: &'a (dyn Fn(f64) -> String + Sync),
}

/// Only the metrics measured both times whose shown value changed, e.g.
/// "Weight 74.0->71.0kg, Body fat 18.0->15.0%"; "no change" when none did.
fn changes_summary(metrics: &[Metric]) -> String {
    let parts: Vec<String> = metrics
        .iter()
        .filter_map(|m| {
            let (p, c) = ((m.fmt)(m.prev?), (m.fmt)(m.curr?));
            (p != c).then(|| format!("{} {}->{}", m.label, p, c))
        })
        .collect();
    if parts.is_empty() {
        "no change".into()
    } else {
        parts.join(", ")
    }
}

/// Send measurement progress SMS showing change from previous to current measurement.
pub async fn sms_send_measurement_progress(
    repo: &RepositoryContext,
    member_id: i64,
) -> Result<SmsMessageRecord, SmsError> {
    let config = get_sms_config(&repo.pool).await?;
    require_enabled(config.sms_progress_enabled, "Progress")?;
    let history = crate::repository::health_metrics::get_health_metric_history_by_member(
        &repo.pool,
        member_id,
        Some(2),
        Some(0),
    )
    .await
    .map_err(|e| SmsError::Database(e.to_string()))?;
    let curr = history
        .get(0)
        .ok_or_else(|| SmsError::Config("No current measurement found for progress SMS".into()))?;
    let prev = history
        .get(1)
        .ok_or_else(|| SmsError::Config("No previous measurement found for progress SMS".into()))?;
    let member = crate::repository::member::get_member_by_id(&repo.pool, member_id)
        .await
        .map_err(|e| SmsError::Database(e.to_string()))?;

    let kg = |v: f64| format!("{:.1}kg", v);
    let one = |v: f64| format!("{:.1}", v);
    let pct = |v: f64| format!("{:.1}%", v);
    let whole = |v: f64| format!("{:.0}", v);
    let kcal = |v: f64| format!("{:.0}kcal", v);
    let metrics = [
        Metric { key: "weight_change", label: "Weight", prev: prev.weight.map(lbs_to_kg), curr: curr.weight.map(lbs_to_kg), fmt: &kg },
        Metric { key: "bmi_change", label: "BMI", prev: prev.bmi, curr: curr.bmi, fmt: &one },
        Metric { key: "body_fat_change", label: "Body fat", prev: prev.body_fat_percent, curr: curr.body_fat_percent, fmt: &pct },
        Metric { key: "muscle_mass_change", label: "Muscle", prev: prev.muscle_mass.map(lbs_to_kg), curr: curr.muscle_mass.map(lbs_to_kg), fmt: &kg },
        Metric { key: "visceral_fat_change", label: "Visceral fat", prev: prev.visceral_fat.map(|v| v as f64), curr: curr.visceral_fat.map(|v| v as f64), fmt: &whole },
        Metric { key: "bmr_change", label: "BMR", prev: prev.bmr.map(|v| v as f64), curr: curr.bmr.map(|v| v as f64), fmt: &kcal },
        Metric { key: "protein_change", label: "Protein", prev: prev.protein_percent, curr: curr.protein_percent, fmt: &pct },
        Metric { key: "subcutaneous_fat_change", label: "Subcutaneous fat", prev: prev.subcutaneous_fat_percent, curr: curr.subcutaneous_fat_percent, fmt: &pct },
    ];
    let changes = changes_summary(&metrics);
    let each: Vec<(String, String)> = metrics
        .iter()
        .map(|m| (m.key.to_string(), format_metric_change(m.prev, m.curr, m.fmt)))
        .collect();
    let mut replacements: Vec<(&str, &str)> = vec![("name", member.full_name.trim()), ("changes", &changes)];
    replacements.extend(each.iter().map(|(k, v)| (k.as_str(), v.as_str())));
    let msg = format_template(
        config.sms_measurement_progress_template.as_deref(),
        DEFAULT_MEASUREMENT_PROGRESS_TEMPLATE,
        &replacements,
    );
    sms_send_single(repo, member.phone_number, msg, Some(member_id)).await
}

/// Runs the automatic renewal reminders if they are on and today's run has not happened.
/// A run counts as done once anything was sent or nobody qualified; if every message
/// failed (no internet, no credit), it is tried again at the next check.
pub async fn run_due_renewal(repo: &RepositoryContext) -> Result<(), SmsError> {
    let now = Local::now();
    if now.hour() < RUN_FROM_HOUR {
        return Ok(());
    }
    let config = get_sms_config(&repo.pool).await?;
    if config.sms_auto_send_enabled == 0 {
        return Ok(());
    }
    let today = now.date_naive();
    let ran_today = config
        .sms_renewal_last_run
        .as_deref()
        .and_then(|s| NaiveDate::parse_from_str(s, "%Y-%m-%d").ok())
        .map_or(false, |last| last >= today);
    if ran_today {
        return Ok(());
    }
    let days_list = parse_reminder_days(config.sms_reminder_days.as_deref());
    let ids: Vec<i64> = sms_renewal_candidates(repo, Some(days_list)).await?.into_iter().map(|c| c.id).collect();
    let (sent, failed) = if ids.is_empty() { (0, 0) } else { sms_send_renewal_to_members(repo, ids).await? };
    log::info!("[SMS] Renewal reminders: {} sent, {} failed", sent, failed);
    if sent > 0 || failed == 0 {
        set_renewal_last_run(&repo.pool, &today.format("%Y-%m-%d").to_string()).await?;
    }
    Ok(())
}

/// Checks every few minutes while the app is open: renewal reminders when due, then
/// the delivery of recent messages.
pub async fn run_sms_scheduler_loop(repo: RepositoryContext) {
    loop {
        if let Err(e) = run_due_renewal(&repo).await {
            log::error!("[SMS] Renewal reminders failed: {}", e);
        }
        match refresh_delivery_statuses(&repo).await {
            Ok(n) if n > 0 => log::debug!("[SMS] Refreshed {} delivery status(es)", n),
            Ok(_) | Err(SmsError::Config(_)) => {}
            Err(e) => log::warn!("[SMS] Delivery status refresh failed: {}", e),
        }
        tokio::time::sleep(Duration::from_secs(CHECK_EVERY_SECS)).await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeZone;

    #[test]
    fn phone_numbers_become_2519_or_are_refused() {
        for ok in ["0911234567", "911234567", "251911234567", "+251 91-123-4567", "(0911) 234 567"] {
            assert_eq!(normalize_phone(ok).as_deref(), Ok("251911234567"), "{}", ok);
        }
        assert!(normalize_phone("0711234567").unwrap_err().contains("Safaricom"));
        assert!(normalize_phone("+251711234567").unwrap_err().contains("Safaricom"));
        for bad in ["", "12345", "0111234567", "09112345678"] {
            assert!(normalize_phone(bad).is_err(), "{}", bad);
        }
    }

    #[test]
    fn a_package_with_its_own_reminder_days_uses_them_and_the_rest_use_the_gym_wide_ones() {
        let member = |days: Option<&str>| MemberRenewalRecord {
            id: 1,
            full_name: "Abebe".into(),
            phone_number: "0911234567".into(),
            subscription_end_date: Utc::now(),
            service_name: Some("Plan".into()),
            service_reminder_days: days.map(str::to_string),
        };
        let gym_wide = [3, 1];
        assert_eq!(member_reminder_days(&member(Some("[30,7]")), &gym_wide), vec![30, 7], "yearly: its own");
        assert_eq!(member_reminder_days(&member(None), &gym_wide), vec![3, 1], "no days of its own");
        assert_eq!(member_reminder_days(&member(Some("[]")), &gym_wide), vec![3, 1], "an empty list is none");
        assert_eq!(member_reminder_days(&member(Some("not json")), &gym_wide), vec![3, 1], "unreadable is none");
    }

    #[test]
    fn reminder_days_are_kept_in_range_sorted_and_once() {
        assert_eq!(clean_reminder_days(vec![30, 7, 30, 0]).unwrap(), vec![0, 7, 30]);
        assert_eq!(clean_reminder_days(vec![90]).unwrap(), vec![90], "three months is allowed");
        assert!(clean_reminder_days(vec![91]).is_err());
        assert!(clean_reminder_days(vec![-1]).is_err());
    }

    #[test]
    fn package_reminder_days_are_stored_per_package_and_cleared_back_to_the_gym_wide_ones() {
        tauri::async_runtime::block_on(async {
            let pool = crate::db::test_pool().await;
            let repo = RepositoryContext { pool: pool.clone() };
            sqlx::query(
                "INSERT INTO service (id, name, period, price, category, usage_type, status)
                 VALUES (1, 'Monthly', 30, 1000, 'gym', 'unlimited', 'active'),
                        (2, 'Yearly', 365, 10000, 'gym', 'unlimited', 'active')",
            )
            .execute(&pool)
            .await
            .unwrap();
            let yearly = sms_service_reminder_days_set(&repo, 2, Some(vec![7, 30])).await.unwrap();
            assert_eq!(yearly.reminder_days, Some(vec![7, 30]));
            let all = sms_service_reminder_days_list(&repo).await.unwrap();
            assert_eq!(all.iter().find(|s| s.service_id == 1).unwrap().reminder_days, None, "monthly untouched");
            let cleared = sms_service_reminder_days_set(&repo, 2, Some(vec![])).await.unwrap();
            assert_eq!(cleared.reminder_days, None, "back to the gym-wide days");
            assert!(sms_service_reminder_days_set(&repo, 99, Some(vec![3])).await.is_err(), "no such package");
            assert!(sms_service_reminder_days_set(&repo, 1, Some(vec![120])).await.is_err(), "too far ahead");
        });
    }

    #[test]
    fn errors_are_explained() {
        let out = r#"{"error_message": "You don't have enough package to send sms please contact with system Administrator. Error Code :: 10005"}"#;
        assert!(explain_error(400, out).starts_with("Out of SMS"));
        assert!(explain_error(400, r#"{"error_message": "x Error Code :: 10007"}"#).contains("verified"));
        assert_eq!(explain_error(400, r#"{"msisdn": "msisdn is mandatory"}"#), "msisdn is mandatory");
        assert!(explain_error(401, "").contains("API key"));
        assert!(explain_error(503, "").contains("HTTP 503"));
        assert_eq!(map_status("DELIVERED"), "delivered");
        assert_eq!(map_status("ACCEPTED"), "queued");
        assert_eq!(map_status("UNDELIVERED"), "failed");
    }

    #[test]
    fn days_left_counts_local_calendar_days() {
        let today = NaiveDate::from_ymd_opt(2026, 10, 23).unwrap();
        // Ends at noon local three days on: three days left at any hour today.
        let end = Local.with_ymd_and_hms(2026, 10, 26, 12, 0, 0).unwrap().with_timezone(&Utc);
        assert_eq!(days_left(end, today), 3);
        let end = Local.with_ymd_and_hms(2026, 10, 23, 23, 0, 0).unwrap().with_timezone(&Utc);
        assert_eq!(days_left(end, today), 0);
    }

    #[test]
    fn progress_lists_only_what_changed_in_plain_characters() {
        let kg = |v: f64| format!("{:.1}kg", v);
        let pct = |v: f64| format!("{:.1}%", v);
        let metrics = [
            Metric { key: "weight_change", label: "Weight", prev: Some(74.0), curr: Some(71.0), fmt: &kg },
            Metric { key: "body_fat_change", label: "Body fat", prev: Some(18.0), curr: Some(18.0), fmt: &pct },
            Metric { key: "protein_change", label: "Protein", prev: None, curr: Some(16.0), fmt: &pct },
        ];
        let s = changes_summary(&metrics);
        assert_eq!(s, "Weight 74.0kg->71.0kg");
        assert!(s.is_ascii());
        assert_eq!(format_metric_change(None, Some(16.0), &pct), "n/a->16.0%");
        assert_eq!(changes_summary(&metrics[1..]), "no change");
    }
}
