//! Keeps every DS-F881 terminal holding the same people, and collects their scans.
//!
//! The app is the source of truth. Each terminal gets its own `device_enrollment` row
//! per person (same terminal user ID everywhere) with its own `device_credential`
//! rows, so the app can say exactly which terminal holds which face, fingerprint,
//! card or PIN. A face captured at one terminal is read back and kept in the
//! credential's `template_data`, then written to every other terminal.
//!
//! Changes travel through the existing `device_command` queue, one `user_upsert` or
//! `user_delete` per terminal. The record itself is built when it is sent, not when
//! it is queued, so a terminal that was off for a week receives the person as they
//! are now. A background worker drains the queue and reads new scans every few
//! seconds; a terminal it cannot reach keeps its queue until it is back.
//!
//! Access is enforced by date. Expired, frozen or suspended people stay on the
//! terminals with an expiry date in the past, so their face is kept and a renewal
//! takes effect as soon as the new date is written.

use crate::repository::device::{self as terminal_repo, DeviceTerminalRecord};
use crate::repository::device_access::{self, NewCommand, CLASS_DURABLE};
use crate::repository::RepositoryContext;
use crate::service::device::KIND_DSF881;
use crate::service::device_policy::DeviceUserState;
use crate::service::device_policy::AccessReason;
use crate::service::device_sync::{access_state_for, DeviceSyncError, SUBJECT_DAY_PASS, SUBJECT_STAFF};
use crate::service::dsf881::{
    Dsf881Client, Dsf881Error, DoorCommand, EnrollKind, EnrollResult, MAX_FINGER_INDEX,
};
use crate::service::dsf881_terminals::client_for;
use chrono::{DateTime, Datelike, TimeZone, Utc};
use once_cell::sync::Lazy;
use serde::Serialize;
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};
use std::sync::Mutex;
use std::time::Duration;
use tauri::{AppHandle, Emitter};

/// Members' terminal user IDs start here, so they can never land on the users an
/// installer left on a terminal (1, 2, 3, ...).
pub const MEMBER_PIN_OFFSET: i64 = 100_000_000;
/// Staff sit above members, matching the offset the SenseFace uses.
pub const STAFF_PIN_OFFSET: i64 = crate::service::device_policy::STAFF_PIN_OFFSET;
/// Day passes sit between members and staff, by the id of the drop-in they were bought on.
pub const DAY_PASS_PIN_OFFSET: i64 = 500_000_000;

/// The gym's clock, for "end of the day": Addis Ababa, UTC+3 all year (no daylight
/// saving). Fixed here rather than taken from the computer, which may be set to
/// another zone; terminals compare the expiry by the instant, so it must be right.
fn gym_offset() -> chrono::FixedOffset {
    chrono::FixedOffset::east_opt(3 * 3600).expect("UTC+3 is a valid offset")
}

/// What the terminal itself shows for "no expiry": 2099-12-31 23:59.
const NO_EXPIRY: i64 = 4_102_415_940;
/// The expiry written for someone blocked whose own end date is still ahead (a
/// freeze or a suspension): 2000-01-02, comfortably in the past on any clock.
const BLOCKED_EXPIRY: i64 = 946_771_200;

const WORKER_INTERVAL: Duration = Duration::from_secs(3);
/// How often expired day passes are taken off the terminals.
const CLEANUP_INTERVAL: Duration = Duration::from_secs(15 * 60);
/// Commands sent to one terminal per worker pass, so one busy terminal cannot hold
/// up scan collection on the others.
const COMMANDS_PER_PASS: usize = 10;
const RECORD_PAGE_SIZE: i64 = 50;
/// The `RecordType` of a scan the terminal recognised but refused, because the person's
/// expiry has passed. Seen at a gym running three of these terminals: people who were
/// pending or frozen only ever produced this type, and the normal ones (2, 3) began
/// once they were activated.
const RECORD_TYPE_REFUSED: i64 = 16;
/// How far back a single pass reads when catching up after an outage.
const MAX_RECORD_PAGES: i64 = 40;
/// A scan this close to now is someone at the door right now: it gets the full
/// check-in with the on-screen result. Older scans are recorded quietly.
const LIVE_SCAN_WINDOW_SECS: i64 = 120;
/// How often a reachable terminal's last-contact time is written. Every pass would
/// rewrite the row every three seconds for no benefit.
const SEEN_WRITE_INTERVAL_SECS: i64 = 20;

pub const KIND_UPSERT: &str = "user_upsert";
pub const KIND_DELETE: &str = "user_delete";

// --- identity ------------------------------------------------------------------------

/// The user ID a person has on every DS-F881 terminal.
pub fn pin_for(subject_type: &str, subject_id: i64) -> String {
    match subject_type {
        SUBJECT_STAFF => (STAFF_PIN_OFFSET + subject_id).to_string(),
        SUBJECT_DAY_PASS => (DAY_PASS_PIN_OFFSET + subject_id).to_string(),
        _ => (MEMBER_PIN_OFFSET + subject_id).to_string(),
    }
}

/// The person a terminal user ID belongs to, if it is one the app issued.
pub fn subject_for_pin(pin: &str) -> Option<(&'static str, i64)> {
    let n: i64 = pin.trim().parse().ok()?;
    if n > STAFF_PIN_OFFSET {
        Some((SUBJECT_STAFF, n - STAFF_PIN_OFFSET))
    } else if n > DAY_PASS_PIN_OFFSET {
        Some((SUBJECT_DAY_PASS, n - DAY_PASS_PIN_OFFSET))
    } else if n > MEMBER_PIN_OFFSET {
        Some(("member", n - MEMBER_PIN_OFFSET))
    } else {
        None
    }
}

// --- what a terminal should hold -----------------------------------------------------

/// The `ExpirationDate` (unix seconds) for an access decision.
///
/// Matches the SenseFace: access runs to the end of the expiry day at the gym
/// (Addis Ababa time, whatever this computer's clock is set to). A day pass instead
/// ends at its exact time.
pub fn expiration_for(state: &DeviceUserState, now: DateTime<Utc>) -> i64 {
    let end_of_day = |t: DateTime<Utc>| -> i64 {
        let local = t.with_timezone(&gym_offset());
        gym_offset()
            .with_ymd_and_hms(local.year(), local.month(), local.day(), 23, 59, 59)
            .single()
            .map(|d| d.timestamp())
            .unwrap_or_else(|| t.timestamp())
    };
    if state.reason == AccessReason::DayPass {
        if let Some(until) = state.valid_to {
            return if state.enabled { until.timestamp() } else { until.timestamp().min(now.timestamp() - 1) };
        }
    }
    if state.enabled {
        return state.valid_to.map(end_of_day).unwrap_or(NO_EXPIRY);
    }
    // Blocked. Keep the real end date when it has already passed, so the terminal
    // shows when the membership ended; otherwise a date long gone.
    match state.valid_to {
        Some(t) if t < now => end_of_day(t).min(now.timestamp() - 1),
        _ => BLOCKED_EXPIRY,
    }
}

/// The credentials one terminal should carry for a person.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Credentials {
    pub face: Option<String>,
    /// (slot, template)
    pub fingers: Vec<(i64, String)>,
    pub card: Option<String>,
    pub password: Option<String>,
}

/// Builds the record to send, starting from what the terminal already holds so that
/// fields the app does not manage (photo, department, time group, ...) are kept.
pub fn build_record(
    existing: Option<&Value>,
    pin: &str,
    name: &str,
    expiration: i64,
    creds: &Credentials,
) -> Value {
    let mut record = match existing {
        Some(Value::Object(map)) => Value::Object(map.clone()),
        _ => json!({
            "Job": "", "Department": "", "IdentityCard": "", "Attachment": "",
            "Photo": "", "PhotoLen": 0, "PhotoMD5": "",
            "AccessType": 0, "OpenTimes": 65535, "KeepOpen": 0, "Timegroup": 1,
            "Holidays": "", "Elevators": "", "Palmveins": [],
        }),
    };
    // The detail answer carries an MD5 of the face template; it describes the old
    // template, not necessarily the one being sent.
    if let Value::Object(map) = &mut record {
        map.remove("FaceFeatureMD5");
    }

    record["UserID"] = json!(pin);
    record["Name"] = json!(name);
    record["ExpirationDate"] = json!(expiration);
    record["CardNum"] = json!(creds.card.clone().unwrap_or_else(|| "0".to_string()));
    record["Password"] = json!(creds.password.clone().unwrap_or_default());
    record["FaceFeature"] = json!(creds.face.clone().unwrap_or_default());
    record["Fingerprints"] = Value::Array(
        creds
            .fingers
            .iter()
            .map(|(num, data)| json!({ "Num": num, "Data": data }))
            .collect(),
    );
    record
}

// --- terminals and mode --------------------------------------------------------------

/// The gym runs DS-F881 terminals and they are switched on.
pub async fn is_active(repo: &RepositoryContext) -> Result<bool, sqlx::Error> {
    Ok(terminal_repo::get_primary(&repo.pool)
        .await?
        .map(|p| p.kind == KIND_DSF881 && p.enabled != 0)
        .unwrap_or(false))
}

/// The gym has chosen DS-F881 terminals, switched on or not.
pub async fn is_selected(repo: &RepositoryContext) -> Result<bool, sqlx::Error> {
    Ok(terminal_repo::get_primary(&repo.pool)
        .await?
        .map(|p| p.kind == KIND_DSF881)
        .unwrap_or(false))
}

pub async fn terminals(repo: &RepositoryContext) -> Result<Vec<DeviceTerminalRecord>, sqlx::Error> {
    terminal_repo::list_by_kind(&repo.pool, KIND_DSF881).await
}

async fn terminal(repo: &RepositoryContext, id: i64) -> Result<DeviceTerminalRecord, DeviceSyncError> {
    terminal_repo::get_by_id(&repo.pool, id)
        .await?
        .filter(|t| t.kind == KIND_DSF881)
        .ok_or_else(|| DeviceSyncError::Validation("That terminal no longer exists".to_string()))
}

/// The terminal enrolment starts on unless staff pick another.
pub async fn default_terminal(repo: &RepositoryContext) -> Result<Option<DeviceTerminalRecord>, sqlx::Error> {
    let all = terminals(repo).await?;
    Ok(all
        .iter()
        .find(|t| t.is_enroll_default != 0)
        .or_else(|| all.first())
        .cloned())
}

// --- one terminal at a time ----------------------------------------------------------

/// Terminals currently being talked to. A capture and a queued write to the same
/// terminal must not interleave: the write could land between the capture and the
/// read-back and wipe the face that was just taken.
static BUSY: Lazy<Mutex<HashSet<i64>>> = Lazy::new(|| Mutex::new(HashSet::new()));

struct TerminalLock(i64);

impl Drop for TerminalLock {
    fn drop(&mut self) {
        if let Ok(mut busy) = BUSY.lock() {
            busy.remove(&self.0);
        }
    }
}

fn try_lock(terminal_id: i64) -> Option<TerminalLock> {
    let mut busy = BUSY.lock().ok()?;
    if busy.insert(terminal_id) {
        Some(TerminalLock(terminal_id))
    } else {
        None
    }
}

async fn lock(terminal_id: i64) -> Result<TerminalLock, DeviceSyncError> {
    for _ in 0..100 {
        if let Some(guard) = try_lock(terminal_id) {
            return Ok(guard);
        }
        tokio::time::sleep(Duration::from_millis(150)).await;
    }
    Err(DeviceSyncError::Validation(
        "The terminal is busy. Try again in a moment.".to_string(),
    ))
}

