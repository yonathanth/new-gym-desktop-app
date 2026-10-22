use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use sqlx::{FromRow, SqlitePool};

#[derive(Debug, Clone, Serialize, Deserialize, FromRow)]
pub struct AdditionalServiceRecord {
    pub id: i64,
    pub name: String,
    pub category: String,
    pub description: Option<String>,
    pub price: f64,
    pub is_free: i64,
    pub status: String,
    pub allowed_membership_ids: Option<String>,
    pub color: Option<String>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize, FromRow)]
pub struct MemberAdditionalSubscriptionRecord {
    pub id: i64,
    pub member_id: i64,
    pub additional_service_id: i64,
    pub start_date: DateTime<Utc>,
    pub end_date: DateTime<Utc>,
    pub price_paid: f64,
    pub payment_method_id: Option<i64>,
    pub status: String,
    pub frozen: i64,
    pub frozen_start_date: Option<DateTime<Utc>>,
    pub frozen_until_date: Option<DateTime<Utc>>,
    pub freeze_duration_requested: Option<i64>,
    pub frozen_reason: Option<String>,
    pub notes: Option<String>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize, FromRow)]
pub struct MemberAdditionalSubscriptionWithJoins {
    pub id: i64,
    pub member_id: i64,
    pub additional_service_id: i64,
    pub start_date: DateTime<Utc>,
    pub end_date: DateTime<Utc>,
    pub price_paid: f64,
    pub payment_method_id: Option<i64>,
    pub status: String,
    pub frozen: i64,
    pub frozen_start_date: Option<DateTime<Utc>>,
    pub frozen_until_date: Option<DateTime<Utc>>,
    pub freeze_duration_requested: Option<i64>,
    pub frozen_reason: Option<String>,
    pub notes: Option<String>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    // Joined fields
    pub service_name: String,
    pub service_category: String,
    pub service_color: Option<String>,
    pub payment_method_name: Option<String>,
    pub member_name: String,
    pub variant_id: Option<i64>,
    pub variant_name: Option<String>,
    pub trainer_staff_id: Option<i64>,
    pub trainer_name: Option<String>,
}

/// One way an add-on is sold: its own period and price.
#[derive(Debug, Clone, Serialize, Deserialize, FromRow)]
pub struct AdditionalServiceVariantRecord {
    pub id: i64,
    pub additional_service_id: i64,
    pub name: String,
    pub period_days: i64,
    pub price: f64,
    pub status: String,
    pub sort_order: i64,
}

// ---------------------------------------------------------------------------
// Additional Service Catalog Queries
// ---------------------------------------------------------------------------

pub async fn list_additional_services(
    pool: &SqlitePool,
    category: Option<&str>,
    status: Option<&str>,
) -> Result<Vec<AdditionalServiceRecord>, sqlx::Error> {
    let mut query = "SELECT id, name, category, description, price, is_free, status, allowed_membership_ids, color, created_at, updated_at FROM additional_service WHERE 1=1".to_string();

    if category.is_some() {
        query.push_str(" AND category = ?");
    }
    if status.is_some() {
        query.push_str(" AND status = ?");
    }
    query.push_str(" ORDER BY name ASC");

    let mut q = sqlx::query_as::<_, AdditionalServiceRecord>(&query);
    if let Some(c) = category {
        q = q.bind(c);
    }
    if let Some(s) = status {
        q = q.bind(s);
    }

    q.fetch_all(pool).await
}

pub async fn get_additional_service_by_id(
    pool: &SqlitePool,
    id: i64,
) -> Result<AdditionalServiceRecord, sqlx::Error> {
    sqlx::query_as::<_, AdditionalServiceRecord>(
        "SELECT id, name, category, description, price, is_free, status, allowed_membership_ids, color, created_at, updated_at FROM additional_service WHERE id = ?"
    )
    .bind(id)
    .fetch_one(pool)
    .await
}

