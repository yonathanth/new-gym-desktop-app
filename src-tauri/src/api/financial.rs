use tauri::State;
use chrono::{DateTime, Utc};

use crate::service::financial::{
    create_transaction, get_transaction, list_transactions, update_transaction, delete_transaction,
    list_payment_methods, create_payment_method, update_payment_method, delete_payment_method,
    list_income_categories, create_income_category, update_income_category, delete_income_category,
    list_expense_categories, create_expense_category, update_expense_category, delete_expense_category,
    get_revenue_summary, get_payment_status,
    CreateTransactionInput, UpdateTransactionInput, TransactionListParams,
    CreatePaymentMethodInput, UpdatePaymentMethodInput,
    CreateIncomeCategoryInput, UpdateIncomeCategoryInput,
    CreateExpenseCategoryInput, UpdateExpenseCategoryInput,
    TransactionDto, PaymentMethodDto, IncomeCategoryDto, ExpenseCategoryDto,
    RevenueSummaryDto, PaymentStatusDto, FinancialError,
};
use crate::service::ServiceContext;
use crate::service::audit;
use super::error::ApiError;

impl From<FinancialError> for ApiError {
    fn from(e: FinancialError) -> Self {
        match e {
            FinancialError::Validation(msg) => ApiError::Validation(msg),
            FinancialError::NotFound => ApiError::NotFound,
            FinancialError::Conflict(msg) => ApiError::Conflict(msg),
            FinancialError::Database => ApiError::Database("Database error".to_string()),
        }
    }
}

#[tauri::command]
pub async fn api_transaction_create(
    svc: State<'_, ServiceContext>,
    input: CreateTransactionInput,
) -> Result<TransactionDto, ApiError> {
    let created = create_transaction(&svc.repo, input)
        .await
        .map_err(ApiError::from)?;
    audit::log(
        &svc,
        audit::AREA_FINANCE,
        "create",
        "transaction",
        created.id,
        format!(
            "Recorded {} of {} - {}",
            created.transaction_type, created.amount, created.description
        ),
    )
    .await;
    Ok(created)
}

#[tauri::command]
pub async fn api_transaction_get(
    svc: State<'_, ServiceContext>,
    id: i64,
) -> Result<TransactionDto, ApiError> {
    get_transaction(&svc.repo, id)
        .await
        .map_err(ApiError::from)
}

/// Refunds recorded against one income (negative returns) or expense (positive returns).
#[tauri::command]
pub async fn api_transaction_returns(
    svc: State<'_, ServiceContext>,
    id: i64,
) -> Result<Vec<TransactionDto>, ApiError> {
    crate::service::financial::list_returns_for(&svc.repo, id)
        .await
        .map_err(ApiError::from)
}

#[tauri::command]
pub async fn api_transaction_list(
    svc: State<'_, ServiceContext>,
    params: TransactionListParams,
) -> Result<Vec<TransactionDto>, ApiError> {
    list_transactions(&svc.repo, params)
        .await
        .map_err(ApiError::from)
}

#[tauri::command]
pub async fn api_transaction_update(
    svc: State<'_, ServiceContext>,
    id: i64,
    input: UpdateTransactionInput,
) -> Result<TransactionDto, ApiError> {
    let before = get_transaction(&svc.repo, id).await.ok();
    let updated = update_transaction(&svc.repo, id, input)
        .await
        .map_err(ApiError::from)?;
    // An amount that moved after the fact is the single most important thing this log
    // can show, so it is spelled out rather than left to the detail blob.
    let amount_note = match before.as_ref() {
        Some(b) if (b.amount - updated.amount).abs() > f64::EPSILON => {
            format!(", amount {} to {}", b.amount, updated.amount)
        }
        _ => String::new(),
    };
    audit::log(
        &svc,
        audit::AREA_FINANCE,
        "update",
        "transaction",
        id,
        format!("Edited transaction #{}{}", id, amount_note),
    )
    .await;
    Ok(updated)
}

#[tauri::command]
pub async fn api_transaction_delete(
    svc: State<'_, ServiceContext>,
    id: i64,
) -> Result<(), ApiError> {
    let before = get_transaction(&svc.repo, id).await.ok();
    delete_transaction(&svc.repo, id)
        .await
        .map_err(ApiError::from)?;
    audit::log(
        &svc,
        audit::AREA_FINANCE,
        "delete",
        "transaction",
        id,
        match before {
            Some(t) => format!(
                "Deleted {} of {} - {}",
                t.transaction_type, t.amount, t.description
            ),
            None => format!("Deleted transaction #{}", id),
        },
    )
    .await;
    Ok(())
}

#[tauri::command]
pub async fn api_payment_method_list(
    svc: State<'_, ServiceContext>,
    include_inactive: Option<bool>,
) -> Result<Vec<PaymentMethodDto>, ApiError> {
    list_payment_methods(&svc.repo, include_inactive.unwrap_or(false))
        .await
        .map_err(ApiError::from)
}

