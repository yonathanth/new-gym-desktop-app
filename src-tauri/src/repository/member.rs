use serde::{Serialize, Deserialize};
use sqlx::{FromRow, SqlitePool, Row};
use chrono::{DateTime, Utc};

#[derive(Debug, Clone, Serialize, Deserialize, FromRow)]
pub struct MemberRecord {
    pub id: i64,
    pub full_name: String,
    pub phone_number: String,
    pub email: Option<String>,
    pub first_registered_at: DateTime<Utc>,
    pub membership_tier: Option<String>,
    pub profile_image_url: Option<String>,
    pub fingerprint_template: Option<Vec<u8>>,
    pub subscription_start_date: DateTime<Utc>,
    pub subscription_end_date: DateTime<Utc>,
    pub subscription_used_count: i64,
    pub subscription_status: String,
    pub frozen: i64,
    pub frozen_start_date: Option<DateTime<Utc>>,
    pub frozen_until_date: Option<DateTime<Utc>>,
    pub frozen_reason: Option<String>,
    pub freeze_duration_requested: Option<i64>,
    pub status: String,
    pub service_id: Option<i64>,
    pub goals: Option<String>,
    pub blood_type: Option<String>,
    pub age: Option<i64>,
    pub height: Option<String>,
    pub telegram_username: Option<String>,
    pub remark: Option<String>,
    pub objective: Option<String>,
    /// How they heard about the gym; None when it was not recorded.
    pub heard_from: Option<String>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize, FromRow)]
pub struct MemberSummaryRecord {
    pub id: i64,
    pub full_name: String,
    pub phone_number: String,
    pub subscription_start_date: DateTime<Utc>,
    pub subscription_end_date: DateTime<Utc>,
    pub subscription_used_count: i64,
    pub service_name: Option<String>,
    pub service_period: Option<i64>,
    pub service_max_usage: Option<i64>,
    pub status: String,
    pub days_left: i64,
    pub has_fingerprint: bool,
    pub fingerprint_corrupted: bool,
}

fn calculate_days_left(
    subscription_end: DateTime<Utc>,
    subscription_used: i64,
    service_max_usage: Option<i64>,
) -> i64 {
    let now = Utc::now();
    let days_until_end = (subscription_end - now).num_days();
    
    match service_max_usage {
        Some(max_usage) => {
            let usage_left = max_usage - subscription_used;
            std::cmp::min(days_until_end, usage_left)
        }
        None => days_until_end,
    }
}

