use chrono::{DateTime, Utc};
use sqlx::{SqlitePool, FromRow, Row, QueryBuilder};

#[derive(Debug, Clone, FromRow)]
pub struct PotentialCustomerRecord {
    pub id: i64,
    pub cloud_id: i64,
    pub full_name: String,
    pub phone_number: String,
    pub email: Option<String>,
    pub registered_at: DateTime<Utc>,
    pub status: String,
    pub converted_at: Option<DateTime<Utc>>,
    pub converted_to_member_id: Option<i64>,
    pub service_id: Option<i64>,
    pub notes: Option<String>,
    pub age: Option<i64>,
    pub height: Option<String>,
    pub telegram_username: Option<String>,
    pub remark: Option<String>,
    pub objective: Option<String>,
    pub last_synced_at: Option<DateTime<Utc>>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

pub async fn insert_potential_customer(
    pool: &SqlitePool,
    cloud_id: i64,
    full_name: &str,
    phone_number: &str,
    email: Option<&str>,
    registered_at: DateTime<Utc>,
    notes: Option<&str>,
    service_id: Option<i64>,
    age: Option<i64>,
    height: Option<&str>,
    telegram_username: Option<&str>,
    remark: Option<&str>,
    objective: Option<&str>,
) -> Result<PotentialCustomerRecord, sqlx::Error> {
    log::debug!("[PC-INSERT] Starting insert for cloud_id={}, name='{}', service_id={:?}", cloud_id, full_name, service_id);
    let mut tx = pool.begin().await?;
    
    // Try to insert with service_id and extra fields
    let result = sqlx::query(
        "INSERT INTO potential_customer (cloud_id, full_name, phone_number, email, registered_at, notes, status, service_id, age, height, telegram_username, remark, objective)
         VALUES (?, ?, ?, ?, ?, ?, 'pending', ?, ?, ?, ?, ?, ?)"
    )
    .bind(cloud_id)
    .bind(full_name)
    .bind(phone_number)
    .bind(email)
    .bind(registered_at)
    .bind(notes)
    .bind(service_id)
    .bind(age)
    .bind(height)
    .bind(telegram_username)
    .bind(remark)
    .bind(objective)
    .execute(&mut *tx)
    .await;

    // If insert fails, check the reason
    if let Err(ref e) = result {
        let error_str = e.to_string();
        log::warn!("[PC-INSERT] Initial insert failed for cloud_id={}: {}", cloud_id, error_str);
        
        if error_str.contains("no such column: service_id") {
            log::warn!("[PC-INSERT] service_id column not found, retrying insert without it for cloud_id={}", cloud_id);
            sqlx::query(
                "INSERT INTO potential_customer (cloud_id, full_name, phone_number, email, registered_at, notes, status)
                 VALUES (?, ?, ?, ?, ?, ?, 'pending')"
            )
            .bind(cloud_id)
            .bind(full_name)
            .bind(phone_number)
            .bind(email)
            .bind(registered_at)
            .bind(notes)
            .execute(&mut *tx)
            .await?;
        } else if error_str.contains("FOREIGN KEY constraint failed") && service_id.is_some() {
            // Service doesn't exist in local database - retry without service_id
            log::warn!("[PC-INSERT] FOREIGN KEY constraint failed for service_id={}, inserting without service reference for cloud_id={}", service_id.unwrap(), cloud_id);
            sqlx::query(
                "INSERT INTO potential_customer (cloud_id, full_name, phone_number, email, registered_at, notes, status, service_id, age, height, telegram_username, remark, objective)
                 VALUES (?, ?, ?, ?, ?, ?, 'pending', NULL, ?, ?, ?, ?, ?)"
            )
            .bind(cloud_id)
            .bind(full_name)
            .bind(phone_number)
            .bind(email)
            .bind(registered_at)
            .bind(notes)
            .bind(age)
            .bind(height)
            .bind(telegram_username)
            .bind(remark)
            .bind(objective)
            .execute(&mut *tx)
            .await?;
        } else {
            log::error!("[PC-INSERT] Unhandled insert error for cloud_id={}: {}", cloud_id, error_str);
            return Err(result.unwrap_err());
        }
    } else {
        log::debug!("[PC-INSERT] Initial insert succeeded for cloud_id={}", cloud_id);
        result?;
    }

    let id: (i64,) = sqlx::query_as("SELECT last_insert_rowid()")
        .fetch_one(&mut *tx)
        .await?;

    let rec = sqlx::query_as::<_, PotentialCustomerRecord>(
        "SELECT id, cloud_id, full_name, phone_number, email, registered_at, status, 
                converted_at, converted_to_member_id, service_id, notes, age, height, telegram_username, remark, objective, last_synced_at, created_at, updated_at
         FROM potential_customer WHERE id = ?"
    )
    .bind(id.0)
    .fetch_one(&mut *tx)
    .await?;

    tx.commit().await?;
    Ok(rec)
}

pub async fn update_potential_customer(
    pool: &SqlitePool,
    id: i64,
    full_name: Option<&str>,
    phone_number: Option<&str>,
    email: Option<&str>,
    notes: Option<&str>,
    service_id: Option<i64>,
    last_synced_at: Option<DateTime<Utc>>,
    age: Option<i64>,
    height: Option<&str>,
    telegram_username: Option<&str>,
    remark: Option<&str>,
    objective: Option<&str>,
) -> Result<u64, sqlx::Error> {
    log::debug!("[PC-UPDATE] Starting update for id={}, service_id={:?}", id, service_id);
    
    // Try update WITH service_id first
    let result = try_update_with_service_id(pool, id, full_name, phone_number, email, notes, service_id, last_synced_at, age, height, telegram_username, remark, objective).await;
    
    // If it failed with service_id error, retry without it
    if let Err(ref e) = result {
        let error_str = e.to_string();
        log::warn!("[PC-UPDATE] Initial update failed for id={}: {}", id, error_str);
        
        let should_retry = (error_str.contains("no such column: service_id") && service_id.is_some()) ||
                           (error_str.contains("FOREIGN KEY constraint failed") && service_id.is_some());
        
        if should_retry {
            if error_str.contains("FOREIGN KEY constraint failed") {
                log::warn!("[PC-UPDATE] FOREIGN KEY constraint failed for service_id={}, retrying without service reference for id={}", service_id.unwrap(), id);
            } else {
                log::warn!("[PC-UPDATE] service_id column not found, retrying update without it for id={}", id);
            }
            
            match try_update_without_service_id(pool, id, full_name, phone_number, email, notes, last_synced_at, age, height, telegram_username, remark, objective).await {
                Ok(r) => {
                    log::info!("[PC-UPDATE] Retry succeeded for id={}: rows_affected={}", id, r);
                    return Ok(r);
                }
                Err(e) => {
                    log::error!("[PC-UPDATE] Retry failed for id={}: {:?}", id, e);
                    return Err(e);
                }
            }
        }
    }
    
    match result {
        Ok(r) => {
            log::info!("[PC-UPDATE] Update succeeded for id={}: rows_affected={}", id, r);
            Ok(r)
        }
        Err(e) => {
            log::error!("[PC-UPDATE] Unhandled error for id={}: {:?}", id, e);
            Err(e)
        }
    }
}

async fn try_update_with_service_id(
    pool: &SqlitePool,
    id: i64,
    full_name: Option<&str>,
    phone_number: Option<&str>,
    email: Option<&str>,
    notes: Option<&str>,
    service_id: Option<i64>,
    last_synced_at: Option<DateTime<Utc>>,
    age: Option<i64>,
    height: Option<&str>,
    telegram_username: Option<&str>,
    remark: Option<&str>,
    objective: Option<&str>,
) -> Result<u64, sqlx::Error> {
    let query = sqlx::query(
        "UPDATE potential_customer SET full_name = COALESCE(?, full_name),
                                       phone_number = COALESCE(?, phone_number),
                                       email = COALESCE(?, email),
                                       notes = COALESCE(?, notes),
                                       service_id = ?,
                                       last_synced_at = COALESCE(?, last_synced_at),
                                       age = COALESCE(?, age),
                                       height = COALESCE(?, height),
                                       telegram_username = COALESCE(?, telegram_username),
                                       remark = COALESCE(?, remark),
                                       objective = COALESCE(?, objective),
                                       updated_at = CURRENT_TIMESTAMP
         WHERE id = ?"
    )
    .bind(full_name)
    .bind(phone_number)
    .bind(email)
    .bind(notes)
    .bind(service_id)
    .bind(last_synced_at)
    .bind(age)
    .bind(height)
    .bind(telegram_username)
    .bind(remark)
    .bind(objective)
    .bind(id);

    let result = query.execute(pool).await?;
    Ok(result.rows_affected())
}

async fn try_update_without_service_id(
    pool: &SqlitePool,
    id: i64,
    full_name: Option<&str>,
    phone_number: Option<&str>,
    email: Option<&str>,
    notes: Option<&str>,
    last_synced_at: Option<DateTime<Utc>>,
    age: Option<i64>,
    height: Option<&str>,
    telegram_username: Option<&str>,
    remark: Option<&str>,
    objective: Option<&str>,
) -> Result<u64, sqlx::Error> {
    let query = sqlx::query(
        "UPDATE potential_customer SET full_name = COALESCE(?, full_name),
                                       phone_number = COALESCE(?, phone_number),
                                       email = COALESCE(?, email),
                                       notes = COALESCE(?, notes),
                                       last_synced_at = COALESCE(?, last_synced_at),
                                       age = COALESCE(?, age),
                                       height = COALESCE(?, height),
                                       telegram_username = COALESCE(?, telegram_username),
                                       remark = COALESCE(?, remark),
                                       objective = COALESCE(?, objective),
                                       updated_at = CURRENT_TIMESTAMP
         WHERE id = ?"
    )
    .bind(full_name)
    .bind(phone_number)
    .bind(email)
    .bind(notes)
    .bind(last_synced_at)
    .bind(age)
    .bind(height)
    .bind(telegram_username)
    .bind(remark)
    .bind(objective)
    .bind(id);

    let result = query.execute(pool).await?;
    Ok(result.rows_affected())
}

pub async fn find_by_cloud_id(
    pool: &SqlitePool,
    cloud_id: i64,
) -> Result<Option<PotentialCustomerRecord>, sqlx::Error> {
    let result = sqlx::query_as::<_, PotentialCustomerRecord>(
        "SELECT id, cloud_id, full_name, phone_number, email, registered_at, status, 
                converted_at, converted_to_member_id, service_id, notes, age, height, telegram_username, remark, objective, last_synced_at, created_at, updated_at
         FROM potential_customer WHERE cloud_id = ?"
    )
    .bind(cloud_id)
    .fetch_optional(pool)
    .await?;
    Ok(result)
}

/// What the prospects list is narrowed to. Every part is optional.
#[derive(Debug, Default, Clone, serde::Deserialize)]
pub struct LeadFilter {
    pub status: Option<String>,
    pub search: Option<String>,
    /// Which date the range applies to: "added" (the default) or "joined".
    pub date_field: Option<String>,
    pub from: Option<DateTime<Utc>>,
    pub to: Option<DateTime<Utc>>,
    /// The plans they said they were interested in; any of them matches.
    pub service_ids: Option<Vec<i64>>,
    /// "local" (added at the desk) or "cloud" (from the website).
    pub source: Option<String>,
}

/// Adds the filter's conditions to a query that already has a `WHERE 1=1`. The status
/// is left out when `with_status` is false, for counting every status at once.
pub fn push_lead_filter<'a>(qb: &mut QueryBuilder<'a, sqlx::Sqlite>, f: &'a LeadFilter, with_status: bool) {
    if with_status {
        if let Some(st) = f.status.as_deref().filter(|s| !s.is_empty() && *s != "all") {
            qb.push(" AND status = ").push_bind(st);
        }
    }
    if let Some(term) = f.search.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        let like = format!("%{}%", term);
        qb.push(" AND (full_name LIKE ").push_bind(like.clone());
        qb.push(" OR phone_number LIKE ").push_bind(like.clone());
        qb.push(" OR COALESCE(email, '') LIKE ").push_bind(like);
        qb.push(")");
    }
    // Compared through julianday: stored timestamps come in more than one format.
    let column = if f.date_field.as_deref() == Some("joined") { "converted_at" } else { "registered_at" };
    if let Some(from) = f.from {
        qb.push(format!(" AND julianday({}) >= julianday(", column)).push_bind(from).push(")");
    }
    if let Some(to) = f.to {
        qb.push(format!(" AND julianday({}) <= julianday(", column)).push_bind(to).push(")");
    }
    if let Some(ids) = f.service_ids.as_ref().filter(|ids| !ids.is_empty()) {
        qb.push(" AND service_id IN (");
        let mut sep = qb.separated(", ");
        for id in ids {
            sep.push_bind(*id);
        }
        qb.push(")");
    }
    match f.source.as_deref() {
        Some("local") => {
            qb.push(" AND cloud_id < 0");
        }
        Some("cloud") => {
            qb.push(" AND cloud_id >= 0");
        }
        _ => {}
    }
}

