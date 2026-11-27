use serde::{Deserialize, Serialize};

use crate::repository::{service as repo, RepositoryContext};

#[derive(Debug, Serialize)]
pub struct ServiceDto {
    pub id: i64,
    pub name: String,
    pub period: i64,
    pub price: f64,
    pub category: String,
    pub color: Option<String>,
    pub description: Option<String>,
    pub max_usage_count: Option<i64>,
    pub usage_type: String,
    pub status: String,
    pub group_size: Option<i64>,
    pub group_pricing: Option<String>,
    pub group_open_ended: bool,
}

impl From<repo::ServiceRecord> for ServiceDto {
    fn from(rec: repo::ServiceRecord) -> Self {
        ServiceDto {
            id: rec.id,
            name: rec.name,
            period: rec.period,
            price: rec.price,
            category: rec.category,
            color: rec.color,
            description: rec.description,
            max_usage_count: rec.max_usage_count,
            usage_type: rec.usage_type,
            status: rec.status,
            group_size: rec.group_size,
            group_pricing: rec.group_pricing,
            group_open_ended: rec.group_open_ended,
        }
    }
}

#[derive(Debug, Serialize)]
pub struct ServiceCategoryCountDto {
    pub category: String,
    pub count: i64,
}

#[derive(Debug, Deserialize)]
pub struct CreateServiceInput {
    pub name: String,
    pub period: i64,
    pub price: f64,
    pub category: String,
    pub color: Option<String>,
    pub description: Option<String>,
    pub max_usage_count: Option<i64>,
    pub usage_type: String, // limited | unlimited
    pub status: String,     // active | inactive
    /// Makes this a group plan taken by this many people. Absent = ordinary plan.
    #[serde(default)]
    pub group_size: Option<i64>,
    /// 'total' | 'per_person'; required with `group_size`.
    #[serde(default)]
    pub group_pricing: Option<String>,
    /// `group_size` is a minimum ("N or more"); needs 'per_person' pricing.
    #[serde(default)]
    pub group_open_ended: bool,
}

#[derive(Debug, Deserialize)]
pub struct UpdateServiceInput {
    pub name: String,
    pub period: i64,
    pub price: f64,
    pub category: String,
    pub color: Option<String>,
    pub description: Option<String>,
    pub max_usage_count: Option<i64>,
    pub usage_type: String,
    pub status: String,
    #[serde(default)]
    pub group_size: Option<i64>,
    #[serde(default)]
    pub group_pricing: Option<String>,
    #[serde(default)]
    pub group_open_ended: bool,
}

#[derive(Debug, thiserror::Error, Serialize)]
pub enum ServiceError {
    #[error("validation_failed: {0}")]
    Validation(String),
    #[error("not_found")]
    NotFound,
    #[error("conflict: {0}")]
    Conflict(String),
    #[error("database_error")]
    Database,
}

impl From<sqlx::Error> for ServiceError {
    fn from(e: sqlx::Error) -> Self {
        match e {
            sqlx::Error::RowNotFound => ServiceError::NotFound,
            _ => ServiceError::Database,
        }
    }
}

fn validate(input: &CreateServiceInput) -> Result<(), ServiceError> {
    if input.name.trim().is_empty() {
        return Err(ServiceError::Validation("name is required".into()));
    }
    if input.period <= 0 {
        return Err(ServiceError::Validation("period must be > 0".into()));
    }
    if input.price < 0.0 {
        return Err(ServiceError::Validation("price must be >= 0".into()));
    }
    if let Some(max) = input.max_usage_count {
        if max < 0 {
            return Err(ServiceError::Validation("max_usage_count must be >= 0".into()));
        }
        if max > input.period {
            return Err(ServiceError::Validation(
                "max_usage_count cannot be greater than period".into(),
            ));
        }
    }
    if input.usage_type != "limited" && input.usage_type != "unlimited" {
        return Err(ServiceError::Validation("usage_type must be limited|unlimited".into()));
    }
    if input.status != "active" && input.status != "inactive" {
        return Err(ServiceError::Validation("status must be active|inactive".into()));
    }
    if let Some(size) = input.group_size {
        if !(2..=50).contains(&size) {
            return Err(ServiceError::Validation("group size must be between 2 and 50".into()));
        }
        match input.group_pricing.as_deref() {
            Some("total") | Some("per_person") => {}
            _ => {
                return Err(ServiceError::Validation(
                    "a group plan needs its price set as 'total' or 'per_person'".into(),
                ))
            }
        }
        // "N or more" can only be priced per person, or the charge would not follow
        // the number of people.
        if input.group_open_ended && input.group_pricing.as_deref() != Some("per_person") {
            return Err(ServiceError::Validation(
                "a group plan for a minimum number of people must be priced per person".into(),
            ));
        }
    }
    Ok(())
}

/// The group fields as stored: all set on a group plan, all empty otherwise, so an
/// ordinary plan never carries a stray pricing mode.
fn group_fields(size: Option<i64>, pricing: &Option<String>, open_ended: bool) -> (Option<i64>, Option<&str>, bool) {
    match size {
        Some(n) => (Some(n), pricing.as_deref(), open_ended),
        None => (None, None, false),
    }
}

