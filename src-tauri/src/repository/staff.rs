use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use sqlx::{FromRow, QueryBuilder, SqlitePool};

#[derive(Debug, Clone, Serialize, Deserialize, FromRow)]
pub struct StaffRecord {
    pub id: i64,
    pub full_name: String,
    pub phone_number: Option<String>,
    pub role: Option<String>,
    pub fingerprint_template: Option<Vec<u8>>,
    pub expected_check_in_by: Option<String>,
    /// active | suspended | terminated.
    ///
    /// Lets door access be revoked without deleting the person, which would take
    /// their attendance history and the audit trail with it.
    #[serde(default = "default_staff_status")]
    pub status: String,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, FromRow)]
pub struct StaffTemplateRecord {
    pub id: i64,
    pub fingerprint_template: Vec<u8>,
}

fn default_staff_status() -> String {
    "active".to_string()
}

const STAFF_SELECT: &str = "SELECT id, full_name, phone_number, role, fingerprint_template, expected_check_in_by, status, created_at, updated_at FROM staff";

/// Sets employment status. Kept separate from the general update so revoking
/// access is an explicit act rather than a side effect of editing a phone number.
pub async fn set_staff_status(
    pool: &SqlitePool,
    id: i64,
    status: &str,
) -> Result<StaffRecord, sqlx::Error> {
    sqlx::query("UPDATE staff SET status = ?, updated_at = CURRENT_TIMESTAMP WHERE id = ?")
        .bind(status)
        .bind(id)
        .execute(pool)
        .await?;
    get_staff_by_id(pool, id).await
}

pub async fn get_staff_by_id(pool: &SqlitePool, id: i64) -> Result<StaffRecord, sqlx::Error> {
    let row = sqlx::query_as::<_, StaffRecord>(&format!("{} WHERE id = ?", STAFF_SELECT))
        .bind(id)
        .fetch_one(pool)
        .await?;
    Ok(row)
}

pub async fn list_staff(
    pool: &SqlitePool,
    search: Option<&str>,
    limit: Option<i64>,
    offset: Option<i64>,
) -> Result<Vec<StaffRecord>, sqlx::Error> {
    let limit = limit.unwrap_or(50);
    let offset = offset.unwrap_or(0);

    let like_pattern = search.filter(|s| !s.is_empty()).map(|s| format!("%{}%", s));
    let mut qb = QueryBuilder::new(STAFF_SELECT);
    if let Some(ref like) = like_pattern {
        qb.push(" WHERE (full_name LIKE ");
        qb.push_bind(like);
        qb.push(" OR phone_number LIKE ");
        qb.push_bind(like);
        qb.push(" OR CAST(id AS TEXT) LIKE ");
        qb.push_bind(like);
        qb.push(")");
    }
    qb.push(" ORDER BY full_name ASC LIMIT ");
    qb.push_bind(limit);
    qb.push(" OFFSET ");
    qb.push_bind(offset);

    let rows = qb.build_query_as::<StaffRecord>().fetch_all(pool).await?;
    Ok(rows)
}

pub async fn count_staff(pool: &SqlitePool, search: Option<&str>) -> Result<i64, sqlx::Error> {
    let like_pattern = search.filter(|s| !s.is_empty()).map(|s| format!("%{}%", s));
    let mut qb = QueryBuilder::new("SELECT COUNT(1) as cnt FROM staff");
    if let Some(ref like) = like_pattern {
        qb.push(" WHERE (full_name LIKE ");
        qb.push_bind(like);
        qb.push(" OR phone_number LIKE ");
        qb.push_bind(like);
        qb.push(" OR CAST(id AS TEXT) LIKE ");
        qb.push_bind(like);
        qb.push(")");
    }
    let row = qb.build_query_as::<(i64,)>().fetch_one(pool).await?;
    Ok(row.0)
}

pub async fn insert_staff(
    pool: &SqlitePool,
    full_name: &str,
    phone_number: Option<&str>,
    role: Option<&str>,
    fingerprint_template: Option<&[u8]>,
    expected_check_in_by: Option<&str>,
) -> Result<StaffRecord, sqlx::Error> {
    let mut tx = pool.begin().await?;
    sqlx::query(
        "INSERT INTO staff (full_name, phone_number, role, fingerprint_template, expected_check_in_by) VALUES (?, ?, ?, ?, ?)",
    )
    .bind(full_name)
    .bind(phone_number)
    .bind(role)
    .bind(fingerprint_template)
    .bind(expected_check_in_by)
    .execute(&mut *tx)
    .await?;

    let id: (i64,) = sqlx::query_as("SELECT last_insert_rowid()")
        .fetch_one(&mut *tx)
        .await?;

    let rec = sqlx::query_as::<_, StaffRecord>(&format!("{} WHERE id = ?", STAFF_SELECT))
    .bind(id.0)
    .fetch_one(&mut *tx)
    .await?;

    tx.commit().await?;
    Ok(rec)
}

