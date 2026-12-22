use serde::{Serialize, Deserialize};
use sqlx::{FromRow, SqlitePool};
use chrono::{DateTime, Utc};

#[derive(Debug, Clone, Serialize, Deserialize, FromRow)]
pub struct TransactionRecord {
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
    #[sqlx(default)]
    pub original_amount: Option<f64>,
    #[sqlx(default)]
    pub discount_amount: Option<f64>,
    #[sqlx(default)]
    pub discount_id: Option<i64>,
    #[sqlx(default)]
    pub discount_code: Option<String>,
    #[sqlx(default)]
    pub additional_service_id: Option<i64>,
    #[sqlx(default)]
    pub usage_service_id: Option<i64>,
    /// The group the payment was taken for; see migration 0054.
    #[serde(default)]
    #[sqlx(default)]
    pub member_group_id: Option<i64>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

// Struct for transaction with joined name fields
#[derive(Debug, Clone, Serialize, Deserialize, FromRow)]
pub struct TransactionWithJoins {
    // All TransactionRecord fields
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
    #[sqlx(default)]
    pub original_amount: Option<f64>,
    #[sqlx(default)]
    pub discount_amount: Option<f64>,
    #[sqlx(default)]
    pub discount_id: Option<i64>,
    #[sqlx(default)]
    pub discount_code: Option<String>,
    #[sqlx(default)]
    pub additional_service_id: Option<i64>,
    #[sqlx(default)]
    pub usage_service_id: Option<i64>,
    /// The group the payment was taken for; see migration 0054.
    #[serde(default)]
    #[sqlx(default)]
    pub member_group_id: Option<i64>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    // Joined name fields
    #[sqlx(default)]
    pub member_name: Option<String>,
    #[sqlx(default)]
    pub service_name: Option<String>,
    #[sqlx(default)]
    pub payment_method_name: Option<String>,
    #[sqlx(default)]
    pub income_category_name: Option<String>,
    #[sqlx(default)]
    pub expense_category_name: Option<String>,
    #[sqlx(default)]
    pub group_name: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, FromRow)]
pub struct PaymentMethodRecord {
    pub id: i64,
    pub name: String,
    pub description: Option<String>,
    pub is_active: i64,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize, FromRow)]
pub struct IncomeCategoryRecord {
    pub id: i64,
    pub name: String,
    pub description: Option<String>,
    pub is_active: i64,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize, FromRow)]
pub struct ExpenseCategoryRecord {
    pub id: i64,
    pub name: String,
    pub description: Option<String>,
    pub is_active: i64,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

pub async fn insert_transaction(
    pool: &SqlitePool,
    transaction_type: &str,
    amount: f64,
    transaction_date: DateTime<Utc>,
    description: &str,
    member_id: Option<i64>,
    service_id: Option<i64>,
    payment_method_id: Option<i64>,
    income_category_id: Option<i64>,
    payment_status: &str,
    subscription_period_start: Option<DateTime<Utc>>,
    subscription_period_end: Option<DateTime<Utc>>,
    expense_category_id: Option<i64>,
    vendor: Option<&str>,
    receipt_url: Option<&str>,
    notes: Option<&str>,
    reference_transaction_id: Option<i64>,
    original_amount: Option<f64>,
    discount_amount: Option<f64>,
    discount_id: Option<i64>,
    discount_code: Option<&str>,
    additional_service_id: Option<i64>,
    usage_service_id: Option<i64>,
) -> Result<TransactionRecord, sqlx::Error> {
    let mut tx = pool.begin().await?;
    
    sqlx::query(
        "INSERT INTO \"transaction\" (
            transaction_type, amount, transaction_date, description,
            member_id, service_id, payment_method_id, income_category_id, payment_status,
            subscription_period_start, subscription_period_end,
            expense_category_id, vendor, receipt_url, notes, reference_transaction_id,
            original_amount, discount_amount, discount_id, discount_code,
            additional_service_id, usage_service_id
        ) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)"
    )
    .bind(transaction_type)
    .bind(amount)
    .bind(transaction_date)
    .bind(description)
    .bind(member_id)
    .bind(service_id)
    .bind(payment_method_id)
    .bind(income_category_id)
    .bind(payment_status)
    .bind(subscription_period_start)
    .bind(subscription_period_end)
    .bind(expense_category_id)
    .bind(vendor)
    .bind(receipt_url)
    .bind(notes)
    .bind(reference_transaction_id)
    .bind(original_amount)
    .bind(discount_amount)
    .bind(discount_id)
    .bind(discount_code)
    .bind(additional_service_id)
    .bind(usage_service_id)
    .execute(&mut *tx)
    .await?;

    let id: (i64,) = sqlx::query_as("SELECT last_insert_rowid()")
        .fetch_one(&mut *tx)
        .await?;

    let transaction = sqlx::query_as::<_, TransactionRecord>(
        "SELECT * FROM \"transaction\" WHERE id = ?"
    )
    .bind(id.0)
    .fetch_one(&mut *tx)
    .await?;

    tx.commit().await?;
    Ok(transaction)
}

