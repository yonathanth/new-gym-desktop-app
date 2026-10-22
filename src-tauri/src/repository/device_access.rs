use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use sqlx::{FromRow, SqlitePool};

// --- Enrollments: the PIN <-> subject mapping ---

#[derive(Debug, Clone, Serialize, Deserialize, FromRow)]
pub struct DeviceEnrollmentRecord {
    pub id: i64,
    pub terminal_id: i64,
    pub subject_type: String,
    pub subject_id: i64,
    pub device_pin: String,
    pub biometric_kind: Option<String>,
    pub enroll_state: String,
    pub pushed_enabled: Option<i64>,
    pub pushed_valid_to: Option<DateTime<Utc>>,
    pub last_pushed_at: Option<DateTime<Utc>>,
    pub enrolled_at: Option<DateTime<Utc>>,
    /// Consecutive rejections. At MAX_PUSH_FAILURES automatic retrying stops.
    pub push_failures: i64,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

const ENROLLMENT_SELECT: &str = "SELECT id, terminal_id, subject_type, subject_id, device_pin, \
     biometric_kind, enroll_state, pushed_enabled, pushed_valid_to, last_pushed_at, enrolled_at, push_failures, \
     created_at, updated_at FROM device_enrollment";

pub async fn get_enrollment(
    pool: &SqlitePool,
    terminal_id: i64,
    subject_type: &str,
    subject_id: i64,
) -> Result<Option<DeviceEnrollmentRecord>, sqlx::Error> {
    sqlx::query_as::<_, DeviceEnrollmentRecord>(&format!(
        "{} WHERE terminal_id = ? AND subject_type = ? AND subject_id = ?",
        ENROLLMENT_SELECT
    ))
    .bind(terminal_id)
    .bind(subject_type)
    .bind(subject_id)
    .fetch_optional(pool)
    .await
}

/// Resolves a PIN reported by the terminal back to an app subject.
pub async fn find_by_pin(
    pool: &SqlitePool,
    terminal_id: i64,
    pin: &str,
) -> Result<Option<DeviceEnrollmentRecord>, sqlx::Error> {
    sqlx::query_as::<_, DeviceEnrollmentRecord>(&format!(
        "{} WHERE terminal_id = ? AND device_pin = ?",
        ENROLLMENT_SELECT
    ))
    .bind(terminal_id)
    .bind(pin)
    .fetch_optional(pool)
    .await
}

/// Claims a PIN for a subject, or returns the existing claim.
pub async fn ensure_enrollment(
    pool: &SqlitePool,
    terminal_id: i64,
    subject_type: &str,
    subject_id: i64,
    device_pin: &str,
) -> Result<DeviceEnrollmentRecord, sqlx::Error> {
    if let Some(existing) = get_enrollment(pool, terminal_id, subject_type, subject_id).await? {
        return Ok(existing);
    }

    sqlx::query(
        "INSERT INTO device_enrollment (terminal_id, subject_type, subject_id, device_pin) \
         VALUES (?, ?, ?, ?)",
    )
    .bind(terminal_id)
    .bind(subject_type)
    .bind(subject_id)
    .bind(device_pin)
    .execute(pool)
    .await?;

    get_enrollment(pool, terminal_id, subject_type, subject_id)
        .await?
        .ok_or(sqlx::Error::RowNotFound)
}

/// Drops an enrolment and, by cascade, every credential attached to it.
pub async fn delete_enrollment(pool: &SqlitePool, enrollment_id: i64) -> Result<(), sqlx::Error> {
    sqlx::query("DELETE FROM device_enrollment WHERE id = ?")
        .bind(enrollment_id)
        .execute(pool)
        .await?;
    Ok(())
}

/// Marks that the terminal actually captured a biometric for this PIN.
pub async fn mark_enrolled(
    pool: &SqlitePool,
    terminal_id: i64,
    pin: &str,
    biometric_kind: &str,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "UPDATE device_enrollment SET enroll_state = 'enrolled', biometric_kind = ?, \
         enrolled_at = CURRENT_TIMESTAMP, updated_at = CURRENT_TIMESTAMP \
         WHERE terminal_id = ? AND device_pin = ?",
    )
    .bind(biometric_kind)
    .bind(terminal_id)
    .bind(pin)
    .execute(pool)
    .await?;
    Ok(())
}

/// Records the access state we last successfully pushed, so reconciliation can
/// detect drift between what the terminal believes and what the subscription says.
pub async fn record_push(
    pool: &SqlitePool,
    enrollment_id: i64,
    enabled: bool,
    valid_to: Option<DateTime<Utc>>,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "UPDATE device_enrollment SET pushed_enabled = ?, pushed_valid_to = ?, \
         last_pushed_at = CURRENT_TIMESTAMP, updated_at = CURRENT_TIMESTAMP WHERE id = ?",
    )
    .bind(if enabled { 1i64 } else { 0i64 })
    .bind(valid_to)
    .bind(enrollment_id)
    .execute(pool)
    .await?;
    Ok(())
}

