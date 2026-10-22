//! Notices when the terminal goes quiet, and when it comes back.
//!
//! Everything else about connection state is passive display: `last_seen_at` is
//! written on every request and two screens render it. Nobody is *told*. If the
//! terminal dies overnight, the first sign is a member being unable to enrol the
//! next morning.
//!
//! The stakes are specific. A disconnected terminal is not an emergency — it keeps
//! deciding entry on its own and buffers scans for replay — but roster changes stop
//! landing. Deactivate a member while it is offline and the app will happily report
//! success while they keep walking in. Silent divergence with false confidence is
//! the failure worth alarming on.

use crate::repository::RepositoryContext;
use crate::service::device_log;
use once_cell::sync::Lazy;
use std::sync::Mutex;
use std::time::Duration;
use tauri::{AppHandle, Emitter};

/// How often to look. Cheap (one row read), and it bounds how late the header flag
/// can be: the terminal counts as gone after `CONNECTED_WINDOW_SECS` of silence, and
/// the screens hear about it at most this much later.
const CHECK_INTERVAL: Duration = Duration::from_secs(5);

/// Last state we reported, so a transition is announced once rather than every check.
static LAST_REPORTED_ONLINE: Lazy<Mutex<Option<bool>>> = Lazy::new(|| Mutex::new(None));

pub fn start(app: &AppHandle, repo: &RepositoryContext) {
    let app = app.clone();
    let repo = repo.clone();

    tauri::async_runtime::spawn(async move {
        loop {
            tokio::time::sleep(CHECK_INTERVAL).await;
            check_once(&app, &repo).await;
        }
    });
}

async fn check_once(app: &AppHandle, repo: &RepositoryContext) {
    let Ok(Some(terminal)) = crate::repository::device::get_primary(&repo.pool).await else {
        return;
    };
    if terminal.enabled == 0 || terminal.kind != crate::service::device::KIND_SENSEFACE_7A {
        return;
    }

    let online = crate::service::device::is_connected(terminal.last_seen_at);

    let previous = match LAST_REPORTED_ONLINE.lock() {
        Ok(mut guard) => {
            let previous = *guard;
            *guard = Some(online);
            previous
        }
        Err(_) => return,
    };

    // Nothing to announce on the first pass or while the state is unchanged. A
    // terminal that has never connected is not "lost" — it was never found.
    match (previous, online) {
        (Some(true), false) => {
            let since = terminal
                .last_seen_at
                .map(|d| d.with_timezone(&chrono::Local).format("%H:%M").to_string())
                .unwrap_or_else(|| "an unknown time".to_string());

            device_log::error(format!(
                "Terminal '{}' has gone quiet since {}. Members can still get in and scans are \
                 being stored on the device, but changes made here will not reach it until it \
                 reconnects.",
                terminal.name, since
            ));

            let _ = app.emit(
                "device:offline",
                serde_json::json!({
                    "terminal_id": terminal.id,
                    "name": terminal.name,
                    "last_seen_at": terminal.last_seen_at.map(|d| d.to_rfc3339()),
                }),
            );

            // No bell notification: the "Device offline" flag in the header shows the
            // live state on every screen and clears itself on reconnect, which a
            // stored notification cannot do.
        }
        (Some(false), true) => {
            device_log::info(format!(
                "Terminal '{}' is back. Queued changes will be delivered now.",
                terminal.name
            ));
            let _ = app.emit(
                "device:online",
                serde_json::json!({ "terminal_id": terminal.id, "name": terminal.name }),
            );
        }
        _ => {}
    }
}

#[cfg(test)]
pub fn reset_for_test() {
    if let Ok(mut guard) = LAST_REPORTED_ONLINE.lock() {
        *guard = None;
    }
}
