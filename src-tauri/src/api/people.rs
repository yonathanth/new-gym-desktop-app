//! Staff roles, trainers, and who is assigned to whom.
//!
//! Small lookups used across several screens: the role list the staff form offers,
//! the trainers the member and subscription forms offer, and a member's own trainer.
//! Plus the "is this catalog item in use" counts the delete confirmations show.

use super::error::ApiError;
use crate::service::audit;
use crate::service::ServiceContext;
use serde::Serialize;
use sqlx::Row;
use tauri::State;

fn db(e: sqlx::Error) -> ApiError {
    ApiError::Database(e.to_string())
}

#[derive(Debug, Serialize)]
pub struct StaffRoleDto {
    pub id: i64,
    pub name: String,
    pub is_trainer: bool,
    /// How many staff hold this role, so the manager knows what a rename touches.
    pub staff_count: i64,
}

/// The roles the staff form offers, in display order. The list is fixed (migration
/// 0074); only Trainer can be assigned to members.
#[tauri::command]
pub async fn api_staff_role_list(svc: State<'_, ServiceContext>) -> Result<Vec<StaffRoleDto>, ApiError> {
    let rows = sqlx::query(
        "SELECT r.id, r.name, r.is_trainer, \
                (SELECT COUNT(*) FROM staff s WHERE LOWER(TRIM(s.role)) = LOWER(r.name)) \
           FROM staff_role r ORDER BY r.sort_order, r.name COLLATE NOCASE",
    )
    .fetch_all(&svc.repo.pool)
    .await
    .map_err(db)?;
    Ok(rows
        .into_iter()
        .map(|r| StaffRoleDto {
            id: r.get(0),
            name: r.get(1),
            is_trainer: r.get::<i64, _>(2) != 0,
            staff_count: r.get(3),
        })
        .collect())
}

#[derive(Debug, Serialize)]
pub struct PersonRefDto {
    pub id: i64,
    pub full_name: String,
    pub role: Option<String>,
}

/// Active staff whose role is marked as a trainer role.
#[tauri::command]
pub async fn api_staff_trainers(svc: State<'_, ServiceContext>) -> Result<Vec<PersonRefDto>, ApiError> {
    let rows: Vec<(i64, String, Option<String>)> = sqlx::query_as(
        "SELECT s.id, s.full_name, s.role FROM staff s \
           JOIN staff_role r ON LOWER(TRIM(s.role)) = LOWER(r.name) \
          WHERE r.is_trainer = 1 AND COALESCE(s.status, 'active') = 'active' \
          ORDER BY s.full_name COLLATE NOCASE",
    )
    .fetch_all(&svc.repo.pool)
    .await
    .map_err(db)?;
    Ok(rows.into_iter().map(|(id, full_name, role)| PersonRefDto { id, full_name, role }).collect())
}

/// All active staff, for pickers that accept anyone (a drop-in's instructor).
#[tauri::command]
pub async fn api_staff_active_people(svc: State<'_, ServiceContext>) -> Result<Vec<PersonRefDto>, ApiError> {
    let rows: Vec<(i64, String, Option<String>)> = sqlx::query_as(
        "SELECT id, full_name, role FROM staff WHERE COALESCE(status, 'active') = 'active' \
          ORDER BY full_name COLLATE NOCASE",
    )
    .fetch_all(&svc.repo.pool)
    .await
    .map_err(db)?;
    Ok(rows.into_iter().map(|(id, full_name, role)| PersonRefDto { id, full_name, role }).collect())
}

/// A member's own trainer, if one is assigned.
#[tauri::command]
pub async fn api_member_trainer_get(
    svc: State<'_, ServiceContext>,
    member_id: i64,
) -> Result<Option<PersonRefDto>, ApiError> {
    let row: Option<(i64, String, Option<String>)> = sqlx::query_as(
        "SELECT s.id, s.full_name, s.role FROM member m JOIN staff s ON s.id = m.trainer_staff_id WHERE m.id = ?",
    )
    .bind(member_id)
    .fetch_optional(&svc.repo.pool)
    .await
    .map_err(db)?;
    Ok(row.map(|(id, full_name, role)| PersonRefDto { id, full_name, role }))
}

