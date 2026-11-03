use chrono::{DateTime, Utc};
use tauri::State;

use super::error::ApiError;
use crate::service::audit;
use crate::service::inventory::{
    self as inv, Actor, AssignInput, AssignmentDto, CountDto, HolderDto, HoldingDto, InventoryError,
    ItemDto, ItemInput, ItemSalesDto, ListFilter, MovementDto, QtyInput, ReportInput,
};
use crate::service::inventory_units::describe;
use crate::service::ServiceContext;

impl From<InventoryError> for ApiError {
    fn from(e: InventoryError) -> Self {
        match e {
            InventoryError::Validation(m) => ApiError::Validation(m),
            InventoryError::NotFound(m) => ApiError::Business(m),
            InventoryError::Conflict(m) => ApiError::Conflict(m),
            InventoryError::Forbidden(m) => ApiError::Unauthorized(m),
            InventoryError::Database(e) => ApiError::Database(e.to_string()),
        }
    }
}

/// Everything here acts as somebody: stock is always in someone's name.
fn actor(svc: &ServiceContext) -> Result<Actor, ApiError> {
    svc.session()
        .map(|s| Actor { user_id: s.user_id, username: s.username, role: s.role })
        .ok_or_else(|| ApiError::Unauthorized("Sign in first".into()))
}

/// Staff see their own stock and history; supervisors see everyone's.
fn scope(svc: &ServiceContext, mut f: ListFilter) -> Result<ListFilter, ApiError> {
    let a = actor(svc)?;
    if !a.is_manager() {
        f.user_id = Some(a.user_id);
    }
    Ok(f)
}

fn qty_text(m: &MovementDto) -> String {
    describe(m.qty_base, &m.unit_name, m.pack_name.as_deref(), m.units_per_pack)
}

fn assignment_text(a: &AssignmentDto) -> String {
    describe(a.qty_base, &a.unit_name, a.pack_name.as_deref(), a.units_per_pack)
}

async fn log(svc: &ServiceContext, action: &str, entity: &str, id: i64, summary: String) {
    audit::log(svc, audit::AREA_INVENTORY, action, entity, id, summary).await;
}

// ---------------------------------------------------------------------------
// Reading
// ---------------------------------------------------------------------------

#[tauri::command]
pub async fn api_inventory_items(
    svc: State<'_, ServiceContext>,
    kind: Option<String>,
    include_inactive: Option<bool>,
) -> Result<Vec<ItemDto>, ApiError> {
    actor(&svc)?;
    Ok(inv::list_items(&svc.repo.pool, kind.as_deref(), include_inactive.unwrap_or(false)).await?)
}

#[tauri::command]
pub async fn api_inventory_holders(svc: State<'_, ServiceContext>) -> Result<Vec<HolderDto>, ApiError> {
    actor(&svc)?;
    Ok(inv::list_holders(&svc.repo.pool).await?)
}

#[tauri::command]
pub async fn api_inventory_holdings(
    svc: State<'_, ServiceContext>,
    holder_user_id: Option<i64>,
) -> Result<Vec<HoldingDto>, ApiError> {
    let f = scope(&svc, ListFilter { user_id: holder_user_id, ..Default::default() })?;
    Ok(inv::list_holdings(&svc.repo.pool, f.user_id).await?)
}

#[tauri::command]
pub async fn api_inventory_assignments(
    svc: State<'_, ServiceContext>,
    filter: Option<ListFilter>,
) -> Result<Vec<AssignmentDto>, ApiError> {
    let f = scope(&svc, filter.unwrap_or_default())?;
    Ok(inv::list_assignments(&svc.repo.pool, &f).await?)
}

/// Hand-overs waiting for the signed-in account: the badge on the menu.
#[tauri::command]
pub async fn api_inventory_pending_count(svc: State<'_, ServiceContext>) -> Result<i64, ApiError> {
    let a = actor(&svc)?;
    Ok(inv::pending_for(&svc.repo.pool, a.user_id).await?)
}

#[tauri::command]
pub async fn api_inventory_counts(
    svc: State<'_, ServiceContext>,
    filter: Option<ListFilter>,
) -> Result<Vec<CountDto>, ApiError> {
    let mut f = scope(&svc, filter.unwrap_or_default())?;
    // Stock reports carry sale amounts. Without the sales permission a person sees
    // only their own reports (what they owe), as a receptionist always has.
    if !svc.has_perm("inventory.sales.view") {
        f.user_id = Some(actor(&svc)?.user_id);
    }
    Ok(inv::list_counts(&svc.repo.pool, &f).await?)
}

#[tauri::command]
pub async fn api_inventory_movements(
    svc: State<'_, ServiceContext>,
    filter: Option<ListFilter>,
) -> Result<Vec<MovementDto>, ApiError> {
    let f = scope(&svc, filter.unwrap_or_default())?;
    Ok(inv::list_movements(&svc.repo.pool, &f).await?)
}

