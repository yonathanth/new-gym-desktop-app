use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::repository::service_usage as repo;
use crate::repository::RepositoryContext;
use crate::service::financial::{create_transaction, CreateTransactionInput};

#[derive(Debug, Error)]
pub enum ServiceUsageError {
    #[error("Database error: {0}")]
    Database(#[from] sqlx::Error),
    #[error("Not found: {0}")]
    NotFound(String),
    #[error("Validation error: {0}")]
    Validation(String),
}

// ---------------------------------------------------------------------------
// DTOs & Inputs
// ---------------------------------------------------------------------------

#[derive(Debug, Serialize, Deserialize)]
pub struct UsageServiceDto {
    pub id: i64,
    pub name: String,
    pub category: String,
    pub description: Option<String>,
    pub price: f64,
    pub status: String,
    pub color: Option<String>,
    pub created_at: String,
    pub updated_at: String,
    /// Hours a drop-in of this service opens the door. None: a Daily pass uses the
    /// hours in Settings, anything else does not open it; 0: never opens it.
    pub door_access_hours: Option<i64>,
}

impl From<repo::UsageServiceRecord> for UsageServiceDto {
    fn from(r: repo::UsageServiceRecord) -> Self {
        Self {
            id: r.id,
            name: r.name,
            category: r.category,
            description: r.description,
            price: r.price,
            status: r.status,
            color: r.color,
            door_access_hours: r.door_access_hours,
            created_at: r.created_at.to_rfc3339(),
            updated_at: r.updated_at.to_rfc3339(),
        }
    }
}

#[derive(Debug, Deserialize)]
pub struct CreateUsageServiceInput {
    pub name: String,
    pub category: String,
    pub description: Option<String>,
    pub price: f64,
    pub color: Option<String>,
    #[serde(default)]
    pub door_access_hours: Option<i64>,
}

#[derive(Debug, Deserialize)]
pub struct UpdateUsageServiceInput {
    pub name: String,
    pub category: String,
    pub description: Option<String>,
    pub price: f64,
    pub status: String,
    pub color: Option<String>,
    #[serde(default)]
    pub door_access_hours: Option<i64>,
}

/// Longest a drop-in may open the door: a week, for multi-day passes.
pub const MAX_DOOR_ACCESS_HOURS: i64 = 168;

fn check_door_hours(hours: Option<i64>) -> Result<(), ServiceUsageError> {
    match hours {
        Some(h) if !(0..=MAX_DOOR_ACCESS_HOURS).contains(&h) => Err(ServiceUsageError::Validation(format!(
            "Door access must be between 0 and {} hours",
            MAX_DOOR_ACCESS_HOURS
        ))),
        _ => Ok(()),
    }
}

#[derive(Debug, Serialize, Deserialize)]
pub struct ServiceUsageDto {
    pub id: i64,
    pub usage_service_id: i64,
    pub customer_type: String,
    pub member_id: Option<i64>,
    pub customer_name: String,
    pub customer_phone: Option<String>,
    pub quantity: i64,
    pub unit_price: f64,
    pub total_amount: f64,
    pub payment_method_id: Option<i64>,
    pub payment_status: String,
    pub usage_date: String,
    pub notes: Option<String>,
    pub transaction_id: Option<i64>,
    pub created_at: String,
    pub updated_at: String,
    pub service_name: String,
    pub service_category: String,
    pub service_color: Option<String>,
    pub payment_method_name: Option<String>,
    /// The staff member's name, or the typed one.
    pub trainer_name: Option<String>,
    /// Door access opened by a day pass just recorded (DS-F881 terminals only).
    #[serde(default, skip_deserializing, skip_serializing_if = "Option::is_none")]
    pub door_access: Option<crate::service::dsf881_sync::DayPassAccess>,
    /// Why a day pass just recorded did not open the door, when it didn't.
    #[serde(default, skip_deserializing, skip_serializing_if = "Option::is_none")]
    pub door_access_error: Option<String>,
}

impl From<repo::ServiceUsageWithJoins> for ServiceUsageDto {
    fn from(r: repo::ServiceUsageWithJoins) -> Self {
        Self {
            id: r.id,
            usage_service_id: r.usage_service_id,
            customer_type: r.customer_type,
            member_id: r.member_id,
            customer_name: r.customer_name,
            customer_phone: r.customer_phone,
            quantity: r.quantity,
            unit_price: r.unit_price,
            total_amount: r.total_amount,
            payment_method_id: r.payment_method_id,
            payment_status: r.payment_status,
            usage_date: r.usage_date.to_rfc3339(),
            notes: r.notes,
            transaction_id: r.transaction_id,
            created_at: r.created_at.to_rfc3339(),
            updated_at: r.updated_at.to_rfc3339(),
            service_name: r.service_name,
            service_category: r.service_category,
            service_color: r.service_color,
            payment_method_name: r.payment_method_name,
            trainer_name: r.trainer_name,
            door_access: None,
            door_access_error: None,
        }
    }
}

#[derive(Debug, Deserialize)]
pub struct RecordServiceUsageInput {
    pub usage_service_id: i64,
    pub customer_type: String, // "member" or "walk_in"
    pub member_id: Option<i64>,
    pub customer_name: Option<String>,
    pub customer_phone: Option<String>,
    pub quantity: Option<i64>,
    pub payment_method_id: Option<i64>,
    pub usage_date: Option<DateTime<Utc>>,
    pub notes: Option<String>,
    /// Whoever ran it: a staff member, or a typed name for someone not on staff.
    pub trainer_staff_id: Option<i64>,
    pub trainer_name: Option<String>,
    /// A discount applied to this sale, by code; the server works out what it takes off.
    pub discount_code: Option<String>,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct ServiceUsageStatsDto {
    pub today_count: i64,
    pub today_revenue: f64,
    pub total_count: i64,
    pub member_count: i64,
    pub walk_in_count: i64,
}

// ---------------------------------------------------------------------------
// Service Catalog Functions
// ---------------------------------------------------------------------------

pub async fn create_usage_service(
    repo_ctx: &RepositoryContext,
    input: CreateUsageServiceInput,
) -> Result<UsageServiceDto, ServiceUsageError> {
    let name = input.name.trim();
    if name.is_empty() {
        return Err(ServiceUsageError::Validation("Service name cannot be empty".into()));
    }
    if input.price < 0.0 {
        return Err(ServiceUsageError::Validation("Price cannot be negative".into()));
    }
    check_door_hours(input.door_access_hours)?;

    let rec = repo::insert_usage_service(
        &repo_ctx.pool,
        name,
        &input.category,
        input.description.as_deref(),
        input.price,
        input.color.as_deref(),
        input.door_access_hours,
    )
    .await?;

    Ok(rec.into())
}

pub async fn update_usage_service(
    repo_ctx: &RepositoryContext,
    id: i64,
    input: UpdateUsageServiceInput,
) -> Result<UsageServiceDto, ServiceUsageError> {
    let name = input.name.trim();
    if name.is_empty() {
        return Err(ServiceUsageError::Validation("Service name cannot be empty".into()));
    }
    if input.price < 0.0 {
        return Err(ServiceUsageError::Validation("Price cannot be negative".into()));
    }
    check_door_hours(input.door_access_hours)?;

    let rec = repo::update_usage_service(
        &repo_ctx.pool,
        id,
        name,
        &input.category,
        input.description.as_deref(),
        input.price,
        &input.status,
        input.color.as_deref(),
        input.door_access_hours,
    )
    .await?;

    Ok(rec.into())
}

pub async fn delete_usage_service(
    repo_ctx: &RepositoryContext,
    id: i64,
) -> Result<bool, ServiceUsageError> {
    // Recorded drop-ins point at this service; deleting it would orphan their sales.
    let (used,): (i64,) = sqlx::query_as("SELECT COUNT(*) FROM service_usage WHERE usage_service_id = ?")
        .bind(id)
        .fetch_one(&repo_ctx.pool)
        .await?;
    if used > 0 {
        return Err(ServiceUsageError::Validation(format!(
            "{} drop-in{} recorded for this service. Set it to inactive instead to stop selling \
             it; the records are kept.",
            used,
            if used == 1 { " is" } else { "s are" }
        )));
    }
    let deleted = repo::delete_usage_service(&repo_ctx.pool, id).await?;
    Ok(deleted)
}

pub async fn get_usage_service(
    repo_ctx: &RepositoryContext,
    id: i64,
) -> Result<UsageServiceDto, ServiceUsageError> {
    let rec = repo::get_usage_service_by_id(&repo_ctx.pool, id)
        .await
        .map_err(|_| ServiceUsageError::NotFound(format!("Usage service #{} not found", id)))?;
    Ok(rec.into())
}

pub async fn list_usage_services(
    repo_ctx: &RepositoryContext,
    category: Option<String>,
    status: Option<String>,
) -> Result<Vec<UsageServiceDto>, ServiceUsageError> {
    let records = repo::list_usage_services(
        &repo_ctx.pool,
        category.as_deref(),
        status.as_deref(),
    )
    .await?;

    Ok(records.into_iter().map(Into::into).collect())
}

// ---------------------------------------------------------------------------
// Service Usage Operations & Financial Integration
// ---------------------------------------------------------------------------

/// One service in a drop-in visit.
#[derive(Debug, Deserialize)]
pub struct VisitItemInput {
    pub usage_service_id: i64,
    pub quantity: Option<i64>,
}

/// A drop-in visit: one customer, one or more services, one payment method and at
/// most one discount. There is no amount in it: the price comes from the service list.
#[derive(Debug, Deserialize)]
pub struct RecordVisitInput {
    pub items: Vec<VisitItemInput>,
    pub customer_type: String, // "member" or "walk_in"
    pub member_id: Option<i64>,
    pub customer_name: Option<String>,
    pub customer_phone: Option<String>,
    pub payment_method_id: Option<i64>,
    pub usage_date: Option<DateTime<Utc>>,
    pub notes: Option<String>,
    pub trainer_staff_id: Option<i64>,
    pub trainer_name: Option<String>,
    pub discount_code: Option<String>,
}

/// Records one service on its own; a visit of one.
pub async fn record_service_usage(
    repo_ctx: &RepositoryContext,
    input: RecordServiceUsageInput,
) -> Result<ServiceUsageDto, ServiceUsageError> {
    let mut recorded = record_visit(
        repo_ctx,
        RecordVisitInput {
            items: vec![VisitItemInput { usage_service_id: input.usage_service_id, quantity: input.quantity }],
            customer_type: input.customer_type,
            member_id: input.member_id,
            customer_name: input.customer_name,
            customer_phone: input.customer_phone,
            payment_method_id: input.payment_method_id,
            usage_date: input.usage_date,
            notes: input.notes,
            trainer_staff_id: input.trainer_staff_id,
            trainer_name: input.trainer_name,
            discount_code: input.discount_code,
        },
    )
    .await?;
    Ok(recorded.remove(0))
}

/// Shares a visit's discount out over its services, largest first, never taking a
/// service below nothing. Mostly it all lands on one service, so one payment carries
/// the discount and the usage report counts the visit once.
fn allocate_discount(subtotals: &[f64], discount: f64) -> Vec<f64> {
    let mut order: Vec<usize> = (0..subtotals.len()).collect();
    order.sort_by(|&a, &b| subtotals[b].partial_cmp(&subtotals[a]).unwrap_or(std::cmp::Ordering::Equal));
    let mut left = (discount * 100.0).round() / 100.0;
    let mut shares = vec![0.0; subtotals.len()];
    for i in order {
        if left <= 0.0 {
            break;
        }
        let share = left.min(subtotals[i]);
        shares[i] = share;
        left = ((left - share) * 100.0).round() / 100.0;
    }
    shares
}

/// Records a drop-in visit, priced by the server.
///
/// The desk used to send the total, and could type any total it liked, so a visit
/// could be booked at a price nobody could explain. Now each service is charged at
/// its listed price times the quantity, less a discount the server checks and
/// prices. Everything is saved, or nothing: a payment that cannot be recorded takes
/// the whole visit back out.
pub async fn record_visit(
    repo_ctx: &RepositoryContext,
    input: RecordVisitInput,
) -> Result<Vec<ServiceUsageDto>, ServiceUsageError> {
    if input.items.is_empty() {
        return Err(ServiceUsageError::Validation("Choose at least one service".into()));
    }

    // 1. Every service exists and is on sale.
    let mut lines = Vec::with_capacity(input.items.len());
    for item in &input.items {
        let service = repo::get_usage_service_by_id(&repo_ctx.pool, item.usage_service_id)
            .await
            .map_err(|_| {
                ServiceUsageError::NotFound(format!("Usage service #{} not found", item.usage_service_id))
            })?;
        if service.status != "active" {
            return Err(ServiceUsageError::Validation(format!(
                "Service '{}' is currently inactive",
                service.name
            )));
        }
        let quantity = item.quantity.unwrap_or(1).max(1);
        let subtotal = service.price * quantity as f64;
        lines.push((service, quantity, subtotal));
    }

    // 2. Validate customer & extract info
    let (member_id, customer_name, customer_phone) = match input.customer_type.as_str() {
        "member" => {
            let mid = input.member_id.ok_or_else(|| {
                ServiceUsageError::Validation("Member must be selected for member usage".into())
            })?;
            let member = crate::repository::member::get_member_by_id(&repo_ctx.pool, mid)
                .await
                .map_err(|_| ServiceUsageError::NotFound(format!("Member #{} not found", mid)))?;
            (Some(mid), member.full_name, Some(member.phone_number))
        }
        "walk_in" => {
            let name = input
                .customer_name
                .as_deref()
                .unwrap_or("")
                .trim()
                .to_string();
            if name.is_empty() {
                return Err(ServiceUsageError::Validation(
                    "Customer name is required for walk-in usage".into(),
                ));
            }
            (None, name, input.customer_phone.clone())
        }
        other => {
            return Err(ServiceUsageError::Validation(format!(
                "Invalid customer type: '{}'",
                other
            )));
        }
    };
    let usage_date = input.usage_date.unwrap_or_else(Utc::now);

    // 3. One discount on the whole visit, checked and priced here. A code limited to
    // particular services is checked against the service when there is only one.
    let subtotals: Vec<f64> = lines.iter().map(|l| l.2).collect();
    let visit_total: f64 = subtotals.iter().sum();
    let target = match lines.as_slice() {
        [(service, _, _)] => Some(("drop_in", service.id)),
        _ => None,
    };
    let discount = crate::service::discount::apply(repo_ctx, input.discount_code.as_deref(), target, visit_total)
        .await
        .map_err(ServiceUsageError::Validation)?;
    let shares = allocate_discount(&subtotals, discount.as_ref().map_or(0.0, |d| d.amount));

    // The payment method and category are the same for the whole visit. A visit that
    // costs anything is booked with the method the desk chose, never a guessed one.
    let charged = visit_total - discount.as_ref().map_or(0.0, |d| d.amount);
    if charged > 0.0 && input.payment_method_id.is_none() {
        crate::service::discount::release_use(repo_ctx, discount.as_ref()).await;
        return Err(ServiceUsageError::Validation(
            crate::service::additional_service::PAYMENT_METHOD_REQUIRED.into(),
        ));
    }
    let resolved_pm_id = input.payment_method_id;
    let mut category_id = crate::repository::financial::get_income_category_by_name(&repo_ctx.pool, "Drop-in")
        .await
        .ok()
        .flatten()
        .map(|c| c.id);
    if category_id.is_none() {
        category_id = crate::repository::financial::get_income_category_by_name(&repo_ctx.pool, "Other")
            .await
            .ok()
            .flatten()
            .map(|c| c.id);
    }
    let customer_label = if input.customer_type == "member" {
        format!("Member: {}", customer_name)
    } else {
        format!("Walk-in: {}", customer_name)
    };
    let typed_trainer = input
        .trainer_name
        .as_deref()
        .map(str::trim)
        .filter(|n| !n.is_empty());

    // Names shown with the result. They are of rows that existed before this sale, so
    // any connection sees them; if one cannot be read the sale still stands.
    let payment_method_name: Option<String> = match input.payment_method_id {
        Some(pm) => sqlx::query_scalar("SELECT name FROM payment_method WHERE id = ?")
            .bind(pm)
            .fetch_optional(&repo_ctx.pool)
            .await
            .ok()
            .flatten(),
        None => None,
    };
    let trainer_display: Option<String> = match input.trainer_staff_id {
        Some(sid) => sqlx::query_scalar("SELECT full_name FROM staff WHERE id = ?")
            .bind(sid)
            .fetch_optional(&repo_ctx.pool)
            .await
            .ok()
            .flatten(),
        None => typed_trainer.map(str::to_string),
    };

    // 4. Each service: its usage line and, when it costs anything, its payment.
    //
    // The result is built from the row the insert returned, not read back afterwards:
    // the pool's other connections can hold an older WAL snapshot that does not have
    // the new row yet, and that read-back failed sales that had been saved (the desk
    // saw "no rows returned ..." and could sell the same visit twice).
    let mut out: Vec<ServiceUsageDto> = Vec::with_capacity(lines.len());
    let mut saved_usages: Vec<i64> = Vec::new();
    let mut saved_payments: Vec<i64> = Vec::new();
    let mut failure: Option<ServiceUsageError> = None;
    for ((service, quantity, subtotal), share) in lines.iter().zip(shares.iter()) {
        let amount = ((subtotal - share) * 100.0).round() / 100.0;
        let rec = match repo::insert_service_usage(
            &repo_ctx.pool,
            service.id,
            &input.customer_type,
            member_id,
            &customer_name,
            customer_phone.as_deref(),
            *quantity,
            service.price,
            amount.max(0.0),
            input.payment_method_id,
            usage_date,
            input.notes.as_deref(),
            None,
        )
        .await
        {
            Ok(r) => r,
            Err(e) => {
                failure = Some(e.into());
                break;
            }
        };
        saved_usages.push(rec.id);

        if input.trainer_staff_id.is_some() || typed_trainer.is_some() {
            let r = sqlx::query("UPDATE service_usage SET trainer_staff_id = ?, trainer_name = ? WHERE id = ?")
                .bind(input.trainer_staff_id)
                // A picked staff member wins; the typed name is only for someone off the list.
                .bind(if input.trainer_staff_id.is_some() { None } else { typed_trainer })
                .bind(rec.id)
                .execute(&repo_ctx.pool)
                .await;
            if let Err(e) = r {
                failure = Some(e.into());
                break;
            }
        }

        let mut transaction_id = rec.transaction_id;
        if amount > 0.0 {
            let discounted = *share > 0.0;
            let tx_input = CreateTransactionInput {
                transaction_type: "income".to_string(),
                amount,
                transaction_date: Utc::now(),
                description: format!("Usage: {} ({})", service.name, customer_label),
                member_id,
                service_id: None,
                payment_method_id: resolved_pm_id,
                income_category_id: category_id,
                payment_status: Some("paid".to_string()),
                subscription_period_start: None,
                subscription_period_end: None,
                expense_category_id: None,
                vendor: None,
                receipt_url: None,
                notes: input.notes.clone(),
                reference_transaction_id: None,
                original_amount: discounted.then_some(*subtotal),
                discount_amount: discounted.then_some(*share),
                discount_id: discount.as_ref().filter(|_| discounted).map(|d| d.id),
                discount_code: discount.as_ref().filter(|_| discounted).map(|d| d.code.clone()),
                additional_service_id: None,
                usage_service_id: Some(service.id),
            };
            match create_transaction(repo_ctx, tx_input).await {
                Ok(tx) => {
                    saved_payments.push(tx.id);
                    if repo::update_service_usage_transaction_id(&repo_ctx.pool, rec.id, tx.id).await.is_ok() {
                        transaction_id = Some(tx.id);
                    }
                }
                Err(e) => {
                    failure = Some(ServiceUsageError::Validation(
                        crate::service::financial::payment_failed_message(&e),
                    ));
                    break;
                }
            }
        }

        out.push(ServiceUsageDto {
            id: rec.id,
            usage_service_id: rec.usage_service_id,
            customer_type: rec.customer_type,
            member_id: rec.member_id,
            customer_name: rec.customer_name,
            customer_phone: rec.customer_phone,
            quantity: rec.quantity,
            unit_price: rec.unit_price,
            total_amount: rec.total_amount,
            payment_method_id: rec.payment_method_id,
            payment_status: rec.payment_status,
            usage_date: rec.usage_date.to_rfc3339(),
            notes: rec.notes,
            transaction_id,
            created_at: rec.created_at.to_rfc3339(),
            updated_at: rec.updated_at.to_rfc3339(),
            service_name: service.name.clone(),
            service_category: service.category.clone(),
            service_color: service.color.clone(),
            payment_method_name: payment_method_name.clone(),
            trainer_name: trainer_display.clone(),
            door_access: None,
            door_access_error: None,
        });
    }

    if let Some(e) = failure {
        for id in &saved_payments {
            let _ = crate::repository::financial::delete_transaction(&repo_ctx.pool, *id).await;
        }
        for id in &saved_usages {
            let _ = repo::delete_service_usage(&repo_ctx.pool, *id).await;
        }
        crate::service::discount::release_use(repo_ctx, discount.as_ref()).await;
        return Err(e);
    }

    Ok(out)
}

#[cfg(test)]
mod visit_tests {
    use super::allocate_discount;