pub async fn list_enrollments(
    pool: &SqlitePool,
    terminal_id: i64,
) -> Result<Vec<DeviceEnrollmentRecord>, sqlx::Error> {
    sqlx::query_as::<_, DeviceEnrollmentRecord>(&format!(
        "{} WHERE terminal_id = ? ORDER BY id ASC",
        ENROLLMENT_SELECT
    ))
    .bind(terminal_id)
    .fetch_all(pool)
    .await
}

// --- Command queue ---

pub const CLASS_DURABLE: &str = "durable";
pub const CLASS_EPHEMERAL: &str = "ephemeral";

#[derive(Debug, Clone, Serialize, Deserialize, FromRow)]
pub struct DeviceCommandRecord {
    pub id: i64,
    pub terminal_id: i64,
    pub class: String,
    pub kind: String,
    pub payload: String,
    pub subject_type: Option<String>,
    pub subject_id: Option<i64>,
    pub state: String,
    pub attempts: i64,
    pub expires_at: Option<DateTime<Utc>>,
}

const COMMAND_SELECT: &str = "SELECT id, terminal_id, class, kind, payload, subject_type, \
     subject_id, state, attempts, expires_at FROM device_command";

pub struct NewCommand<'a> {
    pub terminal_id: i64,
    pub class: &'a str,
    pub kind: &'a str,
    pub payload: &'a str,
    pub subject_type: Option<&'a str>,
    pub subject_id: Option<i64>,
    pub expires_at: Option<DateTime<Utc>>,
}

pub async fn enqueue(pool: &SqlitePool, cmd: NewCommand<'_>) -> Result<i64, sqlx::Error> {
    sqlx::query(
        "INSERT INTO device_command (terminal_id, class, kind, payload, subject_type, subject_id, expires_at) \
         VALUES (?, ?, ?, ?, ?, ?, ?)",
    )
    .bind(cmd.terminal_id)
    .bind(cmd.class)
    .bind(cmd.kind)
    .bind(cmd.payload)
    .bind(cmd.subject_type)
    .bind(cmd.subject_id)
    .bind(cmd.expires_at)
    .execute(pool)
    .await?;

    let (id,): (i64,) = sqlx::query_as("SELECT last_insert_rowid()")
        .fetch_one(pool)
        .await?;
    Ok(id)
}

/// Supersedes any still-queued roster command for the same subject.
///
/// Rapid edits (renew, then freeze, then renew again) would otherwise deliver a
/// stale state after the fresh one. Only the newest instruction should survive.
pub async fn supersede_pending_for_subject(
    pool: &SqlitePool,
    terminal_id: i64,
    subject_type: &str,
    subject_id: i64,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "UPDATE device_command SET state = 'expired', updated_at = CURRENT_TIMESTAMP \
         WHERE terminal_id = ? AND subject_type = ? AND subject_id = ? \
         AND state = 'queued' AND kind IN ('user_upsert', 'user_delete')",
    )
    .bind(terminal_id)
    .bind(subject_type)
    .bind(subject_id)
    .execute(pool)
    .await?;
    Ok(())
}

/// Drops ephemeral commands that outlived their window.
///
/// This is what stops a door unlock queued while the terminal was offline from
/// firing later onto an empty lobby.
pub async fn expire_stale(pool: &SqlitePool) -> Result<u64, sqlx::Error> {
    let res = sqlx::query(
        "UPDATE device_command SET state = 'expired', last_error = 'expired before delivery', \
         updated_at = CURRENT_TIMESTAMP \
         WHERE state = 'queued' AND expires_at IS NOT NULL AND expires_at <= CURRENT_TIMESTAMP",
    )
    .execute(pool)
    .await?;
    Ok(res.rows_affected())
}

/// How long an unanswered enrolment holds the queue before it is treated as
/// abandoned. Long enough for someone to walk to the terminal and present a face,
/// short enough that a walk-away does not wedge the queue for good.
const ENROLL_INFLIGHT_GRACE_SECS: i64 = 90;

