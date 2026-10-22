use tauri::State;
use serde::Deserialize;

use crate::service::import_export::{export_all, import_bundle, ExportBundleV1, ImportExportError};
use crate::service::ServiceContext;
use super::error::ApiError;
use crate::api::error::require_admin;

impl From<ImportExportError> for ApiError {
    fn from(e: ImportExportError) -> Self {
        match e {
            ImportExportError::Database(m) => ApiError::Database(m),
            ImportExportError::InvalidFormat(m) => ApiError::Validation(m),
        }
    }
}

#[tauri::command]
pub async fn api_export_data(
    svc: State<'_, ServiceContext>,
) -> Result<ExportBundleV1, ApiError> {
    require_admin(&svc)?;
    export_all(&svc.repo).await.map_err(ApiError::from)
}

#[derive(Debug, Deserialize)]
pub struct ImportInput { pub bundle: ExportBundleV1 }

#[tauri::command]
pub async fn api_import_data(
    svc: State<'_, ServiceContext>,
    input: ImportInput,
) -> Result<bool, ApiError> {
    require_admin(&svc)?;
    import_bundle(&svc.repo, input.bundle).await.map(|_| true).map_err(ApiError::from)
}



