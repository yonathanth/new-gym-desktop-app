use crate::api::error::ApiError;
use crate::service::device_sync::{
    queue_enrollment, queue_subject_sync, reconcile_all, request_unlock, DeviceSyncError,
    ReconcileResult,
};
use crate::service::ServiceContext;
use tauri::State;

/// Puts the terminal into enrolment mode for a member or staff member.
///
/// The user record is pushed first, so the link between app subject and device PIN
/// exists before anyone walks up to the terminal.
#[tauri::command]
pub async fn api_device_enroll_request(
    svc: State<'_, ServiceContext>,
    subject_type: String,
    subject_id: i64,
    modality: Option<String>,
) -> Result<String, ApiError> {
    require_credential_access(&svc, &subject_type)?;
    let modality = modality.unwrap_or_else(|| "face".to_string());
    queue_enrollment(&svc.repo, &subject_type, subject_id, &modality)
        .await
        .map_err(ApiError::from)
}

/// Grants a set of access methods to one subject.
///
/// Returns the plan: which methods the member must present at the terminal and in
/// what order, and which were granted immediately by pushing a value (card, PIN).
#[tauri::command]
pub async fn api_device_grant_access_methods(
    svc: State<'_, ServiceContext>,
    subject_type: String,
    subject_id: i64,
    methods: Vec<crate::service::device_sync::AccessMethodRequest>,
) -> Result<crate::service::device_sync::EnrollmentPlan, ApiError> {
    require_credential_access(&svc, &subject_type)?;
    crate::service::device_sync::queue_access_methods(
        &svc.repo,
        &subject_type,
        subject_id,
        &methods,
    )
    .await
    .map_err(ApiError::from)
}

/// The access methods a subject currently holds, for the member's biometrics panel.
#[tauri::command]
pub async fn api_device_list_credentials(
    svc: State<'_, ServiceContext>,
    subject_type: String,
    subject_id: i64,
) -> Result<Vec<serde_json::Value>, ApiError> {
    let Some(terminal) = crate::repository::device::get_primary(&svc.repo.pool)
        .await
        .map_err(|e| ApiError::Database(e.to_string()))?
    else {
        return Ok(vec![]);
    };

    let Some(enrollment) = crate::repository::device_access::get_enrollment(
        &svc.repo.pool,
        terminal.id,
        &subject_type,
        subject_id,
    )
    .await
    .map_err(|e| ApiError::Database(e.to_string()))?
    else {
        return Ok(vec![]);
    };

    let credentials =
        crate::repository::device_access::list_credentials(&svc.repo.pool, enrollment.id)
            .await
            .map_err(|e| ApiError::Database(e.to_string()))?;

    Ok(credentials
        .into_iter()
        .map(|c| {
            serde_json::json!({
                "id": c.id,
                "method": c.method,
                "finger_index": c.finger_index,
                "state": c.state,
                // The stored card number is shown so staff can confirm it; a PIN is
                // never echoed back, only whether one is set.
                "value": if c.method == "password" { None } else { c.value.clone() },
                "has_value": c.value.is_some(),
                "enrolled_at": c.enrolled_at.map(|d| d.to_rfc3339()),
                "device_pin": enrollment.device_pin.clone(),
            })
        })
        .collect())
}

