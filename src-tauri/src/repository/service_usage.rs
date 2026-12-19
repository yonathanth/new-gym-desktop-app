use chrono::{DateTime, Utc};
use sqlx::{FromRow, SqlitePool};

// ---------------------------------------------------------------------------
// Database Record Structs
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, FromRow)]
pub struct UsageServiceRecord {
    pub id: i64,
    pub name: String,
    pub category: String,
    pub description: Option<String>,
    pub price: f64,
    pub status: String,
    pub color: Option<String>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    /// Hours a drop-in of this service opens the door; None: the Daily pass default
    /// (Settings) for that category, no door for any other; 0: never.
    pub door_access_hours: Option<i64>,
}

#[derive(Debug, Clone, FromRow)]
pub struct ServiceUsageRecord {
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
    pub usage_date: DateTime<Utc>,
    pub notes: Option<String>,
    pub transaction_id: Option<i64>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, FromRow)]
pub struct ServiceUsageWithJoins {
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
    pub usage_date: DateTime<Utc>,
    pub notes: Option<String>,
    pub transaction_id: Option<i64>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    pub service_name: String,
    pub service_category: String,
    pub service_color: Option<String>,
    pub payment_method_name: Option<String>,
    pub trainer_name: Option<String>,
}

#[derive(Debug, Clone)]
pub struct ServiceUsageSummary {
    pub today_count: i64,
    pub today_revenue: f64,
    pub total_count: i64,
    pub member_count: i64,
    pub walk_in_count: i64,
}

// ---------------------------------------------------------------------------
// Usage Service Catalog Operations
// ---------------------------------------------------------------------------

pub async fn insert_usage_service(
    pool: &SqlitePool,
    name: &str,
    category: &str,
    description: Option<&str>,
    price: f64,
    color: Option<&str>,
    door_access_hours: Option<i64>,
) -> Result<UsageServiceRecord, sqlx::Error> {
    let now = Utc::now();
    let rec = sqlx::query_as::<_, UsageServiceRecord>(
        r#"
        INSERT INTO usage_service (name, category, description, price, status, color, created_at, updated_at, door_access_hours)
        VALUES (?, ?, ?, ?, 'active', ?, ?, ?, ?)
        RETURNING id, name, category, description, price, status, color, created_at, updated_at, door_access_hours
        "#
    )
    .bind(name)
    .bind(category)
    .bind(description)
    .bind(price)
    .bind(color)
    .bind(now)
    .bind(now)
    .bind(door_access_hours)
    .fetch_one(pool)
    .await?;

    Ok(rec)
}

pub async fn update_usage_service(
    pool: &SqlitePool,
    id: i64,
    name: &str,
    category: &str,
    description: Option<&str>,
    price: f64,
    status: &str,
    color: Option<&str>,
    door_access_hours: Option<i64>,
) -> Result<UsageServiceRecord, sqlx::Error> {
    let now = Utc::now();
    let rec = sqlx::query_as::<_, UsageServiceRecord>(
        r#"
        UPDATE usage_service
        SET name = ?, category = ?, description = ?, price = ?, status = ?, color = ?, updated_at = ?,
            door_access_hours = ?
        WHERE id = ?
        RETURNING id, name, category, description, price, status, color, created_at, updated_at, door_access_hours
        "#
    )
    .bind(name)
    .bind(category)
    .bind(description)
    .bind(price)
    .bind(status)
    .bind(color)
    .bind(now)
    .bind(door_access_hours)
    .bind(id)
    .fetch_one(pool)
    .await?;

    Ok(rec)
}

pub async fn delete_usage_service(pool: &SqlitePool, id: i64) -> Result<bool, sqlx::Error> {
    let res = sqlx::query("DELETE FROM usage_service WHERE id = ?")
        .bind(id)
        .execute(pool)
        .await?;
    Ok(res.rows_affected() > 0)
}