pub async fn get_transaction_by_id(
    pool: &SqlitePool,
    id: i64,
) -> Result<TransactionRecord, sqlx::Error> {
    sqlx::query_as::<_, TransactionRecord>(
        "SELECT * FROM \"transaction\" WHERE id = ?"
    )
    .bind(id)
    .fetch_one(pool)
    .await
}

/// Returns all transactions in id order for export. No filters.
pub async fn list_all_transactions_for_export(
    pool: &SqlitePool,
) -> Result<Vec<TransactionRecord>, sqlx::Error> {
    sqlx::query_as::<_, TransactionRecord>(
        "SELECT * FROM \"transaction\" ORDER BY id"
    )
    .fetch_all(pool)
    .await
}

pub async fn get_transaction_by_id_with_joins(
    pool: &SqlitePool,
    id: i64,
) -> Result<TransactionWithJoins, sqlx::Error> {
    sqlx::query_as::<_, TransactionWithJoins>(
        r#"
        SELECT 
            t.*,
            m.full_name as member_name,
            s.name as service_name,
            pm.name as payment_method_name,
            ic.name as income_category_name,
            ec.name as expense_category_name,
            g.name as group_name
        FROM "transaction" t
        LEFT JOIN member m ON t.member_id = m.id
        LEFT JOIN service s ON t.service_id = s.id
        LEFT JOIN payment_method pm ON t.payment_method_id = pm.id
        LEFT JOIN income_category ic ON t.income_category_id = ic.id
        LEFT JOIN expense_category ec ON t.expense_category_id = ec.id
        LEFT JOIN member_group g ON t.member_group_id = g.id
        WHERE t.id = ?
        "#
    )
    .bind(id)
    .fetch_one(pool)
    .await
}

pub async fn list_transactions(
    pool: &SqlitePool,
    transaction_type: Option<&str>,
    start_date: Option<DateTime<Utc>>,
    end_date: Option<DateTime<Utc>>,
    member_id: Option<i64>,
    service_id: Option<i64>,
    payment_method_id: Option<i64>,
    income_category_id: Option<i64>,
    expense_category_id: Option<i64>,
    sort_by: Option<&str>,
    sort_order: Option<&str>,
    limit: Option<i64>,
    offset: Option<i64>,
    recorded_by_user_id: Option<i64>,
) -> Result<Vec<TransactionWithJoins>, sqlx::Error> {
    let mut query = r#"
        SELECT 
            t.*,
            m.full_name as member_name,
            s.name as service_name,
            pm.name as payment_method_name,
            ic.name as income_category_name,
            ec.name as expense_category_name,
            g.name as group_name
        FROM finance_transaction t
        LEFT JOIN member m ON t.member_id = m.id
        LEFT JOIN service s ON t.service_id = s.id
        LEFT JOIN payment_method pm ON t.payment_method_id = pm.id
        LEFT JOIN income_category ic ON t.income_category_id = ic.id
        LEFT JOIN expense_category ec ON t.expense_category_id = ec.id
        LEFT JOIN member_group g ON t.member_group_id = g.id
        WHERE 1=1
    "#.to_string();
    
    if let Some(_tt) = transaction_type {
        query.push_str(" AND t.transaction_type = ?");
    }
    if start_date.is_some() {
        query.push_str(" AND t.transaction_date >= ?");
    }
    if end_date.is_some() {
        query.push_str(" AND t.transaction_date <= ?");
    }
    if member_id.is_some() {
        // A group's single payment has no member of its own; it still belongs in the
        // history of everyone it paid for.
        query.push_str(
            " AND (t.member_id = ? OR (t.member_id IS NULL AND t.member_group_id IN \
               (SELECT group_id FROM member_group_member WHERE member_id = ?)))",
        );
    }
    if service_id.is_some() {
        query.push_str(" AND t.service_id = ?");
    }
    if payment_method_id.is_some() {
        query.push_str(" AND t.payment_method_id = ?");
    }
    if income_category_id.is_some() {
        query.push_str(" AND t.income_category_id = ?");
    }
    if expense_category_id.is_some() {
        query.push_str(" AND t.expense_category_id = ?");
    }
    if recorded_by_user_id.is_some() {
        query.push_str(" AND t.id IN (SELECT transaction_id FROM transaction_recorder WHERE user_id = ?)");
    }
    
    // Handle sorting
    let sort_column = match sort_by {
        Some("id") => "t.id",
        Some("date") => "t.transaction_date",
        Some("amount") => "t.amount",
        Some("type") => "t.transaction_type",
        Some("description") => "t.description",
        _ => "t.transaction_date", // Default to date
    };
    let sort_dir = match sort_order {
        Some("asc") => "ASC",
        Some("desc") => "DESC",
        _ => "DESC", // Default to descending
    };
    // Sort strictly by the requested column
    query.push_str(&format!(" ORDER BY {} {}", sort_column, sort_dir));
    
    if let Some(l) = limit {
        query.push_str(&format!(" LIMIT {}", l));
    }
    if let Some(o) = offset {
        query.push_str(&format!(" OFFSET {}", o));
    }

    let mut query_builder = sqlx::query_as::<_, TransactionWithJoins>(&query);
    
    if let Some(tt) = transaction_type {
        query_builder = query_builder.bind(tt);
    }
    if let Some(sd) = start_date {
        query_builder = query_builder.bind(sd);
    }
    if let Some(ed) = end_date {
        query_builder = query_builder.bind(ed);
    }
    if let Some(mid) = member_id {
        query_builder = query_builder.bind(mid).bind(mid);
    }
    if let Some(sid) = service_id {
        query_builder = query_builder.bind(sid);
    }
    if let Some(pmid) = payment_method_id {
        query_builder = query_builder.bind(pmid);
    }
    if let Some(icid) = income_category_id {
        query_builder = query_builder.bind(icid);
    }
    if let Some(ecid) = expense_category_id {
        query_builder = query_builder.bind(ecid);
    }
    if let Some(uid) = recorded_by_user_id {
        query_builder = query_builder.bind(uid);
    }

    query_builder.fetch_all(pool).await
}

