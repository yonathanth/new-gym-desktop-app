use chrono::{DateTime, Utc};
use serde::Serialize;
use sqlx::{Sqlite, SqlitePool, FromRow, Row, QueryBuilder};

/// Minutes since `a.date` using local wall time (matches existing `datetime(a.date, 'localtime')` usage).
fn minutes_since_check_in_local_sql() -> &'static str {
    "CAST((strftime('%s','now','localtime') - strftime('%s', datetime(a.date, 'localtime'))) / 60 AS INTEGER)"
}

fn push_session_presence_filter(
    qb: &mut QueryBuilder<'_, Sqlite>,
    has_where: &mut bool,
    session_filter: Option<&str>,
    timeout_minutes: i64,
) {
    let op = match session_filter {
        Some("on_floor") => "<=",
        Some("likely_left") => ">",
        _ => return,
    };
    if !*has_where {
        qb.push(" WHERE ");
        *has_where = true;
    } else {
        qb.push(" AND ");
    }
    qb.push(minutes_since_check_in_local_sql());
    qb.push(" ");
    qb.push(op);
    qb.push(" ");
    qb.push_bind(timeout_minutes);
}

#[derive(Debug, Clone, FromRow)]
pub struct AttendanceRecord {
    pub id: i64,
    pub member_id: i64,
    pub date: DateTime<Utc>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

pub async fn has_attendance_today(pool: &SqlitePool, member_id: i64) -> Result<bool, sqlx::Error> {
    let (exists,): (i64,) = sqlx::query_as(
        "SELECT EXISTS(SELECT 1 FROM attendance WHERE member_id = ? AND strftime('%Y-%m-%d', datetime(date, 'localtime')) = strftime('%Y-%m-%d', 'now', 'localtime'))"
    )
    .bind(member_id)
    .fetch_one(pool)
    .await?;
    Ok(exists == 1)
}

pub async fn insert_attendance(pool: &SqlitePool, member_id: i64) -> Result<AttendanceRecord, sqlx::Error> {
    let mut tx = pool.begin().await?;
    sqlx::query(
        "INSERT INTO attendance (member_id) VALUES (?)"
    )
    .bind(member_id)
    .execute(&mut *tx)
    .await?;

    let id: (i64,) = sqlx::query_as("SELECT last_insert_rowid()")
        .fetch_one(&mut *tx)
        .await?;

    let rec = sqlx::query_as::<_, AttendanceRecord>(
        "SELECT id, member_id, date, created_at, updated_at FROM attendance WHERE id = ?"
    )
    .bind(id.0)
    .fetch_one(&mut *tx)
    .await?;

    tx.commit().await?;
    Ok(rec)
}

#[derive(Debug, Clone)]
pub struct AttendanceListItemRecord {
    pub member_id: i64,
    pub full_name: String,
    pub phone_number: String,
    pub status: String,
    pub subscription_start_date: DateTime<Utc>,
    pub subscription_end_date: DateTime<Utc>,
    pub subscription_used_count: i64,
    pub service_max_usage: Option<i64>,
    pub service_name: Option<String>,
    pub service_color: Option<String>,
    pub attendance_date: DateTime<Utc>,
    pub minutes_since_check_in_local: i64,
}

pub async fn list_attendance_by_date(
    pool: &SqlitePool,
    date_iso: &str,
    search: Option<&str>,
    limit: Option<i64>,
    offset: Option<i64>,
    sort_by: Option<&str>,
    sort_order: Option<&str>,
    start_hour: Option<i64>,
    end_hour: Option<i64>,
    session_filter: Option<&str>,
    timeout_minutes: i64,
) -> Result<Vec<AttendanceListItemRecord>, sqlx::Error> {
    log::debug!("[ATTENDANCE-REPO] list_attendance_by_date called: date='{}', search={:?}, start_hour={:?}, end_hour={:?}, session_filter={:?}", date_iso, search, start_hour, end_hour, session_filter);
    
    let limit = limit.unwrap_or(100);
    let offset = offset.unwrap_or(0);
    let sort_order = sort_direction(sort_order);

    let order_clause = match sort_by {
        Some("name") => " ORDER BY m.full_name",
        Some("id") => " ORDER BY m.id",
        _ => " ORDER BY a.date", // default: by attendance date
    };

    let mut qb = QueryBuilder::new(
        "SELECT m.id as member_id, m.full_name as full_name, m.phone_number as phone_number, \
         m.status as status, m.subscription_start_date as subscription_start_date, \
         m.subscription_end_date as subscription_end_date, m.subscription_used_count as subscription_used_count, \
         s.max_usage_count as service_max_usage, s.name as service_name, s.color as service_color, \
         a.date as attendance_date, ",
    );
    qb.push(minutes_since_check_in_local_sql());
    qb.push(
        " as minutes_since_check_in_local \
         FROM attendance a \
         JOIN member m ON a.member_id = m.id \
         LEFT JOIN service s ON m.service_id = s.id ",
    );
    let mut has_where = false;

    // Optional: filter by date if provided (but make it optional)
    if !date_iso.is_empty() {
        qb.push(" WHERE strftime('%Y-%m-%d', datetime(a.date, 'localtime')) = ");
        qb.push_bind(date_iso);
        has_where = true;
    }

    // Time filter
    if let Some(h) = start_hour {
        if !has_where {
            qb.push(" WHERE ");
            has_where = true;
        } else {
            qb.push(" AND ");
        }
        qb.push("CAST(strftime('%H', datetime(a.date, 'localtime')) AS INTEGER) >= ");
        qb.push_bind(h);
    }
    if let Some(h) = end_hour {
        if !has_where {
            qb.push(" WHERE ");
            has_where = true;
        } else {
            qb.push(" AND ");
        }
        qb.push("CAST(strftime('%H', datetime(a.date, 'localtime')) AS INTEGER) <= ");
        qb.push_bind(h);
    }

    // Search filter
    let like_pattern = search.map(|search_term| format!("%{}%", search_term));
    if let Some(ref like) = like_pattern {
        if !has_where {
            qb.push(" WHERE ");
            has_where = true;
        } else {
            qb.push(" AND ");
        }
        qb.push("(m.full_name LIKE ");
        qb.push_bind(like);
        qb.push(" OR m.phone_number LIKE ");
        qb.push_bind(like);
        qb.push(" OR CAST(m.id AS TEXT) LIKE ");
        qb.push_bind(like);
        qb.push(")");
    }

    push_session_presence_filter(&mut qb, &mut has_where, session_filter, timeout_minutes);

    qb.push(order_clause);
    qb.push(" ");
    qb.push(sort_order);
    qb.push(" LIMIT ");
    qb.push_bind(limit);
    qb.push(" OFFSET ");
    qb.push_bind(offset);

    log::debug!("[ATTENDANCE-REPO] Executing query with sort_by={:?}, sort_order={:?}, limit={}, offset={}", sort_by, sort_order, limit, offset);
    
    let rows = match qb.build().fetch_all(pool).await {
        Ok(r) => {
            log::debug!("[ATTENDANCE-REPO] Query succeeded: {} rows returned", r.len());
            r
        }
        Err(e) => {
            log::error!("[ATTENDANCE-REPO] Query failed: {}", e);
            return Err(e);
        }
    };

    let mut results = Vec::new();
    for row in rows {
        results.push(AttendanceListItemRecord {
            member_id: row.get("member_id"),
            full_name: row.get::<String, _>("full_name"),
            phone_number: row.get::<String, _>("phone_number"),
            status: row.get::<String, _>("status"),
            subscription_start_date: row.get("subscription_start_date"),
            subscription_end_date: row.get("subscription_end_date"),
            subscription_used_count: row.get("subscription_used_count"),
            service_max_usage: row.get("service_max_usage"),
            service_name: row.get("service_name"),
            service_color: row.get("service_color"),
            attendance_date: row.get("attendance_date"),
            minutes_since_check_in_local: row.get("minutes_since_check_in_local"),
        });
    }

    // Sort by due in Rust if requested
    if sort_by == Some("due") {
        // we cannot compute days left here without context; service layer will compute if needed
        // keep DB order; service layer will re-sort
    }

    Ok(results)
}

pub async fn count_attendance_by_date(
    pool: &SqlitePool,
    date_iso: &str,
    start_hour: Option<i64>,
    end_hour: Option<i64>,
    session_filter: Option<&str>,
    timeout_minutes: i64,
) -> Result<i64, sqlx::Error> {
    let mut qb = QueryBuilder::new("SELECT COUNT(1) as cnt FROM attendance a");
    let mut has_where = false;
    
    if !date_iso.is_empty() {
        qb.push(" WHERE strftime('%Y-%m-%d', datetime(a.date, 'localtime')) = ");
        qb.push_bind(date_iso);
        has_where = true;
    }
    
    if let Some(h) = start_hour {
        if !has_where {
            qb.push(" WHERE ");
            has_where = true;
        } else {
            qb.push(" AND ");
        }
        qb.push("CAST(strftime('%H', datetime(a.date, 'localtime')) AS INTEGER) >= ");
        qb.push_bind(h);
    }
    if let Some(h) = end_hour {
        if !has_where {
            qb.push(" WHERE ");
            has_where = true;
        } else {
            qb.push(" AND ");
        }
        qb.push("CAST(strftime('%H', datetime(a.date, 'localtime')) AS INTEGER) <= ");
        qb.push_bind(h);
    }

    push_session_presence_filter(&mut qb, &mut has_where, session_filter, timeout_minutes);
    
    let row = qb.build_query_as::<(i64,)>().fetch_one(pool).await?;
    Ok(row.0)
}

#[derive(Debug, Serialize, FromRow, Clone)]
pub struct AttendanceServiceCountRecord {
    pub service_id: Option<i64>,
    pub service_name: Option<String>,
    pub count: i64,
}

pub async fn stats_by_date(
    pool: &SqlitePool,
    date_iso: &str,
    start_hour: Option<i64>,
    end_hour: Option<i64>,
    session_filter: Option<&str>,
    timeout_minutes: i64,
) -> Result<(i64, i64, Vec<AttendanceServiceCountRecord>), sqlx::Error> {
    // Total count
    let total = count_attendance_by_date(
        pool,
        date_iso,
        start_hour,
        end_hour,
        session_filter,
        timeout_minutes,
    )
    .await?;

    // Unique members
    let mut qb_unique = QueryBuilder::new("SELECT COUNT(DISTINCT member_id) as cnt FROM attendance a");
    let mut has_where = false;
    
    if !date_iso.is_empty() {
        qb_unique.push(" WHERE strftime('%Y-%m-%d', datetime(a.date, 'localtime')) = ");
        qb_unique.push_bind(date_iso);
        has_where = true;
    }
    
    if let Some(h) = start_hour {
        if !has_where {
            qb_unique.push(" WHERE ");
            has_where = true;
        } else {
            qb_unique.push(" AND ");
        }
        qb_unique.push("CAST(strftime('%H', datetime(a.date, 'localtime')) AS INTEGER) >= ");
        qb_unique.push_bind(h);
    }
    if let Some(h) = end_hour {
        if !has_where {
            qb_unique.push(" WHERE ");
            has_where = true;
        } else {
            qb_unique.push(" AND ");
        }
        qb_unique.push("CAST(strftime('%H', datetime(a.date, 'localtime')) AS INTEGER) <= ");
        qb_unique.push_bind(h);
    }

    push_session_presence_filter(
        &mut qb_unique,
        &mut has_where,
        session_filter,
        timeout_minutes,
    );
    
    let unique_row = qb_unique.build_query_as::<(i64,)>().fetch_one(pool).await?;
    let unique_members = unique_row.0;

    // Counts by service
    let mut qb_service = QueryBuilder::new(
        "SELECT m.service_id as service_id, s.name as service_name, COUNT(*) as count \
         FROM attendance a \
         LEFT JOIN member m ON m.id = a.member_id \
         LEFT JOIN service s ON s.id = m.service_id",
    );
    has_where = false;
    
    if !date_iso.is_empty() {
        qb_service.push(" WHERE strftime('%Y-%m-%d', datetime(a.date, 'localtime')) = ");
        qb_service.push_bind(date_iso);
        has_where = true;
    }
    
    if let Some(h) = start_hour {
        if !has_where {
            qb_service.push(" WHERE ");
            has_where = true;
        } else {
            qb_service.push(" AND ");
        }
        qb_service.push("CAST(strftime('%H', datetime(a.date, 'localtime')) AS INTEGER) >= ");
        qb_service.push_bind(h);
    }
    if let Some(h) = end_hour {
        if !has_where {
            qb_service.push(" WHERE ");
            has_where = true;
        } else {
            qb_service.push(" AND ");
        }
        qb_service.push("CAST(strftime('%H', datetime(a.date, 'localtime')) AS INTEGER) <= ");
        qb_service.push_bind(h);
    }

    push_session_presence_filter(
        &mut qb_service,
        &mut has_where,
        session_filter,
        timeout_minutes,
    );
    
    qb_service.push(" GROUP BY m.service_id, s.name ORDER BY count DESC");

    let service_counts = qb_service
        .build_query_as::<AttendanceServiceCountRecord>()
        .fetch_all(pool)
        .await?;

    Ok((total, unique_members, service_counts))
}


/// Inserts an attendance row stamped with the time the scan actually happened, and
/// keyed by the terminal's own log identity.
///
/// A terminal that was offline replays its whole buffer on reconnect. Those scans
/// must keep their original timestamps rather than collapsing onto today, and the
/// unique index on `device_log_key` makes a repeated replay a no-op instead of a
/// duplicate. Returns `Ok(None)` when the scan was already recorded.
pub async fn insert_attendance_from_device(
    pool: &SqlitePool,
    member_id: i64,
    occurred_at: chrono::DateTime<chrono::Utc>,
    terminal_id: i64,
    device_log_key: &str,
) -> Result<Option<AttendanceRecord>, sqlx::Error> {
    // One attendance row per member per day, matching the live check-in path.
    //
    // A terminal replaying a weekend re-sends every scan, and a member who came and
    // went three times on Saturday produced three records. Inserting all of them
    // would make a backfilled day look different from a live one and inflate every
    // attendance count built on top.
    let (already,): (i64,) = sqlx::query_as(
        "SELECT EXISTS(SELECT 1 FROM attendance WHERE member_id = ? \
         AND date(datetime(date, 'localtime')) = date(datetime(?, 'localtime')))",
    )
    .bind(member_id)
    .bind(occurred_at)
    .fetch_one(pool)
    .await?;
    if already == 1 {
        return Ok(None);
    }

    let result = sqlx::query(
        "INSERT OR IGNORE INTO attendance (member_id, date, source_terminal_id, device_log_key) \
         VALUES (?, ?, ?, ?)",
    )
    .bind(member_id)
    .bind(occurred_at)
    .bind(terminal_id)
    .bind(device_log_key)
    .execute(pool)
    .await?;

    if result.rows_affected() == 0 {
        return Ok(None);
    }

    let rec = sqlx::query_as::<_, AttendanceRecord>(
        "SELECT id, member_id, date, created_at, updated_at FROM attendance WHERE device_log_key = ?",
    )
    .bind(device_log_key)
    .fetch_one(pool)
    .await?;
    Ok(Some(rec))
}

/// True when this exact device scan has already been recorded.
pub async fn device_log_exists(pool: &SqlitePool, device_log_key: &str) -> Result<bool, sqlx::Error> {
    let (exists,): (i64,) = sqlx::query_as(
        "SELECT EXISTS(SELECT 1 FROM attendance WHERE device_log_key = ?)",
    )
    .bind(device_log_key)
    .fetch_one(pool)
    .await?;
    Ok(exists == 1)
}

/// The caller's sort direction as SQL. It is pushed into the query as text, so
/// only these two literals may ever reach it; anything else falls back to the
/// newest-first default.
fn sort_direction(requested: Option<&str>) -> &'static str {
    match requested {
        Some(d) if d.eq_ignore_ascii_case("asc") => "ASC",
        _ => "DESC",
    }
}

#[cfg(test)]
mod sort_direction_tests {
    use super::sort_direction;

    #[test]
    fn only_asc_or_desc_reach_the_query() {
        assert_eq!(sort_direction(Some("asc")), "ASC");
        assert_eq!(sort_direction(Some("ASC")), "ASC");
        assert_eq!(sort_direction(Some("desc")), "DESC");
        assert_eq!(sort_direction(None), "DESC");
        assert_eq!(sort_direction(Some("desc; DROP TABLE member")), "DESC");
        assert_eq!(sort_direction(Some("asc, (SELECT 1)")), "DESC");
    }
}
