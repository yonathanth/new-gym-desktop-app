use chrono::{DateTime, Local, NaiveTime, Timelike, Utc};
use serde::{Deserialize, Serialize};

use crate::repository::{self as repo, RepositoryContext};

#[derive(Debug, Serialize, Clone)]
pub struct StaffDto {
    pub id: i64,
    pub full_name: String,
    pub phone_number: Option<String>,
    pub role: Option<String>,
    pub has_fingerprint: bool,
    pub expected_check_in_by: Option<String>,
    /// active | suspended | terminated
    pub status: String,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Serialize, Clone)]
pub struct StaffScanResultDto {
    pub staff_id: i64,
    pub full_name: String,
    pub scanned_at: DateTime<Utc>,
    pub message: String,
    /// True when the scan was after their expected start time.
    ///
    /// Lateness is a property of the visit, not a reason to refuse it. With a door
    /// terminal the person is already inside by the time this runs, so treating it
    /// as an error and discarding the record loses attendance for exactly the people
    /// whose attendance matters most.
    #[serde(default)]
    pub late: bool,
    #[serde(default)]
    pub expected_by: Option<String>,
}

#[derive(Debug, Serialize, Clone)]
pub struct StaffAttendanceRecordDto {
    pub id: i64,
    pub staff_id: i64,
    pub full_name: String,
    pub scanned_at: String,
}

#[derive(Debug, Serialize, Clone)]
pub struct StaffAttendanceDaysDto {
    pub days_with_attendance: i64,
    pub total_days_in_range: i64,
}

#[derive(Debug, thiserror::Error, Serialize)]
pub enum StaffError {
    #[error("validation_failed: {0}")]
    Validation(String),
    #[error("not_found")]
    NotFound,
    #[error("database_error")]
    Database,
    /// Staff scanned after their expected check-in time; attendance not recorded.
    #[error("late: expected check-in by {0}")]
    Late(String),
}

impl From<sqlx::Error> for StaffError {
    fn from(e: sqlx::Error) -> Self {
        let error_msg = format!("{}", e);
        log::error!("[STAFF] Database error: {}", error_msg);
        match e {
            sqlx::Error::RowNotFound => StaffError::NotFound,
            _ => StaffError::Database,
        }
    }
}

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct StaffListParams {
    pub search: Option<String>,
    pub limit: Option<i64>,
    pub offset: Option<i64>,
}

pub async fn list_staff(
    repo_ctx: &RepositoryContext,
    params: StaffListParams,
) -> Result<Vec<StaffDto>, StaffError> {
    let rows = repo::staff::list_staff(
        &repo_ctx.pool,
        params.search.as_deref(),
        params.limit,
        params.offset,
    )
    .await?;

    let items = rows
        .into_iter()
        .map(|r| StaffDto {
            id: r.id,
            full_name: r.full_name,
            phone_number: r.phone_number,
            role: r.role,
            has_fingerprint: r.fingerprint_template.is_some(),
            expected_check_in_by: r.expected_check_in_by,
            status: r.status,
            created_at: r.created_at,
            updated_at: r.updated_at,
        })
        .collect();
    Ok(items)
}

pub async fn count_staff(
    repo_ctx: &RepositoryContext,
    search: Option<String>,
) -> Result<i64, StaffError> {
    repo::staff::count_staff(&repo_ctx.pool, search.as_deref()).await.map_err(Into::into)
}

pub async fn get_staff_by_id(repo_ctx: &RepositoryContext, id: i64) -> Result<StaffDto, StaffError> {
    let r = repo::staff::get_staff_by_id(&repo_ctx.pool, id).await?;
    Ok(StaffDto {
        id: r.id,
        full_name: r.full_name,
        phone_number: r.phone_number,
        role: r.role,
        has_fingerprint: r.fingerprint_template.is_some(),
        expected_check_in_by: r.expected_check_in_by,
        status: r.status,
        created_at: r.created_at,
        updated_at: r.updated_at,
    })
}

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct CreateStaffInput {
    pub full_name: String,
    pub phone_number: Option<String>,
    pub role: Option<String>,
    pub fingerprint_template: Option<Vec<u8>>,
    pub expected_check_in_by: Option<String>,
}

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct UpdateStaffInput {
    pub full_name: Option<String>,
    pub phone_number: Option<String>,
    pub role: Option<String>,
    pub fingerprint_template: Option<Vec<u8>>,
    pub expected_check_in_by: Option<String>,
}