pub async fn update_transaction(
    pool: &SqlitePool,
    id: i64,
    transaction_type: Option<&str>,
    amount: Option<f64>,
    transaction_date: Option<DateTime<Utc>>,
    description: Option<&str>,
    member_id: Option<i64>,
    service_id: Option<i64>,
    payment_method_id: Option<i64>,
    income_category_id: Option<i64>,
    payment_status: Option<&str>,
    subscription_period_start: Option<DateTime<Utc>>,
    subscription_period_end: Option<DateTime<Utc>>,
    expense_category_id: Option<i64>,
    vendor: Option<&str>,
    receipt_url: Option<&str>,
    notes: Option<&str>,
    reference_transaction_id: Option<i64>,
) -> Result<TransactionRecord, sqlx::Error> {
    let mut updates = Vec::new();
    
    if transaction_type.is_some() {
        updates.push("transaction_type = ?");
    }
    if amount.is_some() {
        updates.push("amount = ?");
    }
    if transaction_date.is_some() {
        updates.push("transaction_date = ?");
    }
    if description.is_some() {
        updates.push("description = ?");
    }
    if member_id.is_some() {
        updates.push("member_id = ?");
    }
    if service_id.is_some() {
        updates.push("service_id = ?");
    }
    if payment_method_id.is_some() {
        updates.push("payment_method_id = ?");
    }
    if income_category_id.is_some() {
        updates.push("income_category_id = ?");
    }
    if payment_status.is_some() {
        updates.push("payment_status = ?");
    }
    if subscription_period_start.is_some() {
        updates.push("subscription_period_start = ?");
    }
    if subscription_period_end.is_some() {
        updates.push("subscription_period_end = ?");
    }
    if expense_category_id.is_some() {
        updates.push("expense_category_id = ?");
    }
    if vendor.is_some() {
        updates.push("vendor = ?");
    }
    if receipt_url.is_some() {
        updates.push("receipt_url = ?");
    }
    if notes.is_some() {
        updates.push("notes = ?");
    }
    if reference_transaction_id.is_some() {
        updates.push("reference_transaction_id = ?");
    }
    
    if updates.is_empty() {
        return get_transaction_by_id(pool, id).await;
    }
    
    updates.push("updated_at = CURRENT_TIMESTAMP");
    
    let query = format!(
        "UPDATE \"transaction\" SET {} WHERE id = ?",
        updates.join(", ")
    );
    
    let mut query_builder = sqlx::query(&query);
    
    if let Some(tt) = transaction_type {
        query_builder = query_builder.bind(tt);
    }
    if let Some(a) = amount {
        query_builder = query_builder.bind(a);
    }
    if let Some(td) = transaction_date {
        query_builder = query_builder.bind(td);
    }
    if let Some(d) = description {
        query_builder = query_builder.bind(d);
    }
    if let Some(mid) = member_id {
        query_builder = query_builder.bind(mid).bind(mid);
    }
    if let Some(sid) = service_id {
        query_builder = query_builder.bind(sid);
    }
    if let Some(pmid) = payment_method_id {
        query_builder = query_builder.bind(pmid);
    }
    if let Some(icid) = income_category_id {
        query_builder = query_builder.bind(icid);
    }
    if let Some(ps) = payment_status {
        query_builder = query_builder.bind(ps);
    }
    if let Some(sps) = subscription_period_start {
        query_builder = query_builder.bind(sps);
    }
    if let Some(spe) = subscription_period_end {
        query_builder = query_builder.bind(spe);
    }
    if let Some(ecid) = expense_category_id {
        query_builder = query_builder.bind(ecid);
    }
    if let Some(v) = vendor {
        query_builder = query_builder.bind(v);
    }
    if let Some(ru) = receipt_url {
        query_builder = query_builder.bind(ru);
    }
    if let Some(n) = notes {
        query_builder = query_builder.bind(n);
    }
    if let Some(rtid) = reference_transaction_id {
        query_builder = query_builder.bind(rtid);
    }
    
    query_builder = query_builder.bind(id);
    query_builder.execute(pool).await?;
    
    get_transaction_by_id(pool, id).await
}