pub async fn insert_additional_service(
    pool: &SqlitePool,
    name: &str,
    category: &str,
    description: Option<&str>,
    price: f64,
    is_free: bool,
    status: &str,
    allowed_membership_ids: Option<&str>,
    color: Option<&str>,
) -> Result<AdditionalServiceRecord, sqlx::Error> {
    let rec = sqlx::query_as::<_, AdditionalServiceRecord>(
        r#"
        INSERT INTO additional_service (
            name, category, description, price, is_free, status, allowed_membership_ids, color, created_at, updated_at
        ) VALUES (?, ?, ?, ?, ?, ?, ?, ?, CURRENT_TIMESTAMP, CURRENT_TIMESTAMP)
        RETURNING id, name, category, description, price, is_free, status, allowed_membership_ids, color, created_at, updated_at
        "#
    )
    .bind(name)
    .bind(category)
    .bind(description)
    .bind(price)
    .bind(if is_free { 1 } else { 0 })
    .bind(status)
    .bind(allowed_membership_ids)
    .bind(color)
    .fetch_one(pool)
    .await?;

    Ok(rec)
}

pub async fn update_additional_service(
    pool: &SqlitePool,
    id: i64,
    name: &str,
    category: &str,
    description: Option<&str>,
    price: f64,
    is_free: bool,
    status: &str,
    allowed_membership_ids: Option<&str>,
    color: Option<&str>,
) -> Result<AdditionalServiceRecord, sqlx::Error> {
    let rec = sqlx::query_as::<_, AdditionalServiceRecord>(
        r#"
        UPDATE additional_service SET
            name = ?,
            category = ?,
            description = ?,
            price = ?,
            is_free = ?,
            status = ?,
            allowed_membership_ids = ?,
            color = ?,
            updated_at = CURRENT_TIMESTAMP
        WHERE id = ?
        RETURNING id, name, category, description, price, is_free, status, allowed_membership_ids, color, created_at, updated_at
        "#
    )
    .bind(name)
    .bind(category)
    .bind(description)
    .bind(price)
    .bind(if is_free { 1 } else { 0 })
    .bind(status)
    .bind(allowed_membership_ids)
    .bind(color)
    .bind(id)
    .fetch_one(pool)
    .await?;

    Ok(rec)
}

pub async fn delete_additional_service(pool: &SqlitePool, id: i64) -> Result<(), sqlx::Error> {
    sqlx::query("DELETE FROM additional_service WHERE id = ?")
        .bind(id)
        .execute(pool)
        .await?;
    Ok(())
}

// ---------------------------------------------------------------------------
// Member Additional Subscriptions Queries
// ---------------------------------------------------------------------------

pub async fn list_member_additional_subscriptions(
    pool: &SqlitePool,
    member_id: i64,
) -> Result<Vec<MemberAdditionalSubscriptionWithJoins>, sqlx::Error> {
    sqlx::query_as::<_, MemberAdditionalSubscriptionWithJoins>(
        r#"
        SELECT
            mas.id,
            mas.member_id,
            mas.additional_service_id,
            mas.start_date,
            mas.end_date,
            mas.price_paid,
            mas.payment_method_id,
            mas.status,
            mas.frozen,
            mas.frozen_start_date,
            mas.frozen_until_date,
            mas.freeze_duration_requested,
            mas.frozen_reason,
            mas.notes,
            mas.created_at,
            mas.updated_at,
            ads.name as service_name,
            ads.category as service_category,
            ads.color as service_color,
            pm.name as payment_method_name,
            m.full_name as member_name,
            mas.variant_id,
            v.name as variant_name,
            mas.trainer_staff_id,
            st.full_name as trainer_name
        FROM member_additional_subscription mas
        JOIN additional_service ads ON ads.id = mas.additional_service_id
        JOIN member m ON m.id = mas.member_id
        LEFT JOIN payment_method pm ON pm.id = mas.payment_method_id
        LEFT JOIN additional_service_variant v ON v.id = mas.variant_id
        LEFT JOIN staff st ON st.id = mas.trainer_staff_id
        WHERE mas.member_id = ?
        ORDER BY mas.start_date DESC
        "#
    )
    .bind(member_id)
    .fetch_all(pool)
    .await
}

