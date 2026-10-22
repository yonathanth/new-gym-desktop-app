use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

use crate::repository::{
    financial as financial_repo,
    reports as reports_repo,
    service as service_repo,
    RepositoryContext,
};

#[derive(Debug, Deserialize)]
pub struct ReportSegmentInput {
    pub label: String,
    pub start_date: DateTime<Utc>,
    pub end_date: DateTime<Utc>,
}

#[derive(Debug, Serialize, Clone)]
pub struct ReportColumnDto {
    pub key: String,
    pub label: String,
}

#[derive(Debug, Serialize, Clone)]
pub struct ReportRowDto {
    pub payment_method_id: Option<i64>,
    pub label: String,
}

#[derive(Debug, Serialize)]
pub struct ReportTableDto {
    pub label: String,
    pub start_date: DateTime<Utc>,
    pub end_date: DateTime<Utc>,
    pub columns: Vec<ReportColumnDto>,
    pub rows: Vec<ReportRowDto>,
    pub values: Vec<Vec<f64>>, // rows x cols
    pub row_totals: Vec<f64>,
    pub col_totals: Vec<f64>,
    pub grand_total: f64,
}

#[derive(Debug, thiserror::Error, Serialize)]
pub enum ReportsError {
    #[error("validation_failed: {0}")]
    Validation(String),
    #[error("database_error")]
    Database,
}

impl From<sqlx::Error> for ReportsError {
    fn from(_: sqlx::Error) -> Self {
        ReportsError::Database
    }
}

fn normalize_name(s: &str) -> String {
    s.trim().to_ascii_lowercase()
}

