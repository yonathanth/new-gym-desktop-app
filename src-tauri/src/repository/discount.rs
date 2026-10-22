use chrono::{DateTime, Utc};
use sqlx::{FromRow, SqlitePool};

// ---------------------------------------------------------------------------
// Database Record Structs
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, FromRow)]
pub struct DiscountRecord {
    pub id: i64,
    pub code: String,
    pub name: String,
    pub description: Option<String>,
    pub discount_type: String, // "percentage" | "flat"
    pub value: f64,
    pub start_date: Option<DateTime<Utc>>,
    pub end_date: Option<DateTime<Utc>>,
    pub is_active: i64,
    pub max_uses: Option<i64>,
    pub times_used: i64,
    pub applies_to_all: i64,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, FromRow)]
pub struct DiscountTargetRecord {
    pub id: i64,
    pub discount_id: i64,
    pub target_type: String, // "membership" | "addon" | "drop_in"
    pub target_id: i64,
    pub created_at: DateTime<Utc>,
}

// ---------------------------------------------------------------------------
// Repository Functions
// ---------------------------------------------------------------------------

pub async fn create_discount(
    pool: &SqlitePool,
    code: &str,
    name: &str,
    description: Option<&str>,
    discount_type: &str,
    value: f64,
    start_date: Option<DateTime<Utc>>,
    end_date: Option<DateTime<Utc>>,
    max_uses: Option<i64>,
    applies_to_all: bool,
) -> Result<i64, sqlx::Error> {
    let result = sqlx::query(
        "INSERT INTO discount (
            code, name, description, discount_type, value,
            start_date, end_date, is_active, max_uses, times_used, applies_to_all,
            created_at, updated_at
        ) VALUES (?, ?, ?, ?, ?, ?, ?, 1, ?, 0, ?, CURRENT_TIMESTAMP, CURRENT_TIMESTAMP)"
    )
    .bind(code)
    .bind(name)
    .bind(description)
    .bind(discount_type)
    .bind(value)
    .bind(start_date)
    .bind(end_date)
    .bind(max_uses)
    .bind(if applies_to_all { 1 } else { 0 })
    .execute(pool)
    .await?;

    Ok(result.last_insert_rowid())
}

pub async fn update_discount(
    pool: &SqlitePool,
    id: i64,
    code: &str,
    name: &str,
    description: Option<&str>,
    discount_type: &str,
    value: f64,
    start_date: Option<DateTime<Utc>>,
    end_date: Option<DateTime<Utc>>,
    is_active: bool,
    max_uses: Option<i64>,
    applies_to_all: bool,
) -> Result<u64, sqlx::Error> {
    let result = sqlx::query(
        "UPDATE discount SET
            code = ?,
            name = ?,
            description = ?,
            discount_type = ?,
            value = ?,
            start_date = ?,
            end_date = ?,
            is_active = ?,
            max_uses = ?,
            applies_to_all = ?,
            updated_at = CURRENT_TIMESTAMP
        WHERE id = ?"
    )
    .bind(code)
    .bind(name)
    .bind(description)
    .bind(discount_type)
    .bind(value)
    .bind(start_date)
    .bind(end_date)
    .bind(if is_active { 1 } else { 0 })
    .bind(max_uses)
    .bind(if applies_to_all { 1 } else { 0 })
    .bind(id)
    .execute(pool)
    .await?;

    Ok(result.rows_affected())
}

pub async fn delete_discount(pool: &SqlitePool, id: i64) -> Result<u64, sqlx::Error> {
    let result = sqlx::query("DELETE FROM discount WHERE id = ?")
        .bind(id)
        .execute(pool)
        .await?;

    Ok(result.rows_affected())
}

pub async fn get_discount_by_id(
    pool: &SqlitePool,
    id: i64,
) -> Result<DiscountRecord, sqlx::Error> {
    sqlx::query_as::<_, DiscountRecord>("SELECT * FROM discount WHERE id = ?")
        .bind(id)
        .fetch_one(pool)
        .await
}