// --- queueing ------------------------------------------------------------------------

/// Queues the current record of one person to every terminal. A no-op when the gym
/// does not run DS-F881 terminals, so any write path can call it.
pub async fn queue_subject_sync(
    repo: &RepositoryContext,
    subject_type: &str,
    subject_id: i64,
) -> Result<bool, DeviceSyncError> {
    if !is_active(repo).await? {
        return Ok(false);
    }
    // Validates the person exists before anything is queued.
    access_state_for(repo, subject_type, subject_id).await?;
    let pin = pin_for(subject_type, subject_id);
    for t in terminals(repo).await? {
        queue_upsert(repo, t.id, subject_type, subject_id, &pin).await?;
    }
    Ok(true)
}

async fn queue_upsert(
    repo: &RepositoryContext,
    terminal_id: i64,
    subject_type: &str,
    subject_id: i64,
    pin: &str,
) -> Result<(), DeviceSyncError> {
    device_access::ensure_enrollment(&repo.pool, terminal_id, subject_type, subject_id, pin).await?;
    device_access::supersede_pending_for_subject(&repo.pool, terminal_id, subject_type, subject_id)
        .await?;
    device_access::enqueue(
        &repo.pool,
        NewCommand {
            terminal_id,
            class: CLASS_DURABLE,
            kind: KIND_UPSERT,
            // Built at send time from the person's current state; nothing to carry.
            payload: pin,
            subject_type: Some(subject_type),
            subject_id: Some(subject_id),
            expires_at: None,
        },
    )
    .await?;
    Ok(())
}

/// Removes a person from every terminal. Only for deletion: expiry keeps them.
pub async fn queue_subject_removal(
    repo: &RepositoryContext,
    subject_type: &str,
    subject_id: i64,
) -> Result<bool, DeviceSyncError> {
    if !is_selected(repo).await? {
        return Ok(false);
    }
    let mut queued = false;
    for t in terminals(repo).await? {
        let Some(enrollment) =
            device_access::get_enrollment(&repo.pool, t.id, subject_type, subject_id).await?
        else {
            continue;
        };
        device_access::supersede_pending_for_subject(&repo.pool, t.id, subject_type, subject_id)
            .await?;
        device_access::enqueue(
            &repo.pool,
            NewCommand {
                terminal_id: t.id,
                class: CLASS_DURABLE,
                kind: KIND_DELETE,
                payload: &enrollment.device_pin,
                subject_type: Some(subject_type),
                subject_id: Some(subject_id),
                expires_at: None,
            },
        )
        .await?;
        // The PIN travels in the command, so the link can go now. Its credentials
        // (and templates) go with it by cascade.
        device_access::delete_enrollment(&repo.pool, enrollment.id).await?;
        queued = true;
    }
    Ok(queued)
}

/// Removes terminal links for people no longer in the app, and tells the terminals.
/// Catches anyone deleted by a path that skipped [`queue_subject_removal`].
pub async fn purge_orphans(repo: &RepositoryContext) -> Result<i64, DeviceSyncError> {
    let orphans: Vec<(i64, i64, String, i64, String)> = sqlx::query_as(&format!(
        "SELECT e.id, e.terminal_id, e.subject_type, e.subject_id, e.device_pin \
           FROM device_enrollment e JOIN device_terminal t ON t.id = e.terminal_id \
          WHERE t.kind = ? \
            AND NOT ((e.subject_type = 'member' AND EXISTS(SELECT 1 FROM member m WHERE m.id = e.subject_id)) \
                  OR (e.subject_type = 'staff' AND EXISTS(SELECT 1 FROM staff s WHERE s.id = e.subject_id)) \
                  OR (e.subject_type = 'day_pass' AND EXISTS(SELECT 1 FROM service_usage su \
                        JOIN usage_service us ON us.id = su.usage_service_id \
                        WHERE su.id = e.subject_id AND {h} IS NOT NULL \
                          AND datetime(su.created_at, '+' || {h} || ' hours') > datetime('now'))))",
        h = crate::service::device_sync::door_hours_sql()
    ))
    .bind(KIND_DSF881)
    // A pass that has run out goes too, with the face or fingerprint taken for it: the
    // terminal already refuses it by its expiry, and this keeps visitors' biometrics
    // and the terminal's user list from piling up.
    .fetch_all(&repo.pool)
    .await?;

    for (enrollment_id, terminal_id, subject_type, subject_id, pin) in &orphans {
        device_access::supersede_pending_for_subject(&repo.pool, *terminal_id, subject_type, *subject_id)
            .await?;
        device_access::enqueue(
            &repo.pool,
            NewCommand {
                terminal_id: *terminal_id,
                class: CLASS_DURABLE,
                kind: KIND_DELETE,
                payload: pin,
                subject_type: Some(subject_type),
                subject_id: Some(*subject_id),
                expires_at: None,
            },
        )
        .await?;
        device_access::delete_enrollment(&repo.pool, *enrollment_id).await?;
    }
    if !orphans.is_empty() {
        crate::service::device_log::info(format!(
            "DS-F881: removing {} terminal record(s) for people no longer in the app",
            orphans.len()
        ));
    }
    Ok(orphans.len() as i64)
}

/// Queues everyone the app has linked to DS-F881 terminals onto one terminal: for a
/// terminal added later, or one that was replaced or reset.
pub async fn load_terminal(repo: &RepositoryContext, terminal_id: i64) -> Result<i64, DeviceSyncError> {
    let target = terminal(repo, terminal_id).await?;
    // Everyone already linked to a terminal (expired members included, so their face
    // is there for renewal), plus every current member and staff member, so a gym that
    // switched the terminals on after adding people still gets everyone.
    let subjects: Vec<(String, i64)> = sqlx::query_as(
        "SELECT e.subject_type, e.subject_id FROM device_enrollment e \
           JOIN device_terminal t ON t.id = e.terminal_id \
          WHERE t.kind = ? \
            AND ((e.subject_type = 'member' AND EXISTS(SELECT 1 FROM member m WHERE m.id = e.subject_id)) \
              OR (e.subject_type = 'staff' AND EXISTS(SELECT 1 FROM staff s WHERE s.id = e.subject_id))) \
         UNION \
         SELECT 'member', id FROM member WHERE status IN ('active', 'frozen', 'pending') \
         UNION \
         SELECT 'staff', id FROM staff WHERE COALESCE(status, 'active') <> 'terminated'",
    )
    .bind(KIND_DSF881)
    .fetch_all(&repo.pool)
    .await?;

    for (subject_type, subject_id) in &subjects {
        let pin = pin_for(subject_type, *subject_id);
        copy_credentials_to(repo, target.id, subject_type, *subject_id, &pin).await?;
        queue_upsert(repo, target.id, subject_type, *subject_id, &pin).await?;
    }
    Ok(subjects.len() as i64)
}

// --- credentials ---------------------------------------------------------------------

#[derive(Debug, Clone)]
struct StoredCredential {
    method: String,
    finger_index: i64,
    value: Option<String>,
    template: Option<String>,
}

async fn subject_credentials(
    repo: &RepositoryContext,
    subject_type: &str,
    subject_id: i64,
) -> Result<Vec<StoredCredential>, sqlx::Error> {
    let rows: Vec<(String, i64, Option<String>, Option<String>)> = sqlx::query_as(
        "SELECT c.method, c.finger_index, c.value, c.template_data \
           FROM device_credential c JOIN device_enrollment e ON e.id = c.enrollment_id \
           JOIN device_terminal t ON t.id = e.terminal_id \
          WHERE t.kind = ? AND e.subject_type = ? AND e.subject_id = ? \
          ORDER BY c.updated_at ASC",
    )
    .bind(KIND_DSF881)
    .bind(subject_type)
    .bind(subject_id)
    .fetch_all(&repo.pool)
    .await?;
    Ok(rows
        .into_iter()
        .map(|(method, finger_index, value, template)| StoredCredential {
            method,
            finger_index,
            value,
            template,
        })
        .collect())
}

/// Makes sure a terminal's enrolment holds every credential the person has anywhere,
/// as `pending` until a write to that terminal succeeds. Used when a terminal is
/// loaded after the fact.
async fn copy_credentials_to(
    repo: &RepositoryContext,
    terminal_id: i64,
    subject_type: &str,
    subject_id: i64,
    pin: &str,
) -> Result<(), DeviceSyncError> {
    let enrollment =
        device_access::ensure_enrollment(&repo.pool, terminal_id, subject_type, subject_id, pin).await?;
    let existing = device_access::list_credentials(&repo.pool, enrollment.id).await?;
    // Newest last, so a later write of the same slot wins.
    let mut latest: HashMap<(String, i64), StoredCredential> = HashMap::new();
    for c in subject_credentials(repo, subject_type, subject_id).await? {
        let usable = c.template.is_some() || c.value.is_some();
        if usable {
            latest.insert((c.method.clone(), c.finger_index), c);
        }
    }
    for ((method, index), c) in latest {
        if existing.iter().any(|e| e.method == method && e.finger_index == index) {
            continue;
        }
        put_credential(repo, enrollment.id, &method, index, "pending", c.value.as_deref(), c.template.as_deref())
            .await?;
    }
    Ok(())
}

async fn put_credential(
    repo: &RepositoryContext,
    enrollment_id: i64,
    method: &str,
    finger_index: i64,
    state: &str,
    value: Option<&str>,
    template: Option<&str>,
) -> Result<(), DeviceSyncError> {
    device_access::upsert_credential(&repo.pool, enrollment_id, method, finger_index, state, value).await?;
    if let Some(template) = template {
        device_access::store_template(&repo.pool, enrollment_id, method, finger_index, template, "", "")
            .await?;
    }
    if state == "enrolled" {
        device_access::mark_credential_enrolled(&repo.pool, enrollment_id, method, finger_index).await?;
    }
    Ok(())
}

/// The credentials a terminal's enrolment says it should carry.
async fn credentials_for_enrollment(
    repo: &RepositoryContext,
    enrollment_id: i64,
) -> Result<Credentials, sqlx::Error> {
    let rows: Vec<(String, i64, Option<String>, Option<String>)> = sqlx::query_as(
        "SELECT method, finger_index, value, template_data FROM device_credential \
          WHERE enrollment_id = ? ORDER BY method, finger_index",
    )
    .bind(enrollment_id)
    .fetch_all(&repo.pool)
    .await?;

    let mut creds = Credentials::default();
    for (method, index, value, template) in rows {
        match method.as_str() {
            "face" => creds.face = template.filter(|t| !t.is_empty()),
            "finger" => {
                if let Some(t) = template.filter(|t| !t.is_empty()) {
                    creds.fingers.push((index, t));
                }
            }
            "card" => creds.card = value.filter(|v| !v.is_empty()),
            "password" => creds.password = value.filter(|v| !v.is_empty()),
            _ => {}
        }
    }
    Ok(creds)
}

