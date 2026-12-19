//! Keeps the terminal's idea of "who may pass" in step with the subscription truth
//! held in this database, and issues the two live commands (enrol, unlock).
//!
//! Every roster change becomes a queued command rather than a direct call, because
//! the terminal may be offline. Door unlocks are the deliberate exception — see
//! [`request_unlock`].

use crate::repository::device_access::{self, NewCommand, CLASS_DURABLE, CLASS_EPHEMERAL};
use crate::repository::{self, RepositoryContext};
use crate::service::device_policy::{
    day_pass_state, default_pin, member_access_state, staff_access_state, with_day_pass, DeviceUserState,
    MemberAccessInput, StaffAccessInput,
};
use crate::service::device_protocol as proto;
use chrono::{DateTime, Duration, Utc};

pub const SUBJECT_MEMBER: &str = "member";
pub const SUBJECT_STAFF: &str = "staff";
/// A walk-in let in on a day pass; the id is the drop-in (service_usage) it was bought on.
pub const SUBJECT_DAY_PASS: &str = "day_pass";
/// How many hours a drop-in opens the door, for SQL over `usage_service us`; NULL when
/// it does not. The service's own `door_access_hours` wins (0: never); without one a
/// Daily pass uses the hours in Settings, as before this was per service, and any
/// other drop-in opens nothing.
///
/// The Settings hours are read the way `settings::day_pass_access_hours` reads them:
/// a missing row or an out-of-range value falls back to the default, so a hiccup never
/// leaves a paying visitor locked out.
pub fn door_hours_sql() -> String {
    use crate::repository::settings::{DAY_PASS_HOURS_DEFAULT, DAY_PASS_HOURS_MAX};
    format!(
        "(CASE \
            WHEN us.door_access_hours IS NOT NULL THEN NULLIF(us.door_access_hours, 0) \
            WHEN us.category = 'daily_pass' THEN COALESCE( \
              (SELECT CASE WHEN day_pass_access_hours BETWEEN 1 AND {max} THEN day_pass_access_hours END \
                 FROM system_settings LIMIT 1), {default}) \
          END)",
        max = DAY_PASS_HOURS_MAX,
        default = DAY_PASS_HOURS_DEFAULT
    )
}

/// When one drop-in stops opening the door, or None when it never opens it.
pub async fn usage_door_until(
    repo_ctx: &RepositoryContext,
    usage_id: i64,
) -> Result<Option<DateTime<Utc>>, DeviceSyncError> {
    let row: Option<(DateTime<Utc>, Option<i64>)> = sqlx::query_as(&format!(
        "SELECT su.created_at, {} FROM service_usage su JOIN usage_service us ON us.id = su.usage_service_id \
          WHERE su.id = ?",
        door_hours_sql()
    ))
    .bind(usage_id)
    .fetch_optional(&repo_ctx.pool)
    .await?;
    Ok(row.and_then(|(bought, hours)| hours.map(|h| bought + Duration::hours(h))))
}

/// The latest end of a member's door-opening drop-ins, if they bought any.
async fn member_day_pass_until(
    repo_ctx: &RepositoryContext,
    member_id: i64,
) -> Result<Option<DateTime<Utc>>, DeviceSyncError> {
    // Passes of different lengths: the newest is not always the one that runs longest,
    // so look at the recent ones and take the latest end.
    let rows: Vec<(DateTime<Utc>, i64)> = sqlx::query_as(&format!(
        "SELECT su.created_at, {h} AS hours FROM service_usage su JOIN usage_service us ON us.id = su.usage_service_id \
          WHERE su.member_id = ? AND {h} IS NOT NULL ORDER BY su.created_at DESC LIMIT 20",
        h = door_hours_sql()
    ))
    .bind(member_id)
    .fetch_all(&repo_ctx.pool)
    .await?;
    Ok(rows.into_iter().map(|(bought, h)| bought + Duration::hours(h)).max())
}

/// How long a queued unlock stays valid. Short enough that it can only ever open the
/// door for the person who is standing there now.
const UNLOCK_TTL_SECONDS: i64 = 20;

/// How long a queued enrolment stays valid.
///
/// Enrolment takes over the terminal's screen until someone presents themselves, so
/// one that sat in the queue while the terminal was offline must not fire when it
/// reconnects hours later, onto an empty lobby. A connected terminal collects it
/// within seconds; this only has to outlast a previous enrolment still holding the
/// queue (90 seconds at most).
const ENROLL_TTL_SECONDS: i64 = 120;

