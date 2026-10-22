use sqlx::{SqlitePool, FromRow};
use chrono::{DateTime, Utc};
use serde::Serialize;

#[derive(Debug, Serialize, FromRow)]
pub struct MemberStatusInfo {
    pub id: i64,
    pub full_name: String,
    pub status: String,
    pub first_registered_at: DateTime<Utc>,
    pub membership_tier: Option<String>,
    pub subscription_start_date: DateTime<Utc>,
    pub subscription_end_date: DateTime<Utc>,
    pub subscription_used_count: i64,
    pub subscription_status: String,
    pub frozen: i64,
    pub frozen_start_date: Option<DateTime<Utc>>,
    pub frozen_until_date: Option<DateTime<Utc>>,
    pub service_max_usage: Option<i64>,
}

#[derive(Debug, Serialize)]
pub struct StatusTransition {
    pub member_id: i64,
    pub from_status: String,
    pub to_status: String,
    pub reason: String,
}

// Get all members that might need status updates
pub async fn get_all_members_for_status_check(pool: &SqlitePool) -> Result<Vec<MemberStatusInfo>, sqlx::Error> {
    sqlx::query_as::<_, MemberStatusInfo>(
        "SELECT 
            m.full_name,
            m.id,
            m.status,
            m.first_registered_at,
            m.membership_tier,
            m.subscription_start_date,
            m.subscription_end_date,
            m.subscription_used_count,
            m.subscription_status,
            m.frozen,
            m.frozen_start_date,
            m.frozen_until_date,
            s.max_usage_count as service_max_usage
        FROM member m
        LEFT JOIN service s ON m.service_id = s.id
        WHERE m.status IN ('active', 'frozen', 'inactive', 'pending')"
    )
    .fetch_all(pool)
    .await
}

// Get a single member for status check by id
pub async fn get_member_for_status_check(pool: &SqlitePool, member_id: i64) -> Result<Option<MemberStatusInfo>, sqlx::Error> {
    sqlx::query_as::<_, MemberStatusInfo>(
        "SELECT 
            m.full_name,
            m.id,
            m.status,
            m.first_registered_at,
            m.membership_tier,
            m.subscription_start_date,
            m.subscription_end_date,
            m.subscription_used_count,
            m.subscription_status,
            m.frozen,
            m.frozen_start_date,
            m.frozen_until_date,
            s.max_usage_count as service_max_usage
        FROM member m
        LEFT JOIN service s ON m.service_id = s.id
        WHERE m.id = ?"
    )
    .bind(member_id)
    .fetch_optional(pool)
    .await
}

// Update member status
pub async fn update_member_status(
    pool: &SqlitePool,
    member_id: i64,
    new_status: &str,
) -> Result<u64, sqlx::Error> {
    let result = sqlx::query(
        "UPDATE member SET status = ?, updated_at = CURRENT_TIMESTAMP WHERE id = ?"
    )
    .bind(new_status)
    .bind(member_id)
    .execute(pool)
    .await?;
    
    // A pending member whose start date arrives begins their first period here.
    if new_status == "active" && result.rows_affected() > 0 {
        crate::repository::plan_history::record_quiet(pool, member_id, crate::repository::plan_history::PeriodChange::Started).await;
    }
    Ok(result.rows_affected())
}

// Update member status and unfreeze
pub async fn update_member_status_and_unfreeze(
    pool: &SqlitePool,
    member_id: i64,
    new_status: &str,
) -> Result<u64, sqlx::Error> {
    let result = sqlx::query(
        "UPDATE member SET 
            status = ?,
            frozen = 0,
            frozen_start_date = NULL,
            frozen_until_date = NULL,
            frozen_reason = NULL,
            freeze_duration_requested = NULL,
            updated_at = CURRENT_TIMESTAMP
        WHERE id = ?"
    )
    .bind(new_status)
    .bind(member_id)
    .execute(pool)
    .await?;
    
    crate::repository::freeze_history::close_membership(pool, member_id).await?;
    Ok(result.rows_affected())
}

// Activate pending member
pub async fn activate_pending_member(
    pool: &SqlitePool,
    member_id: i64,
    subscription_start: DateTime<Utc>,
) -> Result<u64, sqlx::Error> {
    // Get service to calculate end date
    let service_period: (i64,) = sqlx::query_as(
        "SELECT s.period FROM service s 
         JOIN member m ON s.id = m.service_id 
         WHERE m.id = ?"
    )
    .bind(member_id)
    .fetch_one(pool)
    .await?;
    
    let subscription_end = subscription_start + chrono::Duration::days(service_period.0);
    
    let result = sqlx::query(
        "UPDATE member SET 
            status = 'active',
            subscription_start_date = ?,
            subscription_end_date = ?,
            subscription_used_count = 0,
            subscription_status = 'active',
            updated_at = CURRENT_TIMESTAMP 
        WHERE id = ? AND status = 'pending'"
    )
    .bind(subscription_start)
    .bind(subscription_end)
    .bind(member_id)
    .execute(pool)
    .await?;
    
    if result.rows_affected() > 0 {
        crate::repository::plan_history::record_quiet(pool, member_id, crate::repository::plan_history::PeriodChange::Started).await;
    }
    Ok(result.rows_affected())
}