pub async fn get_usage_service_by_id(
    pool: &SqlitePool,
    id: i64,
) -> Result<UsageServiceRecord, sqlx::Error> {
    sqlx::query_as::<_, UsageServiceRecord>(
        "SELECT id, name, category, description, price, status, color, created_at, updated_at, door_access_hours FROM usage_service WHERE id = ?"
    )
    .bind(id)
    .fetch_one(pool)
    .await
}

pub async fn list_usage_services(
    pool: &SqlitePool,
    category: Option<&str>,
    status: Option<&str>,
) -> Result<Vec<UsageServiceRecord>, sqlx::Error> {
    let mut query = "SELECT id, name, category, description, price, status, color, created_at, updated_at, door_access_hours FROM usage_service WHERE 1=1".to_string();

    if category.is_some() {
        query.push_str(" AND category = ?");
    }
    if status.is_some() {
        query.push_str(" AND status = ?");
    }
    query.push_str(" ORDER BY name ASC");

    let mut q = sqlx::query_as::<_, UsageServiceRecord>(&query);
    if let Some(c) = category {
        q = q.bind(c);
    }
    if let Some(s) = status {
        q = q.bind(s);
    }

    q.fetch_all(pool).await
}

// ---------------------------------------------------------------------------
// Service Usage Record Operations
// ---------------------------------------------------------------------------

pub async fn insert_service_usage(
    pool: &SqlitePool,
    usage_service_id: i64,
    customer_type: &str,
    member_id: Option<i64>,
    customer_name: &str,
    customer_phone: Option<&str>,
    quantity: i64,
    unit_price: f64,
    total_amount: f64,
    payment_method_id: Option<i64>,
    usage_date: DateTime<Utc>,
    notes: Option<&str>,
    transaction_id: Option<i64>,
) -> Result<ServiceUsageRecord, sqlx::Error> {
    let now = Utc::now();
    let rec = sqlx::query_as::<_, ServiceUsageRecord>(
        r#"
        INSERT INTO service_usage (
            usage_service_id, customer_type, member_id, customer_name, customer_phone,
            quantity, unit_price, total_amount, payment_method_id, payment_status,
            usage_date, notes, transaction_id, created_at, updated_at
        )
        VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, 'paid', ?, ?, ?, ?, ?)
        RETURNING id, usage_service_id, customer_type, member_id, customer_name, customer_phone,
                  quantity, unit_price, total_amount, payment_method_id, payment_status,
                  usage_date, notes, transaction_id, created_at, updated_at
        "#
    )
    .bind(usage_service_id)
    .bind(customer_type)
    .bind(member_id)
    .bind(customer_name)
    .bind(customer_phone)
    .bind(quantity)
    .bind(unit_price)
    .bind(total_amount)
    .bind(payment_method_id)
    .bind(usage_date)
    .bind(notes)
    .bind(transaction_id)
    .bind(now)
    .bind(now)
    // Drained, not fetch_one: fetch_one hands back the RETURNING row before SQLite has
    // finished the statement, so the insert is not yet committed and a read on another
    // pooled connection right after (the door pass, the list) does not see the sale.
    .fetch_all(pool)
    .await?
    .into_iter()
    .next()
    .ok_or(sqlx::Error::RowNotFound)?;

    Ok(rec)
}

/// Takes back a usage line from a visit that could not be saved whole.
pub async fn delete_service_usage(pool: &SqlitePool, id: i64) -> Result<(), sqlx::Error> {
    sqlx::query("DELETE FROM service_usage WHERE id = ?")
        .bind(id)
        .execute(pool)
        .await?;
    Ok(())
}

pub async fn update_service_usage_transaction_id(
    pool: &SqlitePool,
    usage_id: i64,
    transaction_id: i64,
) -> Result<(), sqlx::Error> {
    sqlx::query("UPDATE service_usage SET transaction_id = ? WHERE id = ?")
        .bind(transaction_id)
        .bind(usage_id)
        .execute(pool)
        .await?;
    Ok(())
}

