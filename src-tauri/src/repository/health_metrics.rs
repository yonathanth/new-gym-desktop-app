use serde::{Serialize, Deserialize};
use sqlx::{FromRow, SqlitePool};
use chrono::{DateTime, Utc};

#[derive(Debug, Clone, Serialize, Deserialize, FromRow)]
pub struct HealthMetricHistoryRecord {
    pub id: i64,
    pub member_id: i64,
    pub measured_at: DateTime<Utc>,
    pub weight: Option<f64>,
    pub bmi: Option<f64>,
    pub body_fat_percent: Option<f64>,
    pub heart_rate: Option<i64>,
    pub muscle_mass: Option<f64>,
    pub lean_body_mass: Option<f64>,
    pub bone_mass: Option<f64>,
    pub skeletal_muscle_mass: Option<f64>,
    pub visceral_fat: Option<i64>,
    pub subcutaneous_fat_percent: Option<f64>,
    pub protein_percent: Option<f64>,
    pub bmr: Option<i64>,
    pub body_age: Option<i64>,
    pub body_type: Option<String>,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize, FromRow)]
pub struct HealthMetricStandardRecord {
    pub id: i64,
    pub metric_name: String,
    pub age_min: Option<i64>,
    pub age_max: Option<i64>,
    pub gender: Option<String>,
    pub low_max: Option<f64>,
    pub standard_min: Option<f64>,
    pub standard_max: Option<f64>,
    pub high_min: Option<f64>,
    pub excellent_min: Option<f64>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize, FromRow)]
pub struct HealthMetricReminderRecord {
    pub id: i64,
    pub reminder_type: String,
    pub days_interval: i64,
    pub enabled: i64,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

pub async fn insert_health_metric_history(
    pool: &SqlitePool,
    member_id: i64,
    measured_at: DateTime<Utc>,
    weight: Option<f64>,
    bmi: Option<f64>,
    body_fat_percent: Option<f64>,
    heart_rate: Option<i64>,
    muscle_mass: Option<f64>,
    lean_body_mass: Option<f64>,
    bone_mass: Option<f64>,
    skeletal_muscle_mass: Option<f64>,
    visceral_fat: Option<i64>,
    subcutaneous_fat_percent: Option<f64>,
    protein_percent: Option<f64>,
    bmr: Option<i64>,
    body_age: Option<i64>,
    body_type: Option<&str>,
) -> Result<HealthMetricHistoryRecord, sqlx::Error> {
    let mut tx = pool.begin().await?;
    
    sqlx::query(
        "INSERT INTO health_metric_history (
            member_id, measured_at, weight, bmi, body_fat_percent, heart_rate,
            muscle_mass, lean_body_mass, bone_mass, skeletal_muscle_mass,
            visceral_fat, subcutaneous_fat_percent, protein_percent,
            bmr, body_age, body_type
        ) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)"
    )
    .bind(member_id)
    .bind(measured_at)
    .bind(weight)
    .bind(bmi)
    .bind(body_fat_percent)
    .bind(heart_rate)
    .bind(muscle_mass)
    .bind(lean_body_mass)
    .bind(bone_mass)
    .bind(skeletal_muscle_mass)
    .bind(visceral_fat)
    .bind(subcutaneous_fat_percent)
    .bind(protein_percent)
    .bind(bmr)
    .bind(body_age)
    .bind(body_type)
    .execute(&mut *tx)
    .await?;

    let id: (i64,) = sqlx::query_as("SELECT last_insert_rowid()")
        .fetch_one(&mut *tx)
        .await?;

    let rec = sqlx::query_as::<_, HealthMetricHistoryRecord>(
        "SELECT * FROM health_metric_history WHERE id = ?"
    )
    .bind(id.0)
    .fetch_one(&mut *tx)
    .await?;

    tx.commit().await?;
    Ok(rec)
}

pub async fn get_health_metric_history_by_member(
    pool: &SqlitePool,
    member_id: i64,
    limit: Option<i64>,
    offset: Option<i64>,
) -> Result<Vec<HealthMetricHistoryRecord>, sqlx::Error> {
    let limit = limit.unwrap_or(100);
    let offset = offset.unwrap_or(0);
    
    sqlx::query_as::<_, HealthMetricHistoryRecord>(
        "SELECT * FROM health_metric_history 
         WHERE member_id = ? 
         ORDER BY measured_at DESC 
         LIMIT ? OFFSET ?"
    )
    .bind(member_id)
    .bind(limit)
    .bind(offset)
    .fetch_all(pool)
    .await
}

