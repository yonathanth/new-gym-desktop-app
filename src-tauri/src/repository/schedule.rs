use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use sqlx::{FromRow, SqlitePool};

#[derive(Debug, Clone, Serialize, Deserialize, FromRow)]
pub struct ScheduleRecord {
    pub id: i64,
    pub name: String,
    pub description: Option<String>,
    pub is_main: i64,
    pub is_active: i64,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize, FromRow)]
pub struct ScheduleItemRecord {
    pub id: i64,
    pub schedule_id: i64,
    pub day_of_week: i64,
    pub title: String,
    pub start_time: String,
    pub end_time: String,
    pub time_period: String,
    pub staff_id: Option<i64>,
    pub custom_trainer_name: Option<String>,
    pub room: Option<String>,
    pub color: Option<String>,
    pub capacity: Option<i64>,
    pub notes: Option<String>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize, FromRow)]
pub struct ScheduleItemWithStaffRecord {
    pub id: i64,
    pub schedule_id: i64,
    pub day_of_week: i64,
    pub title: String,
    pub start_time: String,
    pub end_time: String,
    pub time_period: String,
    pub staff_id: Option<i64>,
    pub custom_trainer_name: Option<String>,
    pub room: Option<String>,
    pub color: Option<String>,
    pub capacity: Option<i64>,
    pub notes: Option<String>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    #[sqlx(default)]
    pub staff_name: Option<String>,
    #[sqlx(default)]
    pub staff_role: Option<String>,
}

// ---------------------------------------------------------------------------
// Schedule CRUD
// ---------------------------------------------------------------------------

pub async fn list_schedules(pool: &SqlitePool) -> Result<Vec<ScheduleRecord>, sqlx::Error> {
    sqlx::query_as::<_, ScheduleRecord>(
        "SELECT id, name, description, is_main, is_active, created_at, updated_at
         FROM schedule
         ORDER BY is_main DESC, name ASC"
    )
    .fetch_all(pool)
    .await
}

pub async fn get_schedule_by_id(pool: &SqlitePool, id: i64) -> Result<Option<ScheduleRecord>, sqlx::Error> {
    sqlx::query_as::<_, ScheduleRecord>(
        "SELECT id, name, description, is_main, is_active, created_at, updated_at
         FROM schedule
         WHERE id = ?"
    )
    .bind(id)
    .fetch_optional(pool)
    .await
}

pub async fn get_main_schedule(pool: &SqlitePool) -> Result<Option<ScheduleRecord>, sqlx::Error> {
    sqlx::query_as::<_, ScheduleRecord>(
        "SELECT id, name, description, is_main, is_active, created_at, updated_at
         FROM schedule
         WHERE is_main = 1
         LIMIT 1"
    )
    .fetch_optional(pool)
    .await
}

pub async fn create_schedule(
    pool: &SqlitePool,
    name: &str,
    description: Option<&str>,
    is_main: bool,
    is_active: bool,
) -> Result<i64, sqlx::Error> {
    let mut tx = pool.begin().await?;

    if is_main {
        sqlx::query("UPDATE schedule SET is_main = 0 WHERE is_main = 1")
            .execute(&mut *tx)
            .await?;
    }

    let is_main_int = if is_main { 1 } else { 0 };
    let is_active_int = if is_active { 1 } else { 0 };

    let row: (i64,) = sqlx::query_as(
        "INSERT INTO schedule (name, description, is_main, is_active, created_at, updated_at)
         VALUES (?, ?, ?, ?, CURRENT_TIMESTAMP, CURRENT_TIMESTAMP)
         RETURNING id"
    )
    .bind(name)
    .bind(description)
    .bind(is_main_int)
    .bind(is_active_int)
    .fetch_one(&mut *tx)
    .await?;

    tx.commit().await?;
    Ok(row.0)
}

pub async fn update_schedule(
    pool: &SqlitePool,
    id: i64,
    name: &str,
    description: Option<&str>,
    is_main: bool,
    is_active: bool,
) -> Result<(), sqlx::Error> {
    let mut tx = pool.begin().await?;

    if is_main {
        sqlx::query("UPDATE schedule SET is_main = 0 WHERE id != ?")
            .bind(id)
            .execute(&mut *tx)
            .await?;
    }

    let is_main_int = if is_main { 1 } else { 0 };
    let is_active_int = if is_active { 1 } else { 0 };

    sqlx::query(
        "UPDATE schedule
         SET name = ?, description = ?, is_main = ?, is_active = ?, updated_at = CURRENT_TIMESTAMP
         WHERE id = ?"
    )
    .bind(name)
    .bind(description)
    .bind(is_main_int)
    .bind(is_active_int)
    .bind(id)
    .execute(&mut *tx)
    .await?;

    tx.commit().await?;
    Ok(())
}

pub async fn set_main_schedule(pool: &SqlitePool, id: i64) -> Result<(), sqlx::Error> {
    let mut tx = pool.begin().await?;

    sqlx::query("UPDATE schedule SET is_main = 0 WHERE is_main = 1")
        .execute(&mut *tx)
        .await?;

    sqlx::query("UPDATE schedule SET is_main = 1, is_active = 1, updated_at = CURRENT_TIMESTAMP WHERE id = ?")
        .bind(id)
        .execute(&mut *tx)
        .await?;

    tx.commit().await?;
    Ok(())
}

pub async fn delete_schedule(pool: &SqlitePool, id: i64) -> Result<(), sqlx::Error> {
    sqlx::query("DELETE FROM schedule WHERE id = ?")
        .bind(id)
        .execute(pool)
        .await?;
    Ok(())
}

