use serde::{Deserialize, Serialize};
use chrono::{DateTime, Utc};

use crate::repository::{financial as repo, RepositoryContext};

#[derive(Debug, Serialize)]
pub struct TransactionDto {
    pub id: i64,
    pub transaction_type: String,
    pub amount: f64,
    pub transaction_date: DateTime<Utc>,
    pub description: String,
    pub member_id: Option<i64>,
    pub service_id: Option<i64>,
    pub payment_method_id: Option<i64>,
    pub income_category_id: Option<i64>,
    pub payment_status: String,
    pub subscription_period_start: Option<DateTime<Utc>>,
    pub subscription_period_end: Option<DateTime<Utc>>,
    pub expense_category_id: Option<i64>,
    pub vendor: Option<String>,
    pub receipt_url: Option<String>,
    pub notes: Option<String>,
    pub reference_transaction_id: Option<i64>,
    pub original_amount: Option<f64>,
    pub discount_amount: Option<f64>,
    pub discount_id: Option<i64>,
    pub discount_code: Option<String>,
    pub additional_service_id: Option<i64>,
    pub usage_service_id: Option<i64>,
    pub member_group_id: Option<i64>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    // Joined fields for display
    pub member_name: Option<String>,
    pub group_name: Option<String>,
    pub service_name: Option<String>,
    pub payment_method_name: Option<String>,
    pub income_category_name: Option<String>,
    pub expense_category_name: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct PaymentMethodDto {
    pub id: i64,
    pub name: String,
    pub description: Option<String>,
    pub is_active: bool,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Serialize)]
pub struct IncomeCategoryDto {
    pub id: i64,
    pub name: String,
    pub description: Option<String>,
    pub is_active: bool,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Serialize)]
pub struct ExpenseCategoryDto {
    pub id: i64,
    pub name: String,
    pub description: Option<String>,
    pub is_active: bool,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Serialize)]
pub struct RevenueSummaryDto {
    pub total_revenue: f64,
    pub revenue_by_service: Vec<ServiceRevenue>,
    pub payment_method_breakdown: Vec<PaymentMethodBreakdown>,
}

#[derive(Debug, Serialize)]
pub struct ServiceRevenue {
    pub service_name: String,
    pub revenue: f64,
}

#[derive(Debug, Serialize)]
pub struct PaymentMethodBreakdown {
    pub method_name: String,
    pub count: i64,
    pub total: f64,
}

#[derive(Debug, Serialize)]
pub struct PaymentStatusDto {
    pub expected_amount: f64,
    pub paid_amount: f64,
    pub status: String, // "paid", "partial", "unpaid"
}

#[derive(Debug, Deserialize)]
pub struct CreateTransactionInput {
    pub transaction_type: String,
    pub amount: f64,
    pub transaction_date: DateTime<Utc>,
    pub description: String,
    pub member_id: Option<i64>,
    pub service_id: Option<i64>,
    pub payment_method_id: Option<i64>,
    pub income_category_id: Option<i64>,
    pub payment_status: Option<String>,
    pub subscription_period_start: Option<DateTime<Utc>>,
    pub subscription_period_end: Option<DateTime<Utc>>,
    pub expense_category_id: Option<i64>,
    pub vendor: Option<String>,
    pub receipt_url: Option<String>,
    pub notes: Option<String>,
    pub reference_transaction_id: Option<i64>,
    pub original_amount: Option<f64>,
    pub discount_amount: Option<f64>,
    pub discount_id: Option<i64>,
    pub discount_code: Option<String>,
    pub additional_service_id: Option<i64>,
    pub usage_service_id: Option<i64>,
}

#[derive(Debug, Deserialize)]
pub struct UpdateTransactionInput {
    pub transaction_type: Option<String>,
    pub amount: Option<f64>,
    pub transaction_date: Option<DateTime<Utc>>,
    pub description: Option<String>,
    pub member_id: Option<i64>,
    pub service_id: Option<i64>,
    pub payment_method_id: Option<i64>,
    pub income_category_id: Option<i64>,
    pub payment_status: Option<String>,
    pub subscription_period_start: Option<DateTime<Utc>>,
    pub subscription_period_end: Option<DateTime<Utc>>,
    pub expense_category_id: Option<i64>,
    pub vendor: Option<String>,
    pub receipt_url: Option<String>,
    pub notes: Option<String>,
    pub reference_transaction_id: Option<i64>,
}

#[derive(Debug, Deserialize)]
pub struct TransactionListParams {
    pub transaction_type: Option<String>,
    pub start_date: Option<DateTime<Utc>>,
    pub end_date: Option<DateTime<Utc>>,
    pub member_id: Option<i64>,
    pub service_id: Option<i64>,
    pub payment_method_id: Option<i64>,
    pub income_category_id: Option<i64>,
    pub expense_category_id: Option<i64>,
    pub sort_by: Option<String>,
    pub sort_order: Option<String>,
    pub limit: Option<i64>,
    pub offset: Option<i64>,
    /// Only transactions this account recorded. Set by the backend for people who may
    /// see only their own entries; the UI never needs to send it.
    #[serde(default)]
    pub recorded_by_user_id: Option<i64>,
}