/// Sets a card number or PIN on every terminal.
pub async fn set_value_credential(
    repo: &RepositoryContext,
    subject_type: &str,
    subject_id: i64,
    method: &str,
    value: &str,
) -> Result<String, DeviceSyncError> {
    if method != "card" && method != "password" {
        return Err(DeviceSyncError::Validation(format!("'{}' is not set by value", method)));
    }
    let value = value.trim();
    if value.is_empty() {
        return Err(DeviceSyncError::Validation(format!("Enter a value for the {}", method)));
    }
    if method == "password" && (!value.chars().all(|c| c.is_ascii_digit()) || !(4..=6).contains(&value.len())) {
        return Err(DeviceSyncError::Validation("A PIN is 4 to 6 digits".to_string()));
    }
    if method == "card" && !value.chars().all(|c| c.is_ascii_digit()) {
        return Err(DeviceSyncError::Validation("A card number is digits only".to_string()));
    }
    access_state_for(repo, subject_type, subject_id).await?;
    let pin = pin_for(subject_type, subject_id);
    for t in terminals(repo).await? {
        let enrollment =
            device_access::ensure_enrollment(&repo.pool, t.id, subject_type, subject_id, &pin).await?;
        put_credential(repo, enrollment.id, method, 0, "pending", Some(value), None).await?;
    }
    queue_subject_sync(repo, subject_type, subject_id).await?;
    Ok(pin)
}

/// Door access given with a day pass.
#[derive(Debug, Clone, Serialize)]
pub struct DayPassAccess {
    /// The PIN a walk-in types at the door. None for a member, who uses their own face,
    /// fingerprint or card.
    pub pin: Option<String>,
    pub until: DateTime<Utc>,
}

/// Opens the door for a drop-in just bought whose service opens it (its own hours, or a
/// Daily pass with the hours in Settings): a walk-in gets a temporary terminal user with
/// a PIN of their own as a backup, and the desk can then capture their face or
/// fingerprint onto the same user ([`enroll`] with [`SUBJECT_DAY_PASS`]); a member's
/// own access is opened. Both run until that many hours after purchase, enforced by
/// each terminal's own clock. Anything else, or a gym without DS-F881 terminals, gets
/// nothing.
pub async fn issue_day_pass(
    repo: &RepositoryContext,
    usage_id: i64,
) -> Result<Option<DayPassAccess>, DeviceSyncError> {
    if !is_selected(repo).await? {
        return Ok(None);
    }
    let row: Option<(String, Option<i64>)> =
        sqlx::query_as("SELECT customer_type, member_id FROM service_usage WHERE id = ?")
            .bind(usage_id)
            .fetch_optional(&repo.pool)
            .await?;
    let Some((customer_type, member_id)) = row else {
        return Ok(None);
    };
    let Some(until) = crate::service::device_sync::usage_door_until(repo, usage_id).await? else {
        return Ok(None);
    };

    if customer_type == "member" {
        if let Some(id) = member_id {
            queue_subject_sync(repo, "member", id).await?;
        }
        return Ok(Some(DayPassAccess { pin: None, until }));
    }

    let pin = unused_pin(repo).await?;
    set_value_credential(repo, SUBJECT_DAY_PASS, usage_id, "password", &pin).await?;
    Ok(Some(DayPassAccess { pin: Some(pin), until }))
}

/// The door access of a day pass already sold, to show it again after its first screen
/// was closed: a walk-in's PIN as issued (or a new one, when it never got one) and the
/// end time. None when the gym runs no DS-F881 terminals or the drop-in opens no door.
pub async fn day_pass_access(
    repo: &RepositoryContext,
    usage_id: i64,
) -> Result<Option<DayPassAccess>, DeviceSyncError> {
    if !is_selected(repo).await? {
        return Ok(None);
    }
    let customer_type: Option<String> = sqlx::query_scalar("SELECT customer_type FROM service_usage WHERE id = ?")
        .bind(usage_id)
        .fetch_optional(&repo.pool)
        .await?;
    let Some(customer_type) = customer_type else {
        return Err(DeviceSyncError::Validation("That drop-in no longer exists".to_string()));
    };
    let Some(until) = crate::service::device_sync::usage_door_until(repo, usage_id).await? else {
        return Ok(None);
    };
    if until <= Utc::now() {
        return Err(DeviceSyncError::Validation("This door pass has already ended".to_string()));
    }
    if customer_type == "member" {
        return Ok(Some(DayPassAccess { pin: None, until }));
    }
    let pin: Option<String> = sqlx::query_scalar(
        "SELECT c.value FROM device_credential c JOIN device_enrollment e ON e.id = c.enrollment_id \
          WHERE e.subject_type = ? AND e.subject_id = ? AND c.method = 'password' \
            AND c.value IS NOT NULL AND c.value <> '' \
          ORDER BY c.id LIMIT 1",
    )
    .bind(SUBJECT_DAY_PASS)
    .bind(usage_id)
    .fetch_optional(&repo.pool)
    .await?;
    match pin {
        Some(pin) => Ok(Some(DayPassAccess { pin: Some(pin), until })),
        None => issue_day_pass(repo, usage_id).await,
    }
}

/// How many hours a drop-in service opens the door, None when it opens none. Read from
/// the service, so it needs nothing of a sale just made.
pub async fn service_door_hours(repo: &RepositoryContext, usage_service_id: i64) -> Result<Option<i64>, sqlx::Error> {
    let hours: Option<Option<i64>> = sqlx::query_scalar(&format!(
        "SELECT {} FROM usage_service us WHERE us.id = ?",
        crate::service::device_sync::door_hours_sql()
    ))
    .bind(usage_service_id)
    .fetch_optional(&repo.pool)
    .await?;
    Ok(hours.flatten())
}

/// A random PIN, of the length set in Settings (4 or 6 digits), that no one else on
/// the terminals holds. It never starts with 0, in case a keypad drops it.
async fn unused_pin(repo: &RepositoryContext) -> Result<String, DeviceSyncError> {
    let digits = crate::repository::settings::day_pass_pin_length(&repo.pool).await as u32;
    let low = 10u128.pow(digits - 1);
    let span = 10u128.pow(digits) - low;
    for _ in 0..50 {
        let n = low + uuid::Uuid::new_v4().as_u128() % span;
        let pin = n.to_string();
        let taken: bool = sqlx::query_scalar(
            "SELECT EXISTS(SELECT 1 FROM device_credential WHERE method = 'password' AND value = ?)",
        )
        .bind(&pin)
        .fetch_one(&repo.pool)
        .await?;
        if !taken {
            return Ok(pin);
        }
    }
    Err(DeviceSyncError::Validation("Could not find a free PIN; try again".to_string()))
}

/// Removes one access method from every terminal.
pub async fn remove_credential(
    repo: &RepositoryContext,
    subject_type: &str,
    subject_id: i64,
    method: &str,
    finger_index: i64,
) -> Result<bool, DeviceSyncError> {
    let mut removed = false;
    for t in terminals(repo).await? {
        if let Some(e) = device_access::get_enrollment(&repo.pool, t.id, subject_type, subject_id).await? {
            device_access::delete_credential(&repo.pool, e.id, method, finger_index).await?;
            removed = true;
        }
    }
    // The next write leaves the method off the record, which removes it on the terminal.
    queue_subject_sync(repo, subject_type, subject_id).await?;
    Ok(removed)
}

// --- capture -------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize)]
pub struct EnrollOutcome {
    pub ok: bool,
    pub device_pin: String,
    pub message: String,
    /// Other terminals the capture was queued to.
    pub copied_to: i64,
    /// The terminal the capture ran on.
    pub terminal_id: i64,
    /// When the face or finger already belongs to another terminal user: their ID.
    pub duplicate_pin: Option<String>,
    /// That user is a leftover nobody in the app is linked to (someone deleted, or a
    /// user added on the terminal itself), so it may be removed to free the face.
    pub duplicate_removable: bool,
}

/// Captures a face or fingerprint at one terminal, keeps it, and sends it to the rest.
///
/// Waits while the person presents themselves (the terminal times out on its own),
/// so the result is known when this returns.
pub async fn enroll(
    repo: &RepositoryContext,
    app: Option<&AppHandle>,
    subject_type: &str,
    subject_id: i64,
    terminal_id: i64,
    method: &str,
    finger_index: i64,
) -> Result<EnrollOutcome, DeviceSyncError> {
    if !is_active(repo).await? {
        return Err(DeviceSyncError::NotConfigured);
    }
    let (kind, index) = match method {
        "face" => (EnrollKind::Face, 1),
        "finger" if (0..=MAX_FINGER_INDEX).contains(&finger_index) => (EnrollKind::Fingerprint, finger_index),
        "finger" => {
            return Err(DeviceSyncError::Validation(
                "This terminal holds up to three fingerprints".to_string(),
            ))
        }
        other => return Err(DeviceSyncError::Validation(format!("'{}' is not captured at the terminal", other))),
    };
    let slot = if method == "face" { 0 } else { finger_index };
    let target = terminal(repo, terminal_id).await?;
    let (name, state) = access_state_for(repo, subject_type, subject_id).await?;
    let pin = pin_for(subject_type, subject_id);

    // Every terminal gets an enrolment row now, so the capture can be copied to all.
    for t in terminals(repo).await? {
        device_access::ensure_enrollment(&repo.pool, t.id, subject_type, subject_id, &pin).await?;
    }
    let enrollment = device_access::get_enrollment(&repo.pool, target.id, subject_type, subject_id)
        .await?
        .ok_or_else(|| DeviceSyncError::Database("enrolment row missing".to_string()))?;

    let _guard = lock(target.id).await?;
    let unreachable = || {
        DeviceSyncError::Validation(format!(
            "{} is not reachable. Check it is switched on and connected to the network.",
            target.name
        ))
    };
    let client = client_for(&target).map_err(|_| unreachable())?;

    // The terminal can only attach a capture to a user it holds, so write the person
    // first, with everything they already have.
    push_now(repo, &client, &target, enrollment.id, &pin, &name, &state)
        .await
        .map_err(|e| match e {
            DeviceSyncError::Offline => unreachable(),
            other => other,
        })?;

    // What this slot held before, so a replacement that did not happen is not
    // mistaken for one that did when the terminal's record is read back below.
    let previous: Option<String> = sqlx::query_as::<_, (Option<String>,)>(
        "SELECT template_data FROM device_credential           WHERE enrollment_id = ? AND method = ? AND finger_index = ?",
    )
    .bind(enrollment.id)
    .bind(method)
    .bind(slot)
    .fetch_optional(&repo.pool)
    .await?
    .and_then(|(t,)| t);

    let label = if method == "face" { "Face".to_string() } else { format!("Fingerprint {}", finger_index + 1) };
    let not_captured = |message: String| EnrollOutcome {
        ok: false,
        device_pin: pin.clone(),
        message,
        copied_to: 0,
        terminal_id: target.id,
        duplicate_pin: None,
        duplicate_removable: false,
    };

    let answer = client.enroll(&pin, kind, index).await;
    let reason = match answer {
        Ok(EnrollResult::Captured) => None,
        Ok(EnrollResult::Duplicate(other)) => {
            let owner = owner_name(repo, &other).await;
            let removable = crate::service::dsf881_audit::is_stray(repo, target.id, &other).await;
            let hint = if removable {
                " That entry is not linked to anyone in the app; remove it from the terminal and try again."
            } else {
                ""
            };
            let mut outcome = not_captured(format!(
                "This {} is already registered to {}.{}",
                label.to_lowercase(),
                owner,
                hint
            ));
            outcome.duplicate_pin = Some(other);
            outcome.duplicate_removable = removable;
            return Ok(outcome);
        }
        Ok(EnrollResult::Failed) => Some(format!(
            "{} was not captured. The terminal timed out or could not read it. Try again.",
            label
        )),
        Ok(EnrollResult::Other(code)) => {
            Some(format!("The terminal ended the registration with code {}.", code))
        }
        // A capture cancelled on the terminal gets no answer at all.
        Err(Dsf881Error::TimedOut) => Some(format!(
            "{} did not confirm a capture. It was cancelled at the terminal or nobody presented. Try again.",
            target.name
        )),
        Err(Dsf881Error::Unreachable(_)) | Err(Dsf881Error::NotConfigured) => return Err(unreachable()),
        Err(other) => return Err(DeviceSyncError::Validation(other.to_string())),
    };

    // The terminal's own record decides. An answer can be lost on the way back even
    // though the capture worked, and making the member do it again would be wrong.
    let template = match client.people_get_detail(&pin).await {
        Ok(detail) => template_from_detail(&detail, kind, finger_index),
        Err(_) if reason.is_some() => None,
        Err(Dsf881Error::Unreachable(_)) | Err(Dsf881Error::TimedOut) => return Err(unreachable()),
        Err(other) => return Err(DeviceSyncError::Validation(other.to_string())),
    }
    .filter(|t| previous.as_deref() != Some(t.as_str()) || reason.is_none());

    let template = match (template, reason) {
        (Some(t), _) => t,
        (None, Some(message)) => return Ok(not_captured(message)),
        (None, None) => {
            return Ok(not_captured(format!(
                "The terminal reported the {} captured but returned no template. Try again.",
                label.to_lowercase()
            )))
        }
    };

    put_credential(repo, enrollment.id, method, slot, "enrolled", None, Some(&template)).await?;
    terminal_repo::mark_seen(&repo.pool, target.id).await?;

    let mut copied_to = 0;
    for t in terminals(repo).await? {
        if t.id == target.id {
            continue;
        }
        let e = device_access::ensure_enrollment(&repo.pool, t.id, subject_type, subject_id, &pin).await?;
        put_credential(repo, e.id, method, slot, "pending", None, Some(&template)).await?;
        queue_upsert(repo, t.id, subject_type, subject_id, &pin).await?;
        copied_to += 1;
    }

    if let Some(app) = app {
        let _ = app.emit(
            "device:enroll_result",
            json!({
                "subject_type": subject_type, "subject_id": subject_id,
                "method": method, "finger_index": slot, "terminal_id": target.id,
            }),
        );
    }
    log::info!(
        "DS-F881: captured {} for {} {} at terminal {}, copying to {} other(s)",
        method, subject_type, subject_id, target.id, copied_to
    );
    Ok(EnrollOutcome {
        ok: true,
        device_pin: pin,
        message: if copied_to > 0 {
            format!("{} registered at {}. Copying to {} other terminal(s).", label, target.name, copied_to)
        } else {
            format!("{} registered at {}.", label, target.name)
        },
        copied_to,
        terminal_id: target.id,
        duplicate_pin: None,
        duplicate_removable: false,
    })
}