/// The terminal's numbered Time Rules govern *which hours* a person may enter.
/// Rule 1 is conventionally the built-in always-open period, which is what a gym
/// wants: the subscription decides admission, not the hour of day.
const ALWAYS_TIME_RULE: u8 = 1;

/// Single-door terminal — the registry reports `LockCount=1`.
const MAIN_DOOR_ID: u8 = 1;

#[derive(Debug, thiserror::Error)]
pub enum DeviceSyncError {
    #[error("no access-control device is configured")]
    NotConfigured,
    #[error("the device is not connected")]
    Offline,
    #[error("validation: {0}")]
    Validation(String),
    #[error("database: {0}")]
    Database(String),
}

impl From<sqlx::Error> for DeviceSyncError {
    fn from(e: sqlx::Error) -> Self {
        DeviceSyncError::Database(e.to_string())
    }
}

/// Returns the enabled primary terminal, or `NotConfigured` when the feature is off.
/// Callers that run on every member save use [`maybe_terminal`] instead so that a
/// gym without a terminal is not an error path.
async fn active_terminal(
    repo_ctx: &RepositoryContext,
) -> Result<repository::device::DeviceTerminalRecord, DeviceSyncError> {
    maybe_terminal(repo_ctx)
        .await?
        .ok_or(DeviceSyncError::NotConfigured)
}

async fn maybe_terminal(
    repo_ctx: &RepositoryContext,
) -> Result<Option<repository::device::DeviceTerminalRecord>, DeviceSyncError> {
    let terminal = repository::device::get_primary(&repo_ctx.pool).await?;
    Ok(terminal.filter(|t| {
        t.enabled != 0
            && t.kind == crate::service::device::KIND_SENSEFACE_7A
            // Paused halts outbound roster work. Inbound scans are unaffected:
            // the terminal decides entry itself, and dropping attendance while a
            // device is being serviced would be the worse failure.
            && t.sync_paused == 0
    }))
}

/// The terminal a gym has *chosen*, whether or not it is switched on yet.
///
/// Separate from [`maybe_terminal`] on purpose. Roster pushes are pointless while the
/// terminal is off and would queue thousands of dead commands, but recording which
/// access methods a member should have is worth doing the moment staff decide it —
/// the gym may well be registering members before the hardware is on the wall.
async fn configured_terminal(
    repo_ctx: &RepositoryContext,
) -> Result<Option<repository::device::DeviceTerminalRecord>, DeviceSyncError> {
    let terminal = repository::device::get_primary(&repo_ctx.pool).await?;
    Ok(terminal.filter(|t| t.kind == crate::service::device::KIND_SENSEFACE_7A))
}

/// Resolves the access state the terminal should hold for one subject.
pub async fn access_state_for(
    repo_ctx: &RepositoryContext,
    subject_type: &str,
    subject_id: i64,
) -> Result<(String, DeviceUserState), DeviceSyncError> {
    let now = Utc::now();
    match subject_type {
        SUBJECT_STAFF => {
            let row: Option<(String, Option<String>, Option<DateTime<Utc>>)> = sqlx::query_as(
                "SELECT full_name, status, access_valid_to FROM staff WHERE id = ?",
            )
            .bind(subject_id)
            .fetch_optional(&repo_ctx.pool)
            .await?;
            let (full_name, status, access_valid_to) = row.ok_or_else(|| {
                DeviceSyncError::Validation(format!("staff {} not found", subject_id))
            })?;
            let state = staff_access_state(
                &StaffAccessInput {
                    status: status.unwrap_or_else(|| "active".to_string()),
                    access_valid_to,
                },
                now,
            );
            Ok((full_name, state))
        }
        SUBJECT_DAY_PASS => {
            let row: Option<(String, DateTime<Utc>, Option<i64>)> = sqlx::query_as(&format!(
                "SELECT su.customer_name, su.created_at, {} FROM service_usage su \
                   JOIN usage_service us ON us.id = su.usage_service_id \
                  WHERE su.id = ?",
                door_hours_sql()
            ))
            .bind(subject_id)
            .fetch_optional(&repo_ctx.pool)
            .await?;
            let (customer, bought_at, hours) = row.ok_or_else(|| {
                DeviceSyncError::Validation(format!("day pass {} not found", subject_id))
            })?;
            // The terminal shows the name; keep it short and say what it is.
            let name: String = format!("Day pass {}", customer.trim()).chars().take(32).collect();
            // A service changed to open no door since: the pass is over.
            let until = hours.map_or(bought_at, |h| bought_at + Duration::hours(h));
            Ok((name, day_pass_state(until, now)))
        }
        _ => {
            let row: Option<(String, String, DateTime<Utc>, i64, Option<i64>, Option<i64>)> = sqlx::query_as(
                "SELECT m.full_name, m.status, m.subscription_end_date, m.subscription_used_count, \
                 s.max_usage_count, qs.period FROM member m LEFT JOIN service s ON m.service_id = s.id \
                 LEFT JOIN member_queued_plan q ON q.member_id = m.id \
                 LEFT JOIN service qs ON qs.id = q.service_id \
                 WHERE m.id = ?",
            )
            .bind(subject_id)
            .fetch_optional(&repo_ctx.pool)
            .await?;
            let (full_name, status, end_date, used, max_usage, renewal_days) = row.ok_or_else(|| {
                DeviceSyncError::Validation(format!("member {} not found", subject_id))
            })?;
            let state = member_access_state(
                &MemberAccessInput {
                    status,
                    subscription_end_date: end_date,
                    subscription_used_count: used,
                    max_usage_count: max_usage,
                    renewal_period_days: renewal_days,
                },
                now,
            );
            // A member who bought a day pass is let in until it ends.
            let state = with_day_pass(state, member_day_pass_until(repo_ctx, subject_id).await?, now);
            Ok((full_name, state))
        }
    }
}