pub async fn get_member_additional_subscription_by_id(
    pool: &SqlitePool,
    id: i64,
) -> Result<MemberAdditionalSubscriptionWithJoins, sqlx::Error> {
    sqlx::query_as::<_, MemberAdditionalSubscriptionWithJoins>(
        r#"
        SELECT
            mas.id,
            mas.member_id,
            mas.additional_service_id,
            mas.start_date,
            mas.end_date,
            mas.price_paid,
            mas.payment_method_id,
            mas.status,
            mas.frozen,
            mas.frozen_start_date,
            mas.frozen_until_date,
            mas.freeze_duration_requested,
            mas.frozen_reason,
            mas.notes,
            mas.created_at,
            mas.updated_at,
            ads.name as service_name,
            ads.category as service_category,
            ads.color as service_color,
            pm.name as payment_method_name,
            m.full_name as member_name,
            mas.variant_id,
            v.name as variant_name,
            mas.trainer_staff_id,
            st.full_name as trainer_name
        FROM member_additional_subscription mas
        JOIN additional_service ads ON ads.id = mas.additional_service_id
        JOIN member m ON m.id = mas.member_id
        LEFT JOIN payment_method pm ON pm.id = mas.payment_method_id
        LEFT JOIN additional_service_variant v ON v.id = mas.variant_id
        LEFT JOIN staff st ON st.id = mas.trainer_staff_id
        WHERE mas.id = ?
        "#
    )
    .bind(id)
    .fetch_one(pool)
    .await
}

pub async fn insert_member_additional_subscription(
    pool: &SqlitePool,
    member_id: i64,
    additional_service_id: i64,
    start_date: DateTime<Utc>,
    end_date: DateTime<Utc>,
    price_paid: f64,
    payment_method_id: Option<i64>,
    notes: Option<&str>,
    variant_id: Option<i64>,
    trainer_staff_id: Option<i64>,
) -> Result<MemberAdditionalSubscriptionRecord, sqlx::Error> {
    let rec = sqlx::query_as::<_, MemberAdditionalSubscriptionRecord>(
        r#"
        INSERT INTO member_additional_subscription (
            member_id, additional_service_id, start_date, end_date,
            price_paid, payment_method_id, status, frozen, notes,
            variant_id, trainer_staff_id,
            created_at, updated_at
        ) VALUES (?, ?, ?, ?, ?, ?, 'active', 0, ?, ?, ?, CURRENT_TIMESTAMP, CURRENT_TIMESTAMP)
        RETURNING id, member_id, additional_service_id, start_date, end_date,
                  price_paid, payment_method_id, status, frozen, frozen_start_date,
                  frozen_until_date, freeze_duration_requested, frozen_reason, notes,
                  created_at, updated_at
        "#
    )
    .bind(member_id)
    .bind(additional_service_id)
    .bind(start_date)
    .bind(end_date)
    .bind(price_paid)
    .bind(payment_method_id)
    .bind(notes)
    .bind(variant_id)
    .bind(trainer_staff_id)
    .fetch_one(pool)
    .await?;

    Ok(rec)
}

pub async fn renew_member_additional_subscription(
    pool: &SqlitePool,
    id: i64,
    new_end_date: DateTime<Utc>,
    price_paid: f64,
    payment_method_id: Option<i64>,
    notes: Option<&str>,
    variant_id: Option<i64>,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        r#"
        UPDATE member_additional_subscription SET
            end_date = ?,
            price_paid = price_paid + ?,
            payment_method_id = COALESCE(?, payment_method_id),
            variant_id = COALESCE(?, variant_id),
            status = 'active',
            frozen = 0,
            frozen_start_date = NULL,
            frozen_until_date = NULL,
            freeze_duration_requested = NULL,
            frozen_reason = NULL,
            notes = COALESCE(?, notes),
            updated_at = CURRENT_TIMESTAMP
        WHERE id = ?
        "#
    )
    .bind(new_end_date)
    .bind(price_paid)
    .bind(payment_method_id)
    .bind(variant_id)
    .bind(notes)
    .bind(id)
    .execute(pool)
    .await?;

    crate::repository::freeze_history::close_addon(pool, id).await?;
    Ok(())
}