/// The terminal's own record for one person, as the device last reported it.
///
/// Deliberately the *device's* values rather than the app's intent, so a member
/// screen can show what the door actually believes. `pending` means the app has
/// queued a record the terminal has not yet echoed back.
#[tauri::command]
pub async fn api_device_subject_snapshot(
    svc: State<'_, ServiceContext>,
    subject_type: String,
    subject_id: i64,
) -> Result<Option<serde_json::Value>, ApiError> {
    use sqlx::Row;

    let Some(terminal) = crate::repository::device::get_primary(&svc.repo.pool)
        .await
        .map_err(|e| ApiError::Database(e.to_string()))?
    else {
        return Ok(None);
    };

    let row = sqlx::query(
        "SELECT device_pin, device_name, device_start_time, device_end_time, \
         device_disabled, device_snapshot_at, pushed_valid_to, last_pushed_at, push_failures, \
         pushed_enabled \
         FROM device_enrollment \
         WHERE terminal_id = ? AND subject_type = ? AND subject_id = ?",
    )
    .bind(terminal.id)
    .bind(&subject_type)
    .bind(subject_id)
    .fetch_optional(&svc.repo.pool)
    .await
    .map_err(|e| ApiError::Database(e.to_string()))?;

    let Some(row) = row else {
        return Ok(None);
    };

    // Which credentials the terminal has actually captured.
    let creds: Vec<(String, i64, String)> = sqlx::query_as(
        "SELECT c.method, c.finger_index, c.state FROM device_credential c \
         JOIN device_enrollment e ON e.id = c.enrollment_id \
         WHERE e.terminal_id = ? AND e.subject_type = ? AND e.subject_id = ? \
         ORDER BY c.method, c.finger_index",
    )
    .bind(terminal.id)
    .bind(&subject_type)
    .bind(subject_id)
    .fetch_all(&svc.repo.pool)
    .await
    .map_err(|e| ApiError::Database(e.to_string()))?;

    // What the app last put on the wire for this person. The terminal volunteers its
    // own rows only when a record is edited at the device, so for anyone enrolled from
    // the app this is the only account of their window — and it is a true one, since
    // the device acknowledged the command. Built by the same function that builds the
    // command, so the screen cannot drift from what was actually sent.
    let pushed_valid_to = row.get::<Option<chrono::DateTime<chrono::Utc>>, _>(6);
    let pushed_enabled = row.get::<Option<i64>, _>(9);
    // A record the terminal accepted but whose push was never recorded would render as
    // unlimited access, which is the one wrong answer worth avoiding on this screen.
    let (sent_start, sent_end) = match pushed_enabled {
        Some(enabled) => {
            let (a, b) = crate::service::device_protocol::access_window(
                enabled != 0,
                None,
                pushed_valid_to,
            );
            (Some(a), Some(b))
        }
        None => (None, None),
    };

    // The device reports a name back only after a local edit, so fall back to the name
    // the app sends for this person rather than leaving the field blank.
    let sent_name = crate::service::device_sync::access_state_for(&svc.repo, &subject_type, subject_id)
        .await
        .ok()
        .map(|(full_name, _)| full_name);

    Ok(Some(serde_json::json!({
        "terminal_name": terminal.name,
        "device_pin": row.get::<String, _>(0),
        "device_name": row.get::<Option<String>, _>(1),
        "device_start_time": row.get::<Option<String>, _>(2),
        "device_end_time": row.get::<Option<String>, _>(3),
        "device_disabled": row.get::<Option<i64>, _>(4).map(|v| v != 0),
        "device_snapshot_at": row.get::<Option<String>, _>(5),
        "expected_valid_to": pushed_valid_to,
        "sent_start_time": sent_start,
        "sent_end_time": sent_end,
        "sent_name": sent_name,
        "last_pushed_at": row.get::<Option<String>, _>(7),
        "push_failures": row.get::<i64, _>(8),
        "credentials": creds
            .into_iter()
            .map(|(method, idx, state)| serde_json::json!({
                "method": method,
                "finger_index": idx,
                "state": state,
            }))
            .collect::<Vec<_>>(),
    })))
}

/// Subject ids that hold at least one confirmed credential on the terminal.
///
/// The members list shows an enrolment column for hundreds of rows at once; asking
/// per member would be hundreds of round trips, so the whole set is fetched once.
#[tauri::command]
pub async fn api_device_enrolled_subject_ids(
    svc: State<'_, ServiceContext>,
    subject_type: String,
) -> Result<Vec<i64>, ApiError> {
    let ids: Vec<(i64,)> = sqlx::query_as(
        "SELECT DISTINCT e.subject_id FROM device_enrollment e \
         JOIN device_credential c ON c.enrollment_id = e.id \
         WHERE e.subject_type = ? AND c.state = 'enrolled'",
    )
    .bind(&subject_type)
    .fetch_all(&svc.repo.pool)
    .await
    .map_err(|e| ApiError::Database(e.to_string()))?;

    Ok(ids.into_iter().map(|(id,)| id).collect())
}

/// Which biometrics each subject has registered: one row per person who has any.
///
/// Feeds the face and fingerprint icons on the member list. One grouped query for
/// the whole list (the credential index starts with `enrollment_id`, so the join is
/// indexed), returning three small numbers per person; people with neither are
/// simply absent. Asked again only when a credential actually changes.
#[tauri::command]
pub async fn api_device_biometric_summary(
    svc: State<'_, ServiceContext>,
    subject_type: String,
) -> Result<Vec<serde_json::Value>, ApiError> {
    let rows: Vec<(i64, i64, i64)> = sqlx::query_as(
        "SELECT e.subject_id, \
                MAX(c.method = 'face'), \
                COUNT(DISTINCT CASE WHEN c.method = 'finger' THEN c.finger_index END) \
           FROM device_enrollment e \
           JOIN device_credential c ON c.enrollment_id = e.id \
          WHERE e.subject_type = ? AND c.state = 'enrolled' \
            AND c.method IN ('face', 'finger') \
          GROUP BY e.subject_id",
    )
    .bind(&subject_type)
    .fetch_all(&svc.repo.pool)
    .await
    .map_err(|e| ApiError::Database(e.to_string()))?;

    Ok(rows
        .into_iter()
        .map(|(id, face, fingers)| serde_json::json!({ "id": id, "face": face != 0, "fingers": fingers }))
        .collect())
}

