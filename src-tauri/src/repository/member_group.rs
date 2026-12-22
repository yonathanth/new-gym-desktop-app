//! Groups of members who started a group plan together.
//!
//! The subscription itself stays on each member's row; these tables only say who
//! belongs together, so everything that manages one member keeps working unchanged.

use chrono::{DateTime, Utc};
use serde::Serialize;
use sqlx::{FromRow, SqlitePool};

#[derive(Debug, Clone, Serialize, FromRow)]
pub struct MemberGroupRecord {
    pub id: i64,
    pub name: String,
    pub service_id: Option<i64>,
    pub notes: Option<String>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    #[sqlx(default)]
    pub paid_pending_at: Option<DateTime<Utc>>,
    #[sqlx(default)]
    pub service_name: Option<String>,
    #[sqlx(default)]
    pub group_size: Option<i64>,
    #[sqlx(default)]
    pub group_pricing: Option<String>,
    #[sqlx(default)]
    pub group_open_ended: bool,
}

#[derive(Debug, Clone, Serialize, FromRow)]
pub struct GroupMemberRecord {
    pub group_id: i64,
    pub member_id: i64,
    pub full_name: String,
    pub phone_number: String,
    pub status: String,
    pub subscription_start_date: DateTime<Utc>,
    pub subscription_end_date: DateTime<Utc>,
    pub joined_at: DateTime<Utc>,
    pub left_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, Serialize, FromRow)]
pub struct GroupIndexRecord {
    pub member_id: i64,
    pub group_id: i64,
    pub group_name: String,
}

const GROUP_SELECT: &str = "SELECT g.id, g.name, g.service_id, g.notes, g.created_at, g.updated_at, g.paid_pending_at, \
       s.name AS service_name, s.group_size, s.group_pricing, \
       COALESCE(s.group_open_ended, 0) AS group_open_ended \
  FROM member_group g LEFT JOIN service s ON s.id = g.service_id";

/// Groups whose name, or the name, phone or id of anyone currently in them, matches.
pub async fn list_groups(
    pool: &SqlitePool,
    search: Option<&str>,
) -> Result<Vec<MemberGroupRecord>, sqlx::Error> {
    match search.map(str::trim).filter(|s| !s.is_empty()) {
        None => {
            sqlx::query_as::<_, MemberGroupRecord>(&format!(
                "{} ORDER BY g.updated_at DESC, g.id DESC",
                GROUP_SELECT
            ))
            .fetch_all(pool)
            .await
        }
        Some(term) => {
            let like = format!("%{}%", term);
            sqlx::query_as::<_, MemberGroupRecord>(&format!(
                "{} WHERE g.name LIKE ?1 OR EXISTS ( \
                   SELECT 1 FROM member_group_member gm JOIN member m ON m.id = gm.member_id \
                    WHERE gm.group_id = g.id AND gm.left_at IS NULL \
                      AND (m.full_name LIKE ?1 OR m.phone_number LIKE ?1 OR CAST(m.id AS TEXT) = ?2)) \
                 ORDER BY g.updated_at DESC, g.id DESC",
                GROUP_SELECT
            ))
            .bind(&like)
            .bind(term)
            .fetch_all(pool)
            .await
        }
    }
}

pub async fn get_group(pool: &SqlitePool, id: i64) -> Result<MemberGroupRecord, sqlx::Error> {
    sqlx::query_as::<_, MemberGroupRecord>(&format!("{} WHERE g.id = ?", GROUP_SELECT))
        .bind(id)
        .fetch_one(pool)
        .await
}

/// Everyone who is or was in the given groups, current members first.
pub async fn members_of(
    pool: &SqlitePool,
    group_ids: &[i64],
) -> Result<Vec<GroupMemberRecord>, sqlx::Error> {
    if group_ids.is_empty() {
        return Ok(Vec::new());
    }
    let placeholders = vec!["?"; group_ids.len()].join(",");
    let sql = format!(
        "SELECT gm.group_id, gm.member_id, m.full_name, m.phone_number, m.status, \
                m.subscription_start_date, m.subscription_end_date, gm.joined_at, gm.left_at \
           FROM member_group_member gm JOIN member m ON m.id = gm.member_id \
          WHERE gm.group_id IN ({}) \
          ORDER BY gm.left_at IS NOT NULL, gm.left_at DESC, m.full_name",
        placeholders
    );
    let mut q = sqlx::query_as::<_, GroupMemberRecord>(&sql);
    for id in group_ids {
        q = q.bind(id);
    }
    q.fetch_all(pool).await
}

