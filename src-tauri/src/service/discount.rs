use chrono::{DateTime, NaiveDate, NaiveDateTime, Utc};
use serde::{Deserialize, Deserializer, Serialize};

use crate::repository::{discount as repo, RepositoryContext};

// ---------------------------------------------------------------------------
// Error Handling
// ---------------------------------------------------------------------------

#[derive(Debug, thiserror::Error, Serialize)]
pub enum DiscountError {
    #[error("validation_failed: {0}")]
    Validation(String),
    #[error("not_found: {0}")]
    NotFound(String),
    #[error("conflict: {0}")]
    Conflict(String),
    #[error("database_error")]
    Database,
}

impl From<sqlx::Error> for DiscountError {
    fn from(e: sqlx::Error) -> Self {
        log::error!("Database error in discount service: {:?}", e);
        match e {
            sqlx::Error::Database(ref db_err) if db_err.message().contains("UNIQUE constraint failed") => {
                DiscountError::Conflict("A discount with this code already exists".to_string())
            }
            _ => DiscountError::Database,
        }
    }
}

// ---------------------------------------------------------------------------
// Flexible Date Deserialization Helper
// ---------------------------------------------------------------------------

mod flexible_date_opt {
    use super::*;

    pub fn deserialize<'de, D>(deserializer: D) -> Result<Option<DateTime<Utc>>, D::Error>
    where
        D: Deserializer<'de>,
    {
        let opt = Option::<String>::deserialize(deserializer)?;
        match opt {
            None => Ok(None),
            Some(s) if s.trim().is_empty() => Ok(None),
            Some(s) => {
                let trimmed = s.trim();
                if let Ok(dt) = DateTime::parse_from_rfc3339(trimmed) {
                    return Ok(Some(dt.with_timezone(&Utc)));
                }
                if let Ok(d) = NaiveDate::parse_from_str(trimmed, "%Y-%m-%d") {
                    let naive_dt = d.and_hms_opt(0, 0, 0).unwrap();
                    return Ok(Some(DateTime::<Utc>::from_naive_utc_and_offset(naive_dt, Utc)));
                }
                if let Ok(naive_dt) = NaiveDateTime::parse_from_str(trimmed, "%Y-%m-%d %H:%M:%S") {
                    return Ok(Some(DateTime::<Utc>::from_naive_utc_and_offset(naive_dt, Utc)));
                }
                Err(serde::de::Error::custom(format!(
                    "Invalid date format '{}', expected YYYY-MM-DD or RFC 3339",
                    trimmed
                )))
            }
        }
    }
}

// ---------------------------------------------------------------------------
// DTOs & Inputs
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DiscountTargetDto {
    pub target_type: String, // "membership" | "addon" | "drop_in"
    pub target_id: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DiscountDto {
    pub id: i64,
    pub code: String,
    pub name: String,
    pub description: Option<String>,
    pub discount_type: String, // "percentage" | "flat"
    pub value: f64,
    pub start_date: Option<String>,
    pub end_date: Option<String>,
    pub is_active: bool,
    pub is_expired: bool,
    pub max_uses: Option<i64>,
    pub times_used: i64,
    pub applies_to_all: bool,
    pub targets: Vec<DiscountTargetDto>,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Deserialize)]
pub struct CreateDiscountInput {
    pub code: String,
    pub name: String,
    pub description: Option<String>,
    pub discount_type: String, // "percentage" | "flat"
    pub value: f64,
    #[serde(default, deserialize_with = "flexible_date_opt::deserialize")]
    pub start_date: Option<DateTime<Utc>>,
    #[serde(default, deserialize_with = "flexible_date_opt::deserialize")]
    pub end_date: Option<DateTime<Utc>>,
    pub max_uses: Option<i64>,
    pub applies_to_all: Option<bool>,
    pub targets: Option<Vec<DiscountTargetDto>>,
}