/// Staff totals for the summary card: everyone, and how many have a face or
/// fingerprint registered, counted across the whole team.
///
/// The card used to count only the rows on the current page, so the last page of a
/// long list read "5 / 120". Both ways of registering are returned (the USB reader's
/// template on the staff row, and the terminal's credentials) so the screen shows
/// whichever device the gym uses. One query over a table of tens of rows.
#[tauri::command]
pub async fn api_staff_biometric_counts(
    svc: State<'_, ServiceContext>,
) -> Result<serde_json::Value, ApiError> {
    let (total, usb, terminal): (i64, i64, i64) = sqlx::query_as(
        "SELECT COUNT(*), \
                COALESCE(SUM(s.fingerprint_template IS NOT NULL), 0), \
                COALESCE(SUM(EXISTS( \
                    SELECT 1 FROM device_enrollment e \
                      JOIN device_credential c ON c.enrollment_id = e.id \
                     WHERE e.subject_type = 'staff' AND e.subject_id = s.id \
                       AND c.state = 'enrolled' AND c.method IN ('face', 'finger'))), 0) \
           FROM staff s",
    )
    .fetch_one(&svc.repo.pool)
    .await
    .map_err(|e| ApiError::Database(e.to_string()))?;

    Ok(serde_json::json!({ "total": total, "usb_enrolled": usb, "terminal_enrolled": terminal }))
}

/// Removes one access method from a subject.
#[tauri::command]
pub async fn api_device_remove_credential(
    svc: State<'_, ServiceContext>,
    subject_type: String,
    subject_id: i64,
    method: String,
    finger_index: Option<i64>,
) -> Result<bool, ApiError> {
    require_credential_access(&svc, &subject_type)?;
    let Some(terminal) = crate::repository::device::get_primary(&svc.repo.pool)
        .await
        .map_err(|e| ApiError::Database(e.to_string()))?
    else {
        return Ok(false);
    };
    let Some(enrollment) = crate::repository::device_access::get_enrollment(
        &svc.repo.pool,
        terminal.id,
        &subject_type,
        subject_id,
    )
    .await
    .map_err(|e| ApiError::Database(e.to_string()))?
    else {
        return Ok(false);
    };

    crate::repository::device_access::delete_credential(
        &svc.repo.pool,
        enrollment.id,
        &method,
        finger_index.unwrap_or(0),
    )
    .await
    .map_err(|e| ApiError::Database(e.to_string()))?;

    // Re-push so a removed card or PIN stops working on the terminal.
    let _ = queue_subject_sync(&svc.repo, &subject_type, subject_id).await;
    Ok(true)
}

/// Cancels an enrolment waiting at the terminal.
///
/// The member walked away, or the wrong slot was picked. Leaves the rest of their
/// credentials untouched.
#[tauri::command]
pub async fn api_device_cancel_enrollment(
    svc: State<'_, ServiceContext>,
    subject_type: String,
    subject_id: i64,
    method: String,
    finger_index: Option<i64>,
) -> Result<bool, ApiError> {
    crate::service::device_sync::cancel_enrollment(
        &svc.repo,
        &subject_type,
        subject_id,
        &method,
        finger_index.unwrap_or(0),
    )
    .await
    .map_err(ApiError::from)
}

/// Drops every undelivered command.
///
/// The escape hatch when the terminal is stuck working through a backlog — most
/// visibly when repeated enrolment commands keep forcing it back to the enrol screen.
#[tauri::command]
pub async fn api_device_clear_queue(
    svc: State<'_, ServiceContext>,
) -> Result<i64, ApiError> {
    crate::api::error::require_perm(&svc, "devices.queue.manage")?;
    let Some(terminal) = crate::repository::device::get_primary(&svc.repo.pool)
        .await
        .map_err(|e| ApiError::Database(e.to_string()))?
    else {
        return Ok(0);
    };
    let cleared = crate::repository::device_access::clear_queue(&svc.repo.pool, terminal.id)
        .await
        .map_err(|e| ApiError::Database(e.to_string()))?;
    crate::service::device_log::warn(format!("Operator cleared {} queued command(s)", cleared));
    Ok(cleared as i64)
}