/// The group a member is in now, if any.
pub async fn current_group_of(pool: &SqlitePool, member_id: i64) -> Result<Option<i64>, sqlx::Error> {
    sqlx::query_scalar(
        "SELECT group_id FROM member_group_member WHERE member_id = ? AND left_at IS NULL",
    )
    .bind(member_id)
    .fetch_optional(pool)
    .await
}

/// Every member's current group, for badges on lists.
pub async fn index(pool: &SqlitePool) -> Result<Vec<GroupIndexRecord>, sqlx::Error> {
    sqlx::query_as::<_, GroupIndexRecord>(
        "SELECT gm.member_id, gm.group_id, g.name AS group_name \
           FROM member_group_member gm JOIN member_group g ON g.id = gm.group_id \
          WHERE gm.left_at IS NULL",
    )
    .fetch_all(pool)
    .await
}

pub async fn update_group(
    pool: &SqlitePool,
    id: i64,
    name: &str,
    notes: Option<&str>,
) -> Result<u64, sqlx::Error> {
    let r = sqlx::query(
        "UPDATE member_group SET name = ?, notes = ?, updated_at = CURRENT_TIMESTAMP WHERE id = ?",
    )
    .bind(name)
    .bind(notes)
    .bind(id)
    .execute(pool)
    .await?;
    Ok(r.rows_affected())
}

/// Marks a member as no longer in their current group. The row stays as history.
pub async fn leave_current_group(pool: &SqlitePool, member_id: i64) -> Result<u64, sqlx::Error> {
    let r = sqlx::query(
        "UPDATE member_group_member SET left_at = CURRENT_TIMESTAMP \
          WHERE member_id = ? AND left_at IS NULL",
    )
    .bind(member_id)
    .execute(pool)
    .await?;
    Ok(r.rows_affected())
}

pub async fn remove_member(pool: &SqlitePool, group_id: i64, member_id: i64) -> Result<u64, sqlx::Error> {
    let r = sqlx::query(
        "UPDATE member_group_member SET left_at = CURRENT_TIMESTAMP \
          WHERE group_id = ? AND member_id = ? AND left_at IS NULL",
    )
    .bind(group_id)
    .bind(member_id)
    .execute(pool)
    .await?;
    Ok(r.rows_affected())
}

/// Adds one person to a group as a correction, moving them onto the group's plan
/// from `start` to `end`. Nobody else in the group is touched and nothing is booked.
///
/// Everything that could have changed since the screen was opened (room in the
/// group, another group, a renewal paid ahead, their status) is checked again
/// inside the transaction.
pub async fn add_member(
    pool: &SqlitePool,
    group_id: i64,
    member_id: i64,
    service_id: i64,
    capacity: i64,
    start: DateTime<Utc>,
    end: DateTime<Utc>,
) -> Result<(), StartError> {
    let mut tx = pool.begin().await?;

    let row: Option<(String, String)> = sqlx::query_as("SELECT full_name, status FROM member WHERE id = ?")
        .bind(member_id)
        .fetch_optional(&mut *tx)
        .await?;
    let Some((name, status)) = row else {
        return Err(StartError::Refused(format!("Member #{} was not found", member_id)));
    };
    match status.as_str() {
        "pending" | "inactive" | "active" => {}
        "frozen" => {
            return Err(StartError::Refused(format!(
                "{} is frozen. Unfreeze them first, so their held days are not lost.",
                name
            )))
        }
        other => return Err(StartError::Refused(format!("{} is {} and cannot join a group", name, other))),
    }

    let (now,): (i64,) = sqlx::query_as(
        "SELECT COUNT(*) FROM member_group_member WHERE group_id = ? AND left_at IS NULL",
    )
    .bind(group_id)
    .fetch_one(&mut *tx)
    .await?;
    if now >= capacity {
        return Err(StartError::Refused(format!(
            "This group is full ({} of {}). Take someone out first.",
            now, capacity
        )));
    }

    let in_group: Option<(i64, String)> = sqlx::query_as(
        "SELECT g.id, g.name FROM member_group_member gm JOIN member_group g ON g.id = gm.group_id \
          WHERE gm.member_id = ? AND gm.left_at IS NULL",
    )
    .bind(member_id)
    .fetch_optional(&mut *tx)
    .await?;
    if let Some((gid, gname)) = in_group {
        return Err(StartError::Refused(if gid == group_id {
            format!("{} is already in this group", name)
        } else {
            format!("{} is already in the group '{}'", name, gname)
        }));
    }

    let queued: bool = sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM member_queued_plan WHERE member_id = ?)")
        .bind(member_id)
        .fetch_one(&mut *tx)
        .await?;
    if queued {
        return Err(StartError::Refused(format!(
            "{} has a renewal paid ahead. Cancel it first, or it would take them back out of the group when it starts.",
            name
        )));
    }

    sqlx::query("INSERT INTO member_group_member (group_id, member_id) VALUES (?, ?)")
        .bind(group_id)
        .bind(member_id)
        .execute(&mut *tx)
        .await?;
    sqlx::query(
        "UPDATE member SET
            status = 'active',
            service_id = ?,
            subscription_start_date = ?,
            subscription_end_date = ?,
            subscription_used_count = 0,
            subscription_status = 'active',
            updated_at = CURRENT_TIMESTAMP
         WHERE id = ?",
    )
    .bind(service_id)
    .bind(start)
    .bind(end)
    .bind(member_id)
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;

    crate::repository::plan_history::record_quiet(
        pool,
        member_id,
        crate::repository::plan_history::PeriodChange::Started,
    )
    .await;
    Ok(())
}

