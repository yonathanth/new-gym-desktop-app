//! Inventory: stock on the shelf, stock handed to staff, what they sold, and assets.
//!
//! Every change happens in one database transaction that writes its ledger row
//! (stock_movement), moves the running balance (stock_balance), and, for a sale, books
//! the income. Either all of it lands or none of it does; nothing here is undone by hand.
//!
//! Who may do what is checked here rather than only in the api layer, because "only
//! the recipient can accept" depends on the record as much as on the role.

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use sqlx::{SqliteConnection, SqlitePool};
use thiserror::Error;

use crate::service::inventory_units::{describe, price_of, round_money, to_base};

#[derive(Debug, Error)]
pub enum InventoryError {
    #[error("Database error: {0}")]
    Database(#[from] sqlx::Error),
    #[error("{0}")]
    NotFound(String),
    #[error("{0}")]
    Validation(String),
    /// The stock moved under the request: not enough left, or already answered.
    #[error("{0}")]
    Conflict(String),
    #[error("{0}")]
    Forbidden(String),
}

type Result<T> = std::result::Result<T, InventoryError>;

/// Who is acting. Built from the signed-in session by the api layer.
#[derive(Debug, Clone)]
pub struct Actor {
    pub user_id: i64,
    pub username: String,
    pub role: String,
}

impl Actor {
    /// Admins and supervisors run the stock room.
    pub fn is_manager(&self) -> bool {
        matches!(self.role.as_str(), "admin" | "root" | "supervisor")
    }

    fn require_manager(&self) -> Result<()> {
        if self.is_manager() {
            Ok(())
        } else {
            Err(InventoryError::Forbidden("This needs a supervisor or manager account".into()))
        }
    }

    fn require_admin(&self) -> Result<()> {
        if matches!(self.role.as_str(), "admin" | "root") {
            Ok(())
        } else {
            Err(InventoryError::Forbidden("Only a manager (admin) account can delete inventory records".into()))
        }
    }
}

// ---------------------------------------------------------------------------
// DTOs & inputs
// ---------------------------------------------------------------------------

#[derive(Debug, Serialize, sqlx::FromRow)]
pub struct ItemDto {
    pub id: i64,
    pub kind: String,
    pub name: String,
    pub sku: Option<String>,
    pub unit_name: String,
    pub pack_name: Option<String>,
    pub units_per_pack: Option<i64>,
    pub unit_price: f64,
    pub pack_price: Option<f64>,
    pub asset_location: Option<String>,
    pub asset_condition: Option<String>,
    pub asset_serial: Option<String>,
    pub notes: Option<String>,
    pub is_active: bool,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    pub store_qty: i64,
    pub held_qty: i64,
    pub pending_qty: i64,
    pub sold_qty: i64,
}

#[derive(Debug, Deserialize)]
pub struct ItemInput {
    pub kind: String,
    pub name: String,
    pub sku: Option<String>,
    pub unit_name: Option<String>,
    pub pack_name: Option<String>,
    pub units_per_pack: Option<i64>,
    pub unit_price: Option<f64>,
    pub pack_price: Option<f64>,
    pub asset_location: Option<String>,
    pub asset_condition: Option<String>,
    pub asset_serial: Option<String>,
    pub notes: Option<String>,
    pub is_active: Option<bool>,
}

/// A quantity as typed: packs and/or loose units.
#[derive(Debug, Clone, Copy, Default, Deserialize)]
pub struct QtyInput {
    #[serde(default)]
    pub packs: i64,
    #[serde(default)]
    pub units: i64,
}

#[derive(Debug, Serialize, sqlx::FromRow)]
pub struct HoldingDto {
    pub item_id: i64,
    pub item_name: String,
    pub unit_name: String,
    pub pack_name: Option<String>,
    pub units_per_pack: Option<i64>,
    pub unit_price: f64,
    pub pack_price: Option<f64>,
    pub holder_user_id: i64,
    pub holder_username: Option<String>,
    pub qty_base: i64,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Serialize, sqlx::FromRow)]
pub struct AssignmentDto {
    pub id: i64,
    pub item_id: i64,
    pub item_name: String,
    pub unit_name: String,
    pub pack_name: Option<String>,
    pub units_per_pack: Option<i64>,
    pub kind: String,
    pub qty_base: i64,
    pub entered_packs: i64,
    pub entered_units: i64,
    pub from_user_id: Option<i64>,
    pub from_username: Option<String>,
    pub to_user_id: i64,
    pub to_username: Option<String>,
    pub created_by: Option<i64>,
    pub created_by_username: Option<String>,
    pub status: String,
    pub note: Option<String>,
    pub created_at: DateTime<Utc>,
    pub responded_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Serialize, sqlx::FromRow)]
pub struct CountDto {
    pub id: i64,
    pub item_id: i64,
    pub item_name: String,
    pub unit_name: String,
    pub pack_name: Option<String>,
    pub units_per_pack: Option<i64>,
    pub holder_user_id: i64,
    pub holder_username: Option<String>,
    pub expected_qty_base: i64,
    pub remaining_qty_base: i64,
    pub sold_qty_base: i64,
    pub unit_price: f64,
    pub pack_price: Option<f64>,
    pub amount: f64,
    pub payment_method_id: Option<i64>,
    pub payment_method_name: Option<String>,
    pub transaction_id: Option<i64>,
    pub created_at: DateTime<Utc>,
    pub voided_at: Option<DateTime<Utc>>,
    pub voided_by_username: Option<String>,
    pub void_reason: Option<String>,
}

#[derive(Debug, Serialize, sqlx::FromRow)]
pub struct MovementDto {
    pub id: i64,
    pub item_id: i64,
    pub item_name: String,
    pub unit_name: String,
    pub pack_name: Option<String>,
    pub units_per_pack: Option<i64>,
    #[sqlx(rename = "type")]
    #[serde(rename = "type")]
    pub movement_type: String,
    pub qty_base: i64,
    pub from_bucket: String,
    pub from_user_id: Option<i64>,
    pub from_username: Option<String>,
    pub to_bucket: String,
    pub to_user_id: Option<i64>,
    pub to_username: Option<String>,
    pub assignment_id: Option<i64>,
    pub count_id: Option<i64>,
    pub unit_price: Option<f64>,
    pub amount: Option<f64>,
    pub transaction_id: Option<i64>,
    pub actor_username: Option<String>,
    pub reason: Option<String>,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Serialize, sqlx::FromRow)]
pub struct HolderDto {
    pub id: i64,
    pub username: String,
    pub role: String,
}

#[derive(Debug, Serialize, sqlx::FromRow)]
pub struct ItemSalesDto {
    pub item_id: i64,
    pub item_name: String,
    pub unit_name: String,
    pub pack_name: Option<String>,
    pub units_per_pack: Option<i64>,
    pub sold_qty: i64,
    pub amount: f64,
    pub reports: i64,
}