/// Halts or resumes outbound roster commands.
///
/// The stop button for a malfunctioning terminal: nothing further is sent until
/// it is switched back on. Inbound scans keep being recorded throughout.
#[tauri::command]
pub async fn api_device_set_sync_paused(
    svc: State<'_, ServiceContext>,
    paused: bool,
) -> Result<bool, ApiError> {
    crate::api::error::require_perm(&svc, "devices.queue.manage")?;
    let Some(terminal) = crate::repository::device::get_primary(&svc.repo.pool)
        .await
        .map_err(|e| ApiError::Database(e.to_string()))?
    else {
        return Ok(false);
    };
    crate::repository::device::set_sync_paused(&svc.repo.pool, terminal.id, paused)
        .await
        .map_err(|e| ApiError::Database(e.to_string()))?;
    crate::service::device_log::warn(if paused {
        "Device sync paused by operator - no roster changes will be sent".to_string()
    } else {
        "Device sync resumed by operator".to_string()
    });
    Ok(true)
}

/// Subjects automatic retrying has given up on.
#[tauri::command]
pub async fn api_device_blocked_subjects(
    svc: State<'_, ServiceContext>,
) -> Result<Vec<serde_json::Value>, ApiError> {
    let Some(terminal) = crate::repository::device::get_primary(&svc.repo.pool)
        .await
        .map_err(|e| ApiError::Database(e.to_string()))?
    else {
        return Ok(vec![]);
    };
    let rows = crate::repository::device_access::list_blocked_subjects(&svc.repo.pool, terminal.id)
        .await
        .map_err(|e| ApiError::Database(e.to_string()))?;
    Ok(rows
        .into_iter()
        .map(|(st, sid, pin, failures, err)| {
            serde_json::json!({
                "subject_type": st,
                "subject_id": sid,
                "device_pin": pin,
                "failures": failures,
                "last_error": err,
            })
        })
        .collect())
}

/// Clears the breaker for one subject and pushes it again, on purpose.
#[tauri::command]
pub async fn api_device_retry_subject(
    svc: State<'_, ServiceContext>,
    subject_type: String,
    subject_id: i64,
) -> Result<bool, ApiError> {
    let Some(terminal) = crate::repository::device::get_primary(&svc.repo.pool)
        .await
        .map_err(|e| ApiError::Database(e.to_string()))?
    else {
        return Ok(false);
    };
    crate::repository::device_access::clear_push_failures(
        &svc.repo.pool, terminal.id, &subject_type, subject_id,
    )
    .await
    .map_err(|e| ApiError::Database(e.to_string()))?;
    queue_subject_sync(&svc.repo, &subject_type, subject_id)
        .await
        .map_err(ApiError::from)?;
    Ok(true)
}

/// Open reconciliation findings, for review. Nothing is ever auto-deleted from
/// the terminal, so these need a human decision.
#[tauri::command]
pub async fn api_device_drift_list(
    svc: State<'_, ServiceContext>,
) -> Result<Vec<serde_json::Value>, ApiError> {
    let Some(terminal) = crate::repository::device::get_primary(&svc.repo.pool)
        .await
        .map_err(|e| ApiError::Database(e.to_string()))?
    else {
        return Ok(vec![]);
    };

    let rows = crate::repository::device_access::list_open_drift(&svc.repo.pool, terminal.id)
        .await
        .map_err(|e| ApiError::Database(e.to_string()))?;

    Ok(rows
        .into_iter()
        .map(|d| {
            serde_json::json!({
                "id": d.id,
                "kind": d.kind,
                "device_pin": d.device_pin,
                "subject_type": d.subject_type,
                "subject_id": d.subject_id,
                "detail": d.detail,
                "detected_at": d.detected_at.to_rfc3339(),
            })
        })
        .collect())
}

#[tauri::command]
pub async fn api_device_drift_dismiss(
    svc: State<'_, ServiceContext>,
    id: i64,
) -> Result<bool, ApiError> {
    crate::repository::device_access::resolve_drift(&svc.repo.pool, id, "dismissed")
        .await
        .map_err(|e| ApiError::Database(e.to_string()))?;
    Ok(true)
}

