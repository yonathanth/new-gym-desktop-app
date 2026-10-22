use serde::Deserialize;
use tauri::State;

use crate::service::notification::{
    create_notification, delete_notification, list_notifications, mark_notification_read, mark_all_notifications_read, count_unread_notifications,
    CreateNotificationInput, ListNotificationParams, NotificationDto, NotificationError,
};
use crate::service::ServiceContext;
use super::error::ApiError;

impl From<NotificationError> for ApiError {
    fn from(e: NotificationError) -> Self {
        match e {
            NotificationError::Validation(msg) => ApiError::Validation(msg),
            NotificationError::NotFound => ApiError::NotFound,
            NotificationError::Database => ApiError::Database("Database error".to_string()),
        }
    }
}

#[tauri::command]
pub async fn api_notification_create(
    app: tauri::AppHandle,
    svc: State<'_, ServiceContext>,
    input: CreateNotificationInput,
) -> Result<NotificationDto, ApiError> {
    create_notification(&svc.repo, &app, input).await.map_err(ApiError::from)
}

#[derive(Debug, Deserialize)]
pub struct ApiListNotificationParams {
    pub unread: Option<bool>,
    pub notif_type: Option<String>,
    pub limit: Option<i64>,
    pub offset: Option<i64>,
}

#[tauri::command]
pub async fn api_notification_list(
    svc: State<'_, ServiceContext>,
    params: Option<ApiListNotificationParams>,
) -> Result<Vec<NotificationDto>, ApiError> {
    let params = params.unwrap_or(ApiListNotificationParams { unread: None, notif_type: None, limit: None, offset: None });
    list_notifications(&svc.repo, ListNotificationParams { unread: params.unread, r#type: params.notif_type, limit: params.limit, offset: params.offset })
        .await
        .map_err(ApiError::from)
}

#[tauri::command]
pub async fn api_notification_delete(
    app: tauri::AppHandle,
    svc: State<'_, ServiceContext>,
    id: i64,
) -> Result<u64, ApiError> {
    delete_notification(&svc.repo, &app, id).await.map_err(ApiError::from)
}

#[tauri::command]
pub async fn api_notification_mark_read(
    app: tauri::AppHandle,
    svc: State<'_, ServiceContext>,
    id: i64,
    read: bool,
) -> Result<u64, ApiError> {
    mark_notification_read(&svc.repo, &app, id, read).await.map_err(ApiError::from)
}

#[tauri::command]
pub async fn api_notification_mark_all_read(
    app: tauri::AppHandle,
    svc: State<'_, ServiceContext>,
) -> Result<u64, ApiError> {
    mark_all_notifications_read(&svc.repo, &app).await.map_err(ApiError::from)
}

#[tauri::command]
pub async fn api_notification_unread_count(
    svc: State<'_, ServiceContext>,
) -> Result<i64, ApiError> {
    count_unread_notifications(&svc.repo).await.map_err(ApiError::from)
}