pub async fn insert_member(
    pool: &SqlitePool,
    full_name: &str,
    phone_number: &str,
    email: Option<&str>,
    profile_image_url: Option<&str>,
    fingerprint_template: Option<&[u8]>,
    service_id: i64,
    status: &str,
    custom_start: Option<DateTime<Utc>>,
    goals: Option<&str>,
    blood_type: Option<&str>,
    age: Option<i64>,
    height: Option<&str>,
    telegram_username: Option<&str>,
    remark: Option<&str>,
    objective: Option<&str>,
    heard_from: Option<&str>,
) -> Result<MemberRecord, sqlx::Error> {
    let mut tx = pool.begin().await?;
    
    // Get service details to calculate subscription dates
    let service: (i64,) = sqlx::query_as(
        "SELECT period FROM service WHERE id = ? AND status = 'active'"
    )
    .bind(service_id)
    .fetch_one(&mut *tx)
    .await?;
    
    let start = custom_start.unwrap_or_else(Utc::now);
    let subscription_end = start + chrono::Duration::days(service.0);
    
    sqlx::query(
        "INSERT INTO member (
            full_name, phone_number, email, profile_image_url, fingerprint_template,
            subscription_start_date, subscription_end_date, subscription_used_count, 
            subscription_status, status, service_id, goals, blood_type,
            age, height, telegram_username, remark, objective, heard_from
        ) VALUES (?, ?, ?, ?, ?, ?, ?, 0, 'active', ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)"
    )
    .bind(full_name)
    .bind(phone_number)
    .bind(email)
    .bind(profile_image_url)
    .bind(fingerprint_template)
    .bind(start)
    .bind(subscription_end)
    .bind(status)
    .bind(service_id)
    .bind(goals)
    .bind(blood_type)
    .bind(age)
    .bind(height)
    .bind(telegram_username)
    .bind(remark)
    .bind(objective)
    .bind(heard_from)
    .execute(&mut *tx)
    .await?;

    let id: (i64,) = sqlx::query_as("SELECT last_insert_rowid()")
        .fetch_one(&mut *tx)
        .await?;

    let member = sqlx::query_as::<_, MemberRecord>(
        "SELECT * FROM member WHERE id = ?"
    )
    .bind(id.0)
    .fetch_one(&mut *tx)
    .await?;

    // Auto-inactivate immediately if min(remaining days, usage left) <= 0 and requested active
    if status == "active" {
        let now = Utc::now();
        let remaining_days = (member.subscription_end_date - now).num_days();
        let max_usage_opt: Option<i64> = match member.service_id {
            Some(sid) => {
                let (mu_opt,): (Option<i64>,) = sqlx::query_as(
                    "SELECT s.max_usage_count FROM service s WHERE s.id = ?"
                )
                .bind(sid)
                .fetch_one(&mut *tx)
                .await?;
                mu_opt
            }
            None => None,
        };
        let usage_left = max_usage_opt.map(|m| m - member.subscription_used_count);
        let min_left = match usage_left { Some(u) => std::cmp::min(remaining_days, u), None => remaining_days };
        if min_left <= 0 {
            sqlx::query("UPDATE member SET status = 'inactive' WHERE id = ?")
                .bind(member.id)
                .execute(&mut *tx)
                .await?;
        }
    }

    tx.commit().await?;
    crate::repository::plan_history::record_quiet(pool, member.id, crate::repository::plan_history::PeriodChange::Started).await;
    Ok(member)
}

pub async fn get_member_by_id(pool: &SqlitePool, id: i64) -> Result<MemberRecord, sqlx::Error> {
    sqlx::query_as::<_, MemberRecord>("SELECT * FROM member WHERE id = ?")
        .bind(id)
        .fetch_one(pool)
        .await
}

pub async fn update_member_membership_tier(
    pool: &SqlitePool,
    member_id: i64,
    tier: Option<&str>,
) -> Result<u64, sqlx::Error> {
    let result = sqlx::query(
        "UPDATE member SET membership_tier = ?, updated_at = CURRENT_TIMESTAMP WHERE id = ?",
    )
    .bind(tier)
    .bind(member_id)
    .execute(pool)
    .await?;
    Ok(result.rows_affected())
}

/// The members list's combined filter. Each list is "any of these"; the lists
/// combine with AND, so "Boxing add-on, expired, with trainer Abel" narrows as read.
/// Empty lists do not filter.
#[derive(Debug, Clone, Default, Deserialize)]
pub struct MemberFilter {
    /// Main membership plans.
    #[serde(default)]
    pub service_ids: Vec<i64>,
    /// Add-ons (any variant).
    #[serde(default)]
    pub addon_ids: Vec<i64>,
    /// Specific add-on variants.
    #[serde(default)]
    pub variant_ids: Vec<i64>,
    /// The member's own trainer, or the trainer on any of their add-ons.
    #[serde(default)]
    pub trainer_ids: Vec<i64>,
    /// Membership statuses: active, inactive, frozen, pending.
    #[serde(default)]
    pub member_statuses: Vec<String>,
    /// Add-on statuses: active, expired, frozen, canceled. Combined with the add-on
    /// choices, it means "has one of those add-ons in this state".
    #[serde(default)]
    pub addon_statuses: Vec<String>,
}

/// An add-on subscription's state as the lists show it, from its stored columns.
/// Dates go through `julianday` because stored timestamps and SQLite's own clock
/// are formatted differently.
const ADDON_STATE_SQL: &str = "CASE WHEN mas.frozen = 1 THEN 'frozen' \
     WHEN mas.status = 'canceled' THEN 'canceled' \
     WHEN julianday(mas.end_date) <= julianday('now') THEN 'expired' \
     ELSE 'active' END";

