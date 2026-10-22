use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use crate::repository::{self, RepositoryContext};

// ---------------------------------------------------------------------------
// DTOs
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FinanceCutTargetDto {
    pub target_type: String, // "membership" | "addon" | "drop_in"
    pub target_id: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FinanceCutDto {
    pub id: i64,
    pub name: String,
    pub description: Option<String>,
    pub cut_type: String, // "percentage" | "flat"
    pub value: f64,
    pub applies_to_all: bool,
    pub is_active: bool,
    pub targets: Vec<FinanceCutTargetDto>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CreateFinanceCutInput {
    pub name: String,
    pub description: Option<String>,
    pub cut_type: String, // "percentage" | "flat"
    pub value: f64,
    pub applies_to_all: bool,
    pub is_active: Option<bool>,
    pub targets: Option<Vec<FinanceCutTargetDto>>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UpdateFinanceCutInput {
    pub name: String,
    pub description: Option<String>,
    pub cut_type: String,
    pub value: f64,
    pub applies_to_all: bool,
    pub is_active: bool,
    pub targets: Option<Vec<FinanceCutTargetDto>>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppliedCutDto {
    pub cut_id: i64,
    pub cut_name: String,
    pub cut_type: String,
    pub cut_value: f64,
    pub deduction_amount: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TransactionCutsBreakdownDto {
    pub gross_amount: f64,
    pub applied_cuts: Vec<AppliedCutDto>,
    pub total_cuts: f64,
    pub net_amount: f64,
}

// ---------------------------------------------------------------------------
// Errors
// ---------------------------------------------------------------------------

#[derive(Debug, thiserror::Error)]
pub enum FinanceCutError {
    #[error("Cut name cannot be empty")]
    InvalidName,

    #[error("Invalid cut value: {0}")]
    InvalidValue(String),

    #[error("Finance cut #{0} not found")]
    NotFound(i64),

    #[error("Database error: {0}")]
    Database(#[from] sqlx::Error),
}

// ---------------------------------------------------------------------------
// Service Functions
// ---------------------------------------------------------------------------

pub async fn list_cuts(
    repo_ctx: &RepositoryContext,
) -> Result<Vec<FinanceCutDto>, FinanceCutError> {
    let records = repository::finance_cut::list_cuts(&repo_ctx.pool).await?;
    let cut_ids: Vec<i64> = records.iter().map(|r| r.id).collect();
    let all_targets = repository::finance_cut::get_all_targets_for_cuts(&repo_ctx.pool, &cut_ids).await?;

    let dtos = records
        .into_iter()
        .map(|r| {
            let targets = all_targets
                .iter()
                .filter(|t| t.cut_id == r.id)
                .map(|t| FinanceCutTargetDto {
                    target_type: t.target_type.clone(),
                    target_id: t.target_id,
                })
                .collect();

            FinanceCutDto {
                id: r.id,
                name: r.name,
                description: r.description,
                cut_type: r.cut_type,
                value: r.value,
                applies_to_all: r.applies_to_all == 1,
                is_active: r.is_active == 1,
                targets,
                created_at: r.created_at,
                updated_at: r.updated_at,
            }
        })
        .collect();

    Ok(dtos)
}

pub async fn list_active_cuts(
    repo_ctx: &RepositoryContext,
) -> Result<Vec<FinanceCutDto>, FinanceCutError> {
    let records = repository::finance_cut::list_active_cuts(&repo_ctx.pool).await?;
    let cut_ids: Vec<i64> = records.iter().map(|r| r.id).collect();
    let all_targets = repository::finance_cut::get_all_targets_for_cuts(&repo_ctx.pool, &cut_ids).await?;

    let dtos = records
        .into_iter()
        .map(|r| {
            let targets = all_targets
                .iter()
                .filter(|t| t.cut_id == r.id)
                .map(|t| FinanceCutTargetDto {
                    target_type: t.target_type.clone(),
                    target_id: t.target_id,
                })
                .collect();

            FinanceCutDto {
                id: r.id,
                name: r.name,
                description: r.description,
                cut_type: r.cut_type,
                value: r.value,
                applies_to_all: r.applies_to_all == 1,
                is_active: r.is_active == 1,
                targets,
                created_at: r.created_at,
                updated_at: r.updated_at,
            }
        })
        .collect();

    Ok(dtos)
}

pub async fn get_cut_by_id(
    repo_ctx: &RepositoryContext,
    id: i64,
) -> Result<FinanceCutDto, FinanceCutError> {
    let r = repository::finance_cut::get_cut_by_id(&repo_ctx.pool, id)
        .await?
        .ok_or(FinanceCutError::NotFound(id))?;

    let targets_rec = repository::finance_cut::get_targets_for_cut(&repo_ctx.pool, id).await?;
    let targets = targets_rec
        .into_iter()
        .map(|t| FinanceCutTargetDto {
            target_type: t.target_type,
            target_id: t.target_id,
        })
        .collect();

    Ok(FinanceCutDto {
        id: r.id,
        name: r.name,
        description: r.description,
        cut_type: r.cut_type,
        value: r.value,
        applies_to_all: r.applies_to_all == 1,
        is_active: r.is_active == 1,
        targets,
        created_at: r.created_at,
        updated_at: r.updated_at,
    })
}

pub async fn create_cut(
    repo_ctx: &RepositoryContext,
    input: CreateFinanceCutInput,
) -> Result<FinanceCutDto, FinanceCutError> {
    let name = input.name.trim();
    if name.is_empty() {
        return Err(FinanceCutError::InvalidName);
    }

    let cut_type = input.cut_type.trim().to_lowercase();
    if cut_type != "percentage" && cut_type != "flat" {
        return Err(FinanceCutError::InvalidValue(format!("Invalid cut type: '{}'", cut_type)));
    }

    if input.value <= 0.0 {
        return Err(FinanceCutError::InvalidValue("Value must be greater than 0".into()));
    }
    if cut_type == "percentage" && input.value > 100.0 {
        return Err(FinanceCutError::InvalidValue("Percentage cannot exceed 100%".into()));
    }

    let is_active = input.is_active.unwrap_or(true);

    let id = repository::finance_cut::create_cut(
        &repo_ctx.pool,
        name,
        input.description.as_deref().map(|s| s.trim()),
        &cut_type,
        input.value,
        input.applies_to_all,
        is_active,
    )
    .await?;

    if !input.applies_to_all {
        if let Some(targets) = input.targets {
            let target_tuples: Vec<(String, i64)> = targets
                .into_iter()
                .map(|t| (t.target_type, t.target_id))
                .collect();
            repository::finance_cut::set_cut_targets(&repo_ctx.pool, id, &target_tuples).await?;
        }
    }

    get_cut_by_id(repo_ctx, id).await
}

pub async fn update_cut(
    repo_ctx: &RepositoryContext,
    id: i64,
    input: UpdateFinanceCutInput,
) -> Result<FinanceCutDto, FinanceCutError> {
    let name = input.name.trim();
    if name.is_empty() {
        return Err(FinanceCutError::InvalidName);
    }

    let cut_type = input.cut_type.trim().to_lowercase();
    if cut_type != "percentage" && cut_type != "flat" {
        return Err(FinanceCutError::InvalidValue(format!("Invalid cut type: '{}'", cut_type)));
    }

    if input.value <= 0.0 {
        return Err(FinanceCutError::InvalidValue("Value must be greater than 0".into()));
    }
    if cut_type == "percentage" && input.value > 100.0 {
        return Err(FinanceCutError::InvalidValue("Percentage cannot exceed 100%".into()));
    }

    repository::finance_cut::update_cut(
        &repo_ctx.pool,
        id,
        name,
        input.description.as_deref().map(|s| s.trim()),
        &cut_type,
        input.value,
        input.applies_to_all,
        input.is_active,
    )
    .await?;

    if !input.applies_to_all {
        let targets = input.targets.unwrap_or_default();
        let target_tuples: Vec<(String, i64)> = targets
            .into_iter()
            .map(|t| (t.target_type, t.target_id))
            .collect();
        repository::finance_cut::set_cut_targets(&repo_ctx.pool, id, &target_tuples).await?;
    } else {
        repository::finance_cut::set_cut_targets(&repo_ctx.pool, id, &[]).await?;
    }

    get_cut_by_id(repo_ctx, id).await
}

pub async fn toggle_cut_active(
    repo_ctx: &RepositoryContext,
    id: i64,
) -> Result<bool, FinanceCutError> {
    let new_state = repository::finance_cut::toggle_cut_active(&repo_ctx.pool, id).await?;
    Ok(new_state)
}

pub async fn delete_cut(
    repo_ctx: &RepositoryContext,
    id: i64,
) -> Result<(), FinanceCutError> {
    repository::finance_cut::delete_cut(&repo_ctx.pool, id).await?;
    Ok(())
}

// ---------------------------------------------------------------------------
// Calculation Engine
// ---------------------------------------------------------------------------

pub fn calculate_transaction_cuts(
    gross_amount: f64,
    service_id: Option<i64>,
    additional_service_id: Option<i64>,
    usage_service_id: Option<i64>,
    active_cuts: &[FinanceCutDto],
) -> TransactionCutsBreakdownDto {
    if gross_amount <= 0.0 || active_cuts.is_empty() {
        return TransactionCutsBreakdownDto {
            gross_amount,
            applied_cuts: vec![],
            total_cuts: 0.0,
            net_amount: gross_amount,
        };
    }

    let mut applied = Vec::new();
    let mut total_cuts = 0.0;

    for cut in active_cuts {
        if !cut.is_active {
            continue;
        }

        let is_applicable = if cut.applies_to_all {
            true
        } else {
            cut.targets.iter().any(|t| {
                match t.target_type.as_str() {
                    "membership" => service_id == Some(t.target_id),
                    "addon" => additional_service_id == Some(t.target_id),
                    "drop_in" => usage_service_id == Some(t.target_id),
                    _ => false,
                }
            })
        };

        if is_applicable {
            let deduction = if cut.cut_type == "percentage" {
                (gross_amount * (cut.value / 100.0) * 100.0).round() / 100.0
            } else {
                cut.value.min(gross_amount)
            };

            total_cuts += deduction;
            applied.push(AppliedCutDto {
                cut_id: cut.id,
                cut_name: cut.name.clone(),
                cut_type: cut.cut_type.clone(),
                cut_value: cut.value,
                deduction_amount: deduction,
            });
        }
    }

    let total_cuts_rounded = (total_cuts * 100.0).round() / 100.0;
    let net_amount = (gross_amount - total_cuts_rounded).max(0.0);

    TransactionCutsBreakdownDto {
        gross_amount,
        applied_cuts: applied,
        total_cuts: total_cuts_rounded,
        net_amount: (net_amount * 100.0).round() / 100.0,
    }
}