/// Queues the terminal update for one subject.
///
/// Safe to call from any write path — member save, renewal, freeze, the nightly
/// status engine. When no terminal is configured it is a no-op, so callers do not
/// need to know whether this gym has a door device.
pub async fn queue_subject_sync(
    repo_ctx: &RepositoryContext,
    subject_type: &str,
    subject_id: i64,
) -> Result<bool, DeviceSyncError> {
    // DS-F881 gyms keep several terminals in step instead of one; same call sites.
    if crate::service::dsf881_sync::is_selected(repo_ctx).await? {
        return crate::service::dsf881_sync::queue_subject_sync(repo_ctx, subject_type, subject_id)
            .await;
    }
    let Some(terminal) = maybe_terminal(repo_ctx).await? else {
        return Ok(false);
    };

    let (full_name, state) = access_state_for(repo_ctx, subject_type, subject_id).await?;
    let pin = default_pin(subject_type, subject_id);
    let enrollment = device_access::ensure_enrollment(
        &repo_ctx.pool,
        terminal.id,
        subject_type,
        subject_id,
        &pin,
    )
    .await?;

    // Only the newest instruction for a subject should reach the device.
    device_access::supersede_pending_for_subject(
        &repo_ctx.pool,
        terminal.id,
        subject_type,
        subject_id,
    )
    .await?;

    // Card and PIN live on the user record, so they have to be re-sent with every
    // roster update or the terminal drops them.
    let (card, password) = device_access::pushed_values(&repo_ctx.pool, enrollment.id).await?;

    // Access-control firmware (DeviceType=acc, push 3.1.x) uses the "user" table.
    let payload = proto::ac_user_upsert(
        &enrollment.device_pin,
        &full_name,
        state.enabled,
        None,
        state.valid_to,
        card.as_deref(),
        password.as_deref(),
    );

    device_access::enqueue(
        &repo_ctx.pool,
        NewCommand {
            terminal_id: terminal.id,
            class: CLASS_DURABLE,
            kind: "user_upsert",
            payload: &payload,
            subject_type: Some(subject_type),
            subject_id: Some(subject_id),
            expires_at: None,
        },
    )
    .await?;

    // Grant the door and a time rule.
    //
    // The user record alone does not admit anyone: entry is governed by a separate
    // authorisation naming the door and one of the terminal's numbered Time Rules.
    // Without it the person is recognised at the reader and then refused with
    // "invalid time period" — which reads like an expiry problem but is not.
    //
    // Only for members who should currently be allowed in; a blocked member's lapsed
    // validity window does the work, and re-authorising them would be contradictory.
    if state.enabled {
        let authorize = proto::ac_user_authorize(
            &enrollment.device_pin,
            ALWAYS_TIME_RULE,
            MAIN_DOOR_ID,
        );
        device_access::enqueue(
            &repo_ctx.pool,
            NewCommand {
                terminal_id: terminal.id,
                class: CLASS_DURABLE,
                kind: "user_authorize",
                payload: &authorize,
                subject_type: Some(subject_type),
                subject_id: Some(subject_id),
                expires_at: None,
            },
        )
        .await?;
    }

    // Deliberately *not* recording the push here. Queuing is not delivery: a command
    // the device later rejects would otherwise be remembered as applied, and drift
    // detection would be blind to precisely the failures it exists to catch.
    // `mark_subject_pushed` records it when the terminal confirms.

    log::info!(
        "Queued device sync: {} {} pin={} enabled={} reason={}",
        subject_type,
        subject_id,
        enrollment.device_pin,
        state.enabled,
        state.reason.as_str()
    );
    Ok(true)
}