fn push_in_i64(qb: &mut sqlx::QueryBuilder<'_, sqlx::Sqlite>, column: &str, ids: &[i64]) {
    qb.push(column).push(" IN (");
    let mut sep = qb.separated(", ");
    for id in ids {
        sep.push_bind(*id);
    }
    sep.push_unseparated(")");
}

fn push_in_str(qb: &mut sqlx::QueryBuilder<'_, sqlx::Sqlite>, column: &str, values: &[String]) {
    qb.push(column).push(" IN (");
    let mut sep = qb.separated(", ");
    for v in values {
        sep.push_bind(v.clone());
    }
    sep.push_unseparated(")");
}

/// Appends every active filter as ` AND ...` to a query over `member m`.
fn push_member_filters(
    qb: &mut sqlx::QueryBuilder<'_, sqlx::Sqlite>,
    search: Option<&str>,
    service_filter: Option<i64>,
    status_filter: Option<&str>,
    filter: &MemberFilter,
) {
    if let Some(term) = search.map(str::trim).filter(|t| !t.is_empty()) {
        let pattern = format!("%{}%", term);
        qb.push(" AND (m.full_name LIKE ")
            .push_bind(pattern.clone())
            .push(" OR m.phone_number LIKE ")
            .push_bind(pattern.clone())
            .push(" OR CAST(m.id AS TEXT) LIKE ")
            .push_bind(pattern)
            .push(")");
    }
    if let Some(id) = service_filter {
        qb.push(" AND m.service_id = ").push_bind(id);
    }
    if let Some(status) = status_filter {
        qb.push(" AND m.status = ").push_bind(status.to_string());
    }
    if !filter.service_ids.is_empty() {
        qb.push(" AND ");
        push_in_i64(qb, "m.service_id", &filter.service_ids);
    }
    if !filter.member_statuses.is_empty() {
        qb.push(" AND ");
        push_in_str(qb, "m.status", &filter.member_statuses);
    }
    if !filter.trainer_ids.is_empty() {
        qb.push(" AND (");
        push_in_i64(qb, "m.trainer_staff_id", &filter.trainer_ids);
        qb.push(
            " OR EXISTS (SELECT 1 FROM member_additional_subscription tr \
               WHERE tr.member_id = m.id AND tr.status <> 'canceled' AND ",
        );
        push_in_i64(qb, "tr.trainer_staff_id", &filter.trainer_ids);
        qb.push("))");
    }

    let wants_addon = !filter.addon_ids.is_empty() || !filter.variant_ids.is_empty();
    if wants_addon || !filter.addon_statuses.is_empty() {
        // Only the newest subscription per add-on counts: an old expired one that was
        // later replaced says nothing about the member now.
        qb.push(
            " AND EXISTS (SELECT 1 FROM member_additional_subscription mas \
               WHERE mas.member_id = m.id \
                 AND mas.id = (SELECT m2.id FROM member_additional_subscription m2 \
                                WHERE m2.member_id = mas.member_id \
                                  AND m2.additional_service_id = mas.additional_service_id \
                                ORDER BY m2.end_date DESC, m2.id DESC LIMIT 1)",
        );
        if wants_addon {
            qb.push(" AND (");
            let mut first = true;
            if !filter.addon_ids.is_empty() {
                push_in_i64(qb, "mas.additional_service_id", &filter.addon_ids);
                first = false;
            }
            if !filter.variant_ids.is_empty() {
                if !first {
                    qb.push(" OR ");
                }
                push_in_i64(qb, "mas.variant_id", &filter.variant_ids);
            }
            qb.push(")");
        }
        if !filter.addon_statuses.is_empty() {
            qb.push(" AND ");
            push_in_str(qb, ADDON_STATE_SQL, &filter.addon_statuses);
        }
        qb.push(")");
    }
}