fn validate_update(input: &UpdateServiceInput) -> Result<(), ServiceError> {
    validate(&CreateServiceInput {
        name: input.name.clone(),
        period: input.period,
        price: input.price,
        category: input.category.clone(),
        color: input.color.clone(),
        description: input.description.clone(),
        max_usage_count: input.max_usage_count,
        usage_type: input.usage_type.clone(),
        status: input.status.clone(),
        group_size: input.group_size,
        group_pricing: input.group_pricing.clone(),
        group_open_ended: input.group_open_ended,
    })
}

pub async fn create_service(
    repo_ctx: &RepositoryContext,
    input: CreateServiceInput,
) -> Result<ServiceDto, ServiceError> {
    validate(&input)?;
    let (group_size, group_pricing, group_open_ended) =
        group_fields(input.group_size, &input.group_pricing, input.group_open_ended);
    let rec = repo::insert_service(
        &repo_ctx.pool,
        &input.name,
        input.period,
        input.price,
        &input.category,
        input.color.as_deref(),
        input.description.as_deref(),
        input.max_usage_count,
        &input.usage_type,
        &input.status,
        group_size,
        group_pricing,
        group_open_ended,
    )
    .await?;

    // Mark for sync
    let _ = crate::service::sync::mark_for_sync(&repo_ctx.pool, "service", rec.id).await;
    
    Ok(ServiceDto::from(rec))
}

pub async fn list_services(
    repo_ctx: &RepositoryContext,
    limit: Option<i64>,
    offset: Option<i64>,
) -> Result<Vec<ServiceDto>, ServiceError> {
    let items = repo::list_services(&repo_ctx.pool, limit, offset).await?;
    Ok(items
        .into_iter()
        .map(ServiceDto::from)
        .collect())
}

pub async fn count_service_categories(
    repo_ctx: &RepositoryContext,
) -> Result<Vec<ServiceCategoryCountDto>, ServiceError> {
    let rows = repo::count_services_by_category(&repo_ctx.pool).await?;
    Ok(rows
        .into_iter()
        .map(|r| ServiceCategoryCountDto {
            category: r.category,
            count: r.count,
        })
        .collect())
}

pub async fn update_service(
    repo_ctx: &RepositoryContext,
    id: i64,
    input: UpdateServiceInput,
) -> Result<ServiceDto, ServiceError> {
    validate_update(&input)?;
    let (group_size, group_pricing, group_open_ended) =
        group_fields(input.group_size, &input.group_pricing, input.group_open_ended);
    let previous = repo::get_service_by_id(&repo_ctx.pool, id).await?;
    let rec = repo::update_service(
        &repo_ctx.pool,
        id,
        &input.name,
        input.period,
        input.price,
        &input.category,
        input.color.as_deref(),
        input.description.as_deref(),
        input.max_usage_count,
        &input.usage_type,
        &input.status,
        group_size,
        group_pricing,
        group_open_ended,
    )
    .await?;

    // If period changed and service is active, update subscribed members' end dates
    if previous.period != rec.period && rec.status == "active" {
        // Extend or shorten based on delta days from now, resetting used count if needed
        let delta_days = rec.period - previous.period;
        
        // Get affected member IDs before updating
        let affected_member_ids: Vec<i64> = sqlx::query_scalar::<_, i64>(
            "SELECT id FROM member WHERE service_id = ? AND subscription_status = 'active'"
        )
        .bind(rec.id)
        .fetch_all(&repo_ctx.pool)
        .await
        .map_err(|_| ServiceError::Database)?;
        
        // Update active subscriptions of members on this service
        // Note: We do this best-effort; errors bubble as Database and surface to caller
        sqlx::query(
            "UPDATE member SET \
                subscription_end_date = datetime(subscription_end_date, CASE WHEN ? >= 0 THEN ('+' || ? || ' days') ELSE ('' || ? || ' days') END), \
                updated_at = CURRENT_TIMESTAMP \
             WHERE service_id = ? AND subscription_status = 'active'"
        )
        .bind(delta_days)
        .bind(delta_days)
        .bind(delta_days) // negative works as '-N days'
        .bind(rec.id)
        .execute(&repo_ctx.pool)
        .await
        .map_err(|_| ServiceError::Database)?;
        
        // Mark all affected members for sync
        for member_id in affected_member_ids {
            let _ = crate::service::sync::mark_for_sync(&repo_ctx.pool, "member", member_id).await;
        }
    }
    
    // Mark for sync
    let _ = crate::service::sync::mark_for_sync(&repo_ctx.pool, "service", id).await;
    
    Ok(ServiceDto::from(rec))
}

pub async fn delete_service(
    repo_ctx: &RepositoryContext,
    id: i64,
) -> Result<u64, ServiceError> {
    let member_count = repo::count_members_for_service(&repo_ctx.pool, id).await?;
    if member_count > 0 {
        return Err(ServiceError::Conflict(format!(
            "{} member{} on this plan. Set it to inactive instead to stop selling it; their \
             history is kept.",
            member_count,
            if member_count == 1 { " is" } else { "s are" }
        )));
    }
    let affected = repo::delete_service(&repo_ctx.pool, id).await?;
    if affected == 0 {
        return Err(ServiceError::NotFound);
    }
    Ok(affected)
}