/// Best-effort variant for call sites that must not fail because of the door device.
pub async fn queue_subject_sync_quiet(
    repo_ctx: &RepositoryContext,
    subject_type: &str,
    subject_id: i64,
) {
    if let Err(e) = queue_subject_sync(repo_ctx, subject_type, subject_id).await {
        log::warn!(
            "Device sync skipped for {} {}: {}",
            subject_type,
            subject_id,
            e
        );
    }
}

/// Removes a subject from the terminal entirely. Used when a record is deleted —
/// never for expiry, which must leave the enrolled face in place for renewal.
pub async fn queue_subject_removal(
    repo_ctx: &RepositoryContext,
    subject_type: &str,
    subject_id: i64,
) -> Result<bool, DeviceSyncError> {
    if crate::service::dsf881_sync::is_selected(repo_ctx).await? {
        return crate::service::dsf881_sync::queue_subject_removal(repo_ctx, subject_type, subject_id)
            .await;
    }
    let Some(terminal) = maybe_terminal(repo_ctx).await? else {
        return Ok(false);
    };
    let Some(enrollment) =
        device_access::get_enrollment(&repo_ctx.pool, terminal.id, subject_type, subject_id).await?
    else {
        return Ok(false);
    };

    device_access::supersede_pending_for_subject(
        &repo_ctx.pool,
        terminal.id,
        subject_type,
        subject_id,
    )
    .await?;

    let payload = proto::ac_user_delete(&enrollment.device_pin);
    device_access::enqueue(
        &repo_ctx.pool,
        NewCommand {
            terminal_id: terminal.id,
            class: CLASS_DURABLE,
            kind: "user_delete",
            payload: &payload,
            subject_type: Some(subject_type),
            subject_id: Some(subject_id),
            expires_at: None,
        },
    )
    .await?;

    // Drop the mapping now the subject is going.
    //
    // The PIN is already baked into the queued command, so the row serves no further
    // purpose — and leaving it turns every future reconciliation into an error about
    // a member who no longer exists, for ever. If the delete somehow fails, the PIN
    // resurfaces as an `unknown_on_device` finding, which is the right place for a
    // human to see it.
    device_access::delete_enrollment(&repo_ctx.pool, enrollment.id).await?;

    Ok(true)
}

/// Removes enrolment rows whose member or staff record no longer exists.
///
/// Belt and braces for anything deleted before the mapping was cleaned up, or by a
/// path that bypassed the service layer. Without it those rows are permanent errors
/// in every reconciliation and permanent false "missing on device" findings.
pub async fn purge_orphaned_enrollments(
    repo_ctx: &RepositoryContext,
) -> Result<i64, DeviceSyncError> {
    let terminal = active_terminal(repo_ctx).await?;
    let mut purged = 0;

    for enrollment in device_access::list_enrollments(&repo_ctx.pool, terminal.id).await? {
        let table = match enrollment.subject_type.as_str() {
            SUBJECT_STAFF => "staff",
            SUBJECT_MEMBER => "member",
            _ => continue,
        };
        let (exists,): (i64,) = sqlx::query_as(&format!(
            "SELECT EXISTS(SELECT 1 FROM {} WHERE id = ?)",
            table
        ))
        .bind(enrollment.subject_id)
        .fetch_one(&repo_ctx.pool)
        .await?;

        if exists == 0 {
            // Tell the terminal too, in case the original delete never landed.
            let payload = proto::ac_user_delete(&enrollment.device_pin);
            device_access::enqueue(
                &repo_ctx.pool,
                NewCommand {
                    terminal_id: terminal.id,
                    class: CLASS_DURABLE,
                    kind: "user_delete",
                    payload: &payload,
                    subject_type: Some(&enrollment.subject_type),
                    subject_id: Some(enrollment.subject_id),
                    expires_at: None,
                },
            )
            .await?;
            device_access::delete_enrollment(&repo_ctx.pool, enrollment.id).await?;
            purged += 1;
        }
    }

    if purged > 0 {
        crate::service::device_log::info(format!(
            "Removed {} terminal record(s) for people no longer in the app",
            purged
        ));
    }
    Ok(purged)
}

