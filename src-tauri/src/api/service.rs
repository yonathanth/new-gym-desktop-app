use serde::Deserialize;
use tauri::State;

use crate::service::service::{create_service, delete_service, list_services, update_service, count_service_categories, CreateServiceInput, ServiceDto, UpdateServiceInput, ServiceCategoryCountDto};
use crate::service::ServiceContext;
use crate::service::audit;
use crate::service::sponsored;
use super::error::ApiError;

#[derive(Debug, Deserialize)]
pub struct ListParams {
    pub limit: Option<i64>,
    pub offset: Option<i64>,
}

#[tauri::command]
pub async fn api_service_create(
    svc: State<'_, ServiceContext>,
    input: CreateServiceInput,
) -> Result<ServiceDto, ApiError> {
    crate::api::error::require_perm(&svc, "services.create")?;
    let created = create_service(&svc.repo, input)
        .await
        .map_err(ApiError::from)?;
    audit::log(
        &svc,
        audit::AREA_SERVICE,
        "create",
        "service",
        created.id,
        match created.group_size {
            Some(n) => format!(
                "Added group plan '{}' for {}{} people at {} ({})",
                created.name,
                n,
                if created.group_open_ended { " or more" } else { "" },
                created.price,
                if created.group_pricing.as_deref() == Some("per_person") { "per person" } else { "for the group" }
            ),
            None => format!("Added service '{}' at {}", created.name, created.price),
        },
    )
    .await;
    Ok(created)
}

#[tauri::command]
pub async fn api_service_list(
    svc: State<'_, ServiceContext>,
    params: Option<ListParams>,
) -> Result<Vec<ServiceDto>, ApiError> {
    let (limit, offset) = match params {
        Some(p) => (p.limit, p.offset),
        None => (None, None),
    };
    list_services(&svc.repo, limit, offset).await.map_err(ApiError::from)
}

#[tauri::command]
pub async fn api_service_update(
    svc: State<'_, ServiceContext>,
    id: i64,
    input: UpdateServiceInput,
) -> Result<ServiceDto, ApiError> {
    crate::api::error::require_perm(&svc, "services.edit")?;
    let before = crate::repository::service::get_service_by_id(&svc.repo.pool, id)
        .await
        .ok();
    let updated = update_service(&svc.repo, id, input)
        .await
        .map_err(ApiError::from)?;
    // Price changes are the ones worth finding later.
    let price_note = match before.as_ref() {
        Some(b) if (b.price - updated.price).abs() > f64::EPSILON => {
            format!(", price {} to {}", b.price, updated.price)
        }
        _ => String::new(),
    };
    // Group settings decide how many people a plan takes and how it is charged, so a
    // change to them is spelled out like a price change.
    let describe = |size: Option<i64>, pricing: Option<&str>, open: bool| match size {
        Some(n) => format!(
            "group of {}{} ({})",
            n,
            if open { " or more" } else { "" },
            if pricing == Some("per_person") { "per person" } else { "for the group" }
        ),
        None => "individual".to_string(),
    };
    let group_note = match before.as_ref() {
        Some(b)
            if b.group_size != updated.group_size
                || b.group_pricing != updated.group_pricing
                || b.group_open_ended != updated.group_open_ended =>
        {
            format!(
                ", {} to {}",
                describe(b.group_size, b.group_pricing.as_deref(), b.group_open_ended),
                describe(updated.group_size, updated.group_pricing.as_deref(), updated.group_open_ended)
            )
        }
        _ => String::new(),
    };
    audit::log(
        &svc,
        audit::AREA_SERVICE,
        "update",
        "service",
        id,
        format!("Edited service '{}'{}{}", updated.name, price_note, group_note),
    )
    .await;
    Ok(updated)
}

