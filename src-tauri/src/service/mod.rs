use crate::repository::RepositoryContext;

/// Who is signed in, as the backend understands it.
///
/// Role checks used to live only in the frontend, which hid controls without stopping
/// the commands behind them: anyone able to call `invoke` could read the full
/// financial history or edit staff whatever their role. The session is held here so a
/// guard has something trustworthy to ask.
///
/// One session, not a table of them: this is a single till with one person at it, and
/// pretending otherwise would add tokens to thread through every call site without
/// making anything safer.
#[derive(Debug, Clone)]
pub struct Session {
    pub user_id: i64,
    pub username: String,
    pub role: String,
    /// Role defaults plus this person's grants and denies, read at sign-in. Only one
    /// person is signed in at a time, and an admin can't change their own, so this
    /// can't go stale under the person using it.
    pub permissions: std::collections::HashSet<String>,
}

#[derive(Clone)]
pub struct ServiceContext {
    pub repo: RepositoryContext,
    session: Arc<Mutex<Option<Session>>>,
}

impl ServiceContext {
    pub fn new(repo: RepositoryContext) -> Self {
        Self {
            repo,
            session: Arc::new(Mutex::new(None)),
        }
    }

    pub fn sign_in(&self, session: Session) {
        if let Ok(mut held) = self.session.lock() {
            *held = Some(session);
        }
    }

    pub fn sign_out(&self) {
        if let Ok(mut held) = self.session.lock() {
            *held = None;
        }
    }

    pub fn session(&self) -> Option<Session> {
        self.session.lock().ok().and_then(|held| held.clone())
    }

    /// The signed-in role, or "staff" when nobody has signed in.
    ///
    /// Failing closed matters more than being accurate here: an unauthenticated call
    /// is either the app before login or something calling in directly, and neither
    /// should be handed an administrator's reach.
    pub fn role(&self) -> String {
        self.session()
            .map(|s| s.role)
            .unwrap_or_else(|| "staff".to_string())
    }

    pub fn is_admin(&self) -> bool {
        matches!(self.role().as_str(), "admin" | "root")
    }

    /// Whether the signed-in person holds `key` (see `permissions`). Admins hold
    /// everything. With nobody signed in this answers as for a receptionist, the same
    /// fallback `role()` makes.
    pub fn has_perm(&self, key: &str) -> bool {
        if self.is_admin() {
            return true;
        }
        match self.session() {
            Some(s) => s.permissions.contains(key),
            None => permissions::role_defaults("staff").contains(key),
        }
    }

    /// The signed-in person's permissions, for the UI.
    pub fn permissions(&self) -> std::collections::HashSet<String> {
        if self.is_admin() {
            return permissions::all();
        }
        match self.session() {
            Some(s) => s.permissions,
            None => permissions::role_defaults("staff"),
        }
    }
}

pub mod analytics;
pub mod audit;
pub mod attendance;
pub mod financial;
pub mod inventory;
pub mod inventory_units;
pub mod health_metrics;
pub mod import_export;
pub mod license;
pub mod member;
pub mod member_group;
pub mod notification;
pub mod permissions;
pub mod price_history;
pub mod sms_outreach;
pub mod sms_prospects;
pub mod pin;
pub mod potential_customer;
pub mod reports;
pub mod service;
pub mod sponsored;
pub mod transaction_note;
pub mod settings;
pub mod sms;
pub mod staff;
pub mod status;
pub mod renewal;
pub mod plan_change;
pub mod sync;
pub mod user;
pub mod additional_service;
pub mod service_usage;
pub mod discount;
pub mod finance_cut;
pub mod schedule;
pub mod device;
pub mod device_audit;
pub mod freeze_rules;
pub mod dashboard;
pub mod device_diag;
pub mod device_watchdog;
pub mod device_log;
pub mod device_policy;
pub mod device_protocol;
pub mod device_sync;
pub mod device_relink;
pub mod device_push;
pub mod dsf881;
pub mod dsf881_terminals;
pub mod dsf881_sync;
pub mod dsf881_audit;
pub mod payroll;
pub mod online_payment;