pub async fn update_staff(
    pool: &SqlitePool,
    id: i64,
    full_name: &str,
    phone_number: Option<&str>,
    role: Option<&str>,
    fingerprint_template: Option<&[u8]>,
    expected_check_in_by: Option<&str>,
) -> Result<StaffRecord, sqlx::Error> {
    sqlx::query(
        "UPDATE staff SET full_name = ?, phone_number = ?, role = ?, fingerprint_template = ?, expected_check_in_by = ?, updated_at = CURRENT_TIMESTAMP WHERE id = ?",
    )
    .bind(full_name)
    .bind(phone_number)
    .bind(role)
    .bind(fingerprint_template)
    .bind(expected_check_in_by)
    .bind(id)
    .execute(pool)
    .await?;
    get_staff_by_id(pool, id).await
}

pub async fn delete_staff(pool: &SqlitePool, id: i64) -> Result<(), sqlx::Error> {
    sqlx::query("DELETE FROM staff WHERE id = ?")
        .bind(id)
        .execute(pool)
        .await?;
    Ok(())
}

pub async fn list_staff_templates(pool: &SqlitePool) -> Result<Vec<StaffTemplateRecord>, sqlx::Error> {
    let rows = sqlx::query_as::<_, StaffTemplateRecord>(
        "SELECT id, fingerprint_template FROM staff WHERE fingerprint_template IS NOT NULL",
    )
    .fetch_all(pool)
    .await?;
    Ok(rows)
}

// --- Staff attendance ---

#[derive(Debug, Clone, Serialize, Deserialize, FromRow)]
pub struct StaffAttendanceRecord {
    pub id: i64,
    pub staff_id: i64,
    pub scanned_at: DateTime<Utc>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone)]
pub struct StaffAttendanceListItemRecord {
    pub id: i64,
    pub staff_id: i64,
    pub full_name: String,
    pub scanned_at: DateTime<Utc>,
}

pub async fn insert_staff_attendance(
    pool: &SqlitePool,
    staff_id: i64,
) -> Result<StaffAttendanceRecord, sqlx::Error> {
    let mut tx = pool.begin().await?;
    sqlx::query("INSERT INTO staff_attendance (staff_id) VALUES (?)")
        .bind(staff_id)
        .execute(&mut *tx)
        .await?;

    let id: (i64,) = sqlx::query_as("SELECT last_insert_rowid()")
        .fetch_one(&mut *tx)
        .await?;
    let rec = sqlx::query_as::<_, StaffAttendanceRecord>(
        "SELECT id, staff_id, scanned_at, created_at, updated_at FROM staff_attendance WHERE id = ?",
    )
    .bind(id.0)
    .fetch_one(&mut *tx)
    .await?;

    tx.commit().await?;
    Ok(rec)
}

pub async fn list_staff_attendance_by_staff_and_range(
    pool: &SqlitePool,
    staff_id: i64,
    from_date: &str,
    to_date: &str,
) -> Result<Vec<StaffAttendanceRecord>, sqlx::Error> {
    let rows = sqlx::query_as::<_, StaffAttendanceRecord>(
        "SELECT id, staff_id, scanned_at, created_at, updated_at FROM staff_attendance
         WHERE staff_id = ?
         AND strftime('%Y-%m-%d', datetime(scanned_at, 'localtime')) >= ?
         AND strftime('%Y-%m-%d', datetime(scanned_at, 'localtime')) <= ?
         ORDER BY scanned_at ASC",
    )
    .bind(staff_id)
    .bind(from_date)
    .bind(to_date)
    .fetch_all(pool)
    .await?;
    Ok(rows)
}

pub async fn list_staff_attendance_by_date(
    pool: &SqlitePool,
    date_iso: &str,
) -> Result<Vec<StaffAttendanceListItemRecord>, sqlx::Error> {
    let rows = sqlx::query_as::<_, (i64, i64, String, DateTime<Utc>)>(
        "SELECT a.id, a.staff_id, s.full_name, a.scanned_at
         FROM staff_attendance a
         JOIN staff s ON s.id = a.staff_id
         WHERE strftime('%Y-%m-%d', datetime(a.scanned_at, 'localtime')) = ?
         ORDER BY a.scanned_at ASC",
    )
    .bind(date_iso)
    .fetch_all(pool)
    .await?;

    let results = rows
        .into_iter()
        .map(|(id, staff_id, full_name, scanned_at)| StaffAttendanceListItemRecord {
            id,
            staff_id,
            full_name,
            scanned_at,
        })
        .collect();
    Ok(results)
}

pub async fn count_days_with_attendance_in_range(
    pool: &SqlitePool,
    staff_id: i64,
    from_date: &str,
    to_date: &str,
) -> Result<i64, sqlx::Error> {
    let row = sqlx::query_as::<_, (i64,)>(
        "SELECT COUNT(DISTINCT strftime('%Y-%m-%d', datetime(scanned_at, 'localtime'))) as cnt
         FROM staff_attendance
         WHERE staff_id = ?
         AND strftime('%Y-%m-%d', datetime(scanned_at, 'localtime')) >= ?
         AND strftime('%Y-%m-%d', datetime(scanned_at, 'localtime')) <= ?",
    )
    .bind(staff_id)
    .bind(from_date)
    .bind(to_date)
    .fetch_one(pool)
    .await?;
    Ok(row.0)
}