#[derive(Debug, Deserialize)]
pub struct AssignInput {
    pub item_id: i64,
    pub to_user_id: i64,
    pub qty: QtyInput,
    pub note: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct ReportInput {
    pub item_id: i64,
    /// The holding the screen showed. A report made against a stale figure is refused.
    pub expected_qty_base: i64,
    pub remaining: QtyInput,
    pub payment_method_id: Option<i64>,
}

#[derive(Debug, Default, Deserialize)]
pub struct ListFilter {
    pub item_id: Option<i64>,
    pub user_id: Option<i64>,
    pub status: Option<String>,
    pub movement_type: Option<String>,
    pub start_date: Option<DateTime<Utc>>,
    pub end_date: Option<DateTime<Utc>>,
    pub include_voided: Option<bool>,
    pub limit: Option<i64>,
    pub offset: Option<i64>,
}

// ---------------------------------------------------------------------------
// Queries
// ---------------------------------------------------------------------------

const ITEM_SELECT: &str = "SELECT i.id, i.kind, i.name, i.sku, i.unit_name, i.pack_name, i.units_per_pack, \
       i.unit_price, i.pack_price, i.asset_location, i.asset_condition, i.asset_serial, i.notes, \
       i.is_active, i.created_at, i.updated_at, \
       COALESCE((SELECT qty_base FROM stock_balance b WHERE b.item_id = i.id AND b.holder_user_id IS NULL), 0) AS store_qty, \
       COALESCE((SELECT SUM(qty_base) FROM stock_balance b WHERE b.item_id = i.id AND b.holder_user_id IS NOT NULL), 0) AS held_qty, \
       COALESCE((SELECT SUM(qty_base) FROM stock_assignment a WHERE a.item_id = i.id AND a.status = 'pending'), 0) AS pending_qty, \
       COALESCE((SELECT SUM(sold_qty_base) FROM stock_count c WHERE c.item_id = i.id AND c.voided_at IS NULL), 0) AS sold_qty \
     FROM inventory_item i";

pub async fn list_items(pool: &SqlitePool, kind: Option<&str>, include_inactive: bool) -> Result<Vec<ItemDto>> {
    let sql = format!(
        "{} WHERE (?1 IS NULL OR i.kind = ?1) AND (?2 OR i.is_active = 1) ORDER BY i.name",
        ITEM_SELECT
    );
    Ok(sqlx::query_as::<_, ItemDto>(&sql)
        .bind(kind)
        .bind(include_inactive)
        .fetch_all(pool)
        .await?)
}

pub async fn get_item(pool: &SqlitePool, id: i64) -> Result<ItemDto> {
    let sql = format!("{} WHERE i.id = ?", ITEM_SELECT);
    sqlx::query_as::<_, ItemDto>(&sql)
        .bind(id)
        .fetch_optional(pool)
        .await?
        .ok_or_else(|| InventoryError::NotFound(format!("Item #{} not found", id)))
}

/// Accounts that can hold stock: everyone who signs in, bar the developer account.
pub async fn list_holders(pool: &SqlitePool) -> Result<Vec<HolderDto>> {
    Ok(sqlx::query_as::<_, HolderDto>(
        "SELECT id, username, role FROM app_user WHERE role <> 'root' ORDER BY username COLLATE NOCASE",
    )
    .fetch_all(pool)
    .await?)
}

pub async fn list_holdings(pool: &SqlitePool, holder_user_id: Option<i64>) -> Result<Vec<HoldingDto>> {
    Ok(sqlx::query_as::<_, HoldingDto>(
        "SELECT b.item_id, i.name AS item_name, i.unit_name, i.pack_name, i.units_per_pack, \
                i.unit_price, i.pack_price, b.holder_user_id, u.username AS holder_username, \
                b.qty_base, b.updated_at \
           FROM stock_balance b \
           JOIN inventory_item i ON i.id = b.item_id \
           LEFT JOIN app_user u ON u.id = b.holder_user_id \
          WHERE b.holder_user_id IS NOT NULL AND b.qty_base > 0 \
            AND (?1 IS NULL OR b.holder_user_id = ?1) \
          ORDER BY u.username COLLATE NOCASE, i.name",
    )
    .bind(holder_user_id)
    .fetch_all(pool)
    .await?)
}

const ASSIGNMENT_SELECT: &str = "SELECT a.id, a.item_id, i.name AS item_name, i.unit_name, i.pack_name, i.units_per_pack, \
       a.kind, a.qty_base, a.entered_packs, a.entered_units, a.from_user_id, fu.username AS from_username, \
       a.to_user_id, tu.username AS to_username, a.created_by, cu.username AS created_by_username, \
       a.status, a.note, a.created_at, a.responded_at \
     FROM stock_assignment a \
     JOIN inventory_item i ON i.id = a.item_id \
     LEFT JOIN app_user fu ON fu.id = a.from_user_id \
     LEFT JOIN app_user tu ON tu.id = a.to_user_id \
     LEFT JOIN app_user cu ON cu.id = a.created_by";

pub async fn get_assignment(pool: &SqlitePool, id: i64) -> Result<AssignmentDto> {
    sqlx::query_as::<_, AssignmentDto>(&format!("{} WHERE a.id = ?", ASSIGNMENT_SELECT))
        .bind(id)
        .fetch_optional(pool)
        .await?
        .ok_or_else(|| InventoryError::NotFound(format!("Assignment #{} not found", id)))
}

/// Assignments, newest first. `user_id` matches either side of the hand-over.
pub async fn list_assignments(pool: &SqlitePool, f: &ListFilter) -> Result<Vec<AssignmentDto>> {
    let sql = format!(
        "{} WHERE (?1 IS NULL OR a.status = ?1) \
             AND (?2 IS NULL OR a.to_user_id = ?2 OR a.from_user_id = ?2 OR a.created_by = ?2) \
             AND (?3 IS NULL OR a.item_id = ?3) \
           ORDER BY CASE a.status WHEN 'pending' THEN 0 ELSE 1 END, a.created_at DESC, a.id DESC \
           LIMIT ?4 OFFSET ?5",
        ASSIGNMENT_SELECT
    );
    Ok(sqlx::query_as::<_, AssignmentDto>(&sql)
        .bind(f.status.as_deref())
        .bind(f.user_id)
        .bind(f.item_id)
        .bind(f.limit.unwrap_or(200).clamp(1, 1000))
        .bind(f.offset.unwrap_or(0).max(0))
        .fetch_all(pool)
        .await?)
}

/// How many hand-overs are waiting for this account to accept or reject.
pub async fn pending_for(pool: &SqlitePool, user_id: i64) -> Result<i64> {
    Ok(sqlx::query_scalar(
        "SELECT COUNT(*) FROM stock_assignment WHERE status = 'pending' AND to_user_id = ?",
    )
    .bind(user_id)
    .fetch_one(pool)
    .await?)
}

const COUNT_SELECT: &str = "SELECT c.id, c.item_id, i.name AS item_name, i.unit_name, i.pack_name, \
       c.units_per_pack, c.holder_user_id, hu.username AS holder_username, c.expected_qty_base, \
       c.remaining_qty_base, c.sold_qty_base, c.unit_price, c.pack_price, c.amount, c.payment_method_id, \
       pm.name AS payment_method_name, c.transaction_id, c.created_at, c.voided_at, \
       vu.username AS voided_by_username, c.void_reason \
     FROM stock_count c \
     JOIN inventory_item i ON i.id = c.item_id \
     LEFT JOIN app_user hu ON hu.id = c.holder_user_id \
     LEFT JOIN app_user vu ON vu.id = c.voided_by \
     LEFT JOIN payment_method pm ON pm.id = c.payment_method_id";

pub async fn get_count(pool: &SqlitePool, id: i64) -> Result<CountDto> {
    sqlx::query_as::<_, CountDto>(&format!("{} WHERE c.id = ?", COUNT_SELECT))
        .bind(id)
        .fetch_optional(pool)
        .await?
        .ok_or_else(|| InventoryError::NotFound(format!("Stock report #{} not found", id)))
}

pub async fn list_counts(pool: &SqlitePool, f: &ListFilter) -> Result<Vec<CountDto>> {
    let sql = format!(
        "{} WHERE (?1 IS NULL OR c.item_id = ?1) AND (?2 IS NULL OR c.holder_user_id = ?2) \
             AND (?3 IS NULL OR datetime(c.created_at) >= datetime(?3)) \
             AND (?4 IS NULL OR datetime(c.created_at) <= datetime(?4)) \
             AND (?5 OR c.voided_at IS NULL) \
           ORDER BY c.created_at DESC, c.id DESC LIMIT ?6 OFFSET ?7",
        COUNT_SELECT
    );
    Ok(sqlx::query_as::<_, CountDto>(&sql)
        .bind(f.item_id)
        .bind(f.user_id)
        .bind(f.start_date)
        .bind(f.end_date)
        .bind(f.include_voided.unwrap_or(true))
        .bind(f.limit.unwrap_or(200).clamp(1, 1000))
        .bind(f.offset.unwrap_or(0).max(0))
        .fetch_all(pool)
        .await?)
}

const MOVEMENT_SELECT: &str = "SELECT m.id, m.item_id, i.name AS item_name, i.unit_name, i.pack_name, \
       i.units_per_pack, m.type, m.qty_base, m.from_bucket, m.from_user_id, fu.username AS from_username, \
       m.to_bucket, m.to_user_id, tu.username AS to_username, m.assignment_id, m.count_id, m.unit_price, \
       m.amount, m.transaction_id, m.actor_username, m.reason, m.created_at \
     FROM stock_movement m \
     JOIN inventory_item i ON i.id = m.item_id \
     LEFT JOIN app_user fu ON fu.id = m.from_user_id \
     LEFT JOIN app_user tu ON tu.id = m.to_user_id";

async fn movement(pool: &SqlitePool, id: i64) -> Result<MovementDto> {
    sqlx::query_as::<_, MovementDto>(&format!("{} WHERE m.id = ?", MOVEMENT_SELECT))
        .bind(id)
        .fetch_optional(pool)
        .await?
        .ok_or_else(|| InventoryError::NotFound(format!("Movement #{} not found", id)))
}

pub async fn list_movements(pool: &SqlitePool, f: &ListFilter) -> Result<Vec<MovementDto>> {
    let sql = format!(
        "{} WHERE (?1 IS NULL OR m.item_id = ?1) \
             AND (?2 IS NULL OR m.from_user_id = ?2 OR m.to_user_id = ?2 OR m.actor_user_id = ?2) \
             AND (?3 IS NULL OR m.type = ?3) \
             AND (?4 IS NULL OR datetime(m.created_at) >= datetime(?4)) \
             AND (?5 IS NULL OR datetime(m.created_at) <= datetime(?5)) \
           ORDER BY m.id DESC LIMIT ?6 OFFSET ?7",
        MOVEMENT_SELECT
    );
    Ok(sqlx::query_as::<_, MovementDto>(&sql)
    .bind(f.item_id)
    .bind(f.user_id)
    .bind(f.movement_type.as_deref())
    .bind(f.start_date)
    .bind(f.end_date)
    .bind(f.limit.unwrap_or(200).clamp(1, 1000))
    .bind(f.offset.unwrap_or(0).max(0))
    .fetch_all(pool)
    .await?)
}

/// What each item sold in a period, voided reports left out. For the reports page.
pub async fn sales_by_item(
    pool: &SqlitePool,
    start: Option<DateTime<Utc>>,
    end: Option<DateTime<Utc>>,
) -> Result<Vec<ItemSalesDto>> {
    Ok(sqlx::query_as::<_, ItemSalesDto>(
        "SELECT c.item_id, i.name AS item_name, i.unit_name, i.pack_name, i.units_per_pack, \
                CAST(SUM(c.sold_qty_base) AS INTEGER) AS sold_qty, \
                CAST(COALESCE(SUM(c.amount), 0) AS REAL) AS amount, COUNT(*) AS reports \
           FROM stock_count c JOIN inventory_item i ON i.id = c.item_id \
          WHERE c.voided_at IS NULL AND c.sold_qty_base > 0 \
            AND (?1 IS NULL OR datetime(c.created_at) >= datetime(?1)) \
            AND (?2 IS NULL OR datetime(c.created_at) <= datetime(?2)) \
          GROUP BY c.item_id ORDER BY amount DESC, i.name",
    )
    .bind(start)
    .bind(end)
    .fetch_all(pool)
    .await?)
}

// ---------------------------------------------------------------------------
// Items
// ---------------------------------------------------------------------------

#[derive(Debug, sqlx::FromRow)]
struct ItemRow {
    id: i64,
    kind: String,
    name: String,
    unit_name: String,
    pack_name: Option<String>,
    units_per_pack: Option<i64>,
    unit_price: f64,
    pack_price: Option<f64>,
    is_active: bool,
}

impl ItemRow {
    fn describe(&self, qty: i64) -> String {
        describe(qty, &self.unit_name, self.pack_name.as_deref(), self.units_per_pack)
    }

