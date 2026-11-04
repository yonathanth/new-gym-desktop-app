//! Notes on transactions (0086).
//!
//! Anyone who can see a transaction can add a note to it, and a transaction can carry
//! any number. Notes are permanent: there is no edit or delete here, and the table's
//! trigger refuses an edit made any other way. They go to the website as generic
//! records, so the website shows them under the same transaction.
//!
//! A note is seen by its author's rank and above: staff see staff notes, supervisors
//! see staff and supervisor notes, admins see all of them.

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

/// Seniority for note visibility: admin 3, supervisor 2, anyone else 1.
pub fn rank(role: &str) -> i64 {
    match role {
        "admin" | "root" => 3,
        "supervisor" => 2,
        _ => 1,
    }
}

/// The same ranking in SQL, for the stored author role.
const AUTHOR_RANK: &str =
    "CASE author_role WHEN 'admin' THEN 3 WHEN 'root' THEN 3 WHEN 'supervisor' THEN 2 ELSE 1 END";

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

/// The notes on a transaction a viewer of `viewer_rank` may see, oldest first.
pub async fn list(
    pool: &SqlitePool,
    transaction_id: i64,
    viewer_rank: i64,
) -> Result<Vec<TransactionNoteDto>, sqlx::Error> {
    sqlx::query_as(&format!(
        "SELECT id, transaction_id, body, author_name, author_role, created_at \
           FROM transaction_note WHERE transaction_id = ? AND {AUTHOR_RANK} <= ? \
          ORDER BY created_at, id"
    ))
    .bind(transaction_id)
    .bind(viewer_rank)
    .fetch_all(pool)
    .await
}

/// How many notes a viewer of `viewer_rank` may see on each of these transactions;
/// those with none are left out.
pub async fn counts(
    pool: &SqlitePool,
    transaction_ids: &[i64],
    viewer_rank: i64,
) -> Result<HashMap<i64, i64>, sqlx::Error> {
    if transaction_ids.is_empty() {
        return Ok(HashMap::new());
    }
    let marks = vec!["?"; transaction_ids.len()].join(", ");
    let sql = format!(
        "SELECT transaction_id, COUNT(*) FROM transaction_note \
          WHERE transaction_id IN ({}) AND {} <= ? GROUP BY transaction_id",
        marks, AUTHOR_RANK
    );
    let mut q = sqlx::query_as::<_, (i64, i64)>(&sql);
    for id in transaction_ids {
        q = q.bind(id);
    }
    q = q.bind(viewer_rank);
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
            let notes = list(&pool, tx, 1).await.unwrap();
            assert_eq!(notes.len(), 2);
            assert_eq!(notes[0].id, first.id);
            assert_eq!(counts(&pool, &[tx, tx + 1], 1).await.unwrap(), HashMap::from([(tx, 2)]));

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
            assert!(list(&pool, tx, 3).await.unwrap().is_empty());
        });
    }

    #[test]
    fn notes_are_seen_by_their_authors_rank_and_above() {
        block_on(async {
            let pool = crate::db::test_pool().await;
            let tx = add_income(&pool).await;
            for (name, role) in [("desk1", "staff"), ("sup1", "supervisor"), ("boss", "admin")] {
                add(&pool, tx, &format!("from {}", name), Author { user_id: None, name, role: Some(role) })
                    .await
                    .unwrap();
            }
            let seen = |r: Vec<TransactionNoteDto>| r.into_iter().map(|n| n.author_name).collect::<Vec<_>>();
            assert_eq!(seen(list(&pool, tx, rank("staff")).await.unwrap()), ["desk1"]);
            assert_eq!(seen(list(&pool, tx, rank("supervisor")).await.unwrap()), ["desk1", "sup1"]);
            assert_eq!(seen(list(&pool, tx, rank("admin")).await.unwrap()), ["desk1", "sup1", "boss"]);
            assert_eq!(counts(&pool, &[tx], rank("staff")).await.unwrap()[&tx], 1);
            assert_eq!(counts(&pool, &[tx], rank("supervisor")).await.unwrap()[&tx], 2);
            assert_eq!(counts(&pool, &[tx], rank("root")).await.unwrap()[&tx], 3);
        });
    }
}