/// Pushes one subject's current access state to the terminal.
#[tauri::command]
pub async fn api_device_sync_subject(
    svc: State<'_, ServiceContext>,
    subject_type: String,
    subject_id: i64,
) -> Result<bool, ApiError> {
    queue_subject_sync(&svc.repo, &subject_type, subject_id)
        .await
        .map_err(ApiError::from)
}

/// Re-asserts access state for every enrolled subject.
#[tauri::command]
pub async fn api_device_reconcile(
    svc: State<'_, ServiceContext>,
) -> Result<ReconcileResult, ApiError> {
    reconcile_all(&svc.repo).await.map_err(ApiError::from)
}

/// Asks the terminal for everything it holds, changing nothing on it. Used by the
/// audit page, which must only ever look.
#[tauri::command]
pub async fn api_device_read_roster(svc: State<'_, ServiceContext>) -> Result<bool, ApiError> {
    crate::service::device_sync::request_roster(&svc.repo)
        .await
        .map_err(ApiError::from)?;
    Ok(true)
}

/// Opens the door from the app.
///
/// Open to every signed-in account: letting a member in is a front-desk job. The
/// actor is taken from the session, never from the caller, because the door audit
/// log is the only record of who opened it and must not be spoofable.
#[tauri::command]
pub async fn api_device_unlock_door(svc: State<'_, ServiceContext>) -> Result<bool, ApiError> {
    let actor_user_id = svc
        .session()
        .map(|s| s.user_id)
        .ok_or_else(|| ApiError::Unauthorized("Sign in to open the gate".to_string()))?;

    request_unlock(&svc.repo, Some(actor_user_id))
        .await
        .map_err(ApiError::from)?;
    crate::service::audit::log(
        &svc,
        crate::service::audit::AREA_DEVICE,
        "unlock",
        "device_terminal",
        0,
        "Opened the gate from the app",
    )
    .await;
    Ok(true)
}

/// Recent door activity, newest first, for the audit view.
#[tauri::command]
pub async fn api_device_door_log(
    svc: State<'_, ServiceContext>,
    limit: Option<i64>,
) -> Result<Vec<serde_json::Value>, ApiError> {
    use sqlx::Row;
    let limit = limit.unwrap_or(50).clamp(1, 500);

    let rows = sqlx::query(
        "SELECT d.id, d.action, d.actor_user_id, u.username, d.subject_type, d.subject_id, \
         d.reason, d.result, d.detail, d.created_at \
         FROM door_event_log d LEFT JOIN app_user u ON u.id = d.actor_user_id \
         ORDER BY d.id DESC LIMIT ?",
    )
    .bind(limit)
    .fetch_all(&svc.repo.pool)
    .await
    .map_err(|e| ApiError::Database(e.to_string()))?;

    Ok(rows
        .into_iter()
        .map(|r| {
            serde_json::json!({
                "id": r.get::<i64, _>(0),
                "action": r.get::<String, _>(1),
                "actor_user_id": r.get::<Option<i64>, _>(2),
                "actor_username": r.get::<Option<String>, _>(3),
                "subject_type": r.get::<Option<String>, _>(4),
                "subject_id": r.get::<Option<i64>, _>(5),
                "reason": r.get::<Option<String>, _>(6),
                "result": r.get::<String, _>(7),
                "detail": r.get::<Option<String>, _>(8),
                "created_at": r.get::<String, _>(9),
            })
        })
        .collect())
}

impl From<DeviceSyncError> for ApiError {
    fn from(e: DeviceSyncError) -> Self {
        match e {
            DeviceSyncError::NotConfigured => ApiError::Business(
                "No access-control device is configured. Set one up in Settings → Access Device."
                    .to_string(),
            ),
            DeviceSyncError::Offline => ApiError::Network(
                "The door device is not connected, so the gate cannot be opened from here."
                    .to_string(),
            ),
            DeviceSyncError::Validation(m) => ApiError::Validation(m),
            DeviceSyncError::Database(m) => ApiError::Database(m),
        }
    }
}