/// The last day of a running personal-training add-on that holds the member's trainer,
/// if there is one; the trainer cannot be changed until then.
#[tauri::command]
pub async fn api_member_trainer_lock(svc: State<'_, ServiceContext>, member_id: i64) -> Result<Option<String>, ApiError> {
    Ok(crate::service::payroll::active_pt_lock(&svc.repo.pool, member_id)
        .await
        .map_err(ApiError::from)?
        .map(|(_, _, end)| end.get(..10).unwrap_or(&end).to_string()))
}

#[tauri::command]
pub async fn api_member_trainer_set(
    svc: State<'_, ServiceContext>,
    member_id: i64,
    trainer_staff_id: Option<i64>,
) -> Result<(), ApiError> {
    // A trainer set by a running personal-training add-on stays until it ends.
    if let Some((_, locked_to, end)) = crate::service::payroll::active_pt_lock(&svc.repo.pool, member_id)
        .await
        .map_err(ApiError::from)?
    {
        if trainer_staff_id != Some(locked_to) {
            return Err(ApiError::Validation(format!(
                "The trainer comes with this member's personal training until {}. Cancel that add-on to change it.",
                end.get(..10).unwrap_or(&end)
            )));
        }
    }
    // Choosing a trainer by hand ends any link to an add-on, unless it is the same one.
    sqlx::query(
        "UPDATE member SET trainer_via_subscription_id = CASE WHEN trainer_staff_id IS ? THEN trainer_via_subscription_id END,
                trainer_staff_id = ? WHERE id = ?",
    )
        .bind(trainer_staff_id)
        .bind(trainer_staff_id)
        .bind(member_id)
        .execute(&svc.repo.pool)
        .await
        .map_err(db)?;
    let names: Option<(String, Option<String>)> = sqlx::query_as(
        "SELECT m.full_name, s.full_name FROM member m LEFT JOIN staff s ON s.id = m.trainer_staff_id WHERE m.id = ?",
    )
    .bind(member_id)
    .fetch_optional(&svc.repo.pool)
    .await
    .map_err(db)?;
    if let Some((member, trainer)) = names {
        audit::log(
            &svc,
            audit::AREA_MEMBER,
            "update",
            "member",
            member_id,
            match trainer {
                Some(t) => format!("Trainer for {} set to {}", member, t),
                None => format!("Trainer removed from {}", member),
            },
        )
        .await;
    }
    Ok(())
}

/// How much a catalog item is in use, for the delete confirmation: `total` records
/// that point at it, and how many of those are `active` now.
#[tauri::command]
pub async fn api_catalog_usage(
    svc: State<'_, ServiceContext>,
    kind: String,
    id: i64,
) -> Result<serde_json::Value, ApiError> {
    let (total, active): (i64, i64) = match kind.as_str() {
        "membership" => sqlx::query_as(
            "SELECT COUNT(*), COALESCE(SUM(status = 'active'), 0) FROM member WHERE service_id = ?",
        ),
        "addon" => sqlx::query_as(
            "SELECT COUNT(*), \
                    COALESCE(SUM(CASE WHEN status IN ('active', 'frozen') \
                                       AND (frozen = 1 OR julianday(end_date) > julianday('now')) THEN 1 ELSE 0 END), 0) \
               FROM member_additional_subscription WHERE additional_service_id = ?",
        ),
        "drop_in" => sqlx::query_as(
            "SELECT COUNT(*), 0 FROM service_usage WHERE usage_service_id = ?",
        ),
        other => return Err(ApiError::Validation(format!("Unknown catalog kind '{}'", other))),
    }
    .bind(id)
    .fetch_one(&svc.repo.pool)
    .await
    .map_err(db)?;
    Ok(serde_json::json!({ "total": total, "active": active }))
}