    fn qty(&self, q: QtyInput) -> Result<i64> {
        to_base(q.packs, q.units, self.units_per_pack).map_err(InventoryError::Validation)
    }
}

async fn load_item(conn: &mut SqliteConnection, id: i64) -> Result<ItemRow> {
    sqlx::query_as::<_, ItemRow>(
        "SELECT id, kind, name, unit_name, pack_name, units_per_pack, unit_price, pack_price, is_active \
           FROM inventory_item WHERE id = ?",
    )
    .bind(id)
    .fetch_optional(&mut *conn)
    .await?
    .ok_or_else(|| InventoryError::NotFound(format!("Item #{} not found", id)))
}

fn clean(s: Option<String>) -> Option<String> {
    s.map(|v| v.trim().to_string()).filter(|v| !v.is_empty())
}

/// Checks and normalises an item form. Assets carry no price or packaging.
fn validate_item(input: ItemInput) -> Result<ItemInput> {
    let name = input.name.trim().to_string();
    if name.is_empty() {
        return Err(InventoryError::Validation("Item name is required".into()));
    }
    if !matches!(input.kind.as_str(), "sellable" | "asset") {
        return Err(InventoryError::Validation("Kind must be 'sellable' or 'asset'".into()));
    }
    let asset = input.kind == "asset";
    let pack_name = if asset { None } else { clean(input.pack_name) };
    let units_per_pack = if asset { None } else { input.units_per_pack.filter(|n| *n != 0) };
    if pack_name.is_some() != units_per_pack.is_some() {
        return Err(InventoryError::Validation(
            "Give both the pack name and how many units are in a pack, or neither".into(),
        ));
    }
    if units_per_pack.map_or(false, |n| n < 2) {
        return Err(InventoryError::Validation("A pack must hold at least 2 units".into()));
    }
    let unit_price = if asset { 0.0 } else { input.unit_price.unwrap_or(0.0) };
    let pack_price = if asset || units_per_pack.is_none() { None } else { input.pack_price };
    if unit_price < 0.0 || pack_price.map_or(false, |p| p < 0.0) {
        return Err(InventoryError::Validation("Prices cannot be negative".into()));
    }
    Ok(ItemInput {
        kind: input.kind,
        name,
        sku: clean(input.sku),
        unit_name: Some(clean(input.unit_name).unwrap_or_else(|| "unit".into())),
        pack_name,
        units_per_pack,
        unit_price: Some(round_money(unit_price)),
        pack_price: pack_price.map(round_money),
        asset_location: if asset { clean(input.asset_location) } else { None },
        asset_condition: if asset { clean(input.asset_condition) } else { None },
        asset_serial: if asset { clean(input.asset_serial) } else { None },
        notes: clean(input.notes),
        is_active: Some(input.is_active.unwrap_or(true)),
    })
}

fn unique_name(e: sqlx::Error, name: &str) -> InventoryError {
    if e.to_string().contains("UNIQUE") {
        InventoryError::Validation(format!("An item called '{}' already exists", name))
    } else {
        e.into()
    }
}

pub async fn create_item(pool: &SqlitePool, actor: &Actor, input: ItemInput) -> Result<ItemDto> {
    actor.require_manager()?;
    let i = validate_item(input)?;
    let id = sqlx::query(
        "INSERT INTO inventory_item (kind, name, sku, unit_name, pack_name, units_per_pack, unit_price, \
            pack_price, asset_location, asset_condition, asset_serial, notes, is_active) \
         VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
    )
    .bind(&i.kind)
    .bind(&i.name)
    .bind(&i.sku)
    .bind(&i.unit_name)
    .bind(&i.pack_name)
    .bind(i.units_per_pack)
    .bind(i.unit_price)
    .bind(i.pack_price)
    .bind(&i.asset_location)
    .bind(&i.asset_condition)
    .bind(&i.asset_serial)
    .bind(&i.notes)
    .bind(i.is_active)
    .execute(pool)
    .await
    .map_err(|e| unique_name(e, &i.name))?
    .last_insert_rowid();
    get_item(pool, id).await
}

pub async fn update_item(pool: &SqlitePool, actor: &Actor, id: i64, input: ItemInput) -> Result<ItemDto> {
    actor.require_manager()?;
    let before = get_item(pool, id).await?;
    let i = validate_item(input)?;
    let (moved,): (i64,) = sqlx::query_as("SELECT COUNT(*) FROM stock_movement WHERE item_id = ?")
        .bind(id)
        .fetch_one(pool)
        .await?;
    if moved > 0 && before.kind != i.kind {
        return Err(InventoryError::Validation(
            "This item already has stock history, so it cannot switch between sellable and asset".into(),
        ));
    }
    // History is kept in units, so it stays right either way, but a pack size that
    // changes under recorded hand-overs would make the old ones read wrongly.
    if moved > 0 && before.units_per_pack != i.units_per_pack {
        return Err(InventoryError::Validation(
            "This item already has stock history, so its pack size cannot change. \
             Create a new item for the new packaging."
                .into(),
        ));
    }
    sqlx::query(
        "UPDATE inventory_item SET kind = ?, name = ?, sku = ?, unit_name = ?, pack_name = ?, \
            units_per_pack = ?, unit_price = ?, pack_price = ?, asset_location = ?, asset_condition = ?, \
            asset_serial = ?, notes = ?, is_active = ?, updated_at = CURRENT_TIMESTAMP \
          WHERE id = ?",
    )
    .bind(&i.kind)
    .bind(&i.name)
    .bind(&i.sku)
    .bind(&i.unit_name)
    .bind(&i.pack_name)
    .bind(i.units_per_pack)
    .bind(i.unit_price)
    .bind(i.pack_price)
    .bind(&i.asset_location)
    .bind(&i.asset_condition)
    .bind(&i.asset_serial)
    .bind(&i.notes)
    .bind(i.is_active)
    .bind(id)
    .execute(pool)
    .await
    .map_err(|e| unique_name(e, &i.name))?;
    get_item(pool, id).await
}

// ---------------------------------------------------------------------------
// Ledger plumbing (always inside the caller's transaction)
// ---------------------------------------------------------------------------

async fn balance_of(conn: &mut SqliteConnection, item_id: i64, holder: Option<i64>) -> Result<i64> {
    Ok(sqlx::query_scalar::<_, i64>(
        "SELECT qty_base FROM stock_balance WHERE item_id = ? AND holder_user_id IS ?",
    )
    .bind(item_id)
    .bind(holder)
    .fetch_optional(&mut *conn)
    .await?
    .unwrap_or(0))
}

/// Moves a balance by `delta`, refusing to take it below nothing.
async fn shift(conn: &mut SqliteConnection, item: &ItemRow, holder: Option<i64>, delta: i64) -> Result<()> {
    let current = balance_of(conn, item.id, holder).await?;
    let next = current + delta;
    if next < 0 {
        let whose = if holder.is_some() { "held" } else { "in the store" };
        return Err(InventoryError::Conflict(format!(
            "Only {} of {} {}",
            item.describe(current),
            item.name,
            whose
        )));
    }
    let updated = sqlx::query(
        "UPDATE stock_balance SET qty_base = ?, updated_at = CURRENT_TIMESTAMP \
          WHERE item_id = ? AND holder_user_id IS ?",
    )
    .bind(next)
    .bind(item.id)
    .bind(holder)
    .execute(&mut *conn)
    .await?
    .rows_affected();
    if updated == 0 {
        sqlx::query("INSERT INTO stock_balance (item_id, holder_user_id, qty_base) VALUES (?, ?, ?)")
            .bind(item.id)
            .bind(holder)
            .bind(next)
            .execute(&mut *conn)
            .await?;
    }
    Ok(())
}

#[derive(Default)]
struct Move<'a> {
    item_id: i64,
    kind: &'a str,
    qty: i64,
    from: &'a str,
    from_user: Option<i64>,
    to: &'a str,
    to_user: Option<i64>,
    assignment_id: Option<i64>,
    count_id: Option<i64>,
    unit_price: Option<f64>,
    amount: Option<f64>,
    transaction_id: Option<i64>,
    reason: Option<&'a str>,
}

