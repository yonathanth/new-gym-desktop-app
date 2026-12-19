//! Compares what a DS-F881 terminal actually holds with what the app says it should.
//!
//! The app records what it wrote, but a terminal can lose or change records behind
//! its back: a factory reset, a user edited or deleted on the device's own screen, a
//! write that was refused. Reading the terminal's user list and comparing it person by
//! person is the only way to see that. Nothing here writes to a terminal; fixing is a
//! separate, explicit action.

use crate::repository::RepositoryContext;
use crate::service::device_sync::{access_state_for, DeviceSyncError};
use crate::service::dsf881_sync::{expiration_for, pin_for, subject_for_pin};
use crate::service::dsf881_terminals::client_for;
use chrono::Utc;
use serde::Serialize;
use serde_json::Value;
use std::collections::HashMap;

const PAGE_SIZE: i64 = 100;
/// 20,000 users, the terminal's capacity.
const MAX_PAGES: i64 = 200;
/// Expiry dates are compared to the minute; the terminal may round seconds.
const EXPIRY_TOLERANCE_SECS: i64 = 60;

/// What one row of the terminal's user list says about a person.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct DeviceUser {
    pub user_id: String,
    pub name: String,
    pub expiration: i64,
    pub has_face: bool,
    pub fingers: i64,
    pub card: Option<String>,
}

pub fn parse_device_user(v: &Value) -> Option<DeviceUser> {
    let text = |key: &str| -> String {
        match v.get(key) {
            Some(Value::String(s)) => s.trim().to_string(),
            Some(Value::Number(n)) => n.to_string(),
            _ => String::new(),
        }
    };
    let user_id = text("UserID");
    if user_id.is_empty() {
        return None;
    }
    let card = text("CardNum");
    Some(DeviceUser {
        user_id,
        name: text("Name"),
        expiration: v.get("ExpirationDate").and_then(Value::as_i64).unwrap_or(0),
        has_face: v.get("FaceFeature").and_then(Value::as_i64).unwrap_or(0) > 0,
        fingers: v.get("Fingerprint").and_then(Value::as_i64).unwrap_or(0),
        card: if card.is_empty() || card == "0" { None } else { Some(card) },
    })
}

/// What the app expects the terminal to hold for one person.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Expected {
    pub name: String,
    pub expiration: i64,
    pub has_face: bool,
    pub fingers: i64,
    pub card: Option<String>,
}

/// Plain-language differences between what the terminal holds and what it should.
pub fn differences(expected: &Expected, device: &DeviceUser) -> Vec<String> {
    let mut out = Vec::new();
    if expected.name.trim() != device.name.trim() {
        out.push(format!("Name on terminal is \"{}\"", device.name));
    }
    if (expected.expiration - device.expiration).abs() > EXPIRY_TOLERANCE_SECS {
        out.push(format!(
            "Expiry on terminal is {}, should be {}",
            display_date(device.expiration),
            display_date(expected.expiration)
        ));
    }
    if expected.has_face && !device.has_face {
        out.push("Face missing on terminal".to_string());
    }
    if !expected.has_face && device.has_face {
        out.push("Terminal has a face the app removed".to_string());
    }
    if expected.fingers != device.fingers {
        out.push(format!(
            "{} fingerprint(s) on terminal, should be {}",
            device.fingers, expected.fingers
        ));
    }
    if expected.card != device.card {
        out.push(match (&expected.card, &device.card) {
            (Some(_), None) => "Card missing on terminal".to_string(),
            (None, Some(_)) => "Terminal has a card the app removed".to_string(),
            _ => "Card number differs".to_string(),
        });
    }
    out
}

fn display_date(unix: i64) -> String {
    use chrono::TimeZone;
    if unix <= 0 || unix >= 4_102_000_000 {
        return "no expiry".to_string();
    }
    chrono::Local
        .timestamp_opt(unix, 0)
        .single()
        .map(|d| d.format("%Y-%m-%d").to_string())
        .unwrap_or_else(|| unix.to_string())
}