/// The two sides of the roster that do not line up.
///
/// "Unmatched" means the terminal has never confirmed holding the person, not merely
/// that a link row exists — a link the device never acknowledged is exactly the case
/// a person needs to see. Both lists exclude anything already paired, so a linked
/// record leaves both sides at once and cannot be linked twice.
#[tauri::command]
pub async fn api_device_reconcile_lists(
    svc: State<'_, ServiceContext>,
) -> Result<serde_json::Value, ApiError> {
    use sqlx::Row;

    let Some(terminal) = crate::repository::device::get_primary(&svc.repo.pool)
        .await
        .map_err(|e| ApiError::Database(e.to_string()))?
    else {
        return Ok(serde_json::json!({ "app_only": [], "device_only": [], "configured": false }));
    };

    use crate::repository::device_access::ROSTER_CURRENT;

    // App records the terminal does not currently report holding.
    let rows = sqlx::query(&format!(
        "SELECT 'member' AS subject_type, m.id, m.full_name, m.status, e.device_pin, \
                e.last_pushed_at, e.push_failures \
           FROM member m \
           LEFT JOIN device_enrollment e \
             ON e.subject_type = 'member' AND e.subject_id = m.id AND e.terminal_id = ? \
          WHERE e.id IS NULL OR NOT EXISTS ( \
                  SELECT 1 FROM device_roster r \
                   WHERE r.terminal_id = e.terminal_id AND r.device_pin = e.device_pin \
                     AND {current} \
                ) \
         UNION ALL \
         SELECT 'staff' AS subject_type, s.id, s.full_name, s.status, e.device_pin, \
                e.last_pushed_at, e.push_failures \
           FROM staff s \
           LEFT JOIN device_enrollment e \
             ON e.subject_type = 'staff' AND e.subject_id = s.id AND e.terminal_id = ? \
          WHERE e.id IS NULL OR NOT EXISTS ( \
                  SELECT 1 FROM device_roster r \
                   WHERE r.terminal_id = e.terminal_id AND r.device_pin = e.device_pin \
                     AND {current} \
                ) \
          ORDER BY full_name",
        current = ROSTER_CURRENT
    ))
    .bind(terminal.id)
    .bind(terminal.id)
    .fetch_all(&svc.repo.pool)
    .await
    .map_err(|e| ApiError::Database(e.to_string()))?;

    let app_only: Vec<serde_json::Value> = rows
        .iter()
        .map(|r| {
            serde_json::json!({
                "subject_type": r.get::<String, _>(0),
                "subject_id": r.get::<i64, _>(1),
                "full_name": r.get::<String, _>(2),
                "status": r.get::<Option<String>, _>(3),
                "device_pin": r.get::<Option<String>, _>(4),
                "last_pushed_at": r.get::<Option<String>, _>(5),
                "push_failures": r.get::<Option<i64>, _>(6).unwrap_or(0),
            })
        })
        .collect();

    // Device users this app never issued, as reported by the terminal itself. Anything
    // already linked is excluded, so a PIN can only ever be offered for one pairing.
    let device_rows = sqlx::query(&format!(
        "SELECT r.device_pin, r.device_name, r.start_time, r.end_time, r.disabled, r.seen_at \
           FROM device_roster r \
          WHERE r.terminal_id = ? AND {current} \
            AND NOT EXISTS ( \
              SELECT 1 FROM device_enrollment e \
               WHERE e.terminal_id = r.terminal_id AND e.device_pin = r.device_pin \
            ) \
          ORDER BY r.device_name, r.device_pin",
        current = ROSTER_CURRENT
    ))
    .bind(terminal.id)
    .fetch_all(&svc.repo.pool)
    .await
    .map_err(|e| ApiError::Database(e.to_string()))?;

    let device_only: Vec<serde_json::Value> = device_rows
        .iter()
        .map(|r| {
            serde_json::json!({
                "device_pin": r.get::<String, _>(0),
                "device_name": r.get::<Option<String>, _>(1),
                "start_time": r.get::<Option<String>, _>(2),
                "end_time": r.get::<Option<String>, _>(3),
                "disabled": r.get::<i64, _>(4) != 0,
                "seen_at": r.get::<Option<String>, _>(5),
            })
        })
        .collect();

    // An empty right-hand list means two very different things depending on this.
    let (roster_size,): (i64,) = sqlx::query_as(&format!(
        "SELECT COUNT(*) FROM device_roster r WHERE r.terminal_id = ? AND {}",
        ROSTER_CURRENT
    ))
    .bind(terminal.id)
    .fetch_one(&svc.repo.pool)
    .await
    .map_err(|e| ApiError::Database(e.to_string()))?;

    // Field-by-field comparison for everyone on both sides.
    // Everyone the app knows, whatever their status: the population the terminal is
    // being compared against.
    let (app_members, app_staff): (i64, i64) =
        sqlx::query_as("SELECT (SELECT COUNT(*) FROM member), (SELECT COUNT(*) FROM staff)")
            .fetch_one(&svc.repo.pool)
            .await
            .map_err(|e| ApiError::Database(e.to_string()))?;

    let audit = crate::service::device_audit::audit(&svc.repo, terminal.id)
        .await
        .map_err(|e| ApiError::Database(e.to_string()))?;

    // When the list being shown began arriving, so the page can say how old it is.
    let (roster_answered_at,): (Option<String>,) = sqlx::query_as(
        "SELECT CAST(roster_answer_started_at AS TEXT) FROM device_terminal WHERE id = ?",
    )
    .bind(terminal.id)
    .fetch_one(&svc.repo.pool)
    .await
    .map_err(|e| ApiError::Database(e.to_string()))?;

    // Asked for a fresh list that has not started arriving: what is shown is the
    // previous answer, and the page says so.
    let awaiting_roster =
        crate::repository::device_access::roster_answer_pending(&svc.repo.pool, terminal.id)
            .await
            .map_err(|e| ApiError::Database(e.to_string()))?;

    Ok(serde_json::json!({
        "configured": true,
        "terminal_name": terminal.name,
        "roster_size": roster_size,
        "awaiting_roster": awaiting_roster,
        "roster_answered_at": roster_answered_at,
        "audit": audit,
        "in_app": { "members": app_members, "staff": app_staff },
        "connected": crate::service::device::is_connected(terminal.last_seen_at),
        "app_only": app_only,
        "device_only": device_only,
    }))
}