pub async fn get_service_usage_by_id(
    pool: &SqlitePool,
    id: i64,
) -> Result<ServiceUsageWithJoins, sqlx::Error> {
    sqlx::query_as::<_, ServiceUsageWithJoins>(
        r#"
        SELECT
            su.id,
            su.usage_service_id,
            su.customer_type,
            su.member_id,
            su.customer_name,
            su.customer_phone,
            su.quantity,
            su.unit_price,
            su.total_amount,
            su.payment_method_id,
            su.payment_status,
            su.usage_date,
            su.notes,
            su.transaction_id,
            su.created_at,
            su.updated_at,
            us.name as service_name,
            us.category as service_category,
            us.color as service_color,
            pm.name as payment_method_name,
            COALESCE(st.full_name, su.trainer_name) as trainer_name
        FROM service_usage su
        JOIN usage_service us ON us.id = su.usage_service_id
        LEFT JOIN payment_method pm ON pm.id = su.payment_method_id
        LEFT JOIN staff st ON st.id = su.trainer_staff_id
        WHERE su.id = ?
        "#
    )
    .bind(id)
    .fetch_one(pool)
    .await
}

pub async fn list_service_usages(
    pool: &SqlitePool,
    start_date: Option<DateTime<Utc>>,
    end_date: Option<DateTime<Utc>>,
    customer_type: Option<&str>,
    usage_service_id: Option<i64>,
    member_id: Option<i64>,
    search: Option<&str>,
    limit: i64,
    offset: i64,
) -> Result<Vec<ServiceUsageWithJoins>, sqlx::Error> {
    let search = search.map(str::trim).filter(|s| !s.is_empty()).map(|s| format!("%{}%", s));
    let mut query = r#"
        SELECT
            su.id,
            su.usage_service_id,
            su.customer_type,
            su.member_id,
            su.customer_name,
            su.customer_phone,
            su.quantity,
            su.unit_price,
            su.total_amount,
            su.payment_method_id,
            su.payment_status,
            su.usage_date,
            su.notes,
            su.transaction_id,
            su.created_at,
            su.updated_at,
            us.name as service_name,
            us.category as service_category,
            us.color as service_color,
            pm.name as payment_method_name,
            COALESCE(st.full_name, su.trainer_name) as trainer_name
        FROM service_usage su
        JOIN usage_service us ON us.id = su.usage_service_id
        LEFT JOIN payment_method pm ON pm.id = su.payment_method_id
        LEFT JOIN staff st ON st.id = su.trainer_staff_id
        WHERE 1=1
    "#.to_string();

    if start_date.is_some() {
        query.push_str(" AND su.usage_date >= ?");
    }
    if end_date.is_some() {
        query.push_str(" AND su.usage_date <= ?");
    }
    if customer_type.is_some() {
        query.push_str(" AND su.customer_type = ?");
    }
    if usage_service_id.is_some() {
        query.push_str(" AND su.usage_service_id = ?");
    }
    if member_id.is_some() {
        query.push_str(" AND su.member_id = ?");
    }
    if search.is_some() {
        query.push_str(" AND (su.customer_name LIKE ? OR us.name LIKE ? OR COALESCE(su.customer_phone, '') LIKE ? OR COALESCE(su.notes, '') LIKE ? OR COALESCE(st.full_name, su.trainer_name, '') LIKE ?)");
    }

    query.push_str(" ORDER BY su.usage_date DESC, su.id DESC LIMIT ? OFFSET ?");

    let mut q = sqlx::query_as::<_, ServiceUsageWithJoins>(&query);

    if let Some(st) = start_date {
        q = q.bind(st);
    }
    if let Some(et) = end_date {
        q = q.bind(et);
    }
    if let Some(ct) = customer_type {
        q = q.bind(ct);
    }
    if let Some(sid) = usage_service_id {
        q = q.bind(sid);
    }
    if let Some(mid) = member_id {
        q = q.bind(mid);
    }
    if let Some(pattern) = &search {
        for _ in 0..5 {
            q = q.bind(pattern.clone());
        }
    }

    q = q.bind(limit).bind(offset);

    q.fetch_all(pool).await
}