pub async fn list_members(
    pool: &SqlitePool,
    search: Option<&str>,
    service_filter: Option<i64>,
    status_filter: Option<&str>,
    filter: &MemberFilter,
    sort_by: Option<&str>,
    sort_order: Option<&str>,
    limit: Option<i64>,
    offset: Option<i64>,
) -> Result<Vec<MemberSummaryRecord>, sqlx::Error> {
    let limit = limit.unwrap_or(100);
    let offset = offset.unwrap_or(0);
    let sort_order = if sort_order == Some("desc") { "desc" } else { "asc" };

    // Approximate "due" by subscription_end_date at SQL level for performance
    let sort_column = match sort_by {
        Some("start_date") => "m.subscription_start_date",
        Some("name") => "m.full_name",
        Some("due") => "m.subscription_end_date",
        Some("id") => "m.id",
        _ => "m.created_at",
    };

    let mut qb = sqlx::QueryBuilder::<sqlx::Sqlite>::new(
        "SELECT
        m.id,
        m.full_name,
        m.phone_number,
        m.subscription_start_date,
        m.subscription_end_date,
        m.subscription_used_count,
        s.name as service_name,
        s.period as service_period,
        s.max_usage_count as service_max_usage,
        m.status,
        CASE WHEN m.fingerprint_template IS NOT NULL THEN 1 ELSE 0 END as has_fingerprint,
        CASE
            WHEN m.fingerprint_template IS NULL THEN 0
            WHEN length(m.fingerprint_template) = 6 AND m.fingerprint_template = X'7A7AE896579D' THEN 1
            WHEN length(m.fingerprint_template) < 50 THEN 1
            ELSE 0
        END as fingerprint_corrupted
    FROM member m
    LEFT JOIN service s ON m.service_id = s.id
    WHERE 1 = 1",
    );
    push_member_filters(&mut qb, search, service_filter, status_filter, filter);
    qb.push(format!(" ORDER BY {} {} LIMIT ", sort_column, sort_order))
        .push_bind(limit)
        .push(" OFFSET ")
        .push_bind(offset);

    let rows = qb.build().fetch_all(pool).await?;

    let mut results = Vec::new();
    for row in rows {
        let id: i64 = row.get("id");
        let full_name: String = row.get("full_name");
        let phone_number: String = row.get("phone_number");
        let subscription_start_date: DateTime<Utc> = row.get("subscription_start_date");
        let subscription_end_date: DateTime<Utc> = row.get("subscription_end_date");
        let subscription_used_count: i64 = row.get("subscription_used_count");
        let service_name: Option<String> = row.get("service_name");
        let service_period: Option<i64> = row.get("service_period");
        let service_max_usage: Option<i64> = row.get("service_max_usage");
        let status: String = row.get("status");
        let has_fingerprint: bool = row.get::<i64, _>("has_fingerprint") != 0;
        let fingerprint_corrupted: bool = row.get::<i64, _>("fingerprint_corrupted") != 0;

        let days_left = calculate_days_left(
            subscription_end_date,
            subscription_used_count,
            service_max_usage,
        );

        results.push(MemberSummaryRecord {
            id,
            full_name,
            phone_number,
            subscription_start_date,
            subscription_end_date,
            subscription_used_count,
            service_name,
            service_period,
            service_max_usage,
            status,
            days_left,
            has_fingerprint,
            fingerprint_corrupted,
        });
    }

    Ok(results)
}

pub async fn count_members_filtered(
    pool: &SqlitePool,
    search: Option<&str>,
    service_filter: Option<i64>,
    status_filter: Option<&str>,
    filter: &MemberFilter,
) -> Result<i64, sqlx::Error> {
    let mut qb = sqlx::QueryBuilder::<sqlx::Sqlite>::new("SELECT COUNT(*) FROM member m WHERE 1 = 1");
    push_member_filters(&mut qb, search, service_filter, status_filter, filter);
    let (count,): (i64,) = qb.build_query_as().fetch_one(pool).await?;
    Ok(count)
}