/// The only roles staff can hold. Only Trainer can be assigned to members.
pub const STAFF_ROLES: [&str; 12] = [
    "Manager",
    "Trainer",
    "Receptionist",
    "Cashier",
    "Cleaner",
    "Maintenance",
    "Security",
    "Nutritionist",
    "Physiotherapist",
    "Finance",
    "HR",
    "Other",
];

/// The listed role a name stands for, in its listed spelling.
fn listed_role(name: &str) -> Result<&'static str, StaffError> {
    STAFF_ROLES
        .iter()
        .find(|r| r.eq_ignore_ascii_case(name.trim()))
        .copied()
        .ok_or_else(|| StaffError::Validation(format!("Choose one of: {}", STAFF_ROLES.join(", "))))
}

pub async fn create_staff(
    repo_ctx: &RepositoryContext,
    input: CreateStaffInput,
) -> Result<StaffDto, StaffError> {
    let full_name = input.full_name.trim();
    if full_name.is_empty() {
        return Err(StaffError::Validation("full_name is required".into()));
    }
    let template_ref = input.fingerprint_template.as_deref();
    let role_ref = input.role.as_deref().map(|s| s.trim()).filter(|s| !s.is_empty());
    // Required for new staff. Existing records without one keep working, and editing
    // them does not force a choice until someone picks a role.
    let Some(role_ref) = role_ref else {
        return Err(StaffError::Validation("Choose a role or position".into()));
    };
    let role_ref = Some(listed_role(role_ref)?);
    let expected_ref = input.expected_check_in_by.as_deref().map(|s| s.trim()).filter(|s| !s.is_empty());
    let r = repo::staff::insert_staff(
        &repo_ctx.pool,
        full_name,
        input.phone_number.as_deref().map(|s| s.trim()).filter(|s| !s.is_empty()),
        role_ref,
        template_ref,
        expected_ref,
    )
    .await?;
    let _ = crate::service::sync::mark_for_sync(&repo_ctx.pool, "staff", r.id).await;
    // The USB reader recognises a new or replaced fingerprint now, not from the next
    // app start. An unchanged one simply goes back into the same slot.
    if let Some(template) = &r.fingerprint_template {
        crate::service::FingerprintManagerHandle::put_template("staff", r.id, template);
    }
    // Push the staff record to the door terminal. Without this a member of staff
    // exists in the app but not on the device, and cannot get through the door.
    crate::service::device_sync::queue_subject_sync_quiet(repo_ctx, "staff", r.id).await;
    Ok(StaffDto {
        id: r.id,
        full_name: r.full_name,
        phone_number: r.phone_number,
        role: r.role,
        has_fingerprint: r.fingerprint_template.is_some(),
        expected_check_in_by: r.expected_check_in_by,
        status: r.status,
        created_at: r.created_at,
        updated_at: r.updated_at,
    })
}