#[derive(Debug, Deserialize)]
pub struct UpdateDiscountInput {
    pub code: String,
    pub name: String,
    pub description: Option<String>,
    pub discount_type: String,
    pub value: f64,
    #[serde(default, deserialize_with = "flexible_date_opt::deserialize")]
    pub start_date: Option<DateTime<Utc>>,
    #[serde(default, deserialize_with = "flexible_date_opt::deserialize")]
    pub end_date: Option<DateTime<Utc>>,
    pub is_active: bool,
    pub max_uses: Option<i64>,
    pub applies_to_all: Option<bool>,
    pub targets: Option<Vec<DiscountTargetDto>>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CalculateDiscountResult {
    pub discount_id: i64,
    pub discount_code: String,
    pub discount_name: String,
    pub discount_type: String,
    pub discount_value: f64,
    pub original_amount: f64,
    pub discount_amount: f64,
    pub final_amount: f64,
    pub is_valid: bool,
    pub error_message: Option<String>,
}

// ---------------------------------------------------------------------------
// Helpers
// ---------------------------------------------------------------------------

fn resolve_discount_dto(
    now: DateTime<Utc>,
    rec: repo::DiscountRecord,
    targets: Vec<repo::DiscountTargetRecord>,
) -> DiscountDto {
    let is_expired = match rec.end_date {
        Some(end) => now > end,
        None => false,
    };

    DiscountDto {
        id: rec.id,
        code: rec.code,
        name: rec.name,
        description: rec.description,
        discount_type: rec.discount_type,
        value: rec.value,
        start_date: rec.start_date.map(|d| d.to_rfc3339()),
        end_date: rec.end_date.map(|d| d.to_rfc3339()),
        is_active: rec.is_active == 1,
        is_expired,
        max_uses: rec.max_uses,
        times_used: rec.times_used,
        applies_to_all: rec.applies_to_all == 1,
        targets: targets
            .into_iter()
            .map(|t| DiscountTargetDto {
                target_type: t.target_type,
                target_id: t.target_id,
            })
            .collect(),
        created_at: rec.created_at.to_rfc3339(),
        updated_at: rec.updated_at.to_rfc3339(),
    }
}

// ---------------------------------------------------------------------------
// Service Methods
// ---------------------------------------------------------------------------

pub async fn list_discounts(
    repo_ctx: &RepositoryContext,
) -> Result<Vec<DiscountDto>, DiscountError> {
    let records = repo::list_discounts(&repo_ctx.pool).await?;
    let all_targets = repo::get_all_discount_targets(&repo_ctx.pool).await?;

    let now = Utc::now();
    let mut dtos = Vec::new();

    for rec in records {
        let targets: Vec<repo::DiscountTargetRecord> = all_targets
            .iter()
            .filter(|t| t.discount_id == rec.id)
            .cloned()
            .collect();
        dtos.push(resolve_discount_dto(now, rec, targets));
    }

    Ok(dtos)
}

pub async fn get_discount_by_id(
    repo_ctx: &RepositoryContext,
    id: i64,
) -> Result<DiscountDto, DiscountError> {
    let rec = repo::get_discount_by_id(&repo_ctx.pool, id)
        .await
        .map_err(|_| DiscountError::NotFound(format!("Discount #{} not found", id)))?;

    let targets = repo::get_discount_targets(&repo_ctx.pool, id).await?;
    Ok(resolve_discount_dto(Utc::now(), rec, targets))
}

pub async fn get_discount_by_code(
    repo_ctx: &RepositoryContext,
    code: &str,
) -> Result<Option<DiscountDto>, DiscountError> {
    let maybe_rec = repo::get_discount_by_code(&repo_ctx.pool, code).await?;
    match maybe_rec {
        Some(rec) => {
            let targets = repo::get_discount_targets(&repo_ctx.pool, rec.id).await?;
            Ok(Some(resolve_discount_dto(Utc::now(), rec, targets)))
        }
        None => Ok(None),
    }
}

pub async fn create_discount(
    repo_ctx: &RepositoryContext,
    input: CreateDiscountInput,
) -> Result<DiscountDto, DiscountError> {
    let code = input.code.trim();
    if code.is_empty() {
        return Err(DiscountError::Validation("Discount code is required".into()));
    }
    let name = input.name.trim();
    if name.is_empty() {
        return Err(DiscountError::Validation("Discount name is required".into()));
    }

    let discount_type = input.discount_type.trim().to_lowercase();
    if discount_type != "percentage" && discount_type != "flat" {
        return Err(DiscountError::Validation(
            "Discount type must be 'percentage' or 'flat'".into(),
        ));
    }

    if discount_type == "percentage" {
        if input.value <= 0.0 || input.value > 100.0 {
            return Err(DiscountError::Validation(
                "Percentage discount must be between 0.1% and 100%".into(),
            ));
        }
    } else if input.value <= 0.0 {
        return Err(DiscountError::Validation(
            "Flat discount value must be greater than 0 ETB".into(),
        ));
    }

    if let (Some(start), Some(end)) = (input.start_date, input.end_date) {
        if start > end {
            return Err(DiscountError::Validation(
                "Start date cannot be after end date".into(),
            ));
        }
    }

    let applies_to_all = input.applies_to_all.unwrap_or(true);

    let new_id = repo::create_discount(
        &repo_ctx.pool,
        code,
        name,
        input.description.as_deref(),
        &discount_type,
        input.value,
        input.start_date,
        input.end_date,
        input.max_uses,
        applies_to_all,
    )
    .await?;

    if !applies_to_all {
        if let Some(targets) = input.targets {
            let target_tuples: Vec<(String, i64)> = targets
                .into_iter()
                .map(|t| (t.target_type, t.target_id))
                .collect();
            repo::set_discount_targets(&repo_ctx.pool, new_id, &target_tuples).await?;
        }
    }

    get_discount_by_id(repo_ctx, new_id).await
}

pub async fn update_discount(
    repo_ctx: &RepositoryContext,
    id: i64,
    input: UpdateDiscountInput,
) -> Result<DiscountDto, DiscountError> {
    let code = input.code.trim();
    if code.is_empty() {
        return Err(DiscountError::Validation("Discount code is required".into()));
    }
    let name = input.name.trim();
    if name.is_empty() {
        return Err(DiscountError::Validation("Discount name is required".into()));
    }

    let discount_type = input.discount_type.trim().to_lowercase();
    if discount_type != "percentage" && discount_type != "flat" {
        return Err(DiscountError::Validation(
            "Discount type must be 'percentage' or 'flat'".into(),
        ));
    }

    if discount_type == "percentage" {
        if input.value <= 0.0 || input.value > 100.0 {
            return Err(DiscountError::Validation(
                "Percentage discount must be between 0.1% and 100%".into(),
            ));
        }
    } else if input.value <= 0.0 {
        return Err(DiscountError::Validation(
            "Flat discount value must be greater than 0 ETB".into(),
        ));
    }

    if let (Some(start), Some(end)) = (input.start_date, input.end_date) {
        if start > end {
            return Err(DiscountError::Validation(
                "Start date cannot be after end date".into(),
            ));
        }
    }

    let applies_to_all = input.applies_to_all.unwrap_or(true);

    let affected = repo::update_discount(
        &repo_ctx.pool,
        id,
        code,
        name,
        input.description.as_deref(),
        &discount_type,
        input.value,
        input.start_date,
        input.end_date,
        input.is_active,
        input.max_uses,
        applies_to_all,
    )
    .await?;

    if affected == 0 {
        return Err(DiscountError::NotFound(format!("Discount #{} not found", id)));
    }

    if !applies_to_all {
        if let Some(targets) = input.targets {
            let target_tuples: Vec<(String, i64)> = targets
                .into_iter()
                .map(|t| (t.target_type, t.target_id))
                .collect();
            repo::set_discount_targets(&repo_ctx.pool, id, &target_tuples).await?;
        }
    } else {
        // Clear targets if set to applies to all
        repo::set_discount_targets(&repo_ctx.pool, id, &[]).await?;
    }

    get_discount_by_id(repo_ctx, id).await
}

pub async fn delete_discount(
    repo_ctx: &RepositoryContext,
    id: i64,
) -> Result<bool, DiscountError> {
    let affected = repo::delete_discount(&repo_ctx.pool, id).await?;
    if affected == 0 {
        return Err(DiscountError::NotFound(format!("Discount #{} not found", id)));
    }
    Ok(true)
}

pub async fn get_active_discounts_for_target(
    repo_ctx: &RepositoryContext,
    target_type: &str,
    target_id: i64,
) -> Result<Vec<DiscountDto>, DiscountError> {
    let records = repo::get_active_discounts_for_target(&repo_ctx.pool, target_type, target_id).await?;
    let now = Utc::now();
    let mut dtos = Vec::new();

    for rec in records {
        let targets = repo::get_discount_targets(&repo_ctx.pool, rec.id).await?;
        dtos.push(resolve_discount_dto(now, rec, targets));
    }

    Ok(dtos)
}

pub async fn calculate_discount(
    repo_ctx: &RepositoryContext,
    code_or_id: &str,
    target_type: Option<&str>,
    target_id: Option<i64>,
    original_amount: f64,
) -> Result<CalculateDiscountResult, DiscountError> {
    let trimmed = code_or_id.trim();
    if trimmed.is_empty() {
        return Err(DiscountError::Validation("Discount code is required".into()));
    }

    let rec = if let Ok(id) = trimmed.parse::<i64>() {
        repo::get_discount_by_id(&repo_ctx.pool, id).await.ok()
    } else {
        None
    };

    let discount = match rec {
        Some(d) => d,
        None => repo::get_discount_by_code(&repo_ctx.pool, trimmed)
            .await?
            .ok_or_else(|| DiscountError::NotFound(format!("Discount code '{}' not found", trimmed)))?,
    };

    let now = Utc::now();

    // Check active
    if discount.is_active == 0 {
        return Ok(CalculateDiscountResult {
            discount_id: discount.id,
            discount_code: discount.code,
            discount_name: discount.name,
            discount_type: discount.discount_type,
            discount_value: discount.value,
            original_amount,
            discount_amount: 0.0,
            final_amount: original_amount,
            is_valid: false,
            error_message: Some("This discount is currently deactivated.".into()),
        });
    }

    // Check dates
    if let Some(start) = discount.start_date {
        if now < start {
            return Ok(CalculateDiscountResult {
                discount_id: discount.id,
                discount_code: discount.code,
                discount_name: discount.name,
                discount_type: discount.discount_type,
                discount_value: discount.value,
                original_amount,
                discount_amount: 0.0,
                final_amount: original_amount,
                is_valid: false,
                error_message: Some("This discount promotion has not started yet.".into()),
            });
        }
    }

    if let Some(end) = discount.end_date {
        if now > end {
            return Ok(CalculateDiscountResult {
                discount_id: discount.id,
                discount_code: discount.code,
                discount_name: discount.name,
                discount_type: discount.discount_type,
                discount_value: discount.value,
                original_amount,
                discount_amount: 0.0,
                final_amount: original_amount,
                is_valid: false,
                error_message: Some("This discount code has expired.".into()),
            });
        }
    }

    // Check max uses
    if let Some(max) = discount.max_uses {
        if discount.times_used >= max {
            return Ok(CalculateDiscountResult {
                discount_id: discount.id,
                discount_code: discount.code,
                discount_name: discount.name,
                discount_type: discount.discount_type,
                discount_value: discount.value,
                original_amount,
                discount_amount: 0.0,
                final_amount: original_amount,
                is_valid: false,
                error_message: Some("This discount has reached its maximum usage limit.".into()),
            });
        }
    }

    // Check target eligibility
    if discount.applies_to_all == 0 {
        if let (Some(tt), Some(ti)) = (target_type, target_id) {
            let targets = repo::get_discount_targets(&repo_ctx.pool, discount.id).await?;
            let is_matched = targets
                .iter()
                .any(|t| t.target_type == tt && t.target_id == ti);

            if !is_matched {
                return Ok(CalculateDiscountResult {
                    discount_id: discount.id,
                    discount_code: discount.code,
                    discount_name: discount.name,
                    discount_type: discount.discount_type,
                    discount_value: discount.value,
                    original_amount,
                    discount_amount: 0.0,
                    final_amount: original_amount,
                    is_valid: false,
                    error_message: Some("This discount is not applicable to the selected service.".into()),
                });
            }
        }
    }

    // Calculate amounts & enforce restriction
    let discount_amount = match discount.discount_type.as_str() {
        "percentage" => (original_amount * (discount.value / 100.0)).round(),
        "flat" => {
            if discount.value > original_amount {
                return Ok(CalculateDiscountResult {
                    discount_id: discount.id,
                    discount_code: discount.code,
                    discount_name: discount.name,
                    discount_type: discount.discount_type,
                    discount_value: discount.value,
                    original_amount,
                    discount_amount: 0.0,
                    final_amount: original_amount,
                    is_valid: false,
                    error_message: Some(format!(
                        "Flat discount of {} ETB exceeds service price of {} ETB.",
                        discount.value, original_amount
                    )),
                });
            }
            discount.value
        }
        _ => 0.0,
    };

    let final_amount = (original_amount - discount_amount).max(0.0);

    Ok(CalculateDiscountResult {
        discount_id: discount.id,
        discount_code: discount.code,
        discount_name: discount.name,
        discount_type: discount.discount_type,
        discount_value: discount.value,
        original_amount,
        discount_amount,
        final_amount,
        is_valid: true,
        error_message: None,
    })
}

/// A discount the server has checked and priced for one sale, with its use counted.
#[derive(Debug, Clone)]
pub struct AppliedDiscount {
    pub id: i64,
    pub code: String,
    /// What it takes off, worked out here rather than taken from the screen.
    pub amount: f64,
}

/// Checks a discount code for a sale and works out what it takes off, by the same
/// rules as the preview the desk sees, then counts one use.
///
/// The amount used to come from the screen, and the code was only looked up to see
/// that it existed: a switched-off, expired or used-up code, one meant for another
/// plan, or a 10% code sent with a bigger amount all went through. Now the sale is
/// refused with the reason instead, so every discount in the books is one the rules
/// allowed.
///
/// No code is `Ok(None)`. `target` is what is being sold ("membership", "addon",
/// "drop_in" and its id); without one, only the code's own rules are checked.
pub async fn apply(
    repo_ctx: &RepositoryContext,
    code: Option<&str>,
    target: Option<(&str, i64)>,
    price: f64,
) -> Result<Option<AppliedDiscount>, String> {
    let Some(code) = code.map(str::trim).filter(|c| !c.is_empty()) else {
        return Ok(None);
    };
    let checked = calculate_discount(repo_ctx, code, target.map(|t| t.0), target.map(|t| t.1), price)
        .await
        .map_err(|e| match e {
            DiscountError::NotFound(_) => format!("Discount code '{}' does not exist.", code),
            DiscountError::Validation(m) | DiscountError::Conflict(m) => m,
            DiscountError::Database => "The discount could not be checked. Nothing was saved.".to_string(),
        })?;
    if !checked.is_valid {
        return Err(checked
            .error_message
            .unwrap_or_else(|| format!("Discount code '{}' cannot be used here.", code)));
    }
    let _ = repo::increment_discount_usage(&repo_ctx.pool, checked.discount_id).await;
    Ok(Some(AppliedDiscount {
        id: checked.discount_id,
        code: checked.discount_code,
        amount: checked.discount_amount,
    }))
}

/// Gives back a use taken by [`apply`] for a sale that was then undone.
pub async fn release_use(repo_ctx: &RepositoryContext, used: Option<&AppliedDiscount>) {
    if let Some(d) = used {
        let _ = repo::decrement_discount_usage(&repo_ctx.pool, d.id).await;
    }
}