pub async fn update_member(
    pool: &SqlitePool,
    id: i64,
    full_name: &str,
    phone_number: &str,
    email: Option<&str>,
    profile_image_url: Option<&str>,
    fingerprint_template: Option<&[u8]>,
    service_id: Option<i64>,
    new_subscription_start: Option<DateTime<Utc>>,
    new_subscription_used_count: Option<i64>,
    goals: Option<&str>,
    blood_type: Option<&str>,
    age: Option<i64>,
    height: Option<&str>,
    telegram_username: Option<&str>,
    remark: Option<&str>,
    objective: Option<&str>,
    heard_from: Option<&str>,
) -> Result<MemberRecord, sqlx::Error> {
    
    let mut tx = pool.begin().await?;
    
    // Fetch current service to avoid duplicate queries and detect changes
    let (current_sid_opt, status_before): (Option<i64>, String) = sqlx::query_as(
        "SELECT service_id, status FROM member WHERE id = ?"
    )
    .bind(id)
    .fetch_one(&mut *tx)
    .await?;

    // Decide if the provided service_id actually changes the service
    let service_changed = match (service_id, current_sid_opt) {
        (Some(new_id), Some(curr_id)) => new_id != curr_id,
        (Some(_), None) => true,
        _ => false,
    };

    // If service actually changes, recalc dates and reset usage
    let mut subscription_end_update = String::new();
    if service_changed {
        let new_service_id = service_id.unwrap();
        let service: (i64,) = sqlx::query_as(
            "SELECT period FROM service WHERE id = ? AND status = 'active'"
        )
        .bind(new_service_id)
        .fetch_one(&mut *tx)
        .await?;
        let start_dt = if let Some(dt) = new_subscription_start {
            dt
        } else {
            let (curr_start,): (DateTime<Utc>,) = sqlx::query_as(
                "SELECT subscription_start_date FROM member WHERE id = ?"
            )
            .bind(id)
            .fetch_one(&mut *tx)
            .await?;
            curr_start
        };
        let new_end = start_dt + chrono::Duration::days(service.0);
        subscription_end_update = format!(
            ", subscription_start_date = '{}', subscription_end_date = '{}', subscription_used_count = 0",
            start_dt.format("%Y-%m-%d %H:%M:%S%.3f"),
            new_end.format("%Y-%m-%d %H:%M:%S%.3f")
        );
    } else if let Some(start_dt) = new_subscription_start {
        // If only the start date is provided, recalc end date with current service (do not reset usage)
        if let Some(sid) = current_sid_opt {
            let (period,): (i64,) = sqlx::query_as("SELECT period FROM service WHERE id = ?")
                .bind(sid)
                .fetch_one(&mut *tx)
                .await?;
            let new_end = start_dt + chrono::Duration::days(period);
            subscription_end_update = format!(
                ", subscription_start_date = '{}', subscription_end_date = '{}'",
                start_dt.format("%Y-%m-%d %H:%M:%S%.3f"),
                new_end.format("%Y-%m-%d %H:%M:%S%.3f")
            );
        }
    }
    
    // Handle fingerprint template logic: None=preserve, Some([])=clear, Some([data])=update
    let (fingerprint_sql, should_bind_fingerprint) = match fingerprint_template {
        None => {
            ("COALESCE(?, fingerprint_template)", true)
        },
        Some(template) if template.is_empty() => {
            ("NULL", false)
        },
        Some(_template) => {
            ("?", true)
        }
    };
    
    let query = format!(
        "UPDATE member SET 
            full_name = ?, phone_number = ?, 
            email = COALESCE(?, email), 
            profile_image_url = COALESCE(?, profile_image_url), 
            fingerprint_template = {}, 
            service_id = COALESCE(?, service_id), 
            goals = COALESCE(?, goals), 
            blood_type = COALESCE(?, blood_type), 
            age = COALESCE(?, age), 
            height = COALESCE(?, height), 
            telegram_username = COALESCE(?, telegram_username), 
            remark = COALESCE(?, remark), 
            objective = COALESCE(?, objective), 
            heard_from = NULLIF(COALESCE(?, heard_from), ''), 
            updated_at = CURRENT_TIMESTAMP
            {} 
        WHERE id = ?",
        fingerprint_sql,
        subscription_end_update
    );
    
    let mut query_builder = sqlx::query(&query)
        .bind(full_name)
        .bind(phone_number)
        .bind(email)
        .bind(profile_image_url);
    
    // Only bind fingerprint parameter if needed
    if should_bind_fingerprint {
        query_builder = query_builder.bind(fingerprint_template);
    }
    
    let result = query_builder
        .bind(service_id)
        .bind(goals)
        .bind(blood_type)
        .bind(age)
        .bind(height)
        .bind(telegram_username)
        .bind(remark)
        .bind(objective)
        .bind(heard_from)
        .bind(id)
        .execute(&mut *tx)
        .await?;

    if result.rows_affected() == 0 {
        return Err(sqlx::Error::RowNotFound);
    }

    // If caller provided explicit usage count, apply it now
    if let Some(used) = new_subscription_used_count {
        sqlx::query("UPDATE member SET subscription_used_count = ?, updated_at = CURRENT_TIMESTAMP WHERE id = ?")
            .bind(used)
            .bind(id)
            .execute(&mut *tx)
            .await?;
    }

    let mut member = sqlx::query_as::<_, MemberRecord>("SELECT * FROM member WHERE id = ?")
        .bind(id)
        .fetch_one(&mut *tx)
        .await?;

    // After update, optionally mark inactive if expired or usage depleted
    // remaining days
    let now = Utc::now();
    let remaining_days = (member.subscription_end_date - now).num_days();
    // usage left if limited
    let max_usage_opt: Option<i64> = match member.service_id {
        Some(sid) => {
            let (mu_opt,): (Option<i64>,) = sqlx::query_as(
                "SELECT s.max_usage_count FROM service s WHERE s.id = ?"
            )
            .bind(sid)
            .fetch_one(&mut *tx)
            .await?;
            mu_opt
        }
        None => None,
    };
    let usage_left = max_usage_opt.map(|m| m - member.subscription_used_count);
    let min_left = match usage_left {
        Some(u) => std::cmp::min(remaining_days, u),
        None => remaining_days,
    };
    if min_left <= 0 && member.status == "active" {
        sqlx::query("UPDATE member SET status = 'inactive' WHERE id = ?")
            .bind(id)
            .execute(&mut *tx)
            .await?;
        member = sqlx::query_as::<_, MemberRecord>("SELECT * FROM member WHERE id = ?")
            .bind(id)
            .fetch_one(&mut *tx)
            .await?;
    } else if min_left > 0 && member.status == "inactive" {
        sqlx::query("UPDATE member SET status = 'active' WHERE id = ?")
            .bind(id)
            .execute(&mut *tx)
            .await?;
        member = sqlx::query_as::<_, MemberRecord>("SELECT * FROM member WHERE id = ?")
            .bind(id)
            .fetch_one(&mut *tx)
            .await?;
    }

    tx.commit().await?;
    if service_changed || new_subscription_start.is_some() {
        // Editing the plan or start is a correction to the period on record, which keeps
        // its payment and so its value, however far the start moves. Only a member whose
        // plan had ended starts a new period here; the edit books no payment for it.
        let change = if status_before == "inactive" {
            crate::repository::plan_history::PeriodChange::Started
        } else {
            crate::repository::plan_history::PeriodChange::Corrected
        };
        crate::repository::plan_history::record_quiet(pool, id, change).await;
    }
    Ok(member)
}

