use chrono::{DateTime, Utc};
use tauri::State;

use super::error::ApiError;
use crate::service::service_usage::{
    create_usage_service, delete_usage_service, get_service_usage_stats, get_usage_service,
    list_service_usages, list_usage_services, record_service_usage, update_usage_service,
    CreateUsageServiceInput, RecordServiceUsageInput, ServiceUsageDto, ServiceUsageStatsDto,
    UpdateUsageServiceInput, UsageServiceDto,
};
use crate::service::ServiceContext;
use crate::service::audit;

// ---------------------------------------------------------------------------
// Usage Service Catalog Commands
// ---------------------------------------------------------------------------

#[tauri::command]
pub async fn api_usage_service_list(
    svc: State<'_, ServiceContext>,
    category: Option<String>,
    status: Option<String>,
) -> Result<Vec<UsageServiceDto>, ApiError> {
    list_usage_services(&svc.repo, category, status)
        .await
        .map_err(ApiError::from)
}

#[tauri::command]
pub async fn api_usage_service_get(
    svc: State<'_, ServiceContext>,
    id: i64,
) -> Result<UsageServiceDto, ApiError> {
    get_usage_service(&svc.repo, id)
        .await
        .map_err(ApiError::from)
}

#[tauri::command]
pub async fn api_usage_service_create(
    svc: State<'_, ServiceContext>,
    input: CreateUsageServiceInput,
) -> Result<UsageServiceDto, ApiError> {
    crate::api::error::require_perm(&svc, "services.create")?;
    let s = create_usage_service(&svc.repo, input)
        .await
        .map_err(ApiError::from)?;
    audit::log(&svc, audit::AREA_DROP_IN, "create", "usage_service", s.id, format!("Created drop-in service '{}' at {} ETB", s.name, s.price)).await;
    Ok(s)
}

#[tauri::command]
pub async fn api_usage_service_update(
    svc: State<'_, ServiceContext>,
    id: i64,
    input: UpdateUsageServiceInput,
) -> Result<UsageServiceDto, ApiError> {
    crate::api::error::require_perm(&svc, "services.edit")?;
    let before = crate::service::service_usage::get_usage_service(&svc.repo, id).await.ok();
    let s = update_usage_service(&svc.repo, id, input)
        .await
        .map_err(ApiError::from)?;
    let snap = |x: &UsageServiceDto| serde_json::json!({ "name": x.name, "price": x.price, "status": x.status, "category": x.category });
    audit::record(
        &svc,
        audit::Entry {
            area: audit::AREA_DROP_IN,
            action: if before.as_ref().map(|b| b.status != s.status).unwrap_or(false) { "status_change" } else { "update" },
            entity_type: Some("usage_service"),
            entity_id: Some(id),
            summary: format!("Edited drop-in service '{}'", s.name),
            detail: before.as_ref().and_then(|b| audit::diff(&snap(b), &snap(&s))),
        },
    )
    .await;
    Ok(s)
}

#[tauri::command]
pub async fn api_usage_service_delete(
    svc: State<'_, ServiceContext>,
    id: i64,
) -> Result<bool, ApiError> {
    crate::api::error::require_perm(&svc, "services.delete")?;
    let name = crate::service::service_usage::get_usage_service(&svc.repo, id).await.map(|x| x.name).unwrap_or_default();
    let deleted = delete_usage_service(&svc.repo, id)
        .await
        .map_err(ApiError::from)?;
    audit::log(&svc, audit::AREA_DROP_IN, "delete", "usage_service", id, format!("Deleted drop-in service '{}'", name)).await;
    Ok(deleted)
}

// ---------------------------------------------------------------------------
// Service Usage Commands
// ---------------------------------------------------------------------------

#[tauri::command]
pub async fn api_service_usage_record(
    svc: State<'_, ServiceContext>,
    input: RecordServiceUsageInput,
) -> Result<ServiceUsageDto, ApiError> {
    crate::api::error::require_perm(&svc, "dropins.record")?;
    crate::api::service::require_sponsored_assign(&svc, crate::service::sponsored::Kind::DropIn, input.usage_service_id).await?;
    let recorded = record_service_usage(&svc.repo, input)
        .await
        .map_err(ApiError::from)?;
    audit::log(
        &svc,
        audit::AREA_DROP_IN,
        "create",
        "service_usage",
        recorded.id,
        format!(
            "Drop-in for {} - {} at {}",
            recorded.customer_name, recorded.quantity, recorded.total_amount
        ),
    )
    .await;
    Ok(recorded)
}

/// Records a drop-in visit of one or more services, priced by the server.
#[tauri::command]
pub async fn api_service_usage_record_visit(
    svc: State<'_, ServiceContext>,
    input: crate::service::service_usage::RecordVisitInput,
) -> Result<Vec<ServiceUsageDto>, ApiError> {
    crate::api::error::require_perm(&svc, "dropins.record")?;
    for item in &input.items {
        crate::api::service::require_sponsored_assign(&svc, crate::service::sponsored::Kind::DropIn, item.usage_service_id).await?;
    }
    let recorded = crate::service::service_usage::record_visit(&svc.repo, input)
        .await
        .map_err(ApiError::from)?;
    if let Some(first) = recorded.first() {
        let total: f64 = recorded.iter().map(|r| r.total_amount).sum();
        audit::log(
            &svc,
            audit::AREA_DROP_IN,
            "create",
            "service_usage",
            first.id,
            format!(
                "Drop-in for {}: {} at {:.2}",
                first.customer_name,
                recorded.iter().map(|r| r.service_name.clone()).collect::<Vec<_>>().join(", "),
                total
            ),
        )
        .await;
    }
    Ok(recorded)
}

#[tauri::command]
pub async fn api_service_usage_list(
    svc: State<'_, ServiceContext>,
    start_date: Option<DateTime<Utc>>,
    end_date: Option<DateTime<Utc>>,
    customer_type: Option<String>,
    usage_service_id: Option<i64>,
    member_id: Option<i64>,
    search: Option<String>,
    limit: Option<i64>,
    offset: Option<i64>,
) -> Result<Vec<ServiceUsageDto>, ApiError> {
    list_service_usages(
        &svc.repo,
        start_date,
        end_date,
        customer_type,
        usage_service_id,
        member_id,
        search,
        limit,
        offset,
    )
    .await
    .map_err(ApiError::from)
}

/// Count and takings for every drop-in matching the filters. No limit.
#[tauri::command]
pub async fn api_service_usage_totals(
    svc: State<'_, ServiceContext>,
    start_date: Option<DateTime<Utc>>,
    end_date: Option<DateTime<Utc>>,
    customer_type: Option<String>,
    usage_service_id: Option<i64>,
    member_id: Option<i64>,
    search: Option<String>,
) -> Result<crate::repository::service_usage::ServiceUsageTotals, ApiError> {
    crate::repository::service_usage::totals_service_usages(
        &svc.repo.pool,
        start_date,
        end_date,
        customer_type.as_deref(),
        usage_service_id,
        member_id,
        search.as_deref(),
    )
    .await
    .map_err(|e| ApiError::Database(e.to_string()))
}

#[tauri::command]
pub async fn api_service_usage_stats(
    svc: State<'_, ServiceContext>,
) -> Result<ServiceUsageStatsDto, ApiError> {
    get_service_usage_stats(&svc.repo)
        .await
        .map_err(ApiError::from)
}