pub async fn get_discount_by_code(
    pool: &SqlitePool,
    code: &str,
) -> Result<Option<DiscountRecord>, sqlx::Error> {
    sqlx::query_as::<_, DiscountRecord>("SELECT * FROM discount WHERE LOWER(code) = LOWER(?)")
        .bind(code.trim())
        .fetch_optional(pool)
        .await
}

pub async fn list_discounts(pool: &SqlitePool) -> Result<Vec<DiscountRecord>, sqlx::Error> {
    sqlx::query_as::<_, DiscountRecord>(
        "SELECT * FROM discount ORDER BY is_active DESC, created_at DESC"
    )
    .fetch_all(pool)
    .await
}

pub async fn set_discount_targets(
    pool: &SqlitePool,
    discount_id: i64,
    targets: &[(String, i64)],
) -> Result<(), sqlx::Error> {
    let mut tx = pool.begin().await?;

    sqlx::query("DELETE FROM discount_target WHERE discount_id = ?")
        .bind(discount_id)
        .execute(&mut *tx)
        .await?;

    for (target_type, target_id) in targets {
        sqlx::query(
            "INSERT INTO discount_target (discount_id, target_type, target_id) VALUES (?, ?, ?)"
        )
        .bind(discount_id)
        .bind(target_type)
        .bind(target_id)
        .execute(&mut *tx)
        .await?;
    }

    tx.commit().await?;
    Ok(())
}

pub async fn get_discount_targets(
    pool: &SqlitePool,
    discount_id: i64,
) -> Result<Vec<DiscountTargetRecord>, sqlx::Error> {
    sqlx::query_as::<_, DiscountTargetRecord>(
        "SELECT * FROM discount_target WHERE discount_id = ? ORDER BY id ASC"
    )
    .bind(discount_id)
    .fetch_all(pool)
    .await
}

pub async fn get_all_discount_targets(
    pool: &SqlitePool,
) -> Result<Vec<DiscountTargetRecord>, sqlx::Error> {
    sqlx::query_as::<_, DiscountTargetRecord>(
        "SELECT * FROM discount_target ORDER BY discount_id ASC, id ASC"
    )
    .fetch_all(pool)
    .await
}

/// Takes back one use, for a booking that was undone. Never goes below zero.
pub async fn decrement_discount_usage(
    pool: &SqlitePool,
    id: i64,
) -> Result<u64, sqlx::Error> {
    let result = sqlx::query(
        "UPDATE discount SET times_used = MAX(times_used - 1, 0), updated_at = CURRENT_TIMESTAMP WHERE id = ?"
    )
    .bind(id)
    .execute(pool)
    .await?;

    Ok(result.rows_affected())
}

pub async fn increment_discount_usage(
    pool: &SqlitePool,
    id: i64,
) -> Result<u64, sqlx::Error> {
    let result = sqlx::query(
        "UPDATE discount SET times_used = times_used + 1, updated_at = CURRENT_TIMESTAMP WHERE id = ?"
    )
    .bind(id)
    .execute(pool)
    .await?;

    Ok(result.rows_affected())
}

pub async fn get_active_discounts_for_target(
    pool: &SqlitePool,
    target_type: &str,
    target_id: i64,
) -> Result<Vec<DiscountRecord>, sqlx::Error> {
    let now = Utc::now();
    sqlx::query_as::<_, DiscountRecord>(
        "SELECT d.* FROM discount d
         WHERE d.is_active = 1
           AND (d.start_date IS NULL OR d.start_date <= ?)
           AND (d.end_date IS NULL OR d.end_date >= ?)
           AND (d.max_uses IS NULL OR d.times_used < d.max_uses)
           AND (
             d.applies_to_all = 1
             OR d.id IN (
               SELECT discount_id FROM discount_target
               WHERE target_type = ? AND target_id = ?
             )
           )
         ORDER BY d.value DESC, d.created_at DESC"
    )
    .bind(now)
    .bind(now)
    .bind(target_type)
    .bind(target_id)
    .fetch_all(pool)
    .await
}