pub async fn duplicate_schedule(
    pool: &SqlitePool,
    source_id: i64,
    new_name: &str,
) -> Result<i64, sqlx::Error> {
    let mut tx = pool.begin().await?;

    // Create new schedule (not main by default)
    let row: (i64,) = sqlx::query_as(
        "INSERT INTO schedule (name, description, is_main, is_active, created_at, updated_at)
         SELECT ?, description, 0, 1, CURRENT_TIMESTAMP, CURRENT_TIMESTAMP
         FROM schedule WHERE id = ?
         RETURNING id"
    )
    .bind(new_name)
    .bind(source_id)
    .fetch_one(&mut *tx)
    .await?;

    let new_id = row.0;

    // Clone all items from source_id to new_id
    sqlx::query(
        "INSERT INTO schedule_item (
            schedule_id, day_of_week, title, start_time, end_time, time_period,
            staff_id, custom_trainer_name, room, color, capacity, notes,
            created_at, updated_at
         )
         SELECT
            ?, day_of_week, title, start_time, end_time, time_period,
            staff_id, custom_trainer_name, room, color, capacity, notes,
            CURRENT_TIMESTAMP, CURRENT_TIMESTAMP
         FROM schedule_item
         WHERE schedule_id = ?"
    )
    .bind(new_id)
    .bind(source_id)
    .execute(&mut *tx)
    .await?;

    tx.commit().await?;
    Ok(new_id)
}

// ---------------------------------------------------------------------------
// Schedule Items CRUD
// ---------------------------------------------------------------------------

pub async fn list_schedule_items(
    pool: &SqlitePool,
    schedule_id: i64,
    day_of_week: Option<i64>,
    time_period: Option<&str>,
) -> Result<Vec<ScheduleItemWithStaffRecord>, sqlx::Error> {
    let mut sql = String::from(
        "SELECT si.*, s.full_name as staff_name, s.role as staff_role
         FROM schedule_item si
         LEFT JOIN staff s ON si.staff_id = s.id
         WHERE si.schedule_id = ?"
    );

    if day_of_week.is_some() {
        sql.push_str(" AND si.day_of_week = ?");
    }
    if time_period.is_some() {
        sql.push_str(" AND si.time_period = ?");
    }

    sql.push_str(" ORDER BY si.day_of_week ASC, si.start_time ASC");

    let mut q = sqlx::query_as::<_, ScheduleItemWithStaffRecord>(&sql).bind(schedule_id);

    if let Some(d) = day_of_week {
        q = q.bind(d);
    }
    if let Some(tp) = time_period {
        q = q.bind(tp);
    }

    q.fetch_all(pool).await
}

pub async fn get_schedule_item_by_id(
    pool: &SqlitePool,
    id: i64,
) -> Result<Option<ScheduleItemWithStaffRecord>, sqlx::Error> {
    sqlx::query_as::<_, ScheduleItemWithStaffRecord>(
        "SELECT si.*, s.full_name as staff_name, s.role as staff_role
         FROM schedule_item si
         LEFT JOIN staff s ON si.staff_id = s.id
         WHERE si.id = ?"
    )
    .bind(id)
    .fetch_optional(pool)
    .await
}

#[allow(clippy::too_many_arguments)]
pub async fn create_schedule_item(
    pool: &SqlitePool,
    schedule_id: i64,
    day_of_week: i64,
    title: &str,
    start_time: &str,
    end_time: &str,
    time_period: &str,
    staff_id: Option<i64>,
    custom_trainer_name: Option<&str>,
    room: Option<&str>,
    color: Option<&str>,
    capacity: Option<i64>,
    notes: Option<&str>,
) -> Result<i64, sqlx::Error> {
    let row: (i64,) = sqlx::query_as(
        "INSERT INTO schedule_item (
            schedule_id, day_of_week, title, start_time, end_time, time_period,
            staff_id, custom_trainer_name, room, color, capacity, notes,
            created_at, updated_at
         )
         VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, CURRENT_TIMESTAMP, CURRENT_TIMESTAMP)
         RETURNING id"
    )
    .bind(schedule_id)
    .bind(day_of_week)
    .bind(title)
    .bind(start_time)
    .bind(end_time)
    .bind(time_period)
    .bind(staff_id)
    .bind(custom_trainer_name)
    .bind(room)
    .bind(color.unwrap_or("#3b82f6"))
    .bind(capacity)
    .bind(notes)
    .fetch_one(pool)
    .await?;

    Ok(row.0)
}

#[allow(clippy::too_many_arguments)]
pub async fn update_schedule_item(
    pool: &SqlitePool,
    id: i64,
    day_of_week: i64,
    title: &str,
    start_time: &str,
    end_time: &str,
    time_period: &str,
    staff_id: Option<i64>,
    custom_trainer_name: Option<&str>,
    room: Option<&str>,
    color: Option<&str>,
    capacity: Option<i64>,
    notes: Option<&str>,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "UPDATE schedule_item
         SET day_of_week = ?, title = ?, start_time = ?, end_time = ?, time_period = ?,
             staff_id = ?, custom_trainer_name = ?, room = ?, color = ?,
             capacity = ?, notes = ?, updated_at = CURRENT_TIMESTAMP
         WHERE id = ?"
    )
    .bind(day_of_week)
    .bind(title)
    .bind(start_time)
    .bind(end_time)
    .bind(time_period)
    .bind(staff_id)
    .bind(custom_trainer_name)
    .bind(room)
    .bind(color.unwrap_or("#3b82f6"))
    .bind(capacity)
    .bind(notes)
    .bind(id)
    .execute(pool)
    .await?;

    Ok(())
}

pub async fn delete_schedule_item(pool: &SqlitePool, id: i64) -> Result<(), sqlx::Error> {
    sqlx::query("DELETE FROM schedule_item WHERE id = ?")
        .bind(id)
        .execute(pool)
        .await?;
    Ok(())
}