pub async fn build_financial_reports(
    repo_ctx: &RepositoryContext,
    segments: Vec<ReportSegmentInput>,
) -> Result<Vec<ReportTableDto>, ReportsError> {
    if segments.is_empty() {
        return Err(ReportsError::Validation("segments cannot be empty".into()));
    }

    // Lookup tables used to build consistent column/row headers.
    let include_inactive = true; // include disabled items so reports remain stable
    let payment_methods =
        financial_repo::list_payment_methods(&repo_ctx.pool, include_inactive).await?;
    let income_categories =
        financial_repo::list_income_categories(&repo_ctx.pool, include_inactive).await?;
    let expense_categories =
        financial_repo::list_expense_categories(&repo_ctx.pool, include_inactive).await?;
    let services = service_repo::list_services(&repo_ctx.pool, None, None).await?;

    let subscription_category_id = income_categories
        .iter()
        .find(|c| normalize_name(&c.name) == "subscription")
        .map(|c| c.id);
    let renewal_category_id = income_categories
        .iter()
        .find(|c| normalize_name(&c.name) == "renewal")
        .map(|c| c.id);

    // Build columns in a stable order.
    let mut columns: Vec<ReportColumnDto> = vec![
        ReportColumnDto {
            key: "positive_return".into(),
            label: "Positive Return".into(),
        },
        ReportColumnDto {
            key: "negative_return".into(),
            label: "Negative Return".into(),
        },
    ];

    // Income columns
    for cat in &income_categories {
        let cat_norm = normalize_name(&cat.name);
        let is_sub_or_ren = cat_norm == "subscription" || cat_norm == "renewal";
        if is_sub_or_ren {
            // Break down by service for these special categories.
            for svc in &services {
                columns.push(ReportColumnDto {
                    key: format!("income:{}:service:{}", cat.id, svc.id),
                    label: format!("{} - {}", cat.name, svc.name),
                });
            }
            columns.push(ReportColumnDto {
                key: format!("income:{}:service:other", cat.id),
                label: format!("{} - Other", cat.name),
            });
        } else {
            columns.push(ReportColumnDto {
                key: format!("income:{}", cat.id),
                label: cat.name.clone(),
            });
        }
    }
    columns.push(ReportColumnDto {
        key: "income:uncategorized".into(),
        label: "Income - Other".into(),
    });

    // Expense columns
    for cat in &expense_categories {
        columns.push(ReportColumnDto {
            key: format!("expense:{}", cat.id),
            label: cat.name.clone(),
        });
    }
    columns.push(ReportColumnDto {
        key: "expense:uncategorized".into(),
        label: "Expense - Other".into(),
    });

    // Rows: payment methods + Other
    let mut rows: Vec<ReportRowDto> = payment_methods
        .into_iter()
        .map(|pm| ReportRowDto {
            payment_method_id: Some(pm.id),
            label: pm.name,
        })
        .collect();
    rows.sort_by(|a, b| a.label.to_ascii_lowercase().cmp(&b.label.to_ascii_lowercase()));
    rows.push(ReportRowDto {
        payment_method_id: None,
        label: "Other".into(),
    });

    // Build index maps
    let mut col_index = std::collections::HashMap::<String, usize>::new();
    for (i, c) in columns.iter().enumerate() {
        col_index.insert(c.key.clone(), i);
    }
    let mut row_index = std::collections::HashMap::<Option<i64>, usize>::new();
    for (i, r) in rows.iter().enumerate() {
        row_index.insert(r.payment_method_id, i);
    }

    // For each segment, fetch aggregates and fill matrix.
    let mut tables: Vec<ReportTableDto> = Vec::with_capacity(segments.len());
    for seg in segments {
        if seg.end_date < seg.start_date {
            return Err(ReportsError::Validation(format!(
                "invalid segment range: {}",
                seg.label
            )));
        }

        let mut values = vec![vec![0.0_f64; columns.len()]; rows.len()];
        let aggs = reports_repo::sum_transactions_by_dimensions(
            &repo_ctx.pool,
            seg.start_date,
            seg.end_date,
        )
        .await?;

        for a in aggs {
            let r_i = *row_index.get(&a.payment_method_id).unwrap_or(&row_index[&None]);

            let key = match a.transaction_type.as_str() {
                "positive_return" => "positive_return".to_string(),
                "negative_return" => "negative_return".to_string(),
                "income" => {
                    if let Some(cid) = a.income_category_id {
                        if Some(cid) == subscription_category_id || Some(cid) == renewal_category_id
                        {
                            if let Some(sid) = a.service_id {
                                format!("income:{}:service:{}", cid, sid)
                            } else {
                                format!("income:{}:service:other", cid)
                            }
                        } else {
                            format!("income:{}", cid)
                        }
                    } else {
                        "income:uncategorized".into()
                    }
                }
                "expense" => {
                    if let Some(cid) = a.expense_category_id {
                        format!("expense:{}", cid)
                    } else {
                        "expense:uncategorized".into()
                    }
                }
                _ => continue,
            };

            if let Some(c_i) = col_index.get(&key) {
                values[r_i][*c_i] += a.total_amount;
            } else {
                // If a service/category was deleted, fall back to the appropriate "Other" bucket.
                if a.transaction_type == "income" {
                    if let Some(cid) = a.income_category_id {
                        if Some(cid) == subscription_category_id || Some(cid) == renewal_category_id
                        {
                            let other_key = format!("income:{}:service:other", cid);
                            if let Some(c_i) = col_index.get(&other_key) {
                                values[r_i][*c_i] += a.total_amount;
                            }
                        } else if let Some(c_i) = col_index.get("income:uncategorized") {
                            values[r_i][*c_i] += a.total_amount;
                        }
                    } else if let Some(c_i) = col_index.get("income:uncategorized") {
                        values[r_i][*c_i] += a.total_amount;
                    }
                } else if a.transaction_type == "expense" {
                    if let Some(c_i) = col_index.get("expense:uncategorized") {
                        values[r_i][*c_i] += a.total_amount;
                    }
                }
            }
        }

        let mut row_totals = vec![0.0_f64; rows.len()];
        let mut col_totals = vec![0.0_f64; columns.len()];
        let mut grand_total = 0.0_f64;
        for r in 0..rows.len() {
            let mut sum = 0.0;
            for c in 0..columns.len() {
                let v = values[r][c];
                sum += v;
                col_totals[c] += v;
            }
            row_totals[r] = sum;
            grand_total += sum;
        }

        tables.push(ReportTableDto {
            label: seg.label,
            start_date: seg.start_date,
            end_date: seg.end_date,
            columns: columns.clone(),
            rows: rows.clone(),
            values,
            row_totals,
            col_totals,
            grand_total,
        });
    }

    Ok(tables)
}


