//! Notes on transactions (0086).
//!
//! Anyone who can see a transaction can add a note to it, and a transaction can carry
//! any number. Notes are permanent: there is no edit or delete here, and the table's
//! trigger refuses an edit made any other way. They go to the website as generic
//! records, so the website shows them under the same transaction.

use std::collections::HashMap;

use serde::Serialize;
use sqlx::SqlitePool;

/// Longest note accepted, in characters. Long enough for a paragraph, short enough to
/// stay a note.
pub const MAX_LEN: usize = 1000;

#[derive(Debug, Serialize, sqlx::FromRow)]
pub struct TransactionNoteDto {
    pub id: i64,
    pub transaction_id: i64,
    pub body: String,
    pub author_name: String,
    pub author_role: Option<String>,
    pub created_at: String,
}

/// Who is writing the note.
pub struct Author<'a> {
    pub user_id: Option<i64>,
    pub name: &'a str,
    pub role: Option<&'a str>,
}

#[derive(Debug, thiserror::Error)]
pub enum NoteError {
    #[error("{0}")]
    Validation(String),
    #[error("not_found")]
    NotFound,
    #[error(transparent)]
    Database(#[from] sqlx::Error),
}

/// A transaction's notes, oldest first, as a conversation reads.
pub async fn list(pool: &SqlitePool, transaction_id: i64) -> Result<Vec<TransactionNoteDto>, sqlx::Error> {
    sqlx::query_as(
        "SELECT id, transaction_id, body, author_name, author_role, created_at \
           FROM transaction_note WHERE transaction_id = ? ORDER BY created_at, id",
    )
    .bind(transaction_id)
    .fetch_all(pool)
    .await
}

/// How many notes each of these transactions has; those with none are left out.
pub async fn counts(pool: &SqlitePool, transaction_ids: &[i64]) -> Result<HashMap<i64, i64>, sqlx::Error> {
    if transaction_ids.is_empty() {
        return Ok(HashMap::new());
    }
    let marks = vec!["?"; transaction_ids.len()].join(", ");
    let sql = format!(
        "SELECT transaction_id, COUNT(*) FROM transaction_note \
          WHERE transaction_id IN ({}) GROUP BY transaction_id",
        marks
    );
    let mut q = sqlx::query_as::<_, (i64, i64)>(&sql);
    for id in transaction_ids {
        q = q.bind(id);
    }
    Ok(q.fetch_all(pool).await?.into_iter().collect())
}

pub async fn add(
    pool: &SqlitePool,
    transaction_id: i64,
    body: &str,
    author: Author<'_>,
) -> Result<TransactionNoteDto, NoteError> {
    let body = body.trim();
    if body.is_empty() {
        return Err(NoteError::Validation("Write something in the note first".into()));
    }
    if body.chars().count() > MAX_LEN {
        return Err(NoteError::Validation(format!("A note can be at most {} characters", MAX_LEN)));
    }
    let exists: Option<i64> = sqlx::query_scalar("SELECT id FROM \"transaction\" WHERE id = ?")
        .bind(transaction_id)
        .fetch_optional(pool)
        .await?;
    if exists.is_none() {
        return Err(NoteError::NotFound);
    }
    let note = sqlx::query_as(
        "INSERT INTO transaction_note (transaction_id, body, author_user_id, author_name, author_role) \
         VALUES (?, ?, ?, ?, ?) \
         RETURNING id, transaction_id, body, author_name, author_role, created_at",
    )
    .bind(transaction_id)
    .bind(body)
    .bind(author.user_id)
    .bind(author.name)
    .bind(author.role)
    .fetch_one(pool)
    .await?;
    Ok(note)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn block_on<F: std::future::Future>(fut: F) -> F::Output {
        tokio::runtime::Runtime::new().expect("tokio runtime").block_on(fut)
    }

    async fn add_income(pool: &SqlitePool) -> i64 {
        sqlx::query(
            "INSERT INTO \"transaction\" (transaction_type, amount, transaction_date, description) \
             VALUES ('income', 100, CURRENT_TIMESTAMP, 'test')",
        )
        .execute(pool)
        .await
        .unwrap()
        .last_insert_rowid()
    }

    fn desk() -> Author<'static> {
        Author { user_id: None, name: "desk1", role: Some("staff") }
    }

    #[test]
    fn notes_pile_up_and_cannot_change() {
        block_on(async {
            let pool = crate::db::test_pool().await;
            let tx = add_income(&pool).await;

            let first = add(&pool, tx, "  Paid half in cash  ", desk()).await.unwrap();
            assert_eq!(first.body, "Paid half in cash");
            add(&pool, tx, "Rest by bank transfer", desk()).await.unwrap();
            let notes = list(&pool, tx).await.unwrap();
            assert_eq!(notes.len(), 2);
            assert_eq!(notes[0].id, first.id);
            assert_eq!(counts(&pool, &[tx, tx + 1]).await.unwrap(), HashMap::from([(tx, 2)]));

            // Written is final.
            let edit = sqlx::query("UPDATE transaction_note SET body = 'changed' WHERE id = ?")
                .bind(first.id)
                .execute(&pool)
                .await;
            assert!(edit.is_err());
            // The sync may still mark it sent.
            sqlx::query("UPDATE transaction_note SET sync_status = 'synced' WHERE id = ?")
                .bind(first.id)
                .execute(&pool)
                .await
                .unwrap();

            // Empty, too long, or on nothing: refused.
            assert!(matches!(add(&pool, tx, "   ", desk()).await, Err(NoteError::Validation(_))));
            let long = "x".repeat(MAX_LEN + 1);
            assert!(matches!(add(&pool, tx, &long, desk()).await, Err(NoteError::Validation(_))));
            assert!(matches!(add(&pool, 999_999, "hi", desk()).await, Err(NoteError::NotFound)));

            // They go with their transaction.
            sqlx::query("DELETE FROM \"transaction\" WHERE id = ?").bind(tx).execute(&pool).await.unwrap();
            assert!(list(&pool, tx).await.unwrap().is_empty());
        });
    }
}