/// Pairs an app record with a user already on the terminal.
///
/// The one-to-one rule is the database's to enforce: `device_enrollment` carries a
/// unique index on the PIN and another on the subject, so a second pairing either way
/// fails here rather than producing two records that disagree about who someone is.
#[tauri::command]
pub async fn api_device_link_subject(
    svc: State<'_, ServiceContext>,
    subject_type: String,
    subject_id: i64,
    device_pin: String,
) -> Result<(), ApiError> {
    require_credential_access(&svc, &subject_type)?;
    let device_pin = device_pin.trim().to_string();
    if device_pin.is_empty() {
        return Err(ApiError::Validation("A device user ID is required".into()));
    }

    let Some(terminal) = crate::repository::device::get_primary(&svc.repo.pool)
        .await
        .map_err(|e| ApiError::Database(e.to_string()))?
    else {
        return Err(ApiError::Validation("No access terminal is configured".into()));
    };

    crate::repository::device_access::link_subject_to_pin(
        &svc.repo.pool,
        terminal.id,
        &subject_type,
        subject_id,
        &device_pin,
    )
    .await
    .map_err(|e| match e {
        sqlx::Error::Database(db) if db.message().contains("UNIQUE") => ApiError::Validation(
            "That device user is already linked to someone else. Unlink them first.".into(),
        ),
        other => ApiError::Database(other.to_string()),
    })?;

    // The terminal's copy is now claimed by this person, so send their access window.
    let _ = queue_subject_sync(&svc.repo, &subject_type, subject_id).await;

    // The finding that surfaced this PIN has been dealt with.
    let _ = crate::repository::device_access::dismiss_drift_for_pin(
        &svc.repo.pool,
        terminal.id,
        &device_pin,
    )
    .await;

    Ok(())
}

/// Breaks the pairing, leaving the terminal's own record untouched.
///
/// Nothing is deleted from the device: staff enrol people at the terminal directly,
/// and destroying a stranger's face because a link was wrong would be worse than the
/// mismatch. The user simply returns to the unmatched list.
#[tauri::command]
pub async fn api_device_unlink_subject(
    svc: State<'_, ServiceContext>,
    subject_type: String,
    subject_id: i64,
) -> Result<(), ApiError> {
    require_credential_access(&svc, &subject_type)?;
    let Some(terminal) = crate::repository::device::get_primary(&svc.repo.pool)
        .await
        .map_err(|e| ApiError::Database(e.to_string()))?
    else {
        return Err(ApiError::Validation("No access terminal is configured".into()));
    };

    crate::repository::device_access::unlink_subject(
        &svc.repo.pool,
        terminal.id,
        &subject_type,
        subject_id,
    )
    .await
    .map_err(|e| ApiError::Database(e.to_string()))?;

    Ok(())
}