pub async fn delete_transaction(
    pool: &SqlitePool,
    id: i64,
) -> Result<u64, sqlx::Error> {
    let result = sqlx::query("DELETE FROM \"transaction\" WHERE id = ?")
        .bind(id)
        .execute(pool)
        .await?;
    Ok(result.rows_affected())
}

// Payment Method operations
pub async fn list_payment_methods(
    pool: &SqlitePool,
    include_inactive: bool,
) -> Result<Vec<PaymentMethodRecord>, sqlx::Error> {
    let query = if include_inactive {
        "SELECT * FROM payment_method ORDER BY name"
    } else {
        "SELECT * FROM payment_method WHERE is_active = 1 ORDER BY name"
    };
    sqlx::query_as::<_, PaymentMethodRecord>(query)
        .fetch_all(pool)
        .await
}

pub async fn get_payment_method_by_id(
    pool: &SqlitePool,
    id: i64,
) -> Result<PaymentMethodRecord, sqlx::Error> {
    sqlx::query_as::<_, PaymentMethodRecord>(
        "SELECT * FROM payment_method WHERE id = ?"
    )
    .bind(id)
    .fetch_one(pool)
    .await
}

pub async fn insert_payment_method(
    pool: &SqlitePool,
    name: &str,
    description: Option<&str>,
) -> Result<PaymentMethodRecord, sqlx::Error> {
    let mut tx = pool.begin().await?;
    
    sqlx::query(
        "INSERT INTO payment_method (name, description) VALUES (?, ?)"
    )
    .bind(name)
    .bind(description)
    .execute(&mut *tx)
    .await?;

    let id: (i64,) = sqlx::query_as("SELECT last_insert_rowid()")
        .fetch_one(&mut *tx)
        .await?;

    let pm = sqlx::query_as::<_, PaymentMethodRecord>(
        "SELECT * FROM payment_method WHERE id = ?"
    )
    .bind(id.0)
    .fetch_one(&mut *tx)
    .await?;

    tx.commit().await?;
    Ok(pm)
}

pub async fn update_payment_method(
    pool: &SqlitePool,
    id: i64,
    name: Option<&str>,
    description: Option<&str>,
    is_active: Option<i64>,
) -> Result<PaymentMethodRecord, sqlx::Error> {
    let mut updates = Vec::new();
    
    if name.is_some() {
        updates.push("name = ?");
    }
    if description.is_some() {
        updates.push("description = ?");
    }
    if is_active.is_some() {
        updates.push("is_active = ?");
    }
    
    if updates.is_empty() {
        return get_payment_method_by_id(pool, id).await;
    }
    
    updates.push("updated_at = CURRENT_TIMESTAMP");
    
    let query = format!(
        "UPDATE payment_method SET {} WHERE id = ?",
        updates.join(", ")
    );
    
    let mut query_builder = sqlx::query(&query);
    
    if let Some(n) = name {
        query_builder = query_builder.bind(n);
    }
    if let Some(d) = description {
        query_builder = query_builder.bind(d);
    }
    if let Some(ia) = is_active {
        query_builder = query_builder.bind(ia);
    }
    
    query_builder = query_builder.bind(id);
    query_builder.execute(pool).await?;
    
    get_payment_method_by_id(pool, id).await
}