pub async fn list_potential_customers(
    pool: &SqlitePool,
    filter: &LeadFilter,
    limit: Option<i64>,
    offset: Option<i64>,
) -> Result<Vec<PotentialCustomerRecord>, sqlx::Error> {
    let limit = limit.unwrap_or(100);
    let offset = offset.unwrap_or(0);

    let mut qb = QueryBuilder::new(
        "SELECT id, cloud_id, full_name, phone_number, email, registered_at, status,
                converted_at, converted_to_member_id, service_id, notes, age, height, telegram_username, remark, objective, last_synced_at, created_at, updated_at
         FROM potential_customer WHERE 1=1"
    );
    push_lead_filter(&mut qb, filter, true);

    qb.push(" ORDER BY registered_at DESC LIMIT ");
    qb.push_bind(limit);
    qb.push(" OFFSET ");
    qb.push_bind(offset);

    let rows = qb.build().fetch_all(pool).await?;

    let mut results = Vec::new();
    for row in rows {
        results.push(PotentialCustomerRecord {
            id: row.get("id"),
            cloud_id: row.get("cloud_id"),
            full_name: row.get("full_name"),
            phone_number: row.get("phone_number"),
            email: row.get("email"),
            registered_at: row.get("registered_at"),
            status: row.get("status"),
            converted_at: row.get("converted_at"),
            converted_to_member_id: row.get("converted_to_member_id"),
            service_id: row.get("service_id"),
            notes: row.get("notes"),
            age: row.get("age"),
            height: row.get("height"),
            telegram_username: row.get("telegram_username"),
            remark: row.get("remark"),
            objective: row.get("objective"),
            last_synced_at: row.get("last_synced_at"),
            created_at: row.get("created_at"),
            updated_at: row.get("updated_at"),
        });
    }

    Ok(results)
}

