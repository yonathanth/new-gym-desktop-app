use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use crate::repository::{self, RepositoryContext};

// ---------------------------------------------------------------------------
// DTOs
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScheduleDto {
    pub id: i64,
    pub name: String,
    pub description: Option<String>,
    pub is_main: bool,
    pub is_active: bool,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CreateScheduleInput {
    pub name: String,
    pub description: Option<String>,
    pub is_main: Option<bool>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UpdateScheduleInput {
    pub name: String,
    pub description: Option<String>,
    pub is_main: bool,
    pub is_active: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DuplicateScheduleInput {
    pub new_name: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScheduleItemDto {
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
    pub staff_name: Option<String>,
    pub staff_role: Option<String>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CreateScheduleItemInput {
    pub schedule_id: i64,
    pub day_of_week: i64,
    pub title: String,
    pub start_time: String,
    pub end_time: String,
    pub time_period: Option<String>,
    pub staff_id: Option<i64>,
    pub custom_trainer_name: Option<String>,
    pub room: Option<String>,
    pub color: Option<String>,
    pub capacity: Option<i64>,
    pub notes: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UpdateScheduleItemInput {
    pub day_of_week: i64,
    pub title: String,
    pub start_time: String,
    pub end_time: String,
    pub time_period: Option<String>,
    pub staff_id: Option<i64>,
    pub custom_trainer_name: Option<String>,
    pub room: Option<String>,
    pub color: Option<String>,
    pub capacity: Option<i64>,
    pub notes: Option<String>,
}

// ---------------------------------------------------------------------------
// Errors
// ---------------------------------------------------------------------------

#[derive(Debug, thiserror::Error)]
pub enum ScheduleError {
    #[error("Schedule name cannot be empty")]
    InvalidName,

    #[error("Class title cannot be empty")]
    InvalidTitle,

    #[error("Invalid day of week: {0} (must be 1 for Mon through 7 for Sun)")]
    InvalidDayOfWeek(i64),

    #[error("Start time must be before end time")]
    InvalidTimeRange,

    #[error("Schedule #{0} not found")]
    NotFound(i64),

    #[error("Schedule item #{0} not found")]
    ItemNotFound(i64),

    #[error("Database error: {0}")]
    Database(#[from] sqlx::Error),
}

// ---------------------------------------------------------------------------
// Helpers
// ---------------------------------------------------------------------------

fn determine_time_period(start_time: &str, override_period: Option<&str>) -> String {
    if let Some(op) = override_period {
        let op_trimmed = op.trim().to_lowercase();
        if op_trimmed == "morning" || op_trimmed == "afternoon" {
            return op_trimmed;
        }
    }

    // Default determination based on start_time hour
    let parts: Vec<&str> = start_time.split(':').collect();
    if let Some(hour_str) = parts.first() {
        if let Ok(hour) = hour_str.parse::<u32>() {
            if hour >= 12 {
                return "afternoon".to_string();
            }
        }
    }

    "morning".to_string()
}

// ---------------------------------------------------------------------------
// Schedule Service Functions
// ---------------------------------------------------------------------------

pub async fn list_schedules(
    repo_ctx: &RepositoryContext,
) -> Result<Vec<ScheduleDto>, ScheduleError> {
    let records = repository::schedule::list_schedules(&repo_ctx.pool).await?;
    let dtos = records
        .into_iter()
        .map(|r| ScheduleDto {
            id: r.id,
            name: r.name,
            description: r.description,
            is_main: r.is_main == 1,
            is_active: r.is_active == 1,
            created_at: r.created_at,
            updated_at: r.updated_at,
        })
        .collect();

    Ok(dtos)
}

pub async fn get_schedule_by_id(
    repo_ctx: &RepositoryContext,
    id: i64,
) -> Result<ScheduleDto, ScheduleError> {
    let rec = repository::schedule::get_schedule_by_id(&repo_ctx.pool, id)
        .await?
        .ok_or(ScheduleError::NotFound(id))?;

    Ok(ScheduleDto {
        id: rec.id,
        name: rec.name,
        description: rec.description,
        is_main: rec.is_main == 1,
        is_active: rec.is_active == 1,
        created_at: rec.created_at,
        updated_at: rec.updated_at,
    })
}

pub async fn get_main_schedule(
    repo_ctx: &RepositoryContext,
) -> Result<Option<ScheduleDto>, ScheduleError> {
    let rec_opt = repository::schedule::get_main_schedule(&repo_ctx.pool).await?;
    Ok(rec_opt.map(|rec| ScheduleDto {
        id: rec.id,
        name: rec.name,
        description: rec.description,
        is_main: rec.is_main == 1,
        is_active: rec.is_active == 1,
        created_at: rec.created_at,
        updated_at: rec.updated_at,
    }))
}

pub async fn create_schedule(
    repo_ctx: &RepositoryContext,
    input: CreateScheduleInput,
) -> Result<ScheduleDto, ScheduleError> {
    let name = input.name.trim();
    if name.is_empty() {
        return Err(ScheduleError::InvalidName);
    }

    let is_main = input.is_main.unwrap_or(false);

    let id = repository::schedule::create_schedule(
        &repo_ctx.pool,
        name,
        input.description.as_deref().map(|s| s.trim()),
        is_main,
        true,
    )
    .await?;

    get_schedule_by_id(repo_ctx, id).await
}

pub async fn update_schedule(
    repo_ctx: &RepositoryContext,
    id: i64,
    input: UpdateScheduleInput,
) -> Result<ScheduleDto, ScheduleError> {
    let name = input.name.trim();
    if name.is_empty() {
        return Err(ScheduleError::InvalidName);
    }

    repository::schedule::update_schedule(
        &repo_ctx.pool,
        id,
        name,
        input.description.as_deref().map(|s| s.trim()),
        input.is_main,
        input.is_active,
    )
    .await?;

    get_schedule_by_id(repo_ctx, id).await
}

pub async fn set_main_schedule(
    repo_ctx: &RepositoryContext,
    id: i64,
) -> Result<(), ScheduleError> {
    // Verify existence
    let _ = get_schedule_by_id(repo_ctx, id).await?;
    repository::schedule::set_main_schedule(&repo_ctx.pool, id).await?;
    Ok(())
}

pub async fn delete_schedule(
    repo_ctx: &RepositoryContext,
    id: i64,
) -> Result<(), ScheduleError> {
    repository::schedule::delete_schedule(&repo_ctx.pool, id).await?;
    Ok(())
}

pub async fn duplicate_schedule(
    repo_ctx: &RepositoryContext,
    source_id: i64,
    input: DuplicateScheduleInput,
) -> Result<ScheduleDto, ScheduleError> {
    let name = input.new_name.trim();
    if name.is_empty() {
        return Err(ScheduleError::InvalidName);
    }

    // Verify source exists
    let _ = get_schedule_by_id(repo_ctx, source_id).await?;

    let new_id = repository::schedule::duplicate_schedule(&repo_ctx.pool, source_id, name).await?;
    get_schedule_by_id(repo_ctx, new_id).await
}

// ---------------------------------------------------------------------------
// Schedule Item Service Functions
// ---------------------------------------------------------------------------

pub async fn list_schedule_items(
    repo_ctx: &RepositoryContext,
    schedule_id: i64,
    day_of_week: Option<i64>,
    time_period: Option<String>,
) -> Result<Vec<ScheduleItemDto>, ScheduleError> {
    let records = repository::schedule::list_schedule_items(
        &repo_ctx.pool,
        schedule_id,
        day_of_week,
        time_period.as_deref(),
    )
    .await?;

    let dtos = records
        .into_iter()
        .map(|r| ScheduleItemDto {
            id: r.id,
            schedule_id: r.schedule_id,
            day_of_week: r.day_of_week,
            title: r.title,
            start_time: r.start_time,
            end_time: r.end_time,
            time_period: r.time_period,
            staff_id: r.staff_id,
            custom_trainer_name: r.custom_trainer_name,
            room: r.room,
            color: r.color,
            capacity: r.capacity,
            notes: r.notes,
            staff_name: r.staff_name,
            staff_role: r.staff_role,
            created_at: r.created_at,
            updated_at: r.updated_at,
        })
        .collect();

    Ok(dtos)
}

pub async fn create_schedule_item(
    repo_ctx: &RepositoryContext,
    input: CreateScheduleItemInput,
) -> Result<ScheduleItemDto, ScheduleError> {
    let title = input.title.trim();
    if title.is_empty() {
        return Err(ScheduleError::InvalidTitle);
    }

    if input.day_of_week < 1 || input.day_of_week > 7 {
        return Err(ScheduleError::InvalidDayOfWeek(input.day_of_week));
    }

    let start_time = input.start_time.trim();
    let end_time = input.end_time.trim();
    if start_time.is_empty() || end_time.is_empty() {
        return Err(ScheduleError::InvalidTimeRange);
    }

    let period = determine_time_period(start_time, input.time_period.as_deref());

    let id = repository::schedule::create_schedule_item(
        &repo_ctx.pool,
        input.schedule_id,
        input.day_of_week,
        title,
        start_time,
        end_time,
        &period,
        input.staff_id,
        input.custom_trainer_name.as_deref().map(|s| s.trim()),
        input.room.as_deref().map(|s| s.trim()),
        input.color.as_deref().map(|s| s.trim()),
        input.capacity,
        input.notes.as_deref().map(|s| s.trim()),
    )
    .await?;

    let rec = repository::schedule::get_schedule_item_by_id(&repo_ctx.pool, id)
        .await?
        .ok_or(ScheduleError::ItemNotFound(id))?;

    Ok(ScheduleItemDto {
        id: rec.id,
        schedule_id: rec.schedule_id,
        day_of_week: rec.day_of_week,
        title: rec.title,
        start_time: rec.start_time,
        end_time: rec.end_time,
        time_period: rec.time_period,
        staff_id: rec.staff_id,
        custom_trainer_name: rec.custom_trainer_name,
        room: rec.room,
        color: rec.color,
        capacity: rec.capacity,
        notes: rec.notes,
        staff_name: rec.staff_name,
        staff_role: rec.staff_role,
        created_at: rec.created_at,
        updated_at: rec.updated_at,
    })
}

pub async fn update_schedule_item(
    repo_ctx: &RepositoryContext,
    id: i64,
    input: UpdateScheduleItemInput,
) -> Result<ScheduleItemDto, ScheduleError> {
    let title = input.title.trim();
    if title.is_empty() {
        return Err(ScheduleError::InvalidTitle);
    }

    if input.day_of_week < 1 || input.day_of_week > 7 {
        return Err(ScheduleError::InvalidDayOfWeek(input.day_of_week));
    }

    let start_time = input.start_time.trim();
    let end_time = input.end_time.trim();
    if start_time.is_empty() || end_time.is_empty() {
        return Err(ScheduleError::InvalidTimeRange);
    }

    let period = determine_time_period(start_time, input.time_period.as_deref());

    repository::schedule::update_schedule_item(
        &repo_ctx.pool,
        id,
        input.day_of_week,
        title,
        start_time,
        end_time,
        &period,
        input.staff_id,
        input.custom_trainer_name.as_deref().map(|s| s.trim()),
        input.room.as_deref().map(|s| s.trim()),
        input.color.as_deref().map(|s| s.trim()),
        input.capacity,
        input.notes.as_deref().map(|s| s.trim()),
    )
    .await?;

    let rec = repository::schedule::get_schedule_item_by_id(&repo_ctx.pool, id)
        .await?
        .ok_or(ScheduleError::ItemNotFound(id))?;

    Ok(ScheduleItemDto {
        id: rec.id,
        schedule_id: rec.schedule_id,
        day_of_week: rec.day_of_week,
        title: rec.title,
        start_time: rec.start_time,
        end_time: rec.end_time,
        time_period: rec.time_period,
        staff_id: rec.staff_id,
        custom_trainer_name: rec.custom_trainer_name,
        room: rec.room,
        color: rec.color,
        capacity: rec.capacity,
        notes: rec.notes,
        staff_name: rec.staff_name,
        staff_role: rec.staff_role,
        created_at: rec.created_at,
        updated_at: rec.updated_at,
    })
}

pub async fn delete_schedule_item(
    repo_ctx: &RepositoryContext,
    id: i64,
) -> Result<(), ScheduleError> {
    repository::schedule::delete_schedule_item(&repo_ctx.pool, id).await?;
    Ok(())
}