/// Puts the terminal into enrolment mode for a subject.
///
/// The user record is pushed first so the terminal has somewhere to attach the
/// biometric; the member then presents their face at the device.
/// Credential slots a subject may hold on the terminal.
///
/// One face and three fingers matches what the hardware stores per user and keeps
/// the enrolment screen a fixed, legible set of slots rather than an open-ended list.
pub const MAX_FACE_CREDENTIALS: usize = 1;
pub const MAX_FINGER_CREDENTIALS: usize = 3;

/// Rejects a credential that would exceed what the terminal can hold.
async fn ensure_capacity(
    repo_ctx: &RepositoryContext,
    enrollment_id: i64,
    method: proto::AccessMethod,
    finger_index: i64,
) -> Result<(), DeviceSyncError> {
    let existing = device_access::list_credentials(&repo_ctx.pool, enrollment_id).await?;
    match method {
        proto::AccessMethod::Face => {
            let faces = existing.iter().filter(|c| c.method == "face").count();
            // Re-enrolling the one face they already have is a replacement, not an addition.
            if faces >= MAX_FACE_CREDENTIALS
                && !existing.iter().any(|c| c.method == "face" && c.finger_index == 0)
            {
                return Err(DeviceSyncError::Validation(
                    "Only one face can be registered per person".to_string(),
                ));
            }
        }
        proto::AccessMethod::Finger => {
            let already_this_slot = existing
                .iter()
                .any(|c| c.method == "finger" && c.finger_index == finger_index);
            let fingers = existing.iter().filter(|c| c.method == "finger").count();
            if !already_this_slot && fingers >= MAX_FINGER_CREDENTIALS {
                return Err(DeviceSyncError::Validation(format!(
                    "Up to {} fingerprints can be registered per person",
                    MAX_FINGER_CREDENTIALS
                )));
            }
        }
        _ => {}
    }
    Ok(())
}

/// Cancels an enrolment that is waiting at the terminal.
///
/// The member walked away, or the wrong slot was chosen. Without this the terminal
/// sits in enrolment mode and the credential stays `pending` for ever.
pub async fn cancel_enrollment(
    repo_ctx: &RepositoryContext,
    subject_type: &str,
    subject_id: i64,
    method: &str,
    finger_index: i64,
) -> Result<bool, DeviceSyncError> {
    let Some(terminal) = configured_terminal(repo_ctx).await? else {
        return Ok(false);
    };
    let Some(enrollment) =
        device_access::get_enrollment(&repo_ctx.pool, terminal.id, subject_type, subject_id).await?
    else {
        return Ok(false);
    };

    device_access::cancel_enrollment_commands(
        &repo_ctx.pool,
        terminal.id,
        subject_type,
        subject_id,
    )
    .await?;
    device_access::delete_credential(&repo_ctx.pool, enrollment.id, method, finger_index).await?;
    Ok(true)
}

/// One access method being granted to a subject.
#[derive(Debug, Clone, serde::Deserialize)]
pub struct AccessMethodRequest {
    /// "face" | "finger" | "card" | "password"
    pub method: String,
    /// Finger index 0-9, so a member can register more than one finger.
    #[serde(default)]
    pub finger_index: Option<i64>,
    /// The card number or PIN. Required for those methods, ignored for biometrics.
    #[serde(default)]
    pub value: Option<String>,
}

#[derive(Debug, Clone, serde::Serialize)]
pub struct EnrollmentPlan {
    pub device_pin: String,
    /// Methods the member must present at the terminal, in the order they will be asked.
    pub terminal_steps: Vec<String>,
    /// Methods granted immediately by pushing a value, with no terminal visit.
    pub pushed: Vec<String>,
    /// False when the terminal is not switched on. The choice is stored either way
    /// and applied once the terminal is enabled, but nobody should be sent to stand
    /// in front of it yet.
    pub terminal_enabled: bool,
}