async fn record_move(conn: &mut SqliteConnection, actor: &Actor, m: Move<'_>) -> Result<i64> {
    Ok(sqlx::query(
        "INSERT INTO stock_movement (item_id, type, qty_base, from_bucket, from_user_id, to_bucket, to_user_id, \
            assignment_id, count_id, unit_price, amount, transaction_id, actor_user_id, actor_username, reason) \
         VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
    )
    .bind(m.item_id)
    .bind(m.kind)
    .bind(m.qty)
    .bind(m.from)
    .bind(m.from_user)
    .bind(m.to)
    .bind(m.to_user)
    .bind(m.assignment_id)
    .bind(m.count_id)
    .bind(m.unit_price)
    .bind(m.amount)
    .bind(m.transaction_id)
    .bind(actor.user_id)
    .bind(&actor.username)
    .bind(m.reason)
    .execute(&mut *conn)
    .await?
    .last_insert_rowid())
}

fn positive(qty: i64) -> Result<i64> {
    if qty <= 0 {
        Err(InventoryError::Validation("Enter a quantity greater than zero".into()))
    } else {
        Ok(qty)
    }
}

fn bucket(user: Option<i64>) -> &'static str {
    if user.is_some() {
        "holder"
    } else {
        "store"
    }
}

async fn require_account(conn: &mut SqliteConnection, user_id: i64) -> Result<String> {
    let row: Option<(String, String)> = sqlx::query_as("SELECT username, role FROM app_user WHERE id = ?")
        .bind(user_id)
        .fetch_optional(&mut *conn)
        .await?;
    match row {
        Some((name, role)) if role != "root" => Ok(name),
        _ => Err(InventoryError::NotFound("That account does not exist".into())),
    }
}

// ---------------------------------------------------------------------------
// Store stock and assets
// ---------------------------------------------------------------------------

/// Stock bought in, or an asset added. Goes to the store.
pub async fn add_stock(
    pool: &SqlitePool,
    actor: &Actor,
    item_id: i64,
    qty: QtyInput,
    note: Option<String>,
) -> Result<MovementDto> {
    actor.require_manager()?;
    let mut tx = pool.begin().await?;
    let item = load_item(&mut tx, item_id).await?;
    if !item.is_active {
        return Err(InventoryError::Validation(format!("{} is inactive", item.name)));
    }
    let n = positive(item.qty(qty)?)?;
    shift(&mut tx, &item, None, n).await?;
    let note = clean(note);
    let id = record_move(&mut tx, actor, Move {
        item_id,
        kind: if item.kind == "asset" { "asset_add" } else { "stock_in" },
        qty: n,
        from: "outside",
        to: "store",
        reason: note.as_deref(),
        ..Default::default()
    })
    .await?;
    tx.commit().await?;
    movement(pool, id).await
}

/// A correction to the store count (breakage, a miscount, an asset written off).
/// Always needs a reason: it is the one change with no other paper trail.
pub async fn adjust_stock(
    pool: &SqlitePool,
    actor: &Actor,
    item_id: i64,
    direction: &str,
    qty: QtyInput,
    reason: String,
) -> Result<MovementDto> {
    actor.require_manager()?;
    let reason = reason.trim().to_string();
    if reason.is_empty() {
        return Err(InventoryError::Validation("Give a reason for the adjustment".into()));
    }
    let mut tx = pool.begin().await?;
    let item = load_item(&mut tx, item_id).await?;
    let n = positive(item.qty(qty)?)?;
    let asset = item.kind == "asset";
    let (kind, delta, from, to) = match direction {
        "in" => (if asset { "asset_add" } else { "adjust_in" }, n, "outside", "store"),
        "out" => (if asset { "asset_dispose" } else { "adjust_out" }, -n, "store", "outside"),
        _ => return Err(InventoryError::Validation("Direction must be 'in' or 'out'".into())),
    };
    shift(&mut tx, &item, None, delta).await?;
    let id = record_move(&mut tx, actor, Move {
        item_id,
        kind,
        qty: n,
        from,
        to,
        reason: Some(reason.as_str()),
        ..Default::default()
    })
    .await?;
    tx.commit().await?;
    movement(pool, id).await
}

// ---------------------------------------------------------------------------
// Hand-overs
// ---------------------------------------------------------------------------

/// Takes stock from the store for an account. It is pending until they accept it,
/// unless the supervisor is handing it to themselves.
pub async fn assign(pool: &SqlitePool, actor: &Actor, input: AssignInput) -> Result<AssignmentDto> {
    actor.require_manager()?;
    hand_over(pool, actor, input, None).await
}

/// Passes stock the actor holds to another account, who must accept it.
pub async fn transfer(pool: &SqlitePool, actor: &Actor, input: AssignInput) -> Result<AssignmentDto> {
    if input.to_user_id == actor.user_id {
        return Err(InventoryError::Validation("Choose someone other than yourself".into()));
    }
    hand_over(pool, actor, input, Some(actor.user_id)).await
}

async fn hand_over(pool: &SqlitePool, actor: &Actor, input: AssignInput, from: Option<i64>) -> Result<AssignmentDto> {
    let mut tx = pool.begin().await?;
    let item = load_item(&mut tx, input.item_id).await?;
    if item.kind != "sellable" {
        return Err(InventoryError::Validation("Assets are not handed out".into()));
    }
    if !item.is_active {
        return Err(InventoryError::Validation(format!("{} is inactive", item.name)));
    }
    let n = positive(item.qty(input.qty)?)?;
    require_account(&mut tx, input.to_user_id).await?;
    shift(&mut tx, &item, from, -n).await?;
    let kind = if from.is_some() { "transfer" } else { "assign" };
    let note = clean(input.note);
    let id = sqlx::query(
        "INSERT INTO stock_assignment (item_id, kind, qty_base, entered_packs, entered_units, from_user_id, \
            to_user_id, created_by, note) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?)",
    )
    .bind(item.id)
    .bind(kind)
    .bind(n)
    .bind(input.qty.packs)
    .bind(input.qty.units)
    .bind(from)
    .bind(input.to_user_id)
    .bind(actor.user_id)
    .bind(&note)
    .execute(&mut *tx)
    .await?
    .last_insert_rowid();
    record_move(&mut tx, actor, Move {
        item_id: item.id,
        kind: if from.is_some() { "transfer_out" } else { "assign_out" },
        qty: n,
        from: bucket(from),
        from_user: from,
        to: "pending",
        to_user: Some(input.to_user_id),
        assignment_id: Some(id),
        reason: note.as_deref(),
        ..Default::default()
    })
    .await?;
    // Nobody needs to approve stock they gave themselves.
    if input.to_user_id == actor.user_id {
        accept_in(&mut tx, actor, &item, id, input.to_user_id, n).await?;
    }
    tx.commit().await?;
    get_assignment(pool, id).await
}