pub async fn delete_payment_method(
    pool: &SqlitePool,
    id: i64,
) -> Result<u64, sqlx::Error> {
    let result = sqlx::query("DELETE FROM payment_method WHERE id = ?")
        .bind(id)
        .execute(pool)
        .await?;
    Ok(result.rows_affected())
}

pub async fn count_transactions_with_payment_method(
    pool: &SqlitePool,
    id: i64,
) -> Result<i64, sqlx::Error> {
    let (count,): (i64,) = sqlx::query_as(
        "SELECT COUNT(1) FROM \"transaction\" WHERE payment_method_id = ?",
    )
    .bind(id)
    .fetch_one(pool)
    .await?;
    Ok(count)
}

// Income Category operations
pub async fn list_income_categories(
    pool: &SqlitePool,
    include_inactive: bool,
) -> Result<Vec<IncomeCategoryRecord>, sqlx::Error> {
    let query = if include_inactive {
        "SELECT * FROM income_category ORDER BY name"
    } else {
        "SELECT * FROM income_category WHERE is_active = 1 ORDER BY name"
    };
    sqlx::query_as::<_, IncomeCategoryRecord>(query)
        .fetch_all(pool)
        .await
}

pub async fn get_income_category_by_id(
    pool: &SqlitePool,
    id: i64,
) -> Result<IncomeCategoryRecord, sqlx::Error> {
    sqlx::query_as::<_, IncomeCategoryRecord>(
        "SELECT * FROM income_category WHERE id = ?"
    )
    .bind(id)
    .fetch_one(pool)
    .await
}

pub async fn get_income_category_by_name(
    pool: &SqlitePool,
    name: &str,
) -> Result<Option<IncomeCategoryRecord>, sqlx::Error> {
    sqlx::query_as::<_, IncomeCategoryRecord>(
        "SELECT * FROM income_category WHERE name = ? AND is_active = 1 LIMIT 1"
    )
    .bind(name)
    .fetch_optional(pool)
    .await
}

pub async fn insert_income_category(
    pool: &SqlitePool,
    name: &str,
    description: Option<&str>,
) -> Result<IncomeCategoryRecord, sqlx::Error> {
    let mut tx = pool.begin().await?;
    
    sqlx::query(
        "INSERT INTO income_category (name, description) VALUES (?, ?)"
    )
    .bind(name)
    .bind(description)
    .execute(&mut *tx)
    .await?;

    let id: (i64,) = sqlx::query_as("SELECT last_insert_rowid()")
        .fetch_one(&mut *tx)
        .await?;

    let ic = sqlx::query_as::<_, IncomeCategoryRecord>(
        "SELECT * FROM income_category WHERE id = ?"
    )
    .bind(id.0)
    .fetch_one(&mut *tx)
    .await?;

    tx.commit().await?;
    Ok(ic)
}

pub async fn update_income_category(
    pool: &SqlitePool,
    id: i64,
    name: Option<&str>,
    description: Option<&str>,
    is_active: Option<i64>,
) -> Result<IncomeCategoryRecord, sqlx::Error> {
    let mut updates = Vec::new();
    
    if name.is_some() {
        updates.push("name = ?");
    }
    if description.is_some() {
        updates.push("description = ?");
    }
    if is_active.is_some() {
        updates.push("is_active = ?");
    }
    
    if updates.is_empty() {
        return get_income_category_by_id(pool, id).await;
    }
    
    updates.push("updated_at = CURRENT_TIMESTAMP");
    
    let query = format!(
        "UPDATE income_category SET {} WHERE id = ?",
        updates.join(", ")
    );
    
    let mut query_builder = sqlx::query(&query);
    
    if let Some(n) = name {
        query_builder = query_builder.bind(n);
    }
    if let Some(d) = description {
        query_builder = query_builder.bind(d);
    }
    if let Some(ia) = is_active {
        query_builder = query_builder.bind(ia);
    }
    
    query_builder = query_builder.bind(id);
    query_builder.execute(pool).await?;
    
    get_income_category_by_id(pool, id).await
}

pub async fn delete_income_category(
    pool: &SqlitePool,
    id: i64,
) -> Result<u64, sqlx::Error> {
    let result = sqlx::query("DELETE FROM income_category WHERE id = ?")
        .bind(id)
        .execute(pool)
        .await?;
    Ok(result.rows_affected())
}

pub async fn count_transactions_with_income_category(
    pool: &SqlitePool,
    id: i64,
) -> Result<i64, sqlx::Error> {
    let (count,): (i64,) = sqlx::query_as(
        "SELECT COUNT(1) FROM \"transaction\" WHERE income_category_id = ?",
    )
    .bind(id)
    .fetch_one(pool)
    .await?;
    Ok(count)
}