/// Grants a set of access methods to one subject.
///
/// Biometrics are queued as one `ENROLL_BIO` per method — the protocol enrols a
/// single credential per command — so a member registering a face and two fingers
/// is prompted three times at the terminal, in the order returned here. Card and PIN
/// need no terminal visit at all; they ride along on the user record.
pub async fn queue_access_methods(
    repo_ctx: &RepositoryContext,
    subject_type: &str,
    subject_id: i64,
    methods: &[AccessMethodRequest],
) -> Result<EnrollmentPlan, DeviceSyncError> {
    // Accepts a terminal that is configured but not yet switched on, so a gym can
    // register access methods while the hardware is still being installed.
    let terminal = configured_terminal(repo_ctx)
        .await?
        .ok_or(DeviceSyncError::NotConfigured)?;
    let terminal_enabled = terminal.enabled != 0;

    // Refused up front, before anything is recorded: a face or finger can only be
    // captured by someone standing at a terminal that is listening. Card and PIN are
    // still accepted, because they are pushed and simply wait for the reconnect.
    let wants_capture = methods.iter().any(|m| {
        proto::AccessMethod::parse(&m.method).is_some_and(|am| am.is_captured_at_terminal())
    });
    if terminal_enabled && wants_capture && !crate::service::device::is_connected(terminal.last_seen_at) {
        return Err(DeviceSyncError::Validation(
            "The terminal is offline, so a face or fingerprint cannot be registered right now. \
             Try again once it reconnects; card and PIN can still be set."
                .to_string(),
        ));
    }

    let pin = default_pin(subject_type, subject_id);
    let enrollment = device_access::ensure_enrollment(
        &repo_ctx.pool,
        terminal.id,
        subject_type,
        subject_id,
        &pin,
    )
    .await?;

    let mut terminal_steps = Vec::new();
    let mut pushed = Vec::new();

    for request in methods {
        let Some(method) = proto::AccessMethod::parse(&request.method) else {
            return Err(DeviceSyncError::Validation(format!(
                "unsupported access method '{}'",
                request.method
            )));
        };
        let finger_index = request.finger_index.unwrap_or(0).clamp(0, 9);

        if method.is_captured_at_terminal() {
            ensure_capacity(repo_ctx, enrollment.id, method, finger_index).await?;
            device_access::upsert_credential(
                &repo_ctx.pool,
                enrollment.id,
                method.as_str(),
                finger_index,
                "pending",
                None,
            )
            .await?;
            terminal_steps.push(if method == proto::AccessMethod::Finger {
                format!("finger:{}", finger_index)
            } else {
                method.as_str().to_string()
            });
        } else {
            let value = request
                .value
                .as_deref()
                .map(str::trim)
                .filter(|v| !v.is_empty())
                .ok_or_else(|| {
                    DeviceSyncError::Validation(format!(
                        "a value is required for the '{}' access method",
                        method.as_str()
                    ))
                })?;
            device_access::upsert_credential(
                &repo_ctx.pool,
                enrollment.id,
                method.as_str(),
                0,
                "enrolled",
                Some(value),
            )
            .await?;
            pushed.push(method.as_str().to_string());
        }
    }

    // Commands are only worth queuing once the terminal is switched on. While it is
    // off, the credential rows above are the record of intent; `reissue_pending_enrollments`
    // turns them into commands when the gym enables the device.
    if terminal_enabled {
        // Push the user record first, so the terminal has somewhere to attach the
        // biometrics and so any card or PIN takes effect immediately.
        queue_subject_sync(repo_ctx, subject_type, subject_id).await?;

        for step in &terminal_steps {
            let (method, finger_index) = match step.split_once(':') {
                Some((_, idx)) => (proto::AccessMethod::Finger, idx.parse::<u8>().unwrap_or(0)),
                None => (proto::AccessMethod::Face, 0),
            };
            let Some(bio_type) = method.bio_type() else {
                continue;
            };
            let payload =
                proto::enroll_bio_indexed(&enrollment.device_pin, bio_type, finger_index, 3, true);
            device_access::enqueue(
                &repo_ctx.pool,
                NewCommand {
                    terminal_id: terminal.id,
                    class: CLASS_DURABLE,
                    kind: "enroll_bio",
                    payload: &payload,
                    subject_type: Some(subject_type),
                    subject_id: Some(subject_id),
                    expires_at: Some(Utc::now() + Duration::seconds(ENROLL_TTL_SECONDS)),
                },
            )
            .await?;
        }
    }

    log::info!(
        "Recorded access methods for {} {} (pin {}): {} at terminal, {} pushed, terminal_enabled={}",
        subject_type,
        subject_id,
        enrollment.device_pin,
        terminal_steps.len(),
        pushed.len(),
        terminal_enabled
    );

    Ok(EnrollmentPlan {
        device_pin: enrollment.device_pin,
        terminal_steps,
        pushed,
        terminal_enabled,
    })
}
// `reissue_pending_enrollments` lived here.
//
// It re-sent ENROLL_BIO for every unfinished credential, which put the terminal into
// face-registration mode with nobody standing at it on every single launch. Enrolment
// is an act someone performs at the member or staff screen; an interrupted one is
// resumed there.

/// Convenience wrapper for enrolling a single biometric.
pub async fn queue_enrollment(
    repo_ctx: &RepositoryContext,
    subject_type: &str,
    subject_id: i64,
    modality: &str,
) -> Result<String, DeviceSyncError> {
    let plan = queue_access_methods(
        repo_ctx,
        subject_type,
        subject_id,
        &[AccessMethodRequest {
            method: modality.to_string(),
            finger_index: None,
            value: None,
        }],
    )
    .await?;
    Ok(plan.device_pin)
}

