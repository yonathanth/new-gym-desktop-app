use serde::Serialize;
use sqlx::{FromRow, SqlitePool};

#[derive(Debug, Clone, Serialize, FromRow)]
pub struct NotificationRecord {
    pub id: i64,
    pub title: String,
    pub message: String,
    pub r#type: String,
    pub read: i64,
    pub created_at: String,
    pub updated_at: String,
}

pub async fn insert_notification(
    pool: &SqlitePool,
    title: &str,
    message: &str,
    r#type: &str,
) -> Result<NotificationRecord, sqlx::Error> {
    let mut tx = pool.begin().await?;
    sqlx::query(
        "INSERT INTO notification (title, message, type, read) VALUES (?, ?, ?, 0)",
    )
    .bind(title)
    .bind(message)
    .bind(r#type)
    .execute(&mut *tx)
    .await?;

    let id: (i64,) = sqlx::query_as("SELECT last_insert_rowid()")
        .fetch_one(&mut *tx)
        .await?;

    let rec = sqlx::query_as::<_, NotificationRecord>(
        "SELECT id, title, message, type, read, created_at, updated_at FROM notification WHERE id = ?",
    )
    .bind(id.0)
    .fetch_one(&mut *tx)
    .await?;

    tx.commit().await?;
    Ok(rec)
}

pub async fn list_notifications(
    pool: &SqlitePool,
    unread: Option<bool>,
    notif_type: Option<&str>,
    limit: Option<i64>,
    offset: Option<i64>,
) -> Result<Vec<NotificationRecord>, sqlx::Error> {
    let limit = limit.unwrap_or(100);
    let offset = offset.unwrap_or(0);

    let base = "SELECT id, title, message, type, read, created_at, updated_at FROM notification";

    let rows = match (unread, notif_type) {
        (None, None) => {
            sqlx::query_as::<_, NotificationRecord>(
                &format!("{} ORDER BY created_at DESC LIMIT ? OFFSET ?", base),
            )
            .bind(limit)
            .bind(offset)
            .fetch_all(pool)
            .await?
        }
        (Some(unread_flag), None) => {
            sqlx::query_as::<_, NotificationRecord>(
                &format!("{} WHERE read = ? ORDER BY created_at DESC LIMIT ? OFFSET ?", base),
            )
            .bind(if unread_flag { 0 } else { 1 })
            .bind(limit)
            .bind(offset)
            .fetch_all(pool)
            .await?
        }
        (None, Some(ntype)) => {
            sqlx::query_as::<_, NotificationRecord>(
                &format!("{} WHERE type = ? ORDER BY created_at DESC LIMIT ? OFFSET ?", base),
            )
            .bind(ntype)
            .bind(limit)
            .bind(offset)
            .fetch_all(pool)
            .await?
        }
        (Some(unread_flag), Some(ntype)) => {
            sqlx::query_as::<_, NotificationRecord>(
                &format!("{} WHERE read = ? AND type = ? ORDER BY created_at DESC LIMIT ? OFFSET ?", base),
            )
            .bind(if unread_flag { 0 } else { 1 })
            .bind(ntype)
            .bind(limit)
            .bind(offset)
            .fetch_all(pool)
            .await?
        }
    };

    Ok(rows)
}

pub async fn delete_notification(pool: &SqlitePool, id: i64) -> Result<u64, sqlx::Error> {
    let res = sqlx::query("DELETE FROM notification WHERE id = ?")
        .bind(id)
        .execute(pool)
        .await?;
    Ok(res.rows_affected())
}

pub async fn mark_notification_read(pool: &SqlitePool, id: i64, read: bool) -> Result<u64, sqlx::Error> {
    let res = sqlx::query("UPDATE notification SET read = ?, updated_at = CURRENT_TIMESTAMP WHERE id = ?")
        .bind(if read { 1 } else { 0 })
        .bind(id)
        .execute(pool)
        .await?;
    Ok(res.rows_affected())
}

pub async fn mark_all_notifications_read(pool: &SqlitePool) -> Result<u64, sqlx::Error> {
    let res = sqlx::query("UPDATE notification SET read = 1, updated_at = CURRENT_TIMESTAMP WHERE read = 0")
        .execute(pool)
        .await?;
    Ok(res.rows_affected())
}

pub async fn count_unread_notifications(pool: &SqlitePool) -> Result<i64, sqlx::Error> {
    let (count,): (i64,) = sqlx::query_as("SELECT COUNT(1) FROM notification WHERE read = 0")
        .fetch_one(pool)
        .await?;
    Ok(count)
}

// Check if a warning notification already exists for a member within the last 7 days
pub async fn has_recent_warning_notification(
    pool: &SqlitePool,
    member_id: i64,
    notification_type: &str,
) -> Result<bool, sqlx::Error> {
    let (count,): (i64,) = sqlx::query_as(
        "SELECT COUNT(1) FROM notification 
         WHERE type = ? 
         AND title LIKE ? 
         AND created_at > datetime('now', '-7 days')"
    )
    .bind(notification_type)
    .bind(format!("%Member {}%", member_id))
    .fetch_one(pool)
    .await?;
    Ok(count > 0)
}