use crate::logging::ErrorContext;
use base64::Engine;
use once_cell::sync::OnceCell;
use std::sync::{Arc, Mutex};
use std::{
    io::{BufRead, BufReader, Write},
    process::{Command, Stdio},
    thread,
};
use tauri::{AppHandle, Emitter, Manager};

#[cfg(windows)]
use std::os::windows::process::CommandExt;

// Helper function to create a hidden command on Windows
fn create_hidden_command<S: AsRef<std::ffi::OsStr>>(program: S) -> Command {
    let mut cmd = Command::new(program);
    #[cfg(windows)]
    {
        // CREATE_NO_WINDOW flag to prevent showing console window
        cmd.creation_flags(0x08000000);
    }
    cmd
}

#[derive(Clone)]
pub struct FingerprintManagerHandle;

pub(crate) static FP_STDIN: OnceCell<Arc<Mutex<Option<std::process::ChildStdin>>>> =
    OnceCell::new();
// Cache the last known fingerprint status payload so the UI can fetch it after mounting
pub(crate) static LAST_FP_STATUS: OnceCell<Arc<Mutex<Option<serde_json::Value>>>> = OnceCell::new();
// Store sidecar child process for cleanup on app exit
pub(crate) static SIDECAR_CHILD: OnceCell<Arc<Mutex<Option<std::process::Child>>>> =
    OnceCell::new();