/// Subject ids the terminal has confirmed holding.
///
/// The members list needs to flag the opposite — people the door does not know — for
/// hundreds of rows at once, so the confirmed set is fetched once and inverted in the
/// UI rather than asked per member.
#[tauri::command]
pub async fn api_device_on_device_subject_ids(
    svc: State<'_, ServiceContext>,
    subject_type: String,
) -> Result<Vec<i64>, ApiError> {
    let Some(terminal) = crate::repository::device::get_primary(&svc.repo.pool)
        .await
        .map_err(|e| ApiError::Database(e.to_string()))?
    else {
        return Ok(Vec::new());
    };

    // DS-F881: on the terminals means written to every one of them. Someone missing
    // from any terminal is flagged, since they cannot get in through that door.
    if terminal.kind == crate::service::device::KIND_DSF881 {
        let ids: Vec<(i64,)> = sqlx::query_as(
            "SELECT e.subject_id FROM device_enrollment e \
               JOIN device_terminal t ON t.id = e.terminal_id \
              WHERE t.kind = ? AND e.subject_type = ? AND e.last_pushed_at IS NOT NULL \
              GROUP BY e.subject_id \
             HAVING COUNT(*) = (SELECT COUNT(*) FROM device_terminal WHERE kind = ?)",
        )
        .bind(crate::service::device::KIND_DSF881)
        .bind(&subject_type)
        .bind(crate::service::device::KIND_DSF881)
        .fetch_all(&svc.repo.pool)
        .await
        .map_err(|e| ApiError::Database(e.to_string()))?;
        return Ok(ids.into_iter().map(|(id,)| id).collect());
    }

    let ids: Vec<(i64,)> = sqlx::query_as(&format!(
        "SELECT e.subject_id FROM device_enrollment e \
           JOIN device_roster r \
             ON r.terminal_id = e.terminal_id AND r.device_pin = e.device_pin \
          WHERE e.terminal_id = ? AND e.subject_type = ? AND {}",
        crate::repository::device_access::ROSTER_CURRENT
    ))
    .bind(terminal.id)
    .bind(&subject_type)
    .fetch_all(&svc.repo.pool)
    .await
    .map_err(|e| ApiError::Database(e.to_string()))?;

    Ok(ids.into_iter().map(|(id,)| id).collect())
}

/// Rebuilds member/staff links from the users the terminal last reported, for a
/// restore from a backup that did not carry them. Writes app records only; nothing
/// is sent to the terminal.
#[tauri::command]
pub async fn api_device_relink_all(
    svc: State<'_, ServiceContext>,
) -> Result<crate::service::device_relink::RelinkResult, ApiError> {
    crate::api::error::require_perm(&svc, "devices.configure")?;
    use crate::service::device_relink::{relink_all, RelinkError};
    let result = relink_all(&svc.repo).await.map_err(|e| match e {
        RelinkError::NotConfigured(m) => ApiError::Validation(m),
        RelinkError::Disabled => ApiError::Validation(RelinkError::Disabled.to_string()),
        RelinkError::Database(e) => ApiError::Database(e.to_string()),
    })?;
    let name = |i: &crate::service::device_relink::RelinkItem| {
        format!(
            "{} -> {}",
            i.device_pin,
            i.app_name.as_deref().or(i.device_name.as_deref()).unwrap_or("?")
        )
    };
    crate::service::audit::record(
        &svc,
        crate::service::audit::Entry {
            area: crate::service::audit::AREA_DEVICE,
            action: "update",
            entity_type: Some("device_terminal"),
            entity_id: None,
            summary: format!(
                "Relink all: linked {}, {} name mismatches, {} without a record, {} already linked elsewhere",
                result.linked.len(),
                result.name_mismatch.len(),
                result.no_record.len(),
                result.already_linked_elsewhere.len()
            ),
            detail: Some(serde_json::json!({
                "linked": result.linked.iter().map(name).collect::<Vec<_>>(),
                "name_mismatch": result.name_mismatch.iter().map(name).collect::<Vec<_>>(),
                "no_record": result.no_record.iter().map(name).collect::<Vec<_>>(),
                "already_linked_elsewhere": result.already_linked_elsewhere.iter().map(name).collect::<Vec<_>>(),
                "roster_size": result.roster_size,
                "roster_read_at": result.roster_read_at,
            })),
        },
    )
    .await;
    Ok(result)
}

/// Who may change the credentials that open the door for someone.
///
/// Enrolling a member is a front-desk job, so any signed-in account may; a staff
/// member's access also opens staff areas and feeds payroll scans, so it needs
/// `staff.manage`. Nobody may do either before signing in.
pub(crate) fn require_credential_access(svc: &ServiceContext, subject_type: &str) -> Result<(), ApiError> {
    crate::api::error::require_session(svc)?;
    if subject_type == "staff" {
        crate::api::error::require_perm(svc, "staff.manage")?;
    }
    Ok(())
}
