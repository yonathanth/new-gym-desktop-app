use serde::{Serialize, Deserialize};
use chrono::Utc;
use tauri::AppHandle;

use crate::repository::{self as repo, settings as settings_repo, RepositoryContext};

#[derive(Debug, Serialize, Clone)]
pub struct AttendanceResultDto {
    pub member_id: i64,
    pub full_name: String,
    pub status: String,
    pub days_left: i64,
    pub checked_in_today: bool,
    pub was_recorded_now: bool,
    pub message: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub service_name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub service_color: Option<String>,
}

#[derive(Debug, thiserror::Error, Serialize)]
pub enum AttendanceError {
    #[error("validation_failed: {0}")]
    Validation(String),
    #[error("not_found")]
    NotFound,
    #[error("database_error")]
    Database,
}

impl From<sqlx::Error> for AttendanceError {
    fn from(e: sqlx::Error) -> Self {
        let error_msg = format!("{}", e);
        log::error!("[ATTENDANCE] Database error: {}", error_msg);
        match e {
            sqlx::Error::RowNotFound => AttendanceError::NotFound,
            _ => {
                if error_msg.contains("no such column") {
                    log::error!("[ATTENDANCE] Schema error - missing column: {}", error_msg);
                } else if error_msg.contains("no such table") {
                    log::error!("[ATTENDANCE] Schema error - missing table: {}", error_msg);
                } else if error_msg.contains("syntax error") {
                    log::error!("[ATTENDANCE] SQL syntax error: {}", error_msg);
                } else if error_msg.contains("database is locked") {
                    log::error!("[ATTENDANCE] Database locked: {}", error_msg);
                }
                AttendanceError::Database
            }
        }
    }
}

pub async fn check_in_by_member_id(repo_ctx: &RepositoryContext, app: Option<&AppHandle>, member_id: i64) -> Result<AttendanceResultDto, AttendanceError> {
    // Someone who paid ahead walks in on their new period, not on the one that ran out.
    let _ = crate::service::renewal::start_due_renewal(repo_ctx, member_id).await;
    let member = repo::member::get_member_by_id(&repo_ctx.pool, member_id).await?;

    // compute days left using same logic as repository/member.rs
    let now = Utc::now();
    let remaining_days = (member.subscription_end_date - now).num_days();
    let (max_usage_opt, service_name, service_color): (Option<i64>, Option<String>, Option<String>) =
        match member.service_id {
            Some(sid) => {
                let row: Option<(Option<i64>, String, Option<String>)> = sqlx::query_as(
                    "SELECT s.max_usage_count, s.name, s.color FROM service s WHERE s.id = ?",
                )
                .bind(sid)
                .fetch_optional(&repo_ctx.pool)
                .await?;
                match row {
                    Some((mu, name, color)) => (mu, Some(name), color),
                    None => (None, None, None),
                }
            }
            None => (None, None, None),
        };
    let usage_left = max_usage_opt.map(|m| m - member.subscription_used_count);
    let _days_left = match usage_left { Some(u) => std::cmp::min(remaining_days, u), None => remaining_days };

    // Record attendance for all members regardless of status, but handle messaging differently
    // (This allows us to track all visits for analytics/reporting)

    // For frozen members, check if they can be auto-unfrozen before proceeding
    let mut current_member = member.clone();
    if current_member.status == "frozen" {
        let _ = crate::service::status::check_single_member_status(repo_ctx, app, member.id).await;
        
        // Re-fetch to see if status changed
        current_member = repo::member::get_member_by_id(&repo_ctx.pool, member_id).await?;
    }

    let already_today = repo::attendance::has_attendance_today(&repo_ctx.pool, current_member.id).await?;

    let mut recorded_now = false;
    let mut attendance_id: Option<i64> = None;
    if !already_today {
        // Always insert attendance record for analytics/tracking, regardless of status
        let attendance = repo::attendance::insert_attendance(&repo_ctx.pool, current_member.id).await?;
        attendance_id = Some(attendance.id);
        recorded_now = true;

        // Only increment usage for active members with limited services
        if current_member.status == "active" {
            if let Some(max_usage) = max_usage_opt {
                if max_usage > 0 {
                    let _ = sqlx::query(
                        "UPDATE member SET subscription_used_count = subscription_used_count + 1, updated_at = CURRENT_TIMESTAMP WHERE id = ?"
                    )
                    .bind(current_member.id)
                    .execute(&repo_ctx.pool)
                    .await?;
                }
            }
        }

        // Check if member status should be updated after attendance/usage increment
        let _ = crate::service::status::check_single_member_status(repo_ctx, app, current_member.id).await;
    }

    // Re-fetch member to get potentially updated status and usage count
    let updated_member = repo::member::get_member_by_id(&repo_ctx.pool, member_id).await?;
    
    // Recalculate days_left with updated usage count
    let updated_usage_left = max_usage_opt.map(|m| m - updated_member.subscription_used_count);
    let updated_days_left = match updated_usage_left { 
        Some(u) => std::cmp::min(remaining_days, u), 
        None => remaining_days 
    };

    // Generate appropriate message based on status
    let message = if already_today {
        "Already checked-in today"
    } else {
        match updated_member.status.as_str() {
            "active" => "Checked in",
            "pending" => "Visit recorded (member pending)",
            "inactive" => "Visit recorded (member inactive)", 
            "frozen" => "Visit recorded (member frozen)",
            _ => "Visit recorded",
        }
    }.to_string();

    // Mark for sync
    if let Some(att_id) = attendance_id {
        let _ = crate::service::sync::mark_for_sync(&repo_ctx.pool, "attendance", att_id).await;
    }
    // Also mark member for sync since usage count may have changed
    let _ = crate::service::sync::mark_for_sync(&repo_ctx.pool, "member", updated_member.id).await;

    Ok(AttendanceResultDto {
        member_id: updated_member.id,
        full_name: updated_member.full_name,
        status: updated_member.status,
        days_left: updated_days_left,
        checked_in_today: already_today,
        was_recorded_now: recorded_now,
        message,
        service_name,
        service_color,
    })
}