// Expense Category operations
pub async fn list_expense_categories(
    pool: &SqlitePool,
    include_inactive: bool,
) -> Result<Vec<ExpenseCategoryRecord>, sqlx::Error> {
    let query = if include_inactive {
        "SELECT * FROM expense_category ORDER BY name"
    } else {
        "SELECT * FROM expense_category WHERE is_active = 1 ORDER BY name"
    };
    sqlx::query_as::<_, ExpenseCategoryRecord>(query)
        .fetch_all(pool)
        .await
}

pub async fn get_expense_category_by_id(
    pool: &SqlitePool,
    id: i64,
) -> Result<ExpenseCategoryRecord, sqlx::Error> {
    sqlx::query_as::<_, ExpenseCategoryRecord>(
        "SELECT * FROM expense_category WHERE id = ?"
    )
    .bind(id)
    .fetch_one(pool)
    .await
}

pub async fn insert_expense_category(
    pool: &SqlitePool,
    name: &str,
    description: Option<&str>,
) -> Result<ExpenseCategoryRecord, sqlx::Error> {
    let mut tx = pool.begin().await?;
    
    sqlx::query(
        "INSERT INTO expense_category (name, description) VALUES (?, ?)"
    )
    .bind(name)
    .bind(description)
    .execute(&mut *tx)
    .await?;

    let id: (i64,) = sqlx::query_as("SELECT last_insert_rowid()")
        .fetch_one(&mut *tx)
        .await?;

    let ec = sqlx::query_as::<_, ExpenseCategoryRecord>(
        "SELECT * FROM expense_category WHERE id = ?"
    )
    .bind(id.0)
    .fetch_one(&mut *tx)
    .await?;

    tx.commit().await?;
    Ok(ec)
}

pub async fn update_expense_category(
    pool: &SqlitePool,
    id: i64,
    name: Option<&str>,
    description: Option<&str>,
    is_active: Option<i64>,
) -> Result<ExpenseCategoryRecord, sqlx::Error> {
    let mut updates = Vec::new();
    
    if name.is_some() {
        updates.push("name = ?");
    }
    if description.is_some() {
        updates.push("description = ?");
    }
    if is_active.is_some() {
        updates.push("is_active = ?");
    }
    
    if updates.is_empty() {
        return get_expense_category_by_id(pool, id).await;
    }
    
    updates.push("updated_at = CURRENT_TIMESTAMP");
    
    let query = format!(
        "UPDATE expense_category SET {} WHERE id = ?",
        updates.join(", ")
    );
    
    let mut query_builder = sqlx::query(&query);
    
    if let Some(n) = name {
        query_builder = query_builder.bind(n);
    }
    if let Some(d) = description {
        query_builder = query_builder.bind(d);
    }
    if let Some(ia) = is_active {
        query_builder = query_builder.bind(ia);
    }
    
    query_builder = query_builder.bind(id);
    query_builder.execute(pool).await?;
    
    get_expense_category_by_id(pool, id).await
}

pub async fn delete_expense_category(
    pool: &SqlitePool,
    id: i64,
) -> Result<u64, sqlx::Error> {
    let result = sqlx::query("DELETE FROM expense_category WHERE id = ?")
        .bind(id)
        .execute(pool)
        .await?;
    Ok(result.rows_affected())
}

pub async fn count_transactions_with_expense_category(
    pool: &SqlitePool,
    id: i64,
) -> Result<i64, sqlx::Error> {
    let (count,): (i64,) = sqlx::query_as(
        "SELECT COUNT(1) FROM \"transaction\" WHERE expense_category_id = ?",
    )
    .bind(id)
    .fetch_one(pool)
    .await?;
    Ok(count)
}

