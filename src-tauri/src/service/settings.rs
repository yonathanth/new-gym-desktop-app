use serde::{Deserialize, Serialize};

use crate::repository::{settings as repo, RepositoryContext};

#[derive(Debug, Serialize)]
pub struct SystemSettingsDto {
    pub installation_code: String,
    pub gym_name: Option<String>,
    pub website_url: Option<String>,
    pub calendar_system: String,
    pub attendance_session_timeout_minutes: i64,
    pub trainer_add_on_default_amount: f64,
    pub registration_fee_default_amount: f64,
    /// Whether anyone may group members who are already registered.
    pub group_assign_enabled: bool,
    /// Whether "Relink all" is offered on the terminal audit page.
    pub relink_enabled: bool,
}

#[derive(Debug, Deserialize)]
pub struct UpdateCalendarInput {
    pub calendar_system: String, // "gc" | "et"
}

#[derive(Debug, Deserialize)]
pub struct UpdateGymNameInput {
    pub gym_name: String,
}

#[derive(Debug, Deserialize)]
pub struct UpdateAttendanceSessionTimeoutInput {
    pub attendance_session_timeout_minutes: i64,
}

#[derive(Debug, Deserialize)]
pub struct UpdateTrainerAddOnDefaultInput {
    pub trainer_add_on_default_amount: f64,
}

#[derive(Debug, Deserialize)]
pub struct UpdateRegistrationFeeDefaultInput {
    pub registration_fee_default_amount: f64,
}

#[derive(Debug, thiserror::Error, Serialize)]
pub enum SettingsError {
    #[error("validation_failed: {0}")]
    Validation(String),
    #[error("database_error")]
    Database,
}

impl From<sqlx::Error> for SettingsError {
    fn from(_: sqlx::Error) -> Self { SettingsError::Database }
}

fn settings_dto_from_record(rec: &repo::SystemSettingsRecord) -> SystemSettingsDto {
    SystemSettingsDto {
        installation_code: rec.installation_code.clone(),
        gym_name: rec.gym_name.clone(),
        website_url: rec.website_url.clone(),
        calendar_system: rec.calendar_system.clone(),
        attendance_session_timeout_minutes: rec.attendance_session_timeout_minutes,
        trainer_add_on_default_amount: rec.trainer_add_on_default_amount,
        registration_fee_default_amount: rec.registration_fee_default_amount,
        group_assign_enabled: rec.group_assign_enabled != 0,
        relink_enabled: rec.relink_enabled != 0,
    }
}

pub async fn get_settings(repo_ctx: &RepositoryContext) -> Result<SystemSettingsDto, SettingsError> {
    let rec = repo::get_or_init(&repo_ctx.pool).await?;
    Ok(settings_dto_from_record(&rec))
}

pub async fn update_calendar(
    repo_ctx: &RepositoryContext,
    input: UpdateCalendarInput,
) -> Result<SystemSettingsDto, SettingsError> {
    if input.calendar_system != "gc" && input.calendar_system != "et" {
        return Err(SettingsError::Validation("calendar_system must be 'gc' or 'et'".into()));
    }
    let rec = repo::update_calendar_system(&repo_ctx.pool, &input.calendar_system).await?;
    Ok(settings_dto_from_record(&rec))
}

pub async fn update_gym_name(
    repo_ctx: &RepositoryContext,
    input: UpdateGymNameInput,
) -> Result<SystemSettingsDto, SettingsError> {
    if input.gym_name.trim().is_empty() {
        return Err(SettingsError::Validation("gym_name cannot be empty".into()));
    }
    let rec = repo::update_gym_name(&repo_ctx.pool, &input.gym_name.trim()).await?;
    Ok(settings_dto_from_record(&rec))
}

pub async fn update_attendance_session_timeout(
    repo_ctx: &RepositoryContext,
    input: UpdateAttendanceSessionTimeoutInput,
) -> Result<SystemSettingsDto, SettingsError> {
    let m = input.attendance_session_timeout_minutes;
    if m < 1 || m > 10_080 {
        return Err(SettingsError::Validation(
            "attendance_session_timeout_minutes must be between 1 and 10080".into(),
        ));
    }
    let rec = repo::update_attendance_session_timeout_minutes(&repo_ctx.pool, m).await?;
    Ok(settings_dto_from_record(&rec))
}

pub async fn update_trainer_add_on_default(
    repo_ctx: &RepositoryContext,
    input: UpdateTrainerAddOnDefaultInput,
) -> Result<SystemSettingsDto, SettingsError> {
    let a = input.trainer_add_on_default_amount;
    if !a.is_finite() || a < 0.0 {
        return Err(SettingsError::Validation(
            "trainer_add_on_default_amount must be a finite number >= 0".into(),
        ));
    }
    if a > 1_000_000_000.0 {
        return Err(SettingsError::Validation(
            "trainer_add_on_default_amount is too large".into(),
        ));
    }
    let rec = repo::update_trainer_add_on_default_amount(&repo_ctx.pool, a).await?;
    Ok(settings_dto_from_record(&rec))
}

pub async fn update_registration_fee_default(
    repo_ctx: &RepositoryContext,
    input: UpdateRegistrationFeeDefaultInput,
) -> Result<SystemSettingsDto, SettingsError> {
    let a = input.registration_fee_default_amount;
    if !a.is_finite() || a < 0.0 {
        return Err(SettingsError::Validation(
            "registration_fee_default_amount must be a finite number >= 0".into(),
        ));
    }
    if a > 1_000_000_000.0 {
        return Err(SettingsError::Validation(
            "registration_fee_default_amount is too large".into(),
        ));
    }
    let rec = repo::update_registration_fee_default_amount(&repo_ctx.pool, a).await?;
    Ok(settings_dto_from_record(&rec))
}

#[derive(Debug, Deserialize)]
pub struct UpdateGroupAssignInput {
    pub group_assign_enabled: bool,
}

pub async fn update_group_assign_enabled(
    repo_ctx: &RepositoryContext,
    input: UpdateGroupAssignInput,
) -> Result<SystemSettingsDto, SettingsError> {
    let rec = repo::update_group_assign_enabled(&repo_ctx.pool, input.group_assign_enabled).await?;
    Ok(settings_dto_from_record(&rec))
}

#[derive(Debug, Deserialize)]
pub struct UpdateRelinkInput {
    pub relink_enabled: bool,
}

pub async fn update_relink_enabled(
    repo_ctx: &RepositoryContext,
    input: UpdateRelinkInput,
) -> Result<SystemSettingsDto, SettingsError> {
    let rec = repo::update_relink_enabled(&repo_ctx.pool, input.relink_enabled).await?;
    Ok(settings_dto_from_record(&rec))
}