pub async fn freeze_member_additional_subscription(
    pool: &SqlitePool,
    id: i64,
    frozen_start_date: DateTime<Utc>,
    frozen_until_date: Option<DateTime<Utc>>,
    freeze_duration_requested: Option<i64>,
    frozen_reason: Option<&str>,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        r#"
        UPDATE member_additional_subscription SET
            status = 'frozen',
            frozen = 1,
            frozen_start_date = ?,
            frozen_until_date = ?,
            freeze_duration_requested = ?,
            frozen_reason = ?,
            updated_at = CURRENT_TIMESTAMP
        WHERE id = ?
        "#
    )
    .bind(frozen_start_date)
    .bind(frozen_until_date)
    .bind(freeze_duration_requested)
    .bind(frozen_reason)
    .bind(id)
    .execute(pool)
    .await?;

    crate::repository::freeze_history::open_addon(pool, id).await?;
    Ok(())
}

pub async fn unfreeze_member_additional_subscription(
    pool: &SqlitePool,
    id: i64,
    new_end_date: DateTime<Utc>,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        r#"
        UPDATE member_additional_subscription SET
            status = 'active',
            frozen = 0,
            frozen_start_date = NULL,
            frozen_until_date = NULL,
            freeze_duration_requested = NULL,
            frozen_reason = NULL,
            end_date = ?,
            updated_at = CURRENT_TIMESTAMP
        WHERE id = ?
        "#
    )
    .bind(new_end_date)
    .bind(id)
    .execute(pool)
    .await?;

    crate::repository::freeze_history::close_addon(pool, id).await?;
    Ok(())
}

pub async fn cancel_member_additional_subscription(
    pool: &SqlitePool,
    id: i64,
    reason: Option<&str>,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        r#"
        UPDATE member_additional_subscription SET
            status = 'canceled',
            frozen = 0,
            notes = CASE
                WHEN notes IS NULL OR notes = '' THEN ?
                WHEN ? IS NOT NULL THEN notes || ' [Canceled: ' || ? || ']'
                ELSE notes
            END,
            updated_at = CURRENT_TIMESTAMP
        WHERE id = ?
        "#
    )
    .bind(reason)
    .bind(reason)
    .bind(reason)
    .bind(id)
    .execute(pool)
    .await?;

    crate::repository::freeze_history::close_addon(pool, id).await?;
    Ok(())
}

// ---------------------------------------------------------------------------
// Variants
// ---------------------------------------------------------------------------

const VARIANT_SELECT: &str = "SELECT id, additional_service_id, name, period_days, price, status, sort_order \
     FROM additional_service_variant";

/// Every variant of every add-on, in display order. One query for the whole
/// catalog, grouped in memory by the caller.
pub async fn list_all_variants(pool: &SqlitePool) -> Result<Vec<AdditionalServiceVariantRecord>, sqlx::Error> {
    sqlx::query_as::<_, AdditionalServiceVariantRecord>(&format!(
        "{} ORDER BY additional_service_id, sort_order, period_days",
        VARIANT_SELECT
    ))
    .fetch_all(pool)
    .await
}

pub async fn list_variants_for(
    pool: &SqlitePool,
    service_id: i64,
) -> Result<Vec<AdditionalServiceVariantRecord>, sqlx::Error> {
    sqlx::query_as::<_, AdditionalServiceVariantRecord>(&format!(
        "{} WHERE additional_service_id = ? ORDER BY sort_order, period_days",
        VARIANT_SELECT
    ))
    .bind(service_id)
    .fetch_all(pool)
    .await
}

pub async fn get_variant(pool: &SqlitePool, id: i64) -> Result<Option<AdditionalServiceVariantRecord>, sqlx::Error> {
    sqlx::query_as::<_, AdditionalServiceVariantRecord>(&format!("{} WHERE id = ?", VARIANT_SELECT))
        .bind(id)
        .fetch_optional(pool)
        .await
}

pub async fn insert_variant(
    pool: &SqlitePool,
    service_id: i64,
    name: &str,
    period_days: i64,
    price: f64,
    status: &str,
    sort_order: i64,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "INSERT INTO additional_service_variant \
           (additional_service_id, name, period_days, price, status, sort_order) \
         VALUES (?, ?, ?, ?, ?, ?)",
    )
    .bind(service_id)
    .bind(name)
    .bind(period_days)
    .bind(price)
    .bind(status)
    .bind(sort_order)
    .execute(pool)
    .await?;
    Ok(())
}