#[tauri::command]
pub async fn api_inventory_sales(
    svc: State<'_, ServiceContext>,
    start_date: Option<DateTime<Utc>>,
    end_date: Option<DateTime<Utc>>,
) -> Result<Vec<ItemSalesDto>, ApiError> {
    crate::api::error::require_perm(&svc, "inventory.sales.view")?;
    Ok(inv::sales_by_item(&svc.repo.pool, start_date, end_date).await?)
}

/// Replays the ledger against the balances; an empty list means it all adds up.
#[tauri::command]
pub async fn api_inventory_verify(svc: State<'_, ServiceContext>) -> Result<Vec<String>, ApiError> {
    crate::api::error::require_perm(&svc, "inventory.manage")?;
    Ok(inv::verify(&svc.repo.pool).await?)
}

// ---------------------------------------------------------------------------
// Items and store stock
// ---------------------------------------------------------------------------

fn item_snapshot(i: &ItemDto) -> serde_json::Value {
    serde_json::json!({
        "name": i.name, "kind": i.kind, "unit_price": i.unit_price, "pack_price": i.pack_price,
        "units_per_pack": i.units_per_pack, "unit_name": i.unit_name, "pack_name": i.pack_name,
        "is_active": i.is_active, "asset_location": i.asset_location, "asset_condition": i.asset_condition,
    })
}

#[tauri::command]
pub async fn api_inventory_item_create(
    svc: State<'_, ServiceContext>,
    input: ItemInput,
) -> Result<ItemDto, ApiError> {
    let a = actor(&svc)?;
    let item = inv::create_item(&svc.repo.pool, &a, input).await?;
    let price = if item.kind == "asset" { String::new() } else { format!(" at {:.2} ETB per {}", item.unit_price, item.unit_name) };
    log(&svc, "create", "inventory_item", item.id, format!("Added {} '{}'{}", item.kind, item.name, price)).await;
    Ok(item)
}

#[tauri::command]
pub async fn api_inventory_item_update(
    svc: State<'_, ServiceContext>,
    id: i64,
    input: ItemInput,
) -> Result<ItemDto, ApiError> {
    let a = actor(&svc)?;
    let before = inv::get_item(&svc.repo.pool, id).await.ok();
    let item = inv::update_item(&svc.repo.pool, &a, id, input).await?;
    audit::record(
        &svc,
        audit::Entry {
            area: audit::AREA_INVENTORY,
            action: "update",
            entity_type: Some("inventory_item"),
            entity_id: Some(id),
            summary: format!("Edited inventory item '{}'", item.name),
            detail: before.as_ref().and_then(|b| audit::diff(&item_snapshot(b), &item_snapshot(&item))),
        },
    )
    .await;
    Ok(item)
}

#[tauri::command]
pub async fn api_inventory_add_stock(
    svc: State<'_, ServiceContext>,
    item_id: i64,
    qty: QtyInput,
    note: Option<String>,
) -> Result<MovementDto, ApiError> {
    let a = actor(&svc)?;
    let m = inv::add_stock(&svc.repo.pool, &a, item_id, qty, note).await?;
    log(&svc, "stock_in", "stock_movement", m.id, format!("Added {} of {} to the store", qty_text(&m), m.item_name)).await;
    Ok(m)
}

#[tauri::command]
pub async fn api_inventory_adjust(
    svc: State<'_, ServiceContext>,
    item_id: i64,
    direction: String,
    qty: QtyInput,
    reason: String,
) -> Result<MovementDto, ApiError> {
    let a = actor(&svc)?;
    let m = inv::adjust_stock(&svc.repo.pool, &a, item_id, &direction, qty, reason).await?;
    let way = if direction == "in" { "up" } else { "down" };
    log(
        &svc,
        "adjust",
        "stock_movement",
        m.id,
        format!("Adjusted {} {} by {}: {}", m.item_name, way, qty_text(&m), m.reason.clone().unwrap_or_default()),
    )
    .await;
    Ok(m)
}

// ---------------------------------------------------------------------------
// Hand-overs
// ---------------------------------------------------------------------------

#[tauri::command]
pub async fn api_inventory_assign(
    svc: State<'_, ServiceContext>,
    input: AssignInput,
) -> Result<AssignmentDto, ApiError> {
    let a = actor(&svc)?;
    let x = inv::assign(&svc.repo.pool, &a, input).await?;
    log(
        &svc,
        "assign",
        "stock_assignment",
        x.id,
        format!(
            "Assigned {} of {} to {} ({})",
            assignment_text(&x),
            x.item_name,
            x.to_username.clone().unwrap_or_default(),
            x.status
        ),
    )
    .await;
    Ok(x)
}

