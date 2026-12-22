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

/// How much of the ledger the signed-in person may see.
#[derive(Debug, Clone, Copy, PartialEq)]
enum FinanceScope {
    /// Any dates, with totals.
    Range,
    /// Today only, everyone's entries, with totals.
    Today,
    /// Today only, the entries they recorded themselves, no totals.
    OwnToday,
}

fn finance_scope(svc: &ServiceContext) -> Result<FinanceScope, ApiError> {
    if svc.has_perm("finance.view.range") {
        Ok(FinanceScope::Range)
    } else if svc.has_perm("finance.view.today") {
        Ok(FinanceScope::Today)
    } else if svc.has_perm("finance.view.own_today") {
        Ok(FinanceScope::OwnToday)
    } else {
        Err(ApiError::Unauthorized(
            "Your account doesn't have permission to see finance records".to_string(),
        ))
    }
}

/// Today on this computer's clock, as the UTC instants the ledger stores. The screen
/// works in local days, so "today" has to mean the same thing here.
fn local_today_utc() -> (DateTime<Utc>, DateTime<Utc>) {
    use chrono::{Local, TimeZone};
    let today = Local::now().date_naive();
    let start = today.and_hms_opt(0, 0, 0).expect("midnight exists");
    let end = today.and_hms_milli_opt(23, 59, 59, 999).expect("end of day exists");
    let to_utc = |naive: chrono::NaiveDateTime| {
        Local
            .from_local_datetime(&naive)
            .earliest()
            .map(|d| d.with_timezone(&Utc))
            .unwrap_or_else(|| Utc.from_utc_datetime(&naive))
    };
    (to_utc(start), to_utc(end))
}

/// Narrows a ledger query to what `scope` allows: whatever dates were asked for are
/// kept only inside today, and an own-entries scope only sees its own rows.
fn clamp_to_scope(svc: &ServiceContext, scope: FinanceScope, params: &mut TransactionListParams) {
    if scope == FinanceScope::Range {
        return;
    }
    let (day_start, day_end) = local_today_utc();
    params.start_date = Some(params.start_date.map_or(day_start, |d| d.max(day_start)));
    params.end_date = Some(params.end_date.map_or(day_end, |d| d.min(day_end)));
    if scope == FinanceScope::OwnToday {
        // No session means nobody's entries; -1 matches no account.
        params.recorded_by_user_id = Some(svc.session().map(|s| s.user_id).unwrap_or(-1));
    }
}

#[tauri::command]
pub async fn api_transaction_create(
    svc: State<'_, ServiceContext>,
    input: CreateTransactionInput,
) -> Result<TransactionDto, ApiError> {
    // Payments taken at renewal or registration are booked by those flows, not here;
    // this is the Finance page's hand-entry and the return (reversal) of an entry.
    if input.reference_transaction_id.is_some() {
        super::error::require_perm(&svc, "finance.reverse")?;
    } else if input.transaction_type == "expense" {
        super::error::require_perm(&svc, "finance.expense.create")?;
    } else {
        super::error::require_perm(&svc, "finance.income.create")?;
    }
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
    if !svc.has_perm("members.payments.view") {
        finance_scope(&svc)?;
    }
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
    // Member payment history shows the reversals of each payment too.
    if !svc.has_perm("members.payments.view") {
        finance_scope(&svc)?;
    }
    crate::service::financial::list_returns_for(&svc.repo, id)
        .await
        .map_err(ApiError::from)
}

/// Whether a reversal can be undone, and the record that undid it if it was.
#[tauri::command]
pub async fn api_transaction_reversal_undo_state(
    svc: State<'_, ServiceContext>,
    id: i64,
) -> Result<crate::service::financial::ReversalUndoDto, ApiError> {
    finance_scope(&svc)?;
    crate::service::financial::reversal_undo(&svc.repo, id)
        .await
        .map_err(ApiError::from)
}

/// Undoes a reversal recorded by mistake, by booking the amount again.
#[tauri::command]
pub async fn api_transaction_undo_reversal(
    svc: State<'_, ServiceContext>,
    id: i64,
    reason: String,
) -> Result<TransactionDto, ApiError> {
    crate::api::error::require_perm(&svc, "finance.reverse")?;
    require_visible_transaction(&svc, id).await?;
    let created = crate::service::financial::undo_reversal(&svc.repo, id, &reason)
        .await
        .map_err(ApiError::from)?;
    audit::log(
        &svc,
        audit::AREA_FINANCE,
        "undo_reversal",
        "transaction",
        created.id,
        format!(
            "Undid reversal #{} of {} as #{}. Reason: {}",
            id, created.amount, created.id, reason.trim()
        ),
    )
    .await;
    Ok(created)
}

