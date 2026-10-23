use chrono::{DateTime, Utc};
use serde::Serialize;
use sqlx::{FromRow, SqlitePool};

#[derive(Debug, Serialize, FromRow)]
pub struct ReportAggregateRow {
    pub payment_method_id: Option<i64>,
    pub transaction_type: String,
    pub income_category_id: Option<i64>,
    pub expense_category_id: Option<i64>,
    pub service_id: Option<i64>,
    pub total_amount: f64,
}

pub async fn sum_transactions_by_dimensions(
    pool: &SqlitePool,
    start_date: DateTime<Utc>,
    end_date: DateTime<Utc>,
) -> Result<Vec<ReportAggregateRow>, sqlx::Error> {
    // Note: We intentionally group by nullable FK ids to support the "Other" buckets.
    sqlx::query_as::<_, ReportAggregateRow>(
        "SELECT
            payment_method_id,
            transaction_type,
            income_category_id,
            expense_category_id,
            service_id,
            SUM(amount) as total_amount
         FROM finance_transaction
         WHERE transaction_date >= ? AND transaction_date <= ?
         GROUP BY
            payment_method_id,
            transaction_type,
            income_category_id,
            expense_category_id,
            service_id",
    )
    .bind(start_date)
    .bind(end_date)
    .fetch_all(pool)
    .await
}