// Revenue summary queries
pub async fn get_revenue_summary(
    pool: &SqlitePool,
    start_date: DateTime<Utc>,
    end_date: DateTime<Utc>,
) -> Result<(f64, Vec<(String, f64)>, Vec<(String, i64, f64)>), sqlx::Error> {
    // Total revenue
    let total: (f64,) = sqlx::query_as(
        "SELECT COALESCE(SUM(amount), 0) as total 
         FROM finance_transaction 
         WHERE transaction_type = 'income' 
         AND payment_status IN ('paid', 'pending')
         AND transaction_date >= ? AND transaction_date <= ?"
    )
    .bind(start_date)
    .bind(end_date)
    .fetch_one(pool)
    .await?;

    // Revenue by service
    let by_service: Vec<(Option<String>, f64)> = sqlx::query_as(
        "SELECT s.name, COALESCE(SUM(t.amount), 0) as revenue
         FROM finance_transaction t
         LEFT JOIN service s ON t.service_id = s.id
         WHERE t.transaction_type = 'income'
         AND t.payment_status IN ('paid', 'pending')
         AND t.transaction_date >= ? AND t.transaction_date <= ?
         GROUP BY s.id, s.name
         ORDER BY revenue DESC"
    )
    .bind(start_date)
    .bind(end_date)
    .fetch_all(pool)
    .await?;

    let by_service_vec: Vec<(String, f64)> = by_service
        .into_iter()
        .map(|(name, rev)| (name.unwrap_or_else(|| "No Service".to_string()), rev))
        .collect();

    // Payment method breakdown
    let by_method: Vec<(Option<String>, i64, f64)> = sqlx::query_as(
        "SELECT pm.name, COUNT(*) as count, COALESCE(SUM(t.amount), 0) as total
         FROM finance_transaction t
         LEFT JOIN payment_method pm ON t.payment_method_id = pm.id
         WHERE t.transaction_type = 'income'
         AND t.payment_status IN ('paid', 'pending')
         AND t.transaction_date >= ? AND t.transaction_date <= ?
         GROUP BY pm.id, pm.name
         ORDER BY total DESC"
    )
    .bind(start_date)
    .bind(end_date)
    .fetch_all(pool)
    .await?;

    let by_method_vec: Vec<(String, i64, f64)> = by_method
        .into_iter()
        .map(|(name, count, total)| (name.unwrap_or_else(|| "No Method".to_string()), count, total))
        .collect();

    Ok((total.0, by_service_vec, by_method_vec))
}

pub async fn get_payment_status_for_member(
    pool: &SqlitePool,
    member_id: i64,
    subscription_start: DateTime<Utc>,
    subscription_end: DateTime<Utc>,
) -> Result<(f64, f64, String), sqlx::Error> {
    // Get expected amount (service price)
    let expected: (Option<f64>,) = sqlx::query_as(
        "SELECT s.price FROM member m
         LEFT JOIN service s ON m.service_id = s.id
         WHERE m.id = ?"
    )
    .bind(member_id)
    .fetch_one(pool)
    .await?;

    let expected_amount = expected.0.unwrap_or(0.0);

    // Get total paid for this subscription period. A group paid in one sum carries
    // no member, so its payment counts for each member of that group.
    let paid: (f64,) = sqlx::query_as(
        "SELECT COALESCE(SUM(amount), 0) as total
         FROM \"transaction\"
         WHERE (member_id = ? OR (member_id IS NULL AND member_group_id IN
                (SELECT group_id FROM member_group_member WHERE member_id = ?)))
         AND transaction_type = 'income'
         AND payment_status IN ('paid', 'pending')
         AND subscription_period_start = ?
         AND subscription_period_end = ?"
    )
    .bind(member_id)
    .bind(member_id)
    .bind(subscription_start)
    .bind(subscription_end)
    .fetch_one(pool)
    .await?;

    let status = if paid.0 >= expected_amount {
        "paid".to_string()
    } else if paid.0 > 0.0 {
        "partial".to_string()
    } else {
        "unpaid".to_string()
    };

    Ok((expected_amount, paid.0, status))
}

























/// The subscription payment already on record for a member, if any.
///
/// Registration and activation both book "the subscription", and a member should be
/// charged for it once — not twice because they paid at the desk on signup day and
/// were activated a week later, nor never because neither step thought it was theirs
/// to record. `service_id` is what marks a subscription payment apart from a drop-in,
/// add-on or registration fee, which carry their own columns.
pub async fn find_subscription_payment(
    pool: &SqlitePool,
    member_id: i64,
) -> Result<Option<(DateTime<Utc>, f64)>, sqlx::Error> {
    let row: Option<(DateTime<Utc>, f64)> = sqlx::query_as(
        "SELECT transaction_date, amount FROM \"transaction\" \
          WHERE member_id = ? \
            AND transaction_type = 'income' \
            AND service_id IS NOT NULL \
            AND additional_service_id IS NULL \
            AND usage_service_id IS NULL \
          ORDER BY transaction_date DESC LIMIT 1",
    )
    .bind(member_id)
    .fetch_optional(pool)
    .await?;
    Ok(row)
}

