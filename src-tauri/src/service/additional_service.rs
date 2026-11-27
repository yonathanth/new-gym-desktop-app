use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

use crate::repository::additional_service::{
    self as repo, AdditionalServiceRecord, MemberAdditionalSubscriptionWithJoins,
};
use crate::repository::RepositoryContext;
use crate::service::financial::{create_transaction, CreateTransactionInput};

/// Refused rather than guessed: a payment booked under a method nobody picked makes
/// the till count wrong with nothing to show why.
pub(crate) const PAYMENT_METHOD_REQUIRED: &str = "Choose how the customer paid before recording this charge.";

#[derive(Debug, thiserror::Error, Serialize)]
pub enum AdditionalServiceError {
    #[error("validation_error: {0}")]
    Validation(String),
    #[error("not_found: {0}")]
    NotFound(String),
    #[error("database_error: {0}")]
    Database(String),
    /// Something only an admin or supervisor may do.
    #[error("forbidden: {0}")]
    Forbidden(String),
}

impl From<sqlx::Error> for AdditionalServiceError {
    fn from(e: sqlx::Error) -> Self {
        AdditionalServiceError::Database(e.to_string())
    }
}

// ---------------------------------------------------------------------------
// DTOs & Inputs
// ---------------------------------------------------------------------------

#[derive(Debug, Serialize, Deserialize)]
pub struct AdditionalServiceDto {
    pub id: i64,
    pub name: String,
    pub category: String,
    pub description: Option<String>,
    pub price: f64,
    pub is_free: bool,
    pub status: String,
    pub allowed_membership_ids: Vec<i64>,
    pub color: Option<String>,
    pub created_at: String,
    pub updated_at: String,
    /// The ways this add-on is sold, each with its own period and price. Filled in by
    /// the list and get calls; `price` above is kept as the lowest active variant's
    /// price for anything that still reads a single price.
    pub variants: Vec<AdditionalServiceVariantDto>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AdditionalServiceVariantDto {
    pub id: i64,
    pub name: String,
    pub period_days: i64,
    pub price: f64,
    pub status: String,
}

impl From<repo::AdditionalServiceVariantRecord> for AdditionalServiceVariantDto {
    fn from(v: repo::AdditionalServiceVariantRecord) -> Self {
        Self { id: v.id, name: v.name, period_days: v.period_days, price: v.price, status: v.status }
    }
}

/// A variant as sent by the add-on form. `id` is present for an existing one.
#[derive(Debug, Clone, Deserialize)]
pub struct VariantInput {
    pub id: Option<i64>,
    pub name: String,
    pub period_days: i64,
    pub price: f64,
    pub status: Option<String>,
}

impl From<AdditionalServiceRecord> for AdditionalServiceDto {
    fn from(r: AdditionalServiceRecord) -> Self {
        let allowed_membership_ids: Vec<i64> = r
            .allowed_membership_ids
            .as_deref()
            .and_then(|s| serde_json::from_str(s).ok())
            .unwrap_or_default();

        Self {
            id: r.id,
            name: r.name,
            category: r.category,
            description: r.description,
            price: r.price,
            is_free: r.is_free == 1,
            status: r.status,
            allowed_membership_ids,
            color: r.color,
            created_at: r.created_at.to_rfc3339(),
            updated_at: r.updated_at.to_rfc3339(),
            variants: Vec::new(),
        }
    }
}

#[derive(Debug, Deserialize)]
pub struct CreateAdditionalServiceInput {
    pub name: String,
    pub category: String,
    pub description: Option<String>,
    pub price: Option<f64>,
    pub is_free: Option<bool>,
    pub status: Option<String>,
    pub allowed_membership_ids: Option<Vec<i64>>,
    pub color: Option<String>,
    pub variants: Option<Vec<VariantInput>>,
}

#[derive(Debug, Deserialize)]
pub struct UpdateAdditionalServiceInput {
    pub name: String,
    pub category: String,
    pub description: Option<String>,
    pub price: Option<f64>,
    pub is_free: Option<bool>,
    pub status: Option<String>,
    pub allowed_membership_ids: Option<Vec<i64>>,
    pub color: Option<String>,
    pub variants: Option<Vec<VariantInput>>,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct MemberAdditionalSubscriptionDto {
    pub id: i64,
    pub member_id: i64,
    pub additional_service_id: i64,
    pub service_name: String,
    pub service_category: String,
    pub service_color: Option<String>,
    pub member_name: String,
    pub start_date: String,
    pub end_date: String,
    pub price_paid: f64,
    pub payment_method_id: Option<i64>,
    pub payment_method_name: Option<String>,
    pub status: String, // "active", "expired", "frozen", "canceled"
    pub remaining_days: i64,
    pub frozen: bool,
    pub frozen_start_date: Option<String>,
    pub frozen_until_date: Option<String>,
    pub freeze_duration_requested: Option<i64>,
    pub frozen_reason: Option<String>,
    pub notes: Option<String>,
    pub created_at: String,
    pub updated_at: String,
    pub variant_id: Option<i64>,
    pub variant_name: Option<String>,
    pub trainer_staff_id: Option<i64>,
    pub trainer_name: Option<String>,
}

/// One add-on shown in a member's row on the members list.
#[derive(Debug, Serialize)]
pub struct MemberAddonBadgeDto {
    pub member_id: i64,
    pub service_name: String,
    pub service_color: Option<String>,
    pub variant_name: Option<String>,
    /// "active" | "expired" | "frozen" | "canceled"
    pub status: String,
    pub end_date: String,
}

mod flexible_date {
    use chrono::{DateTime, NaiveDate, NaiveDateTime, Utc};
    use serde::{self, Deserialize, Deserializer};