async fn accept_in(
    conn: &mut SqliteConnection,
    actor: &Actor,
    item: &ItemRow,
    assignment_id: i64,
    to_user: i64,
    qty: i64,
) -> Result<()> {
    shift(conn, item, Some(to_user), qty).await?;
    sqlx::query(
        "UPDATE stock_assignment SET status = 'accepted', responded_at = CURRENT_TIMESTAMP, responded_by = ? \
          WHERE id = ?",
    )
    .bind(actor.user_id)
    .bind(assignment_id)
    .execute(&mut *conn)
    .await?;
    record_move(conn, actor, Move {
        item_id: item.id,
        kind: "accept",
        qty,
        from: "pending",
        to: "holder",
        to_user: Some(to_user),
        assignment_id: Some(assignment_id),
        ..Default::default()
    })
    .await?;
    Ok(())
}

#[derive(sqlx::FromRow)]
struct AssignmentRow {
    item_id: i64,
    qty_base: i64,
    from_user_id: Option<i64>,
    to_user_id: i64,
    created_by: Option<i64>,
    status: String,
}

async fn load_pending(conn: &mut SqliteConnection, id: i64) -> Result<AssignmentRow> {
    let a = sqlx::query_as::<_, AssignmentRow>(
        "SELECT item_id, qty_base, from_user_id, to_user_id, created_by, status FROM stock_assignment WHERE id = ?",
    )
    .bind(id)
    .fetch_optional(&mut *conn)
    .await?
    .ok_or_else(|| InventoryError::NotFound(format!("Assignment #{} not found", id)))?;
    if a.status != "pending" {
        return Err(InventoryError::Conflict(format!("This hand-over was already {}", a.status)));
    }
    Ok(a)
}

/// The recipient, and only the recipient, accepts or rejects. A rejection sends the
/// stock back where it came from.
pub async fn respond(pool: &SqlitePool, actor: &Actor, assignment_id: i64, accept: bool) -> Result<AssignmentDto> {
    let mut tx = pool.begin().await?;
    let a = load_pending(&mut tx, assignment_id).await?;
    if a.to_user_id != actor.user_id {
        return Err(InventoryError::Forbidden(
            "Only the person it was given to can accept or reject it, signed in as themselves".into(),
        ));
    }
    let item = load_item(&mut tx, a.item_id).await?;
    if accept {
        accept_in(&mut tx, actor, &item, assignment_id, a.to_user_id, a.qty_base).await?;
    } else {
        send_back(&mut tx, actor, &item, assignment_id, &a, "rejected", "reject_back").await?;
    }
    tx.commit().await?;
    get_assignment(pool, assignment_id).await
}

/// Withdraws a hand-over nobody has answered yet: by whoever made it, or a supervisor.
pub async fn cancel(pool: &SqlitePool, actor: &Actor, assignment_id: i64) -> Result<AssignmentDto> {
    let mut tx = pool.begin().await?;
    let a = load_pending(&mut tx, assignment_id).await?;
    if a.created_by != Some(actor.user_id) && !actor.is_manager() {
        return Err(InventoryError::Forbidden("Only whoever handed it over, or a supervisor, can cancel it".into()));
    }
    let item = load_item(&mut tx, a.item_id).await?;
    send_back(&mut tx, actor, &item, assignment_id, &a, "cancelled", "cancel_back").await?;
    tx.commit().await?;
    get_assignment(pool, assignment_id).await
}

async fn send_back(
    conn: &mut SqliteConnection,
    actor: &Actor,
    item: &ItemRow,
    assignment_id: i64,
    a: &AssignmentRow,
    status: &str,
    kind: &str,
) -> Result<()> {
    shift(conn, item, a.from_user_id, a.qty_base).await?;
    sqlx::query(
        "UPDATE stock_assignment SET status = ?, responded_at = CURRENT_TIMESTAMP, responded_by = ? WHERE id = ?",
    )
    .bind(status)
    .bind(actor.user_id)
    .bind(assignment_id)
    .execute(&mut *conn)
    .await?;
    record_move(conn, actor, Move {
        item_id: item.id,
        kind,
        qty: a.qty_base,
        from: "pending",
        from_user: Some(a.to_user_id),
        to: bucket(a.from_user_id),
        to_user: a.from_user_id,
        assignment_id: Some(assignment_id),
        ..Default::default()
    })
    .await?;
    Ok(())
}

/// Puts held stock back in the store: a holder their own, a supervisor anyone's.
/// No quantity means all of it.
pub async fn return_to_store(
    pool: &SqlitePool,
    actor: &Actor,
    item_id: i64,
    holder_user_id: i64,
    qty: Option<QtyInput>,
    note: Option<String>,
) -> Result<MovementDto> {
    if holder_user_id != actor.user_id && !actor.is_manager() {
        return Err(InventoryError::Forbidden("Only a supervisor can return someone else's stock".into()));
    }
    let mut tx = pool.begin().await?;
    let item = load_item(&mut tx, item_id).await?;
    let n = match qty {
        Some(q) => item.qty(q)?,
        None => balance_of(&mut tx, item_id, Some(holder_user_id)).await?,
    };
    let n = positive(n)?;
    shift(&mut tx, &item, Some(holder_user_id), -n).await?;
    shift(&mut tx, &item, None, n).await?;
    let note = clean(note);
    let id = record_move(&mut tx, actor, Move {
        item_id,
        kind: "return_to_store",
        qty: n,
        from: "holder",
        from_user: Some(holder_user_id),
        to: "store",
        reason: note.as_deref(),
        ..Default::default()
    })
    .await?;
    tx.commit().await?;
    movement(pool, id).await
}

// ---------------------------------------------------------------------------
// Deleting mistakes (admins only)
// ---------------------------------------------------------------------------

/// Store-only entries: they never involved anyone else, so taking one out leaves
/// no hand-over or sale pointing at stock that was never there.
const STORE_ONLY: &[&str] = &["stock_in", "adjust_in", "adjust_out", "asset_add", "asset_dispose"];

/// Deletes a store entry made by mistake (stock added twice, a wrong correction) and
/// undoes its effect on the store count. Refused if the stock it added has already
/// left the store. The deletion itself is recorded in the activity log by the caller.
pub async fn delete_store_entry(pool: &SqlitePool, actor: &Actor, movement_id: i64) -> Result<MovementDto> {
    actor.require_admin()?;
    let before = movement(pool, movement_id).await?;
    if !STORE_ONLY.contains(&before.movement_type.as_str()) {
        return Err(InventoryError::Validation(
            "Only stock added to or taken from the store can be deleted. Hand-overs and sales are \
             undone by cancelling, returning or voiding them."
                .into(),
        ));
    }
    let mut tx = pool.begin().await?;
    let item = load_item(&mut tx, before.item_id).await?;
    let delta = if before.to_bucket == "store" { -before.qty_base } else { before.qty_base };
    shift(&mut tx, &item, None, delta).await.map_err(|_| {
        InventoryError::Conflict(
            "That stock has already left the store, so this entry cannot be deleted. Return it to the \
             store first, or correct the count instead."
                .into(),
        )
    })?;
    sqlx::query("DELETE FROM stock_movement WHERE id = ?")
        .bind(movement_id)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    Ok(before)
}

/// Deletes a product or asset created by mistake, with its store entries. Refused once
/// it has been handed to anyone or sold: then its history matters, and it is
/// deactivated instead.
pub async fn delete_item(pool: &SqlitePool, actor: &Actor, item_id: i64) -> Result<ItemDto> {
    actor.require_admin()?;
    let before = get_item(pool, item_id).await?;
    let placeholders = STORE_ONLY.iter().map(|_| "?").collect::<Vec<_>>().join(", ");
    let sql = format!(
        "SELECT (SELECT COUNT(*) FROM stock_movement WHERE item_id = ? AND type NOT IN ({})) \
              + (SELECT COUNT(*) FROM stock_assignment WHERE item_id = ?) \
              + (SELECT COUNT(*) FROM stock_count WHERE item_id = ?)",
        placeholders
    );
    let mut q = sqlx::query_scalar::<_, i64>(&sql).bind(item_id);
    for t in STORE_ONLY {
        q = q.bind(*t);
    }
    let used = q.bind(item_id).bind(item_id).fetch_one(pool).await?;
    if used > 0 {
        return Err(InventoryError::Validation(format!(
            "{} has been handed out or sold, so its history is kept. Edit it and untick \"On sale\" \
             to retire it instead.",
            before.name
        )));
    }
    let mut tx = pool.begin().await?;
    for table in ["stock_movement", "stock_balance"] {
        sqlx::query(&format!("DELETE FROM {} WHERE item_id = ?", table))
            .bind(item_id)
            .execute(&mut *tx)
            .await?;
    }
    sqlx::query("DELETE FROM inventory_item WHERE id = ?")
        .bind(item_id)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    Ok(before)
}