pub async fn update_variant(
    pool: &SqlitePool,
    id: i64,
    service_id: i64,
    name: &str,
    period_days: i64,
    price: f64,
    status: &str,
    sort_order: i64,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "UPDATE additional_service_variant SET name = ?, period_days = ?, price = ?, status = ?, \
           sort_order = ?, updated_at = CURRENT_TIMESTAMP \
         WHERE id = ? AND additional_service_id = ?",
    )
    .bind(name)
    .bind(period_days)
    .bind(price)
    .bind(status)
    .bind(sort_order)
    .bind(id)
    .bind(service_id)
    .execute(pool)
    .await?;
    Ok(())
}

/// Removes a variant nobody bought, or retires one somebody did.
pub async fn remove_or_retire_variant(pool: &SqlitePool, id: i64) -> Result<(), sqlx::Error> {
    let (used,): (i64,) = sqlx::query_as(
        "SELECT COUNT(*) FROM member_additional_subscription WHERE variant_id = ?",
    )
    .bind(id)
    .fetch_one(pool)
    .await?;
    if used > 0 {
        sqlx::query(
            "UPDATE additional_service_variant SET status = 'inactive', updated_at = CURRENT_TIMESTAMP WHERE id = ?",
        )
        .bind(id)
        .execute(pool)
        .await?;
    } else {
        sqlx::query("DELETE FROM additional_service_variant WHERE id = ?")
            .bind(id)
            .execute(pool)
            .await?;
    }
    Ok(())
}

/// How many subscriptions an add-on has ever had, and how many are live now.
pub async fn count_subscriptions_for_service(
    pool: &SqlitePool,
    service_id: i64,
) -> Result<(i64, i64), sqlx::Error> {
    sqlx::query_as(
        "SELECT COUNT(*), \
                COALESCE(SUM(CASE WHEN status IN ('active', 'frozen') \
                                   AND (frozen = 1 OR julianday(end_date) > julianday('now')) THEN 1 ELSE 0 END), 0) \
           FROM member_additional_subscription WHERE additional_service_id = ?",
    )
    .bind(service_id)
    .fetch_one(pool)
    .await
}

pub async fn set_subscription_trainer(
    pool: &SqlitePool,
    id: i64,
    trainer_staff_id: Option<i64>,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "UPDATE member_additional_subscription SET trainer_staff_id = ?, updated_at = CURRENT_TIMESTAMP WHERE id = ?",
    )
    .bind(trainer_staff_id)
    .bind(id)
    .execute(pool)
    .await?;
    Ok(())
}

/// The latest subscription to each add-on for a set of members, for the list column.
///
/// One query for the page of members being shown (bounded by the page size), never
/// one per row. Only the newest subscription per add-on is returned, since an old
/// expired one replaced by a renewal says nothing useful.
pub async fn latest_subscriptions_for_members(
    pool: &SqlitePool,
    member_ids: &[i64],
) -> Result<Vec<(i64, String, Option<String>, String, i64, DateTime<Utc>, Option<String>)>, sqlx::Error> {
    if member_ids.is_empty() {
        return Ok(Vec::new());
    }
    let placeholders = vec!["?"; member_ids.len()].join(",");
    let sql = format!(
        "SELECT mas.member_id, ads.name, ads.color, mas.status, mas.frozen, mas.end_date, v.name \
           FROM member_additional_subscription mas \
           JOIN additional_service ads ON ads.id = mas.additional_service_id \
           LEFT JOIN additional_service_variant v ON v.id = mas.variant_id \
          WHERE mas.member_id IN ({ph}) \
            AND mas.id = (SELECT m2.id FROM member_additional_subscription m2 \
                           WHERE m2.member_id = mas.member_id \
                             AND m2.additional_service_id = mas.additional_service_id \
                           ORDER BY m2.end_date DESC, m2.id DESC LIMIT 1) \
          ORDER BY mas.member_id, ads.name",
        ph = placeholders
    );
    let mut q = sqlx::query_as(&sql);
    for id in member_ids {
        q = q.bind(id);
    }
    q.fetch_all(pool).await
}