/// The template a user detail answer carries for one slot.
fn template_from_detail(detail: &Value, kind: EnrollKind, finger_index: i64) -> Option<String> {
    match kind {
        EnrollKind::Face => detail.get("FaceFeature").and_then(Value::as_str).map(str::to_string),
        EnrollKind::Fingerprint => detail
            .get("Fingerprints")
            .and_then(Value::as_array)?
            .iter()
            .find(|f| f.get("Num").and_then(Value::as_i64) == Some(finger_index))
            .and_then(|f| f.get("Data").and_then(Value::as_str))
            .map(str::to_string),
    }
    .filter(|t| !t.is_empty())
}

/// A person's photo as a terminal holds it.
#[derive(Debug, Clone, Serialize)]
pub struct SubjectPhoto {
    pub mime: String,
    /// Base64 of the image bytes.
    pub data: String,
    pub terminal_id: i64,
}

/// The photo a terminal took of this person, if any terminal has one. Read-only:
/// nothing is stored locally or synced. The app never sends photos itself, so
/// usually only the terminal where the face was captured holds one; the enrolment
/// default terminal is asked first, then the rest.
pub async fn subject_photo(
    repo: &RepositoryContext,
    subject_type: &str,
    subject_id: i64,
) -> Result<Option<SubjectPhoto>, DeviceSyncError> {
    if subject_type != "member" && subject_type != SUBJECT_STAFF {
        return Err(DeviceSyncError::Validation(format!("Unknown person type '{}'", subject_type)));
    }
    if !is_active(repo).await? {
        return Ok(None);
    }
    // The terminal keeps the photo it took after the face itself is removed, so only
    // show it while the person still has a face here. Otherwise a removed face looks
    // as if it were still registered.
    let has_face: bool = sqlx::query_scalar(
        "SELECT EXISTS(SELECT 1 FROM device_credential c \
           JOIN device_enrollment e ON e.id = c.enrollment_id \
           JOIN device_terminal t ON t.id = e.terminal_id \
          WHERE t.kind = ? AND e.subject_type = ? AND e.subject_id = ? \
            AND c.method = 'face' AND c.template_data IS NOT NULL)",
    )
    .bind(crate::service::device::KIND_DSF881)
    .bind(subject_type)
    .bind(subject_id)
    .fetch_one(&repo.pool)
    .await?;
    if !has_face {
        return Ok(None);
    }
    let pin = pin_for(subject_type, subject_id);
    let mut all = terminals(repo).await?;
    all.sort_by_key(|t| if t.is_enroll_default != 0 { 0 } else { 1 });

    for t in all {
        let Ok(client) = client_for(&t) else { continue };
        let detail = match client.people_get_detail(&pin).await {
            Ok(d) => d,
            Err(e) => {
                log::debug!("DS-F881 photo: no detail for {} at terminal {}: {}", pin, t.id, e);
                continue;
            }
        };
        let Some(path) = detail.get("Photo").and_then(Value::as_str).filter(|p| !p.trim().is_empty()) else {
            continue;
        };
        match client.photo(path).await {
            Ok(Some(bytes)) => {
                use base64::Engine;
                let mime = crate::service::dsf881::image_mime(&bytes).unwrap_or("image/jpeg");
                return Ok(Some(SubjectPhoto {
                    mime: mime.to_string(),
                    data: base64::engine::general_purpose::STANDARD.encode(&bytes),
                    terminal_id: t.id,
                }));
            }
            Ok(None) => continue,
            Err(e) => {
                log::debug!("DS-F881 photo: download failed for {} at terminal {}: {}", pin, t.id, e);
                continue;
            }
        }
    }
    Ok(None)
}

async fn owner_name(repo: &RepositoryContext, pin: &str) -> String {
    let Some((subject_type, id)) = subject_for_pin(pin) else {
        return format!("another user on the terminal (ID {})", pin);
    };
    let sql = if subject_type == SUBJECT_STAFF {
        "SELECT full_name FROM staff WHERE id = ?"
    } else if subject_type == SUBJECT_DAY_PASS {
        "SELECT 'day-pass visitor ' || customer_name FROM service_usage WHERE id = ?"
    } else {
        "SELECT full_name FROM member WHERE id = ?"
    };
    match sqlx::query_as::<_, (String,)>(sql).bind(id).fetch_optional(&repo.pool).await {
        Ok(Some((name,))) => name,
        _ => format!("terminal user {}", pin),
    }
}

fn offline_or(e: Dsf881Error) -> DeviceSyncError {
    match e {
        Dsf881Error::Unreachable(_) | Dsf881Error::TimedOut | Dsf881Error::NotConfigured => {
            DeviceSyncError::Offline
        }
        other => DeviceSyncError::Validation(other.to_string()),
    }
}

/// Writes one person to one terminal now and records what was written.
async fn push_now(
    repo: &RepositoryContext,
    client: &Dsf881Client,
    target: &DeviceTerminalRecord,
    enrollment_id: i64,
    pin: &str,
    name: &str,
    state: &DeviceUserState,
) -> Result<(), DeviceSyncError> {
    let creds = credentials_for_enrollment(repo, enrollment_id).await?;
    // Read-modify-write. A refusal here means the terminal does not hold the user yet.
    let existing = match client.people_get_detail(pin).await {
        Ok(v) => Some(v),
        Err(Dsf881Error::Device { .. }) => None,
        Err(e) => return Err(offline_or(e)),
    };
    let record = build_record(existing.as_ref(), pin, name, expiration_for(state, Utc::now()), &creds);
    client.people_save(&record, None).await.map_err(offline_or)?;

    device_access::record_push(&repo.pool, enrollment_id, state.enabled, state.valid_to).await?;
    // Everything just written is now on this terminal.
    sqlx::query(
        "UPDATE device_credential SET state = 'enrolled', \
         enrolled_at = COALESCE(enrolled_at, CURRENT_TIMESTAMP), updated_at = CURRENT_TIMESTAMP \
         WHERE enrollment_id = ? AND state = 'pending' \
           AND (template_data IS NOT NULL OR value IS NOT NULL)",
    )
    .bind(enrollment_id)
    .execute(&repo.pool)
    .await?;
    let _ = target;
    Ok(())
}

// --- door ----------------------------------------------------------------------------

pub async fn unlock(
    repo: &RepositoryContext,
    terminal_id: Option<i64>,
    actor_user_id: Option<i64>,
) -> Result<String, DeviceSyncError> {
    let target = match terminal_id {
        Some(id) => terminal(repo, id).await?,
        None => default_terminal(repo).await?.ok_or(DeviceSyncError::NotConfigured)?,
    };
    let outcome = match client_for(&target) {
        Ok(client) => client.door(DoorCommand::OpenDoor).await,
        Err(e) => Err(e),
    };
    let (result, detail) = match &outcome {
        Ok(()) => ("ok", target.name.clone()),
        Err(e) => ("failed", format!("{}: {}", target.name, e)),
    };
    device_access::log_door_event(
        &repo.pool,
        device_access::DoorEvent {
            terminal_id: target.id,
            action: "remote_unlock",
            actor_user_id,
            subject_type: None,
            subject_id: None,
            reason: if outcome.is_ok() { None } else { Some("device_error") },
            result,
            detail: Some(&detail),
        },
    )
    .await?;
    outcome.map_err(offline_or)?;
    log::info!("DS-F881: remote unlock of '{}' by user {:?}", target.name, actor_user_id);
    Ok(target.name)
}

// --- status for the member screen ----------------------------------------------------