#[tauri::command]
pub async fn api_inventory_transfer(
    svc: State<'_, ServiceContext>,
    input: AssignInput,
) -> Result<AssignmentDto, ApiError> {
    let a = actor(&svc)?;
    let x = inv::transfer(&svc.repo.pool, &a, input).await?;
    log(
        &svc,
        "transfer",
        "stock_assignment",
        x.id,
        format!("Passed {} of {} to {}", assignment_text(&x), x.item_name, x.to_username.clone().unwrap_or_default()),
    )
    .await;
    Ok(x)
}

#[tauri::command]
pub async fn api_inventory_respond(
    svc: State<'_, ServiceContext>,
    assignment_id: i64,
    accept: bool,
) -> Result<AssignmentDto, ApiError> {
    let a = actor(&svc)?;
    let x = inv::respond(&svc.repo.pool, &a, assignment_id, accept).await?;
    let from = x.from_username.clone().unwrap_or_else(|| "the store".into());
    log(
        &svc,
        if accept { "accept" } else { "reject" },
        "stock_assignment",
        x.id,
        format!("{} {} of {} from {}", if accept { "Accepted" } else { "Rejected" }, assignment_text(&x), x.item_name, from),
    )
    .await;
    Ok(x)
}

#[tauri::command]
pub async fn api_inventory_cancel(
    svc: State<'_, ServiceContext>,
    assignment_id: i64,
) -> Result<AssignmentDto, ApiError> {
    let a = actor(&svc)?;
    let x = inv::cancel(&svc.repo.pool, &a, assignment_id).await?;
    log(
        &svc,
        "cancel",
        "stock_assignment",
        x.id,
        format!(
            "Cancelled hand-over of {} of {} to {}",
            assignment_text(&x),
            x.item_name,
            x.to_username.clone().unwrap_or_default()
        ),
    )
    .await;
    Ok(x)
}

#[tauri::command]
pub async fn api_inventory_return(
    svc: State<'_, ServiceContext>,
    item_id: i64,
    holder_user_id: i64,
    qty: Option<QtyInput>,
    note: Option<String>,
) -> Result<MovementDto, ApiError> {
    let a = actor(&svc)?;
    let m = inv::return_to_store(&svc.repo.pool, &a, item_id, holder_user_id, qty, note).await?;
    log(
        &svc,
        "return",
        "stock_movement",
        m.id,
        format!(
            "Returned {} of {} from {} to the store",
            qty_text(&m),
            m.item_name,
            m.from_username.clone().unwrap_or_default()
        ),
    )
    .await;
    Ok(m)
}

// ---------------------------------------------------------------------------
// Sales
// ---------------------------------------------------------------------------

#[tauri::command]
pub async fn api_inventory_report(
    svc: State<'_, ServiceContext>,
    input: ReportInput,
) -> Result<CountDto, ApiError> {
    let a = actor(&svc)?;
    let c = inv::report_remaining(&svc.repo.pool, &a, input).await?;
    let d = |n| describe(n, &c.unit_name, c.pack_name.as_deref(), c.units_per_pack);
    log(
        &svc,
        "report",
        "stock_count",
        c.id,
        format!(
            "Reported {} {} left; {} sold for {:.2} ETB",
            d(c.remaining_qty_base),
            c.item_name,
            d(c.sold_qty_base),
            c.amount
        ),
    )
    .await;
    Ok(c)
}

#[tauri::command]
pub async fn api_inventory_void(
    svc: State<'_, ServiceContext>,
    count_id: i64,
    reason: String,
) -> Result<CountDto, ApiError> {
    let a = actor(&svc)?;
    let c = inv::void_count(&svc.repo.pool, &a, count_id, reason).await?;
    log(
        &svc,
        "void",
        "stock_count",
        c.id,
        format!(
            "Voided {}'s {} report ({:.2} ETB): {}",
            c.holder_username.clone().unwrap_or_default(),
            c.item_name,
            c.amount,
            c.void_reason.clone().unwrap_or_default()
        ),
    )
    .await;
    Ok(c)
}

// ---------------------------------------------------------------------------
// Deleting mistakes (admins only; the deletion stays in the activity log)
// ---------------------------------------------------------------------------

#[tauri::command]
pub async fn api_inventory_movement_delete(
    svc: State<'_, ServiceContext>,
    movement_id: i64,
) -> Result<(), ApiError> {
    let a = actor(&svc)?;
    let m = inv::delete_store_entry(&svc.repo.pool, &a, movement_id).await?;
    log(
        &svc,
        "delete",
        "stock_movement",
        m.id,
        format!("Deleted a mistaken store entry: {} of {} ({})", qty_text(&m), m.item_name, m.movement_type),
    )
    .await;
    Ok(())
}

#[tauri::command]
pub async fn api_inventory_item_delete(svc: State<'_, ServiceContext>, item_id: i64) -> Result<(), ApiError> {
    let a = actor(&svc)?;
    let item = inv::delete_item(&svc.repo.pool, &a, item_id).await?;
    log(&svc, "delete", "inventory_item", item.id, format!("Deleted {} '{}'", item.kind, item.name)).await;
    Ok(())
}