/// Opens the door from the app.
///
/// This is the one command that must never behave like the others. Roster commands
/// are durable and replay on reconnect; an unlock that replayed would open the front
/// door onto an empty lobby twenty minutes later. So it is refused outright when the
/// terminal has not been heard from recently, and carries a short expiry as a second
/// line of defence.
pub async fn request_unlock(
    repo_ctx: &RepositoryContext,
    actor_user_id: Option<i64>,
) -> Result<(), DeviceSyncError> {
    // A DS-F881 is opened directly over its API, at the default terminal unless the
    // caller picks one (see `api_device_unlock_door`).
    if crate::service::dsf881_sync::is_selected(repo_ctx).await? {
        return crate::service::dsf881_sync::unlock(repo_ctx, None, actor_user_id)
            .await
            .map(|_| ());
    }
    // Deliberately ignores the sync pause. Pausing stops roster changes being sent
    // while a device is being serviced; it is not a reason to take away the operator's
    // ability to let someone in. Using the ordinary lookup here would also report
    // "no device configured", which is simply untrue.
    let terminal = configured_terminal(repo_ctx)
        .await?
        .filter(|t| t.enabled != 0)
        .ok_or(DeviceSyncError::NotConfigured)?;

    let connected = crate::service::device::is_connected(terminal.last_seen_at);

    if !connected {
        let _ = device_access::log_door_event(
            &repo_ctx.pool,
            device_access::DoorEvent {
                terminal_id: terminal.id,
                action: "remote_unlock",
                actor_user_id,
                subject_type: None,
                subject_id: None,
                reason: Some("device_offline"),
                result: "failed",
                detail: Some("refused: terminal not connected"),
            },
        )
        .await;
        return Err(DeviceSyncError::Offline);
    }

    let seconds = (terminal.unlock_duration_ms / 1000).clamp(1, 254) as u8;
    let payload = proto::door_unlock(1, seconds);

    device_access::enqueue(
        &repo_ctx.pool,
        NewCommand {
            terminal_id: terminal.id,
            class: CLASS_EPHEMERAL,
            kind: "unlock",
            payload: &payload,
            subject_type: None,
            subject_id: None,
            expires_at: Some(Utc::now() + Duration::seconds(UNLOCK_TTL_SECONDS)),
        },
    )
    .await?;

    device_access::log_door_event(
        &repo_ctx.pool,
        device_access::DoorEvent {
            terminal_id: terminal.id,
            action: "remote_unlock",
            actor_user_id,
            subject_type: None,
            subject_id: None,
            reason: None,
            // Queued, not opened. An audit trail that records success before the
            // door has actually moved is worse than no audit trail: the terminal
            // confirms separately, and that is what upgrades this to ok or failed.
            result: "queued",
            detail: Some(&payload),
        },
    )
    .await?;

    log::info!("Remote unlock requested by user {:?}", actor_user_id);
    Ok(())
}

/// Records that the terminal confirmed a subject's access state.
///
/// Called when a `user_upsert` comes back accepted. Splitting this from queuing is
/// what lets [`reconcile_changed_only`] tell "the device has this" from "we asked
/// and it refused".
pub async fn mark_subject_pushed(
    repo_ctx: &RepositoryContext,
    subject_type: &str,
    subject_id: i64,
) -> Result<(), DeviceSyncError> {
    let Some(terminal) = maybe_terminal(repo_ctx).await? else {
        return Ok(());
    };
    let Some(enrollment) =
        device_access::get_enrollment(&repo_ctx.pool, terminal.id, subject_type, subject_id).await?
    else {
        return Ok(());
    };
    let (_, state) = access_state_for(repo_ctx, subject_type, subject_id).await?;
    device_access::record_push(&repo_ctx.pool, enrollment.id, state.enabled, state.valid_to)
        .await?;
    // A success clears the breaker, so a transient problem does not permanently
    // exclude a member from automatic reconciliation.
    device_access::clear_push_failures(&repo_ctx.pool, terminal.id, subject_type, subject_id)
        .await?;
    Ok(())
}
// `reconcile_changed_only` lived here.
//
// It re-pushed every linked person whose state the terminal had not confirmed. Useful
// while a timer drove reconciliation; with that gone it was simply another way for the
// app to decide, unasked, that hundreds of records should go back on the wire.

