use chrono::{DateTime, Utc};
use sqlx::{FromRow, SqlitePool};

// ---------------------------------------------------------------------------
// Database Record Structs
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, FromRow)]
pub struct FinanceCutRecord {
    pub id: i64,
    pub name: String,
    pub description: Option<String>,
    pub cut_type: String, // "percentage" | "flat"
    pub value: f64,
    pub applies_to_all: i64,
    pub is_active: i64,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, FromRow)]
pub struct FinanceCutTargetRecord {
    pub id: i64,
    pub cut_id: i64,
    pub target_type: String, // "membership" | "addon" | "drop_in"
    pub target_id: i64,
    pub created_at: DateTime<Utc>,
}

// ---------------------------------------------------------------------------
// Repository Functions
// ---------------------------------------------------------------------------

pub async fn create_cut(
    pool: &SqlitePool,
    name: &str,
    description: Option<&str>,
    cut_type: &str,
    value: f64,
    applies_to_all: bool,
    is_active: bool,
) -> Result<i64, sqlx::Error> {
    let result = sqlx::query(
        "INSERT INTO finance_cut (
            name, description, cut_type, value, applies_to_all, is_active,
            created_at, updated_at
        ) VALUES (?, ?, ?, ?, ?, ?, CURRENT_TIMESTAMP, CURRENT_TIMESTAMP)"
    )
    .bind(name)
    .bind(description)
    .bind(cut_type)
    .bind(value)
    .bind(if applies_to_all { 1 } else { 0 })
    .bind(if is_active { 1 } else { 0 })
    .execute(pool)
    .await?;

    Ok(result.last_insert_rowid())
}

pub async fn update_cut(
    pool: &SqlitePool,
    id: i64,
    name: &str,
    description: Option<&str>,
    cut_type: &str,
    value: f64,
    applies_to_all: bool,
    is_active: bool,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "UPDATE finance_cut SET
            name = ?,
            description = ?,
            cut_type = ?,
            value = ?,
            applies_to_all = ?,
            is_active = ?,
            updated_at = CURRENT_TIMESTAMP
        WHERE id = ?"
    )
    .bind(name)
    .bind(description)
    .bind(cut_type)
    .bind(value)
    .bind(if applies_to_all { 1 } else { 0 })
    .bind(if is_active { 1 } else { 0 })
    .bind(id)
    .execute(pool)
    .await?;

    Ok(())
}

pub async fn toggle_cut_active(pool: &SqlitePool, id: i64) -> Result<bool, sqlx::Error> {
    let rec: Option<(i64,)> = sqlx::query_as("SELECT is_active FROM finance_cut WHERE id = ?")
        .bind(id)
        .fetch_optional(pool)
        .await?;

    if let Some((current,)) = rec {
        let new_state = if current == 1 { 0 } else { 1 };
        sqlx::query("UPDATE finance_cut SET is_active = ?, updated_at = CURRENT_TIMESTAMP WHERE id = ?")
            .bind(new_state)
            .bind(id)
            .execute(pool)
            .await?;
        Ok(new_state == 1)
    } else {
        Err(sqlx::Error::RowNotFound)
    }
}

pub async fn delete_cut(pool: &SqlitePool, id: i64) -> Result<(), sqlx::Error> {
    sqlx::query("DELETE FROM finance_cut WHERE id = ?")
        .bind(id)
        .execute(pool)
        .await?;
    Ok(())
}

pub async fn get_cut_by_id(
    pool: &SqlitePool,
    id: i64,
) -> Result<Option<FinanceCutRecord>, sqlx::Error> {
    sqlx::query_as::<_, FinanceCutRecord>("SELECT * FROM finance_cut WHERE id = ?")
        .bind(id)
        .fetch_optional(pool)
        .await
}

pub async fn list_cuts(pool: &SqlitePool) -> Result<Vec<FinanceCutRecord>, sqlx::Error> {
    sqlx::query_as::<_, FinanceCutRecord>(
        "SELECT * FROM finance_cut ORDER BY id DESC"
    )
    .fetch_all(pool)
    .await
}

pub async fn list_active_cuts(pool: &SqlitePool) -> Result<Vec<FinanceCutRecord>, sqlx::Error> {
    sqlx::query_as::<_, FinanceCutRecord>(
        "SELECT * FROM finance_cut WHERE is_active = 1 ORDER BY id ASC"
    )
    .fetch_all(pool)
    .await
}

// ---------------------------------------------------------------------------
// Targets
// ---------------------------------------------------------------------------

pub async fn get_targets_for_cut(
    pool: &SqlitePool,
    cut_id: i64,
) -> Result<Vec<FinanceCutTargetRecord>, sqlx::Error> {
    sqlx::query_as::<_, FinanceCutTargetRecord>(
        "SELECT * FROM finance_cut_target WHERE cut_id = ? ORDER BY target_type, target_id"
    )
    .bind(cut_id)
    .fetch_all(pool)
    .await
}

pub async fn get_all_targets_for_cuts(
    pool: &SqlitePool,
    cut_ids: &[i64],
) -> Result<Vec<FinanceCutTargetRecord>, sqlx::Error> {
    if cut_ids.is_empty() {
        return Ok(vec![]);
    }

    let placeholders = cut_ids.iter().map(|_| "?").collect::<Vec<_>>().join(",");
    let query_str = format!(
        "SELECT * FROM finance_cut_target WHERE cut_id IN ({}) ORDER BY cut_id, target_type, target_id",
        placeholders
    );

    let mut query = sqlx::query_as::<_, FinanceCutTargetRecord>(&query_str);
    for id in cut_ids {
        query = query.bind(id);
    }

    query.fetch_all(pool).await
}

pub async fn set_cut_targets(
    pool: &SqlitePool,
    cut_id: i64,
    targets: &[(String, i64)],
) -> Result<(), sqlx::Error> {
    let mut tx = pool.begin().await?;

    sqlx::query("DELETE FROM finance_cut_target WHERE cut_id = ?")
        .bind(cut_id)
        .execute(&mut *tx)
        .await?;

    for (target_type, target_id) in targets {
        sqlx::query(
            "INSERT INTO finance_cut_target (cut_id, target_type, target_id, created_at)
             VALUES (?, ?, ?, CURRENT_TIMESTAMP)"
        )
        .bind(cut_id)
        .bind(target_type)
        .bind(target_id)
        .execute(&mut *tx)
        .await?;
    }

    tx.commit().await?;
    Ok(())
}