pub async fn update_member_freeze_fields(
    pool: &SqlitePool,
    id: i64,
    frozen_start_date: Option<DateTime<Utc>>,
    freeze_duration_requested: Option<i64>,
    frozen_reason: Option<&str>,
) -> Result<u64, sqlx::Error> {
    let res = sqlx::query(
        "UPDATE member SET \
            frozen_start_date = COALESCE(?, frozen_start_date), \
            frozen_reason = COALESCE(?, frozen_reason), \
            freeze_duration_requested = COALESCE(?, freeze_duration_requested), \
            frozen_until_date = CASE \
                WHEN COALESCE(?, frozen_start_date) IS NOT NULL AND COALESCE(?, freeze_duration_requested) IS NOT NULL THEN \
                    datetime(COALESCE(?, frozen_start_date), '+' || COALESCE(?, freeze_duration_requested) || ' days') \
                ELSE frozen_until_date \
            END, \
            updated_at = CURRENT_TIMESTAMP \
         WHERE id = ?"
    )
    .bind(frozen_start_date)
    .bind(frozen_reason)
    .bind(freeze_duration_requested)
    .bind(frozen_start_date)
    .bind(freeze_duration_requested)
    .bind(frozen_start_date)
    .bind(freeze_duration_requested)
    .bind(id)
    .execute(pool)
    .await?;
    Ok(res.rows_affected())
}