    pub fn deserialize<'de, D>(deserializer: D) -> Result<DateTime<Utc>, D::Error>
    where
        D: Deserializer<'de>,
    {
        let s = String::deserialize(deserializer)?;
        if let Ok(dt) = DateTime::parse_from_rfc3339(&s) {
            return Ok(dt.with_timezone(&Utc));
        }
        if let Ok(d) = NaiveDate::parse_from_str(&s, "%Y-%m-%d") {
            let naive_dt = d.and_hms_opt(0, 0, 0).unwrap();
            return Ok(DateTime::<Utc>::from_naive_utc_and_offset(naive_dt, Utc));
        }
        if let Ok(naive_dt) = NaiveDateTime::parse_from_str(&s, "%Y-%m-%d %H:%M:%S") {
            return Ok(DateTime::<Utc>::from_naive_utc_and_offset(naive_dt, Utc));
        }
        Err(serde::de::Error::custom(format!("Invalid date format '{}', expected YYYY-MM-DD or RFC 3339", s)))
    }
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
pub struct CreateMemberSubscriptionInput {
    pub member_id: i64,
    pub additional_service_id: i64,
    #[serde(deserialize_with = "flexible_date::deserialize")]
    pub start_date: DateTime<Utc>,
    /// Only for subscriptions without a variant. With a variant the end date is the
    /// start plus the variant's period, so expiry never depends on typing.
    #[serde(default, deserialize_with = "flexible_date_opt::deserialize")]
    pub end_date: Option<DateTime<Utc>>,
    pub price_paid: Option<f64>,
    pub payment_method_id: Option<i64>,
    pub notes: Option<String>,
    pub variant_id: Option<i64>,
    pub trainer_staff_id: Option<i64>,
    /// A discount applied at the desk, by code; the server works out what it takes off.
    pub discount_code: Option<String>,
    /// Why the price or dates differ from what the variant sets. Required then, and
    /// only an admin or supervisor may make them differ.
    #[serde(default)]
    pub override_reason: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct RenewMemberSubscriptionInput {
    /// Only without a variant; with one the new end is derived from its period.
    #[serde(default, deserialize_with = "flexible_date_opt::deserialize")]
    pub new_end_date: Option<DateTime<Utc>>,
    pub price_paid: Option<f64>,
    pub payment_method_id: Option<i64>,
    pub notes: Option<String>,
    pub variant_id: Option<i64>,
    /// Optional new start: renewing a lapsed subscription from a chosen day rather
    /// than from today. With a variant, the new end is this start plus its period.
    #[serde(default, deserialize_with = "flexible_date_opt::deserialize")]
    pub start_date: Option<DateTime<Utc>>,
    pub discount_code: Option<String>,
    /// Why the price or start differ from the default. Required then, and only an
    /// admin or supervisor may make them differ.
    #[serde(default)]
    pub override_reason: Option<String>,
}

/// Moving an add-on's dates by hand, for a mistake nobody paid for.
#[derive(Debug, Deserialize)]
pub struct CorrectMemberSubscriptionInput {
    #[serde(deserialize_with = "flexible_date::deserialize")]
    pub start_date: DateTime<Utc>,
    #[serde(deserialize_with = "flexible_date::deserialize")]
    pub end_date: DateTime<Utc>,
    pub reason: String,
}

/// Who is making a sale or change, as far as overrides are concerned.
pub struct Authority<'a> {
    /// May set a price or end date other than the variant's.
    pub can_override: bool,
    /// May start a renewal on a date other than the default one.
    pub can_change_start: bool,
    pub by: Option<&'a str>,
}

/// The override item that is the start date; it has its own permission.
const START_DATE: &str = "start date";

/// The reason for an override, refusing one from someone who may not make it.
fn override_reason<'r>(
    who: &Authority<'_>,
    what: &[String],
    reason: Option<&'r str>,
) -> Result<Option<&'r str>, AdditionalServiceError> {
    if what.is_empty() {
        return Ok(None);
    }
    let refused: Vec<&str> = what
        .iter()
        .map(String::as_str)
        .filter(|w| if *w == START_DATE { !who.can_change_start } else { !who.can_override })
        .collect();
    if !refused.is_empty() {
        return Err(AdditionalServiceError::Forbidden(format!(
            "Your account can't change an add-on's {}. Use the variant's price and dates.",
            refused.join(" and ")
        )));
    }
    match reason.map(str::trim).filter(|r| !r.is_empty()) {
        Some(r) => Ok(Some(r)),
        None => Err(AdditionalServiceError::Validation(format!(
            "Give a reason for changing the {}",
            what.join(" and ")
        ))),
    }
}

#[derive(Debug, Deserialize)]
pub struct FreezeMemberSubscriptionInput {
    pub freeze_type: String, // "period" | "date_range" | "indefinite"
    pub freeze_duration_days: Option<i64>,
    #[serde(default, deserialize_with = "flexible_date_opt::deserialize")]
    pub frozen_start_date: Option<DateTime<Utc>>,
    #[serde(default, deserialize_with = "flexible_date_opt::deserialize")]
    pub frozen_until_date: Option<DateTime<Utc>>,
    pub frozen_reason: Option<String>,
}

// ---------------------------------------------------------------------------
// Catalog Service Methods
// ---------------------------------------------------------------------------

pub async fn list_additional_services(
    repo_ctx: &RepositoryContext,
    category: Option<String>,
    status: Option<String>,
) -> Result<Vec<AdditionalServiceDto>, AdditionalServiceError> {
    let records = repo::list_additional_services(
        &repo_ctx.pool,
        category.as_deref(),
        status.as_deref(),
    )
    .await?;

    // All variants in one query, grouped in memory: no per-add-on lookups.
    let mut variants: std::collections::HashMap<i64, Vec<AdditionalServiceVariantDto>> =
        std::collections::HashMap::new();
    for v in repo::list_all_variants(&repo_ctx.pool).await? {
        variants.entry(v.additional_service_id).or_default().push(v.into());
    }

    Ok(records
        .into_iter()
        .map(|r| {
            let id = r.id;
            let mut dto = AdditionalServiceDto::from(r);
            dto.variants = variants.remove(&id).unwrap_or_default();
            dto
        })
        .collect())
}

pub async fn get_additional_service(
    repo_ctx: &RepositoryContext,
    id: i64,
) -> Result<AdditionalServiceDto, AdditionalServiceError> {
    let record = repo::get_additional_service_by_id(&repo_ctx.pool, id)
        .await
        .map_err(|_| AdditionalServiceError::NotFound(format!("Service #{} not found", id)))?;

    let mut dto = AdditionalServiceDto::from(record);
    dto.variants = repo::list_variants_for(&repo_ctx.pool, id)
        .await?
        .into_iter()
        .map(Into::into)
        .collect();
    Ok(dto)
}

/// Checks the variants sent by the form: named, a period of at least a day, and
/// not a negative price. At least one must be on sale.
fn validate_variants(variants: &[VariantInput]) -> Result<(), AdditionalServiceError> {
    if !variants.iter().any(|v| v.status.as_deref().unwrap_or("active") == "active") {
        return Err(AdditionalServiceError::Validation(
            "Add at least one active variant (a period and a price)".into(),
        ));
    }
    for v in variants {
        if v.name.trim().is_empty() {
            return Err(AdditionalServiceError::Validation("Every variant needs a name".into()));
        }
        if v.period_days <= 0 {
            return Err(AdditionalServiceError::Validation(format!(
                "Variant '{}' needs a period of at least one day",
                v.name.trim()
            )));
        }
        if v.price < 0.0 || !v.price.is_finite() {
            return Err(AdditionalServiceError::Validation(format!(
                "Variant '{}' has an invalid price",
                v.name.trim()
            )));
        }
    }
    Ok(())
}

/// The single price stored on the add-on row, for older readers: the cheapest
/// active variant.
fn headline_price(variants: &[VariantInput]) -> f64 {
    variants
        .iter()
        .filter(|v| v.status.as_deref().unwrap_or("active") == "active")
        .map(|v| v.price)
        .fold(f64::INFINITY, f64::min)
        .min(f64::MAX)
        .max(0.0)
}

/// Makes the stored variants match the form: updates the ones it kept, adds the new
/// ones, and removes the ones it dropped (retiring any that someone has bought).
async fn sync_variants(
    repo_ctx: &RepositoryContext,
    service_id: i64,
    variants: &[VariantInput],
) -> Result<(), AdditionalServiceError> {
    let existing = repo::list_variants_for(&repo_ctx.pool, service_id).await?;
    let kept: std::collections::HashSet<i64> = variants.iter().filter_map(|v| v.id).collect();

    for old in existing.iter().filter(|o| !kept.contains(&o.id)) {
        repo::remove_or_retire_variant(&repo_ctx.pool, old.id).await?;
    }
    for (order, v) in variants.iter().enumerate() {
        let status = v.status.as_deref().unwrap_or("active");
        match v.id.filter(|id| existing.iter().any(|o| o.id == *id)) {
            Some(id) => {
                repo::update_variant(
                    &repo_ctx.pool,
                    id,
                    service_id,
                    v.name.trim(),
                    v.period_days,
                    v.price,
                    status,
                    order as i64,
                )
                .await?
            }
            None => {
                repo::insert_variant(
                    &repo_ctx.pool,
                    service_id,
                    v.name.trim(),
                    v.period_days,
                    v.price,
                    status,
                    order as i64,
                )
                .await?
            }
        }
    }
    Ok(())
}

pub async fn create_additional_service(
    repo_ctx: &RepositoryContext,
    input: CreateAdditionalServiceInput,
) -> Result<AdditionalServiceDto, AdditionalServiceError> {
    let name = input.name.trim();
    if name.is_empty() {
        return Err(AdditionalServiceError::Validation("Name is required".into()));
    }
    let category = input.category.trim();
    if category.is_empty() {
        return Err(AdditionalServiceError::Validation(
            "Category is required".into(),
        ));
    }

    let variants = input.variants.clone().unwrap_or_default();
    validate_variants(&variants)?;
    let price = headline_price(&variants);
    let is_free = price == 0.0;
    let status = input.status.as_deref().unwrap_or("active");

    let allowed_membership_ids_json = input.allowed_membership_ids.map(|ids| {
        serde_json::to_string(&ids).unwrap_or_else(|_| "[]".to_string())
    });

    let rec = repo::insert_additional_service(
        &repo_ctx.pool,
        name,
        category,
        input.description.as_deref(),
        price,
        is_free,
        status,
        allowed_membership_ids_json.as_deref(),
        input.color.as_deref(),
    )
    .await?;

    sync_variants(repo_ctx, rec.id, &variants).await?;
    get_additional_service(repo_ctx, rec.id).await
}

pub async fn update_additional_service(
    repo_ctx: &RepositoryContext,
    id: i64,
    input: UpdateAdditionalServiceInput,
) -> Result<AdditionalServiceDto, AdditionalServiceError> {
    let name = input.name.trim();
    if name.is_empty() {
        return Err(AdditionalServiceError::Validation("Name is required".into()));
    }
    let category = input.category.trim();
    if category.is_empty() {
        return Err(AdditionalServiceError::Validation(
            "Category is required".into(),
        ));
    }

    let (price, is_free) = match input.variants.as_deref() {
        Some(variants) => {
            validate_variants(variants)?;
            let p = headline_price(variants);
            (p, p == 0.0)
        }
        None => {
            let is_free = input.is_free.unwrap_or(false);
            (if is_free { 0.0 } else { input.price.unwrap_or(0.0) }, is_free)
        }
    };
    let status = input.status.as_deref().unwrap_or("active");

    let allowed_membership_ids_json = input.allowed_membership_ids.map(|ids| {
        serde_json::to_string(&ids).unwrap_or_else(|_| "[]".to_string())
    });

    let rec = repo::update_additional_service(
        &repo_ctx.pool,
        id,
        name,
        category,
        input.description.as_deref(),
        price,
        is_free,
        status,
        allowed_membership_ids_json.as_deref(),
        input.color.as_deref(),
    )
    .await?;

    if let Some(variants) = input.variants.as_deref() {
        sync_variants(repo_ctx, rec.id, variants).await?;
    }
    get_additional_service(repo_ctx, rec.id).await
}

/// Deletes an add-on nobody has ever subscribed to.
///
/// Anything with subscriptions, even long-expired ones, is refused with a message
/// saying how many and pointing at "inactive" instead: deleting it would orphan the
/// payment and subscription history the reports are built on.
pub async fn delete_additional_service(
    repo_ctx: &RepositoryContext,
    id: i64,
) -> Result<(), AdditionalServiceError> {
    let (total, live) = repo::count_subscriptions_for_service(&repo_ctx.pool, id).await?;
    if total > 0 {
        return Err(AdditionalServiceError::Validation(format!(
            "{} member subscription{} use this add-on ({} still active). Set it to inactive instead \
             to stop selling it; their history is kept.",
            total,
            if total == 1 { "" } else { "s" },
            live
        )));
    }
    repo::delete_additional_service(&repo_ctx.pool, id).await?;
    Ok(())
}

// ---------------------------------------------------------------------------
// Member Subscriptions Service Methods
// ---------------------------------------------------------------------------

fn resolve_subscription_dto(
    now: DateTime<Utc>,
    s: MemberAdditionalSubscriptionWithJoins,
) -> MemberAdditionalSubscriptionDto {
    let is_frozen = s.frozen == 1;
    let mut current_status = s.status.clone();

    // Check expiration if not frozen and not canceled
    if current_status == "active" && now > s.end_date {
        current_status = "expired".to_string();
    }

    // Remaining days calculation
    let remaining_days = if is_frozen {
        // When frozen, remaining days is preserved from freeze start
        if let Some(f_start) = s.frozen_start_date {
            let left = (s.end_date - f_start).num_days();
            std::cmp::max(0, left)
        } else {
            let left = (s.end_date - now).num_days();
            std::cmp::max(0, left)
        }
    } else if current_status == "active" {
        let left = (s.end_date - now).num_days();
        std::cmp::max(0, left)
    } else {
        0
    };

    MemberAdditionalSubscriptionDto {
        id: s.id,
        member_id: s.member_id,
        additional_service_id: s.additional_service_id,
        service_name: s.service_name,
        service_category: s.service_category,
        service_color: s.service_color,
        member_name: s.member_name,
        start_date: s.start_date.to_rfc3339(),
        end_date: s.end_date.to_rfc3339(),
        price_paid: s.price_paid,
        payment_method_id: s.payment_method_id,
        payment_method_name: s.payment_method_name,
        status: current_status,
        remaining_days,
        frozen: is_frozen,
        frozen_start_date: s.frozen_start_date.map(|d| d.to_rfc3339()),
        frozen_until_date: s.frozen_until_date.map(|d| d.to_rfc3339()),
        freeze_duration_requested: s.freeze_duration_requested,
        frozen_reason: s.frozen_reason,
        notes: s.notes,
        created_at: s.created_at.to_rfc3339(),
        updated_at: s.updated_at.to_rfc3339(),
        variant_id: s.variant_id,
        variant_name: s.variant_name,
        trainer_staff_id: s.trainer_staff_id,
        trainer_name: s.trainer_name,
    }
}

pub async fn list_member_subscriptions(
    repo_ctx: &RepositoryContext,
    member_id: i64,
) -> Result<Vec<MemberAdditionalSubscriptionDto>, AdditionalServiceError> {
    let list = repo::list_member_additional_subscriptions(&repo_ctx.pool, member_id).await?;
    let now = Utc::now();

    let mut dtos = Vec::with_capacity(list.len());
    for s in list {
        // Auto-unfreeze check if freeze period expired
        if s.frozen == 1 {
            if let Some(until) = s.frozen_until_date {
                if now >= until {
                    let freeze_start = s.frozen_start_date.unwrap_or(s.created_at);
                    let frozen_days = (until - freeze_start).num_days();
                    let days_to_add = std::cmp::max(1, frozen_days);
                    let new_end = s.end_date + chrono::Duration::days(days_to_add);
                    let _ = repo::unfreeze_member_additional_subscription(
                        &repo_ctx.pool,
                        s.id,
                        new_end,
                    )
                    .await;
                }
            }
        }

        dtos.push(resolve_subscription_dto(now, s));
    }

    Ok(dtos)
}

pub async fn create_member_subscription(
    repo_ctx: &RepositoryContext,
    input: CreateMemberSubscriptionInput,
    who: Authority<'_>,
) -> Result<MemberAdditionalSubscriptionDto, AdditionalServiceError> {
    // With a variant, the period and price come from it. Without one (older callers),
    // the explicit end date is still accepted, from an admin or supervisor.
    let variant = match input.variant_id {
        Some(vid) => {
            let v = repo::get_variant(&repo_ctx.pool, vid)
                .await?
                .filter(|v| v.additional_service_id == input.additional_service_id)
                .ok_or_else(|| {
                    AdditionalServiceError::Validation("That variant does not belong to this add-on".into())
                })?;
            if v.status != "active" {
                return Err(AdditionalServiceError::Validation(format!(
                    "Variant '{}' is no longer on sale",
                    v.name
                )));
            }
            Some(v)
        }
        None => None,
    };
    let end_date = match (&variant, input.end_date) {
        (Some(v), _) => input.start_date + chrono::Duration::days(v.period_days),
        (None, Some(end)) => end,
        (None, None) => {
            return Err(AdditionalServiceError::Validation(
                "Choose a variant for this add-on".into(),
            ))
        }
    };
    if input.start_date >= end_date {
        return Err(AdditionalServiceError::Validation(
            "End date must be after start date".into(),
        ));
    }

    // Verify service exists
    let service = repo::get_additional_service_by_id(
        &repo_ctx.pool,
        input.additional_service_id,
    )
    .await
    .map_err(|_| {
        AdditionalServiceError::NotFound(format!(
            "Additional service #{} not found",
            input.additional_service_id
        ))
    })?;

    // Verify member exists
    let member = crate::repository::member::get_member_by_id(
        &repo_ctx.pool,
        input.member_id,
    )
    .await
    .map_err(|_| {
        AdditionalServiceError::NotFound(format!("Member #{} not found", input.member_id))
    })?;

    // Verify member does not already have an active or frozen subscription to this service
    let existing_subs = repo::list_member_additional_subscriptions(&repo_ctx.pool, input.member_id).await?;
    let now = Utc::now();
    let is_already_subscribed = existing_subs.iter().any(|s| {
        s.additional_service_id == input.additional_service_id
            && (s.status == "active" || s.frozen == 1)
            && (s.frozen == 1 || s.end_date > now)
    });

    if is_already_subscribed {
        return Err(AdditionalServiceError::Validation(format!(
            "Member already has an active subscription to '{}'. Please renew the existing subscription instead.",
            service.name
        )));
    }

    // Personal training with a trainer makes them the member's trainer; a second one
    // with a different trainer waits until the first is cancelled.
    let personal_training = service.category == "personal_trainer";
    if let (true, Some(trainer)) = (personal_training, input.trainer_staff_id) {
        crate::service::payroll::check_pt_trainer(&repo_ctx.pool, input.member_id, trainer, None)
            .await
            .map_err(|e| AdditionalServiceError::Validation(e.to_string()))?;
    }

    // The variant's price (or the add-on's own) less any discount. A different price,
    // or dates the variant did not set, is an override.
    let base = variant.as_ref().map(|v| v.price).unwrap_or(service.price);
    let discount = crate::service::discount::apply(
        repo_ctx,
        input.discount_code.as_deref(),
        Some(("addon", input.additional_service_id)),
        base,
    )
    .await
    .map_err(AdditionalServiceError::Validation)?;
    let list_price = (base - discount.as_ref().map_or(0.0, |d| d.amount)).max(0.0);
    let price_paid = input.price_paid.unwrap_or(list_price);
    let mut overridden = Vec::new();
    if (price_paid - list_price).abs() > 0.01 {
        overridden.push("price".to_string());
    }
    if variant.is_none() {
        overridden.push("dates".to_string());
    }
    let reason = match override_reason(&who, &overridden, input.override_reason.as_deref()) {
        Ok(r) => r,
        Err(e) => {
            crate::service::discount::release_use(repo_ctx, discount.as_ref()).await;
            return Err(e);
        }
    };
    if price_paid > 0.0 && input.payment_method_id.is_none() {
        crate::service::discount::release_use(repo_ctx, discount.as_ref()).await;
        return Err(AdditionalServiceError::Validation(PAYMENT_METHOD_REQUIRED.into()));
    }

    let inserted = repo::insert_member_additional_subscription(
        &repo_ctx.pool,
        input.member_id,
        input.additional_service_id,
        input.start_date,
        end_date,
        price_paid,
        input.payment_method_id,
        input.notes.as_deref(),
        variant.as_ref().map(|v| v.id),
        input.trainer_staff_id,
    )
    .await;
    let rec = match inserted {
        Ok(r) => r,
        Err(e) => {
            crate::service::discount::release_use(repo_ctx, discount.as_ref()).await;
            return Err(e.into());
        }
    };
    if let (true, Some(trainer)) = (personal_training, input.trainer_staff_id) {
        crate::service::payroll::assign_pt_trainer(&repo_ctx.pool, input.member_id, trainer, rec.id)
            .await
            .map_err(|e| AdditionalServiceError::Database(e.to_string()))?;
    }

    // Financial ledger integration: create income transaction if price > 0
    let mut transaction_id = None;
    if price_paid > 0.0 {
        // Checked above: a payment always carries the method the desk chose.
        let resolved_pm_id = input.payment_method_id;

        // Resolve income category (Subscription)
        let category_id = crate::repository::financial::get_income_category_by_name(
            &repo_ctx.pool,
            "Subscription",
        )
        .await
        .ok()
        .flatten()
        .map(|c| c.id);

        let desc = match &variant {
            Some(v) => format!("Subscription: {} - {} ({})", service.name, v.name, member.full_name),
            None => format!("Subscription: {} ({})", service.name, member.full_name),
        };
        let tx_input = CreateTransactionInput {
            transaction_type: "income".to_string(),
            amount: price_paid,
            transaction_date: Utc::now(),
            description: desc,
            member_id: Some(input.member_id),
            service_id: None,
            payment_method_id: resolved_pm_id,
            income_category_id: category_id,
            payment_status: Some("paid".to_string()),
            subscription_period_start: Some(input.start_date),
            subscription_period_end: Some(end_date),
            expense_category_id: None,
            vendor: None,
            receipt_url: None,
            notes: input.notes.clone(),
            reference_transaction_id: None,
            original_amount: discount.as_ref().map(|_| base),
            discount_amount: discount.as_ref().map(|d| d.amount),
            discount_id: discount.as_ref().map(|d| d.id),
            discount_code: discount.as_ref().map(|d| d.code.clone()),
            additional_service_id: Some(input.additional_service_id),
            usage_service_id: None,
        };

        // A subscription with no payment behind it is exactly what this is meant to
        // prevent, so a payment that cannot be saved takes the sale back out.
        match create_transaction(repo_ctx, tx_input).await {
            Ok(t) => transaction_id = Some(t.id),
            Err(e) => {
                let _ = crate::repository::subscription_change::delete_addon_subscription(&repo_ctx.pool, rec.id).await;
                crate::service::discount::release_use(repo_ctx, discount.as_ref()).await;
                return Err(AdditionalServiceError::Validation(
                    crate::service::financial::payment_failed_message(&e),
                ));
            }
        }
    }

    crate::repository::subscription_change::record_addon_period(
        &repo_ctx.pool,
        rec.id,
        input.start_date,
        price_paid,
        transaction_id,
    )
    .await;
    if let Some(reason) = reason {
        record_addon_override(
            repo_ctx,
            input.member_id,
            rec.id,
            format!(
                "Sold {} for {:.2} ETB (list {:.2}), {} → {}",
                service.name,
                price_paid,
                list_price,
                input.start_date.date_naive(),
                end_date.date_naive()
            ),
            reason,
            who.by,
        )
        .await;
    }

    let full_record = repo::get_member_additional_subscription_by_id(&repo_ctx.pool, rec.id).await?;
    Ok(resolve_subscription_dto(Utc::now(), full_record))
}

async fn record_addon_override(
    repo_ctx: &RepositoryContext,
    member_id: i64,
    subscription_id: i64,
    summary: String,
    reason: &str,
    by: Option<&str>,
) {
    let r = crate::repository::subscription_change::record_correction(
        &repo_ctx.pool,
        crate::repository::subscription_change::NewCorrection {
            member_id,
            kind: "addon",
            subscription_id: Some(subscription_id),
            summary,
            reason,
            detail: None,
            corrected_by: by,
        },
    )
    .await;
    if let Err(e) = r {
        log::warn!("override on add-on {} not recorded: {}", subscription_id, e);
    }
}

pub async fn renew_member_subscription(
    repo_ctx: &RepositoryContext,
    id: i64,
    input: RenewMemberSubscriptionInput,
    who: Authority<'_>,
) -> Result<MemberAdditionalSubscriptionDto, AdditionalServiceError> {
    let existing = repo::get_member_additional_subscription_by_id(&repo_ctx.pool, id)
        .await
        .map_err(|_| AdditionalServiceError::NotFound(format!("Subscription #{} not found", id)))?;

    // A renewal with a variant runs from whichever is later, today or the current
    // end, so paying early never loses days.
    let variant = match input.variant_id.or(existing.variant_id) {
        Some(vid) => repo::get_variant(&repo_ctx.pool, vid)
            .await?
            .filter(|v| v.additional_service_id == existing.additional_service_id && v.status == "active"),
        None => None,
    };
    let default_from = std::cmp::max(existing.end_date, Utc::now());
    // From a chosen start, or else the later of today and the current end.
    let renew_from = input.start_date.unwrap_or(default_from);
    let new_end_date = match (&variant, input.new_end_date) {
        (_, Some(end)) if input.variant_id.is_none() => end,
        (Some(v), _) => renew_from + chrono::Duration::days(v.period_days),
        (None, Some(end)) => end,
        (None, None) => {
            return Err(AdditionalServiceError::Validation(
                "Choose a variant to renew with".into(),
            ))
        }
    };

    if new_end_date <= existing.end_date && new_end_date <= Utc::now() {
        return Err(AdditionalServiceError::Validation(
            "New end date must be in the future".into(),
        ));
    }

    let base = variant.as_ref().map(|v| v.price).unwrap_or(0.0);
    let discount = crate::service::discount::apply(
        repo_ctx,
        input.discount_code.as_deref(),
        Some(("addon", existing.additional_service_id)),
        base,
    )
    .await
    .map_err(AdditionalServiceError::Validation)?;
    let list_price = (base - discount.as_ref().map_or(0.0, |d| d.amount)).max(0.0);
    let price_paid = input.price_paid.unwrap_or(list_price);

    // Starting earlier than the default shortens what is added or overlaps days
    // already paid for; starting later leaves a gap. Either is a choice someone has
    // to own, as are a hand-typed end and a price other than the variant's.
    let mut overridden = Vec::new();
    if (price_paid - list_price).abs() > 0.01 {
        overridden.push("price".to_string());
    }
    if renew_from.date_naive() != default_from.date_naive() {
        overridden.push(START_DATE.to_string());
    }
    if variant.is_none() || (input.variant_id.is_none() && input.new_end_date.is_some()) {
        overridden.push("end date".to_string());
    }
    let reason = match override_reason(&who, &overridden, input.override_reason.as_deref()) {
        Ok(r) => r,
        Err(e) => {
            crate::service::discount::release_use(repo_ctx, discount.as_ref()).await;
            return Err(e);
        }
    };

    if price_paid > 0.0 && input.payment_method_id.is_none() {
        crate::service::discount::release_use(repo_ctx, discount.as_ref()).await;
        return Err(AdditionalServiceError::Validation(PAYMENT_METHOD_REQUIRED.into()));
    }

    // The payment first: if it cannot be saved, nothing about the subscription has
    // changed yet, so there is nothing to put back.
    let mut transaction_id = None;
    if price_paid > 0.0 {
        // Checked above: the method is the one chosen for this renewal, not the last
        // sale's or a default.
        let resolved_pm_id = input.payment_method_id;

        // Resolve income category (Renewal or fallback to Subscription)
        let mut category_id = crate::repository::financial::get_income_category_by_name(
            &repo_ctx.pool,
            "Renewal",
        )
        .await
        .ok()
        .flatten()
        .map(|c| c.id);

        if category_id.is_none() {
            category_id = crate::repository::financial::get_income_category_by_name(
                &repo_ctx.pool,
                "Subscription",
            )
            .await
            .ok()
            .flatten()
            .map(|c| c.id);
        }

        let desc = format!(
            "Renewal: {} ({})",
            existing.service_name, existing.member_name
        );
        let tx_input = CreateTransactionInput {
            transaction_type: "income".to_string(),
            amount: price_paid,
            transaction_date: Utc::now(),
            description: desc,
            member_id: Some(existing.member_id),
            service_id: None,
            payment_method_id: resolved_pm_id,
            income_category_id: category_id,
            payment_status: Some("paid".to_string()),
            subscription_period_start: Some(renew_from),
            subscription_period_end: Some(new_end_date),
            expense_category_id: None,
            vendor: None,
            receipt_url: None,
            notes: input.notes.clone(),
            reference_transaction_id: None,
            original_amount: discount.as_ref().map(|_| base),
            discount_amount: discount.as_ref().map(|d| d.amount),
            discount_id: discount.as_ref().map(|d| d.id),
            discount_code: discount.as_ref().map(|d| d.code.clone()),
            additional_service_id: Some(existing.additional_service_id),
            usage_service_id: None,
        };

        match create_transaction(repo_ctx, tx_input).await {
            Ok(t) => transaction_id = Some(t.id),
            Err(e) => {
                crate::service::discount::release_use(repo_ctx, discount.as_ref()).await;
                return Err(AdditionalServiceError::Validation(
                    crate::service::financial::payment_failed_message(&e),
                ));
            }
        }
    }

    let renewed = async {
        repo::renew_member_additional_subscription(
            &repo_ctx.pool,
            id,
            new_end_date,
            price_paid,
            input.payment_method_id,
            input.notes.as_deref(),
            variant.as_ref().map(|v| v.id),
        )
        .await?;
        // A renewal after a lapse starts a new period, so the subscription's start moves
        // with it; an early renewal just extends the current one.
        if renew_from > existing.end_date {
            sqlx::query("UPDATE member_additional_subscription SET start_date = ? WHERE id = ?")
                .bind(renew_from)
                .bind(id)
                .execute(&repo_ctx.pool)
                .await?;
        }
        Ok::<(), sqlx::Error>(())
    }
    .await;
    if let Err(e) = renewed {
        if let Some(t) = transaction_id {
            let _ = crate::repository::financial::delete_transaction(&repo_ctx.pool, t).await;
        }
        crate::service::discount::release_use(repo_ctx, discount.as_ref()).await;
        return Err(e.into());
    }

    crate::repository::subscription_change::record_addon_period(
        &repo_ctx.pool,
        id,
        renew_from,
        price_paid,
        transaction_id,
    )
    .await;
    if let Some(reason) = reason {
        record_addon_override(
            repo_ctx,
            existing.member_id,
            id,
            format!(
                "Renewed {} for {:.2} ETB (list {:.2}), {} → {}",
                existing.service_name,
                price_paid,
                list_price,
                renew_from.date_naive(),
                new_end_date.date_naive()
            ),
            reason,
            who.by,
        )
        .await;
    }

    let updated = repo::get_member_additional_subscription_by_id(&repo_ctx.pool, id).await?;
    Ok(resolve_subscription_dto(Utc::now(), updated))
}

/// Moves an add-on's dates by hand. Admins and supervisors only (checked by the
/// caller), with a reason that stays on record.
pub async fn correct_member_subscription(
    repo_ctx: &RepositoryContext,
    id: i64,
    input: CorrectMemberSubscriptionInput,
    by: Option<&str>,
) -> Result<MemberAdditionalSubscriptionDto, AdditionalServiceError> {
    let reason = input.reason.trim();
    if reason.is_empty() {
        return Err(AdditionalServiceError::Validation("Give a reason for changing the dates".into()));
    }
    if input.start_date >= input.end_date {
        return Err(AdditionalServiceError::Validation("End date must be after start date".into()));
    }
    let existing = repo::get_member_additional_subscription_by_id(&repo_ctx.pool, id)
        .await
        .map_err(|_| AdditionalServiceError::NotFound(format!("Subscription #{} not found", id)))?;
    if existing.status == "canceled" {
        return Err(AdditionalServiceError::Validation("This subscription was cancelled".into()));
    }
    let same = existing.start_date.date_naive() == input.start_date.date_naive()
        && existing.end_date.date_naive() == input.end_date.date_naive();
    if same {
        return Err(AdditionalServiceError::Validation("Those are the dates it already has".into()));
    }

    crate::repository::subscription_change::set_addon_dates(&repo_ctx.pool, id, input.start_date, input.end_date)
        .await?;
    record_addon_override(
        repo_ctx,
        existing.member_id,
        id,
        format!(
            "{}: {} → {} changed to {} → {}",
            existing.service_name,
            existing.start_date.date_naive(),
            existing.end_date.date_naive(),
            input.start_date.date_naive(),
            input.end_date.date_naive()
        ),
        reason,
        by,
    )
    .await;

    let updated = repo::get_member_additional_subscription_by_id(&repo_ctx.pool, id).await?;
    Ok(resolve_subscription_dto(Utc::now(), updated))
}

pub async fn freeze_member_subscription(
    repo_ctx: &RepositoryContext,
    id: i64,
    input: FreezeMemberSubscriptionInput,
) -> Result<MemberAdditionalSubscriptionDto, AdditionalServiceError> {
    let existing = repo::get_member_additional_subscription_by_id(&repo_ctx.pool, id)
        .await
        .map_err(|_| AdditionalServiceError::NotFound(format!("Subscription #{} not found", id)))?;

    if existing.status == "canceled" {
        return Err(AdditionalServiceError::Validation(
            "Cannot freeze a canceled subscription".into(),
        ));
    }

    let start_date = input.frozen_start_date.unwrap_or_else(Utc::now);

    let (until_date, duration_requested) = match input.freeze_type.as_str() {
        "period" => {
            let days = input.freeze_duration_days.unwrap_or(30);
            if days <= 0 {
                return Err(AdditionalServiceError::Validation(
                    "Freeze duration days must be greater than 0".into(),
                ));
            }
            let until = start_date + chrono::Duration::days(days);
            (Some(until), Some(days))
        }
        "date_range" => {
            let until = input.frozen_until_date.ok_or_else(|| {
                AdditionalServiceError::Validation(
                    "Frozen until date is required for date range freeze".into(),
                )
            })?;
            if until <= start_date {
                return Err(AdditionalServiceError::Validation(
                    "Freeze end date must be after freeze start date".into(),
                ));
            }
            let days = (until - start_date).num_days();
            (Some(until), Some(days))
        }
        "indefinite" => (None, None),
        _ => {
            return Err(AdditionalServiceError::Validation(
                "Invalid freeze_type. Must be 'period', 'date_range', or 'indefinite'".into(),
            ))
        }
    };

    repo::freeze_member_additional_subscription(
        &repo_ctx.pool,
        id,
        start_date,
        until_date,
        duration_requested,
        input.frozen_reason.as_deref(),
    )
    .await?;

    let updated = repo::get_member_additional_subscription_by_id(&repo_ctx.pool, id).await?;
    Ok(resolve_subscription_dto(Utc::now(), updated))
}

pub async fn unfreeze_member_subscription(
    repo_ctx: &RepositoryContext,
    id: i64,
) -> Result<MemberAdditionalSubscriptionDto, AdditionalServiceError> {
    let existing = repo::get_member_additional_subscription_by_id(&repo_ctx.pool, id)
        .await
        .map_err(|_| AdditionalServiceError::NotFound(format!("Subscription #{} not found", id)))?;

    if existing.frozen != 1 {
        return Err(AdditionalServiceError::Validation(
            "Subscription is not currently frozen".into(),
        ));
    }

    let now = Utc::now();
    let freeze_start = existing.frozen_start_date.unwrap_or(existing.created_at);
    let days_frozen = std::cmp::max(1, (now - freeze_start).num_days());

    let new_end_date = existing.end_date + chrono::Duration::days(days_frozen);

    repo::unfreeze_member_additional_subscription(&repo_ctx.pool, id, new_end_date).await?;

    let updated = repo::get_member_additional_subscription_by_id(&repo_ctx.pool, id).await?;
    Ok(resolve_subscription_dto(now, updated))
}

pub async fn cancel_member_additional_subscription(
    repo_ctx: &RepositoryContext,
    id: i64,
    reason: Option<String>,
) -> Result<MemberAdditionalSubscriptionDto, AdditionalServiceError> {
    let _ = repo::get_member_additional_subscription_by_id(&repo_ctx.pool, id)
        .await
        .map_err(|_| AdditionalServiceError::NotFound(format!("Subscription #{} not found", id)))?;

    repo::cancel_member_additional_subscription(&repo_ctx.pool, id, reason.as_deref()).await?;
    // A cancelled personal-training add-on takes its trainer off the member.
    crate::service::payroll::release_ended_pt_trainers(&repo_ctx.pool)
        .await
        .map_err(|e| AdditionalServiceError::Database(e.to_string()))?;

    let updated = repo::get_member_additional_subscription_by_id(&repo_ctx.pool, id).await?;
    Ok(resolve_subscription_dto(Utc::now(), updated))
}

/// Assigns (or clears) the trainer for one add-on subscription.
pub async fn set_member_subscription_trainer(
    repo_ctx: &RepositoryContext,
    id: i64,
    trainer_staff_id: Option<i64>,
) -> Result<MemberAdditionalSubscriptionDto, AdditionalServiceError> {
    let current = repo::get_member_additional_subscription_by_id(&repo_ctx.pool, id).await?;
    let category: Option<String> = sqlx::query_scalar("SELECT category FROM additional_service WHERE id = ?")
        .bind(current.additional_service_id)
        .fetch_optional(&repo_ctx.pool)
        .await
        .map_err(|e| AdditionalServiceError::Database(e.to_string()))?;
    let personal_training = category.as_deref() == Some("personal_trainer");
    if let (true, Some(trainer)) = (personal_training, trainer_staff_id) {
        crate::service::payroll::check_pt_trainer(&repo_ctx.pool, current.member_id, trainer, Some(id))
            .await
            .map_err(|e| AdditionalServiceError::Validation(e.to_string()))?;
    }
    repo::set_subscription_trainer(&repo_ctx.pool, id, trainer_staff_id).await?;
    if personal_training {
        match trainer_staff_id {
            Some(trainer) => crate::service::payroll::assign_pt_trainer(&repo_ctx.pool, current.member_id, trainer, id).await,
            None => crate::service::payroll::release_ended_pt_trainers(&repo_ctx.pool).await.map(|_| ()),
        }
        .map_err(|e| AdditionalServiceError::Database(e.to_string()))?;
    }
    let updated = repo::get_member_additional_subscription_by_id(&repo_ctx.pool, id).await?;
    Ok(resolve_subscription_dto(Utc::now(), updated))
}

/// Add-on badges for the members on one page of the list.
pub async fn member_addon_badges(
    repo_ctx: &RepositoryContext,
    member_ids: Vec<i64>,
) -> Result<Vec<MemberAddonBadgeDto>, AdditionalServiceError> {
    // A page is at most a few hundred rows; refuse anything unbounded.
    let ids: Vec<i64> = member_ids.into_iter().take(500).collect();
    let rows = repo::latest_subscriptions_for_members(&repo_ctx.pool, &ids).await?;
    let now = Utc::now();
    Ok(rows
        .into_iter()
        .map(|(member_id, name, color, status, frozen, end_date, variant_name)| {
            // Same rules as the member's own subscription list.
            let status = if frozen == 1 {
                "frozen".to_string()
            } else if status == "active" && now > end_date {
                "expired".to_string()
            } else {
                status
            };
            MemberAddonBadgeDto {
                member_id,
                service_name: name,
                service_color: color,
                variant_name,
                status,
                end_date: end_date.to_rfc3339(),
            }
        })
        .collect())
}

/// Brings every add-on subscription's stored state up to date, in bulk.
///
/// Ends freezes whose period is over (pushing the end date out by the frozen time,
/// exactly as the per-member path does) and marks lapsed subscriptions expired.
/// Returns (unfrozen, expired). Dates are compared through `julianday` because the
/// stored timestamps and SQLite's own `CURRENT_TIMESTAMP` are formatted differently.
pub async fn sweep_subscription_states(
    repo_ctx: &RepositoryContext,
) -> Result<(u64, u64), AdditionalServiceError> {
    let due: Vec<(i64, DateTime<Utc>, Option<DateTime<Utc>>, DateTime<Utc>, DateTime<Utc>)> = sqlx::query_as(
        "SELECT id, end_date, frozen_start_date, frozen_until_date, created_at            FROM member_additional_subscription           WHERE frozen = 1 AND frozen_until_date IS NOT NULL             AND julianday(frozen_until_date) <= julianday('now')",
    )
    .fetch_all(&repo_ctx.pool)
    .await?;

    let mut unfrozen = 0u64;
    for (id, end_date, frozen_start, until, created_at) in due {
        let freeze_start = frozen_start.unwrap_or(created_at);
        let days_to_add = std::cmp::max(1, (until - freeze_start).num_days());
        let new_end = end_date + chrono::Duration::days(days_to_add);
        repo::unfreeze_member_additional_subscription(&repo_ctx.pool, id, new_end).await?;
        unfrozen += 1;
    }

    let expired = sqlx::query(
        "UPDATE member_additional_subscription             SET status = 'expired', updated_at = CURRENT_TIMESTAMP           WHERE status = 'active' AND frozen = 0             AND julianday(end_date) <= julianday('now')",
    )
    .execute(&repo_ctx.pool)
    .await?
    .rows_affected();

    Ok((unfrozen, expired))
}
