use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter};

use crate::repository::{notification as repo, RepositoryContext};

#[derive(Debug, Serialize)]
pub struct NotificationDto {
    pub id: i64,
    pub title: String,
    pub message: String,
    pub r#type: String,
    pub read: bool,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Deserialize)]
pub struct CreateNotificationInput {
    pub title: String,
    pub message: String,
    pub r#type: String,
}

#[derive(Debug, Deserialize)]
pub struct ListNotificationParams {
    pub unread: Option<bool>,
    pub r#type: Option<String>,
    pub limit: Option<i64>,
    pub offset: Option<i64>,
}

#[derive(Debug, thiserror::Error, Serialize)]
pub enum NotificationError {
    #[error("validation_failed: {0}")]
    Validation(String),
    #[error("not_found")]
    NotFound,
    #[error("database_error")]
    Database,
}

impl From<sqlx::Error> for NotificationError {
    fn from(e: sqlx::Error) -> Self {
        match e {
            sqlx::Error::RowNotFound => NotificationError::NotFound,
            _ => NotificationError::Database,
        }
    }
}

fn validate_input(input: &CreateNotificationInput) -> Result<(), NotificationError> {
    if input.title.trim().is_empty() {
        return Err(NotificationError::Validation("title is required".into()));
    }
    if input.message.trim().is_empty() {
        return Err(NotificationError::Validation("message is required".into()));
    }
    if input.r#type.trim().is_empty() {
        return Err(NotificationError::Validation("type is required".into()));
    }
    Ok(())
}

// Helper function to emit notification count change events
async fn emit_notification_count_change(repo_ctx: &RepositoryContext, app: &AppHandle) {
    match count_unread_notifications(repo_ctx).await {
        Ok(count) => {
            let _ = app.emit("notification:count_changed", serde_json::json!({"count": count}));
        }
        Err(e) => {
            log::error!("Failed to get unread notification count for event: {:?}", e);
        }
    }
}

pub async fn create_notification(
    repo_ctx: &RepositoryContext,
    app: &AppHandle,
    input: CreateNotificationInput,
) -> Result<NotificationDto, NotificationError> {
    validate_input(&input)?;
    let rec = repo::insert_notification(&repo_ctx.pool, &input.title, &input.message, &input.r#type).await?;
    
    // Emit notification count change event
    emit_notification_count_change(repo_ctx, app).await;
    
    Ok(NotificationDto {
        id: rec.id,
        title: rec.title,
        message: rec.message,
        r#type: rec.r#type,
        read: rec.read != 0,
        created_at: rec.created_at,
        updated_at: rec.updated_at,
    })
}

pub async fn list_notifications(
    repo_ctx: &RepositoryContext,
    params: ListNotificationParams,
) -> Result<Vec<NotificationDto>, NotificationError> {
    let items = repo::list_notifications(
        &repo_ctx.pool,
        params.unread,
        params.r#type.as_deref(),
        params.limit,
        params.offset,
    )
    .await?;
    Ok(items
        .into_iter()
        .map(|rec| NotificationDto {
            id: rec.id,
            title: rec.title,
            message: rec.message,
            r#type: rec.r#type,
            read: rec.read != 0,
            created_at: rec.created_at,
            updated_at: rec.updated_at,
        })
        .collect())
}

pub async fn delete_notification(
    repo_ctx: &RepositoryContext,
    app: &AppHandle,
    id: i64,
) -> Result<u64, NotificationError> {
    let affected = repo::delete_notification(&repo_ctx.pool, id).await?;
    if affected == 0 {
        return Err(NotificationError::NotFound);
    }
    
    // Emit notification count change event
    emit_notification_count_change(repo_ctx, app).await;
    
    Ok(affected)
}

pub async fn mark_notification_read(
    repo_ctx: &RepositoryContext,
    app: &AppHandle,
    id: i64,
    read: bool,
) -> Result<u64, NotificationError> {
    let affected = repo::mark_notification_read(&repo_ctx.pool, id, read).await?;
    if affected == 0 {
        return Err(NotificationError::NotFound);
    }
    
    // Emit notification count change event
    emit_notification_count_change(repo_ctx, app).await;
    
    Ok(affected)
}

pub async fn mark_all_notifications_read(
    repo_ctx: &RepositoryContext,
    app: &AppHandle,
) -> Result<u64, NotificationError> {
    let affected = repo::mark_all_notifications_read(&repo_ctx.pool).await?;
    
    // Emit notification count change event
    emit_notification_count_change(repo_ctx, app).await;
    
    Ok(affected)
}

pub async fn count_unread_notifications(
    repo_ctx: &RepositoryContext,
) -> Result<i64, NotificationError> {
    let count = repo::count_unread_notifications(&repo_ctx.pool).await?;
    Ok(count)
}


