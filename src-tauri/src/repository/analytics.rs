use chrono::{DateTime, Utc};
use serde::Serialize;
use sqlx::{FromRow, SqlitePool};

#[derive(Debug, Serialize, FromRow)]
pub struct NewMemberRecord {
    pub id: i64,
    pub full_name: String,
    pub email: Option<String>,
    pub phone_number: String,
    pub first_registered_at: DateTime<Utc>,
    pub status: String,
    pub service_id: Option<i64>,
}

#[derive(Debug, Serialize)]
pub struct DailyCountRecord {
    pub date: String,
    pub count: i64,
}

#[derive(Debug, Serialize)]
pub struct OverallStatsRecord {
    pub total_members: i64,
    pub active_members: i64,
    pub pending_members: i64,
    pub frozen_members: i64,
    pub inactive_members: i64,
}

#[derive(Debug, Serialize, FromRow)]
pub struct StatusCountRecord {
    pub status: String,
    pub count: i64,
}

#[derive(Debug, Serialize, FromRow)]
pub struct ServiceMemberCountRecord {
    pub service_name: String,
    pub count: i64,
}

pub async fn overall_stats(pool: &SqlitePool) -> Result<OverallStatsRecord, sqlx::Error> {
    let (total, active, pending, frozen, inactive): (i64, i64, i64, i64, i64) = sqlx::query_as(
        "SELECT \
            COUNT(*) as total, \
            SUM(CASE WHEN status = 'active' THEN 1 ELSE 0 END) as active, \
            SUM(CASE WHEN status = 'pending' THEN 1 ELSE 0 END) as pending, \
            SUM(CASE WHEN status = 'frozen' THEN 1 ELSE 0 END) as frozen, \
            SUM(CASE WHEN status = 'inactive' THEN 1 ELSE 0 END) as inactive \
        FROM member",
    )
    .fetch_one(pool)
    .await?;

    Ok(OverallStatsRecord {
        total_members: total,
        active_members: active,
        pending_members: pending,
        frozen_members: frozen,
        inactive_members: inactive,
    })
}

pub async fn overall_stats_in_range(
    pool: &SqlitePool,
    start: DateTime<Utc>,
    end: DateTime<Utc>,
) -> Result<OverallStatsRecord, sqlx::Error> {
    let (total, active, pending, frozen, inactive): (i64, i64, i64, i64, i64) = sqlx::query_as(
        "SELECT \
            COUNT(*) as total, \
            SUM(CASE WHEN status = 'active' THEN 1 ELSE 0 END) as active, \
            SUM(CASE WHEN status = 'pending' THEN 1 ELSE 0 END) as pending, \
            SUM(CASE WHEN status = 'frozen' THEN 1 ELSE 0 END) as frozen, \
            SUM(CASE WHEN status = 'inactive' THEN 1 ELSE 0 END) as inactive \
        FROM member WHERE first_registered_at >= ? AND first_registered_at < ?",
    )
    .bind(start)
    .bind(end)
    .fetch_one(pool)
    .await?;

    Ok(OverallStatsRecord { total_members: total, active_members: active, pending_members: pending, frozen_members: frozen, inactive_members: inactive })
}

pub async fn list_new_members_in_range(
    pool: &SqlitePool,
    start: DateTime<Utc>,
    end: DateTime<Utc>,
    limit: i64,
) -> Result<Vec<NewMemberRecord>, sqlx::Error> {
    sqlx::query_as::<_, NewMemberRecord>(
        "SELECT id, full_name, email, phone_number, first_registered_at, status, service_id \
         FROM member \
         WHERE first_registered_at >= ? AND first_registered_at < ? \
         ORDER BY first_registered_at DESC \
         LIMIT ?",
    )
    .bind(start)
    .bind(end)
    .bind(limit)
    .fetch_all(pool)
    .await
}

pub async fn daily_new_member_counts(
    pool: &SqlitePool,
    start: DateTime<Utc>,
    end: DateTime<Utc>,
) -> Result<Vec<DailyCountRecord>, sqlx::Error> {
    let rows = sqlx::query_as::<_, (String, i64)>(
        "SELECT strftime('%Y-%m-%d', first_registered_at, 'localtime') as date, COUNT(*) as count
         FROM member
         WHERE first_registered_at >= ? AND first_registered_at < ?
         GROUP BY strftime('%Y-%m-%d', first_registered_at, 'localtime')
         ORDER BY date ASC",
    )
    .bind(start)
    .bind(end)
    .fetch_all(pool)
    .await?;

    Ok(rows
        .into_iter()
        .map(|(date, count)| DailyCountRecord { date, count })
        .collect())
}

pub async fn members_by_status(pool: &SqlitePool) -> Result<Vec<StatusCountRecord>, sqlx::Error> {
    sqlx::query_as::<_, StatusCountRecord>(
        "SELECT status, COUNT(*) as count FROM member GROUP BY status ORDER BY count DESC",
    )
    .fetch_all(pool)
    .await
}