/// The next command to hand the terminal, or nothing if it should wait.
///
/// Enrolment is the one command that occupies the device: it takes over the screen
/// until the member presents themselves. Handing out the next one on the following
/// poll — two seconds later — would interrupt them mid-capture, which is exactly what
/// happens to a member registering a face and two fingers. So while an enrolment is
/// outstanding, further enrolments wait; everything else still flows.
pub async fn next_queued(
    pool: &SqlitePool,
    terminal_id: i64,
) -> Result<Option<DeviceCommandRecord>, sqlx::Error> {
    expire_stale(pool).await?;

    let (enroll_inflight,): (i64,) = sqlx::query_as(
        "SELECT EXISTS(SELECT 1 FROM device_command WHERE terminal_id = ? \
         AND kind = 'enroll_bio' AND state = 'sent' \
         AND sent_at IS NOT NULL \
         AND sent_at > datetime('now', ?))",
    )
    .bind(terminal_id)
    .bind(format!("-{} seconds", ENROLL_INFLIGHT_GRACE_SECS))
    .fetch_one(pool)
    .await?;

    let sql = if enroll_inflight == 1 {
        format!(
            "{} WHERE terminal_id = ? AND state = 'queued' AND kind <> 'enroll_bio' \
             ORDER BY id ASC LIMIT 1",
            COMMAND_SELECT
        )
    } else {
        format!(
            "{} WHERE terminal_id = ? AND state = 'queued' ORDER BY id ASC LIMIT 1",
            COMMAND_SELECT
        )
    };

    sqlx::query_as::<_, DeviceCommandRecord>(&sql)
        .bind(terminal_id)
        .fetch_optional(pool)
        .await
}

pub async fn mark_sent(pool: &SqlitePool, id: i64) -> Result<(), sqlx::Error> {
    sqlx::query(
        "UPDATE device_command SET state = 'sent', attempts = attempts + 1, \
         sent_at = CURRENT_TIMESTAMP, updated_at = CURRENT_TIMESTAMP WHERE id = ?",
    )
    .bind(id)
    .execute(pool)
    .await?;
    Ok(())
}

pub async fn complete(
    pool: &SqlitePool,
    id: i64,
    return_code: i64,
) -> Result<Option<DeviceCommandRecord>, sqlx::Error> {
    let state = if return_code == 0 { "done" } else { "failed" };
    sqlx::query(
        "UPDATE device_command SET state = ?, return_code = ?, completed_at = CURRENT_TIMESTAMP, \
         updated_at = CURRENT_TIMESTAMP WHERE id = ?",
    )
    .bind(state)
    .bind(return_code)
    .bind(id)
    .execute(pool)
    .await?;

    sqlx::query_as::<_, DeviceCommandRecord>(&format!("{} WHERE id = ?", COMMAND_SELECT))
        .bind(id)
        .fetch_optional(pool)
        .await
}

/// True when a command of this kind is already waiting or in flight for a subject.
///
/// Without this an enrolment is re-queued on every reconciliation, and because the
/// credential stays `pending` until the member actually presents themselves, the
/// terminal is driven straight back into enrolment mode the moment they step away.
pub async fn has_inflight_command(
    pool: &SqlitePool,
    terminal_id: i64,
    kind: &str,
    subject_type: &str,
    subject_id: i64,
) -> Result<bool, sqlx::Error> {
    let (exists,): (i64,) = sqlx::query_as(
        "SELECT EXISTS(SELECT 1 FROM device_command WHERE terminal_id = ? AND kind = ? \
         AND subject_type = ? AND subject_id = ? AND state IN ('queued', 'sent'))",
    )
    .bind(terminal_id)
    .bind(kind)
    .bind(subject_type)
    .bind(subject_id)
    .fetch_one(pool)
    .await?;
    Ok(exists == 1)
}

/// How many consecutive rejections before automatic retrying gives up on a subject.
///
/// Deliberately small. A record the device refuses once will almost certainly be
/// refused again, and quietly retrying it forever is worse than stopping and saying
/// so — the operator can see it, fix it, and resume.
pub const MAX_PUSH_FAILURES: i64 = 3;

/// Records that the terminal rejected this subject's record.
pub async fn record_push_failure(
    pool: &SqlitePool,
    terminal_id: i64,
    subject_type: &str,
    subject_id: i64,
    error: &str,
) -> Result<i64, sqlx::Error> {
    sqlx::query(
        "UPDATE device_enrollment SET push_failures = push_failures + 1, \
         last_push_error = ?, updated_at = CURRENT_TIMESTAMP \
         WHERE terminal_id = ? AND subject_type = ? AND subject_id = ?",
    )
    .bind(error)
    .bind(terminal_id)
    .bind(subject_type)
    .bind(subject_id)
    .execute(pool)
    .await?;

    let (failures,): (i64,) = sqlx::query_as(
        "SELECT push_failures FROM device_enrollment \
         WHERE terminal_id = ? AND subject_type = ? AND subject_id = ?",
    )
    .bind(terminal_id)
    .bind(subject_type)
    .bind(subject_id)
    .fetch_one(pool)
    .await
    .unwrap_or((0,));
    Ok(failures)
}