#[tauri::command]
pub async fn api_payment_method_create(
    svc: State<'_, ServiceContext>,
    input: CreatePaymentMethodInput,
) -> Result<PaymentMethodDto, ApiError> {
    create_payment_method(&svc.repo, input)
        .await
        .map_err(ApiError::from)
}

#[tauri::command]
pub async fn api_payment_method_update(
    svc: State<'_, ServiceContext>,
    id: i64,
    input: UpdatePaymentMethodInput,
) -> Result<PaymentMethodDto, ApiError> {
    update_payment_method(&svc.repo, id, input)
        .await
        .map_err(ApiError::from)
}

#[tauri::command]
pub async fn api_payment_method_delete(
    svc: State<'_, ServiceContext>,
    id: i64,
) -> Result<(), ApiError> {
    delete_payment_method(&svc.repo, id)
        .await
        .map_err(ApiError::from)
}

#[tauri::command]
pub async fn api_income_category_list(
    svc: State<'_, ServiceContext>,
    include_inactive: Option<bool>,
) -> Result<Vec<IncomeCategoryDto>, ApiError> {
    list_income_categories(&svc.repo, include_inactive.unwrap_or(false))
        .await
        .map_err(ApiError::from)
}

#[tauri::command]
pub async fn api_income_category_create(
    svc: State<'_, ServiceContext>,
    input: CreateIncomeCategoryInput,
) -> Result<IncomeCategoryDto, ApiError> {
    create_income_category(&svc.repo, input)
        .await
        .map_err(ApiError::from)
}

#[tauri::command]
pub async fn api_income_category_update(
    svc: State<'_, ServiceContext>,
    id: i64,
    input: UpdateIncomeCategoryInput,
) -> Result<IncomeCategoryDto, ApiError> {
    update_income_category(&svc.repo, id, input)
        .await
        .map_err(ApiError::from)
}

#[tauri::command]
pub async fn api_income_category_delete(
    svc: State<'_, ServiceContext>,
    id: i64,
) -> Result<(), ApiError> {
    delete_income_category(&svc.repo, id)
        .await
        .map_err(ApiError::from)
}

#[tauri::command]
pub async fn api_expense_category_list(
    svc: State<'_, ServiceContext>,
    include_inactive: Option<bool>,
) -> Result<Vec<ExpenseCategoryDto>, ApiError> {
    list_expense_categories(&svc.repo, include_inactive.unwrap_or(false))
        .await
        .map_err(ApiError::from)
}

#[tauri::command]
pub async fn api_expense_category_create(
    svc: State<'_, ServiceContext>,
    input: CreateExpenseCategoryInput,
) -> Result<ExpenseCategoryDto, ApiError> {
    create_expense_category(&svc.repo, input)
        .await
        .map_err(ApiError::from)
}

#[tauri::command]
pub async fn api_expense_category_update(
    svc: State<'_, ServiceContext>,
    id: i64,
    input: UpdateExpenseCategoryInput,
) -> Result<ExpenseCategoryDto, ApiError> {
    update_expense_category(&svc.repo, id, input)
        .await
        .map_err(ApiError::from)
}

#[tauri::command]
pub async fn api_expense_category_delete(
    svc: State<'_, ServiceContext>,
    id: i64,
) -> Result<(), ApiError> {
    delete_expense_category(&svc.repo, id)
        .await
        .map_err(ApiError::from)
}

#[tauri::command]
pub async fn api_financial_revenue_summary(
    svc: State<'_, ServiceContext>,
    start_date: DateTime<Utc>,
    end_date: DateTime<Utc>,
) -> Result<RevenueSummaryDto, ApiError> {
    get_revenue_summary(&svc.repo, start_date, end_date)
        .await
        .map_err(ApiError::from)
}

#[tauri::command]
pub async fn api_financial_payment_status(
    svc: State<'_, ServiceContext>,
    member_id: i64,
    subscription_start: DateTime<Utc>,
    subscription_end: DateTime<Utc>,
) -> Result<PaymentStatusDto, ApiError> {
    get_payment_status(&svc.repo, member_id, subscription_start, subscription_end)
        .await
        .map_err(ApiError::from)
}





/// Every record matching the filters, grouped for the finance cards. No limit.
#[tauri::command]
pub async fn api_transaction_summary(
    svc: State<'_, ServiceContext>,
    params: TransactionListParams,
) -> Result<Vec<crate::repository::financial::TransactionSummaryGroup>, ApiError> {
    crate::repository::financial::summarize_transactions(
        &svc.repo.pool,
        params.transaction_type.as_deref(),
        params.start_date,
        params.end_date,
        params.member_id,
        params.service_id,
        params.payment_method_id,
        params.income_category_id,
        params.expense_category_id,
    )
    .await
    .map_err(|e| ApiError::Database(e.to_string()))
}
