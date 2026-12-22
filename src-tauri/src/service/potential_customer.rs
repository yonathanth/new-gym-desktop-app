use serde::{Serialize, Deserialize};
use chrono::{DateTime, Utc};
use sqlx::SqlitePool;
use crate::repository::{self as repo, RepositoryContext};

#[derive(Debug, thiserror::Error, Serialize)]
pub enum PotentialCustomerError {
    #[error("validation_failed: {0}")]
    Validation(String),
    #[error("not_found")]
    NotFound,
    #[error("database_error")]
    Database,
    #[error("network_error: {0}")]
    Network(String),
    #[error("sync_disabled")]
    SyncDisabled,
}

impl From<sqlx::Error> for PotentialCustomerError {
    fn from(e: sqlx::Error) -> Self {
        match e {
            sqlx::Error::RowNotFound => PotentialCustomerError::NotFound,
            _ => PotentialCustomerError::Database,
        }
    }
}

#[derive(Debug, Serialize, Clone)]
pub struct PotentialCustomerDto {
    pub id: i64,
    pub cloud_id: i64,
    pub full_name: String,
    pub phone_number: String,
    pub email: Option<String>,
    pub registered_at: String,
    pub status: String,
    pub converted_at: Option<String>,
    pub converted_to_member_id: Option<i64>,
    pub service_id: Option<i64>,
    pub notes: Option<String>,
    pub age: Option<i64>,
    pub height: Option<String>,
    pub telegram_username: Option<String>,
    pub remark: Option<String>,
    pub objective: Option<String>,
    /// "local" when added at the desk, "cloud" when it came from the website.
    pub source: String,
    /// SMS sent to them that did not fail, and when the last went out (ISO, UTC).
    pub sms_count: i64,
    pub last_sms_at: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct PotentialCustomerListParams {
    #[serde(flatten)]
    pub filter: repo::potential_customer::LeadFilter,
    pub limit: Option<i64>,
    pub offset: Option<i64>,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct CloudPotentialCustomer {
    pub id: i64,
    #[serde(rename = "fullName")]
    pub full_name: String,
    #[serde(rename = "phoneNumber")]
    pub phone_number: String,
    pub email: Option<String>,
    #[serde(rename = "registeredAt")]
    pub registered_at: String,
    pub status: String,
    #[serde(rename = "convertedAt")]
    pub converted_at: Option<String>,
    #[serde(rename = "convertedToMemberId")]
    pub converted_to_member_id: Option<i64>,
    #[serde(rename = "serviceId")]
    pub service_id: Option<i64>,
    pub notes: Option<String>,
    pub age: Option<i64>,
    pub height: Option<String>,
    #[serde(rename = "telegramUsername")]
    pub telegram_username: Option<String>,
    pub remark: Option<String>,
    pub objective: Option<String>,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct CloudPotentialCustomerResponse {
    pub data: Vec<CloudPotentialCustomer>,
    pub total: i64,
}

pub async fn fetch_from_cloud(
    repo_ctx: &RepositoryContext,
) -> Result<Vec<CloudPotentialCustomer>, PotentialCustomerError> {
    // Get sync config to check if enabled and get API URL/key
    let config = crate::service::sync::get_sync_config(&repo_ctx).await
        .map_err(|e| match e {
            crate::service::sync::SyncError::SyncDisabled => PotentialCustomerError::SyncDisabled,
            _ => PotentialCustomerError::Network(format!("Failed to get sync config: {}", e)),
        })?;

    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(30))
        .build()
        .map_err(|e| PotentialCustomerError::Network(format!("Failed to create HTTP client: {}", e)))?;

    // Same URL rule as the sync: the configured URL may already end in `/api`.
    let url = crate::service::sync::sync_api_url(&config.api_url, "potential-customers?status=pending");
    log::debug!("Fetching potential customers from: {}", url);

    let response = client
        .get(&url)
        .header("Authorization", format!("Bearer {}", config.api_key))
        .header("X-API-Key", &config.api_key)
        .send()
        .await
        .map_err(|e| PotentialCustomerError::Network(format!("Network request failed: {}", e)))?;

    let status = response.status();
    if !status.is_success() {
        let error_text = response.text().await.unwrap_or_else(|_| "Unknown error".to_string());
        return Err(PotentialCustomerError::Network(format!(
            "API returned status {}: {}",
            status.as_u16(),
            error_text
        )));
    }

    let result: CloudPotentialCustomerResponse = response
        .json()
        .await
        .map_err(|e| PotentialCustomerError::Network(format!("Failed to parse response: {}", e)))?;

    log::info!("[PC-FETCH] Successfully fetched {} potential customers from cloud", result.data.len());
    for (idx, customer) in result.data.iter().enumerate() {
        log::info!("[PC-FETCH] Customer {}: cloud_id={}, name='{}', service_id={:?}", 
            idx, customer.id, customer.full_name, customer.service_id);
    }

    Ok(result.data)
}

pub async fn store_potential_customers(
    pool: &SqlitePool,
    customers: Vec<CloudPotentialCustomer>,
) -> Result<usize, PotentialCustomerError> {
    log::info!("[PC-STORE] Starting to store {} potential customers", customers.len());
    let mut stored_count = 0;
    let now = Utc::now();

    for (idx, customer) in customers.into_iter().enumerate() {
        log::debug!("[PC-STORE] Processing customer {}: cloud_id={}, name='{}', service_id={:?}", 
            idx, customer.id, customer.full_name, customer.service_id);
        
        // Check if already exists by cloud_id
        match repo::potential_customer::find_by_cloud_id(&pool, customer.id).await {
            Ok(Some(existing)) => {
                // Update existing record
                log::debug!("[PC-STORE] Customer {} already exists (local_id={}), updating...", customer.id, existing.id);
                match repo::potential_customer::update_potential_customer(
                    &pool,
                    existing.id,
                    Some(&customer.full_name),
                    Some(&customer.phone_number),
                    customer.email.as_deref(),
                    customer.notes.as_deref(),
                    customer.service_id,
                    Some(now),
                    customer.age,
                    customer.height.as_deref(),
                    customer.telegram_username.as_deref(),
                    customer.remark.as_deref(),
                    customer.objective.as_deref(),
                ).await {
                    Ok(rows_affected) => {
                        log::info!("[PC-STORE] Successfully updated customer {}: rows_affected={}", customer.id, rows_affected);
                        stored_count += 1;
                    }
                    Err(e) => {
                        log::error!("[PC-STORE] Failed to update customer {}: {:?}", customer.id, e);
                        return Err(PotentialCustomerError::Database);
                    }
                }
            }
            Ok(None) => {
                // Parse registered_at
                let registered_at = match DateTime::parse_from_rfc3339(&customer.registered_at) {
                    Ok(dt) => dt.with_timezone(&Utc),
                    Err(e) => {
                        log::error!("[PC-STORE] Failed to parse registered_at for customer {}: {}", customer.id, e);
                        return Err(PotentialCustomerError::Validation(format!("Invalid date format: {}", e)));
                    }
                };

                // Insert new record
                log::debug!("[PC-STORE] Customer {} is new, inserting...", customer.id);
                match repo::potential_customer::insert_potential_customer(
                    &pool,
                    customer.id,
                    &customer.full_name,
                    &customer.phone_number,
                    customer.email.as_deref(),
                    registered_at,
                    customer.notes.as_deref(),
                    customer.service_id,
                    customer.age,
                    customer.height.as_deref(),
                    customer.telegram_username.as_deref(),
                    customer.remark.as_deref(),
                    customer.objective.as_deref(),
                ).await {
                    Ok(record) => {
                        log::info!("[PC-STORE] Successfully inserted customer {}: local_id={}", customer.id, record.id);
                        stored_count += 1;
                    }
                    Err(e) => {
                        log::error!("[PC-STORE] Failed to insert customer {}: {:?}", customer.id, e);
                        return Err(PotentialCustomerError::Database);
                    }
                }
            }
            Err(e) => {
                log::error!("[PC-STORE] Database error checking if customer exists: {:?}", e);
                return Err(PotentialCustomerError::Database);
            }
        }
    }

    log::info!("[PC-STORE] Completed storing potential customers: stored_count={}", stored_count);
    Ok(stored_count)
}

pub async fn list_potential_customers(
    repo_ctx: &RepositoryContext,
    params: PotentialCustomerListParams,
) -> Result<Vec<PotentialCustomerDto>, PotentialCustomerError> {
    let rows = repo::potential_customer::list_potential_customers(
        &repo_ctx.pool,
        &params.filter,
        params.limit,
        params.offset,
    )
    .await?;

    let mut items = Vec::new();
    for row in rows {
        items.push(PotentialCustomerDto {
            id: row.id,
            cloud_id: row.cloud_id,
            full_name: row.full_name,
            phone_number: row.phone_number,
            email: row.email,
            registered_at: row.registered_at.to_rfc3339(),
            status: row.status,
            converted_at: row.converted_at.map(|d| d.to_rfc3339()),
            converted_to_member_id: row.converted_to_member_id,
            service_id: row.service_id,
            notes: row.notes,
            age: row.age,
            height: row.height.clone(),
            telegram_username: row.telegram_username.clone(),
            remark: row.remark.clone(),
            objective: row.objective.clone(),
            source: source_of(row.cloud_id),
            sms_count: 0,
            last_sms_at: None,
        });
    }

    // How often each was texted, so staff do not text someone twice by accident.
    let ids: Vec<i64> = items.iter().map(|p| p.id).collect();
    let stats = crate::service::sms_prospects::contact_stats(&repo_ctx.pool, &ids).await?;
    for p in items.iter_mut() {
        if let Some((count, last)) = stats.get(&p.id) {
            p.sms_count = *count;
            p.last_sms_at = last.clone();
        }
    }

    Ok(items)
}

/// Local leads carry a negative `cloud_id`; the website's ids are positive.
fn source_of(cloud_id: i64) -> String {
    if cloud_id < 0 { "local".into() } else { "cloud".into() }
}

#[derive(Debug, Deserialize)]
pub struct ConvertToMemberInput {
    pub potential_customer_id: i64,
    pub service_id: i64,
    pub subscription_start_date: Option<String>,
    pub payment_method_id: Option<i64>,
    pub status: Option<String>,
    pub goals: Option<String>,
    pub blood_type: Option<String>,
    pub fingerprint_template: Option<Vec<u8>>,
    pub date_of_birth: Option<String>,
    pub gender: Option<String>,
    pub registration_fee_amount: Option<f64>,
    pub includes_trainer: Option<bool>,
    pub trainer_add_on_amount: Option<f64>,
    /// Books the income even when the converted member is only pending.
    ///
    /// A lead who pays on the day they sign up used to go unrecorded until someone
    /// activated them, putting the money in the wrong day and often the wrong month.
    pub record_payment: Option<bool>,
    pub age: Option<i64>,
    pub height: Option<String>,
    pub telegram_username: Option<String>,
    pub remark: Option<String>,
    pub objective: Option<String>,
    /// How they heard about the gym.
    #[serde(default)]
    pub heard_from: Option<String>,
}

pub async fn convert_to_member(
    repo_ctx: &RepositoryContext,
    input: ConvertToMemberInput,
) -> Result<repo::member::MemberRecord, PotentialCustomerError> {
    // Get potential customer
    let potential_customer = repo::potential_customer::find_by_id(
        &repo_ctx.pool,
        input.potential_customer_id,
    )
    .await?
    .ok_or(PotentialCustomerError::NotFound)?;

    if potential_customer.status == "converted" {
        return Err(PotentialCustomerError::Validation(
            "Potential customer already converted".to_string(),
        ));
    }

    if let Some(fee) = input.registration_fee_amount {
        if fee < 0.0 {
            return Err(PotentialCustomerError::Validation(
                "registration_fee_amount must be non-negative".to_string(),
            ));
        }
    }
    if let Some(a) = input.trainer_add_on_amount {
        if a < 0.0 || !a.is_finite() {
            return Err(PotentialCustomerError::Validation(
                "trainer_add_on_amount must be a non-negative finite number".to_string(),
            ));
        }
    }

    // Determine start date - support both ISO 8601 date and RFC3339 datetime
    let start_date = if let Some(date_str) = input.subscription_start_date {
        let dt = if date_str.len() == 10 && date_str.chars().filter(|c| *c == '-').count() == 2 {
            // ISO 8601 date format (YYYY-MM-DD) - add time at midnight UTC
            DateTime::parse_from_rfc3339(&format!("{}T00:00:00Z", date_str))
                .map_err(|e| PotentialCustomerError::Validation(format!("Invalid date format: {}", e)))?
                .with_timezone(&Utc)
        } else {
            // RFC3339 datetime format
            DateTime::parse_from_rfc3339(&date_str)
                .map_err(|e| PotentialCustomerError::Validation(format!("Invalid date format: {}", e)))?
                .with_timezone(&Utc)
        };
        dt
    } else {
        Utc::now()
    };

    // Create member
    let goals = input
        .goals
        .as_deref()
        .map(|s| s.trim())
        .filter(|s| !s.is_empty());
    let blood_type = input
        .blood_type
        .as_deref()
        .map(|s| s.trim())
        .filter(|s| !s.is_empty());
    let fingerprint_template = input.fingerprint_template.as_deref();
    let status_str = input.status.as_deref().unwrap_or("pending");

    let age = input.age.or(potential_customer.age);
    let height = input
        .height
        .as_deref()
        .map(|s| s.trim())
        .filter(|s| !s.is_empty())
        .or_else(|| potential_customer.height.as_deref());
    let telegram_username = input
        .telegram_username
        .as_deref()
        .map(|s| s.trim())
        .filter(|s| !s.is_empty())
        .or_else(|| potential_customer.telegram_username.as_deref());
    let remark = input
        .remark
        .as_deref()
        .map(|s| s.trim())
        .filter(|s| !s.is_empty())
        .or_else(|| potential_customer.remark.as_deref());
    let objective = input
        .objective
        .as_deref()
        .map(|s| s.trim())
        .filter(|s| !s.is_empty())
        .or_else(|| potential_customer.objective.as_deref());

    let mut member = repo::member::insert_member(
        &repo_ctx.pool,
        &potential_customer.full_name,
        &potential_customer.phone_number,
        potential_customer.email.as_deref(),
        None, // profile_image_url
        fingerprint_template,
        input.service_id,
        status_str,
        Some(start_date),
        goals,
        blood_type,
        age,
        height,
        telegram_username,
        remark,
        objective,
        input.heard_from.as_deref().map(|s| s.trim()).filter(|s| !s.is_empty()),
    )
    .await?;

    // Update date_of_birth and gender if provided
    if input.date_of_birth.is_some() || input.gender.is_some() {
        let dob_opt: Option<DateTime<Utc>> = input.date_of_birth.as_ref().and_then(|s| {
            let s = s.trim();
            if s.is_empty() {
                return None;
            }
            let dt_str = if s.len() == 10 {
                format!("{}T00:00:00Z", s)
            } else {
                s.to_string()
            };
            DateTime::parse_from_rfc3339(&dt_str)
                .ok()
                .map(|dt| dt.with_timezone(&Utc))
        });
        let gender_opt = input
            .gender
            .as_deref()
            .map(|s| s.trim())
            .filter(|s| !s.is_empty());
        if dob_opt.is_some() || gender_opt.is_some() {
            sqlx::query(
                "UPDATE member SET date_of_birth = ?, gender = ? WHERE id = ?"
            )
            .bind(dob_opt)
            .bind(gender_opt)
            .bind(member.id)
            .execute(&repo_ctx.pool)
            .await?;
        }
        member = repo::member::get_member_by_id(&repo_ctx.pool, member.id).await?;
    }

    // Book the income when the member starts active, or when the desk says they have
    // paid even though they are only pending. If it cannot be recorded the new member
    // is removed again and the prospect stays a prospect.
    let record_payment = input.record_payment.unwrap_or(status_str == "active");
    if record_payment {
        let charges = crate::service::member::RegistrationCharges {
            payment_method_id: input.payment_method_id,
            discount: None,
            registration_fee: input.registration_fee_amount,
            trainer_amount: input.trainer_add_on_amount,
            includes_trainer: input.includes_trainer,
        };
        let booked = match crate::service::member::registration_payments(repo_ctx, &member, &charges).await {
            Ok(payments) => crate::service::financial::book_payments(repo_ctx, payments)
                .await
                .map_err(|e| crate::service::financial::payment_failed_message(&e)),
            Err(msg) => Err(msg),
        };
        match booked {
            Ok(txs) => crate::service::member::link_period_payment(repo_ctx, member.id, &txs).await,
            Err(msg) => {
                let _ = repo::member::delete_member(&repo_ctx.pool, member.id).await;
                return Err(PotentialCustomerError::Validation(msg));
            }
        }
    }

    // If fingerprint was provided, notify sidecar to add this single template
    if let Some(template) = member.fingerprint_template.as_ref() {
        crate::service::FingerprintManagerHandle::add_single_template(
            member.id,
            template,
        );
    }

    // Mark potential customer as converted
    repo::potential_customer::mark_as_converted(
        &repo_ctx.pool,
        input.potential_customer_id,
        member.id,
    )
    .await?;

    // Check member status (auto-inactivate if needed)
    let _ = crate::service::status::check_single_member_status(repo_ctx, None, member.id).await;

    // Re-fetch member to get potentially updated status
    let updated_member = repo::member::get_member_by_id(&repo_ctx.pool, member.id).await?;

    // Mark member for sync
    let _ = crate::service::sync::mark_for_sync(&repo_ctx.pool, "member", updated_member.id).await;

    Ok(updated_member)
}

pub async fn delete_potential_customer(
    repo_ctx: &RepositoryContext,
    id: i64,
) -> Result<(), PotentialCustomerError> {
    let affected = repo::potential_customer::delete_potential_customer(&repo_ctx.pool, id).await?;
    if affected == 0 {
        return Err(PotentialCustomerError::NotFound);
    }
    Ok(())
}

// Background sync manager for potential customers
pub struct PotentialCustomerSyncManager {
    repo_ctx: RepositoryContext,
}

impl PotentialCustomerSyncManager {
    pub fn new(repo_ctx: RepositoryContext) -> Self {
        Self { repo_ctx }
    }

    pub fn start_background_fetch(&self) {
        let repo_ctx = self.repo_ctx.clone();
        tauri::async_runtime::spawn(async move {
            let mut interval = tokio::time::interval(tokio::time::Duration::from_secs(300)); // 5 minutes

            loop {
                interval.tick().await;

                // Check if sync is enabled
                let _config = match crate::service::sync::get_sync_config(&repo_ctx).await {
                    Ok(c) => c,
                    Err(crate::service::sync::SyncError::SyncDisabled) => {
                        log::debug!("Background potential customer fetch skipped: sync is disabled");
                        continue;
                    }
                    Err(e) => {
                        log::warn!("Background potential customer fetch skipped: {}", e);
                        continue;
                    }
                };

                // Check internet connectivity
                if !Self::check_internet().await {
                    log::debug!("Background potential customer fetch skipped: no internet connection");
                    continue;
                }

                log::info!("Starting background potential customer fetch");
                match fetch_from_cloud(&repo_ctx).await {
                    Ok(customers) => {
                        if !customers.is_empty() {
                            match store_potential_customers(&repo_ctx.pool, customers).await {
                                Ok(count) => {
                                    log::info!("Background potential customer fetch successful: {} customers stored/updated", count);
                                }
                                Err(e) => {
                                    log::error!("Background potential customer fetch failed to store: {}", e);
                                }
                            }
                        } else {
                            log::debug!("Background potential customer fetch: no new customers");
                        }
                    }
                    Err(e) => {
                        log::error!("Background potential customer fetch failed: {}", e);
                    }
                }
            }
        });
    }

    async fn check_internet() -> bool {
        tokio::time::timeout(
            tokio::time::Duration::from_secs(3),
            reqwest::get("https://www.google.com"),
        )
        .await
        .is_ok()
    }
}


/// A lead typed in at the desk rather than fetched from the website.
#[derive(Debug, Deserialize)]
pub struct LocalLeadInput {
    pub full_name: String,
    pub phone_number: String,
    pub email: Option<String>,
    pub service_id: Option<i64>,
    pub notes: Option<String>,
    pub age: Option<i64>,
    pub height: Option<String>,
    pub telegram_username: Option<String>,
    pub remark: Option<String>,
    pub objective: Option<String>,
}

fn clean(s: &Option<String>) -> Option<&str> {
    s.as_deref().map(str::trim).filter(|v| !v.is_empty())
}

fn validate_lead(input: &LocalLeadInput) -> Result<(), PotentialCustomerError> {
    if input.full_name.trim().is_empty() {
        return Err(PotentialCustomerError::Validation("Name is required".into()));
    }
    if input.phone_number.trim().is_empty() {
        return Err(PotentialCustomerError::Validation("Phone number is required".into()));
    }
    if let Some(a) = input.age {
        if !(1..=120).contains(&a) {
            return Err(PotentialCustomerError::Validation("Age must be between 1 and 120".into()));
        }
    }
    Ok(())
}

/// Adds a lead from the desk. Local leads get a negative `cloud_id` so they never
/// collide with the website's ids, which are positive; a cloud fetch upserts by
/// `cloud_id` and so leaves them alone.
pub async fn create_local(
    repo_ctx: &RepositoryContext,
    input: LocalLeadInput,
) -> Result<PotentialCustomerDto, PotentialCustomerError> {
    validate_lead(&input)?;
    let phone = input.phone_number.trim();
    let (dupes,): (i64,) = sqlx::query_as(
        "SELECT COUNT(*) FROM potential_customer WHERE phone_number = ? AND status = 'pending'",
    )
    .bind(phone)
    .fetch_one(&repo_ctx.pool)
    .await?;
    if dupes > 0 {
        return Err(PotentialCustomerError::Validation(
            "A lead with this phone number is already waiting in the list".into(),
        ));
    }
    let (next_local,): (i64,) = sqlx::query_as(
        "SELECT COALESCE(MIN(cloud_id), 0) - 1 FROM potential_customer WHERE cloud_id < 0",
    )
    .fetch_one(&repo_ctx.pool)
    .await?;
    let record = repo::potential_customer::insert_potential_customer(
        &repo_ctx.pool,
        next_local,
        input.full_name.trim(),
        phone,
        clean(&input.email),
        Utc::now(),
        clean(&input.notes),
        input.service_id,
        input.age,
        clean(&input.height),
        clean(&input.telegram_username),
        clean(&input.remark),
        clean(&input.objective),
    )
    .await?;
    get_one(repo_ctx, record.id).await
}

/// Edits a lead's details. Converted leads are history and stay as they were.
pub async fn update_lead(
    repo_ctx: &RepositoryContext,
    id: i64,
    input: LocalLeadInput,
) -> Result<PotentialCustomerDto, PotentialCustomerError> {
    validate_lead(&input)?;
    let existing = repo::potential_customer::find_by_id(&repo_ctx.pool, id)
        .await?
        .ok_or(PotentialCustomerError::NotFound)?;
    if existing.status == "converted" {
        return Err(PotentialCustomerError::Validation("This lead is already a member".into()));
    }
    sqlx::query(
        "UPDATE potential_customer SET full_name = ?, phone_number = ?, email = ?, service_id = ?, notes = ?, \
                age = ?, height = ?, telegram_username = ?, remark = ?, objective = ?, updated_at = CURRENT_TIMESTAMP \
          WHERE id = ?",
    )
    .bind(input.full_name.trim())
    .bind(input.phone_number.trim())
    .bind(clean(&input.email))
    .bind(input.service_id)
    .bind(clean(&input.notes))
    .bind(input.age)
    .bind(clean(&input.height))
    .bind(clean(&input.telegram_username))
    .bind(clean(&input.remark))
    .bind(clean(&input.objective))
    .bind(id)
    .execute(&repo_ctx.pool)
    .await?;
    get_one(repo_ctx, id).await
}

/// Moves a lead between waiting ("pending") and not interested ("ignored").
pub async fn set_status(
    repo_ctx: &RepositoryContext,
    id: i64,
    status: &str,
) -> Result<PotentialCustomerDto, PotentialCustomerError> {
    if status != "pending" && status != "ignored" {
        return Err(PotentialCustomerError::Validation("Status must be pending or ignored".into()));
    }
    let affected = sqlx::query(
        "UPDATE potential_customer SET status = ?, updated_at = CURRENT_TIMESTAMP WHERE id = ? AND status <> 'converted'",
    )
    .bind(status)
    .bind(id)
    .execute(&repo_ctx.pool)
    .await?
    .rows_affected();
    if affected == 0 {
        return Err(PotentialCustomerError::Validation("Lead not found or already a member".into()));
    }
    get_one(repo_ctx, id).await
}

async fn get_one(repo_ctx: &RepositoryContext, id: i64) -> Result<PotentialCustomerDto, PotentialCustomerError> {
    let row = repo::potential_customer::find_by_id(&repo_ctx.pool, id)
        .await?
        .ok_or(PotentialCustomerError::NotFound)?;
    let (sms_count, last_sms_at) = crate::service::sms_prospects::contact_stats(&repo_ctx.pool, &[id])
        .await?
        .remove(&id)
        .unwrap_or((0, None));
    Ok(PotentialCustomerDto {
        id: row.id,
        cloud_id: row.cloud_id,
        full_name: row.full_name,
        phone_number: row.phone_number,
        email: row.email,
        registered_at: row.registered_at.to_rfc3339(),
        status: row.status,
        converted_at: row.converted_at.map(|d| d.to_rfc3339()),
        converted_to_member_id: row.converted_to_member_id,
        service_id: row.service_id,
        notes: row.notes,
        age: row.age,
        height: row.height,
        telegram_username: row.telegram_username,
        remark: row.remark,
        objective: row.objective,
        source: source_of(row.cloud_id),
        sms_count,
        last_sms_at,
    })
}

/// How many leads each status holds within the other filters (for the tabs and
/// summary cards), and how many match the status as well (for paging). "This week" is
/// always the last seven days, whatever the filters.
#[derive(Debug, Serialize)]
pub struct LeadCounts {
    pub all: i64,
    pub pending: i64,
    pub converted: i64,
    pub ignored: i64,
    pub local: i64,
    pub this_week: i64,
    pub matching: i64,
}

pub async fn counts(
    repo_ctx: &RepositoryContext,
    filter: &repo::potential_customer::LeadFilter,
) -> Result<LeadCounts, PotentialCustomerError> {
    let mut qb = sqlx::QueryBuilder::new(
        "SELECT COUNT(*), COALESCE(SUM(status = 'pending'), 0), COALESCE(SUM(status = 'converted'), 0), \
                COALESCE(SUM(status = 'ignored'), 0), COALESCE(SUM(cloud_id < 0), 0) \
           FROM potential_customer WHERE 1=1",
    );
    repo::potential_customer::push_lead_filter(&mut qb, filter, false);
    let (all, pending, converted, ignored, local): (i64, i64, i64, i64, i64) =
        qb.build_query_as().fetch_one(&repo_ctx.pool).await?;

    let (this_week,): (i64,) = sqlx::query_as(
        "SELECT COUNT(*) FROM potential_customer WHERE julianday(registered_at) >= julianday('now', '-7 days')",
    )
    .fetch_one(&repo_ctx.pool)
    .await?;

    let mut qb = sqlx::QueryBuilder::new("SELECT COUNT(*) FROM potential_customer WHERE 1=1");
    repo::potential_customer::push_lead_filter(&mut qb, filter, true);
    let (matching,): (i64,) = qb.build_query_as().fetch_one(&repo_ctx.pool).await?;
    Ok(LeadCounts { all, pending, converted, ignored, local, this_week, matching })
}