pub async fn get_latest_health_metric_by_member(
    pool: &SqlitePool,
    member_id: i64,
) -> Result<Option<HealthMetricHistoryRecord>, sqlx::Error> {
    let result = sqlx::query_as::<_, HealthMetricHistoryRecord>(
        "SELECT * FROM health_metric_history 
         WHERE member_id = ? 
         ORDER BY measured_at DESC 
         LIMIT 1"
    )
    .bind(member_id)
    .fetch_optional(pool)
    .await?;
    
    Ok(result)
}

pub async fn get_health_metric_standards(
    pool: &SqlitePool,
    metric_name: &str,
    age: Option<i64>,
    gender: Option<&str>,
) -> Result<Vec<HealthMetricStandardRecord>, sqlx::Error> {
    // Build query dynamically based on filters
    let base_query = "SELECT * FROM health_metric_standards WHERE metric_name = ?";
    
    match (age, gender) {
        (Some(age_val), Some(gender_val)) => {
            sqlx::query_as::<_, HealthMetricStandardRecord>(
                &format!("{} AND (age_min IS NULL OR age_min <= ?) AND (age_max IS NULL OR age_max >= ?) AND (gender IS NULL OR gender = ?) ORDER BY age_min DESC, gender DESC", base_query)
            )
            .bind(metric_name)
            .bind(age_val)
            .bind(age_val)
            .bind(gender_val)
            .fetch_all(pool)
            .await
        }
        (Some(age_val), None) => {
            sqlx::query_as::<_, HealthMetricStandardRecord>(
                &format!("{} AND (age_min IS NULL OR age_min <= ?) AND (age_max IS NULL OR age_max >= ?) AND gender IS NULL ORDER BY age_min DESC", base_query)
            )
            .bind(metric_name)
            .bind(age_val)
            .bind(age_val)
            .fetch_all(pool)
            .await
        }
        (None, Some(gender_val)) => {
            sqlx::query_as::<_, HealthMetricStandardRecord>(
                &format!("{} AND age_min IS NULL AND age_max IS NULL AND (gender IS NULL OR gender = ?) ORDER BY gender DESC", base_query)
            )
            .bind(metric_name)
            .bind(gender_val)
            .fetch_all(pool)
            .await
        }
        (None, None) => {
            sqlx::query_as::<_, HealthMetricStandardRecord>(
                &format!("{} AND age_min IS NULL AND age_max IS NULL AND gender IS NULL", base_query)
            )
            .bind(metric_name)
            .fetch_all(pool)
            .await
        }
    }
}

pub async fn get_all_health_metric_standards(
    pool: &SqlitePool,
) -> Result<Vec<HealthMetricStandardRecord>, sqlx::Error> {
    sqlx::query_as::<_, HealthMetricStandardRecord>(
        "SELECT * FROM health_metric_standards ORDER BY metric_name, age_min, gender"
    )
    .fetch_all(pool)
    .await
}

pub async fn insert_health_metric_standard(
    pool: &SqlitePool,
    metric_name: &str,
    age_min: Option<i64>,
    age_max: Option<i64>,
    gender: Option<&str>,
    low_max: Option<f64>,
    standard_min: Option<f64>,
    standard_max: Option<f64>,
    high_min: Option<f64>,
    excellent_min: Option<f64>,
) -> Result<HealthMetricStandardRecord, sqlx::Error> {
    let mut tx = pool.begin().await?;
    
    sqlx::query(
        "INSERT INTO health_metric_standards (
            metric_name, age_min, age_max, gender,
            low_max, standard_min, standard_max, high_min, excellent_min
        ) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?)"
    )
    .bind(metric_name)
    .bind(age_min)
    .bind(age_max)
    .bind(gender)
    .bind(low_max)
    .bind(standard_min)
    .bind(standard_max)
    .bind(high_min)
    .bind(excellent_min)
    .execute(&mut *tx)
    .await?;

    let id: (i64,) = sqlx::query_as("SELECT last_insert_rowid()")
        .fetch_one(&mut *tx)
        .await?;

    let rec = sqlx::query_as::<_, HealthMetricStandardRecord>(
        "SELECT * FROM health_metric_standards WHERE id = ?"
    )
    .bind(id.0)
    .fetch_one(&mut *tx)
    .await?;

    tx.commit().await?;
    Ok(rec)
}