/// Clears the breaker, letting automatic retrying resume for this subject.
pub async fn clear_push_failures(
    pool: &SqlitePool,
    terminal_id: i64,
    subject_type: &str,
    subject_id: i64,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "UPDATE device_enrollment SET push_failures = 0, last_push_error = NULL, \
         updated_at = CURRENT_TIMESTAMP \
         WHERE terminal_id = ? AND subject_type = ? AND subject_id = ?",
    )
    .bind(terminal_id)
    .bind(subject_type)
    .bind(subject_id)
    .execute(pool)
    .await?;
    Ok(())
}

/// Subjects automatic retrying has given up on, for the operator to review.
pub async fn list_blocked_subjects(
    pool: &SqlitePool,
    terminal_id: i64,
) -> Result<Vec<(String, i64, String, i64, Option<String>)>, sqlx::Error> {
    let rows: Vec<(String, i64, String, i64, Option<String>)> = sqlx::query_as(
        "SELECT subject_type, subject_id, device_pin, push_failures, last_push_error \
         FROM device_enrollment WHERE terminal_id = ? AND push_failures >= ? \
         ORDER BY updated_at DESC",
    )
    .bind(terminal_id)
    .bind(MAX_PUSH_FAILURES)
    .fetch_all(pool)
    .await?;
    Ok(rows)
}

/// Drops queued enrolment commands for one subject.
///
/// Used when the device refuses that subject's user record: enrolling against a user
/// the terminal never created only captures a biometric it immediately discards, and
/// leaves the operator staring at an enrol screen that will never succeed.
pub async fn cancel_enrollment_commands(
    pool: &SqlitePool,
    terminal_id: i64,
    subject_type: &str,
    subject_id: i64,
) -> Result<u64, sqlx::Error> {
    let res = sqlx::query(
        "UPDATE device_command SET state = 'expired', \
         last_error = 'cancelled: the device rejected the user record', \
         updated_at = CURRENT_TIMESTAMP \
         WHERE terminal_id = ? AND kind = 'enroll_bio' AND subject_type = ? \
         AND subject_id = ? AND state IN ('queued', 'sent')",
    )
    .bind(terminal_id)
    .bind(subject_type)
    .bind(subject_id)
    .execute(pool)
    .await?;
    Ok(res.rows_affected())
}

/// Drops every command still waiting to be delivered.
///
/// The escape hatch when a terminal is stuck working through a backlog: clears the
/// queue without touching enrolments or roster state.
pub async fn clear_queue(pool: &SqlitePool, terminal_id: i64) -> Result<u64, sqlx::Error> {
    let res = sqlx::query(
        "UPDATE device_command SET state = 'expired', last_error = 'cleared by operator', \
         updated_at = CURRENT_TIMESTAMP WHERE terminal_id = ? AND state IN ('queued', 'sent')",
    )
    .bind(terminal_id)
    .execute(pool)
    .await?;
    Ok(res.rows_affected())
}

pub async fn count_pending(pool: &SqlitePool, terminal_id: i64) -> Result<i64, sqlx::Error> {
    let (count,): (i64,) = sqlx::query_as(
        "SELECT COUNT(1) FROM device_command WHERE terminal_id = ? AND state = 'queued'",
    )
    .bind(terminal_id)
    .fetch_one(pool)
    .await?;
    Ok(count)
}

// --- Door audit ---

pub struct DoorEvent<'a> {
    pub terminal_id: i64,
    pub action: &'a str,
    pub actor_user_id: Option<i64>,
    pub subject_type: Option<&'a str>,
    pub subject_id: Option<i64>,
    pub reason: Option<&'a str>,
    pub result: &'a str,
    pub detail: Option<&'a str>,
}

pub async fn log_door_event(pool: &SqlitePool, event: DoorEvent<'_>) -> Result<(), sqlx::Error> {
    sqlx::query(
        "INSERT INTO door_event_log (terminal_id, action, actor_user_id, subject_type, \
         subject_id, reason, result, detail) VALUES (?, ?, ?, ?, ?, ?, ?, ?)",
    )
    .bind(event.terminal_id)
    .bind(event.action)
    .bind(event.actor_user_id)
    .bind(event.subject_type)
    .bind(event.subject_id)
    .bind(event.reason)
    .bind(event.result)
    .bind(event.detail)
    .execute(pool)
    .await?;
    Ok(())
}

// --- Credentials: the access methods a subject holds ---

pub const METHOD_FACE: &str = "face";
pub const METHOD_FINGER: &str = "finger";
pub const METHOD_CARD: &str = "card";
pub const METHOD_PASSWORD: &str = "password";

#[derive(Debug, Clone, Serialize, Deserialize, FromRow)]
pub struct DeviceCredentialRecord {
    pub id: i64,
    pub enrollment_id: i64,
    pub method: String,
    pub finger_index: i64,
    pub state: String,
    pub value: Option<String>,
    pub enrolled_at: Option<DateTime<Utc>>,
}