#[derive(Debug, Clone, Serialize)]
pub struct TerminalCredential {
    pub method: String,
    pub finger_index: i64,
    /// 'enrolled' (on this terminal) or 'pending' (waiting to be written).
    pub state: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct SubjectTerminal {
    pub terminal_id: i64,
    pub name: String,
    pub connected: bool,
    pub is_enroll_default: bool,
    /// The person's record has been written to this terminal at least once.
    pub on_terminal: bool,
    /// A write is waiting for this terminal.
    pub pending: bool,
    pub last_pushed_at: Option<String>,
    pub last_error: Option<String>,
    /// Automatic retrying has stopped after repeated refusals.
    pub blocked: bool,
    pub credentials: Vec<TerminalCredential>,
}

#[derive(Debug, Clone, Serialize)]
pub struct SubjectMethod {
    pub method: String,
    pub finger_index: i64,
    /// Card number; never the PIN.
    pub value: Option<String>,
    pub on_terminals: i64,
    pub pending_terminals: i64,
}

#[derive(Debug, Clone, Serialize)]
pub struct SubjectAccess {
    pub device_pin: String,
    pub terminal_count: i64,
    pub expiration: Option<i64>,
    pub enabled: bool,
    pub reason: String,
    pub methods: Vec<SubjectMethod>,
    pub terminals: Vec<SubjectTerminal>,
}

pub async fn subject_access(
    repo: &RepositoryContext,
    subject_type: &str,
    subject_id: i64,
) -> Result<SubjectAccess, DeviceSyncError> {
    let state = access_state_for(repo, subject_type, subject_id)
        .await
        .ok()
        .map(|(_, s)| s);
    let pin = pin_for(subject_type, subject_id);
    let all = terminals(repo).await?;
    let mut out_terminals = Vec::new();
    let mut methods: HashMap<(String, i64), SubjectMethod> = HashMap::new();

    for t in &all {
        let enrollment = device_access::get_enrollment(&repo.pool, t.id, subject_type, subject_id).await?;
        let (pending, last_error, failures): (bool, Option<String>, i64) = match &enrollment {
            Some(e) => {
                let pending = device_access::has_inflight_command(&repo.pool, t.id, KIND_UPSERT, subject_type, subject_id)
                    .await?;
                let err: Option<(Option<String>,)> =
                    sqlx::query_as("SELECT last_push_error FROM device_enrollment WHERE id = ?")
                        .bind(e.id)
                        .fetch_optional(&repo.pool)
                        .await?;
                (pending, err.and_then(|(m,)| m), e.push_failures)
            }
            None => (false, None, 0),
        };
        let mut creds = Vec::new();
        if let Some(e) = &enrollment {
            for c in device_access::list_credentials(&repo.pool, e.id).await? {
                let entry = methods
                    .entry((c.method.clone(), c.finger_index))
                    .or_insert_with(|| SubjectMethod {
                        method: c.method.clone(),
                        finger_index: c.finger_index,
                        value: None,
                        on_terminals: 0,
                        pending_terminals: 0,
                    });
                if c.method == "card" && c.value.is_some() {
                    entry.value = c.value.clone();
                }
                if c.state == "enrolled" {
                    entry.on_terminals += 1;
                } else {
                    entry.pending_terminals += 1;
                }
                creds.push(TerminalCredential {
                    method: c.method,
                    finger_index: c.finger_index,
                    state: c.state,
                });
            }
        }
        out_terminals.push(SubjectTerminal {
            terminal_id: t.id,
            name: t.name.clone(),
            connected: crate::service::device::is_connected(t.last_seen_at),
            is_enroll_default: t.is_enroll_default != 0,
            on_terminal: enrollment.as_ref().map(|e| e.last_pushed_at.is_some()).unwrap_or(false),
            pending,
            last_pushed_at: enrollment.as_ref().and_then(|e| e.last_pushed_at).map(|d| d.to_rfc3339()),
            last_error,
            blocked: failures >= device_access::MAX_PUSH_FAILURES,
            credentials: creds,
        });
    }

    let mut methods: Vec<SubjectMethod> = methods.into_values().collect();
    methods.sort_by(|a, b| (method_order(&a.method), a.finger_index).cmp(&(method_order(&b.method), b.finger_index)));

    Ok(SubjectAccess {
        device_pin: pin,
        terminal_count: all.len() as i64,
        expiration: state.as_ref().map(|s| expiration_for(s, Utc::now())),
        enabled: state.as_ref().map(|s| s.enabled).unwrap_or(false),
        reason: state.map(|s| s.reason.as_str().to_string()).unwrap_or_else(|| "unknown".to_string()),
        methods,
        terminals: out_terminals,
    })
}

fn method_order(method: &str) -> i32 {
    match method {
        "face" => 0,
        "finger" => 1,
        "card" => 2,
        "password" => 3,
        _ => 4,
    }
}

/// Retries one person on one terminal after automatic retrying stopped.
pub async fn retry_subject(
    repo: &RepositoryContext,
    terminal_id: i64,
    subject_type: &str,
    subject_id: i64,
) -> Result<(), DeviceSyncError> {
    device_access::clear_push_failures(&repo.pool, terminal_id, subject_type, subject_id).await?;
    let pin = pin_for(subject_type, subject_id);
    queue_upsert(repo, terminal_id, subject_type, subject_id, &pin).await
}

// --- background worker ---------------------------------------------------------------

#[derive(Default)]
struct TerminalRuntime {
    reachable: Option<bool>,
    last_seen_written: i64,
    last_record_total: Option<i64>,
}

static RUNTIME: Lazy<Mutex<HashMap<i64, TerminalRuntime>>> = Lazy::new(|| Mutex::new(HashMap::new()));

/// Starts the loop that sends queued changes and collects scans. Runs for the life
/// of the app; does nothing while the gym is not on DS-F881 terminals.
pub fn start_worker(app: &AppHandle, repo: &RepositoryContext) {
    let app = app.clone();
    let repo = repo.clone();
    tauri::async_runtime::spawn(async move {
        crate::service::device_log::info("DS-F881: sync worker started");
        let mut last_cleanup: Option<std::time::Instant> = None;
        loop {
            if let Err(e) = run_pass(&app, &repo).await {
                log::warn!("DS-F881 pass failed: {}", e);
            }
            // Expired day passes (and anyone deleted by a path that skipped the queue)
            // leave the terminals every quarter of an hour.
            if last_cleanup.map_or(true, |t| t.elapsed() >= CLEANUP_INTERVAL) {
                last_cleanup = Some(std::time::Instant::now());
                if let Err(e) = purge_orphans(&repo).await {
                    log::debug!("DS-F881 clean-up skipped: {}", e);
                }
            }
            tokio::time::sleep(WORKER_INTERVAL).await;
        }
    });
}

async fn run_pass(app: &AppHandle, repo: &RepositoryContext) -> Result<(), DeviceSyncError> {
    if !is_active(repo).await? {
        return Ok(());
    }
    for t in terminals(repo).await? {
        // A capture is in progress there; this pass leaves it alone.
        let Some(_guard) = try_lock(t.id) else { continue };
        let client = match client_for(&t) {
            Ok(c) => c,
            Err(e) => {
                note_reachability(app, repo, &t, Err(e.to_string())).await;
                continue;
            }
        };

        let mut outcome: Result<(), String> = Ok(());
        if t.sync_paused == 0 {
            if let Err(e) = drain_queue(app, repo, &client, &t).await {
                outcome = Err(e);
            }
        }
        if outcome.is_ok() {
            if let Err(e) = collect_scans(app, repo, &client, &t).await {
                outcome = Err(e);
            }
        }
        note_reachability(app, repo, &t, outcome).await;
    }
    Ok(())
}

async fn note_reachability(
    app: &AppHandle,
    repo: &RepositoryContext,
    t: &DeviceTerminalRecord,
    outcome: Result<(), String>,
) {
    let now = Utc::now().timestamp();
    let (was, write_seen) = {
        let mut rt = RUNTIME.lock().unwrap_or_else(|p| p.into_inner());
        let entry = rt.entry(t.id).or_default();
        let was = entry.reachable;
        entry.reachable = Some(outcome.is_ok());
        let write_seen = outcome.is_ok() && now - entry.last_seen_written >= SEEN_WRITE_INTERVAL_SECS;
        if write_seen {
            entry.last_seen_written = now;
        }
        (was, write_seen)
    };
    match outcome {
        Ok(()) => {
            if write_seen || was != Some(true) {
                let _ = terminal_repo::mark_seen(&repo.pool, t.id).await;
            }
            if was == Some(false) {
                crate::service::device_log::info(format!("DS-F881: '{}' is reachable again", t.name));
                let _ = app.emit("device:online", json!({ "terminal_id": t.id }));
            }
        }
        Err(message) => {
            if was != Some(false) {
                crate::service::device_log::warn(format!("DS-F881: '{}' unreachable: {}", t.name, message));
                let _ = terminal_repo::mark_error(&repo.pool, t.id, &message).await;
                let _ = app.emit("device:offline", json!({ "terminal_id": t.id }));
            }
        }
    }
}

/// Sends queued changes to one terminal. Stops at the first sign the terminal is
/// unreachable, leaving the rest queued.
async fn drain_queue(
    app: &AppHandle,
    repo: &RepositoryContext,
    client: &Dsf881Client,
    t: &DeviceTerminalRecord,
) -> Result<(), String> {
    for _ in 0..COMMANDS_PER_PASS {
        let next = device_access::next_queued(&repo.pool, t.id).await.map_err(|e| e.to_string())?;
        let Some(cmd) = next else { return Ok(()) };
        let (Some(subject_type), Some(subject_id)) = (cmd.subject_type.clone(), cmd.subject_id) else {
            let _ = device_access::complete(&repo.pool, cmd.id, -1).await;
            continue;
        };

        let result: Result<(), DeviceSyncError> = match cmd.kind.as_str() {
            KIND_UPSERT => upsert_from_queue(repo, client, t, &subject_type, subject_id).await,
            KIND_DELETE => client
                .people_delete(&[cmd.payload.clone()])
                .await
                .map_err(offline_or),
            _ => {
                let _ = device_access::complete(&repo.pool, cmd.id, -1).await;
                continue;
            }
        };

        match result {
            Ok(()) => {
                let _ = device_access::complete(&repo.pool, cmd.id, 0).await;
                if cmd.kind == KIND_UPSERT {
                    let _ = device_access::clear_push_failures(&repo.pool, t.id, &subject_type, subject_id).await;
                }
                let _ = app.emit(
                    "device:command_result",
                    json!({ "terminal_id": t.id, "kind": cmd.kind, "subject_type": subject_type,
                            "subject_id": subject_id, "ok": true }),
                );
            }
            // Not the person's fault: keep the command for when the terminal is back.
            Err(DeviceSyncError::Offline) => return Err("not reachable".to_string()),
            Err(DeviceSyncError::Database(e)) => return Err(e),
            Err(e) => {
                let message = e.to_string();
                let _ = device_access::complete(&repo.pool, cmd.id, 1).await;
                let failures = device_access::record_push_failure(&repo.pool, t.id, &subject_type, subject_id, &message)
                    .await
                    .unwrap_or(device_access::MAX_PUSH_FAILURES);
                crate::service::device_log::warn(format!(
                    "DS-F881: '{}' refused {} {}: {}",
                    t.name, subject_type, subject_id, message
                ));
                if failures < device_access::MAX_PUSH_FAILURES && cmd.kind == KIND_UPSERT {
                    let pin = pin_for(&subject_type, subject_id);
                    let _ = queue_upsert(repo, t.id, &subject_type, subject_id, &pin).await;
                }
                let _ = app.emit(
                    "device:command_result",
                    json!({ "terminal_id": t.id, "kind": cmd.kind, "subject_type": subject_type,
                            "subject_id": subject_id, "ok": false, "error": message }),
                );
            }
        }
    }
    Ok(())
}

async fn upsert_from_queue(
    repo: &RepositoryContext,
    client: &Dsf881Client,
    t: &DeviceTerminalRecord,
    subject_type: &str,
    subject_id: i64,
) -> Result<(), DeviceSyncError> {
    // A person deleted after the command was queued: nothing to write.
    let (name, state) = match access_state_for(repo, subject_type, subject_id).await {
        Ok(v) => v,
        Err(DeviceSyncError::Validation(_)) => return Ok(()),
        Err(e) => return Err(e),
    };
    let pin = pin_for(subject_type, subject_id);
    let enrollment =
        device_access::ensure_enrollment(&repo.pool, t.id, subject_type, subject_id, &pin).await?;
    push_now(repo, client, t, enrollment.id, &pin, &name, &state).await
}

// --- scans ---------------------------------------------------------------------------

/// One recognition record, as the terminal lists it.
#[derive(Debug, Clone, PartialEq)]
pub struct Scan {
    pub record_id: i64,
    pub user_id: String,
    pub at: i64,
    pub record_type: i64,
}

impl Scan {
    /// The terminal knew the person but kept the door shut.
    pub fn is_refused(&self) -> bool {
        self.record_type == RECORD_TYPE_REFUSED
    }
}

pub fn parse_scan(v: &Value) -> Option<Scan> {
    let user_id = match v.get("UserID")? {
        Value::String(s) => s.trim().to_string(),
        other => other.to_string(),
    };
    Some(Scan {
        record_id: v.get("RecordID")?.as_i64()?,
        user_id,
        at: v.get("RecordDate").and_then(Value::as_i64).unwrap_or(0),
        record_type: v.get("RecordType").and_then(Value::as_i64).unwrap_or(0),
    })
}

/// Reads scans newer than the terminal's cursor and records them.
async fn collect_scans(
    app: &AppHandle,
    repo: &RepositoryContext,
    client: &Dsf881Client,
    t: &DeviceTerminalRecord,
) -> Result<(), String> {
    // A one-row page is enough to learn the total, and doubles as a liveness check.
    let probe = client.identify_records(1, 1).await.map_err(|e| e.to_string())?;
    let total = probe.total;
    let known_total = RUNTIME
        .lock()
        .ok()
        .and_then(|rt| rt.get(&t.id).and_then(|r| r.last_record_total));
    if known_total == Some(total) && t.last_record_id.is_some() {
        return Ok(());
    }

    // Walk back from the newest page until reaching what was already collected.
    let last_page = ((total + RECORD_PAGE_SIZE - 1) / RECORD_PAGE_SIZE).max(1);
    let cursor = t.last_record_id;
    let mut fresh: Vec<Scan> = Vec::new();
    let mut page = last_page;
    let mut pages_read = 0;
    while page >= 1 && pages_read < MAX_RECORD_PAGES && total > 0 {
        let batch = client
            .identify_records(page, RECORD_PAGE_SIZE)
            .await
            .map_err(|e| e.to_string())?;
        pages_read += 1;
        let scans: Vec<Scan> = batch.items.iter().filter_map(parse_scan).collect();
        let reached = match cursor {
            Some(c) => scans.iter().any(|s| s.record_id <= c),
            // First contact: only the newest page matters, to set the cursor. The
            // terminal's earlier history (installer tests) is not attendance.
            None => true,
        };
        fresh.extend(scans);
        if reached {
            break;
        }
        page -= 1;
    }

    let newest = fresh.iter().map(|s| s.record_id).max();
    match cursor {
        None => {
            if let Some(max) = newest {
                terminal_repo::advance_record_cursor(&repo.pool, t.id, max)
                    .await
                    .map_err(|e| e.to_string())?;
                crate::service::device_log::info(format!(
                    "DS-F881: '{}' first contact, collecting scans after record {}",
                    t.name, max
                ));
            }
        }
        Some(c) => {
            let mut fresh: Vec<Scan> = fresh.into_iter().filter(|s| s.record_id > c).collect();
            fresh.sort_by_key(|s| s.record_id);
            fresh.dedup_by_key(|s| s.record_id);
            if pages_read >= MAX_RECORD_PAGES {
                crate::service::device_log::warn(format!(
                    "DS-F881: '{}' had more scans than one pass reads; older ones were skipped",
                    t.name
                ));
            }
            for scan in &fresh {
                record_scan(app, repo, t, scan).await;
                terminal_repo::advance_record_cursor(&repo.pool, t.id, scan.record_id)
                    .await
                    .map_err(|e| e.to_string())?;
            }
        }
    }

    if let Ok(mut rt) = RUNTIME.lock() {
        rt.entry(t.id).or_default().last_record_total = Some(total);
    }
    Ok(())
}

/// Why a person was refused, for the door log and the desk. The app's own reason is
/// only right for a scan happening now; an older one may predate a status change.
async fn refusal_reason(repo: &RepositoryContext, subject: Option<(&'static str, i64)>, is_live: bool) -> String {
    if let (Some((subject_type, id)), true) = (subject, is_live) {
        if let Ok((_, state)) = access_state_for(repo, subject_type, id).await {
            if !state.enabled {
                return state.reason.as_str().replace('_', " ");
            }
        }
    }
    "refused by the terminal".to_string()
}

/// Writes one scan to the door log, as an entry or as a refusal. Returns why when it
/// was refused, in which case it is not a visit.
async fn log_scan(repo: &RepositoryContext, terminal_id: i64, scan: &Scan, is_live: bool) -> Option<String> {
    let subject = subject_for_pin(&scan.user_id);
    let detail = format!("record {} type {} user {}", scan.record_id, scan.record_type, scan.user_id);
    let refused = if scan.is_refused() { Some(refusal_reason(repo, subject, is_live).await) } else { None };
    let _ = device_access::log_door_event(
        &repo.pool,
        device_access::DoorEvent {
            terminal_id,
            action: if refused.is_some() { "denied" } else { "granted" },
            actor_user_id: None,
            subject_type: subject.map(|(st, _)| st),
            subject_id: subject.map(|(_, id)| id),
            reason: match &refused {
                Some(why) => Some(why.as_str()),
                None if subject.is_none() => Some("unknown_pin"),
                None => None,
            },
            result: if refused.is_some() { "failed" } else { "ok" },
            detail: Some(&detail),
        },
    )
    .await;
    refused
}

async fn record_scan(app: &AppHandle, repo: &RepositoryContext, t: &DeviceTerminalRecord, scan: &Scan) {
    let serial = t.serial_number.clone().unwrap_or_else(|| format!("t{}", t.id));
    let log_key = format!("dsf881:{}:{}", serial, scan.record_id);
    if let Ok(true) = crate::repository::attendance::device_log_exists(&repo.pool, &log_key).await {
        return;
    }
    let occurred_at = Utc.timestamp_opt(scan.at, 0).single();
    let is_live = occurred_at
        .map(|at| (Utc::now() - at).num_seconds().abs() <= LIVE_SCAN_WINDOW_SECS)
        .unwrap_or(false);

    let subject = subject_for_pin(&scan.user_id);
    if let Some(why) = log_scan(repo, t.id, scan, is_live).await {
        // Turned away: the desk sees the attempt, but it is not a visit.
        if let (Some((subject_type, id)), true) = (subject, is_live) {
            if subject_type != SUBJECT_DAY_PASS {
                let at = occurred_at.unwrap_or_else(Utc::now);
                crate::service::device_push::announce_refusal(app, repo, subject_type, id, &why, at).await;
            }
        }
        return;
    }

    match subject {
        Some((SUBJECT_STAFF, staff_id)) => {
            crate::service::device_push::record_staff(app, repo, staff_id, is_live).await;
        }
        // A day-pass visitor is not a member: the door event above is the record.
        Some((SUBJECT_DAY_PASS, _)) => {}
        Some((_, member_id)) => {
            crate::service::device_push::record_member(
                app, repo, member_id, t.id, &log_key, occurred_at, is_live,
            )
            .await;
        }
        None => log::debug!("DS-F881: scan by terminal user {} not linked to the app", scan.user_id),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::service::device_policy::AccessReason;
    use chrono::Timelike;

    #[test]
    fn terminal_ids_are_clear_of_installer_users_and_round_trip() {
        assert_eq!(pin_for("member", 12), "100000012");
        assert_eq!(pin_for("staff", 3), "900000003");
        assert_eq!(subject_for_pin("100000012"), Some(("member", 12)));
        assert_eq!(subject_for_pin("900000003"), Some(("staff", 3)));
        // What an installer typically leaves on a terminal.
        assert_eq!(subject_for_pin("5"), None);
        assert_eq!(subject_for_pin("abc"), None);
        assert_eq!(subject_for_pin("100000000"), None);
    }

    fn state(enabled: bool, valid_to: Option<DateTime<Utc>>) -> DeviceUserState {
        DeviceUserState { enabled, valid_to, reason: AccessReason::Active }
    }

    #[test]
    fn active_access_runs_to_the_end_of_the_expiry_day() {
        let now = Utc.with_ymd_and_hms(2026, 11, 13, 9, 0, 0).unwrap();
        let end = Utc.with_ymd_and_hms(2026, 12, 1, 0, 0, 0).unwrap();
        let exp = expiration_for(&state(true, Some(end)), now);
        let local = chrono::Local.timestamp_opt(exp, 0).unwrap();
        assert_eq!((local.year(), local.month(), local.day()), (2026, 12, 1));
        assert_eq!((local.hour(), local.minute(), local.second()), (23, 59, 59));
    }

    #[test]
    fn open_ended_access_uses_the_terminals_own_no_expiry_date() {
        let now = Utc::now();
        assert_eq!(expiration_for(&state(true, None), now), NO_EXPIRY);
    }

    #[test]
    fn a_frozen_member_with_time_left_gets_a_date_long_past() {
        let now = Utc.with_ymd_and_hms(2026, 11, 13, 9, 0, 0).unwrap();
        let end = Utc.with_ymd_and_hms(2027, 1, 1, 0, 0, 0).unwrap();
        assert_eq!(expiration_for(&state(false, Some(end)), now), BLOCKED_EXPIRY);
        assert_eq!(expiration_for(&state(false, None), now), BLOCKED_EXPIRY);
    }

    #[test]
    fn an_expired_member_keeps_their_real_end_date_which_is_already_past() {
        let now = Utc.with_ymd_and_hms(2026, 11, 13, 9, 0, 0).unwrap();
        let end = Utc.with_ymd_and_hms(2026, 11, 1, 0, 0, 0).unwrap();
        let exp = expiration_for(&state(false, Some(end)), now);
        assert!(exp < now.timestamp());
        assert!(exp > BLOCKED_EXPIRY);
    }

    #[test]
    fn an_end_date_today_never_admits_once_blocked() {
        // Expired earlier today: end-of-day would still be ahead, so it is clamped.
        let now = Utc.with_ymd_and_hms(2026, 11, 13, 9, 0, 0).unwrap();
        let end = Utc.with_ymd_and_hms(2026, 11, 13, 8, 0, 0).unwrap();
        assert!(expiration_for(&state(false, Some(end)), now) < now.timestamp());
    }

    #[test]
    fn a_new_record_carries_identity_access_and_credentials() {
        let creds = Credentials {
            face: Some("FACE".into()),
            fingers: vec![(0, "F0".into()), (2, "F2".into())],
            card: Some("123456".into()),
            password: Some("4321".into()),
        };
        let r = build_record(None, "100000012", "Abebe Kebede", 1_800_000_000, &creds);
        assert_eq!(r["UserID"], "100000012");
        assert_eq!(r["Name"], "Abebe Kebede");
        assert_eq!(r["ExpirationDate"], 1_800_000_000i64);
        assert_eq!(r["FaceFeature"], "FACE");
        assert_eq!(r["Fingerprints"], json!([{"Num": 0, "Data": "F0"}, {"Num": 2, "Data": "F2"}]));
        assert_eq!(r["CardNum"], "123456");
        assert_eq!(r["Password"], "4321");
        assert_eq!(r["OpenTimes"], 65535);
        assert_eq!(r["Timegroup"], 1);
    }

    #[test]
    fn an_update_keeps_what_the_app_does_not_manage_and_clears_what_was_removed() {
        let existing = json!({
            "UserID": "100000012", "Name": "Old", "Photo": "/data/p.jpg", "PhotoLen": 1234,
            "PhotoMD5": "AB", "Department": "Gym", "Timegroup": 3, "FaceFeature": "OLD",
            "FaceFeatureMD5": "X", "CardNum": "999", "Password": "1111",
            "Fingerprints": [{"Num": 1, "Data": "OLDF"}]
        });
        let r = build_record(Some(&existing), "100000012", "New", 5, &Credentials::default());
        assert_eq!(r["Photo"], "/data/p.jpg");
        assert_eq!(r["PhotoLen"], 1234);
        assert_eq!(r["Department"], "Gym");
        assert_eq!(r["Timegroup"], 3);
        assert_eq!(r["Name"], "New");
        assert_eq!(r["FaceFeature"], "");
        assert!(r.get("FaceFeatureMD5").is_none());
        assert_eq!(r["CardNum"], "0");
        assert_eq!(r["Password"], "");
        assert_eq!(r["Fingerprints"], json!([]));
    }

    // --- against a real (in-memory) database --------------------------------------

    /// A gym on two DS-F881 terminals, switched on, with one staff member.
    async fn two_terminal_gym() -> (RepositoryContext, i64, i64, i64) {
        let pool = crate::db::test_pool().await;
        let repo = RepositoryContext { pool: pool.clone() };
        let primary = terminal_repo::get_or_init_primary(&pool).await.unwrap();
        sqlx::query("UPDATE device_terminal SET kind = ?, enabled = 1, ip_address = '192.168.1.152' WHERE id = ?")
            .bind(KIND_DSF881)
            .bind(primary.id)
            .execute(&pool)
            .await
            .unwrap();
        let second = terminal_repo::insert_secondary(&pool, "Back", KIND_DSF881, "192.168.1.151", 80, Some("1234"))
            .await
            .unwrap();
        let staff = crate::repository::staff::insert_staff(&pool, "Front Desk", None, None, None, None)
            .await
            .unwrap();
        (repo, primary.id, second.id, staff.id)
    }

    async fn queued(repo: &RepositoryContext, terminal_id: i64) -> Vec<(String, String)> {
        sqlx::query_as("SELECT kind, payload FROM device_command WHERE terminal_id = ? AND state = 'queued' ORDER BY id")
            .bind(terminal_id)
            .fetch_all(&repo.pool)
            .await
            .unwrap()
    }

    /// A pending member's scan is kept as a refusal with its reason; a normal one stays
    /// an entry.
    #[test]
    fn a_refused_scan_is_logged_as_denied_and_is_not_a_visit() {
        tauri::async_runtime::block_on(async {
            let (repo, front, _, _) = two_terminal_gym().await;
            sqlx::query(
                "INSERT INTO member (id, full_name, phone_number, subscription_start_date, subscription_end_date, \
                                     subscription_status, status) \
                 VALUES (7, 'Abebe', '0911', datetime('now'), datetime('now', '+30 days'), 'active', 'pending'), \
                        (8, 'Sara', '0922', datetime('now'), datetime('now', '+30 days'), 'active', 'active')",
            )
            .execute(&repo.pool)
            .await
            .unwrap();
            let scan = |record_id, member, record_type| Scan {
                record_id,
                user_id: pin_for("member", member),
                at: Utc::now().timestamp(),
                record_type,
            };
            assert_eq!(log_scan(&repo, front, &scan(1, 7, 16), true).await.as_deref(), Some("pending"));
            assert_eq!(
                log_scan(&repo, front, &scan(2, 7, 16), false).await.as_deref(),
                Some("refused by the terminal"),
                "an old scan does not claim today's status"
            );
            assert_eq!(log_scan(&repo, front, &scan(3, 8, 2), true).await, None, "face");
            assert_eq!(log_scan(&repo, front, &scan(4, 8, 3), true).await, None, "fingerprint");

            let log: Vec<(i64, String, Option<String>, String)> =
                sqlx::query_as("SELECT subject_id, action, reason, result FROM door_event_log ORDER BY id")
                    .fetch_all(&repo.pool)
                    .await
                    .unwrap();
            let row = |id, action: &str, reason: Option<&str>, result: &str| {
                (id, action.to_string(), reason.map(String::from), result.to_string())
            };
            assert_eq!(
                log,
                vec![
                    row(7, "denied", Some("pending"), "failed"),
                    row(7, "denied", Some("refused by the terminal"), "failed"),
                    row(8, "granted", None, "ok"),
                    row(8, "granted", None, "ok"),
                ]
            );
        });
    }

    #[test]
    fn day_passes_have_their_own_id_range() {
        assert_eq!(pin_for(SUBJECT_DAY_PASS, 42), "500000042");
        assert_eq!(subject_for_pin("500000042"), Some((SUBJECT_DAY_PASS, 42)));
        assert_eq!(subject_for_pin("100000042"), Some(("member", 42)), "members are unchanged");
        assert_eq!(subject_for_pin("900000003"), Some((SUBJECT_STAFF, 3)), "staff are unchanged");
    }

    #[test]
    fn expiry_is_the_end_of_the_day_in_addis_and_a_day_pass_ends_on_the_minute() {
        use crate::service::device_policy::{day_pass_state, DeviceUserState};
        let now = Utc.with_ymd_and_hms(2026, 11, 24, 9, 0, 0).unwrap();
        // Saved as midnight UTC on the 24th: open until 23:59:59 on the 24th at the gym
        // (20:59:59 UTC), whatever zone this computer is in.
        let member = DeviceUserState {
            enabled: true,
            valid_to: Some(Utc.with_ymd_and_hms(2026, 11, 24, 0, 0, 0).unwrap()),
            reason: AccessReason::Active,
        };
        assert_eq!(expiration_for(&member, now), Utc.with_ymd_and_hms(2026, 11, 24, 20, 59, 59).unwrap().timestamp());

        let until = now + chrono::Duration::hours(8);
        assert_eq!(expiration_for(&day_pass_state(until, now), now), until.timestamp());
        let later = until + chrono::Duration::minutes(1);
        assert!(expiration_for(&day_pass_state(until, later), later) < later.timestamp(), "run out means refused");
    }

    #[test]
    fn a_walk_in_day_pass_gets_its_own_pin_until_it_runs_out() {
        use crate::service::service_usage::{create_usage_service, record_visit, CreateUsageServiceInput, RecordVisitInput, VisitItemInput};
        tauri::async_runtime::block_on(async {
            let (repo, a, b, _) = two_terminal_gym().await;
            let kind = |name: &str, category: &str| CreateUsageServiceInput {
                name: name.into(),
                category: category.into(),
                description: None,
                price: 0.0,
                color: None,
                door_access_hours: None,
            };
            let pass = create_usage_service(&repo, kind("Day pass", "daily_pass")).await.unwrap();
            let spa = create_usage_service(&repo, kind("Sauna", "sauna_steam")).await.unwrap();
            let visit = |service_id: i64, name: &str| RecordVisitInput {
                items: vec![VisitItemInput { usage_service_id: service_id, quantity: None }],
                customer_type: "walk_in".into(),
                member_id: None,
                customer_name: Some(name.into()),
                customer_phone: None,
                payment_method_id: None,
                usage_date: None,
                notes: None,
                trainer_staff_id: None,
                trainer_name: None,
                discount_code: None,
            };

            let u = record_visit(&repo, visit(pass.id, "Abebe Kebede")).await.unwrap().remove(0);
            let access = issue_day_pass(&repo, u.id).await.unwrap().expect("a day pass opens the door");
            let pin = access.pin.clone().expect("a walk-in gets a PIN");
            assert!(pin.len() == 6 && pin.chars().all(|c| c.is_ascii_digit()), "{}", pin);
            let again = day_pass_access(&repo, u.id).await.unwrap().expect("shown again");
            assert_eq!(again.pin.as_deref(), Some(pin.as_str()), "shown again with the PIN it was sold with");
            let minutes = (access.until - Utc::now()).num_minutes();
            assert!((470..=481).contains(&minutes), "8 hours by default, got {} minutes", minutes);

            let terminal_id = pin_for(SUBJECT_DAY_PASS, u.id);
            for t in [a, b] {
                let e = device_access::get_enrollment(&repo.pool, t, SUBJECT_DAY_PASS, u.id).await.unwrap();
                assert_eq!(e.map(|e| e.device_pin), Some(terminal_id.clone()), "on every terminal");
            }
            let (name, state) = access_state_for(&repo, SUBJECT_DAY_PASS, u.id).await.unwrap();
            assert!(state.enabled);
            assert!(name.starts_with("Day pass Abebe"), "{}", name);

            assert!(issue_day_pass(&repo, record_visit(&repo, visit(spa.id, "Sara")).await.unwrap()[0].id)
                .await
                .unwrap()
                .is_none(), "a sauna drop-in opens no door");
            let u2 = record_visit(&repo, visit(pass.id, "Sara")).await.unwrap().remove(0);
            let pin2 = issue_day_pass(&repo, u2.id).await.unwrap().unwrap().pin.unwrap();
            assert_ne!(pin, pin2, "no two passes share a PIN");

            assert_eq!(purge_orphans(&repo).await.unwrap(), 0, "running passes stay");
            sqlx::query("UPDATE service_usage SET created_at = datetime('now', '-9 hours') WHERE id = ?")
                .bind(u.id)
                .execute(&repo.pool)
                .await
                .unwrap();
            assert!(!access_state_for(&repo, SUBJECT_DAY_PASS, u.id).await.unwrap().1.enabled, "run out");
            assert_eq!(purge_orphans(&repo).await.unwrap(), 2, "taken off both terminals");
            assert!(queued(&repo, a).await.contains(&(KIND_DELETE.to_string(), terminal_id.clone())));

            // The length and the PIN size are settings.
            crate::repository::settings::update_day_pass_access_hours(&repo.pool, 3).await.unwrap();
            crate::repository::settings::update_day_pass_pin_length(&repo.pool, 4).await.unwrap();
            let u3 = record_visit(&repo, visit(pass.id, "Hana")).await.unwrap().remove(0);
            let access3 = issue_day_pass(&repo, u3.id).await.unwrap().unwrap();
            assert!((170..=181).contains(&(access3.until - Utc::now()).num_minutes()));
            let pin3 = access3.pin.unwrap();
            assert!(pin3.len() == 4 && !pin3.starts_with('0'), "{}", pin3);
        });
    }

    #[test]
    fn each_drop_in_service_sets_how_long_it_opens_the_door() {
        use crate::service::service_usage::{create_usage_service, record_visit, CreateUsageServiceInput, RecordVisitInput, VisitItemInput};
        tauri::async_runtime::block_on(async {
            let (repo, a, b, _) = two_terminal_gym().await;
            let kind = |name: &str, category: &str, hours: Option<i64>| CreateUsageServiceInput {
                name: name.into(),
                category: category.into(),
                description: None,
                price: 0.0,
                color: None,
                door_access_hours: hours,
            };
            let visit = |service_id: i64, member_id: Option<i64>| RecordVisitInput {
                items: vec![VisitItemInput { usage_service_id: service_id, quantity: None }],
                customer_type: if member_id.is_some() { "member" } else { "walk_in" }.into(),
                member_id,
                customer_name: Some("Visitor".into()),
                customer_phone: None,
                payment_method_id: None,
                usage_date: None,
                notes: None,
                trainer_staff_id: None,
                trainer_name: None,
                discount_code: None,
            };
            let minutes_left = |until: DateTime<Utc>| (until - Utc::now()).num_minutes();

            // A sauna set to 24 hours opens the door for a walk-in, PIN as backup.
            let sauna = create_usage_service(&repo, kind("Sauna", "sauna_steam", Some(24))).await.unwrap();
            assert_eq!(sauna.door_access_hours, Some(24));
            let u = record_visit(&repo, visit(sauna.id, None)).await.unwrap().remove(0);
            let access = issue_day_pass(&repo, u.id).await.unwrap().expect("its own hours open the door");
            assert!((1430..=1441).contains(&minutes_left(access.until)), "24 hours");
            assert!(access.pin.is_some(), "a PIN stays as the backup");
            assert!(access_state_for(&repo, SUBJECT_DAY_PASS, u.id).await.unwrap().1.enabled);

            // A Daily pass without its own hours keeps the Settings default (8 hours).
            let pass = create_usage_service(&repo, kind("Day pass", "daily_pass", None)).await.unwrap();
            let p = record_visit(&repo, visit(pass.id, None)).await.unwrap().remove(0);
            assert!((470..=481).contains(&minutes_left(issue_day_pass(&repo, p.id).await.unwrap().unwrap().until)));

            // 0 switches the door off, even for a Daily pass; no hours on anything else opens nothing.
            let closed = create_usage_service(&repo, kind("Desk pass", "daily_pass", Some(0))).await.unwrap();
            let c = record_visit(&repo, visit(closed.id, None)).await.unwrap().remove(0);
            assert!(issue_day_pass(&repo, c.id).await.unwrap().is_none());
            let towel = create_usage_service(&repo, kind("Towel", "other", None)).await.unwrap();
            let t = record_visit(&repo, visit(towel.id, None)).await.unwrap().remove(0);
            assert!(issue_day_pass(&repo, t.id).await.unwrap().is_none());

            // The 24-hour pass outlives the 8-hour one: after 9 hours only the sauna is on the terminals.
            sqlx::query("UPDATE service_usage SET created_at = datetime('now', '-9 hours') WHERE id IN (?, ?)")
                .bind(u.id)
                .bind(p.id)
                .execute(&repo.pool)
                .await
                .unwrap();
            assert!(access_state_for(&repo, SUBJECT_DAY_PASS, u.id).await.unwrap().1.enabled, "sauna still runs");
            assert!(!access_state_for(&repo, SUBJECT_DAY_PASS, p.id).await.unwrap().1.enabled, "day pass ran out");
            assert_eq!(purge_orphans(&repo).await.unwrap(), 2, "only the day pass leaves both terminals");
            for t in [a, b] {
                assert!(device_access::get_enrollment(&repo.pool, t, SUBJECT_DAY_PASS, u.id).await.unwrap().is_some());
                assert!(device_access::get_enrollment(&repo.pool, t, SUBJECT_DAY_PASS, p.id).await.unwrap().is_none());
            }
        });
    }

    #[test]
    fn a_change_is_queued_to_every_terminal_under_one_id() {
        tauri::async_runtime::block_on(async {
            let (repo, a, b, staff) = two_terminal_gym().await;
            assert!(queue_subject_sync(&repo, "staff", staff).await.unwrap());

            let pin = pin_for("staff", staff);
            for t in [a, b] {
                let e = device_access::get_enrollment(&repo.pool, t, "staff", staff).await.unwrap().unwrap();
                assert_eq!(e.device_pin, pin);
                assert_eq!(queued(&repo, t).await, vec![(KIND_UPSERT.to_string(), pin.clone())]);
            }

            // A second save replaces the waiting one rather than piling up.
            queue_subject_sync(&repo, "staff", staff).await.unwrap();
            assert_eq!(queued(&repo, a).await.len(), 1);
        });
    }

    #[test]
    fn the_shared_sync_entry_point_routes_to_the_terminals() {
        tauri::async_runtime::block_on(async {
            let (repo, a, _, staff) = two_terminal_gym().await;
            // The call every save, renewal and freeze already makes.
            crate::service::device_sync::queue_subject_sync(&repo, "staff", staff).await.unwrap();
            let e = device_access::get_enrollment(&repo.pool, a, "staff", staff).await.unwrap().unwrap();
            assert_eq!(e.device_pin, pin_for("staff", staff), "DS-F881 numbering, not the SenseFace's");
        });
    }

    #[test]
    fn nothing_is_queued_while_the_terminals_are_switched_off() {
        tauri::async_runtime::block_on(async {
            let (repo, a, _, staff) = two_terminal_gym().await;
            sqlx::query("UPDATE device_terminal SET enabled = 0 WHERE is_primary = 1")
                .execute(&repo.pool)
                .await
                .unwrap();
            assert!(!queue_subject_sync(&repo, "staff", staff).await.unwrap());
            assert!(queued(&repo, a).await.is_empty());
        });
    }

    #[test]
    fn a_card_goes_to_every_terminal_and_removal_takes_it_off_all() {
        tauri::async_runtime::block_on(async {
            let (repo, a, b, staff) = two_terminal_gym().await;
            set_value_credential(&repo, "staff", staff, "card", "123456").await.unwrap();
            for t in [a, b] {
                let e = device_access::get_enrollment(&repo.pool, t, "staff", staff).await.unwrap().unwrap();
                let creds = credentials_for_enrollment(&repo, e.id).await.unwrap();
                assert_eq!(creds.card.as_deref(), Some("123456"));
            }
            assert!(set_value_credential(&repo, "staff", staff, "password", "12a4").await.is_err());

            remove_credential(&repo, "staff", staff, "card", 0).await.unwrap();
            for t in [a, b] {
                let e = device_access::get_enrollment(&repo.pool, t, "staff", staff).await.unwrap().unwrap();
                assert_eq!(credentials_for_enrollment(&repo, e.id).await.unwrap().card, None);
            }
        });
    }

    #[test]
    fn deleting_a_person_queues_a_named_delete_on_every_terminal() {
        tauri::async_runtime::block_on(async {
            let (repo, a, b, staff) = two_terminal_gym().await;
            queue_subject_sync(&repo, "staff", staff).await.unwrap();
            assert!(queue_subject_removal(&repo, "staff", staff).await.unwrap());
            let pin = pin_for("staff", staff);
            for t in [a, b] {
                assert_eq!(queued(&repo, t).await, vec![(KIND_DELETE.to_string(), pin.clone())]);
                assert!(device_access::get_enrollment(&repo.pool, t, "staff", staff).await.unwrap().is_none());
            }
        });
    }

    #[test]
    fn strays_are_told_apart_from_linked_users_and_removals_are_listed_until_done() {
        use crate::service::dsf881_audit::{is_stray, pending_removals, remove_stray};
        tauri::async_runtime::block_on(async {
            let (repo, a, _, staff) = two_terminal_gym().await;
            queue_subject_sync(&repo, "staff", staff).await.unwrap();
            let pin = pin_for("staff", staff);

            assert!(!is_stray(&repo, a, &pin).await, "someone linked in the app is never a stray");
            assert!(
                remove_stray(&repo, a, &pin).await.is_err(),
                "a linked user is refused before the terminal is even contacted"
            );
            assert!(is_stray(&repo, a, "12345").await, "a user the app never created");
            assert!(is_stray(&repo, a, &pin_for("member", 4242)).await, "an app ID nobody is linked to");

            assert!(pending_removals(&repo).await.unwrap().is_empty());
            queue_subject_removal(&repo, "staff", staff).await.unwrap();
            assert!(is_stray(&repo, a, &pin).await, "once removed in the app, what is left on the terminal is a stray");
            let pending = pending_removals(&repo).await.unwrap();
            assert_eq!(pending.len(), 2, "one removal per terminal");
            assert!(pending.iter().all(|p| p.device_pin == pin && p.state == "queued"));

            sqlx::query("UPDATE device_command SET state = 'done'").execute(&repo.pool).await.unwrap();
            assert!(pending_removals(&repo).await.unwrap().is_empty(), "done removals drop off the list");
        });
    }

    #[test]
    fn links_to_people_who_are_gone_are_purged_and_deleted_on_the_terminals() {
        tauri::async_runtime::block_on(async {
            let (repo, a, _, staff) = two_terminal_gym().await;
            queue_subject_sync(&repo, "staff", staff).await.unwrap();
            device_access::ensure_enrollment(&repo.pool, a, "member", 4242, &pin_for("member", 4242))
                .await
                .unwrap();
            assert_eq!(purge_orphans(&repo).await.unwrap(), 1);
            assert!(device_access::get_enrollment(&repo.pool, a, "staff", staff).await.unwrap().is_some());
            assert!(queued(&repo, a).await.contains(&(KIND_DELETE.to_string(), pin_for("member", 4242))));
        });
    }

    #[test]
    fn a_new_terminal_is_loaded_with_everyone_and_their_credentials() {
        tauri::async_runtime::block_on(async {
            let (repo, a, _, staff) = two_terminal_gym().await;
            set_value_credential(&repo, "staff", staff, "card", "777").await.unwrap();
            let third = terminal_repo::insert_secondary(&repo.pool, "Pool", KIND_DSF881, "192.168.1.153", 80, None)
                .await
                .unwrap();
            assert_eq!(load_terminal(&repo, third.id).await.unwrap(), 1);
            let e = device_access::get_enrollment(&repo.pool, third.id, "staff", staff).await.unwrap().unwrap();
            assert_eq!(credentials_for_enrollment(&repo, e.id).await.unwrap().card.as_deref(), Some("777"));
            assert_eq!(queued(&repo, third.id).await.len(), 1);
            let _ = a;
        });
    }

    #[test]
    fn the_status_shows_each_terminal_and_where_each_method_is() {
        tauri::async_runtime::block_on(async {
            let (repo, a, _, staff) = two_terminal_gym().await;
            set_value_credential(&repo, "staff", staff, "card", "555").await.unwrap();
            let status = subject_access(&repo, "staff", staff).await.unwrap();
            assert_eq!(status.terminal_count, 2);
            assert_eq!(status.terminals.len(), 2);
            assert!(status.terminals.iter().all(|t| t.pending && !t.on_terminal));
            let card = status.methods.iter().find(|m| m.method == "card").unwrap();
            assert_eq!(card.value.as_deref(), Some("555"));
            assert_eq!((card.on_terminals, card.pending_terminals), (0, 2));
            // Until one is chosen, the first terminal is the enrolment default.
            assert_eq!(default_terminal(&repo).await.unwrap().unwrap().id, a);
        });
    }

    #[test]
    fn a_capture_is_read_back_from_the_users_detail() {
        let detail = json!({
            "FaceFeature": "FACE",
            "Fingerprints": [{"Num": 0, "Data": "F0"}, {"Num": 2, "Data": "F2"}]
        });
        assert_eq!(template_from_detail(&detail, EnrollKind::Face, 0).as_deref(), Some("FACE"));
        assert_eq!(template_from_detail(&detail, EnrollKind::Fingerprint, 2).as_deref(), Some("F2"));
        assert_eq!(template_from_detail(&detail, EnrollKind::Fingerprint, 1), None);
        assert_eq!(template_from_detail(&json!({"FaceFeature": ""}), EnrollKind::Face, 0), None);
    }

    #[test]
    fn scans_are_read_from_the_terminals_list_rows() {
        let row = json!({"RecordID": 45, "RecordType": 3, "RecordDate": 1794412662,
                         "UserID": "100000012", "IsEntry": 1});
        assert_eq!(
            parse_scan(&row),
            Some(Scan { record_id: 45, user_id: "100000012".into(), at: 1794412662, record_type: 3 })
        );
        assert_eq!(parse_scan(&json!({"UserID": "1"})), None);
    }
}