// ---------------------------------------------------------------------------
// Sales: what is left decides what was sold
// ---------------------------------------------------------------------------

async fn income_category(conn: &mut SqliteConnection) -> Result<Option<i64>> {
    Ok(sqlx::query_scalar(
        "SELECT id FROM income_category WHERE name IN ('Inventory sales', 'Other') \
          ORDER BY CASE name WHEN 'Inventory sales' THEN 0 ELSE 1 END LIMIT 1",
    )
    .fetch_optional(&mut *conn)
    .await?)
}

/// The method a sale was paid with: the one chosen, never a guessed one, as for add-ons
/// and drop-ins (see `additional_service::PAYMENT_METHOD_REQUIRED`).
async fn payment_method(conn: &mut SqliteConnection, chosen: Option<i64>) -> Result<Option<i64>> {
    let Some(id) = chosen else {
        return Err(InventoryError::Validation(
            crate::service::additional_service::PAYMENT_METHOD_REQUIRED.into(),
        ));
    };
    let ok: Option<i64> = sqlx::query_scalar("SELECT id FROM payment_method WHERE id = ? AND is_active = 1")
        .bind(id)
        .fetch_optional(&mut *conn)
        .await?;
    ok.map(Some)
        .ok_or_else(|| InventoryError::Validation("That payment method is not available".into()))
}

/// A holder reports what they have left. Whatever is gone since they last reported
/// counts as sold at today's prices and is booked as one income.
///
/// The figure the screen showed comes back with the report and must still be the
/// holding: a second submit of the same form, or a form left open while stock moved,
/// is refused rather than booking the sale twice.
pub async fn report_remaining(pool: &SqlitePool, actor: &Actor, input: ReportInput) -> Result<CountDto> {
    let mut tx = pool.begin().await?;
    let item = load_item(&mut tx, input.item_id).await?;
    if item.kind != "sellable" {
        return Err(InventoryError::Validation("Assets are not sold".into()));
    }
    let held = balance_of(&mut tx, item.id, Some(actor.user_id)).await?;
    if held != input.expected_qty_base {
        return Err(InventoryError::Conflict(format!(
            "Your {} changed since this screen opened; you now hold {}. Check it and enter it again.",
            item.name,
            item.describe(held)
        )));
    }
    if held == 0 {
        return Err(InventoryError::Validation(format!("You hold no {}", item.name)));
    }
    let remaining = item.qty(input.remaining)?;
    if remaining > held {
        return Err(InventoryError::Validation(format!(
            "You cannot have more left than you hold ({}). Ask a supervisor to correct the stock.",
            item.describe(held)
        )));
    }
    let sold = held - remaining;
    let amount = price_of(sold, item.units_per_pack, item.unit_price, item.pack_price);
    let pm = if amount > 0.0 { payment_method(&mut tx, input.payment_method_id).await? } else { None };

    let count_id = sqlx::query(
        "INSERT INTO stock_count (item_id, holder_user_id, expected_qty_base, remaining_qty_base, sold_qty_base, \
            unit_price, pack_price, units_per_pack, amount, payment_method_id, reported_by) \
         VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
    )
    .bind(item.id)
    .bind(actor.user_id)
    .bind(held)
    .bind(remaining)
    .bind(sold)
    .bind(item.unit_price)
    .bind(item.pack_price)
    .bind(item.units_per_pack)
    .bind(amount)
    .bind(pm)
    .bind(actor.user_id)
    .execute(&mut *tx)
    .await?
    .last_insert_rowid();

    if sold > 0 {
        let mut transaction_id = None;
        if amount > 0.0 {
            let category = income_category(&mut tx).await?;
            let id = sqlx::query(
                "INSERT INTO \"transaction\" (transaction_type, amount, transaction_date, description, \
                    payment_method_id, income_category_id, payment_status, stock_count_id) \
                 VALUES ('income', ?, ?, ?, ?, ?, 'paid', ?)",
            )
            .bind(amount)
            .bind(Utc::now())
            .bind(format!("Inventory: {} - {} (sold by {})", item.name, item.describe(sold), actor.username))
            .bind(pm)
            .bind(category)
            .bind(count_id)
            .execute(&mut *tx)
            .await?
            .last_insert_rowid();
            sqlx::query("UPDATE stock_count SET transaction_id = ? WHERE id = ?")
                .bind(id)
                .bind(count_id)
                .execute(&mut *tx)
                .await?;
            transaction_id = Some(id);
        }
        shift(&mut tx, &item, Some(actor.user_id), -sold).await?;
        record_move(&mut tx, actor, Move {
            item_id: item.id,
            kind: "sale",
            qty: sold,
            from: "holder",
            from_user: Some(actor.user_id),
            to: "sold",
            count_id: Some(count_id),
            unit_price: Some(item.unit_price),
            amount: Some(amount),
            transaction_id,
            ..Default::default()
        })
        .await?;
    }
    tx.commit().await?;
    get_count(pool, count_id).await
}

/// Takes back a report made in error: the sold stock returns to the holder and the
/// income is reversed with a return, as any refund is. The report stays, marked void.
pub async fn void_count(pool: &SqlitePool, actor: &Actor, count_id: i64, reason: String) -> Result<CountDto> {
    actor.require_manager()?;
    let reason = reason.trim().to_string();
    if reason.is_empty() {
        return Err(InventoryError::Validation("Give a reason for voiding the report".into()));
    }
    let mut tx = pool.begin().await?;
    let row: Option<(i64, i64, i64, f64, Option<i64>, Option<String>)> = sqlx::query_as(
        "SELECT item_id, holder_user_id, sold_qty_base, amount, transaction_id, voided_at FROM stock_count WHERE id = ?",
    )
    .bind(count_id)
    .fetch_optional(&mut *tx)
    .await?;
    let (item_id, holder, sold, _amount, transaction_id, voided) =
        row.ok_or_else(|| InventoryError::NotFound(format!("Stock report #{} not found", count_id)))?;
    if voided.is_some() {
        return Err(InventoryError::Conflict("This report was already voided".into()));
    }
    if sold == 0 {
        return Err(InventoryError::Validation("This report recorded no sale, so there is nothing to void".into()));
    }
    let item = load_item(&mut tx, item_id).await?;

    // Refund what is left of the income: a cash refund may already have taken some.
    let mut void_tx = None;
    if let Some(tid) = transaction_id {
        let (paid, returned): (f64, f64) = sqlx::query_as(
            "SELECT t.amount, CAST(COALESCE((SELECT SUM(r.amount) FROM \"transaction\" r \
                     WHERE r.reference_transaction_id = t.id AND r.transaction_type = 'negative_return'), 0) AS REAL) \
               FROM \"transaction\" t WHERE t.id = ?",
        )
        .bind(tid)
        .fetch_one(&mut *tx)
        .await?;
        let refund = round_money(paid - returned);
        if refund > 0.0 {
            let id = sqlx::query(
                "INSERT INTO \"transaction\" (transaction_type, amount, transaction_date, description, \
                    payment_method_id, income_category_id, payment_status, reference_transaction_id, notes, stock_count_id) \
                 SELECT 'negative_return', ?, ?, ?, payment_method_id, income_category_id, 'paid', id, ?, ? \
                   FROM \"transaction\" WHERE id = ?",
            )
            .bind(refund)
            .bind(Utc::now())
            .bind(format!("Void inventory sale: {} - {}", item.name, item.describe(sold)))
            .bind(&reason)
            .bind(count_id)
            .bind(tid)
            .execute(&mut *tx)
            .await?
            .last_insert_rowid();
            void_tx = Some(id);
        }
    }

    shift(&mut tx, &item, Some(holder), sold).await?;
    sqlx::query(
        "UPDATE stock_count SET voided_at = CURRENT_TIMESTAMP, voided_by = ?, void_reason = ?, void_transaction_id = ? \
          WHERE id = ?",
    )
    .bind(actor.user_id)
    .bind(&reason)
    .bind(void_tx)
    .bind(count_id)
    .execute(&mut *tx)
    .await?;
    record_move(&mut tx, actor, Move {
        item_id,
        kind: "sale_void",
        qty: sold,
        from: "sold",
        to: "holder",
        to_user: Some(holder),
        count_id: Some(count_id),
        transaction_id: void_tx,
        reason: Some(reason.as_str()),
        ..Default::default()
    })
    .await?;
    tx.commit().await?;
    get_count(pool, count_id).await
}

// ---------------------------------------------------------------------------
// Integrity
// ---------------------------------------------------------------------------