impl FingerprintManagerHandle {
    pub async fn spawn_and_load_templates(app: &AppHandle, repo: &RepositoryContext) {
        // Try typical dev-mode locations first, then resources.
        // 1) Current working dir when running tauri dev (sidecar compiled alongside main crate):
        let mut proc = create_hidden_command("fingerprint_sidecar.exe")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn();
        if proc.is_err() {
            // 2) src-tauri/target/debug (common during local development)
            if let Ok(debug_path) = app.path().resource_dir() {
                let candidate = debug_path.join("..\\..\\target\\debug\\fingerprint_sidecar.exe");
                if candidate.exists() {
                    proc = create_hidden_command(candidate)
                        .stdin(Stdio::piped())
                        .stdout(Stdio::piped())
                        .spawn();
                }
            }
        }
        if proc.is_err() {
            // 2b) Next to the running executable (development runs)
            if let Ok(exec_dir) = std::env::current_exe().and_then(|p| {
                p.parent()
                    .map(|d| d.to_path_buf())
                    .ok_or(std::io::Error::new(std::io::ErrorKind::Other, "no exe dir"))
            }) {
                let candidate = exec_dir.join("fingerprint_sidecar.exe");
                if candidate.exists() {
                    proc = create_hidden_command(candidate)
                        .stdin(Stdio::piped())
                        .stdout(Stdio::piped())
                        .spawn();
                }
            }
        }
        if proc.is_err() {
            // 3) Resources directory inside packaged app
            if let Some(bin_path) = app
                .path()
                .resolve(
                    "fingerprint_sidecar.exe",
                    tauri::path::BaseDirectory::Resource,
                )
                .ok()
            {
                proc = create_hidden_command(bin_path)
                    .stdin(Stdio::piped())
                    .stdout(Stdio::piped())
                    .spawn();
            }
        }
        if proc.is_err() {
            // 4) As a last resort in dev, try `cargo run --bin fingerprint_sidecar -q` from crate root
            if cfg!(debug_assertions) {
                if let Ok(exec_dir) = std::env::current_exe().and_then(|p| {
                    p.parent()
                        .map(|d| d.to_path_buf())
                        .ok_or(std::io::Error::new(std::io::ErrorKind::Other, "no exe dir"))
                }) {
                    let crate_root = exec_dir.join("..\\..\\");
                    if crate_root.join("Cargo.toml").exists() {
                        proc = create_hidden_command("cargo")
                            .arg("run")
                            .arg("--bin")
                            .arg("fingerprint_sidecar")
                            .arg("-q")
                            .current_dir(crate_root)
                            .stdin(Stdio::piped())
                            .stdout(Stdio::piped())
                            .spawn();
                    }
                }
            }
        }
        let mut child = match proc {
            Ok(c) => c,
            Err(e) => {
                let error_ctx = ErrorContext::new("fingerprint_sidecar", "spawn_failed").with_data(
                    serde_json::json!({
                        "error_kind": format!("{:?}", e.kind()),
                        "error_message": e.to_string()
                    }),
                );
                crate::log_fingerprint_error!(error_ctx, e, "Failed to spawn fingerprint sidecar");

                let error_msg = match e.kind() {
                    std::io::ErrorKind::NotFound => {
                        "Fingerprint scanner driver not found. Please install the scanner driver."
                            .to_string()
                    }
                    std::io::ErrorKind::PermissionDenied => {
                        "Permission denied. Please run as administrator.".to_string()
                    }
                    _ => format!("Failed to start fingerprint scanner: {}", e),
                };
                let _ = app.emit("fingerprint:error", error_msg);
                return;
            }
        };

        // Load member and staff templates, merge with kind for Option B
        let member_rows = match crate::repository::member::list_active_member_templates(&repo.pool)
            .await
        {
            Ok(r) => r,
            Err(e) => {
                let error_ctx = ErrorContext::new("fingerprint_sidecar", "templates_load_failed")
                    .with_data(serde_json::json!({"error": e.to_string()}));
                crate::log_database_error!(error_ctx, e, "Failed to load member templates");
                vec![]
            }
        };
        let staff_rows = match crate::repository::staff::list_staff_templates(&repo.pool).await {
            Ok(r) => r,
            Err(e) => {
                log::warn!("Failed to load staff templates: {}", e);
                vec![]
            }
        };
        let mut all_items: Vec<serde_json::Value> =
            Vec::with_capacity(member_rows.len() + staff_rows.len());
        for r in &member_rows {
            let b64 = base64::engine::general_purpose::STANDARD.encode(&r.fingerprint_template);
            all_items.push(serde_json::json!({"id": r.id, "kind": "member", "template": b64}));
        }
        for r in &staff_rows {
            let b64 = base64::engine::general_purpose::STANDARD.encode(&r.fingerprint_template);
            all_items.push(serde_json::json!({"id": r.id, "kind": "staff", "template": b64}));
        }
        let success_ctx = ErrorContext::new("fingerprint_sidecar", "templates_loaded")
            .with_data(serde_json::json!({"member_count": member_rows.len(), "staff_count": staff_rows.len(), "total": all_items.len()}));
        crate::log_operation_info!(success_ctx, "Loaded fingerprint templates for device");

        let mut stdin = child.stdin.take();
        if let Some(mut sin) = stdin.take() {
            let template_count = all_items.len();
            let msg = serde_json::json!({"type":"reload","items": all_items});
            let line = serde_json::to_string(&msg).unwrap();

            let reload_ctx = ErrorContext::new("fingerprint_sidecar", "template_reload_send")
                .with_data(serde_json::json!({
                    "template_count": template_count
                }));
            crate::log_operation_info!(reload_ctx, "Sending all templates to sidecar");

            if let Err(e) = writeln!(sin, "{}", line) {
                let error_ctx =
                    ErrorContext::new("fingerprint_sidecar", "template_reload_send_failed")
                        .with_data(serde_json::json!({
                            "error": e.to_string()
                        }));
                crate::log_fingerprint_error!(error_ctx, e, "Failed to send templates to sidecar");
            }
            // Initialize or update the global FP_STDIN handle
            if let Some(cell) = FP_STDIN.get() {
                if let Ok(mut guard) = cell.lock() {
                    *guard = Some(sin);
                } else {
                    log::error!("Failed to lock FP_STDIN to update stdin handle");
                }
            } else {
                let _ = FP_STDIN.set(Arc::new(Mutex::new(Some(sin))));
            }
        } else {
            log::error!("Failed to get stdin for fingerprint sidecar");
        }

        // Read stdout lines and handle matches → attendance check-in → emit to UI
        if let Some(out) = child.stdout.take() {
            let app_for_emit = app.clone();
            let repo_for_checkin = repo.clone();
            thread::spawn(move || {
                log::info!("Starting fingerprint sidecar stdout reader thread");
                let reader = BufReader::new(out);
                for line_res in reader.lines() {
                    let Ok(line) = line_res else {
                        log::error!("Failed to read line from sidecar stdout");
                        break;
                    };
                    if line.trim().is_empty() {
                        continue;
                    }

                    log::debug!("Received from sidecar: {}", line);

                    let parsed: serde_json::Value = match serde_json::from_str(&line) {
                        Ok(v) => v,
                        Err(e) => {
                            log::error!("Failed to parse sidecar JSON: {} - Line: {}", e, line);
                            continue;
                        }
                    };

                    match parsed.get("type").and_then(|t| t.as_str()) {
                        Some("match") => {
                            let kind = parsed
                                .get("kind")
                                .and_then(|k| k.as_str())
                                .unwrap_or("member");
                            let fid = parsed.get("id").and_then(|v| v.as_u64()).or_else(|| {
                                parsed.get("id").and_then(|v| v.as_i64().map(|i| i as u64))
                            });
                            if let Some(id) = fid {
                                let score =
                                    parsed.get("score").and_then(|v| v.as_u64()).unwrap_or(0);
                                let match_ctx = ErrorContext::new(
                                    "fingerprint_sidecar",
                                    "fingerprint_match",
                                )
                                .with_data(
                                    serde_json::json!({"kind": kind, "id": id, "score": score}),
                                );
                                crate::log_operation_info!(match_ctx, "Fingerprint match detected");

                                let app_emit = app_for_emit.clone();
                                let repo_ctx = repo_for_checkin.clone();
                                let id_i64 = id as i64;

                                if kind == "staff" {
                                    tauri::async_runtime::spawn(async move {
                                        let res = crate::service::staff::record_staff_scan(
                                            &repo_ctx, id_i64,
                                        )
                                        .await;
                                        match res {
                                            Ok(dto) => {
                                                let unified = serde_json::json!({
                                                    "subject_type": "staff",
                                                    "staff_id": dto.staff_id,
                                                    "scanned_at": dto.scanned_at.to_rfc3339(),
                                                    "member_id": 0,
                                                    "full_name": dto.full_name,
                                                    // Lateness labels a recorded visit
                                                    // rather than discarding it.
                                                    "status": if dto.late { "late" } else { "staff" },
                                                    "late": dto.late,
                                                    "expected_by": dto.expected_by,
                                                    "days_left": 0,
                                                    "checked_in_today": false,
                                                    "was_recorded_now": true,
                                                    "message": dto.message
                                                });
                                                let _ = app_emit.emit("attendance:result", unified);
                                            }
                                            Err(e) => {
                                                let error_dto = serde_json::json!({
                                                    "subject_type": "staff",
                                                    "staff_id": id_i64,
                                                    "member_id": 0,
                                                    "full_name": "",
                                                    "status": "error",
                                                    "days_left": 0,
                                                    "checked_in_today": false,
                                                    "was_recorded_now": false,
                                                    "message": format!("Staff check-in failed: {}", e)
                                                });
                                                let _ =
                                                    app_emit.emit("attendance:result", error_dto);
                                            }
                                        }
                                    });
                                } else {
                                    tauri::async_runtime::spawn(async move {
                                        let res =
                                            crate::service::attendance::check_in_by_member_id(
                                                &repo_ctx,
                                                Some(&app_emit),
                                                id_i64,
                                            )
                                            .await;
                                        match res {
                                            Ok(dto) => {
                                                let mut payload =
                                                    serde_json::to_value(&dto).unwrap_or_default();
                                                payload["subject_type"] =
                                                    serde_json::json!("member");
                                                let _ = app_emit.emit("attendance:result", payload);
                                            }
                                            Err(e) => {
                                                let error_ctx = ErrorContext::new("attendance", "check_in_failed")
                                                    .with_member_id(id_i64)
                                                    .with_data(serde_json::json!({"error": e.to_string(), "score": score}));
                                                crate::log_business_error!(error_ctx, e, "Attendance check-in failed after fingerprint match");
                                                let error_dto = serde_json::json!({
                                                    "member_id": id,
                                                    "full_name": "",
                                                    "status": "error",
                                                    "days_left": 0,
                                                    "checked_in_today": false,
                                                    "was_recorded_now": false,
                                                    "message": format!("Check-in failed: {}", e)
                                                });
                                                let _ =
                                                    app_emit.emit("attendance:result", error_dto);
                                            }
                                        }
                                    });
                                }
                            }
                        }
                        Some("nomatch") => {
                            // Emit a failure-like attendance result so UI shows feedback
                            log::info!("No fingerprint match found");
                            let dto = serde_json::json!({
                                "member_id": 0,
                                "full_name": "",
                                "status": "nomatch",
                                "days_left": 0,
                                "checked_in_today": false,
                                "was_recorded_now": false,
                                "message": "Fingerprint not recognized"
                            });
                            let _ = app_for_emit.emit("attendance:result", dto);
                        }
                        Some("progress") => {
                            let _ = app_for_emit.emit("fingerprint:progress", parsed);
                        }
                        Some("health") => {
                            let _ = app_for_emit.emit("fingerprint:health", parsed);
                        }
                        Some("enroll_result") => {
                            let quality =
                                parsed.get("quality").and_then(|v| v.as_u64()).unwrap_or(0);
                            log::info!(
                                "Fingerprint enrollment result received with quality: {}",
                                quality
                            );
                            // Forward to UI so MemberModal can consume it
                            let _ = app_for_emit.emit("fingerprint:enroll_result", parsed);
                        }
                        Some("enroll_error") => {
                            let _ = app_for_emit.emit("fingerprint:enroll_error", parsed);
                        }
                        Some("enroll_progress") => {
                            let _ = app_for_emit.emit("fingerprint:enroll_progress", parsed);
                        }
                        Some("ready") => {
                            let mode = parsed
                                .get("mode")
                                .and_then(|m| m.as_str())
                                .unwrap_or("unknown");
                            log::info!("Fingerprint sidecar ready in {} mode", mode);
                            // cache last status
                            let cell = LAST_FP_STATUS.get_or_init(|| Arc::new(Mutex::new(None)));
                            if let Ok(mut guard) = cell.lock() {
                                *guard = Some(parsed.clone());
                            }
                            let _ = app_for_emit.emit("fingerprint:ready", parsed);
                        }
                        Some("error") => {
                            let message = parsed
                                .get("message")
                                .and_then(|m| m.as_str())
                                .unwrap_or("unknown error");
                            log::warn!("Fingerprint sidecar error: {}", message);
                            let _ = app_for_emit.emit("fingerprint:error", message);
                        }
                        Some("reloaded") => {
                            let loaded_count = parsed
                                .get("loaded_count")
                                .and_then(|v| v.as_u64())
                                .unwrap_or(0);
                            log::info!(
                                "Fingerprint templates reloaded in device: {} templates",
                                loaded_count
                            );
                            let _ = app_for_emit.emit(
                                "fingerprint:reloaded",
                                serde_json::json!({"loaded_count": loaded_count}),
                            );
                        }
                        Some("no_device") => {
                            log::info!("No device found, waiting for retry");
                            let _ = app_for_emit.emit("fingerprint:no_device", parsed);
                        }
                        Some("checking_device") => {
                            log::info!("Checking for device...");
                            let _ = app_for_emit.emit("fingerprint:checking_device", parsed);
                        }
                        Some("scanning_changed") => {
                            log::info!("Scanning status changed");
                            let _ = app_for_emit.emit("fingerprint:scanning_changed", parsed);
                        }

                        Some(other) => {
                            log::debug!("Unhandled sidecar message type: {}", other);
                        }
                        None => {
                            log::debug!("Sidecar message without type field: {}", line);
                        }
                    }
                }
                log::info!("Fingerprint sidecar stdout reader thread ended");
                // When the reader thread ends (sidecar terminated), emit a no_device status
                let _ = app_for_emit.emit(
                    "fingerprint:no_device",
                    serde_json::json!({
                        "type": "no_device",
                        "message": "Scanner disconnected. Please connect and press Retry.",
                        "retryable": true
                    }),
                );
            });
        }

        // Store child process handle for cleanup on app exit.
        // If an old child exists, terminate it to avoid multiple instances.
        if let Some(child_arc) = SIDECAR_CHILD.get() {
            if let Ok(mut guard) = child_arc.lock() {
                if let Some(mut old_child) = guard.take() {
                    log::info!("Killing previous fingerprint sidecar before replacing");
                    let _ = old_child.kill();
                    let _ = old_child.wait();
                }
                *guard = Some(child);
            }
        } else {
            let _ = SIDECAR_CHILD.set(Arc::new(Mutex::new(Some(child))));
        }

        // Removed test emission to avoid false readiness signals
    }