    #[test]
    fn a_discount_lands_on_the_largest_service_first() {
        assert_eq!(allocate_discount(&[100.0, 300.0], 50.0), vec![0.0, 50.0]);
    }

    #[test]
    fn a_discount_bigger_than_one_service_spills_over_without_going_negative() {
        assert_eq!(allocate_discount(&[100.0, 100.0, 100.0], 150.0), vec![100.0, 50.0, 0.0]);
        assert_eq!(allocate_discount(&[100.0], 250.0), vec![100.0]);
    }
}

pub async fn list_service_usages(
    repo_ctx: &RepositoryContext,
    start_date: Option<DateTime<Utc>>,
    end_date: Option<DateTime<Utc>>,
    customer_type: Option<String>,
    usage_service_id: Option<i64>,
    member_id: Option<i64>,
    search: Option<String>,
    limit: Option<i64>,
    offset: Option<i64>,
) -> Result<Vec<ServiceUsageDto>, ServiceUsageError> {
    let limit_val = limit.unwrap_or(50).clamp(1, 500);
    let offset_val = offset.unwrap_or(0).max(0);

    let records = repo::list_service_usages(
        &repo_ctx.pool,
        start_date,
        end_date,
        customer_type.as_deref(),
        usage_service_id,
        member_id,
        search.as_deref(),
        limit_val,
        offset_val,
    )
    .await?;

    Ok(records.into_iter().map(Into::into).collect())
}

pub async fn get_service_usage_stats(
    repo_ctx: &RepositoryContext,
) -> Result<ServiceUsageStatsDto, ServiceUsageError> {
    let now = Utc::now();
    // Today's boundaries in UTC (today start 00:00:00 to 23:59:59)
    let today_start = now
        .date_naive()
        .and_hms_opt(0, 0, 0)
        .map(|dt| DateTime::<Utc>::from_naive_utc_and_offset(dt, Utc))
        .unwrap_or(now);
    let today_end = now
        .date_naive()
        .and_hms_opt(23, 59, 59)
        .map(|dt| DateTime::<Utc>::from_naive_utc_and_offset(dt, Utc))
        .unwrap_or(now);

    let summary = repo::get_service_usage_summary(&repo_ctx.pool, today_start, today_end).await?;

    Ok(ServiceUsageStatsDto {
        today_count: summary.today_count,
        today_revenue: summary.today_revenue,
        total_count: summary.total_count,
        member_count: summary.member_count,
        walk_in_count: summary.walk_in_count,
    })
}