#[derive(Debug, Deserialize)]
pub struct CreatePaymentMethodInput {
    pub name: String,
    pub description: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct UpdatePaymentMethodInput {
    pub name: Option<String>,
    pub description: Option<String>,
    pub is_active: Option<bool>,
}

#[derive(Debug, Deserialize)]
pub struct CreateIncomeCategoryInput {
    pub name: String,
    pub description: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct UpdateIncomeCategoryInput {
    pub name: Option<String>,
    pub description: Option<String>,
    pub is_active: Option<bool>,
}

#[derive(Debug, Deserialize)]
pub struct CreateExpenseCategoryInput {
    pub name: String,
    pub description: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct UpdateExpenseCategoryInput {
    pub name: Option<String>,
    pub description: Option<String>,
    pub is_active: Option<bool>,
}

#[derive(Debug, thiserror::Error, Serialize)]
pub enum FinancialError {
    #[error("validation_failed: {0}")]
    Validation(String),
    #[error("not_found")]
    NotFound,
    #[error("conflict: {0}")]
    Conflict(String),
    #[error("database_error")]
    Database,
}

impl From<sqlx::Error> for FinancialError {
    fn from(e: sqlx::Error) -> Self {
        match e {
            sqlx::Error::RowNotFound => FinancialError::NotFound,
            _ => FinancialError::Database,
        }
    }
}

fn validate_transaction_input(input: &CreateTransactionInput) -> Result<(), FinancialError> {
    if !["income", "expense", "positive_return", "negative_return"].contains(&input.transaction_type.as_str()) {
        return Err(FinancialError::Validation(
            "transaction_type must be 'income', 'expense', 'positive_return', or 'negative_return'".to_string(),
        ));
    }
    
    if input.amount <= 0.0 {
        return Err(FinancialError::Validation(
            "amount must be greater than 0".to_string(),
        ));
    }
    
    if input.description.trim().is_empty() {
        return Err(FinancialError::Validation(
            "description is required".to_string(),
        ));
    }
    
    // Payment status validation only applies to income transactions
    if input.transaction_type == "income" {
        if let Some(status) = &input.payment_status {
            if !["paid", "pending", "cancelled", "refunded"].contains(&status.as_str()) {
                return Err(FinancialError::Validation(
                    "payment_status must be one of: paid, pending, cancelled, refunded".to_string(),
                ));
            }
        }
    }

    // For return transactions, reference_transaction_id must point to an existing transaction
    if input.transaction_type == "positive_return" || input.transaction_type == "negative_return" {
        match input.reference_transaction_id {
            None => {
                return Err(FinancialError::Validation(
                    "reference_transaction_id is required for return transactions".to_string(),
                ));
            }
            Some(id) => {
                if id <= 0 {
                    return Err(FinancialError::Validation(
                        "reference_transaction_id must be a positive integer".to_string(),
                    ));
                }
            }
        }
    }
    
    Ok(())
}

#[allow(dead_code)]
fn transaction_record_to_dto(rec: repo::TransactionRecord) -> TransactionDto {
    TransactionDto {
        id: rec.id,
        transaction_type: rec.transaction_type,
        amount: rec.amount,
        transaction_date: rec.transaction_date,
        description: rec.description,
        member_id: rec.member_id,
        service_id: rec.service_id,
        payment_method_id: rec.payment_method_id,
        income_category_id: rec.income_category_id,
        payment_status: rec.payment_status,
        subscription_period_start: rec.subscription_period_start,
        subscription_period_end: rec.subscription_period_end,
        expense_category_id: rec.expense_category_id,
        vendor: rec.vendor,
        receipt_url: rec.receipt_url,
        notes: rec.notes,
        reference_transaction_id: rec.reference_transaction_id,
        original_amount: rec.original_amount,
        discount_amount: rec.discount_amount,
        discount_id: rec.discount_id,
        discount_code: rec.discount_code,
        additional_service_id: rec.additional_service_id,
        usage_service_id: rec.usage_service_id,
        member_group_id: rec.member_group_id,
        created_at: rec.created_at,
        updated_at: rec.updated_at,
        // These will be populated by joins in list queries
        member_name: None,
        group_name: None,
        service_name: None,
        payment_method_name: None,
        income_category_name: None,
        expense_category_name: None,
    }
}

fn transaction_with_joins_to_dto(rec: repo::TransactionWithJoins) -> TransactionDto {
    TransactionDto {
        id: rec.id,
        transaction_type: rec.transaction_type,
        amount: rec.amount,
        transaction_date: rec.transaction_date,
        description: rec.description,
        member_id: rec.member_id,
        service_id: rec.service_id,
        payment_method_id: rec.payment_method_id,
        income_category_id: rec.income_category_id,
        payment_status: rec.payment_status,
        subscription_period_start: rec.subscription_period_start,
        subscription_period_end: rec.subscription_period_end,
        expense_category_id: rec.expense_category_id,
        vendor: rec.vendor,
        receipt_url: rec.receipt_url,
        notes: rec.notes,
        reference_transaction_id: rec.reference_transaction_id,
        original_amount: rec.original_amount,
        discount_amount: rec.discount_amount,
        discount_id: rec.discount_id,
        discount_code: rec.discount_code,
        additional_service_id: rec.additional_service_id,
        usage_service_id: rec.usage_service_id,
        member_group_id: rec.member_group_id,
        created_at: rec.created_at,
        updated_at: rec.updated_at,
        // Populate from joined data
        member_name: rec.member_name,
        group_name: rec.group_name,
        service_name: rec.service_name,
        payment_method_name: rec.payment_method_name,
        income_category_name: rec.income_category_name,
        expense_category_name: rec.expense_category_name,
    }
}

pub async fn create_transaction(
    repo_ctx: &RepositoryContext,
    input: CreateTransactionInput,
) -> Result<TransactionDto, FinancialError> {
    // Validate basic fields
    validate_transaction_input(&input)?;

    // For return transactions, ensure the referenced transaction actually exists
    if input.transaction_type == "positive_return" || input.transaction_type == "negative_return" {
        if let Some(ref_id) = input.reference_transaction_id {
            // Load the referenced transaction; map RowNotFound into a clear validation error
            let ref_tx = repo::get_transaction_by_id(&repo_ctx.pool, ref_id)
                .await
                .map_err(|_| {
                    FinancialError::Validation(format!(
                        "Referenced transaction with id {} does not exist",
                        ref_id
                    ))
                })?;

            // Enforce type pairing rules:
            // - positive_return can only reference an expense
            // - negative_return can only reference an income
            if input.transaction_type == "positive_return" && ref_tx.transaction_type != "expense" {
                return Err(FinancialError::Validation(
                    "positive_return can only reference an 'expense' transaction".to_string(),
                ));
            }
            if input.transaction_type == "negative_return" && ref_tx.transaction_type != "income" {
                return Err(FinancialError::Validation(
                    "negative_return can only reference an 'income' transaction".to_string(),
                ));
            }

            // Returns against one record can never add up to more than the record.
            let (already,): (f64,) = sqlx::query_as(
                "SELECT CAST(COALESCE(SUM(amount), 0) AS REAL) FROM \"transaction\" \
                  WHERE reference_transaction_id = ? AND transaction_type IN ('positive_return', 'negative_return')",
            )
            .bind(ref_id)
            .fetch_one(&repo_ctx.pool)
            .await?;
            let remaining = ref_tx.amount - already;
            if input.amount > remaining + 0.005 {
                return Err(FinancialError::Validation(format!(
                    "Only {:.2} ETB of this record can still be reversed ({:.2} already reversed)",
                    remaining.max(0.0),
                    already
                )));
            }
        }
    }
    
    let payment_status = input.payment_status.unwrap_or_else(|| "paid".to_string());
    
    let rec = repo::insert_transaction(
        &repo_ctx.pool,
        &input.transaction_type,
        input.amount,
        input.transaction_date,
        input.description.trim(),
        input.member_id,
        input.service_id,
        input.payment_method_id,
        input.income_category_id,
        &payment_status,
        input.subscription_period_start,
        input.subscription_period_end,
        input.expense_category_id,
        input.vendor.as_deref(),
        input.receipt_url.as_deref(),
        input.notes.as_deref(),
        input.reference_transaction_id,
        input.original_amount,
        input.discount_amount,
        input.discount_id,
        input.discount_code.as_deref(),
        input.additional_service_id,
        input.usage_service_id,
    )
    .await?;
    
    // Fetch with joins to get the name fields
    let rec_with_joins = repo::get_transaction_by_id_with_joins(&repo_ctx.pool, rec.id).await?;
    
    // Mark for sync
    let _ = crate::service::sync::mark_for_sync(&repo_ctx.pool, "transaction", rec.id).await;
    
    Ok(transaction_with_joins_to_dto(rec_with_joins))
}

/// Books every payment of one desk action, or none of them.
///
/// A charge that comes to nothing (a full discount) has nothing to record and is
/// skipped, as the ledger only holds positive amounts. If any payment cannot be saved,
/// the ones already saved for this action are taken back out and the error returned,
/// so the caller can undo the change the payment was for.
pub async fn book_payments(
    repo_ctx: &RepositoryContext,
    inputs: Vec<CreateTransactionInput>,
) -> Result<Vec<TransactionDto>, FinancialError> {
    let mut booked: Vec<TransactionDto> = Vec::new();
    for input in inputs.into_iter().filter(|i| i.amount > 0.0) {
        match create_transaction(repo_ctx, input).await {
            Ok(t) => booked.push(t),
            Err(e) => {
                for t in &booked {
                    let _ = repo::delete_transaction(&repo_ctx.pool, t.id).await;
                }
                return Err(e);
            }
        }
    }
    Ok(booked)
}

/// What the desk sees when a payment could not be saved and the action was undone.
pub fn payment_failed_message(e: &FinancialError) -> String {
    let why = match e {
        FinancialError::Validation(m) | FinancialError::Conflict(m) => m.clone(),
        FinancialError::NotFound => "a record it refers to no longer exists".to_string(),
        FinancialError::Database => "the database refused it".to_string(),
    };
    format!("The payment could not be recorded ({}), so nothing was changed. Please try again.", why)
}

pub async fn get_transaction(
    repo_ctx: &RepositoryContext,
    id: i64,
) -> Result<TransactionDto, FinancialError> {
    let rec = repo::get_transaction_by_id_with_joins(&repo_ctx.pool, id).await?;
    Ok(transaction_with_joins_to_dto(rec))
}

/// The returns (refunds) recorded against one income or expense, oldest first.
pub async fn list_returns_for(
    repo_ctx: &RepositoryContext,
    id: i64,
) -> Result<Vec<TransactionDto>, FinancialError> {
    let ids: Vec<(i64,)> = sqlx::query_as(
        "SELECT id FROM \"transaction\" \
          WHERE reference_transaction_id = ? AND transaction_type IN ('positive_return', 'negative_return') \
          ORDER BY transaction_date ASC, id ASC",
    )
    .bind(id)
    .fetch_all(&repo_ctx.pool)
    .await?;
    let mut out = Vec::with_capacity(ids.len());
    for (rid,) in ids {
        let rec = repo::get_transaction_by_id_with_joins(&repo_ctx.pool, rid).await?;
        out.push(transaction_with_joins_to_dto(rec));
    }
    Ok(out)
}

/// Whether a reversal can be undone from the Finance page, and what undid it if it was.
#[derive(Debug, Serialize)]
pub struct ReversalUndoDto {
    pub can_undo: bool,
    pub why_not: Option<String>,
    pub undone_by: Option<TransactionDto>,
}

/// Only a reversal recorded by hand can be undone. The refund of a plan change or a
/// cancelled renewal, or a voided stock report, moved more than money, so putting the
/// money back alone would leave the rest changed.
pub async fn reversal_undo(repo_ctx: &RepositoryContext, id: i64) -> Result<ReversalUndoDto, FinancialError> {
    let reversal = get_transaction(repo_ctx, id).await?;
    if !["positive_return", "negative_return"].contains(&reversal.transaction_type.as_str()) {
        return Err(FinancialError::Validation("Only a reversal can be undone".to_string()));
    }
    let undone: Option<(i64,)> = sqlx::query_as(
        "SELECT id FROM \"transaction\" \
          WHERE reference_transaction_id = ? AND transaction_type IN ('income', 'expense') LIMIT 1",
    )
    .bind(id)
    .fetch_optional(&repo_ctx.pool)
    .await?;
    if let Some((undo_id,)) = undone {
        return Ok(ReversalUndoDto {
            can_undo: false,
            why_not: Some("This reversal was already undone".to_string()),
            undone_by: Some(get_transaction(repo_ctx, undo_id).await?),
        });
    }
    let refused = |why: &str| {
        Ok(ReversalUndoDto { can_undo: false, why_not: Some(why.to_string()), undone_by: None })
    };
    // The record it reversed, and whether either belongs to a stock report.
    let original: Option<(i64, bool)> = sqlx::query_as(
        "SELECT o.id, (o.stock_count_id IS NOT NULL OR r.stock_count_id IS NOT NULL) \
           FROM \"transaction\" r JOIN \"transaction\" o ON o.id = r.reference_transaction_id WHERE r.id = ?",
    )
    .bind(id)
    .fetch_optional(&repo_ctx.pool)
    .await?;
    let Some((original_id, inventory)) = original else {
        return refused("The record this reversed no longer exists");
    };
    if inventory {
        return refused("This belongs to an inventory stock report, so it can't be undone here");
    }
    // What the reverse form writes; every automatic refund words it differently.
    let by_hand = ["Reversal", "Partial reversal"]
        .iter()
        .any(|p| reversal.description.starts_with(&format!("{} of #{}:", p, original_id)));
    if !by_hand {
        return refused("This refund came from a plan change or a cancelled renewal, so it can't be undone here");
    }
    Ok(ReversalUndoDto { can_undo: true, why_not: None, undone_by: None })
}

/// Undoes a reversal recorded by mistake: books the same amount again, as the kind of
/// record that was reversed and linked to the reversal. Nothing is erased. It takes the
/// reversal's date and payment method, so it cancels it exactly wherever it was counted.
///
/// The discount and the period stay with the original only, which still carries them.
pub async fn undo_reversal(repo_ctx: &RepositoryContext, id: i64, reason: &str) -> Result<TransactionDto, FinancialError> {
    let reason = reason.trim();
    if reason.is_empty() {
        return Err(FinancialError::Validation("Say why this reversal is being undone".to_string()));
    }
    if reason.chars().count() > MAX_CORRECTION_REASON {
        return Err(FinancialError::Validation(format!(
            "Keep the reason under {} characters",
            MAX_CORRECTION_REASON
        )));
    }
    let state = reversal_undo(repo_ctx, id).await?;
    if !state.can_undo {
        return Err(FinancialError::Conflict(
            state.why_not.unwrap_or_else(|| "This reversal can't be undone".to_string()),
        ));
    }
    // The last condition keeps two clicks from putting the money back twice.
    let mut tx = repo_ctx.pool.begin().await?;
    let done = sqlx::query(
        "INSERT INTO \"transaction\" (transaction_type, amount, transaction_date, description, member_id, \
                service_id, payment_method_id, income_category_id, payment_status, expense_category_id, vendor, \
                notes, reference_transaction_id, additional_service_id, usage_service_id, member_group_id) \
         SELECT o.transaction_type, r.amount, r.transaction_date, 'Undo of reversal #' || r.id || ': ' || o.description, \
                o.member_id, o.service_id, r.payment_method_id, o.income_category_id, o.payment_status, \
                o.expense_category_id, o.vendor, ?, r.id, o.additional_service_id, o.usage_service_id, o.member_group_id \
           FROM \"transaction\" r JOIN \"transaction\" o ON o.id = r.reference_transaction_id \
          WHERE r.id = ? \
            AND NOT EXISTS (SELECT 1 FROM \"transaction\" u \
                             WHERE u.reference_transaction_id = r.id AND u.transaction_type IN ('income', 'expense'))",
    )
    .bind(reason)
    .bind(id)
    .execute(&mut *tx)
    .await?;
    if done.rows_affected() == 0 {
        return Err(FinancialError::Conflict("This reversal was already undone".to_string()));
    }
    let new_id = done.last_insert_rowid();
    tx.commit().await?;
    let _ = crate::service::sync::mark_for_sync(&repo_ctx.pool, "transaction", new_id).await;
    get_transaction(repo_ctx, new_id).await
}

pub async fn list_transactions(
    repo_ctx: &RepositoryContext,
    params: TransactionListParams,
) -> Result<Vec<TransactionDto>, FinancialError> {
    let recs = repo::list_transactions(
        &repo_ctx.pool,
        params.transaction_type.as_deref(),
        params.start_date,
        params.end_date,
        params.member_id,
        params.service_id,
        params.payment_method_id,
        params.income_category_id,
        params.expense_category_id,
        params.sort_by.as_deref(),
        params.sort_order.as_deref(),
        params.limit,
        params.offset,
        params.recorded_by_user_id,
    )
    .await?;
    
    Ok(recs.into_iter().map(transaction_with_joins_to_dto).collect())
}

/// Income booked by an inventory stock report moves with the stock it was for. Editing
/// or deleting it here would leave the stock sold and the money gone; the report is
/// voided instead, which reverses both.
async fn refuse_if_inventory(repo_ctx: &RepositoryContext, id: i64) -> Result<(), FinancialError> {
    let linked: Option<Option<i64>> = sqlx::query_scalar("SELECT stock_count_id FROM \"transaction\" WHERE id = ?")
        .bind(id)
        .fetch_optional(&repo_ctx.pool)
        .await?;
    if linked.flatten().is_some() {
        return Err(FinancialError::Validation(
            "This record belongs to an inventory stock report. Void the report in Inventory instead.".to_string(),
        ));
    }
    Ok(())
}

pub async fn update_transaction(
    repo_ctx: &RepositoryContext,
    id: i64,
    input: UpdateTransactionInput,
) -> Result<TransactionDto, FinancialError> {
    refuse_if_inventory(repo_ctx, id).await?;
    // Validate if transaction_type is being updated
    if let Some(ref tt) = input.transaction_type {
        if !["income", "expense", "positive_return", "negative_return"].contains(&tt.as_str()) {
            return Err(FinancialError::Validation(
                "transaction_type must be 'income', 'expense', 'positive_return', or 'negative_return'".to_string(),
            ));
        }
    }
    
    if let Some(amount) = input.amount {
        if amount <= 0.0 {
            return Err(FinancialError::Validation(
                "amount must be greater than 0".to_string(),
            ));
        }
    }
    
    repo::update_transaction(
        &repo_ctx.pool,
        id,
        input.transaction_type.as_deref(),
        input.amount,
        input.transaction_date,
        input.description.as_deref().map(|d| d.trim()),
        input.member_id,
        input.service_id,
        input.payment_method_id,
        input.income_category_id,
        input.payment_status.as_deref(),
        input.subscription_period_start,
        input.subscription_period_end,
        input.expense_category_id,
        input.vendor.as_deref(),
        input.receipt_url.as_deref(),
        input.notes.as_deref(),
        input.reference_transaction_id,
    )
    .await?;
    
    // Fetch with joins to get the name fields
    let rec = repo::get_transaction_by_id_with_joins(&repo_ctx.pool, id).await?;
    
    // Mark for sync
    let _ = crate::service::sync::mark_for_sync(&repo_ctx.pool, "transaction", id).await;
    
    Ok(transaction_with_joins_to_dto(rec))
}

/// The details of a record that can be put right without touching the money: how it
/// was paid, what it counts as, and what it says. The amount and date never change
/// here; a wrong amount or date is reversed and recorded again.
#[derive(Debug, Deserialize)]
pub struct CorrectDetailsInput {
    #[serde(default)]
    pub payment_method_id: Option<i64>,
    #[serde(default)]
    pub income_category_id: Option<i64>,
    #[serde(default)]
    pub expense_category_id: Option<i64>,
    #[serde(default)]
    pub description: Option<String>,
    #[serde(default)]
    pub vendor: Option<String>,
    /// Why, kept on the record as a note.
    pub reason: String,
}

/// Longest reason accepted, so the note it becomes stays within a note's limit.
pub const MAX_CORRECTION_REASON: usize = 500;

/// Corrects a record's details and says what changed, for the note and the log.
/// Returns the record as it is now and a one-line description of the changes.
pub async fn correct_details(
    repo_ctx: &RepositoryContext,
    id: i64,
    input: CorrectDetailsInput,
) -> Result<(TransactionDto, String), FinancialError> {
    refuse_if_inventory(repo_ctx, id).await?;
    let reason = input.reason.trim();
    if reason.is_empty() {
        return Err(FinancialError::Validation("Say why this record is being corrected".to_string()));
    }
    if reason.chars().count() > MAX_CORRECTION_REASON {
        return Err(FinancialError::Validation(format!(
            "Keep the reason under {} characters",
            MAX_CORRECTION_REASON
        )));
    }
    let before = get_transaction(repo_ctx, id).await?;
    let is_income_side = matches!(before.transaction_type.as_str(), "income" | "negative_return");

    // Only what actually differs is written.
    let method = input.payment_method_id.filter(|m| Some(*m) != before.payment_method_id);
    let income_cat = input.income_category_id.filter(|c| Some(*c) != before.income_category_id);
    let expense_cat = input.expense_category_id.filter(|c| Some(*c) != before.expense_category_id);
    let description = input
        .description
        .as_deref()
        .map(str::trim)
        .filter(|d| !d.is_empty() && *d != before.description.trim());
    let vendor = input
        .vendor
        .as_deref()
        .map(str::trim)
        .filter(|v| !v.is_empty() && Some(*v) != before.vendor.as_deref().map(str::trim));

    if income_cat.is_some() && !is_income_side {
        return Err(FinancialError::Validation("An income category only goes on income".to_string()));
    }
    if expense_cat.is_some() && is_income_side {
        return Err(FinancialError::Validation("An expense category only goes on expenses".to_string()));
    }
    if let Some(m) = method {
        let exists: bool = sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM payment_method WHERE id = ?)")
            .bind(m)
            .fetch_one(&repo_ctx.pool)
            .await?;
        if !exists {
            return Err(FinancialError::Validation("That payment method no longer exists".to_string()));
        }
    }
    for (cat, table) in [(income_cat, "income_category"), (expense_cat, "expense_category")] {
        if let Some(c) = cat {
            let exists: bool = sqlx::query_scalar(&format!("SELECT EXISTS(SELECT 1 FROM {} WHERE id = ?)", table))
                .bind(c)
                .fetch_one(&repo_ctx.pool)
                .await?;
            if !exists {
                return Err(FinancialError::Validation("That category no longer exists".to_string()));
            }
        }
    }
    if method.is_none() && income_cat.is_none() && expense_cat.is_none() && description.is_none() && vendor.is_none() {
        return Err(FinancialError::Validation("Nothing was changed".to_string()));
    }