pub async fn mark_as_converted(
    pool: &SqlitePool,
    id: i64,
    member_id: i64,
) -> Result<u64, sqlx::Error> {
    let result = sqlx::query(
        "UPDATE potential_customer 
         SET status = 'converted', converted_at = CURRENT_TIMESTAMP, converted_to_member_id = ?, updated_at = CURRENT_TIMESTAMP
         WHERE id = ?"
    )
    .bind(member_id)
    .bind(id)
    .execute(pool)
    .await?;
    Ok(result.rows_affected())
}

pub async fn find_by_id(
    pool: &SqlitePool,
    id: i64,
) -> Result<Option<PotentialCustomerRecord>, sqlx::Error> {
    let result = sqlx::query_as::<_, PotentialCustomerRecord>(
        "SELECT id, cloud_id, full_name, phone_number, email, registered_at, status, 
                converted_at, converted_to_member_id, service_id, notes, age, height, telegram_username, remark, objective, last_synced_at, created_at, updated_at
         FROM potential_customer WHERE id = ?"
    )
    .bind(id)
    .fetch_optional(pool)
    .await?;
    Ok(result)
}

pub async fn delete_potential_customer(
    pool: &SqlitePool,
    id: i64,
) -> Result<u64, sqlx::Error> {
    let result = sqlx::query("DELETE FROM potential_customer WHERE id = ?")
        .bind(id)
        .execute(pool)
        .await?;
    Ok(result.rows_affected())
}

pub async fn find_by_phone_or_email(
    pool: &SqlitePool,
    phone_number: Option<&str>,
    email: Option<&str>,
) -> Result<Option<PotentialCustomerRecord>, sqlx::Error> {
    let mut qb = QueryBuilder::new(
        "SELECT id, cloud_id, full_name, phone_number, email, registered_at, status, 
                converted_at, converted_to_member_id, service_id, notes, age, height, telegram_username, remark, objective, last_synced_at, created_at, updated_at
         FROM potential_customer WHERE "
    );

    if let Some(phone) = phone_number {
        qb.push("phone_number = ");
        qb.push_bind(phone);
        if email.is_some() {
            qb.push(" OR ");
        }
    }
    if let Some(em) = email {
        qb.push("email = ");
        qb.push_bind(em);
    }

    qb.push(" LIMIT 1");

    let result = qb.build_query_as::<PotentialCustomerRecord>()
        .fetch_optional(pool)
        .await?;
    Ok(result)
}