const CREDENTIAL_SELECT: &str = "SELECT id, enrollment_id, method, finger_index, state, value, \
     enrolled_at FROM device_credential";

pub async fn list_credentials(
    pool: &SqlitePool,
    enrollment_id: i64,
) -> Result<Vec<DeviceCredentialRecord>, sqlx::Error> {
    sqlx::query_as::<_, DeviceCredentialRecord>(&format!(
        "{} WHERE enrollment_id = ? ORDER BY method, finger_index",
        CREDENTIAL_SELECT
    ))
    .bind(enrollment_id)
    .fetch_all(pool)
    .await
}

/// Creates or updates one credential slot, returning its id.
pub async fn upsert_credential(
    pool: &SqlitePool,
    enrollment_id: i64,
    method: &str,
    finger_index: i64,
    state: &str,
    value: Option<&str>,
) -> Result<i64, sqlx::Error> {
    sqlx::query(
        "INSERT INTO device_credential (enrollment_id, method, finger_index, state, value) \
         VALUES (?, ?, ?, ?, ?) \
         ON CONFLICT(enrollment_id, method, finger_index) DO UPDATE SET \
           state = excluded.state, \
           value = COALESCE(excluded.value, device_credential.value), \
           updated_at = CURRENT_TIMESTAMP",
    )
    .bind(enrollment_id)
    .bind(method)
    .bind(finger_index)
    .bind(state)
    .bind(value)
    .execute(pool)
    .await?;

    let (id,): (i64,) = sqlx::query_as(
        "SELECT id FROM device_credential WHERE enrollment_id = ? AND method = ? AND finger_index = ?",
    )
    .bind(enrollment_id)
    .bind(method)
    .bind(finger_index)
    .fetch_one(pool)
    .await?;
    Ok(id)
}

/// Marks a terminal-captured credential as confirmed.
pub async fn mark_credential_enrolled(
    pool: &SqlitePool,
    enrollment_id: i64,
    method: &str,
    finger_index: i64,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "UPDATE device_credential SET state = 'enrolled', enrolled_at = CURRENT_TIMESTAMP, \
         updated_at = CURRENT_TIMESTAMP \
         WHERE enrollment_id = ? AND method = ? AND finger_index = ?",
    )
    .bind(enrollment_id)
    .bind(method)
    .bind(finger_index)
    .execute(pool)
    .await?;
    Ok(())
}

/// Keeps the template the terminal captured, against the matching credential slot.
pub async fn store_template(
    pool: &SqlitePool,
    enrollment_id: i64,
    method: &str,
    finger_index: i64,
    template: &str,
    major_ver: &str,
    minor_ver: &str,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "UPDATE device_credential SET template_data = ?, template_major_ver = ?, \
         template_minor_ver = ?, updated_at = CURRENT_TIMESTAMP \
         WHERE enrollment_id = ? AND method = ? AND finger_index = ?",
    )
    .bind(template)
    .bind(major_ver)
    .bind(minor_ver)
    .bind(enrollment_id)
    .bind(method)
    .bind(finger_index)
    .execute(pool)
    .await?;
    Ok(())
}

pub async fn delete_credential(
    pool: &SqlitePool,
    enrollment_id: i64,
    method: &str,
    finger_index: i64,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "DELETE FROM device_credential WHERE enrollment_id = ? AND method = ? AND finger_index = ?",
    )
    .bind(enrollment_id)
    .bind(method)
    .bind(finger_index)
    .execute(pool)
    .await?;
    Ok(())
}

/// The card and password values to carry on the user record.
///
/// These are pushed rather than captured, so every roster update has to re-send them
/// or the terminal forgets them.
pub async fn pushed_values(
    pool: &SqlitePool,
    enrollment_id: i64,
) -> Result<(Option<String>, Option<String>), sqlx::Error> {
    let rows: Vec<(String, Option<String>)> = sqlx::query_as(
        "SELECT method, value FROM device_credential \
         WHERE enrollment_id = ? AND method IN ('card', 'password')",
    )
    .bind(enrollment_id)
    .fetch_all(pool)
    .await?;

    let mut card = None;
    let mut password = None;
    for (method, value) in rows {
        match method.as_str() {
            METHOD_CARD => card = value,
            METHOD_PASSWORD => password = value,
            _ => {}
        }
    }
    Ok((card, password))
}

/// True when the subject holds at least one confirmed credential.
pub async fn has_any_enrolled_credential(
    pool: &SqlitePool,
    subject_type: &str,
    subject_id: i64,
) -> Result<bool, sqlx::Error> {
    let (exists,): (i64,) = sqlx::query_as(
        "SELECT EXISTS( \
           SELECT 1 FROM device_credential c \
           JOIN device_enrollment e ON e.id = c.enrollment_id \
           WHERE e.subject_type = ? AND e.subject_id = ? AND c.state = 'enrolled')",
    )
    .bind(subject_type)
    .bind(subject_id)
    .fetch_one(pool)
    .await?;
    Ok(exists == 1)
}

