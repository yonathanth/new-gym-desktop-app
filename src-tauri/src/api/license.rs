use tauri::State;
use serde::Deserialize;

use crate::service::license::{self as lic, LicenseDto, LicenseStatusDto, LicenseError};
use crate::service::ServiceContext;
use super::error::ApiError;

impl From<LicenseError> for ApiError {
    fn from(e: LicenseError) -> Self {
        match e {
            LicenseError::Validation(m) => ApiError::Validation(m),
            LicenseError::Database => ApiError::Database("Database error".to_string()),
        }
    }
}

#[derive(Debug, Deserialize)]
pub struct ApplyLicenseInput { pub token: String }

#[derive(Debug, Deserialize)]
pub struct ApplyRecoveryInput { pub token: String }

#[derive(Debug, Deserialize)]
pub struct RootSetLicenseInput {
    pub licensed: bool,
    pub mode: String,
    pub expires_at: Option<String>,
}

#[tauri::command]
pub async fn api_license_status(svc: State<'_, ServiceContext>) -> Result<LicenseStatusDto, ApiError> {
    lic::get_status(&svc.repo).await.map_err(ApiError::from)
}

#[tauri::command]
pub async fn api_license_apply(svc: State<'_, ServiceContext>, input: ApplyLicenseInput) -> Result<LicenseDto, ApiError> {
    lic::apply_license(&svc.repo, &input.token).await.map_err(ApiError::from)
}

#[tauri::command]
pub async fn api_license_clear(svc: State<'_, ServiceContext>) -> Result<LicenseStatusDto, ApiError> {
    crate::api::error::require_admin(&svc)?;
    lic::clear_license(&svc.repo).await.map_err(ApiError::from)
}

#[tauri::command]
pub async fn api_license_root_set(
    svc: State<'_, ServiceContext>,
    input: RootSetLicenseInput,
) -> Result<LicenseStatusDto, ApiError> {
    crate::api::error::require_root(&svc)?;
    lic::root_set_license(&svc.repo, input.licensed, &input.mode, input.expires_at).await.map_err(ApiError::from)
}

#[tauri::command]
pub async fn api_recovery_apply(svc: State<'_, ServiceContext>, input: ApplyRecoveryInput) -> Result<bool, ApiError> {
    lic::apply_recovery(&svc.repo, &input.token).await.map_err(ApiError::from)
}


