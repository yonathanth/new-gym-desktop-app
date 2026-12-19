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

/// Opens the door for a drop-in just sold, when its service opens it (see
/// `device_sync::door_hours_sql`). The sale stands even if this fails (the money is
/// taken); the reason is returned so the desk can let the person in by hand.
async fn open_door(svc: &ServiceContext, usage: &mut ServiceUsageDto) {
    use crate::service::dsf881_sync::{is_selected, issue_day_pass, service_door_hours};
    if !matches!(is_selected(&svc.repo).await, Ok(true)) {
        return;
    }
    if !matches!(service_door_hours(&svc.repo, usage.usage_service_id).await, Ok(Some(_))) {
        return;
    }
    // The sale was saved a moment ago, possibly on another pooled connection; one still
    // reading an older snapshot does not see it yet. So this pass should open the door,
    // and a miss is retried briefly before the desk is told to let them in by hand.
    let mut result = issue_day_pass(&svc.repo, usage.id).await;
    for _ in 0..5 {
        if matches!(result, Ok(Some(_))) {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(150)).await;
        result = issue_day_pass(&svc.repo, usage.id).await;
    }
    if matches!(result, Ok(None)) {
        result = Err(crate::service::device_sync::DeviceSyncError::Validation(
            "the sale could not be read back to issue the pass; use Door pass on the drop-in to try again".to_string(),
        ));
    }
    match result {
        Ok(Some(access)) => {
            audit::log(
                svc,
                audit::AREA_DROP_IN,
                "day_pass",
                "service_usage",
                usage.id,
                format!(
                    "Day pass for {} opens the door until {}{}",
                    usage.customer_name,
                    access.until.to_rfc3339(),
                    if access.pin.is_some() { " (PIN issued)" } else { "" }
                ),
            )
            .await;
            usage.door_access = Some(access);
        }
        Ok(None) => {}
        Err(e) => {
            log::warn!("day pass {}: door access not opened: {}", usage.id, e);
            usage.door_access_error = Some(e.to_string());
        }
    }
}

#[tauri::command]
pub async fn api_service_usage_record(
    svc: State<'_, ServiceContext>,
    input: RecordServiceUsageInput,
) -> Result<ServiceUsageDto, ApiError> {
    crate::api::error::require_perm(&svc, "dropins.record")?;
    crate::api::service::require_sponsored_assign(&svc, crate::service::sponsored::Kind::DropIn, input.usage_service_id).await?;
    let mut recorded = record_service_usage(&svc.repo, input)
        .await
        .map_err(ApiError::from)?;
    open_door(&svc, &mut recorded).await;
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
    let mut recorded = crate::service::service_usage::record_visit(&svc.repo, input)
        .await
        .map_err(ApiError::from)?;
    // One visitor, one door pass: a visit of several services opens the door once, on
    // the service that keeps it open longest, so the desk takes their face, finger or
    // PIN once rather than once per service.
    let mut door: Option<(usize, i64)> = None;
    for (i, usage) in recorded.iter().enumerate() {
        if let Ok(Some(hours)) = crate::service::dsf881_sync::service_door_hours(&svc.repo, usage.usage_service_id).await {
            if door.map_or(true, |(_, best)| hours > best) {
                door = Some((i, hours));
            }
        }
    }
    if let Some((i, _)) = door {
        open_door(&svc, &mut recorded[i]).await;
    }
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

/// The door pass of a drop-in already sold, to show its PIN again or capture the
/// visitor's face or fingerprint after the first screen was closed.
#[tauri::command]
pub async fn api_service_usage_door_pass(
    svc: State<'_, ServiceContext>,
    id: i64,
) -> Result<Option<crate::service::dsf881_sync::DayPassAccess>, ApiError> {
    crate::api::error::require_perm(&svc, "dropins.record")?;
    crate::service::dsf881_sync::day_pass_access(&svc.repo, id)
        .await
        .map_err(ApiError::from)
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