// --- Reconciliation drift ---

pub const DRIFT_UNKNOWN_ON_DEVICE: &str = "unknown_on_device";
pub const DRIFT_MISSING_ON_DEVICE: &str = "missing_on_device";

#[derive(Debug, Clone, Serialize, Deserialize, FromRow)]
pub struct DeviceDriftRecord {
    pub id: i64,
    pub terminal_id: i64,
    pub kind: String,
    pub device_pin: Option<String>,
    pub subject_type: Option<String>,
    pub subject_id: Option<i64>,
    pub detail: Option<String>,
    pub state: String,
    pub detected_at: DateTime<Utc>,
}

/// Records a finding, leaving an existing open one untouched so repeated sweeps
/// do not pile up duplicates or reset the time it was first noticed.
pub async fn record_drift(
    pool: &SqlitePool,
    terminal_id: i64,
    kind: &str,
    device_pin: Option<&str>,
    subject_type: Option<&str>,
    subject_id: Option<i64>,
    detail: Option<&str>,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "INSERT INTO device_drift (terminal_id, kind, device_pin, subject_type, subject_id, detail) \
         VALUES (?, ?, ?, ?, ?, ?) \
         ON CONFLICT(terminal_id, kind, device_pin) WHERE state = 'open' DO NOTHING",
    )
    .bind(terminal_id)
    .bind(kind)
    .bind(device_pin)
    .bind(subject_type)
    .bind(subject_id)
    .bind(detail)
    .execute(pool)
    .await?;
    Ok(())
}

pub async fn list_open_drift(
    pool: &SqlitePool,
    terminal_id: i64,
) -> Result<Vec<DeviceDriftRecord>, sqlx::Error> {
    sqlx::query_as::<_, DeviceDriftRecord>(
        "SELECT id, terminal_id, kind, device_pin, subject_type, subject_id, detail, state, \
         detected_at FROM device_drift WHERE terminal_id = ? AND state = 'open' \
         ORDER BY detected_at DESC, id DESC",
    )
    .bind(terminal_id)
    .fetch_all(pool)
    .await
}

pub async fn resolve_drift(pool: &SqlitePool, id: i64, state: &str) -> Result<(), sqlx::Error> {
    sqlx::query(
        "UPDATE device_drift SET state = ?, resolved_at = CURRENT_TIMESTAMP WHERE id = ?",
    )
    .bind(state)
    .bind(id)
    .execute(pool)
    .await?;
    Ok(())
}

/// Clears open findings of one kind, used at the start of a sweep so resolved
/// disagreements do not linger after they stop being true.
pub async fn clear_open_drift(
    pool: &SqlitePool,
    terminal_id: i64,
    kind: &str,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "UPDATE device_drift SET state = 'resolved', resolved_at = CURRENT_TIMESTAMP \
         WHERE terminal_id = ? AND kind = ? AND state = 'open'",
    )
    .bind(terminal_id)
    .bind(kind)
    .execute(pool)
    .await?;
    Ok(())
}

/// Stores the terminal's own copy of a user row.
///
/// Read back from what the device volunteers, so the member screen can show what the
/// door actually believes rather than only what the app intended.
pub async fn store_device_snapshot(
    pool: &SqlitePool,
    terminal_id: i64,
    pin: &str,
    name: Option<&str>,
    start_time: Option<&str>,
    end_time: Option<&str>,
    disabled: bool,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "UPDATE device_enrollment SET device_name = ?, device_start_time = ?, \
         device_end_time = ?, device_disabled = ?, device_snapshot_at = CURRENT_TIMESTAMP, \
         last_seen_on_device_at = CURRENT_TIMESTAMP, updated_at = CURRENT_TIMESTAMP \
         WHERE terminal_id = ? AND device_pin = ?",
    )
    .bind(name)
    .bind(start_time)
    .bind(end_time)
    .bind(if disabled { 1i64 } else { 0i64 })
    .bind(terminal_id)
    .bind(pin)
    .execute(pool)
    .await?;
    Ok(())
}

/// Notes that the terminal confirmed it holds this PIN.
pub async fn mark_seen_on_device(
    pool: &SqlitePool,
    terminal_id: i64,
    pin: &str,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "UPDATE device_enrollment SET last_seen_on_device_at = CURRENT_TIMESTAMP, \
         updated_at = CURRENT_TIMESTAMP WHERE terminal_id = ? AND device_pin = ?",
    )
    .bind(terminal_id)
    .bind(pin)
    .execute(pool)
    .await?;
    Ok(())
}

