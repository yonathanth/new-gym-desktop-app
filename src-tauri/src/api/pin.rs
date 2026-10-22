use tauri::State;
use serde::Deserialize;

use crate::service::pin as pin_svc;
use crate::service::ServiceContext;
use super::error::ApiError;

impl From<pin_svc::PinError> for ApiError {
    fn from(e: pin_svc::PinError) -> Self {
        match e {
            pin_svc::PinError::Validation(m) => ApiError::Validation(m),
            pin_svc::PinError::Database => ApiError::Database("Database error".to_string()),
        }
    }
}

#[derive(Debug, Deserialize)]
pub struct PinInput { pub pin: String }

#[tauri::command]
pub async fn api_pin_status(svc: State<'_, ServiceContext>) -> Result<bool, ApiError> {
    pin_svc::is_enabled(&svc.repo).await.map_err(ApiError::from)
}

#[tauri::command]
pub async fn api_pin_enable(svc: State<'_, ServiceContext>, input: PinInput) -> Result<bool, ApiError> {
    pin_svc::enable(&svc.repo, &input.pin).await.map_err(ApiError::from)
}

#[tauri::command]
pub async fn api_pin_disable(svc: State<'_, ServiceContext>) -> Result<bool, ApiError> {
    pin_svc::disable(&svc.repo).await.map_err(ApiError::from)
}

#[tauri::command]
pub async fn api_pin_verify(svc: State<'_, ServiceContext>, input: PinInput) -> Result<bool, ApiError> {
    pin_svc::verify(&svc.repo, &input.pin).await.map_err(ApiError::from)
}


