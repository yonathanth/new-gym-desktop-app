use serde::{Deserialize, Serialize};
use chrono::{DateTime, Utc, Datelike};
use crate::repository::{health_metrics as repo, member as member_repo, RepositoryContext};

#[derive(Debug, Serialize)]
pub struct HealthMetricHistoryDto {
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

#[derive(Debug, Serialize)]
pub struct HealthMetricWithStatusDto {
    pub metric: HealthMetricHistoryDto,
    pub statuses: std::collections::HashMap<String, String>, // metric_name -> status
}

#[derive(Debug, Serialize)]
pub struct HealthMetricStandardDto {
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

#[derive(Debug, Deserialize)]
pub struct CreateHealthMetricInput {
    pub member_id: i64,
    pub measured_at: Option<DateTime<Utc>>,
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
}

#[derive(Debug, Deserialize)]
pub struct UpdateHealthMetricStandardInput {
    pub age_min: Option<i64>,
    pub age_max: Option<i64>,
    pub gender: Option<String>,
    pub low_max: Option<f64>,
    pub standard_min: Option<f64>,
    pub standard_max: Option<f64>,
    pub high_min: Option<f64>,
    pub excellent_min: Option<f64>,
}

#[derive(Debug, thiserror::Error, Serialize)]
pub enum HealthMetricError {
    #[error("validation_failed: {0}")]
    Validation(String),
    #[error("not_found")]
    NotFound,
    #[error("database_error")]
    Database,
}

impl From<sqlx::Error> for HealthMetricError {
    fn from(e: sqlx::Error) -> Self {
        match e {
            sqlx::Error::RowNotFound => HealthMetricError::NotFound,
            _ => HealthMetricError::Database,
        }
    }
}

fn calculate_metric_status(
    value: Option<f64>,
    standards: &[repo::HealthMetricStandardRecord],
) -> String {
    if value.is_none() || standards.is_empty() {
        return "N/A".to_string();
    }
    
    let val = value.unwrap();
    
    // Find the most specific standard (first one in the sorted list)
    if let Some(standard) = standards.first() {
        // Check ranges in order: excellent, high, standard, low
        if let Some(excellent_min) = standard.excellent_min {
            if val >= excellent_min {
                return "EXCELLENT".to_string();
            }
        }
        
        if let Some(high_min) = standard.high_min {
            if val >= high_min {
                return "HIGH".to_string();
            }
        }
        
        if let Some(standard_min) = standard.standard_min {
            if let Some(standard_max) = standard.standard_max {
                if val >= standard_min && val <= standard_max {
                    return "STANDARD".to_string();
                }
            } else if val >= standard_min {
                return "STANDARD".to_string();
            }
        }
        
        if let Some(low_max) = standard.low_max {
            if val <= low_max {
                return "LOW".to_string();
            }
        }
    }
    
    "N/A".to_string()
}

fn calculate_int_metric_status(
    value: Option<i64>,
    standards: &[repo::HealthMetricStandardRecord],
) -> String {
    value.map(|v| v as f64)
        .map(|f| calculate_metric_status(Some(f), standards))
        .unwrap_or_else(|| "N/A".to_string())
}

async fn calculate_all_statuses(
    repo_ctx: &RepositoryContext,
    metric: &repo::HealthMetricHistoryRecord,
    member_age: Option<i64>,
    member_gender: Option<&str>,
) -> Result<std::collections::HashMap<String, String>, HealthMetricError> {
    let mut statuses = std::collections::HashMap::new();
    
    let metrics_to_check = vec![
        ("bmi", metric.bmi),
        ("body_fat_percent", metric.body_fat_percent),
        ("muscle_mass", metric.muscle_mass),
        ("lean_body_mass", metric.lean_body_mass),
        ("bone_mass", metric.bone_mass),
        ("skeletal_muscle_mass", metric.skeletal_muscle_mass),
        ("subcutaneous_fat_percent", metric.subcutaneous_fat_percent),
        ("protein_percent", metric.protein_percent),
    ];
    
    for (metric_name, value) in metrics_to_check {
        let standards = repo::get_health_metric_standards(
            &repo_ctx.pool,
            metric_name,
            member_age,
            member_gender,
        )
        .await?;
        
        let status = calculate_metric_status(value, &standards);
        statuses.insert(metric_name.to_string(), status);
    }
    
    // Check int metrics
    let int_metrics = vec![
        ("visceral_fat", metric.visceral_fat),
        ("heart_rate", metric.heart_rate),
    ];
    
    for (metric_name, value) in int_metrics {
        let standards = repo::get_health_metric_standards(
            &repo_ctx.pool,
            metric_name,
            member_age,
            member_gender,
        )
        .await?;
        
        let status = calculate_int_metric_status(value, &standards);
        statuses.insert(metric_name.to_string(), status);
    }
    
    Ok(statuses)
}

pub async fn create_health_metric(
    repo_ctx: &RepositoryContext,
    input: CreateHealthMetricInput,
) -> Result<HealthMetricHistoryDto, HealthMetricError> {
    // Require at least one measurement (weight, bmi, body_fat_percent, or muscle_mass)
    let has_measurement = input.weight.is_some()
        || input.bmi.is_some()
        || input.body_fat_percent.is_some()
        || input.muscle_mass.is_some();
    if !has_measurement {
        return Err(HealthMetricError::Validation(
            "Please enter at least one measurement (weight, BMI, body fat %, or muscle mass).".into(),
        ));
    }

    // Validate member exists
    let _member = member_repo::get_member_by_id(&repo_ctx.pool, input.member_id)
        .await
        .map_err(|_| HealthMetricError::NotFound)?;
    
    let measured_at = input.measured_at.unwrap_or_else(Utc::now);
    
    let rec = repo::insert_health_metric_history(
        &repo_ctx.pool,
        input.member_id,
        measured_at,
        input.weight,
        input.bmi,
        input.body_fat_percent,
        input.heart_rate,
        input.muscle_mass,
        input.lean_body_mass,
        input.bone_mass,
        input.skeletal_muscle_mass,
        input.visceral_fat,
        input.subcutaneous_fat_percent,
        input.protein_percent,
        input.bmr,
        input.body_age,
        input.body_type.as_deref(),
    )
    .await?;
    
    // Mark for sync
    let _ = crate::service::sync::mark_for_sync(&repo_ctx.pool, "health_metric_history", rec.id).await;
    
    Ok(HealthMetricHistoryDto {
        id: rec.id,
        member_id: rec.member_id,
        measured_at: rec.measured_at,
        weight: rec.weight,
        bmi: rec.bmi,
        body_fat_percent: rec.body_fat_percent,
        heart_rate: rec.heart_rate,
        muscle_mass: rec.muscle_mass,
        lean_body_mass: rec.lean_body_mass,
        bone_mass: rec.bone_mass,
        skeletal_muscle_mass: rec.skeletal_muscle_mass,
        visceral_fat: rec.visceral_fat,
        subcutaneous_fat_percent: rec.subcutaneous_fat_percent,
        protein_percent: rec.protein_percent,
        bmr: rec.bmr,
        body_age: rec.body_age,
        body_type: rec.body_type,
        created_at: rec.created_at,
    })
}

pub async fn get_member_health_metric_history(
    repo_ctx: &RepositoryContext,
    member_id: i64,
    limit: Option<i64>,
    offset: Option<i64>,
) -> Result<Vec<HealthMetricHistoryDto>, HealthMetricError> {
    let records = repo::get_health_metric_history_by_member(
        &repo_ctx.pool,
        member_id,
        limit,
        offset,
    )
    .await?;
    
    Ok(records.into_iter().map(|rec| HealthMetricHistoryDto {
        id: rec.id,
        member_id: rec.member_id,
        measured_at: rec.measured_at,
        weight: rec.weight,
        bmi: rec.bmi,
        body_fat_percent: rec.body_fat_percent,
        heart_rate: rec.heart_rate,
        muscle_mass: rec.muscle_mass,
        lean_body_mass: rec.lean_body_mass,
        bone_mass: rec.bone_mass,
        skeletal_muscle_mass: rec.skeletal_muscle_mass,
        visceral_fat: rec.visceral_fat,
        subcutaneous_fat_percent: rec.subcutaneous_fat_percent,
        protein_percent: rec.protein_percent,
        bmr: rec.bmr,
        body_age: rec.body_age,
        body_type: rec.body_type,
        created_at: rec.created_at,
    }).collect())
}

pub async fn get_member_latest_health_metrics(
    repo_ctx: &RepositoryContext,
    member_id: i64,
) -> Result<Option<HealthMetricWithStatusDto>, HealthMetricError> {
    let _member = member_repo::get_member_by_id(&repo_ctx.pool, member_id)
        .await
        .map_err(|_| HealthMetricError::NotFound)?;
    
    // Try to get date_of_birth and gender from member record if available
    // These fields may not exist in all versions of the member table
    let date_of_birth: Option<DateTime<Utc>> = sqlx::query_scalar(
        "SELECT date_of_birth FROM member WHERE id = ?"
    )
    .bind(member_id)
    .fetch_optional(&repo_ctx.pool)
    .await
    .unwrap_or(None);
    
    let gender: Option<String> = sqlx::query_scalar(
        "SELECT gender FROM member WHERE id = ?"
    )
    .bind(member_id)
    .fetch_optional(&repo_ctx.pool)
    .await
    .unwrap_or(None);
    
    // Calculate member age from date_of_birth if available
    let member_age = date_of_birth.and_then(|dob| {
        let now = Utc::now();
        let age = now.year() - dob.year();
        let month_diff = now.month() as i32 - dob.month() as i32;
        let day_diff = now.day() as i32 - dob.day() as i32;
        
        if month_diff < 0 || (month_diff == 0 && day_diff < 0) {
            Some((age - 1) as i64)
        } else {
            Some(age as i64)
        }
    });
    
    // Convert "Male"/"Female" to "M"/"F" for standards lookup
    let member_gender: Option<&str> = gender.as_ref().map(|g| {
        match g.as_str() {
            "Male" => "M",
            "Female" => "F",
            _ => g.as_str(),
        }
    });
    
    let metric = repo::get_latest_health_metric_by_member(&repo_ctx.pool, member_id)
        .await?;
    
    if let Some(metric_rec) = metric {
        let statuses = calculate_all_statuses(repo_ctx, &metric_rec, member_age, member_gender).await?;
        
        Ok(Some(HealthMetricWithStatusDto {
            metric: HealthMetricHistoryDto {
                id: metric_rec.id,
                member_id: metric_rec.member_id,
                measured_at: metric_rec.measured_at,
                weight: metric_rec.weight,
                bmi: metric_rec.bmi,
                body_fat_percent: metric_rec.body_fat_percent,
                heart_rate: metric_rec.heart_rate,
                muscle_mass: metric_rec.muscle_mass,
                lean_body_mass: metric_rec.lean_body_mass,
                bone_mass: metric_rec.bone_mass,
                skeletal_muscle_mass: metric_rec.skeletal_muscle_mass,
                visceral_fat: metric_rec.visceral_fat,
                subcutaneous_fat_percent: metric_rec.subcutaneous_fat_percent,
                protein_percent: metric_rec.protein_percent,
                bmr: metric_rec.bmr,
                body_age: metric_rec.body_age,
                body_type: metric_rec.body_type,
                created_at: metric_rec.created_at,
            },
            statuses,
        }))
    } else {
        Ok(None)
    }
}

pub async fn get_health_metric_standards_list(
    repo_ctx: &RepositoryContext,
) -> Result<Vec<HealthMetricStandardDto>, HealthMetricError> {
    let records = repo::get_all_health_metric_standards(&repo_ctx.pool).await?;
    
    Ok(records.into_iter().map(|rec| HealthMetricStandardDto {
        id: rec.id,
        metric_name: rec.metric_name,
        age_min: rec.age_min,
        age_max: rec.age_max,
        gender: rec.gender,
        low_max: rec.low_max,
        standard_min: rec.standard_min,
        standard_max: rec.standard_max,
        high_min: rec.high_min,
        excellent_min: rec.excellent_min,
        created_at: rec.created_at,
        updated_at: rec.updated_at,
    }).collect())
}

pub async fn create_health_metric_standard(
    repo_ctx: &RepositoryContext,
    metric_name: String,
    input: UpdateHealthMetricStandardInput,
) -> Result<HealthMetricStandardDto, HealthMetricError> {
    let rec = repo::insert_health_metric_standard(
        &repo_ctx.pool,
        &metric_name,
        input.age_min,
        input.age_max,
        input.gender.as_deref(),
        input.low_max,
        input.standard_min,
        input.standard_max,
        input.high_min,
        input.excellent_min,
    )
    .await?;
    
    Ok(HealthMetricStandardDto {
        id: rec.id,
        metric_name: rec.metric_name,
        age_min: rec.age_min,
        age_max: rec.age_max,
        gender: rec.gender,
        low_max: rec.low_max,
        standard_min: rec.standard_min,
        standard_max: rec.standard_max,
        high_min: rec.high_min,
        excellent_min: rec.excellent_min,
        created_at: rec.created_at,
        updated_at: rec.updated_at,
    })
}

pub async fn update_health_metric_standard(
    repo_ctx: &RepositoryContext,
    id: i64,
    input: UpdateHealthMetricStandardInput,
) -> Result<HealthMetricStandardDto, HealthMetricError> {
    let rec = repo::update_health_metric_standard(
        &repo_ctx.pool,
        id,
        input.age_min,
        input.age_max,
        input.gender.as_deref(),
        input.low_max,
        input.standard_min,
        input.standard_max,
        input.high_min,
        input.excellent_min,
    )
    .await?;
    
    Ok(HealthMetricStandardDto {
        id: rec.id,
        metric_name: rec.metric_name,
        age_min: rec.age_min,
        age_max: rec.age_max,
        gender: rec.gender,
        low_max: rec.low_max,
        standard_min: rec.standard_min,
        standard_max: rec.standard_max,
        high_min: rec.high_min,
        excellent_min: rec.excellent_min,
        created_at: rec.created_at,
        updated_at: rec.updated_at,
    })
}

pub async fn should_show_reminder(
    repo_ctx: &RepositoryContext,
    member_id: i64,
    reminder_type: &str,
) -> Result<bool, HealthMetricError> {
    let needs = repo::check_member_needs_reminder(
        &repo_ctx.pool,
        member_id,
        reminder_type,
    )
    .await?;
    
    Ok(needs)
}

pub async fn get_members_due_for_reminder(
    repo_ctx: &RepositoryContext,
    reminder_type: &str,
) -> Result<Vec<i64>, HealthMetricError> {
    let member_ids = repo::get_members_due_for_reminder(
        &repo_ctx.pool,
        reminder_type,
    )
    .await?;
    
    Ok(member_ids)
}