/// Enrollments the terminal did not confirm during the most recent roster query.
pub async fn enrollments_not_confirmed_since(
    pool: &SqlitePool,
    terminal_id: i64,
    since: DateTime<Utc>,
) -> Result<Vec<DeviceEnrollmentRecord>, sqlx::Error> {
    sqlx::query_as::<_, DeviceEnrollmentRecord>(&format!(
        "{} WHERE terminal_id = ? AND (last_seen_on_device_at IS NULL OR last_seen_on_device_at < ?)",
        ENROLLMENT_SELECT
    ))
    .bind(terminal_id)
    .bind(since)
    .fetch_all(pool)
    .await
}

/// Points an app subject at a specific device user ID.
///
/// Both unique indexes on `device_enrollment` are load-bearing here: one PIN per
/// terminal, one row per subject. A conflicting link raises a UNIQUE violation rather
/// than silently producing two rows that disagree about who a PIN belongs to, which
/// is why this deliberately does not use INSERT OR REPLACE.
pub async fn link_subject_to_pin(
    pool: &SqlitePool,
    terminal_id: i64,
    subject_type: &str,
    subject_id: i64,
    device_pin: &str,
) -> Result<(), sqlx::Error> {
    let existing = get_enrollment(pool, terminal_id, subject_type, subject_id).await?;

    match existing {
        // Already pointed at this device user; nothing to do.
        Some(row) if row.device_pin == device_pin => Ok(()),
        // Re-point an existing link. Credentials belong to the device user, not to the
        // app record, so the captured-credential rows are cleared: they describe what
        // the *previous* PIN held.
        Some(row) => {
            sqlx::query("DELETE FROM device_credential WHERE enrollment_id = ?")
                .bind(row.id)
                .execute(pool)
                .await?;
            sqlx::query(
                "UPDATE device_enrollment SET device_pin = ?, device_name = NULL, \
                 device_start_time = NULL, device_end_time = NULL, device_disabled = NULL, \
                 device_snapshot_at = NULL, pushed_enabled = NULL, pushed_valid_to = NULL, \
                 push_failures = 0, last_push_error = NULL, updated_at = CURRENT_TIMESTAMP \
                 WHERE id = ?",
            )
            .bind(device_pin)
            .bind(row.id)
            .execute(pool)
            .await?;
            Ok(())
        }
        None => {
            sqlx::query(
                "INSERT INTO device_enrollment (terminal_id, subject_type, subject_id, device_pin) \
                 VALUES (?, ?, ?, ?)",
            )
            .bind(terminal_id)
            .bind(subject_type)
            .bind(subject_id)
            .bind(device_pin)
            .execute(pool)
            .await?;
            Ok(())
        }
    }
}

/// Removes the app-side link. The terminal keeps its own record.
pub async fn unlink_subject(
    pool: &SqlitePool,
    terminal_id: i64,
    subject_type: &str,
    subject_id: i64,
) -> Result<(), sqlx::Error> {
    if let Some(row) = get_enrollment(pool, terminal_id, subject_type, subject_id).await? {
        sqlx::query("DELETE FROM device_credential WHERE enrollment_id = ?")
            .bind(row.id)
            .execute(pool)
            .await?;
        sqlx::query("DELETE FROM device_enrollment WHERE id = ?")
            .bind(row.id)
            .execute(pool)
            .await?;
    }
    Ok(())
}

/// Closes any open finding about a device user, once a person has accounted for it.
pub async fn dismiss_drift_for_pin(
    pool: &SqlitePool,
    terminal_id: i64,
    device_pin: &str,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "UPDATE device_drift SET state = 'resolved' \
         WHERE terminal_id = ? AND device_pin = ? AND state = 'open'",
    )
    .bind(terminal_id)
    .bind(device_pin)
    .execute(pool)
    .await?;
    Ok(())
}

/// SQL condition (on a `device_roster` row aliased `r`) for "still on the terminal".
///
/// A roster answer re-reports everyone, so a row not refreshed since the latest
/// answer began is a user deleted at the device. Before any answer has been
/// recorded the cutoff is empty and every row counts, which keeps older databases
/// behaving as they did.
pub const ROSTER_CURRENT: &str = "r.seen_at >= COALESCE(\
     (SELECT t.roster_answer_started_at FROM device_terminal t WHERE t.id = r.terminal_id), '')";

/// Notes that the terminal has started answering the latest roster request.
///
/// Only the first page of an answer moves the cutoff; later pages of the same answer
/// leave it alone, or each page would hide the one before it.
pub async fn mark_roster_answer_started(
    pool: &SqlitePool,
    terminal_id: i64,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "UPDATE device_terminal SET roster_answer_started_at = CURRENT_TIMESTAMP \
         WHERE id = ? AND last_roster_query_at IS NOT NULL \
           AND (roster_answer_started_at IS NULL \
                OR roster_answer_started_at < last_roster_query_at)",
    )
    .bind(terminal_id)
    .execute(pool)
    .await?;
    Ok(())
}