pub async fn tag_transaction(pool: &SqlitePool, transaction_id: i64, group_id: i64) -> Result<(), sqlx::Error> {
    sqlx::query("UPDATE \"transaction\" SET member_group_id = ? WHERE id = ?")
        .bind(group_id)
        .bind(transaction_id)
        .execute(pool)
        .await?;
    Ok(())
}

/// What starting a group period does, all or nothing.
pub struct StartPeriod<'a> {
    /// Renew this group; `None` creates a new one named `name`.
    pub group_id: Option<i64>,
    pub name: &'a str,
    pub notes: Option<&'a str>,
    pub service_id: i64,
    pub member_ids: &'a [i64],
    pub start: DateTime<Utc>,
    pub end: DateTime<Utc>,
    /// The member statuses allowed to start. Anyone else stops the whole group.
    pub allowed_statuses: &'a [&'a str],
    /// 'active' starts the period now; 'pending' registers it to be activated later.
    pub status: &'a str,
    /// People who stay in (or join) the group without their subscription being
    /// touched: active or frozen members whose group renewal waits in the renewal
    /// queue until their current period ends. Never also in `member_ids`.
    pub keep_ids: &'a [i64],
}

#[derive(Debug)]
pub enum StartError {
    Refused(String),
    Db(sqlx::Error),
}

impl From<sqlx::Error> for StartError {
    fn from(e: sqlx::Error) -> Self {
        StartError::Db(e)
    }
}