    /// Sends one line to the reader helper, if it is running.
    fn send_to_reader(msg: serde_json::Value) {
        if let Some(stdin_arc) = FP_STDIN.get() {
            if let Some(ref mut sin) = *stdin_arc.lock().unwrap() {
                let _ = writeln!(sin, "{}", serde_json::to_string(&msg).unwrap());
            }
        }
    }

    /// Stores or replaces one person's fingerprint in the reader. `kind` is "member" or
    /// "staff": the two are numbered separately, and the helper keeps each in its slot.
    pub fn put_template(kind: &str, id: i64, template: &[u8]) {
        let b64 = base64::engine::general_purpose::STANDARD.encode(template);
        Self::send_to_reader(serde_json::json!({
            "type": "update_template",
            "kind": kind,
            "id": id,
            "template": b64
        }));
    }

    /// Removes one person's fingerprint from the reader.
    pub fn remove_template(kind: &str, id: i64) {
        Self::send_to_reader(serde_json::json!({"type": "delete", "kind": kind, "id": id}));
    }

    pub fn add_single_template(member_id: i64, template: &[u8]) {
        Self::put_template("member", member_id, template);
    }

    pub fn update_single_template(member_id: i64, template: &[u8]) {
        Self::put_template("member", member_id, template);
    }