#[derive(Debug, Serialize, Clone)]
pub struct AttendanceListItemDto {
    pub id: i64,
    pub full_name: String,
    pub phone_number: String,
    pub status: String,
    pub start_date: String,
    pub days_left: i64,
    pub checked_in_at: String,
    pub session_on_floor: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub service_name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub service_color: Option<String>,
}

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct AttendanceListParams {
    pub date: String, // yyyy-MM-dd in Gregorian
    pub search: Option<String>,
    pub sort_by: Option<String>, // name | id | due
    pub sort_order: Option<String>, // asc | desc
    pub limit: Option<i64>,
    pub offset: Option<i64>,
    pub start_hour: Option<i64>,
    pub end_hour: Option<i64>,
    /// all | on_floor | likely_left
    pub session_filter: Option<String>,
}

pub async fn list_attendance_by_date(
    repo_ctx: &RepositoryContext,
    params: AttendanceListParams,
) -> Result<Vec<AttendanceListItemDto>, AttendanceError> {
    let timeout_minutes = settings_repo::get_attendance_session_timeout_minutes(&repo_ctx.pool).await?;
    let session_f = params
        .session_filter
        .as_deref()
        .filter(|s| *s == "on_floor" || *s == "likely_left");

    let rows = repo::attendance::list_attendance_by_date(
        &repo_ctx.pool,
        &params.date,
        params.search.as_deref(),
        params.limit,
        params.offset,
        params.sort_by.as_deref(),
        params.sort_order.as_deref(),
        params.start_hour,
        params.end_hour,
        session_f,
        timeout_minutes,
    )
    .await?;

    let mut items: Vec<AttendanceListItemDto> = Vec::with_capacity(rows.len());
    for r in rows {
        // compute days_left similar to member list
        let now = Utc::now();
        let remaining_days = (r.subscription_end_date - now).num_days();
        let usage_left = r
            .service_max_usage
            .map(|m| m - r.subscription_used_count)
            .unwrap_or(remaining_days);
        let days_left = std::cmp::min(remaining_days, usage_left);

        let session_on_floor = r.minutes_since_check_in_local <= timeout_minutes;

        items.push(AttendanceListItemDto {
            id: r.member_id,
            full_name: r.full_name,
            phone_number: r.phone_number,
            status: r.status,
            start_date: r.subscription_start_date.format("%Y-%m-%d").to_string(),
            days_left,
            checked_in_at: r.attendance_date.to_rfc3339(),
            session_on_floor,
            service_name: r.service_name,
            service_color: r.service_color,
        });
    }

    // Optional sort by due in Rust
    if matches!(params.sort_by.as_deref(), Some("due")) {
        if matches!(params.sort_order.as_deref(), Some("desc")) {
            items.sort_by(|a, b| b.days_left.cmp(&a.days_left));
        } else {
            items.sort_by(|a, b| a.days_left.cmp(&b.days_left));
        }
    }

    Ok(items)
}

#[derive(Debug, Serialize, Clone)]
pub struct AttendanceCountDto { pub date: String, pub count: i64 }

pub async fn count_attendance_by_date(
    repo_ctx: &RepositoryContext,
    date: String,
    start_hour: Option<i64>,
    end_hour: Option<i64>,
    session_filter: Option<String>,
) -> Result<AttendanceCountDto, AttendanceError> {
    let timeout_minutes = settings_repo::get_attendance_session_timeout_minutes(&repo_ctx.pool).await?;
    let session_f = session_filter
        .as_deref()
        .filter(|s| *s == "on_floor" || *s == "likely_left");
    let c = repo::attendance::count_attendance_by_date(
        &repo_ctx.pool,
        &date,
        start_hour,
        end_hour,
        session_f,
        timeout_minutes,
    )
    .await?;
    Ok(AttendanceCountDto { date, count: c })
}

#[derive(Debug, Serialize, Clone)]
pub struct AttendanceServiceCountDto {
    pub service_id: Option<i64>,
    pub service_name: Option<String>,
    pub count: i64,
}

#[derive(Debug, Serialize, Clone)]
pub struct AttendanceStatsDto {
    pub total: i64,
    pub unique_members: i64,
    pub service_counts: Vec<AttendanceServiceCountDto>,
}

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct AttendanceStatsParams {
    pub date: String,
    pub start_hour: Option<i64>,
    pub end_hour: Option<i64>,
    /// all | on_floor | likely_left
    pub session_filter: Option<String>,
}

pub async fn stats_by_date(
    repo_ctx: &RepositoryContext,
    params: AttendanceStatsParams,
) -> Result<AttendanceStatsDto, AttendanceError> {
    let timeout_minutes = settings_repo::get_attendance_session_timeout_minutes(&repo_ctx.pool).await?;
    let session_f = params
        .session_filter
        .as_deref()
        .filter(|s| *s == "on_floor" || *s == "likely_left");
    let (total, unique_members, service_counts) = repo::attendance::stats_by_date(
        &repo_ctx.pool,
        &params.date,
        params.start_hour,
        params.end_hour,
        session_f,
        timeout_minutes,
    )
    .await?;

    Ok(AttendanceStatsDto {
        total,
        unique_members,
        service_counts: service_counts
            .into_iter()
            .map(|r| AttendanceServiceCountDto {
                service_id: r.service_id,
                service_name: r.service_name,
                count: r.count,
            })
            .collect(),
    })
}