pub async fn delete_member(pool: &SqlitePool, id: i64) -> Result<u64, sqlx::Error> {
    let mut tx = pool.begin().await?;
    
    // Delete related attendance records first (due to CASCADE)
    sqlx::query("DELETE FROM attendance WHERE member_id = ?")
        .bind(id)
        .execute(&mut *tx)
        .await?;
    
    // Delete the member
    let result = sqlx::query("DELETE FROM member WHERE id = ?")
        .bind(id)
        .execute(&mut *tx)
        .await?;
    
    tx.commit().await?;
    Ok(result.rows_affected())
}

#[derive(Debug, Serialize, FromRow, Clone)]
pub struct MemberTemplateRecord {
    pub id: i64,
    pub fingerprint_template: Vec<u8>,
}

pub async fn list_active_member_templates(pool: &SqlitePool) -> Result<Vec<MemberTemplateRecord>, sqlx::Error> {
    let rows = sqlx::query_as::<_, MemberTemplateRecord>(
        "SELECT id, fingerprint_template as fingerprint_template FROM member WHERE fingerprint_template IS NOT NULL"
    )
    .fetch_all(pool)
    .await?;
    Ok(rows)
}

pub async fn check_phone_exists(pool: &SqlitePool, phone_number: &str, exclude_id: Option<i64>) -> Result<bool, sqlx::Error> {
    let query = match exclude_id {
        Some(_id) => "SELECT COUNT(1) FROM member WHERE phone_number = ? AND id != ?",
        None => "SELECT COUNT(1) FROM member WHERE phone_number = ?",
    };
    
    let mut query_builder = sqlx::query_as::<_, (i64,)>(query).bind(phone_number);
    if let Some(id) = exclude_id {
        query_builder = query_builder.bind(id);
    }
    
    let (count,) = query_builder.fetch_one(pool).await?;
    Ok(count > 0)
}

#[derive(Debug, Clone, Serialize)]
pub struct MemberCountsRecord {
    pub total: i64,
    pub active: i64,
    pub inactive: i64,
    pub frozen: i64,
    pub pending: i64,
}

pub async fn get_member_counts(pool: &SqlitePool) -> Result<MemberCountsRecord, sqlx::Error> {
    let (total, active, inactive, frozen, pending): (i64, i64, i64, i64, i64) = sqlx::query_as(
        "SELECT \
            COUNT(*) as total, \
            SUM(CASE WHEN status = 'active' THEN 1 ELSE 0 END) as active, \
            SUM(CASE WHEN status = 'inactive' THEN 1 ELSE 0 END) as inactive, \
            SUM(CASE WHEN status = 'frozen' THEN 1 ELSE 0 END) as frozen, \
            SUM(CASE WHEN status = 'pending' THEN 1 ELSE 0 END) as pending \
         FROM member"
    )
    .fetch_one(pool)
    .await?;

    Ok(MemberCountsRecord { total, active, inactive, frozen, pending })
}

pub async fn count_members_total(pool: &SqlitePool) -> Result<i64, sqlx::Error> {
    let (count,): (i64,) = sqlx::query_as("SELECT COUNT(1) FROM member")
        .fetch_one(pool)
        .await?;
    Ok(count)
}

/// Lightweight record for renewal SMS: members with subscription end and service name (active and inactive).
#[derive(Debug, Clone, Serialize, FromRow)]
pub struct MemberRenewalRecord {
    pub id: i64,
    pub full_name: String,
    pub phone_number: String,
    pub subscription_end_date: DateTime<Utc>,
    pub service_name: Option<String>,
    /// The package's own reminder days (JSON list), when it has them; otherwise the
    /// gym-wide list in Settings → SMS applies.
    pub service_reminder_days: Option<String>,
}

