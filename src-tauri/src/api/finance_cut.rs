use tauri::State;

use crate::api::error::ApiError;
use crate::service::finance_cut::{
    self as service, CreateFinanceCutInput, FinanceCutDto, TransactionCutsBreakdownDto,
    UpdateFinanceCutInput,
};
use crate::service::ServiceContext;

#[tauri::command]
pub async fn api_finance_cut_list(
    svc: State<'_, ServiceContext>,
) -> Result<Vec<FinanceCutDto>, ApiError> {
    service::list_cuts(&svc.repo)
        .await
        .map_err(ApiError::from)
}

#[tauri::command]
pub async fn api_finance_cut_get_active(
    svc: State<'_, ServiceContext>,
) -> Result<Vec<FinanceCutDto>, ApiError> {
    service::list_active_cuts(&svc.repo)
        .await
        .map_err(ApiError::from)
}

#[tauri::command]
pub async fn api_finance_cut_get_by_id(
    svc: State<'_, ServiceContext>,
    id: i64,
) -> Result<FinanceCutDto, ApiError> {
    service::get_cut_by_id(&svc.repo, id)
        .await
        .map_err(ApiError::from)
}

#[tauri::command]
pub async fn api_finance_cut_create(
    svc: State<'_, ServiceContext>,
    input: CreateFinanceCutInput,
) -> Result<FinanceCutDto, ApiError> {
    crate::api::error::require_perm(&svc, "finance.settings")?;
    service::create_cut(&svc.repo, input)
        .await
        .map_err(ApiError::from)
}

#[tauri::command]
pub async fn api_finance_cut_update(
    svc: State<'_, ServiceContext>,
    id: i64,
    input: UpdateFinanceCutInput,
) -> Result<FinanceCutDto, ApiError> {
    crate::api::error::require_perm(&svc, "finance.settings")?;
    service::update_cut(&svc.repo, id, input)
        .await
        .map_err(ApiError::from)
}

#[tauri::command]
pub async fn api_finance_cut_toggle_active(
    svc: State<'_, ServiceContext>,
    id: i64,
) -> Result<bool, ApiError> {
    crate::api::error::require_perm(&svc, "finance.settings")?;
    service::toggle_cut_active(&svc.repo, id)
        .await
        .map_err(ApiError::from)
}

#[tauri::command]
pub async fn api_finance_cut_delete(
    svc: State<'_, ServiceContext>,
    id: i64,
) -> Result<(), ApiError> {
    crate::api::error::require_perm(&svc, "finance.settings")?;
    service::delete_cut(&svc.repo, id)
        .await
        .map_err(ApiError::from)
}

#[tauri::command]
pub async fn api_finance_cut_calculate(
    svc: State<'_, ServiceContext>,
    gross_amount: f64,
    service_id: Option<i64>,
    additional_service_id: Option<i64>,
    usage_service_id: Option<i64>,
) -> Result<TransactionCutsBreakdownDto, ApiError> {
    let active_cuts = service::list_active_cuts(&svc.repo)
        .await
        .map_err(ApiError::from)?;

    let breakdown = service::calculate_transaction_cuts(
        gross_amount,
        service_id,
        additional_service_id,
        usage_service_id,
        &active_cuts,
    );

    Ok(breakdown)
}