#[tauri::command]
pub async fn api_transaction_list(
    svc: State<'_, ServiceContext>,
    mut params: TransactionListParams,
) -> Result<Vec<TransactionDto>, ApiError> {
    // Never trust a caller-supplied "recorded by"; only the scope below sets it.
    params.recorded_by_user_id = None;
    // One member's payment history is its own permission (member screens use it).
    let member_history = params.member_id.is_some() && svc.has_perm("members.payments.view");
    if !member_history {
        let scope = finance_scope(&svc)?;
        clamp_to_scope(&svc, scope, &mut params);
    }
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
    crate::api::error::require_perm(&svc, "finance.edit")?;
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

/// Puts right a record's payment method, category, description or vendor, never its
/// amount or date. What changed and why is kept on the record as a note and logged.
#[tauri::command]
pub async fn api_transaction_correct_details(
    svc: State<'_, ServiceContext>,
    id: i64,
    input: crate::service::financial::CorrectDetailsInput,
) -> Result<TransactionDto, ApiError> {
    crate::api::error::require_perm(&svc, "finance.edit.details")?;
    require_visible_transaction(&svc, id).await?;
    let session = svc
        .session()
        .ok_or_else(|| ApiError::Unauthorized("Sign in to correct a record".to_string()))?;
    let reason = input.reason.trim().to_string();
    let (updated, changes) = crate::service::financial::correct_details(&svc.repo, id, input)
        .await
        .map_err(ApiError::from)?;

    let body = format!("Corrected: {}. Reason: {}", changes, reason);
    let author = crate::service::transaction_note::Author {
        user_id: Some(session.user_id),
        name: &session.username,
        role: Some(&session.role),
    };
    if let Err(e) = crate::service::transaction_note::add(&svc.repo.pool, id, &body, author).await {
        log::warn!("transaction {}: correction saved but its note was not: {:?}", id, e);
    }
    audit::log(
        &svc,
        audit::AREA_FINANCE,
        "correct",
        "transaction",
        id,
        format!("Corrected transaction #{}: {}. Reason: {}", id, changes, reason),
    )
    .await;
    Ok(updated)
}

#[tauri::command]
pub async fn api_transaction_delete(
    svc: State<'_, ServiceContext>,
    id: i64,
) -> Result<(), ApiError> {
    crate::api::error::require_perm(&svc, "finance.delete")?;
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
    crate::api::error::require_perm(&svc, "finance.settings")?;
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
    crate::api::error::require_perm(&svc, "finance.settings")?;
    update_payment_method(&svc.repo, id, input)
        .await
        .map_err(ApiError::from)
}

#[tauri::command]
pub async fn api_payment_method_delete(
    svc: State<'_, ServiceContext>,
    id: i64,
) -> Result<(), ApiError> {
    crate::api::error::require_perm(&svc, "finance.settings")?;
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
    crate::api::error::require_perm(&svc, "finance.settings")?;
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
    crate::api::error::require_perm(&svc, "finance.settings")?;
    update_income_category(&svc.repo, id, input)
        .await
        .map_err(ApiError::from)
}

#[tauri::command]
pub async fn api_income_category_delete(
    svc: State<'_, ServiceContext>,
    id: i64,
) -> Result<(), ApiError> {
    crate::api::error::require_perm(&svc, "finance.settings")?;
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
    crate::api::error::require_perm(&svc, "finance.settings")?;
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
    crate::api::error::require_perm(&svc, "finance.settings")?;
    update_expense_category(&svc.repo, id, input)
        .await
        .map_err(ApiError::from)
}

#[tauri::command]
pub async fn api_expense_category_delete(
    svc: State<'_, ServiceContext>,
    id: i64,
) -> Result<(), ApiError> {
    crate::api::error::require_perm(&svc, "finance.settings")?;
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
    crate::api::error::require_perm(&svc, "finance.view.range")?;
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
    mut params: TransactionListParams,
) -> Result<Vec<crate::repository::financial::TransactionSummaryGroup>, ApiError> {
    // Totals are business figures: today's for whoever may see all of today, any
    // range only with the range permission. Own-entries-only gets none.
    let scope = finance_scope(&svc)?;
    if scope == FinanceScope::OwnToday {
        return Err(ApiError::Unauthorized(
            "Your account doesn't have permission to see finance totals".to_string(),
        ));
    }
    clamp_to_scope(&svc, scope, &mut params);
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

// ---------------------------------------------------------------------------
// Notes on transactions
// ---------------------------------------------------------------------------

/// Refuses a transaction the signed-in person could not open on the Finance page: an
/// earlier day without the range permission, or someone else's entry on an own-entries
/// scope. A missing transaction is NotFound either way.
async fn require_visible_transaction(svc: &ServiceContext, transaction_id: i64) -> Result<(), ApiError> {
    let scope = finance_scope(svc)?;
    let row: Option<(DateTime<Utc>, Option<i64>)> = sqlx::query_as(
        "SELECT t.transaction_date, r.user_id FROM \"transaction\" t \
           LEFT JOIN transaction_recorder r ON r.transaction_id = t.id WHERE t.id = ?",
    )
    .bind(transaction_id)
    .fetch_optional(&svc.repo.pool)
    .await
    .map_err(|e| ApiError::Database(e.to_string()))?;
    let (date, recorder) = row.ok_or(ApiError::NotFound)?;
    if scope == FinanceScope::Range {
        return Ok(());
    }
    let (day_start, day_end) = local_today_utc();
    let mine = recorder.is_some() && recorder == svc.session().map(|s| s.user_id);
    if date < day_start || date > day_end || (scope == FinanceScope::OwnToday && !mine) {
        return Err(ApiError::Unauthorized(
            "Your account can't see this transaction".to_string(),
        ));
    }
    Ok(())
}

fn note_error(e: crate::service::transaction_note::NoteError) -> ApiError {
    use crate::service::transaction_note::NoteError;
    match e {
        NoteError::Validation(msg) => ApiError::Validation(msg),
        NoteError::NotFound => ApiError::NotFound,
        NoteError::Database(e) => ApiError::Database(e.to_string()),
    }
}

/// A transaction's notes the signed-in role may see (its own rank and below), oldest first.
#[tauri::command]
pub async fn api_transaction_notes(
    svc: State<'_, ServiceContext>,
    transaction_id: i64,
) -> Result<Vec<crate::service::transaction_note::TransactionNoteDto>, ApiError> {
    require_visible_transaction(&svc, transaction_id).await?;
    let rank = crate::service::transaction_note::rank(&svc.role());
    crate::service::transaction_note::list(&svc.repo.pool, transaction_id, rank)
        .await
        .map_err(|e| ApiError::Database(e.to_string()))
}

/// How many notes each listed transaction has, for the marker in the list. Only counts,
/// and only for ids the caller already has from the list it was allowed to load.
#[tauri::command]
pub async fn api_transaction_note_counts(
    svc: State<'_, ServiceContext>,
    transaction_ids: Vec<i64>,
) -> Result<std::collections::HashMap<i64, i64>, ApiError> {
    finance_scope(&svc)?;
    let rank = crate::service::transaction_note::rank(&svc.role());
    crate::service::transaction_note::counts(&svc.repo.pool, &transaction_ids, rank)
        .await
        .map_err(|e| ApiError::Database(e.to_string()))
}

/// Adds a note to a transaction. Open to every role that can see the transaction;
/// a note can't be edited or deleted afterwards.
#[tauri::command]
pub async fn api_transaction_note_add(
    svc: State<'_, ServiceContext>,
    transaction_id: i64,
    body: String,
) -> Result<crate::service::transaction_note::TransactionNoteDto, ApiError> {
    require_visible_transaction(&svc, transaction_id).await?;
    let session = svc
        .session()
        .ok_or_else(|| ApiError::Unauthorized("Sign in to add a note".to_string()))?;
    let author = crate::service::transaction_note::Author {
        user_id: Some(session.user_id),
        name: &session.username,
        role: Some(&session.role),
    };
    let note = crate::service::transaction_note::add(&svc.repo.pool, transaction_id, &body, author)
        .await
        .map_err(note_error)?;
    audit::log(
        &svc,
        audit::AREA_FINANCE,
        "note",
        "transaction",
        transaction_id,
        format!("Added a note to transaction #{}", transaction_id),
    )
    .await;
    Ok(note)
}