/// Members a renewal reminder can go to: active, not frozen, with a phone number.
/// Lapsed members are reached by the inactive-member messages instead.
pub async fn list_active_members_for_renewal(pool: &SqlitePool) -> Result<Vec<MemberRenewalRecord>, sqlx::Error> {
    sqlx::query_as::<_, MemberRenewalRecord>(
        "SELECT m.id, m.full_name, m.phone_number, m.subscription_end_date, s.name as service_name,
                s.sms_reminder_days as service_reminder_days
         FROM member m
         LEFT JOIN service s ON m.service_id = s.id
         WHERE m.status = 'active' AND COALESCE(m.frozen, 0) = 0
           AND TRIM(COALESCE(m.phone_number, '')) <> ''
         ORDER BY m.subscription_end_date ASC",
    )
    .fetch_all(pool)
    .await
}
/// One member row exactly as stored, column by column, for putting back with
/// [`restore_member`].
///
/// Read generically rather than through `MemberRecord`, so a column added by a later
/// migration is carried without anyone remembering to widen a struct.
pub struct MemberSnapshot {
    id: i64,
    columns: Vec<(String, SnapshotValue)>,
    /// The latest plan period on record, so a period the change added goes too.
    plan: Option<crate::repository::plan_history::LatestRow>,
}

enum SnapshotValue {
    Null,
    Int(i64),
    Real(f64),
    Text(String),
    Blob(Vec<u8>),
}

pub async fn snapshot_member(pool: &SqlitePool, id: i64) -> Result<MemberSnapshot, sqlx::Error> {
    use sqlx::{Column, TypeInfo, ValueRef};
    let row = sqlx::query("SELECT * FROM member WHERE id = ?")
        .bind(id)
        .fetch_one(pool)
        .await?;
    let mut columns = Vec::with_capacity(row.columns().len());
    for (i, col) in row.columns().iter().enumerate() {
        let raw = row.try_get_raw(i)?;
        let value = if raw.is_null() {
            SnapshotValue::Null
        } else {
            match raw.type_info().name() {
                "INTEGER" | "BIGINT" | "INT8" | "BOOLEAN" => SnapshotValue::Int(row.try_get(i)?),
                "REAL" | "DOUBLE" | "FLOAT" => SnapshotValue::Real(row.try_get(i)?),
                "BLOB" => SnapshotValue::Blob(row.try_get(i)?),
                _ => SnapshotValue::Text(row.try_get(i)?),
            }
        };
        columns.push((col.name().to_string(), value));
    }
    let plan = crate::repository::plan_history::latest(pool, id).await?;
    Ok(MemberSnapshot { id, columns, plan })
}

/// Writes a snapshot back over the member it was taken from.
pub async fn restore_member(pool: &SqlitePool, snap: &MemberSnapshot) -> Result<(), sqlx::Error> {
    let cols: Vec<&(String, SnapshotValue)> = snap.columns.iter().filter(|(c, _)| c != "id").collect();
    let sets = cols
        .iter()
        .map(|(c, _)| format!("\"{}\" = ?", c))
        .collect::<Vec<_>>()
        .join(", ");
    let sql = format!("UPDATE member SET {} WHERE id = ?", sets);
    let mut q = sqlx::query(&sql);
    for (_, v) in cols {
        q = match v {
            SnapshotValue::Null => q.bind(Option::<String>::None),
            SnapshotValue::Int(i) => q.bind(*i),
            SnapshotValue::Real(f) => q.bind(*f),
            SnapshotValue::Text(s) => q.bind(s.clone()),
            SnapshotValue::Blob(b) => q.bind(b.clone()),
        };
    }
    q.bind(snap.id).execute(pool).await?;
    crate::repository::plan_history::undo_to(pool, snap.id, snap.plan.as_ref()).await?;
    Ok(())
}