pub async fn update_staff(
    repo_ctx: &RepositoryContext,
    id: i64,
    input: UpdateStaffInput,
) -> Result<StaffDto, StaffError> {
    let existing = repo::staff::get_staff_by_id(&repo_ctx.pool, id).await?;
    let full_name = input
        .full_name
        .as_deref()
        .map(|s| s.trim())
        .filter(|s| !s.is_empty())
        .unwrap_or(&existing.full_name);
    let phone_number = input
        .phone_number
        .as_deref()
        .map(|s| s.trim())
        .filter(|s| !s.is_empty())
        .or(existing.phone_number.as_deref());
    // A newly chosen role must be a listed one; an untouched role is kept as it is.
    let role = match input.role.as_deref().map(|s| s.trim()).filter(|s| !s.is_empty()) {
        Some(chosen) => Some(listed_role(chosen)?),
        None => existing.role.as_deref(),
    };
    let template_ref = input
        .fingerprint_template
        .as_deref()
        .or(existing.fingerprint_template.as_deref());
    // If key present: use value (empty string clears). If key absent: keep existing.
    let expected_ref = input
        .expected_check_in_by
        .as_ref()
        .map(|s| s.trim())
        .filter(|s| !s.is_empty())
        .or_else(|| if input.expected_check_in_by.is_none() { existing.expected_check_in_by.as_deref() } else { None });

    let r = repo::staff::update_staff(
        &repo_ctx.pool,
        id,
        full_name,
        phone_number,
        role,
        template_ref,
        expected_ref,
    )
    .await?;
    let _ = crate::service::sync::mark_for_sync(&repo_ctx.pool, "staff", r.id).await;
    // The USB reader recognises a new or replaced fingerprint now, not from the next
    // app start. An unchanged one simply goes back into the same slot.
    if let Some(template) = &r.fingerprint_template {
        crate::service::FingerprintManagerHandle::put_template("staff", r.id, template);
    }
    // Push the staff record to the door terminal. Without this a member of staff
    // exists in the app but not on the device, and cannot get through the door.
    crate::service::device_sync::queue_subject_sync_quiet(repo_ctx, "staff", r.id).await;
    Ok(StaffDto {
        id: r.id,
        full_name: r.full_name,
        phone_number: r.phone_number,
        role: r.role,
        has_fingerprint: r.fingerprint_template.is_some(),
        expected_check_in_by: r.expected_check_in_by,
        status: r.status,
        created_at: r.created_at,
        updated_at: r.updated_at,
    })
}

/// Sets employment status and re-pushes their access state to the terminal.
///
/// Suspending or terminating revokes door access immediately while keeping the
/// person and their attendance history intact - deleting them was previously the
/// only way to stop someone getting in.
pub async fn set_staff_status(
    repo_ctx: &RepositoryContext,
    id: i64,
    status: &str,
) -> Result<StaffDto, StaffError> {
    let status = status.trim();
    if !matches!(status, "active" | "suspended" | "terminated") {
        return Err(StaffError::Validation(format!(
            "unsupported staff status {}",
            status
        )));
    }
    let r = repo::staff::set_staff_status(&repo_ctx.pool, id, status).await?;
    let _ = crate::service::sync::mark_for_sync(&repo_ctx.pool, "staff", r.id).await;
    crate::service::device_sync::queue_subject_sync_quiet(repo_ctx, "staff", r.id).await;
    Ok(StaffDto {
        id: r.id,
        full_name: r.full_name,
        phone_number: r.phone_number,
        role: r.role,
        has_fingerprint: r.fingerprint_template.is_some(),
        expected_check_in_by: r.expected_check_in_by,
        status: r.status,
        created_at: r.created_at,
        updated_at: r.updated_at,
    })
}

pub async fn delete_staff(repo_ctx: &RepositoryContext, id: i64) -> Result<(), StaffError> {
    crate::service::FingerprintManagerHandle::remove_template("staff", id);
    // Revoke on the terminal first. Deleting the row without this leaves their
    // enrolled face able to open the door, with no record left of whose it was.
    if let Err(e) = crate::service::device_sync::queue_subject_removal(repo_ctx, "staff", id).await
    {
        log::warn!("Could not queue device removal for staff {}: {}", id, e);
    }
    repo::staff::delete_staff(&repo_ctx.pool, id).await.map_err(Into::into)
}

// --- Staff attendance ---

