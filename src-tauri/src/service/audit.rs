//! A record of who changed what.
//!
//! Recording is best-effort by design: an audit write must never be the reason a
//! member cannot be saved or a payment cannot be taken. A missing entry is a gap in
//! the history; a failed save is a gap in the gym's day.

use crate::service::ServiceContext;
use serde_json::Value;

pub const AREA_FINANCE: &str = "finance";
pub const AREA_MEMBER: &str = "member";
pub const AREA_STAFF: &str = "staff";
pub const AREA_SERVICE: &str = "service";
pub const AREA_SETTINGS: &str = "settings";
pub const AREA_SMS: &str = "sms";
pub const AREA_DROP_IN: &str = "drop_in";
pub const AREA_ADDON: &str = "addon";
pub const AREA_USER: &str = "user";
pub const AREA_DEVICE: &str = "device";
pub const AREA_DISCOUNT: &str = "discount";
pub const AREA_GROUP: &str = "group";
pub const AREA_INVENTORY: &str = "inventory";

pub struct Entry<'a> {
    pub area: &'a str,
    pub action: &'a str,
    pub entity_type: Option<&'a str>,
    pub entity_id: Option<i64>,
    pub summary: String,
    pub detail: Option<Value>,
}

/// Writes one entry, attributed to whoever is signed in.
///
/// Takes the whole `ServiceContext` rather than a pool because the actor is the point:
/// an entry that cannot say who did it barely earns its row.
pub async fn record(svc: &ServiceContext, entry: Entry<'_>) {
    let session = svc.session();
    let detail = entry.detail.map(|d| d.to_string());

    let result = sqlx::query(
        "INSERT INTO audit_log \
           (actor_user_id, actor_username, actor_role, area, action, entity_type, entity_id, summary, detail) \
         VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?)",
    )
    .bind(session.as_ref().map(|s| s.user_id))
    .bind(session.as_ref().map(|s| s.username.clone()))
    .bind(session.as_ref().map(|s| s.role.clone()))
    .bind(entry.area)
    .bind(entry.action)
    .bind(entry.entity_type)
    .bind(entry.entity_id)
    .bind(&entry.summary)
    .bind(detail)
    .execute(&svc.repo.pool)
    .await;

    match result {
        Ok(done) => {
            if let (Some(entity_type), Some(entity_id)) = (entry.entity_type, entry.entity_id) {
                let audit_id = done.last_insert_rowid();
                if let Err(e) = link_events(svc, audit_id, entity_type, entity_id).await {
                    log::warn!("audit: could not link notifications to entry {}: {}", audit_id, e);
                }
            }
        }
        // Loud in the log, silent to the caller: see the module note.
        Err(e) => log::warn!("audit: could not record '{}': {}", entry.summary, e),
    }
}

/// Ties the website notifications a change produced to the entry recording it, so they
/// can say who made it and open that entry.
///
/// The notifications are queued by database triggers as the change is saved, and this
/// entry is written straight after, so the match is on what the entry is about, among
/// events from the last minute that no entry has claimed. The first entry of an
/// operation claims them; the sync holds an unclaimed event back a few seconds for it.
async fn link_events(
    svc: &ServiceContext,
    audit_id: i64,
    entity_type: &str,
    entity_id: i64,
) -> Result<(), sqlx::Error> {
    // Which events an entry about this kind of row covers.
    let matches = match entity_type {
        "member" => "member_id = ?",
        "transaction" => "transaction_id = ?",
        "member_additional_subscription" => {
            "member_id = (SELECT member_id FROM member_additional_subscription WHERE id = ?)"
        }
        "member_group" => {
            "member_id IN (SELECT member_id FROM member_group_member WHERE group_id = ?)"
        }
        "service_usage" => "transaction_id = (SELECT transaction_id FROM service_usage WHERE id = ?)",
        _ => return Ok(()),
    };
    let session = svc.session();
    sqlx::query(&format!(
        "UPDATE sync_event SET audit_id = ?, actor_user_id = ?, actor_username = ?, actor_role = ? \
          WHERE audit_id IS NULL AND occurred_at >= datetime('now', '-60 seconds') AND {}",
        matches
    ))
    .bind(audit_id)
    .bind(session.as_ref().map(|s| s.user_id))
    .bind(session.as_ref().map(|s| s.username.clone()))
    .bind(session.as_ref().map(|s| s.role.clone()))
    .bind(entity_id)
    .execute(&svc.repo.pool)
    .await?;
    Ok(())
}

/// Convenience for the common shape.
pub async fn log(
    svc: &ServiceContext,
    area: &str,
    action: &str,
    entity_type: &str,
    entity_id: i64,
    summary: impl Into<String>,
) {
    record(
        svc,
        Entry {
            area,
            action,
            entity_type: Some(entity_type),
            entity_id: Some(entity_id),
            summary: summary.into(),
            detail: None,
        },
    )
    .await;
}

/// Records only the fields that actually changed.
///
/// A diff of everything buries the one edit that mattered — a start date moved back a
/// month reads the same as a corrected spelling unless the untouched fields are left
/// out.
pub fn diff(before: &Value, after: &Value) -> Option<Value> {
    let (Some(b), Some(a)) = (before.as_object(), after.as_object()) else {
        return None;
    };
    let mut changed = serde_json::Map::new();
    for (key, new_value) in a {
        let old_value = b.get(key).unwrap_or(&Value::Null);
        if old_value != new_value {
            changed.insert(
                key.clone(),
                serde_json::json!({ "from": old_value, "to": new_value }),
            );
        }
    }
    if changed.is_empty() {
        None
    } else {
        Some(Value::Object(changed))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_diff_carries_only_what_moved() {
        let before = serde_json::json!({ "name": "Abebe", "start": "2026-01-01", "age": 30 });
        let after = serde_json::json!({ "name": "Abebe", "start": "2025-12-01", "age": 30 });
        let d = diff(&before, &after).expect("one field moved");
        assert_eq!(d.as_object().unwrap().len(), 1, "unchanged fields must not appear");
        assert_eq!(d["start"]["from"], "2026-01-01");
        assert_eq!(d["start"]["to"], "2025-12-01");
    }

    #[test]
    fn an_unchanged_record_produces_nothing() {
        let v = serde_json::json!({ "name": "Abebe" });
        assert!(diff(&v, &v).is_none(), "a no-op edit should not make an entry");
    }
}