/// Puts every member of a group on the same plan and dates, in one transaction.
///
/// Checks each person first — their status, and that they are not in some other
/// group — so a group either starts whole or not at all. Anyone who was in the group
/// and is not in `member_ids` leaves it. Returns the group id.
pub async fn start_period(pool: &SqlitePool, p: StartPeriod<'_>) -> Result<i64, StartError> {
    let mut tx = pool.begin().await?;

    for &member_id in p.member_ids {
        let row: Option<(String, String)> =
            sqlx::query_as("SELECT full_name, status FROM member WHERE id = ?")
                .bind(member_id)
                .fetch_optional(&mut *tx)
                .await?;
        let Some((name, status)) = row else {
            return Err(StartError::Refused(format!("Member #{} was not found", member_id)));
        };
        if !p.allowed_statuses.contains(&status.as_str()) {
            return Err(StartError::Refused(format!(
                "{} (#{}) is {}; only {} members can start a group period",
                name,
                member_id,
                status,
                p.allowed_statuses.join(" or ")
            )));
        }
        let other: Option<String> = sqlx::query_scalar(
            "SELECT g.name FROM member_group_member gm JOIN member_group g ON g.id = gm.group_id \
              WHERE gm.member_id = ? AND gm.left_at IS NULL AND gm.group_id IS NOT ?",
        )
        .bind(member_id)
        .bind(p.group_id)
        .fetch_optional(&mut *tx)
        .await?;
        if let Some(other) = other {
            return Err(StartError::Refused(format!(
                "{} (#{}) is already in the group '{}'",
                name, member_id, other
            )));
        }
    }

    for &member_id in p.keep_ids {
        let other: Option<(String, String)> = sqlx::query_as(
            "SELECT m.full_name, g.name FROM member_group_member gm \
               JOIN member_group g ON g.id = gm.group_id JOIN member m ON m.id = gm.member_id \
              WHERE gm.member_id = ? AND gm.left_at IS NULL AND gm.group_id IS NOT ?",
        )
        .bind(member_id)
        .bind(p.group_id)
        .fetch_optional(&mut *tx)
        .await?;
        if let Some((name, other)) = other {
            return Err(StartError::Refused(format!(
                "{} (#{}) is already in the group '{}'",
                name, member_id, other
            )));
        }
    }

    let group_id = match p.group_id {
        Some(id) => {
            let r = sqlx::query(
                "UPDATE member_group SET service_id = ?, updated_at = CURRENT_TIMESTAMP WHERE id = ?",
            )
            .bind(p.service_id)
            .bind(id)
            .execute(&mut *tx)
            .await?;
            if r.rows_affected() == 0 {
                return Err(StartError::Refused("Group not found".into()));
            }
            id
        }
        None => {
            sqlx::query("INSERT INTO member_group (name, service_id, notes) VALUES (?, ?, ?)")
                .bind(p.name)
                .bind(p.service_id)
                .bind(p.notes)
                .execute(&mut *tx)
                .await?;
            let (id,): (i64,) = sqlx::query_as("SELECT last_insert_rowid()")
                .fetch_one(&mut *tx)
                .await?;
            id
        }
    };

    // Whoever is not starting this period with the group has left it.
    let current: Vec<i64> = sqlx::query_scalar(
        "SELECT member_id FROM member_group_member WHERE group_id = ? AND left_at IS NULL",
    )
    .bind(group_id)
    .fetch_all(&mut *tx)
    .await?;
    for m in current.iter().filter(|m| !p.member_ids.contains(m) && !p.keep_ids.contains(m)) {
        sqlx::query(
            "UPDATE member_group_member SET left_at = CURRENT_TIMESTAMP \
              WHERE group_id = ? AND member_id = ? AND left_at IS NULL",
        )
        .bind(group_id)
        .bind(m)
        .execute(&mut *tx)
        .await?;
    }

    for &member_id in p.member_ids {
        if !current.contains(&member_id) {
            sqlx::query("INSERT INTO member_group_member (group_id, member_id) VALUES (?, ?)")
                .bind(group_id)
                .bind(member_id)
                .execute(&mut *tx)
                .await?;
        }
        sqlx::query(
            "UPDATE member SET
                status = ?,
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
             WHERE id = ?",
        )
        .bind(p.status)
        .bind(p.service_id)
        .bind(p.start)
        .bind(p.end)
        .bind(member_id)
        .execute(&mut *tx)
        .await?;
    }

    for &member_id in p.keep_ids.iter().filter(|m| !current.contains(m)) {
        sqlx::query("INSERT INTO member_group_member (group_id, member_id) VALUES (?, ?)")
            .bind(group_id)
            .bind(member_id)
            .execute(&mut *tx)
            .await?;
    }

    tx.commit().await?;
    for &member_id in p.member_ids {
        crate::repository::plan_history::record_quiet(
            pool,
            member_id,
            crate::repository::plan_history::PeriodChange::Started,
        )
        .await;
    }
    Ok(group_id)
}

/// Records that a pending group has paid, or clears it once the group is activated.
pub async fn set_paid_pending(pool: &SqlitePool, group_id: i64, paid: bool) -> Result<(), sqlx::Error> {
    sqlx::query(
        "UPDATE member_group SET paid_pending_at = CASE WHEN ? THEN CURRENT_TIMESTAMP ELSE NULL END,                 updated_at = CURRENT_TIMESTAMP WHERE id = ?",
    )
    .bind(paid)
    .bind(group_id)
    .execute(pool)
    .await?;
    Ok(())
}