/// Identical records in a filtered range, counted rather than listed.
///
/// The finance cards used to load up to 10,000 records to add them up in the page,
/// and quietly came out short past that. Cuts are worked out per record (a fixed cut
/// is capped at the record's amount, a percentage is rounded per record), so a bare
/// SUM would not match either. Records that agree on everything a cut looks at are
/// alike for the sum, so they are grouped and counted: exact, and small however many
/// records the range holds.
#[derive(Debug, Clone, serde::Serialize, FromRow)]
pub struct TransactionSummaryGroup {
    pub transaction_type: String,
    pub amount: f64,
    pub service_id: Option<i64>,
    pub additional_service_id: Option<i64>,
    pub usage_service_id: Option<i64>,
    /// Books a reversed amount again. The original already had its cuts taken.
    pub undoes_reversal: bool,
    pub count: i64,
}

pub async fn summarize_transactions(
    pool: &SqlitePool,
    transaction_type: Option<&str>,
    start_date: Option<DateTime<Utc>>,
    end_date: Option<DateTime<Utc>>,
    member_id: Option<i64>,
    service_id: Option<i64>,
    payment_method_id: Option<i64>,
    income_category_id: Option<i64>,
    expense_category_id: Option<i64>,
) -> Result<Vec<TransactionSummaryGroup>, sqlx::Error> {
    // The same filters as `list_transactions`, so the cards always describe the table.
    let mut qb = sqlx::QueryBuilder::<sqlx::Sqlite>::new(
        "SELECT t.transaction_type, t.amount, t.service_id, t.additional_service_id, t.usage_service_id, \
                (t.transaction_type = 'income' AND t.reference_transaction_id IS NOT NULL) AS undoes_reversal, \
                COUNT(*) AS count FROM finance_transaction t WHERE 1=1",
    );
    if let Some(tt) = transaction_type {
        qb.push(" AND t.transaction_type = ").push_bind(tt.to_string());
    }
    if let Some(sd) = start_date {
        qb.push(" AND t.transaction_date >= ").push_bind(sd);
    }
    if let Some(ed) = end_date {
        qb.push(" AND t.transaction_date <= ").push_bind(ed);
    }
    if let Some(mid) = member_id {
        qb.push(" AND (t.member_id = ")
            .push_bind(mid)
            .push(" OR (t.member_id IS NULL AND t.member_group_id IN (SELECT group_id FROM member_group_member WHERE member_id = ")
            .push_bind(mid)
            .push(")))");
    }
    if let Some(sid) = service_id {
        qb.push(" AND t.service_id = ").push_bind(sid);
    }
    if let Some(pm) = payment_method_id {
        qb.push(" AND t.payment_method_id = ").push_bind(pm);
    }
    if let Some(ic) = income_category_id {
        qb.push(" AND t.income_category_id = ").push_bind(ic);
    }
    if let Some(ec) = expense_category_id {
        qb.push(" AND t.expense_category_id = ").push_bind(ec);
    }
    qb.push(" GROUP BY t.transaction_type, t.amount, t.service_id, t.additional_service_id, t.usage_service_id, undoes_reversal");
    qb.build_query_as::<TransactionSummaryGroup>().fetch_all(pool).await
}

#[cfg(test)]
mod finance_start_date_tests {
    fn block_on<F: std::future::Future>(fut: F) -> F::Output {
        tokio::runtime::Runtime::new().expect("tokio runtime").block_on(fut)
    }

    #[test]
    fn records_before_the_start_date_are_left_out_until_it_is_cleared() {
        block_on(async {
            let pool = crate::db::test_pool().await;
            crate::repository::settings::get_or_init(&pool).await.unwrap();
            for (amount, date) in [(100.0, "2026-01-15 09:00:00"), (250.0, "2026-10-02 09:00:00")] {
                sqlx::query("INSERT INTO \"transaction\" (transaction_type, amount, transaction_date, description) VALUES ('income', ?, ?, 'x')")
                    .bind(amount)
                    .bind(date)
                    .execute(&pool)
                    .await
                    .unwrap();
            }
            let total = |pool: sqlx::SqlitePool| async move {
                sqlx::query_scalar::<_, f64>("SELECT COALESCE(SUM(amount), 0) FROM finance_transaction")
                    .fetch_one(&pool)
                    .await
                    .unwrap()
            };
            assert_eq!(total(pool.clone()).await, 350.0, "no date: everything counts");

            sqlx::query("UPDATE system_settings SET finance_start_date = '2026-10-01'").execute(&pool).await.unwrap();
            assert_eq!(total(pool.clone()).await, 250.0, "only from 1 Oct");
            let kept: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM \"transaction\"").fetch_one(&pool).await.unwrap();
            assert_eq!(kept, 2, "nothing is deleted");

            sqlx::query("UPDATE system_settings SET finance_start_date = NULL").execute(&pool).await.unwrap();
            assert_eq!(total(pool.clone()).await, 350.0, "cleared: everything again");
        });
    }
}