pub async fn members_by_service(pool: &SqlitePool) -> Result<Vec<ServiceMemberCountRecord>, sqlx::Error> {
    sqlx::query_as::<_, ServiceMemberCountRecord>(
        "SELECT COALESCE(s.name, 'Unassigned') as service_name, COUNT(m.id) as count
         FROM member m
         LEFT JOIN service s ON s.id = m.service_id
         GROUP BY COALESCE(s.name, 'Unassigned')
         ORDER BY count DESC",
    )
    .fetch_all(pool)
    .await
}

#[derive(Debug, Serialize)]
pub struct TimeCountRecord {
    pub label: String,
    pub count: i64,
}

pub async fn attendance_counts_week(pool: &SqlitePool) -> Result<Vec<TimeCountRecord>, sqlx::Error> {
    let now = Utc::now();
    let start = now - chrono::Duration::days(6);
    let rows = sqlx::query_as::<_, (String, i64)>(
        "SELECT strftime('%Y-%m-%d', date, 'localtime') as d, COUNT(*) as c
         FROM attendance
         WHERE date >= ? AND date <= ?
         GROUP BY strftime('%Y-%m-%d', date, 'localtime')
         ORDER BY d ASC",
    )
    .bind(start)
    .bind(now)
    .fetch_all(pool)
    .await?;
    Ok(rows.into_iter().map(|(d, c)| TimeCountRecord { label: d, count: c }).collect())
}

pub async fn attendance_counts_month(pool: &SqlitePool) -> Result<Vec<TimeCountRecord>, sqlx::Error> {
    let now = Utc::now();
    let start = now - chrono::Duration::days(29);
    let rows = sqlx::query_as::<_, (String, i64)>(
        "SELECT strftime('%Y-%m-%d', date, 'localtime') as d, COUNT(*) as c
         FROM attendance
         WHERE date >= ? AND date <= ?
         GROUP BY strftime('%Y-%m-%d', date, 'localtime')
         ORDER BY d ASC",
    )
    .bind(start)
    .bind(now)
    .fetch_all(pool)
    .await?;
    Ok(rows.into_iter().map(|(d, c)| TimeCountRecord { label: d, count: c }).collect())
}

pub async fn attendance_counts_year(pool: &SqlitePool) -> Result<Vec<TimeCountRecord>, sqlx::Error> {
    let now = Utc::now();
    let start = now - chrono::Duration::days(365);
    let rows = sqlx::query_as::<_, (String, i64)>(
        "SELECT strftime('%Y-%m', date, 'localtime') as m, COUNT(*) as c
         FROM attendance
         WHERE date >= ? AND date <= ?
         GROUP BY strftime('%Y-%m', date, 'localtime')
         ORDER BY m ASC",
    )
    .bind(start)
    .bind(now)
    .fetch_all(pool)
    .await?;
    Ok(rows.into_iter().map(|(m, c)| TimeCountRecord { label: m, count: c }).collect())
}

pub async fn attendance_counts_by_hour(pool: &SqlitePool, period: &str) -> Result<Vec<TimeCountRecord>, sqlx::Error> {
    let (start, end) = match period {
        "day" => {
            let now = Utc::now();
            (now - chrono::Duration::days(1), now)
        }
        "week" => {
            let now = Utc::now();
            (now - chrono::Duration::days(7), now)
        }
        "month" => {
            let now = Utc::now();
            (now - chrono::Duration::days(30), now)
        }
        "3months" => {
            let now = Utc::now();
            (now - chrono::Duration::days(90), now)
        }
        "6months" => {
            let now = Utc::now();
            (now - chrono::Duration::days(180), now)
        }
        "year" => {
            let now = Utc::now();
            (now - chrono::Duration::days(365), now)
        }
        _ => {
            let now = Utc::now();
            (now - chrono::Duration::days(30), now) // default to month
        }
    };

    let rows = sqlx::query_as::<_, (String, i64)>(
        "SELECT strftime('%H', date, 'localtime') as hour, COUNT(*) as count
         FROM attendance
         WHERE date >= ? AND date <= ?
         GROUP BY strftime('%H', date, 'localtime')
         ORDER BY hour ASC",
    )
    .bind(start)
    .bind(end)
    .fetch_all(pool)
    .await?;

    // Convert to time ranges for better display (e.g., "06:00-07:00")
    Ok(rows.into_iter().map(|(hour, count)| {
        let hour_num: u32 = hour.parse().unwrap_or(0);
        let next_hour = (hour_num + 1) % 24;
        let label = format!("{:02}:00-{:02}:00", hour_num, next_hour);
        TimeCountRecord { label, count }
    }).collect())
}


