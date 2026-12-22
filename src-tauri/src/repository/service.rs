use serde::{Serialize, Deserialize};
use sqlx::{FromRow, SqlitePool};

#[derive(Debug, Clone, Serialize, Deserialize, FromRow)]
pub struct ServiceRecord {
    pub id: i64,
    pub name: String,
    pub period: i64,
    pub price: f64,
    pub category: String,
    #[serde(default)]
    pub color: Option<String>,
    pub description: Option<String>,
    pub max_usage_count: Option<i64>,
    pub usage_type: String,
    pub status: String,
    /// Set on a group plan: how many people take it together, exactly or (when
    /// `group_open_ended`) at least.
    #[serde(default)]
    #[sqlx(default)]
    pub group_size: Option<i64>,
    /// 'total' or 'per_person' on a group plan; what `price` means.
    #[serde(default)]
    #[sqlx(default)]
    pub group_pricing: Option<String>,
    /// On a group plan: `group_size` is the minimum ("N or more") and the price is
    /// always per person.
    #[serde(default)]
    #[sqlx(default)]
    pub group_open_ended: bool,
}

#[derive(Debug, Clone, Serialize, FromRow)]
pub struct ServiceCategoryCountRecord {
    pub category: String,
    pub count: i64,
}

pub async fn insert_service(
    pool: &SqlitePool,
    name: &str,
    period: i64,
    price: f64,
    category: &str,
    color: Option<&str>,
    description: Option<&str>,
    max_usage_count: Option<i64>,
    usage_type: &str,
    status: &str,
    group_size: Option<i64>,
    group_pricing: Option<&str>,
    group_open_ended: bool,
) -> Result<ServiceRecord, sqlx::Error> {
    let mut tx = pool.begin().await?;
    sqlx::query(
        "INSERT INTO service (name, period, price, category, color, description, max_usage_count, usage_type, status, group_size, group_pricing, group_open_ended)
         VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
    )
    .bind(name)
    .bind(period)
    .bind(price)
    .bind(category)
    .bind(color)
    .bind(description)
    .bind(max_usage_count)
    .bind(usage_type)
    .bind(status)
    .bind(group_size)
    .bind(group_pricing)
    .bind(group_open_ended)
    .execute(&mut *tx)
    .await?;

    let id: (i64,) = sqlx::query_as("SELECT last_insert_rowid()")
        .fetch_one(&mut *tx)
        .await?;

    let rec = sqlx::query_as::<_, ServiceRecord>(
        "SELECT id, name, period, price, category, color, description, max_usage_count, usage_type, status,
                group_size, group_pricing, group_open_ended
         FROM service WHERE id = ?",
    )
    .bind(id.0)
    .fetch_one(&mut *tx)
    .await?;

    tx.commit().await?;
    Ok(rec)
}

pub async fn get_service_by_id(pool: &SqlitePool, id: i64) -> Result<ServiceRecord, sqlx::Error> {
    sqlx::query_as::<_, ServiceRecord>(
        "SELECT id, name, period, price, category, color, description, max_usage_count, usage_type, status,
                group_size, group_pricing, group_open_ended
         FROM service WHERE id = ?",
    )
    .bind(id)
    .fetch_one(pool)
    .await
}

pub async fn list_services(
    pool: &SqlitePool,
    limit: Option<i64>,
    offset: Option<i64>,
) -> Result<Vec<ServiceRecord>, sqlx::Error> {
    let limit = limit.unwrap_or(100);
    let offset = offset.unwrap_or(0);
    sqlx::query_as::<_, ServiceRecord>(
        "SELECT id, name, period, price, category, color, description, max_usage_count, usage_type, status,
                group_size, group_pricing, group_open_ended
         FROM service
         ORDER BY created_at DESC
         LIMIT ? OFFSET ?",
    )
    .bind(limit)
    .bind(offset)
    .fetch_all(pool)
    .await
}

pub async fn count_services_by_category(
    pool: &SqlitePool,
) -> Result<Vec<ServiceCategoryCountRecord>, sqlx::Error> {
    sqlx::query_as::<_, ServiceCategoryCountRecord>(
        "SELECT category, COUNT(1) as count FROM service GROUP BY category",
    )
    .fetch_all(pool)
    .await
}

pub async fn count_services_total(pool: &SqlitePool) -> Result<i64, sqlx::Error> {
    let (count,): (i64,) = sqlx::query_as("SELECT COUNT(1) FROM service")
        .fetch_one(pool)
        .await?;
    Ok(count)
}

pub async fn update_service(
    pool: &SqlitePool,
    id: i64,
    name: &str,
    period: i64,
    price: f64,
    category: &str,
    color: Option<&str>,
    description: Option<&str>,
    max_usage_count: Option<i64>,
    usage_type: &str,
    status: &str,
    group_size: Option<i64>,
    group_pricing: Option<&str>,
    group_open_ended: bool,
) -> Result<ServiceRecord, sqlx::Error> {
    let result = sqlx::query(
        "UPDATE service SET name = ?, period = ?, price = ?, category = ?, color = ?, description = ?, max_usage_count = ?, usage_type = ?, status = ?, group_size = ?, group_pricing = ?, group_open_ended = ?, updated_at = CURRENT_TIMESTAMP WHERE id = ?",
    )
    .bind(name)
    .bind(period)
    .bind(price)
    .bind(category)
    .bind(color)
    .bind(description)
    .bind(max_usage_count)
    .bind(usage_type)
    .bind(status)
    .bind(group_size)
    .bind(group_pricing)
    .bind(group_open_ended)
    .bind(id)
    .execute(pool)
    .await?;

    if result.rows_affected() == 0 {
        return Err(sqlx::Error::RowNotFound);
    }

    get_service_by_id(pool, id).await
}

pub async fn delete_service(pool: &SqlitePool, id: i64) -> Result<u64, sqlx::Error> {
    let res = sqlx::query("DELETE FROM service WHERE id = ?")
        .bind(id)
        .execute(pool)
        .await?;
    Ok(res.rows_affected())
}

pub async fn count_members_for_service(pool: &SqlitePool, id: i64) -> Result<i64, sqlx::Error> {
    let (count,): (i64,) = sqlx::query_as("SELECT COUNT(1) FROM member WHERE service_id = ?")
        .bind(id)
        .fetch_one(pool)
        .await?;
    Ok(count)
}