pub async fn get_service_usage_summary(
    pool: &SqlitePool,
    today_start: DateTime<Utc>,
    today_end: DateTime<Utc>,
) -> Result<ServiceUsageSummary, sqlx::Error> {
    #[derive(FromRow)]
    struct SummaryRow {
        today_count: i64,
        today_revenue: Option<f64>,
        total_count: i64,
        member_count: i64,
        walk_in_count: i64,
    }

    let row = sqlx::query_as::<_, SummaryRow>(
        r#"
        SELECT
            COALESCE(SUM(CASE WHEN usage_date >= ? AND usage_date <= ? THEN 1 ELSE 0 END), 0) as today_count,
            COALESCE(SUM(CASE WHEN usage_date >= ? AND usage_date <= ? THEN total_amount ELSE 0.0 END), 0.0) as today_revenue,
            COUNT(*) as total_count,
            COALESCE(SUM(CASE WHEN customer_type = 'member' THEN 1 ELSE 0 END), 0) as member_count,
            COALESCE(SUM(CASE WHEN customer_type = 'walk_in' THEN 1 ELSE 0 END), 0) as walk_in_count
        FROM service_usage
        "#
    )
    .bind(today_start)
    .bind(today_end)
    .bind(today_start)
    .bind(today_end)
    .fetch_one(pool)
    .await?;

    Ok(ServiceUsageSummary {
        today_count: row.today_count,
        today_revenue: row.today_revenue.unwrap_or(0.0),
        total_count: row.total_count,
        member_count: row.member_count,
        walk_in_count: row.walk_in_count,
    })
}

/// Count and takings for everything matching the drop-in filters, however many there
/// are. The page used to add up only the rows it had loaded.
#[derive(Debug, Clone, serde::Serialize, sqlx::FromRow)]
pub struct ServiceUsageTotals {
    pub count: i64,
    pub revenue: f64,
    pub walk_ins: i64,
    pub members: i64,
}

pub async fn totals_service_usages(
    pool: &SqlitePool,
    start_date: Option<DateTime<Utc>>,
    end_date: Option<DateTime<Utc>>,
    customer_type: Option<&str>,
    usage_service_id: Option<i64>,
    member_id: Option<i64>,
    search: Option<&str>,
) -> Result<ServiceUsageTotals, sqlx::Error> {
    let search = search.map(str::trim).filter(|s| !s.is_empty()).map(|s| format!("%{}%", s));
    let mut qb = sqlx::QueryBuilder::<sqlx::Sqlite>::new(
        "SELECT COUNT(*) AS count, CAST(COALESCE(SUM(su.total_amount), 0) AS REAL) AS revenue, \
                COALESCE(SUM(su.customer_type = 'walk_in'), 0) AS walk_ins, \
                COALESCE(SUM(su.customer_type = 'member'), 0) AS members \
           FROM service_usage su \
           JOIN usage_service us ON us.id = su.usage_service_id \
           LEFT JOIN staff st ON st.id = su.trainer_staff_id \
          WHERE 1=1",
    );
    if let Some(v) = start_date {
        qb.push(" AND su.usage_date >= ").push_bind(v);
    }
    if let Some(v) = end_date {
        qb.push(" AND su.usage_date <= ").push_bind(v);
    }
    if let Some(v) = customer_type {
        qb.push(" AND su.customer_type = ").push_bind(v.to_string());
    }
    if let Some(v) = usage_service_id {
        qb.push(" AND su.usage_service_id = ").push_bind(v);
    }
    if let Some(v) = member_id {
        qb.push(" AND su.member_id = ").push_bind(v);
    }
    if let Some(pattern) = search {
        qb.push(" AND (su.customer_name LIKE ").push_bind(pattern.clone())
            .push(" OR us.name LIKE ").push_bind(pattern.clone())
            .push(" OR COALESCE(su.customer_phone, '') LIKE ").push_bind(pattern.clone())
            .push(" OR COALESCE(su.notes, '') LIKE ").push_bind(pattern.clone())
            .push(" OR COALESCE(st.full_name, su.trainer_name, '') LIKE ").push_bind(pattern)
            .push(")");
    }
    qb.build_query_as::<ServiceUsageTotals>().fetch_one(pool).await
}
