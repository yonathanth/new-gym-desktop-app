//! Links between members: parent and child, spouses, siblings.
//!
//! Exists because phone numbers stopped being unique. A shared number is the usual
//! sign that two members belong together, but it is only a hint — people change
//! numbers, and two strangers can end up on one office line. The relation is recorded
//! explicitly instead of inferred, so the app never guesses at a family.

use chrono::{DateTime, Utc};
use serde::Serialize;
use sqlx::{FromRow, SqlitePool};

#[derive(Debug, Clone, Serialize, FromRow)]
pub struct MemberRelationRow {
    pub id: i64,
    pub member_id: i64,
    pub related_member_id: i64,
    pub relation: String,
    pub note: Option<String>,
    pub created_at: DateTime<Utc>,
}

/// How a relation reads from the other member's side.
///
/// Stored once per pair, so the label has to be flipped when viewed from the second
/// member. Symmetric relations read the same both ways.
pub fn invert(relation: &str) -> &str {
    match relation {
        "parent" => "child",
        "child" => "parent",
        "guardian" => "dependent",
        "dependent" => "guardian",
        // spouse, sibling and other are their own inverse.
        other => other,
    }
}

pub const RELATIONS: &[&str] = &[
    "parent", "child", "guardian", "dependent", "spouse", "sibling", "other",
];

/// Records that two members belong together.
///
/// The pair is normalised so the lower id is stored first, which is what stops the
/// same connection existing twice under opposite labels. When the caller names them
/// the other way round, the relation is inverted to match.
pub async fn link(
    pool: &SqlitePool,
    member_id: i64,
    related_member_id: i64,
    relation: &str,
    note: Option<&str>,
) -> Result<(), sqlx::Error> {
    let (low, high, stored) = if member_id < related_member_id {
        (member_id, related_member_id, relation.to_string())
    } else {
        (related_member_id, member_id, invert(relation).to_string())
    };

    sqlx::query(
        "INSERT INTO member_relation (member_id, related_member_id, relation, note) \
         VALUES (?, ?, ?, ?) \
         ON CONFLICT(member_id, related_member_id) DO UPDATE SET \
           relation = excluded.relation, note = excluded.note",
    )
    .bind(low)
    .bind(high)
    .bind(&stored)
    .bind(note)
    .execute(pool)
    .await?;
    Ok(())
}

pub async fn unlink(
    pool: &SqlitePool,
    member_id: i64,
    related_member_id: i64,
) -> Result<(), sqlx::Error> {
    let (low, high) = if member_id < related_member_id {
        (member_id, related_member_id)
    } else {
        (related_member_id, member_id)
    };
    sqlx::query("DELETE FROM member_relation WHERE member_id = ? AND related_member_id = ?")
        .bind(low)
        .bind(high)
        .execute(pool)
        .await?;
    Ok(())
}

/// Everyone connected to this member, labelled from their point of view.
pub async fn list_for_member(
    pool: &SqlitePool,
    member_id: i64,
) -> Result<Vec<(i64, String, String, Option<String>)>, sqlx::Error> {
    let rows: Vec<(i64, String, String, Option<String>, i64)> = sqlx::query_as(
        "SELECT m.id, m.full_name, r.relation, r.note, r.member_id \
           FROM member_relation r \
           JOIN member m ON m.id = CASE WHEN r.member_id = ?1 \
                                        THEN r.related_member_id ELSE r.member_id END \
          WHERE r.member_id = ?1 OR r.related_member_id = ?1 \
          ORDER BY m.full_name",
    )
    .bind(member_id)
    .fetch_all(pool)
    .await?;

    Ok(rows
        .into_iter()
        .map(|(id, name, relation, note, stored_first)| {
            // The stored label describes the first member's role. Read from the other
            // side it has to be turned around, or a father shows up as his own son.
            let shown = if stored_first == member_id {
                relation
            } else {
                invert(&relation).to_string()
            };
            (id, name, shown, note)
        })
        .collect())
}

/// Other members already using this phone number.
///
/// Offered as link candidates at the moment a duplicate is typed, which is when the
/// person entering it knows who they meant.
pub async fn others_on_phone(
    pool: &SqlitePool,
    phone_number: &str,
    exclude_id: Option<i64>,
) -> Result<Vec<(i64, String, String)>, sqlx::Error> {
    sqlx::query_as(
        "SELECT id, full_name, status FROM member \
          WHERE phone_number = ? AND (?2 IS NULL OR id != ?2) \
          ORDER BY full_name",
    )
    .bind(phone_number)
    .bind(exclude_id)
    .fetch_all(pool)
    .await
}