    pub fn delete_single_template(member_id: i64) {
        Self::remove_template("member", member_id);
    }

    // Keep the old function for backward compatibility, but make it use update_template
    pub fn reload_single_template(member_id: i64, template: Option<&[u8]>) {
        if let Some(tpl) = template {
            Self::update_single_template(member_id, tpl);
        } else {
            Self::delete_single_template(member_id);
        }
    }

    pub fn request_enroll() -> bool {
        if let Some(stdin_arc) = FP_STDIN.get() {
            if let Some(ref mut opt) = *stdin_arc.lock().unwrap() {
                let msg = serde_json::json!({"type":"enroll","id": 1});
                log::info!("Requesting fingerprint enrollment");
                match writeln!(opt, "{}", serde_json::to_string(&msg).unwrap()) {
                    Ok(_) => {
                        log::debug!("Enrollment request sent to sidecar");
                        return true;
                    }
                    Err(e) => {
                        log::error!("Failed to send enrollment request to sidecar: {:?}", e);
                    }
                }
            } else {
                log::error!("Fingerprint sidecar stdin not available for enrollment");
            }
        } else {
            log::error!("Fingerprint sidecar not initialized for enrollment");
        }
        false
    }

    pub fn cleanup_sidecar() {
        if let Some(child_arc) = SIDECAR_CHILD.get() {
            if let Ok(mut guard) = child_arc.lock() {
                if let Some(mut child) = guard.take() {
                    log::info!("Terminating fingerprint sidecar process");
                    let _ = child.kill();
                    let _ = child.wait();
                }
            }
        }
    }
}