#[tauri::command]
pub async fn api_service_delete(
    svc: State<'_, ServiceContext>,
    id: i64,
) -> Result<u64, ApiError> {
    crate::api::error::require_perm(&svc, "services.delete")?;
    let before = crate::repository::service::get_service_by_id(&svc.repo.pool, id)
        .await
        .ok();
    let affected = delete_service(&svc.repo, id).await.map_err(ApiError::from)?;
    if affected > 0 {
        audit::log(
            &svc,
            audit::AREA_SERVICE,
            "delete",
            "service",
            id,
            match before {
                Some(sv) => format!("Deleted service '{}'", sv.name),
                None => format!("Deleted service #{}", id),
            },
        )
        .await;
    }
    Ok(affected)
}

#[tauri::command]
pub async fn api_service_category_counts(
    svc: State<'_, ServiceContext>,
) -> Result<Vec<ServiceCategoryCountDto>, ApiError> {
    count_service_categories(&svc.repo).await.map_err(ApiError::from)
}



/// What a plan, add-on (with its variants) or drop-in type has cost over time.
/// `item_type` is "service", "additional_service" or "usage_service".
#[tauri::command]
pub async fn api_price_history(
    svc: State<'_, ServiceContext>,
    item_type: String,
    item_id: i64,
) -> Result<Vec<crate::service::price_history::PriceHistoryRow>, ApiError> {
    crate::api::error::require_perm(&svc, "services.view")?;
    if !crate::service::price_history::ITEM_TYPES.contains(&item_type.as_str()) {
        return Err(ApiError::Validation(format!("Unknown item type '{}'", item_type)));
    }
    crate::service::price_history::for_item(&svc.repo.pool, &item_type, item_id)
        .await
        .map_err(|e| ApiError::Database(e.to_string()))
}


/// Refuses to put someone on a sponsored plan, add-on or drop-in unless the signed-in
/// account may (admins always; others with services.sponsored.assign).
pub async fn require_sponsored_assign(
    svc: &ServiceContext,
    kind: sponsored::Kind,
    id: i64,
) -> Result<(), ApiError> {
    if svc.has_perm(sponsored::ASSIGN_PERM) {
        return Ok(());
    }
    match sponsored::sponsored_name(&svc.repo.pool, kind, id).await {
        Ok(None) => Ok(()),
        Ok(Some(name)) => Err(ApiError::Unauthorized(format!(
            "{} is a sponsored {}. Only an admin, or an account allowed to, can put someone on it.",
            name,
            kind.noun()
        ))),
        Err(e) => Err(ApiError::Database(e.to_string())),
    }
}

/// Which plans, add-ons and drop-in types are sponsored.
#[tauri::command]
pub async fn api_sponsored_list(
    svc: State<'_, ServiceContext>,
) -> Result<sponsored::SponsoredIds, ApiError> {
    sponsored::list(&svc.repo.pool).await.map_err(|e| ApiError::Database(e.to_string()))
}

/// Marks a plan, add-on or drop-in type as sponsored, or not. `item_type` is
/// "service", "additional_service" or "usage_service".
#[tauri::command]
pub async fn api_sponsored_set(
    svc: State<'_, ServiceContext>,
    item_type: String,
    item_id: i64,
    sponsored: bool,
) -> Result<(), ApiError> {
    if !svc.has_perm("services.edit") && !svc.has_perm("services.create") {
        crate::api::error::require_perm(&svc, "services.edit")?;
    }
    let kind = sponsored::Kind::parse(&item_type)
        .ok_or_else(|| ApiError::Validation(format!("Unknown item type '{}'", item_type)))?;
    let name = sponsored::set(&svc.repo.pool, kind, item_id, sponsored)
        .await
        .map_err(|e| ApiError::Database(e.to_string()))?
        .ok_or(ApiError::NotFound)?;
    audit::log(
        &svc,
        audit::AREA_SERVICE,
        "update",
        &item_type,
        item_id,
        if sponsored {
            format!("Marked the {} {} as sponsored", kind.noun(), name)
        } else {
            format!("The {} {} is no longer sponsored", kind.noun(), name)
        },
    )
    .await;
    Ok(())
}