// Freeze member
pub async fn freeze_member(
    pool: &SqlitePool,
    member_id: i64,
    frozen_start: DateTime<Utc>,
    frozen_until: Option<DateTime<Utc>>,
    freeze_duration: Option<i64>,
    reason: &str,
) -> Result<u64, sqlx::Error> {
    let result = sqlx::query(
        "UPDATE member SET 
            status = 'frozen',
            frozen = 1,
            frozen_start_date = ?,
            frozen_until_date = ?,
            frozen_reason = ?,
            freeze_duration_requested = ?,
            updated_at = CURRENT_TIMESTAMP 
        WHERE id = ? AND status = 'active'"
    )
    .bind(frozen_start)
    .bind(frozen_until)
    .bind(reason)
    .bind(freeze_duration)
    .bind(member_id)
    .execute(pool)
    .await?;
    
    // History: the freeze just recorded (only if the member was actually frozen).
    if result.rows_affected() > 0 {
        crate::repository::freeze_history::open_membership(pool, member_id).await?;
    }
    Ok(result.rows_affected())
}

// Unfreeze member (extend subscription by frozen days)
pub async fn unfreeze_member(
    pool: &SqlitePool,
    member_id: i64,
    _extend_subscription: bool,
) -> Result<u64, sqlx::Error> {
    let mut tx = pool.begin().await?;

    // Always extend subscription by the actual frozen time from start until now
    let frozen_info: (Option<DateTime<Utc>>,) = sqlx::query_as(
        "SELECT frozen_start_date FROM member WHERE id = ?"
    )
    .bind(member_id)
    .fetch_one(&mut *tx)
    .await?;

    if let (Some(start),) = frozen_info {
        let now = Utc::now();
        let mut frozen_days = (now - start).num_days();
        if frozen_days < 0 { frozen_days = 0; }
        if frozen_days > 0 {
            sqlx::query(
                "UPDATE member SET 
                    subscription_end_date = datetime(subscription_end_date, '+' || ? || ' days')
                 WHERE id = ?"
            )
            .bind(frozen_days)
            .bind(member_id)
            .execute(&mut *tx)
            .await?;
        }
    }

    // Unfreeze
    let result = sqlx::query(
        "UPDATE member SET 
            status = 'active',
            frozen = 0,
            frozen_start_date = NULL,
            frozen_until_date = NULL,
            frozen_reason = NULL,
            freeze_duration_requested = NULL,
            updated_at = CURRENT_TIMESTAMP 
        WHERE id = ? AND status = 'frozen'"
    )
    .bind(member_id)
    .execute(&mut *tx)
    .await?;
    
    tx.commit().await?;
    crate::repository::freeze_history::close_membership(pool, member_id).await?;
    // The freeze pushed the period's end back.
    if result.rows_affected() > 0 {
        crate::repository::plan_history::record_quiet(pool, member_id, crate::repository::plan_history::PeriodChange::Adjusted).await;
    }
    Ok(result.rows_affected())
}

// Deactivate member
pub async fn deactivate_member(
    pool: &SqlitePool,
    member_id: i64,
    _reason: &str,
) -> Result<u64, sqlx::Error> {
    let result = sqlx::query(
        "UPDATE member SET 
            status = 'inactive',
            subscription_status = 'cancelled',
            updated_at = CURRENT_TIMESTAMP 
        WHERE id = ?"
    )
    .bind(member_id)
    .execute(pool)
    .await?;
    
    crate::repository::freeze_history::close_membership(pool, member_id).await?;
    Ok(result.rows_affected())
}

// Reactivate member with new service
pub async fn reactivate_member(
    pool: &SqlitePool,
    member_id: i64,
    new_service_id: i64,
    subscription_start: DateTime<Utc>,
) -> Result<u64, sqlx::Error> {
    // Get service period
    let service_period: (i64,) = sqlx::query_as(
        "SELECT period FROM service WHERE id = ?"
    )
    .bind(new_service_id)
    .fetch_one(pool)
    .await?;
    
    let subscription_end = subscription_start + chrono::Duration::days(service_period.0);
    
    let result = sqlx::query(
        "UPDATE member SET 
            status = 'active',
            service_id = ?,
            subscription_start_date = ?,
            subscription_end_date = ?,
            subscription_used_count = 0,
            subscription_status = 'active',
            frozen = 0,
            frozen_start_date = NULL,
            frozen_until_date = NULL,
            frozen_reason = NULL,
            freeze_duration_requested = NULL,
            updated_at = CURRENT_TIMESTAMP 
        WHERE id = ?"
    )
    .bind(new_service_id)
    .bind(subscription_start)
    .bind(subscription_end)
    .bind(member_id)
    .execute(pool)
    .await?;
    
    crate::repository::freeze_history::close_membership(pool, member_id).await?;
    if result.rows_affected() > 0 {
        crate::repository::plan_history::record_quiet(pool, member_id, crate::repository::plan_history::PeriodChange::Started).await;
    }
    Ok(result.rows_affected())
}