/// Replays the ledger and compares it with the balances and pending hand-overs.
/// Returns one line per disagreement; empty means everything adds up.
pub async fn verify(pool: &SqlitePool) -> Result<Vec<String>> {
    let mut issues = Vec::new();

    // Each holder's (and the store's) balance against what the ledger moved in and out.
    let rows: Vec<(i64, String, Option<i64>, i64, i64)> = sqlx::query_as(
        "WITH flows AS ( \
             SELECT item_id, to_user_id AS holder, qty_base AS qty FROM stock_movement WHERE to_bucket IN ('store', 'holder') \
             UNION ALL \
             SELECT item_id, from_user_id, -qty_base FROM stock_movement WHERE from_bucket IN ('store', 'holder') \
         ), ledger AS ( \
             SELECT item_id, holder, SUM(qty) AS qty FROM flows GROUP BY item_id, holder \
         ), keys AS ( \
             SELECT item_id, holder FROM ledger UNION SELECT item_id, holder_user_id FROM stock_balance \
         ) \
         SELECT k.item_id, i.name, k.holder, \
                COALESCE((SELECT qty FROM ledger l WHERE l.item_id = k.item_id AND l.holder IS k.holder), 0), \
                COALESCE((SELECT qty_base FROM stock_balance b WHERE b.item_id = k.item_id AND b.holder_user_id IS k.holder), 0) \
           FROM keys k JOIN inventory_item i ON i.id = k.item_id",
    )
    .fetch_all(pool)
    .await?;
    for (_, name, holder, ledger, balance) in rows {
        if ledger != balance {
            let whose = holder.map_or("store".to_string(), |h| format!("account #{}", h));
            issues.push(format!("{} ({}): ledger says {}, balance says {}", name, whose, ledger, balance));
        }
    }

    // Stock in transit against the hand-overs still waiting.
    let pending: Vec<(String, i64, i64)> = sqlx::query_as(
        "SELECT i.name, \
                COALESCE((SELECT SUM(CASE WHEN m.to_bucket = 'pending' THEN m.qty_base ELSE -m.qty_base END) \
                            FROM stock_movement m WHERE m.item_id = i.id \
                             AND (m.to_bucket = 'pending' OR m.from_bucket = 'pending')), 0), \
                COALESCE((SELECT SUM(a.qty_base) FROM stock_assignment a WHERE a.item_id = i.id AND a.status = 'pending'), 0) \
           FROM inventory_item i",
    )
    .fetch_all(pool)
    .await?;
    for (name, ledger, open) in pending {
        if ledger != open {
            issues.push(format!("{} (pending): ledger says {}, open hand-overs say {}", name, ledger, open));
        }
    }

    // Every non-void report that took money has its income, unless a finance reset
    // has since cleared the payments of that time.
    let unbooked: Vec<(i64, String)> = sqlx::query_as(
        "SELECT c.id, i.name FROM stock_count c JOIN inventory_item i ON i.id = c.item_id \
          WHERE c.voided_at IS NULL AND c.amount > 0 AND c.transaction_id IS NULL \
            AND datetime(c.created_at) > datetime(COALESCE( \
                (SELECT finance_cleared_at FROM system_settings LIMIT 1), '1970-01-01'))",
    )
    .fetch_all(pool)
    .await?;
    for (id, name) in unbooked {
        issues.push(format!("{}: stock report #{} has no income recorded", name, id));
    }
    Ok(issues)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn block_on<F: std::future::Future>(fut: F) -> F::Output {
        tokio::runtime::Runtime::new().expect("tokio runtime").block_on(fut)
    }

    async fn user(pool: &SqlitePool, name: &str, role: &str) -> Actor {
        let id = sqlx::query("INSERT INTO app_user (username, pin, role) VALUES (?, 'x', ?)")
            .bind(name)
            .bind(role)
            .execute(pool)
            .await
            .unwrap()
            .last_insert_rowid();
        Actor { user_id: id, username: name.into(), role: role.into() }
    }

    async fn water(pool: &SqlitePool, sup: &Actor) -> ItemDto {
        create_item(pool, sup, ItemInput {
            kind: "sellable".into(),
            name: "Water".into(),
            sku: None,
            unit_name: Some("bottle".into()),
            pack_name: Some("pack".into()),
            units_per_pack: Some(4),
            unit_price: Some(25.0),
            pack_price: Some(90.0),
            asset_location: None,
            asset_condition: None,
            asset_serial: None,
            notes: None,
            is_active: None,
        })
        .await
        .unwrap()
    }

    fn q(packs: i64, units: i64) -> QtyInput {
        QtyInput { packs, units }
    }

    async fn held(pool: &SqlitePool, item: i64, who: &Actor) -> i64 {
        list_holdings(pool, Some(who.user_id))
            .await
            .unwrap()
            .into_iter()
            .find(|h| h.item_id == item)
            .map_or(0, |h| h.qty_base)
    }

    #[test]
    fn stock_moves_from_store_to_holder_only_once_accepted() {
        block_on(async {
            let pool = crate::db::test_pool().await;
            let sup = user(&pool, "sup", "supervisor").await;
            let desk = user(&pool, "desk", "staff").await;
            let w = water(&pool, &sup).await;
            add_stock(&pool, &sup, w.id, q(5, 0), None).await.unwrap();

            let a = assign(&pool, &sup, AssignInput { item_id: w.id, to_user_id: desk.user_id, qty: q(2, 0), note: None })
                .await
                .unwrap();
            assert_eq!(a.status, "pending");
            let item = get_item(&pool, w.id).await.unwrap();
            assert_eq!((item.store_qty, item.pending_qty, item.held_qty), (12, 8, 0));

            // Somebody else cannot accept it for them.
            let err = respond(&pool, &sup, a.id, true).await.unwrap_err();
            assert!(matches!(err, InventoryError::Forbidden(_)));

            respond(&pool, &desk, a.id, true).await.unwrap();
            assert_eq!(held(&pool, w.id, &desk).await, 8);
            assert!(matches!(respond(&pool, &desk, a.id, true).await, Err(InventoryError::Conflict(_))));
            assert!(verify(&pool).await.unwrap().is_empty());
        });
    }

    #[test]
    fn a_rejected_transfer_goes_back_to_whoever_sent_it() {
        block_on(async {
            let pool = crate::db::test_pool().await;
            let sup = user(&pool, "sup", "supervisor").await;
            let a1 = user(&pool, "a1", "staff").await;
            let a2 = user(&pool, "a2", "staff").await;
            let w = water(&pool, &sup).await;
            add_stock(&pool, &sup, w.id, q(2, 0), None).await.unwrap();
            let a = assign(&pool, &sup, AssignInput { item_id: w.id, to_user_id: a1.user_id, qty: q(2, 0), note: None })
                .await
                .unwrap();
            respond(&pool, &a1, a.id, true).await.unwrap();

            let t = transfer(&pool, &a1, AssignInput { item_id: w.id, to_user_id: a2.user_id, qty: q(0, 3), note: None })
                .await
                .unwrap();
            assert_eq!(held(&pool, w.id, &a1).await, 5);
            respond(&pool, &a2, t.id, false).await.unwrap();
            assert_eq!(held(&pool, w.id, &a1).await, 8);
            assert_eq!(held(&pool, w.id, &a2).await, 0);

            // Cannot pass on more than you hold.
            let err = transfer(&pool, &a1, AssignInput { item_id: w.id, to_user_id: a2.user_id, qty: q(3, 0), note: None })
                .await
                .unwrap_err();
            assert!(matches!(err, InventoryError::Conflict(_)));
            assert!(verify(&pool).await.unwrap().is_empty());
        });
    }

    /// An active payment method from the seeded list, for sales in these tests.
    async fn cash(pool: &SqlitePool) -> i64 {
        sqlx::query_scalar("SELECT id FROM payment_method WHERE is_active = 1 ORDER BY id LIMIT 1")
            .fetch_one(pool)
            .await
            .unwrap()
    }

    #[test]
    fn reporting_what_is_left_books_the_sale_once() {
        block_on(async {
            let pool = crate::db::test_pool().await;
            let sup = user(&pool, "sup", "supervisor").await;
            let desk = user(&pool, "desk", "staff").await;
            let w = water(&pool, &sup).await;
            add_stock(&pool, &sup, w.id, q(5, 0), None).await.unwrap();
            let a = assign(&pool, &sup, AssignInput { item_id: w.id, to_user_id: desk.user_id, qty: q(2, 0), note: None })
                .await
                .unwrap();
            respond(&pool, &desk, a.id, true).await.unwrap();
            let pm = Some(cash(&pool).await);

            // A sale with no payment method is refused, not booked under a guessed one.
            let unpaid = ReportInput { item_id: w.id, expected_qty_base: 8, remaining: q(1, 1), payment_method_id: None };
            assert!(matches!(report_remaining(&pool, &desk, unpaid).await, Err(InventoryError::Validation(_))));

            // 8 held, 1 pack + 1 bottle left: 3 sold = 3 x 25 (no whole pack).
            let report = ReportInput { item_id: w.id, expected_qty_base: 8, remaining: q(1, 1), payment_method_id: pm };
            let c = report_remaining(&pool, &desk, report).await.unwrap();
            assert_eq!((c.sold_qty_base, c.remaining_qty_base, c.amount), (3, 5, 75.0));
            let (amount, sc): (f64, Option<i64>) =
                sqlx::query_as("SELECT amount, stock_count_id FROM \"transaction\" WHERE id = ?")
                    .bind(c.transaction_id.unwrap())
                    .fetch_one(&pool)
                    .await
                    .unwrap();
            assert_eq!((amount, sc), (75.0, Some(c.id)));

            // The same form sent again is refused: the holding is no longer 8.
            let again = ReportInput { item_id: w.id, expected_qty_base: 8, remaining: q(1, 1), payment_method_id: pm };
            assert!(matches!(report_remaining(&pool, &desk, again).await, Err(InventoryError::Conflict(_))));
            // Nor can anyone report more left than they hold.
            let more = ReportInput { item_id: w.id, expected_qty_base: 5, remaining: q(2, 0), payment_method_id: pm };
            assert!(matches!(report_remaining(&pool, &desk, more).await, Err(InventoryError::Validation(_))));

            // Selling the remaining 5: one whole pack at 90 and one bottle at 25.
            let rest = ReportInput { item_id: w.id, expected_qty_base: 5, remaining: q(0, 0), payment_method_id: pm };
            assert_eq!(report_remaining(&pool, &desk, rest).await.unwrap().amount, 115.0);
            let incomes: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM \"transaction\" WHERE stock_count_id IS NOT NULL")
                .fetch_one(&pool)
                .await
                .unwrap();
            assert_eq!(incomes, 2);
            assert!(verify(&pool).await.unwrap().is_empty());
        });
    }

    #[test]
    fn a_voided_report_puts_the_stock_back_and_reverses_the_income() {
        block_on(async {
            let pool = crate::db::test_pool().await;
            let sup = user(&pool, "sup", "supervisor").await;
            let w = water(&pool, &sup).await;
            add_stock(&pool, &sup, w.id, q(1, 0), None).await.unwrap();
            // A supervisor handing stock to themselves needs no approval.
            let a = assign(&pool, &sup, AssignInput { item_id: w.id, to_user_id: sup.user_id, qty: q(1, 0), note: None })
                .await
                .unwrap();
            assert_eq!(a.status, "accepted");
            let c = report_remaining(&pool, &sup, ReportInput {
                item_id: w.id,
                expected_qty_base: 4,
                remaining: q(0, 0),
                payment_method_id: Some(cash(&pool).await),
            })
            .await
            .unwrap();
            assert_eq!(c.amount, 90.0);

            let staff = Actor { user_id: sup.user_id, username: "x".into(), role: "staff".into() };
            assert!(matches!(void_count(&pool, &staff, c.id, "typo".into()).await, Err(InventoryError::Forbidden(_))));
            let v = void_count(&pool, &sup, c.id, "counted wrong".into()).await.unwrap();
            assert!(v.voided_at.is_some());
            assert_eq!(held(&pool, w.id, &sup).await, 4);
            let net: f64 = sqlx::query_scalar(
                "SELECT CAST(SUM(CASE transaction_type WHEN 'income' THEN amount ELSE -amount END) AS REAL) \
                   FROM \"transaction\" WHERE stock_count_id = ?",
            )
            .bind(c.id)
            .fetch_one(&pool)
            .await
            .unwrap();
            assert_eq!(net, 0.0);
            assert!(matches!(void_count(&pool, &sup, c.id, "again".into()).await, Err(InventoryError::Conflict(_))));
            assert!(verify(&pool).await.unwrap().is_empty());
        });
    }

    #[test]
    fn only_supervisors_stock_the_store_and_returns_follow_the_rules() {
        block_on(async {
            let pool = crate::db::test_pool().await;
            let sup = user(&pool, "sup", "supervisor").await;
            let a1 = user(&pool, "a1", "staff").await;
            let a2 = user(&pool, "a2", "staff").await;
            let w = water(&pool, &sup).await;
            assert!(matches!(add_stock(&pool, &a1, w.id, q(1, 0), None).await, Err(InventoryError::Forbidden(_))));
            add_stock(&pool, &sup, w.id, q(3, 0), None).await.unwrap();
            let a = assign(&pool, &sup, AssignInput { item_id: w.id, to_user_id: a1.user_id, qty: q(2, 0), note: None })
                .await
                .unwrap();
            respond(&pool, &a1, a.id, true).await.unwrap();

            assert!(matches!(
                return_to_store(&pool, &a2, w.id, a1.user_id, None, None).await,
                Err(InventoryError::Forbidden(_))
            ));
            return_to_store(&pool, &a1, w.id, a1.user_id, Some(q(0, 2)), None).await.unwrap();
            return_to_store(&pool, &sup, w.id, a1.user_id, None, None).await.unwrap();
            assert_eq!(get_item(&pool, w.id).await.unwrap().store_qty, 12);

            assert!(adjust_stock(&pool, &sup, w.id, "out", q(0, 1), " ".into()).await.is_err(), "reason required");
            adjust_stock(&pool, &sup, w.id, "out", q(0, 1), "broken".into()).await.unwrap();
            assert_eq!(get_item(&pool, w.id).await.unwrap().store_qty, 11);
            assert!(verify(&pool).await.unwrap().is_empty());
        });
    }

    #[test]
    fn only_admins_delete_mistakes_and_only_while_nothing_depends_on_them() {
        block_on(async {
            let pool = crate::db::test_pool().await;
            let admin = user(&pool, "boss", "admin").await;
            let sup = user(&pool, "sup", "supervisor").await;
            let w = water(&pool, &sup).await;
            let twice = add_stock(&pool, &sup, w.id, q(5, 0), None).await.unwrap();
            add_stock(&pool, &sup, w.id, q(5, 0), None).await.unwrap();

            assert!(matches!(delete_store_entry(&pool, &sup, twice.id).await, Err(InventoryError::Forbidden(_))));
            delete_store_entry(&pool, &admin, twice.id).await.unwrap();
            assert_eq!(get_item(&pool, w.id).await.unwrap().store_qty, 20);
            assert!(verify(&pool).await.unwrap().is_empty());

            // Stock that has left the store cannot be un-added.
            let a = assign(&pool, &sup, AssignInput { item_id: w.id, to_user_id: sup.user_id, qty: q(5, 0), note: None })
                .await
                .unwrap();
            let left = list_movements(&pool, &ListFilter { item_id: Some(w.id), movement_type: Some("stock_in".into()), ..Default::default() })
                .await
                .unwrap();
            assert!(matches!(delete_store_entry(&pool, &admin, left[0].id).await, Err(InventoryError::Conflict(_))));
            // Nor can a hand-over be deleted, or an item that has been handed out.
            let handover = list_movements(&pool, &ListFilter { item_id: Some(w.id), movement_type: Some("assign_out".into()), ..Default::default() })
                .await
                .unwrap();
            assert!(delete_store_entry(&pool, &admin, handover[0].id).await.is_err());
            assert_eq!(a.status, "accepted");
            assert!(delete_item(&pool, &admin, w.id).await.is_err());

            // A product only ever stocked is deleted whole.
            let juice = create_item(&pool, &sup, ItemInput {
                kind: "sellable".into(), name: "Juice".into(), sku: None, unit_name: None, pack_name: None,
                units_per_pack: None, unit_price: Some(30.0), pack_price: None, asset_location: None,
                asset_condition: None, asset_serial: None, notes: None, is_active: None,
            })
            .await
            .unwrap();
            add_stock(&pool, &sup, juice.id, q(0, 6), None).await.unwrap();
            delete_item(&pool, &admin, juice.id).await.unwrap();
            assert!(get_item(&pool, juice.id).await.is_err());
            assert!(verify(&pool).await.unwrap().is_empty());
        });
    }

    #[test]
    fn a_pack_size_is_fixed_once_stock_has_moved() {
        block_on(async {
            let pool = crate::db::test_pool().await;
            let sup = user(&pool, "sup", "supervisor").await;
            let w = water(&pool, &sup).await;
            add_stock(&pool, &sup, w.id, q(1, 0), None).await.unwrap();
            let change = ItemInput {
                kind: "sellable".into(),
                name: "Water".into(),
                sku: None,
                unit_name: Some("bottle".into()),
                pack_name: Some("pack".into()),
                units_per_pack: Some(6),
                unit_price: Some(25.0),
                pack_price: None,
                asset_location: None,
                asset_condition: None,
                asset_serial: None,
                notes: None,
                is_active: None,
            };
            assert!(update_item(&pool, &sup, w.id, change).await.is_err());
        });
    }
}