pub async fn update_health_metric_standard(
    pool: &SqlitePool,
    id: i64,
    age_min: Option<i64>,
    age_max: Option<i64>,
    gender: Option<&str>,
    low_max: Option<f64>,
    standard_min: Option<f64>,
    standard_max: Option<f64>,
    high_min: Option<f64>,
    excellent_min: Option<f64>,
) -> Result<HealthMetricStandardRecord, sqlx::Error> {
    let mut tx = pool.begin().await?;
    
    sqlx::query(
        "UPDATE health_metric_standards SET
            age_min = ?, age_max = ?, gender = ?,
            low_max = ?, standard_min = ?, standard_max = ?, high_min = ?, excellent_min = ?,
            updated_at = CURRENT_TIMESTAMP
         WHERE id = ?"
    )
    .bind(age_min)
    .bind(age_max)
    .bind(gender)
    .bind(low_max)
    .bind(standard_min)
    .bind(standard_max)
    .bind(high_min)
    .bind(excellent_min)
    .bind(id)
    .execute(&mut *tx)
    .await?;

    let rec = sqlx::query_as::<_, HealthMetricStandardRecord>(
        "SELECT * FROM health_metric_standards WHERE id = ?"
    )
    .bind(id)
    .fetch_one(&mut *tx)
    .await?;

    tx.commit().await?;
    Ok(rec)
}

pub async fn get_health_metric_reminders(
    pool: &SqlitePool,
) -> Result<Vec<HealthMetricReminderRecord>, sqlx::Error> {
    sqlx::query_as::<_, HealthMetricReminderRecord>(
        "SELECT * FROM health_metric_reminders ORDER BY reminder_type"
    )
    .fetch_all(pool)
    .await
}

pub async fn get_health_metric_reminder_by_type(
    pool: &SqlitePool,
    reminder_type: &str,
) -> Result<Option<HealthMetricReminderRecord>, sqlx::Error> {
    sqlx::query_as::<_, HealthMetricReminderRecord>(
        "SELECT * FROM health_metric_reminders WHERE reminder_type = ?"
    )
    .bind(reminder_type)
    .fetch_optional(pool)
    .await
}

pub async fn check_member_needs_reminder(
    pool: &SqlitePool,
    member_id: i64,
    reminder_type: &str,
) -> Result<bool, sqlx::Error> {
    let reminder = get_health_metric_reminder_by_type(pool, reminder_type).await?;
    
    if let Some(rem) = reminder {
        if rem.enabled == 0 {
            return Ok(false);
        }
        
        let latest = get_latest_health_metric_by_member(pool, member_id).await?;
        if latest.is_none() {
            return Ok(true); // No measurements yet, needs reminder
        }
        
        // Check if last measurement was more than days_interval ago
        if reminder_type == "monthly" {
            let last_measured = latest.unwrap().measured_at;
            let days_since = (Utc::now() - last_measured).num_days();
            Ok(days_since >= rem.days_interval)
        } else {
            Ok(false)
        }
    } else {
        Ok(false)
    }
}

pub async fn get_members_due_for_reminder(
    pool: &SqlitePool,
    reminder_type: &str,
) -> Result<Vec<i64>, sqlx::Error> {
    let reminder = get_health_metric_reminder_by_type(pool, reminder_type).await?;
    
    if let Some(rem) = reminder {
        if rem.enabled == 0 {
            return Ok(vec![]);
        }
        
        if reminder_type == "monthly" {
            // Get members with no measurements or measurements older than days_interval
            let cutoff_date = Utc::now() - chrono::Duration::days(rem.days_interval);
            
            sqlx::query_scalar::<_, i64>(
                "SELECT DISTINCT m.id FROM member m
                 LEFT JOIN health_metric_history h ON m.id = h.member_id 
                   AND h.measured_at = (
                     SELECT MAX(measured_at) FROM health_metric_history h2 
                     WHERE h2.member_id = m.id
                   )
                 WHERE m.status = 'active'
                   AND (h.id IS NULL OR h.measured_at < ?)"
            )
            .bind(cutoff_date)
            .fetch_all(pool)
            .await
        } else {
            Ok(vec![])
        }
    } else {
        Ok(vec![])
    }
}