/// True while a roster request is outstanding: asked for, not yet answered.
pub async fn roster_answer_pending(pool: &SqlitePool, terminal_id: i64) -> Result<bool, sqlx::Error> {
    let (pending,): (i64,) = sqlx::query_as(
        "SELECT COALESCE((SELECT last_roster_query_at IS NOT NULL \
                 AND (roster_answer_started_at IS NULL \
                      OR roster_answer_started_at < last_roster_query_at) \
            FROM device_terminal WHERE id = ?), 0)",
    )
    .bind(terminal_id)
    .fetch_one(pool)
    .await?;
    Ok(pending != 0)
}

/// Records one biometric the terminal reported holding. Only the fact of it: the
/// template itself is not kept from a roster answer.
pub async fn store_roster_bio(
    pool: &SqlitePool,
    terminal_id: i64,
    device_pin: &str,
    method: &str,
    finger_index: i64,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "INSERT INTO device_roster_bio (terminal_id, device_pin, method, finger_index, seen_at) \
         VALUES (?, ?, ?, ?, CURRENT_TIMESTAMP) \
         ON CONFLICT(terminal_id, device_pin, method, finger_index) DO UPDATE SET \
           seen_at = CURRENT_TIMESTAMP",
    )
    .bind(terminal_id)
    .bind(device_pin)
    .bind(method)
    .bind(finger_index)
    .execute(pool)
    .await?;
    Ok(())
}

/// Records a user the terminal has just confirmed accepting from the app.
///
/// Not a read-back, but the next best thing: the device answered "OK" to storing
/// exactly this record. Without it, someone registered a minute ago stays flagged
/// "not on the terminal" until the next full roster read. The `disabled` flag is left
/// as it was, because the app never sends one.
pub async fn store_accepted_user(
    pool: &SqlitePool,
    terminal_id: i64,
    device_pin: &str,
    device_name: Option<&str>,
    start_time: Option<&str>,
    end_time: Option<&str>,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "INSERT INTO device_roster (terminal_id, device_pin, device_name, start_time, end_time, seen_at) \
         VALUES (?, ?, ?, ?, ?, CURRENT_TIMESTAMP) \
         ON CONFLICT(terminal_id, device_pin) DO UPDATE SET \
           device_name = excluded.device_name, \
           start_time  = excluded.start_time, \
           end_time    = excluded.end_time, \
           seen_at     = CURRENT_TIMESTAMP",
    )
    .bind(terminal_id)
    .bind(device_pin)
    .bind(device_name)
    .bind(start_time)
    .bind(end_time)
    .execute(pool)
    .await?;
    Ok(())
}

/// Forgets a user, and their biometrics, once the terminal confirms deleting them.
pub async fn remove_roster_user(
    pool: &SqlitePool,
    terminal_id: i64,
    device_pin: &str,
) -> Result<(), sqlx::Error> {
    sqlx::query("DELETE FROM device_roster WHERE terminal_id = ? AND device_pin = ?")
        .bind(terminal_id)
        .bind(device_pin)
        .execute(pool)
        .await?;
    sqlx::query("DELETE FROM device_roster_bio WHERE terminal_id = ? AND device_pin = ?")
        .bind(terminal_id)
        .bind(device_pin)
        .execute(pool)
        .await?;
    Ok(())
}

/// Records one user the terminal reported holding.
///
/// `seen_at` is refreshed on every sighting so the newest CHECK can be told apart
/// from what an older one found — a user deleted at the terminal simply stops being
/// re-reported rather than needing an explicit removal.
pub async fn store_roster_entry(
    pool: &SqlitePool,
    terminal_id: i64,
    device_pin: &str,
    device_name: Option<&str>,
    start_time: Option<&str>,
    end_time: Option<&str>,
    disabled: bool,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "INSERT INTO device_roster \
           (terminal_id, device_pin, device_name, start_time, end_time, disabled, seen_at) \
         VALUES (?, ?, ?, ?, ?, ?, CURRENT_TIMESTAMP) \
         ON CONFLICT(terminal_id, device_pin) DO UPDATE SET \
           device_name = excluded.device_name, \
           start_time  = excluded.start_time, \
           end_time    = excluded.end_time, \
           disabled    = excluded.disabled, \
           seen_at     = CURRENT_TIMESTAMP",
    )
    .bind(terminal_id)
    .bind(device_pin)
    .bind(device_name)
    .bind(start_time)
    .bind(end_time)
    .bind(if disabled { 1i64 } else { 0i64 })
    .execute(pool)
    .await?;
    Ok(())
}
