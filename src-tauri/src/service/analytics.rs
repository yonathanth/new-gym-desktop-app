use chrono::{DateTime, Duration, Utc};
use serde::{Deserialize, Serialize};

use crate::repository::{analytics as repo, RepositoryContext};

#[derive(Debug, Serialize)]
pub struct AnalyticsUserDto {
    pub id: i64,
    pub full_name: String,
    pub email: Option<String>,
    pub phone_number: String,
    pub first_registered_at: DateTime<Utc>,
    pub status: String,
    pub service_id: Option<i64>,
}

#[derive(Debug, Serialize)]
pub struct AnalyticsDataDto {
    pub period: String,
    pub start_date: DateTime<Utc>,
    pub end_date: DateTime<Utc>,
    pub total_new_members: i64,
    pub new_members: Vec<AnalyticsUserDto>,
    pub daily_breakdown: Vec<repo::DailyCountRecord>,
}

#[derive(Debug, Serialize)]
pub struct OverallStatsDto {
    pub total_members: i64,
    pub active_members: i64,
    pub pending_members: i64,
    pub frozen_members: i64,
    pub inactive_members: i64,
}

#[derive(Debug, Deserialize)]
pub struct AnalyticsParams {
    pub period: String, // day, week, month, 3months, 6months, year
}

#[derive(Debug, thiserror::Error, Serialize)]
pub enum AnalyticsError {
    #[error("validation_failed: {0}")]
    Validation(String),
    #[error("database_error")]
    Database,
}

impl From<sqlx::Error> for AnalyticsError {
    fn from(_: sqlx::Error) -> Self { AnalyticsError::Database }
}

fn range_for_period(period: &str) -> Result<(DateTime<Utc>, DateTime<Utc>), AnalyticsError> {
    let now = Utc::now();
    let start = match period {
        "day" => now - Duration::days(1),
        "week" => now - Duration::days(7),
        "month" => now - Duration::days(30),
        "3months" => now - Duration::days(90),
        "6months" => now - Duration::days(180),
        "year" => now - Duration::days(365),
        _ => return Err(AnalyticsError::Validation("invalid period".into())),
    };
    Ok((start, now))
}

pub async fn get_overall_stats(repo_ctx: &RepositoryContext) -> Result<OverallStatsDto, AnalyticsError> {
    let s = repo::overall_stats(&repo_ctx.pool).await?;
    Ok(OverallStatsDto {
        total_members: s.total_members,
        active_members: s.active_members,
        pending_members: s.pending_members,
        frozen_members: s.frozen_members,
        inactive_members: s.inactive_members,
    })
}

pub async fn get_analytics(
    repo_ctx: &RepositoryContext,
    params: AnalyticsParams,
) -> Result<AnalyticsDataDto, AnalyticsError> {
    let (start, end) = range_for_period(&params.period)?;
    let new_members = repo::list_new_members_in_range(&repo_ctx.pool, start, end, 50).await?;
    let daily = repo::daily_new_member_counts(&repo_ctx.pool, start, end).await?;

    Ok(AnalyticsDataDto {
        period: params.period,
        start_date: start,
        end_date: end,
        total_new_members: daily.iter().map(|d| d.count).sum(),
        new_members: new_members
            .into_iter()
            .map(|m| AnalyticsUserDto {
                id: m.id,
                full_name: m.full_name,
                email: m.email,
                phone_number: m.phone_number,
                first_registered_at: m.first_registered_at,
                status: m.status,
                service_id: m.service_id,
            })
            .collect(),
        daily_breakdown: daily,
    })
}

pub async fn get_overall_stats_for_period(repo_ctx: &RepositoryContext, period: String) -> Result<OverallStatsDto, AnalyticsError> {
    let (start, end) = range_for_period(&period)?;
    let s = repo::overall_stats_in_range(&repo_ctx.pool, start, end).await?;
    Ok(OverallStatsDto {
        total_members: s.total_members,
        active_members: s.active_members,
        pending_members: s.pending_members,
        frozen_members: s.frozen_members,
        inactive_members: s.inactive_members,
    })
}

// Distributions
#[derive(Debug, Serialize)]
pub struct StatusSliceDto { pub label: String, pub count: i64 }
#[derive(Debug, Serialize)]
pub struct ServiceSliceDto { pub label: String, pub count: i64 }

pub async fn get_member_distribution_by_status(repo_ctx: &RepositoryContext) -> Result<Vec<StatusSliceDto>, AnalyticsError> {
    let rows = repo::members_by_status(&repo_ctx.pool).await?;
    Ok(rows.into_iter().map(|r| StatusSliceDto { label: r.status, count: r.count }).collect())
}

pub async fn get_member_distribution_by_service(repo_ctx: &RepositoryContext) -> Result<Vec<ServiceSliceDto>, AnalyticsError> {
    let rows = repo::members_by_service(&repo_ctx.pool).await?;
    Ok(rows.into_iter().map(|r| ServiceSliceDto { label: r.service_name, count: r.count }).collect())
}

// Attendance chart
#[derive(Debug, Deserialize)]
pub struct AttendanceParams { pub period: String } // week | month | year
#[derive(Debug, Serialize)]
pub struct TimeCountDto { pub label: String, pub count: i64 }

pub async fn get_attendance_chart(repo_ctx: &RepositoryContext, params: AttendanceParams) -> Result<Vec<TimeCountDto>, AnalyticsError> {
    let rows = match params.period.as_str() {
        "week" => repo::attendance_counts_week(&repo_ctx.pool).await?,
        "month" => repo::attendance_counts_month(&repo_ctx.pool).await?,
        "year" => repo::attendance_counts_year(&repo_ctx.pool).await?,
        _ => return Err(AnalyticsError::Validation("invalid period".into())),
    };
    Ok(rows.into_iter().map(|r| TimeCountDto { label: r.label, count: r.count }).collect())
}

#[derive(Debug, Deserialize)]
pub struct HourlyAttendanceParams { pub period: String }

pub async fn get_hourly_attendance_chart(repo_ctx: &RepositoryContext, params: HourlyAttendanceParams) -> Result<Vec<TimeCountDto>, AnalyticsError> {
    let rows = repo::attendance_counts_by_hour(&repo_ctx.pool, &params.period).await?;
    Ok(rows.into_iter().map(|r| TimeCountDto { label: r.label, count: r.count }).collect())
}