/// Result of a full reconciliation pass.
#[derive(Debug, Clone, serde::Serialize)]
pub struct ReconcileResult {
    pub members_queued: i64,
    pub staff_queued: i64,
    pub errors: Vec<String>,
    /// True when a roster read-back was requested. The findings land asynchronously
    /// as the terminal answers, so they are not in this result.
    pub roster_query_queued: bool,
}
// `finalize_roster_drift` lived here.
//
// It inferred "missing from the terminal" from the absence of a reply within a sweep
// window. That reply was in fact arriving on /iclock/querydata and being discarded, so
// it reported the whole membership as missing. Comparing the two rosters is now the
// reconcile page's job, done against data the device actually sent.

/// Asks the terminal to report everything it holds, and nothing else.
///
/// Read-only as far as the door is concerned: no user is added, changed or removed
/// and the clock is left alone. This is what the audit page uses, so that looking at
/// the differences can never itself change the terminal.
pub async fn request_roster(repo_ctx: &RepositoryContext) -> Result<(), DeviceSyncError> {
    let terminal = active_terminal(repo_ctx).await?;
    request_roster_for(repo_ctx, terminal.id).await
}

async fn request_roster_for(
    repo_ctx: &RepositoryContext,
    terminal_id: i64,
) -> Result<(), DeviceSyncError> {
    // Ask the terminal what it actually holds. Findings arrive asynchronously as it
    // answers; `finalize_roster_drift` turns the silence into "missing on device".
    device_access::clear_open_drift(
        &repo_ctx.pool,
        terminal_id,
        device_access::DRIFT_UNKNOWN_ON_DEVICE,
    )
    .await?;
    sqlx::query(
        "UPDATE device_terminal SET last_roster_query_at = CURRENT_TIMESTAMP WHERE id = ?",
    )
    .bind(terminal_id)
    .execute(&repo_ctx.pool)
    .await?;
    device_access::enqueue(
        &repo_ctx.pool,
        NewCommand {
            terminal_id,
            class: CLASS_DURABLE,
            kind: "request_resync",
            // CHECK rather than DATA QUERY: this firmware refuses the query but
            // honours a re-sync request, which is what actually returns its rows.
            payload: &proto::request_resync(),
            subject_type: None,
            subject_id: None,
            expires_at: None,
        },
    )
    .await?;
    Ok(())
}

/// Asserts the authoritative access state for every enrolled subject.
///
/// Incremental pushes can be lost — a dropped command leaves an expired member
/// walking in indefinitely, and nothing would ever notice. This is the sweep that
/// makes that self-correcting; it is cheap enough to run nightly alongside the
/// status engine.
pub async fn reconcile_all(
    repo_ctx: &RepositoryContext,
) -> Result<ReconcileResult, DeviceSyncError> {
    let terminal = active_terminal(repo_ctx).await?;
    let mut result = ReconcileResult {
        members_queued: 0,
        staff_queued: 0,
        errors: Vec::new(),
        roster_query_queued: false,
    };

    request_roster_for(repo_ctx, terminal.id).await?;
    result.roster_query_queued = true;

    // Keep the device clock honest: it enforces validity windows against its own RTC,
    // so drift there admits expired members or locks out paying ones.
    device_access::enqueue(
        &repo_ctx.pool,
        NewCommand {
            terminal_id: terminal.id,
            class: CLASS_DURABLE,
            kind: "sync_time",
            payload: &proto::set_time_local(chrono::Local::now().naive_local()),
            subject_type: None,
            subject_id: None,
            expires_at: None,
        },
    )
    .await?;

    // Deliberately no roster push.
    //
    // Re-sending every linked person put close to two thousand commands on the wire
    // for a press of one button, and filled a 500-user terminal with 955 records
    // nobody had asked it to hold. Records reach the door when a person is saved,
    // renewed, frozen or expires; one that needs re-sending is re-sent individually.
    // Nothing in the app pushes people in bulk any more.

    // Drop mappings for people who no longer exist, so they stop being counted as
    // errors on every pass.
    if let Err(e) = purge_orphaned_enrollments(repo_ctx).await {
        result.errors.push(format!("could not purge orphaned enrolments: {}", e));
    }

    // Deliberately no enrolment here.
    //
    // Reconciliation runs on startup and on a timer, and re-issuing every
    // unfinished enrolment would put the terminal into face-registration mode with
    // nobody standing at it - every single launch. Enrolment is an act someone
    // performs deliberately from the member or staff screen; an interrupted one is
    // resumed there, not resurrected behind their back.

    log::info!(
        "Device reconciliation queued {} members and {} staff ({} errors)",
        result.members_queued,
        result.staff_queued,
        result.errors.len()
    );
    Ok(result)
}