pub async fn record_staff_scan(
    repo_ctx: &RepositoryContext,
    staff_id: i64,
) -> Result<StaffScanResultDto, StaffError> {
    let staff = repo::staff::get_staff_by_id(&repo_ctx.pool, staff_id).await?;

    // Work out lateness, but never let it stop the record being written.
    let mut late = false;
    let mut expected_by: Option<String> = None;
    if let Some(ref expected_str) = staff.expected_check_in_by {
        let expected_str = expected_str.trim();
        if !expected_str.is_empty() {
            let expected_time = NaiveTime::parse_from_str(expected_str, "%H:%M")
                .or_else(|_| NaiveTime::parse_from_str(expected_str, "%H:%M:%S"))
                .map_err(|_| StaffError::Validation(format!("invalid expected_check_in_by: {}", expected_str)))?;
            let now_local = Local::now().time();
            let now_naive = NaiveTime::from_hms_opt(now_local.hour(), now_local.minute(), now_local.second())
                .unwrap_or(expected_time);
            late = now_naive > expected_time;
            expected_by = Some(expected_str.to_string());
        }
    }

    let rec = repo::staff::insert_staff_attendance(&repo_ctx.pool, staff_id).await?;
    let _ = crate::service::sync::mark_for_sync(&repo_ctx.pool, "staff_attendance", rec.id).await;
    // Format in local time so UI and time-cap comparison are consistent
    let local = rec.scanned_at.with_timezone(&Local);
    let time_str = local.format("%H:%M").to_string();

    let message = match (late, expected_by.as_deref()) {
        (true, Some(expected)) => format!(
            "Checked in at {} — late, expected by {}",
            time_str, expected
        ),
        _ => format!("Staff checked in at {}", time_str),
    };

    Ok(StaffScanResultDto {
        staff_id,
        full_name: staff.full_name,
        scanned_at: rec.scanned_at,
        message,
        late,
        expected_by,
    })
}

pub async fn list_staff_attendance_by_staff_and_range(
    repo_ctx: &RepositoryContext,
    staff_id: i64,
    from_date: String,
    to_date: String,
) -> Result<Vec<StaffAttendanceRecordDto>, StaffError> {
    let rows = repo::staff::list_staff_attendance_by_staff_and_range(
        &repo_ctx.pool,
        staff_id,
        &from_date,
        &to_date,
    )
    .await?;
    let staff = repo::staff::get_staff_by_id(&repo_ctx.pool, staff_id).await?;
    let items = rows
        .into_iter()
        .map(|r| StaffAttendanceRecordDto {
            id: r.id,
            staff_id: r.staff_id,
            full_name: staff.full_name.clone(),
            scanned_at: r.scanned_at.to_rfc3339(),
        })
        .collect();
    Ok(items)
}

pub async fn list_staff_attendance_by_date(
    repo_ctx: &RepositoryContext,
    date: String,
) -> Result<Vec<StaffAttendanceRecordDto>, StaffError> {
    let rows = repo::staff::list_staff_attendance_by_date(&repo_ctx.pool, &date).await?;
    let items = rows
        .into_iter()
        .map(|r| StaffAttendanceRecordDto {
            id: r.id,
            staff_id: r.staff_id,
            full_name: r.full_name,
            scanned_at: r.scanned_at.to_rfc3339(),
        })
        .collect();
    Ok(items)
}

pub async fn staff_attendance_days_in_range(
    repo_ctx: &RepositoryContext,
    staff_id: i64,
    from_date: String,
    to_date: String,
) -> Result<StaffAttendanceDaysDto, StaffError> {
    let days_with = repo::staff::count_days_with_attendance_in_range(
        &repo_ctx.pool,
        staff_id,
        &from_date,
        &to_date,
    )
    .await?;
    let total = chrono::NaiveDate::parse_from_str(&from_date, "%Y-%m-%d")
        .and_then(|from_| chrono::NaiveDate::parse_from_str(&to_date, "%Y-%m-%d").map(|to_| (from_, to_)))
        .map(|(from_, to_)| (to_ - from_).num_days() + 1)
        .unwrap_or(0);
    Ok(StaffAttendanceDaysDto {
        days_with_attendance: days_with,
        total_days_in_range: total,
    })
}

#[cfg(test)]
mod role_list_tests {
    use super::*;

    #[test]
    fn only_listed_roles_are_accepted_in_their_listed_spelling() {
        assert_eq!(listed_role(" trainer ").unwrap(), "Trainer");
        assert_eq!(listed_role("PHYSIOTHERAPIST").unwrap(), "Physiotherapist");
        assert!(listed_role("Yoga guru").is_err());
        assert_eq!(listed_role("hr").unwrap(), "HR");
        assert_eq!(listed_role("finance").unwrap(), "Finance");
        assert_eq!(STAFF_ROLES.len(), 12);
    }
}