    repo::update_transaction(
        &repo_ctx.pool,
        id,
        None,
        None,
        None,
        description,
        None,
        None,
        method,
        income_cat,
        None,
        None,
        None,
        expense_cat,
        vendor,
        None,
        None,
        None,
    )
    .await?;
    let _ = crate::service::sync::mark_for_sync(&repo_ctx.pool, "transaction", id).await;
    let after = get_transaction(repo_ctx, id).await?;

    let show = |v: Option<&str>| v.filter(|s| !s.is_empty()).unwrap_or("none").to_string();
    let mut changes = Vec::new();
    if method.is_some() {
        changes.push(format!(
            "payment method {} → {}",
            show(before.payment_method_name.as_deref()),
            show(after.payment_method_name.as_deref())
        ));
    }
    if income_cat.is_some() {
        changes.push(format!(
            "category {} → {}",
            show(before.income_category_name.as_deref()),
            show(after.income_category_name.as_deref())
        ));
    }
    if expense_cat.is_some() {
        changes.push(format!(
            "category {} → {}",
            show(before.expense_category_name.as_deref()),
            show(after.expense_category_name.as_deref())
        ));
    }
    if description.is_some() {
        changes.push(format!("description \"{}\" → \"{}\"", before.description.trim(), after.description.trim()));
    }
    if vendor.is_some() {
        changes.push(format!(
            "vendor {} → {}",
            show(before.vendor.as_deref()),
            show(after.vendor.as_deref())
        ));
    }
    Ok((after, changes.join("; ")))
}

pub async fn delete_transaction(
    repo_ctx: &RepositoryContext,
    id: i64,
) -> Result<(), FinancialError> {
    refuse_if_inventory(repo_ctx, id).await?;
    let affected = repo::delete_transaction(&repo_ctx.pool, id).await?;
    if affected == 0 {
        return Err(FinancialError::NotFound);
    }
    Ok(())
}

// Payment Method operations
pub async fn list_payment_methods(
    repo_ctx: &RepositoryContext,
    include_inactive: bool,
) -> Result<Vec<PaymentMethodDto>, FinancialError> {
    let recs = repo::list_payment_methods(&repo_ctx.pool, include_inactive).await?;
    Ok(recs
        .into_iter()
        .map(|r| PaymentMethodDto {
            id: r.id,
            name: r.name,
            description: r.description,
            is_active: r.is_active != 0,
            created_at: r.created_at,
            updated_at: r.updated_at,
        })
        .collect())
}

pub async fn create_payment_method(
    repo_ctx: &RepositoryContext,
    input: CreatePaymentMethodInput,
) -> Result<PaymentMethodDto, FinancialError> {
    if input.name.trim().is_empty() {
        return Err(FinancialError::Validation("name is required".to_string()));
    }
    
    let rec = repo::insert_payment_method(
        &repo_ctx.pool,
        input.name.trim(),
        input.description.as_deref().map(|d| d.trim()),
    )
    .await?;
    
    Ok(PaymentMethodDto {
        id: rec.id,
        name: rec.name,
        description: rec.description,
        is_active: rec.is_active != 0,
        created_at: rec.created_at,
        updated_at: rec.updated_at,
    })
}

pub async fn update_payment_method(
    repo_ctx: &RepositoryContext,
    id: i64,
    input: UpdatePaymentMethodInput,
) -> Result<PaymentMethodDto, FinancialError> {
    if let Some(ref name) = input.name {
        if name.trim().is_empty() {
            return Err(FinancialError::Validation("name cannot be empty".to_string()));
        }
    }
    
    let rec = repo::update_payment_method(
        &repo_ctx.pool,
        id,
        input.name.as_deref().map(|n| n.trim()),
        input.description.as_deref().map(|d| d.trim()),
        input.is_active.map(|ia| if ia { 1 } else { 0 }),
    )
    .await?;
    
    Ok(PaymentMethodDto {
        id: rec.id,
        name: rec.name,
        description: rec.description,
        is_active: rec.is_active != 0,
        created_at: rec.created_at,
        updated_at: rec.updated_at,
    })
}

pub async fn delete_payment_method(
    repo_ctx: &RepositoryContext,
    id: i64,
) -> Result<(), FinancialError> {
    let in_use = repo::count_transactions_with_payment_method(&repo_ctx.pool, id).await?;
    if in_use > 0 {
        return Err(FinancialError::Conflict(
            "Payment method is used by existing transactions".to_string(),
        ));
    }
    let affected = repo::delete_payment_method(&repo_ctx.pool, id).await?;
    if affected == 0 {
        return Err(FinancialError::NotFound);
    }
    Ok(())
}

// Income Category operations
pub async fn list_income_categories(
    repo_ctx: &RepositoryContext,
    include_inactive: bool,
) -> Result<Vec<IncomeCategoryDto>, FinancialError> {
    let recs = repo::list_income_categories(&repo_ctx.pool, include_inactive).await?;
    Ok(recs
        .into_iter()
        .map(|r| IncomeCategoryDto {
            id: r.id,
            name: r.name,
            description: r.description,
            is_active: r.is_active != 0,
            created_at: r.created_at,
            updated_at: r.updated_at,
        })
        .collect())
}

pub async fn create_income_category(
    repo_ctx: &RepositoryContext,
    input: CreateIncomeCategoryInput,
) -> Result<IncomeCategoryDto, FinancialError> {
    if input.name.trim().is_empty() {
        return Err(FinancialError::Validation("name is required".to_string()));
    }
    
    let rec = repo::insert_income_category(
        &repo_ctx.pool,
        input.name.trim(),
        input.description.as_deref().map(|d| d.trim()),
    )
    .await?;
    
    Ok(IncomeCategoryDto {
        id: rec.id,
        name: rec.name,
        description: rec.description,
        is_active: rec.is_active != 0,
        created_at: rec.created_at,
        updated_at: rec.updated_at,
    })
}

pub async fn update_income_category(
    repo_ctx: &RepositoryContext,
    id: i64,
    input: UpdateIncomeCategoryInput,
) -> Result<IncomeCategoryDto, FinancialError> {
    if let Some(ref name) = input.name {
        if name.trim().is_empty() {
            return Err(FinancialError::Validation("name cannot be empty".to_string()));
        }
    }
    
    let rec = repo::update_income_category(
        &repo_ctx.pool,
        id,
        input.name.as_deref().map(|n| n.trim()),
        input.description.as_deref().map(|d| d.trim()),
        input.is_active.map(|ia| if ia { 1 } else { 0 }),
    )
    .await?;
    
    Ok(IncomeCategoryDto {
        id: rec.id,
        name: rec.name,
        description: rec.description,
        is_active: rec.is_active != 0,
        created_at: rec.created_at,
        updated_at: rec.updated_at,
    })
}

pub async fn delete_income_category(
    repo_ctx: &RepositoryContext,
    id: i64,
) -> Result<(), FinancialError> {
    let in_use = repo::count_transactions_with_income_category(&repo_ctx.pool, id).await?;
    if in_use > 0 {
        return Err(FinancialError::Conflict(
            "Income category is used by existing transactions".to_string(),
        ));
    }
    let affected = repo::delete_income_category(&repo_ctx.pool, id).await?;
    if affected == 0 {
        return Err(FinancialError::NotFound);
    }
    Ok(())
}

// Expense Category operations
pub async fn list_expense_categories(
    repo_ctx: &RepositoryContext,
    include_inactive: bool,
) -> Result<Vec<ExpenseCategoryDto>, FinancialError> {
    let recs = repo::list_expense_categories(&repo_ctx.pool, include_inactive).await?;
    Ok(recs
        .into_iter()
        .map(|r| ExpenseCategoryDto {
            id: r.id,
            name: r.name,
            description: r.description,
            is_active: r.is_active != 0,
            created_at: r.created_at,
            updated_at: r.updated_at,
        })
        .collect())
}

pub async fn create_expense_category(
    repo_ctx: &RepositoryContext,
    input: CreateExpenseCategoryInput,
) -> Result<ExpenseCategoryDto, FinancialError> {
    if input.name.trim().is_empty() {
        return Err(FinancialError::Validation("name is required".to_string()));
    }
    
    let rec = repo::insert_expense_category(
        &repo_ctx.pool,
        input.name.trim(),
        input.description.as_deref().map(|d| d.trim()),
    )
    .await?;
    
    Ok(ExpenseCategoryDto {
        id: rec.id,
        name: rec.name,
        description: rec.description,
        is_active: rec.is_active != 0,
        created_at: rec.created_at,
        updated_at: rec.updated_at,
    })
}

pub async fn update_expense_category(
    repo_ctx: &RepositoryContext,
    id: i64,
    input: UpdateExpenseCategoryInput,
) -> Result<ExpenseCategoryDto, FinancialError> {
    if let Some(ref name) = input.name {
        if name.trim().is_empty() {
            return Err(FinancialError::Validation("name cannot be empty".to_string()));
        }
    }
    
    let rec = repo::update_expense_category(
        &repo_ctx.pool,
        id,
        input.name.as_deref().map(|n| n.trim()),
        input.description.as_deref().map(|d| d.trim()),
        input.is_active.map(|ia| if ia { 1 } else { 0 }),
    )
    .await?;
    
    Ok(ExpenseCategoryDto {
        id: rec.id,
        name: rec.name,
        description: rec.description,
        is_active: rec.is_active != 0,
        created_at: rec.created_at,
        updated_at: rec.updated_at,
    })
}

pub async fn delete_expense_category(
    repo_ctx: &RepositoryContext,
    id: i64,
) -> Result<(), FinancialError> {
    let in_use = repo::count_transactions_with_expense_category(&repo_ctx.pool, id).await?;
    if in_use > 0 {
        return Err(FinancialError::Conflict(
            "Expense category is used by existing transactions".to_string(),
        ));
    }
    let affected = repo::delete_expense_category(&repo_ctx.pool, id).await?;
    if affected == 0 {
        return Err(FinancialError::NotFound);
    }
    Ok(())
}

pub async fn get_revenue_summary(
    repo_ctx: &RepositoryContext,
    start_date: DateTime<Utc>,
    end_date: DateTime<Utc>,
) -> Result<RevenueSummaryDto, FinancialError> {
    let (total, by_service, by_method) =
        repo::get_revenue_summary(&repo_ctx.pool, start_date, end_date).await?;
    
    Ok(RevenueSummaryDto {
        total_revenue: total,
        revenue_by_service: by_service
            .into_iter()
            .map(|(name, revenue)| ServiceRevenue {
                service_name: name,
                revenue,
            })
            .collect(),
        payment_method_breakdown: by_method
            .into_iter()
            .map(|(name, count, total)| PaymentMethodBreakdown {
                method_name: name,
                count,
                total,
            })
            .collect(),
    })
}

pub async fn get_payment_status(
    repo_ctx: &RepositoryContext,
    member_id: i64,
    subscription_start: DateTime<Utc>,
    subscription_end: DateTime<Utc>,
) -> Result<PaymentStatusDto, FinancialError> {
    let (expected, paid, status) = repo::get_payment_status_for_member(
        &repo_ctx.pool,
        member_id,
        subscription_start,
        subscription_end,
    )
    .await?;
    
    Ok(PaymentStatusDto {
        expected_amount: expected,
        paid_amount: paid,
        status,
    })
}