#[derive(Debug, Clone, Serialize)]
pub struct AuditRow {
    /// 'missing' (app has them, terminal does not), 'different', 'not_in_app'
    /// (a terminal user ID the app issued but no longer knows), or 'other' (a user the
    /// app never created: added on the terminal itself, an installer's test, ...).
    pub kind: String,
    pub device_pin: String,
    pub subject_type: Option<String>,
    pub subject_id: Option<i64>,
    pub name: String,
    pub details: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct AuditResult {
    pub terminal_id: i64,
    pub terminal_name: String,
    pub checked_at: String,
    /// People the app expects on this terminal.
    pub expected: i64,
    /// Of those, on the terminal and matching.
    pub matching: i64,
    /// Users on the terminal that the app never issued (installer tests and the like).
    /// Listed as 'other' rows; removed only when a manager asks.
    pub other_users: i64,
    pub rows: Vec<AuditRow>,
}

pub async fn audit(repo: &RepositoryContext, terminal_id: i64) -> Result<AuditResult, DeviceSyncError> {
    let terminal = crate::repository::device::get_by_id(&repo.pool, terminal_id)
        .await?
        .filter(|t| t.kind == crate::service::device::KIND_DSF881)
        .ok_or_else(|| DeviceSyncError::Validation("That terminal no longer exists".to_string()))?;
    let client = client_for(&terminal).map_err(|_| DeviceSyncError::Offline)?;

    // Everything on the terminal.
    let mut on_device: HashMap<String, DeviceUser> = HashMap::new();
    let mut page = 1;
    loop {
        let batch = client
            .people_search(page, PAGE_SIZE)
            .await
            .map_err(|e| match e {
                crate::service::dsf881::Dsf881Error::Unreachable(_)
                | crate::service::dsf881::Dsf881Error::TimedOut => DeviceSyncError::Offline,
                other => DeviceSyncError::Validation(other.to_string()),
            })?;
        let count = batch.items.len() as i64;
        for u in batch.items.iter().filter_map(parse_device_user) {
            on_device.insert(u.user_id.clone(), u);
        }
        if count < PAGE_SIZE || page * PAGE_SIZE >= batch.total || page >= MAX_PAGES {
            break;
        }
        page += 1;
    }

    // Everyone the app links to this terminal, with what each should carry.
    let enrollments = crate::repository::device_access::list_enrollments(&repo.pool, terminal.id).await?;
    let now = Utc::now();
    let mut rows = Vec::new();
    let mut matching = 0;
    let mut expected_pins = std::collections::HashSet::new();

    for e in &enrollments {
        let pin = pin_for(&e.subject_type, e.subject_id);
        expected_pins.insert(pin.clone());
        let Ok((name, state)) = access_state_for(repo, &e.subject_type, e.subject_id).await else {
            continue;
        };
        let creds: Vec<(String, i64, Option<String>, Option<String>)> = sqlx::query_as(
            "SELECT method, finger_index, value, template_data FROM device_credential WHERE enrollment_id = ?",
        )
        .bind(e.id)
        .fetch_all(&repo.pool)
        .await?;
        let expected = Expected {
            name: name.clone(),
            expiration: expiration_for(&state, now),
            has_face: creds.iter().any(|c| c.0 == "face" && c.3.is_some()),
            fingers: creds.iter().filter(|c| c.0 == "finger" && c.3.is_some()).count() as i64,
            card: creds
                .iter()
                .find(|c| c.0 == "card")
                .and_then(|c| c.2.clone())
                .filter(|v| !v.is_empty() && v != "0"),
        };

        match on_device.get(&pin) {
            None => rows.push(AuditRow {
                kind: "missing".to_string(),
                device_pin: pin,
                subject_type: Some(e.subject_type.clone()),
                subject_id: Some(e.subject_id),
                name,
                details: vec!["Not on this terminal".to_string()],
            }),
            Some(device) => {
                let details = differences(&expected, device);
                if details.is_empty() {
                    matching += 1;
                } else {
                    rows.push(AuditRow {
                        kind: "different".to_string(),
                        device_pin: pin,
                        subject_type: Some(e.subject_type.clone()),
                        subject_id: Some(e.subject_id),
                        name,
                        details,
                    });
                }
            }
        }
    }

    let mut other_users = 0;
    for (user_id, device) in &on_device {
        if expected_pins.contains(user_id) {
            continue;
        }
        match subject_for_pin(user_id) {
            Some((subject_type, subject_id)) => {
                let mut details = vec!["On the terminal but not linked to anyone in the app".to_string()];
                details.extend(holds(device));
                rows.push(AuditRow {
                    kind: "not_in_app".to_string(),
                    device_pin: user_id.clone(),
                    subject_type: Some(subject_type.to_string()),
                    subject_id: Some(subject_id),
                    name: device.name.clone(),
                    details,
                })
            }
            None => {
                other_users += 1;
                let mut details = vec!["Not created by the app".to_string()];
                details.extend(holds(device));
                rows.push(AuditRow {
                    kind: "other".to_string(),
                    device_pin: user_id.clone(),
                    subject_type: None,
                    subject_id: None,
                    name: device.name.clone(),
                    details,
                });
            }
        }
    }
    rows.sort_by(|a, b| a.kind.cmp(&b.kind).then(a.name.cmp(&b.name)));

    crate::repository::device::mark_seen(&repo.pool, terminal.id).await?;
    Ok(AuditResult {
        terminal_id: terminal.id,
        terminal_name: terminal.name,
        checked_at: now.to_rfc3339(),
        expected: enrollments.len() as i64,
        matching,
        other_users,
        rows,
    })
}

/// What a terminal user holds that can block someone else registering: a face (the
/// terminal refuses the same face twice), fingerprints, a card.
fn holds(device: &DeviceUser) -> Vec<String> {
    let mut out = Vec::new();
    if device.has_face {
        out.push("Has a face".to_string());
    }
    if device.fingers > 0 {
        out.push(format!("{} fingerprint(s)", device.fingers));
    }
    if let Some(card) = &device.card {
        out.push(format!("Card {}", card));
    }
    out
}

/// Whether a terminal user is linked to nobody in the app on that terminal: a leftover
/// from someone deleted, or a user added on the terminal itself.
pub async fn is_stray(repo: &RepositoryContext, terminal_id: i64, device_pin: &str) -> bool {
    match crate::repository::device_access::find_by_pin(&repo.pool, terminal_id, device_pin).await {
        Ok(Some(_)) => return false,
        Ok(None) => {}
        // Unsure: never offer to delete someone who might be linked.
        Err(_) => return false,
    }
    match subject_for_pin(device_pin) {
        Some((subject_type, subject_id)) => matches!(
            crate::repository::device_access::get_enrollment(&repo.pool, terminal_id, subject_type, subject_id).await,
            Ok(None)
        ),
        None => true,
    }
}

/// Removes, from one terminal, a user nobody in the app is linked to, including users
/// the app never created (added on the terminal's own screen, an installer's test).
/// Refuses anyone the app links, who is removed from their profile instead. Only a
/// manager's explicit action calls this; nothing removes these users on its own.
pub async fn remove_stray(
    repo: &RepositoryContext,
    terminal_id: i64,
    device_pin: &str,
) -> Result<(), DeviceSyncError> {
    if device_pin.trim().is_empty() {
        return Err(DeviceSyncError::Validation("No terminal user given".to_string()));
    }
    if !is_stray(repo, terminal_id, device_pin).await {
        return Err(DeviceSyncError::Validation(
            "That user is linked to someone in the app; remove them from their profile instead".to_string(),
        ));
    }
    let terminal = crate::repository::device::get_by_id(&repo.pool, terminal_id)
        .await?
        .filter(|t| t.kind == crate::service::device::KIND_DSF881)
        .ok_or_else(|| DeviceSyncError::Validation("That terminal no longer exists".to_string()))?;
    let client = client_for(&terminal).map_err(|_| DeviceSyncError::Offline)?;
    client.people_delete(&[device_pin.to_string()]).await.map_err(|e| match e {
        crate::service::dsf881::Dsf881Error::Unreachable(_) | crate::service::dsf881::Dsf881Error::TimedOut => {
            DeviceSyncError::Offline
        }
        other => DeviceSyncError::Validation(other.to_string()),
    })
}

/// A removal from a terminal that has not happened yet: someone deleted from the app
/// whose user is still on a terminal that was offline, or whose removal failed.
#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
pub struct PendingRemoval {
    pub terminal_id: i64,
    pub terminal_name: String,
    pub device_pin: String,
    pub subject_type: Option<String>,
    pub subject_id: Option<i64>,
    /// Usually gone with the record that was deleted.
    pub name: Option<String>,
    /// 'queued', 'sent' or 'failed'
    pub state: String,
    pub attempts: i64,
    pub last_error: Option<String>,
    pub queued_at: String,
}

/// Every removal still waiting on a DS-F881 terminal, oldest first. Read only.
pub async fn pending_removals(repo: &RepositoryContext) -> Result<Vec<PendingRemoval>, DeviceSyncError> {
    let rows = sqlx::query_as::<_, PendingRemoval>(
        "SELECT c.terminal_id, t.name AS terminal_name, c.payload AS device_pin, c.subject_type, c.subject_id,                 CASE c.subject_type                   WHEN 'staff' THEN (SELECT full_name FROM staff WHERE id = c.subject_id) WHEN 'day_pass' THEN (SELECT 'Day pass ' || customer_name FROM service_usage WHERE id = c.subject_id)                   ELSE (SELECT full_name FROM member WHERE id = c.subject_id) END AS name,                 c.state, c.attempts, c.last_error, CAST(c.created_at AS TEXT) AS queued_at            FROM device_command c JOIN device_terminal t ON t.id = c.terminal_id           WHERE t.kind = ? AND c.kind = ? AND c.state IN ('queued', 'sent', 'failed')           ORDER BY c.created_at, c.id",
    )
    .bind(crate::service::device::KIND_DSF881)
    .bind(crate::service::dsf881_sync::KIND_DELETE)
    .fetch_all(&repo.pool)
    .await?;
    Ok(rows)
}

/// Removes, from one terminal, a user ID the app issued but no longer links to
/// anyone. Refuses anything else, so an installer's users can never be deleted here.
pub async fn remove_unlinked(
    repo: &RepositoryContext,
    terminal_id: i64,
    device_pin: &str,
) -> Result<(), DeviceSyncError> {
    let Some((subject_type, subject_id)) = subject_for_pin(device_pin) else {
        return Err(DeviceSyncError::Validation(
            "Only users the app created can be removed from here".to_string(),
        ));
    };
    if crate::repository::device_access::get_enrollment(&repo.pool, terminal_id, subject_type, subject_id)
        .await?
        .is_some()
    {
        return Err(DeviceSyncError::Validation(
            "That user is linked to someone in the app; remove them from their profile instead".to_string(),
        ));
    }
    let terminal = crate::repository::device::get_by_id(&repo.pool, terminal_id)
        .await?
        .ok_or_else(|| DeviceSyncError::Validation("That terminal no longer exists".to_string()))?;
    let client = client_for(&terminal).map_err(|_| DeviceSyncError::Offline)?;
    client
        .people_delete(&[device_pin.to_string()])
        .await
        .map_err(|e| DeviceSyncError::Validation(e.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_terminal_user_row_is_read() {
        let u = parse_device_user(&json!({
            "UserID": "100000012", "Name": "Abebe", "CardNum": "0", "ExpirationDate": 1800000000,
            "FaceFeature": 1, "Fingerprint": 2
        }))
        .unwrap();
        assert_eq!(u.user_id, "100000012");
        assert!(u.has_face);
        assert_eq!(u.fingers, 2);
        assert_eq!(u.card, None, "card 0 means no card");
    }

    #[test]
    fn what_a_terminal_user_holds_is_named() {
        let device = DeviceUser {
            user_id: "7".into(), name: "Test".into(), expiration: 0, has_face: true, fingers: 2, card: Some("55".into()),
        };
        assert_eq!(holds(&device), vec!["Has a face", "2 fingerprint(s)", "Card 55"]);
        assert!(holds(&DeviceUser::default()).is_empty());
    }

    #[test]
    fn a_matching_person_has_no_differences() {
        let expected = Expected {
            name: "Abebe".into(), expiration: 1_800_000_000, has_face: true, fingers: 1, card: Some("55".into()),
        };
        let device = DeviceUser {
            user_id: "100000012".into(), name: "Abebe".into(), expiration: 1_800_000_030,
            has_face: true, fingers: 1, card: Some("55".into()),
        };
        assert!(differences(&expected, &device).is_empty());
    }

    #[test]
    fn every_kind_of_drift_is_named() {
        let expected = Expected {
            name: "Abebe Kebede".into(), expiration: 1_800_000_000, has_face: true, fingers: 2, card: Some("55".into()),
        };
        let device = DeviceUser {
            user_id: "100000012".into(), name: "Abebe".into(), expiration: 1_700_000_000,
            has_face: false, fingers: 0, card: None,
        };
        let d = differences(&expected, &device);
        assert_eq!(d.len(), 5, "{:?}", d);
        assert!(d.iter().any(|x| x.contains("Face missing")));
        assert!(d.iter().any(|x| x.contains("Card missing")));
    }
}
