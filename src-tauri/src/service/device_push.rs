//! Embedded ZKTeco PUSH/ADMS server.
//!
//! The terminal is the client here: it dials in to this port, uploads scans, and
//! polls for commands. Runs on its own blocking thread, mirroring how the
//! fingerprint sidecar reader already works, so it needs no async runtime of its own.
//!
//! A scan that reaches [`handle_attlog`] takes the same path an existing fingerprint
//! match takes — `check_in_by_member_id` / `record_staff_scan`, then an
//! `attendance:result` event — so the attendance page, sounds, and history are
//! unchanged by the move to a networked terminal.

use crate::repository::device_access;
use crate::repository::RepositoryContext;
use crate::service::device_log;
use crate::service::device_protocol as proto;
use chrono::{DateTime, NaiveDateTime, TimeZone, Utc};
use once_cell::sync::OnceCell;
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use tauri::{AppHandle, Emitter};

static SERVER_PORT: OnceCell<Arc<Mutex<Option<u16>>>> = OnceCell::new();

/// Until when an unpaired terminal may be adopted.
///
/// Adopting whichever device called in first let anyone on the LAN become the door
/// terminal by sending any serial number. Pairing now has to be opened from
/// Settings, or the serial typed in there.
static PAIRING_UNTIL: Mutex<Option<std::time::Instant>> = Mutex::new(None);

/// How long the Settings button leaves pairing open.
pub const PAIRING_WINDOW_SECS: u64 = 300;

/// Lets the next unknown terminal that calls in be adopted, for `PAIRING_WINDOW_SECS`.
pub fn open_pairing() {
    if let Ok(mut until) = PAIRING_UNTIL.lock() {
        *until = Some(std::time::Instant::now() + std::time::Duration::from_secs(PAIRING_WINDOW_SECS));
    }
    device_log::info(format!(
        "Pairing open for {} minutes: the next terminal that connects will be adopted",
        PAIRING_WINDOW_SECS / 60
    ));
}

/// True while pairing is open; `consume` closes it, so one press adopts one device.
fn pairing_open(consume: bool) -> bool {
    let Ok(mut until) = PAIRING_UNTIL.lock() else { return false };
    let open = until.map_or(false, |t| std::time::Instant::now() < t);
    if consume || !open {
        *until = None;
    }
    open
}

/// Requests whose body is still being read at once. A slow client now holds only
/// its own thread, and this caps how many of those can pile up.
const MAX_IN_FLIGHT: usize = 32;

/// Scans older than this are treated as a replayed backlog rather than someone
/// standing at the door: recorded with their true timestamp, but not announced to
/// the UI. Without this, reconnecting after a weekend fires hundreds of toasts.
const LIVE_SCAN_WINDOW_SECONDS: i64 = 120;

/// How far each terminal's clock sits from ours, in seconds (device minus us).
///
/// A terminal whose RTC has drifted still reports scans the instant they happen, so
/// comparing its timestamps against our clock misjudges live scans as backlog — and
/// a backlogged scan is recorded silently, which is how a drifting clock came to
/// empty the live attendance feed while rows kept landing in the day's list.
static CLOCK_OFFSET: OnceCell<Arc<Mutex<HashMap<i64, i64>>>> = OnceCell::new();

fn clock_offsets() -> Arc<Mutex<HashMap<i64, i64>>> {
    CLOCK_OFFSET
        .get_or_init(|| Arc::new(Mutex::new(HashMap::new())))
        .clone()
}

/// Learns the terminal's clock offset from a timestamp it just sent as "now".
fn note_clock_offset(terminal_id: i64, device_now: DateTime<Utc>) {
    let offset = device_now.signed_duration_since(Utc::now()).num_seconds();
    let previous = clock_offsets()
        .lock()
        .ok()
        .and_then(|map| map.get(&terminal_id).copied());
    if let Ok(mut map) = clock_offsets().lock() {
        map.insert(terminal_id, offset);
    }

    // Worth saying out loud once: the terminal enforces validity windows on this
    // clock, so a drifting one admits expired members or locks out paying ones.
    // Only on a meaningful change, or every scan would repeat it.
    if offset.abs() > LIVE_SCAN_WINDOW_SECONDS
        && previous.map_or(true, |p| (p - offset).abs() > 60)
    {
        device_log::warn(format!(
            "Terminal clock is {} minutes {} this computer; sync the time from Settings",
            offset.abs() / 60,
            if offset > 0 { "ahead of" } else { "behind" }
        ));
    }
}

/// Did this event happen just now, as the terminal itself reckons time?
///
/// Falls back to a straight comparison until the terminal has announced its clock,
/// which keeps behaviour unchanged on firmware that never sends `rtstate`.
fn is_recent(terminal_id: i64, occurred_at: DateTime<Utc>) -> bool {
    let offset = clock_offsets()
        .lock()
        .ok()
        .and_then(|map| map.get(&terminal_id).copied())
        .unwrap_or(0);
    let corrected = occurred_at - chrono::Duration::seconds(offset);
    Utc::now().signed_duration_since(corrected).num_seconds().abs() <= LIVE_SCAN_WINDOW_SECONDS
}

/// What the terminal expects for a request it has nothing more to say about.
const OK_RESPONSE: &str = "OK\n";

/// Starts the PUSH listener if it is not already running on this port.
///
/// Returns immediately; the listener lives on a detached thread for the life of
/// the process. Restarting on a new port requires an app restart, which is
/// acceptable for a setting that changes approximately never.
pub fn start(app: &AppHandle, repo: &RepositoryContext, port: u16) {
    let cell = SERVER_PORT.get_or_init(|| Arc::new(Mutex::new(None)));
    {
        let mut guard = match cell.lock() {
            Ok(g) => g,
            Err(_) => {
                log::error!("PUSH server state lock poisoned");
                return;
            }
        };
        if let Some(existing) = *guard {
            if existing == port {
                return;
            }
            log::warn!(
                "PUSH server already listening on {}; restart the app to move it to {}",
                existing,
                port
            );
            return;
        }
        *guard = Some(port);
    }

    let app = app.clone();
    let repo = repo.clone();
    std::thread::spawn(move || {
        let addr = format!("0.0.0.0:{}", port);
        let server = match tiny_http::Server::http(&addr) {
            Ok(s) => s,
            Err(e) => {
                device_log::error(format!("Could not listen on {} - {}. Another program may be using the port, or Windows Firewall is blocking it.", addr, e));
                let _ = app.emit(
                    "device:error",
                    serde_json::json!({
                        "message": format!("Could not listen on port {}: {}", port, e)
                    }),
                );
                if let Ok(mut guard) = SERVER_PORT.get().unwrap().lock() {
                    *guard = None;
                }
                return;
            }
        };
        device_log::info(format!("Listening on {} - waiting for the terminal to connect. Set the device cloud server address to this PC and the port to {}.", addr, port));

        // tiny_http sets no socket timeouts, so a client that sends its body slowly
        // used to stall every terminal behind it. Each request's body is now read on
        // its own thread; handling still happens one request at a time, as before.
        let handling = Arc::new(Mutex::new(()));
        let in_flight = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        for mut request in server.incoming_requests() {
            use std::sync::atomic::Ordering;
            if in_flight.fetch_add(1, Ordering::SeqCst) >= MAX_IN_FLIGHT {
                in_flight.fetch_sub(1, Ordering::SeqCst);
                let _ = request.respond(tiny_http::Response::empty(503));
                continue;
            }
            let (app, repo, handling, in_flight) =
                (app.clone(), repo.clone(), handling.clone(), in_flight.clone());
            std::thread::spawn(move || {
                let url = request.url().to_string();
                let method = request.method().as_str().to_string();

                let mut body = String::new();
                if method == "POST" {
                    use std::io::Read;
                    // Terminals upload in modest batches; the cap stops a malformed
                    // Content-Length from exhausting memory.
                    let mut limited = request.as_reader().take(8 * 1024 * 1024);
                    if let Err(e) = limited.read_to_string(&mut body) {
                        log::warn!("PUSH: failed to read request body: {}", e);
                    }
                }

                let response_text = {
                    let _one_at_a_time = handling.lock().unwrap_or_else(|e| e.into_inner());
                    handle_request(&app, &repo, &method, &url, &body)
                };
                let response = tiny_http::Response::from_string(response_text).with_header(
                    tiny_http::Header::from_bytes(&b"Content-Type"[..], &b"text/plain"[..]).unwrap(),
                );
                if let Err(e) = request.respond(response) {
                    log::warn!("PUSH: failed to respond: {}", e);
                }
                in_flight.fetch_sub(1, Ordering::SeqCst);
            });
        }
    });
}

pub fn listening_port() -> Option<u16> {
    SERVER_PORT.get().and_then(|c| c.lock().ok()).and_then(|g| *g)
}

fn query_param(url: &str, key: &str) -> Option<String> {
    let query = url.split_once('?')?.1;
    for pair in query.split('&') {
        let (k, v) = pair.split_once('=').unwrap_or((pair, ""));
        if k.eq_ignore_ascii_case(key) {
            return Some(urlencoding::decode(v).map(|c| c.into_owned()).unwrap_or_else(|_| v.to_string()));
        }
    }
    None
}

fn path_of(url: &str) -> &str {
    url.split('?').next().unwrap_or(url)
}

fn handle_request(
    app: &AppHandle,
    repo: &RepositoryContext,
    method: &str,
    url: &str,
    body: &str,
) -> String {
    let path = path_of(url);
    let serial = query_param(url, "SN").unwrap_or_default();

    // Keepalives and empty command polls are pure heartbeat. At a two-second poll
    // they would bury every real event, so they are collapsed into one periodic
    // line rather than logged individually.
    let is_heartbeat = path == "/iclock/ping"
        || path == "/iclock/rtdata"
        || (path == "/iclock/getrequest" && method == "GET");

    if is_heartbeat {
        device_log::heartbeat(format!(
            "Terminal polling (SN={})",
            if serial.is_empty() { "none" } else { serial.as_str() }
        ));
    } else {
        // The whole URL, query string included. `table`, `pushver`, `DeviceType` and
        // the rest are how the firmware announces what it speaks, and logging only
        // the path threw that away.
        device_log::info(format!(
            "{} {} ({} bytes){}",
            method,
            url,
            body.len(),
            if body.trim().is_empty() {
                String::new()
            } else {
                format!(" | {}", crate::service::device_diag::preview(body.as_bytes()))
            }
        ));
    }

    match (method, path) {
        ("GET", "/iclock/cdata") => handle_handshake(app, repo, &serial, url),
        ("POST", "/iclock/cdata") => {
            // Access-control firmware labels uploads with "type=", attendance
            // firmware with "table=". Reading only one silently discarded every
            // enrolment template this device sent back.
            let kind = query_param(url, "table")
                .filter(|v| !v.is_empty())
                .or_else(|| query_param(url, "type"))
                .unwrap_or_default();
            handle_cdata_upload(app, repo, &serial, &kind, body)
        }
        // A CHECK answers here, not on /iclock/cdata: the terminal returns its tables
        // page by page on a separate endpoint. Leaving this unrouted meant the roster
        // it sent was discarded, and every member it had just listed was then reported
        // as "missing from the terminal".
        ("POST", "/iclock/querydata") | ("GET", "/iclock/querydata") => {
            let kind = query_param(url, "tablename")
                .filter(|v| !v.is_empty())
                .or_else(|| query_param(url, "table"))
                .unwrap_or_default();
            handle_querydata(app, repo, &serial, &kind, body)
        }
        ("GET", "/iclock/getrequest") => handle_getrequest(app, repo, &serial),
        ("POST", "/iclock/devicecmd") => handle_devicecmd(app, repo, &serial, body),
        // The device polls these constantly; answering plainly stops it retrying.
        ("GET", "/iclock/ping") => OK_RESPONSE.to_string(),
        ("GET", "/iclock/rtdata") | ("POST", "/iclock/rtdata") => OK_RESPONSE.to_string(),
        ("POST", "/iclock/registry") | ("GET", "/iclock/registry") => {
            handle_registry(repo, &serial, body);
            "RegistryCode=ok\n".to_string()
        }
        _ => "OK\n".to_string(),
    }
}

/// Resolves the configured terminal for an incoming serial.
///
/// A blank stored serial means the terminal has not been paired yet. A device that
/// calls in then is adopted only while pairing is open (see `open_pairing`), and its
/// serial recorded. Once a serial is stored, a different device is ignored —
/// otherwise a neighbouring gym's terminal, or anything on the LAN sending a made-up
/// serial, could enrol itself into the door roster.
fn resolve_terminal(
    repo: &RepositoryContext,
    serial: &str,
) -> Option<crate::repository::device::DeviceTerminalRecord> {
    let result: Result<Option<_>, sqlx::Error> = tauri::async_runtime::block_on(async {
        let Some(terminal) = crate::repository::device::get_primary(&repo.pool).await? else {
            return Ok(None);
        };
        if terminal.enabled == 0 {
            return Ok(None);
        }
        match terminal.serial_number.as_deref().map(str::trim) {
            Some(stored) if !stored.is_empty() => {
                if stored == serial {
                    crate::repository::device::mark_seen(&repo.pool, terminal.id).await?;
                    Ok(Some(terminal))
                } else {
                    log::warn!(
                        "PUSH: ignoring device SN={} (terminal is paired to {})",
                        serial,
                        stored
                    );
                    Ok(None)
                }
            }
            _ if !serial.is_empty() && !pairing_open(false) => {
                device_log::heartbeat(format!(
                    "Device SN={} is calling in but no terminal is paired. Press \"Pair terminal\" \
                     in Settings → Access Device, or type its serial number there.",
                    serial
                ));
                Ok(None)
            }
            _ if !serial.is_empty() => {
                pairing_open(true);
                device_log::info(format!("Adopted device SN={} as the primary terminal", serial));
                sqlx::query(
                    "UPDATE device_terminal SET serial_number = ?, updated_at = CURRENT_TIMESTAMP \
                     WHERE id = ?",
                )
                .bind(serial)
                .bind(terminal.id)
                .execute(&repo.pool)
                .await?;
                crate::repository::device::mark_seen(&repo.pool, terminal.id).await?;
                crate::repository::device::get_by_id(&repo.pool, terminal.id).await
            }
            _ => Ok(None),
        }
    });

    match result {
        Ok(t) => t,
        Err(e) => {
            log::error!("PUSH: failed to resolve terminal: {}", e);
            None
        }
    }
}

fn handle_handshake(
    app: &AppHandle,
    repo: &RepositoryContext,
    serial: &str,
    raw_url: &str,
) -> String {
    // The handshake query string carries the device's own protocol version and
    // capabilities (pushver, DeviceType, options). Discarding it left us guessing at
    // which command vocabulary the firmware speaks — and a device that accepts
    // ENROLL_BIO while rejecting every DATA command is exactly a version mismatch.
    device_log::info(format!("Handshake request: {}", raw_url));

    let Some(terminal) = resolve_terminal(repo, serial) else {
        return "OK\n".to_string();
    };

    let _ = app.emit(
        "device:online",
        serde_json::json!({ "serial": serial, "terminal_id": terminal.id }),
    );
    device_log::info(format!("Handshake complete with SN={} - terminal is connected", serial));

    // Ethiopia is UTC+3; derive from the local offset so the device clock matches
    // the times this app records.
    let tz_hours = chrono::Local::now().offset().local_minus_utc() / 3600;
    proto::handshake_body(serial, tz_hours, "0", "0")
}

fn handle_cdata_upload(
    app: &AppHandle,
    repo: &RepositoryContext,
    serial: &str,
    table: &str,
    body: &str,
) -> String {
    let Some(terminal) = resolve_terminal(repo, serial) else {
        return "OK\n".to_string();
    };

    // Access-control firmware reports scans in real time as `rtlog` rather than as
    // ATTLOG batches. Without this, nobody's entry was ever recorded as attendance.
    // The terminal announces its own wall clock here, immediately before each
    // `rtlog`. That is the only place its clock is directly observable, and the
    // liveness test below depends on knowing how far it has drifted from ours.
    if table.eq_ignore_ascii_case("rtstate") {
        if let Some(device_now) = body
            .lines()
            .next()
            .and_then(|line| field_value(line, "time"))
            .and_then(|raw| parse_device_time(&raw))
        {
            note_clock_offset(terminal.id, device_now);
        }
        return OK_RESPONSE.to_string();
    }

    if table.eq_ignore_ascii_case("rtlog") {
        for event in proto::parse_rtlog(body) {
            handle_rtlog(app, repo, &terminal, serial, &event);
        }
        return OK_RESPONSE.to_string();
    }

    // The terminal volunteers its own user rows. Worth reading: it is a reliable
    // read-back of what the device actually holds, on firmware that refuses
    // `DATA QUERY user`.
    if table.eq_ignore_ascii_case("tabledata") {
        handle_table_user(repo, &terminal, body);
        return OK_RESPONSE.to_string();
    }

    if table.eq_ignore_ascii_case("ATTLOG") {
        let records = proto::parse_attlog(body);
        device_log::info(format!("Received {} attendance record(s)", records.len()));
        for record in records {
            handle_attlog(app, repo, &terminal, serial, &record);
        }
    } else if table.eq_ignore_ascii_case("BioData") {
        handle_biodata(app, repo, &terminal, body);
    } else if table.eq_ignore_ascii_case("USERINFO") || table.eq_ignore_ascii_case("user") {
        handle_userinfo_readback(repo, &terminal, body);
    } else if table.eq_ignore_ascii_case("OPERLOG") || table.eq_ignore_ascii_case("BIODATA") {
        // A roster query answers through the operation log on some firmware, so
        // USER lines are picked out here too rather than being silently dropped.
        if body.lines().any(|l| l.trim_start().starts_with("USER ")) {
            handle_userinfo_readback(repo, &terminal, body);
        }
        handle_operlog(app, repo, &terminal, body);
    }

    "OK\n".to_string()
}

/// Absorbs the roster the terminal reports back, recording which users it actually
/// holds and flagging any it holds that the app has never issued.
///
/// Nothing is deleted from the device here. Staff enrol people directly at the
/// terminal often enough that silently wiping those would be worse than the drift,
/// so unknown PINs become findings for a human to look at.
fn handle_userinfo_readback(
    repo: &RepositoryContext,
    terminal: &crate::repository::device::DeviceTerminalRecord,
    body: &str,
) {
    let mut reported: Vec<(String, String)> = Vec::new();
    for line in body.lines() {
        let Some(fields) = proto::parse_userinfo_line(line) else {
            continue;
        };
        let get = |key: &str| {
            fields
                .iter()
                .find(|(k, _)| k.eq_ignore_ascii_case(key))
                .map(|(_, v)| v.clone())
        };
        if let Some(pin) = get("PIN").filter(|p| !p.is_empty()) {
            // Report what the terminal actually holds, not just that it holds
            // something. The validity window is the whole access mechanism, so being
            // able to read back the device's own copy is how you verify an expiry
            // really landed — and how you spot a device clock that has drifted.
            let describe = |key: &str| get(key).filter(|v| !v.is_empty() && v != "0");
            let mut detail = vec![format!("PIN={}", pin)];
            if let Some(v) = get("Name") {
                detail.push(format!("Name={}", v));
            }
            match (describe("StartTime"), describe("EndTime")) {
                (None, None) => detail.push("validity=unlimited".to_string()),
                (from, to) => detail.push(format!(
                    "valid {} -> {}",
                    from.as_deref().unwrap_or("(no start)"),
                    to.as_deref().unwrap_or("(no end)")
                )),
            }
            if let Some(v) = describe("Card") {
                detail.push(format!("Card={}", v));
            }
            if let Some(v) = describe("Passwd") {
                let _ = v;
                detail.push("PIN set".to_string());
            }
            device_log::info(format!("Device holds: {}", detail.join("  ")));

            reported.push((pin, get("Name").unwrap_or_default()));
        }
    }

    if reported.is_empty() {
        return;
    }

    let repo = repo.clone();
    let terminal_id = terminal.id;
    tauri::async_runtime::block_on(async move {
        for (pin, name) in reported {
            match device_access::find_by_pin(&repo.pool, terminal_id, &pin).await {
                Ok(Some(_)) => {
                    let _ =
                        device_access::mark_seen_on_device(&repo.pool, terminal_id, &pin).await;
                }
                Ok(None) => {
                    log::warn!("PUSH: terminal holds unknown PIN {} ({})", pin, name);
                    let _ = device_access::record_drift(
                        &repo.pool,
                        terminal_id,
                        device_access::DRIFT_UNKNOWN_ON_DEVICE,
                        Some(&pin),
                        None,
                        None,
                        Some(&format!(
                            "Terminal holds user '{}' (PIN {}) that this app did not create.",
                            name, pin
                        )),
                    )
                    .await;
                }
                Err(e) => log::error!("PUSH: roster read-back failed for PIN {}: {}", pin, e),
            }
        }
    });
}

/// Turns one device scan into an attendance record, reusing the existing check-in path.
fn handle_attlog(
    app: &AppHandle,
    repo: &RepositoryContext,
    terminal: &crate::repository::device::DeviceTerminalRecord,
    serial: &str,
    record: &proto::AttLogRecord,
) {
    let log_key = record.log_key(serial);
    let occurred_at = parse_device_time(&record.timestamp);
    let is_live = occurred_at.map(|t| is_recent(terminal.id, t)).unwrap_or(true);

    let app = app.clone();
    let repo = repo.clone();
    let terminal_id = terminal.id;
    let pin = record.pin.clone();

    tauri::async_runtime::block_on(async move {
        // Replayed buffers re-upload the same scan; the unique index makes this cheap.
        match crate::repository::attendance::device_log_exists(&repo.pool, &log_key).await {
            Ok(true) => {
                log::debug!("PUSH: ignoring already-recorded scan {}", log_key);
                return;
            }
            Ok(false) => {}
            Err(e) => log::warn!("PUSH: dedup check failed for {}: {}", log_key, e),
        }

        let enrollment =
            match device_access::find_by_pin(&repo.pool, terminal_id, &pin).await {
                Ok(Some(e)) => e,
                Ok(None) => {
                    log::warn!("PUSH: scan from unknown PIN {} — not enrolled in this app", pin);
                    let _ = device_access::log_door_event(
                        &repo.pool,
                        device_access::DoorEvent {
                            terminal_id,
                            action: "granted",
                            actor_user_id: None,
                            subject_type: None,
                            subject_id: None,
                            reason: Some("unknown_pin"),
                            result: "ok",
                            detail: Some(&pin),
                        },
                    )
                    .await;
                    return;
                }
                Err(e) => {
                    log::error!("PUSH: failed to resolve PIN {}: {}", pin, e);
                    return;
                }
            };

        if enrollment.subject_type == crate::service::device_sync::SUBJECT_STAFF {
            record_staff(&app, &repo, enrollment.subject_id, is_live).await;
        } else {
            record_member(
                &app,
                &repo,
                enrollment.subject_id,
                terminal_id,
                &log_key,
                occurred_at,
                is_live,
            )
            .await;
        }
    });
}

pub(crate) async fn record_member(
    app: &AppHandle,
    repo: &RepositoryContext,
    member_id: i64,
    terminal_id: i64,
    log_key: &str,
    occurred_at: Option<DateTime<Utc>>,
    is_live: bool,
) {
    if !is_live {
        // A replayed scan keeps its own timestamp and stays off the screen: nobody
        // is standing at the door, and the front desk should not see a burst of
        // results for people who came in on Saturday.
        let when = occurred_at.unwrap_or_else(Utc::now);
        match crate::repository::attendance::insert_attendance_from_device(
            &repo.pool,
            member_id,
            when,
            terminal_id,
            log_key,
        )
        .await
        {
            Ok(Some(_)) => log::info!(
                "PUSH: backfilled attendance for member {} at {}",
                member_id,
                when
            ),
            Ok(None) => log::debug!("PUSH: backfill already present for {}", log_key),
            Err(e) => log::error!("PUSH: backfill failed for member {}: {}", member_id, e),
        }
        return;
    }

    // Live scan: the existing path, so status messages, session rules, and the
    // attendance screen behave exactly as they do with the USB reader.
    match crate::service::attendance::check_in_by_member_id(repo, Some(app), member_id).await {
        Ok(dto) => {
            let mut payload = serde_json::to_value(&dto).unwrap_or_default();
            payload["subject_type"] = serde_json::json!("member");
            let _ = app.emit("attendance:result", payload);

            // Stamp provenance only when this scan actually created a row.
            //
            // `check_in_by_member_id` inserts nothing when the member has already
            // attended today, so stamping unconditionally would write this scan's key
            // onto an earlier record — including a manual desk check-in — and make
            // the audit trail claim a row came from the terminal when it did not.
            if dto.was_recorded_now {
                let _ = sqlx::query(
                    "UPDATE attendance SET source_terminal_id = ?, device_log_key = ? \
                     WHERE id = (SELECT MAX(id) FROM attendance WHERE member_id = ?) \
                     AND device_log_key IS NULL",
                )
                .bind(terminal_id)
                .bind(log_key)
                .bind(member_id)
                .execute(&repo.pool)
                .await;
            }
        }
        Err(e) => {
            log::error!("PUSH: check-in failed for member {}: {}", member_id, e);
            let _ = app.emit(
                "attendance:result",
                serde_json::json!({
                    "member_id": member_id,
                    "full_name": "",
                    "status": "error",
                    "days_left": 0,
                    "checked_in_today": false,
                    "was_recorded_now": false,
                    "message": format!("Check-in failed: {}", e)
                }),
            );
        }
    }
}

pub(crate) async fn record_staff(app: &AppHandle, repo: &RepositoryContext, staff_id: i64, is_live: bool) {
    match crate::service::staff::record_staff_scan(repo, staff_id).await {
        Ok(dto) => {
            if is_live {
                let _ = app.emit(
                    "attendance:result",
                    serde_json::json!({
                        "subject_type": "staff",
                        "staff_id": dto.staff_id,
                        "scanned_at": dto.scanned_at.to_rfc3339(),
                        "member_id": 0,
                        "full_name": dto.full_name,
                        // Late is a label on a recorded visit, never a denial. The
                        // terminal already let them in, and the record is written
                        // either way.
                        "status": if dto.late { "late" } else { "staff" },
                        "late": dto.late,
                        "expected_by": dto.expected_by,
                        "days_left": 0,
                        "checked_in_today": false,
                        "was_recorded_now": true,
                        "message": dto.message
                    }),
                );
            }
        }
        Err(e) => log::error!("PUSH: staff scan failed for {}: {}", staff_id, e),
    }
}

/// Notes what the terminal says about itself when it registers.
///
/// The template version matters: fingerprint uploads carry none, and the write-back
/// that makes them stick needs one. Taking the device's own value beats guessing.
fn handle_registry(repo: &RepositoryContext, serial: &str, body: &str) {
    let Some(version) = proto::parse_zkfp_version(body) else {
        return;
    };

    let repo = repo.clone();
    let serial = serial.to_string();
    tauri::async_runtime::block_on(async move {
        let Ok(Some(terminal)) = crate::repository::device::get_primary(&repo.pool).await else {
            return;
        };
        if terminal.fp_version.as_deref() == Some(version.as_str()) {
            return;
        }
        if crate::repository::device::set_fp_version(&repo.pool, terminal.id, &version)
            .await
            .is_ok()
        {
            device_log::info(format!(
                "Terminal {} reports fingerprint template version {}",
                serial, version
            ));
        }
    });
}

/// Puts a refused scan on the attendance screen without recording attendance.
///
/// The terminal only opens for people inside their validity window, so expired,
/// frozen and suspended people are turned away by the device and never reach the
/// attendance path at all. Announcing the attempt is what lets the desk see
/// everyone who tried the door, whatever their status.
async fn announce_refusal(
    app: &AppHandle,
    repo: &RepositoryContext,
    subject_type: &str,
    subject_id: i64,
    reason: &str,
    occurred_at: DateTime<Utc>,
) {
    let is_staff = subject_type == crate::service::device_sync::SUBJECT_STAFF;
    let found: Option<(String, Option<String>)> = if is_staff {
        sqlx::query_as("SELECT full_name, status FROM staff WHERE id = ?")
            .bind(subject_id)
            .fetch_optional(&repo.pool)
            .await
            .ok()
            .flatten()
    } else {
        sqlx::query_as("SELECT full_name, status FROM member WHERE id = ?")
            .bind(subject_id)
            .fetch_optional(&repo.pool)
            .await
            .ok()
            .flatten()
    };

    let Some((full_name, status)) = found else {
        return;
    };
    let status = status.unwrap_or_else(|| "inactive".to_string());

    let _ = app.emit(
        "attendance:result",
        serde_json::json!({
            "subject_type": if is_staff { "staff" } else { "member" },
            "staff_id": if is_staff { Some(subject_id) } else { None },
            "member_id": if is_staff { 0 } else { subject_id },
            "scanned_at": occurred_at.to_rfc3339(),
            "full_name": full_name,
            "status": status,
            "days_left": 0,
            "checked_in_today": false,
            "was_recorded_now": false,
            "message": format!("Turned away at the door ({})", reason),
        }),
    );
}

/// Turns a real-time access event into attendance.
///
/// Granted scans take the same path a fingerprint match takes, so the attendance
/// page, sounds and history are identical to the USB reader. Refused scans are
/// recorded in the door log instead — crediting a member for a day they were turned
/// away would be worse than recording nothing.
fn handle_rtlog(
    app: &AppHandle,
    repo: &RepositoryContext,
    terminal: &crate::repository::device::DeviceTerminalRecord,
    serial: &str,
    event: &proto::RtLogEvent,
) {
    let log_key = event.log_key(serial);
    let occurred_at = parse_device_time(&event.time);
    let is_live = occurred_at.map(|t| is_recent(terminal.id, t)).unwrap_or(true);

    let app = app.clone();
    let repo = repo.clone();
    let terminal_id = terminal.id;
    let event = event.clone();

    tauri::async_runtime::block_on(async move {
        let Ok(Some(enrollment)) =
            device_access::find_by_pin(&repo.pool, terminal_id, &event.pin).await
        else {
            device_log::warn(format!(
                "Scan from PIN {} which this app does not recognise (event {})",
                event.pin, event.event
            ));
            return;
        };

        if !event.is_granted() {
            let reason = if event.event == proto::RTLOG_EVENT_INVALID_TIMEZONE {
                "no valid time rule"
            } else {
                "refused by the terminal"
            };
            device_log::warn(format!(
                "{} #{} was refused at the door ({}, event {})",
                enrollment.subject_type, enrollment.subject_id, reason, event.event
            ));
            let _ = device_access::log_door_event(
                &repo.pool,
                device_access::DoorEvent {
                    terminal_id,
                    action: "denied",
                    actor_user_id: None,
                    subject_type: Some(&enrollment.subject_type),
                    subject_id: Some(enrollment.subject_id),
                    reason: Some(reason),
                    result: "failed",
                    detail: Some(&format!("event {}", event.event)),
                },
            )
            .await;

            // Someone stood at the door and was turned away. That is precisely what
            // the front desk needs to see — an expired member who walks off
            // unnoticed is a conversation nobody gets to have. No attendance is
            // recorded; this only puts the attempt on screen.
            if is_live {
                announce_refusal(
                    &app,
                    &repo,
                    &enrollment.subject_type,
                    enrollment.subject_id,
                    reason,
                    occurred_at.unwrap_or_else(Utc::now),
                )
                .await;
            }
            return;
        }

        // Replays re-deliver the same scan; the unique key makes that cheap.
        if matches!(
            crate::repository::attendance::device_log_exists(&repo.pool, &log_key).await,
            Ok(true)
        ) {
            return;
        }

        if enrollment.subject_type == crate::service::device_sync::SUBJECT_STAFF {
            record_staff(&app, &repo, enrollment.subject_id, is_live).await;
        } else {
            record_member(
                &app,
                &repo,
                enrollment.subject_id,
                terminal_id,
                &log_key,
                occurred_at,
                is_live,
            )
            .await;
        }
    });
}

/// Records what the terminal says it holds for a user.
///
/// Answers "is the expiry actually right on the device" without anyone walking over
/// to read the screen, and doubles as the roster read-back that `DATA QUERY user`
/// cannot provide on this firmware.
fn handle_table_user(
    repo: &RepositoryContext,
    terminal: &crate::repository::device::DeviceTerminalRecord,
    body: &str,
) {
    let rows = proto::parse_table_user(body);
    if rows.is_empty() {
        return;
    }

    let repo = repo.clone();
    let terminal_id = terminal.id;

    tauri::async_runtime::block_on(async move {
        for fields in rows {
            let get = |key: &str| {
                fields
                    .iter()
                    .find(|(k, _)| k.eq_ignore_ascii_case(key))
                    .map(|(_, v)| v.clone())
            };
            let Some(pin) = get("pin").filter(|p| !p.is_empty() && p != "0") else {
                continue;
            };

            let window = match (get("starttime"), get("endtime")) {
                (Some(s), Some(e)) if s == "0" && e == "0" => "no expiry".to_string(),
                (Some(s), Some(e)) => format!("valid {} to {}", s, e),
                _ => "no window set".to_string(),
            };
            let disabled = get("disable").map(|d| d == "1").unwrap_or(false);

            device_log::info(format!(
                "Device holds PIN {} ({}) - {}{}",
                pin,
                get("name").unwrap_or_default(),
                window,
                if disabled { " [disabled]" } else { "" }
            ));

            // Kept, not just logged: the member screen shows the door's own view of
            // the record next to the app's, so a divergence is visible where someone
            // will actually see it.
            let _ = device_access::store_device_snapshot(
                &repo.pool,
                terminal_id,
                &pin,
                get("name").as_deref(),
                get("starttime").as_deref(),
                get("endtime").as_deref(),
                disabled,
            )
            .await;

            // Kept separately from the link above, because the interesting rows are
            // exactly the ones no link matches: a user enrolled at the terminal by
            // hand has no app record to attach to, and is what the reconcile page
            // exists to show.
            let _ = device_access::store_roster_entry(
                &repo.pool,
                terminal_id,
                &pin,
                get("name").as_deref(),
                get("starttime").as_deref(),
                get("endtime").as_deref(),
                disabled,
            )
            .await;
        }
    });
}

/// `Key=Value` fields of a `DATA ... <table> ...` command, keys lower-cased.
fn command_fields(payload: &str) -> std::collections::HashMap<String, String> {
    payload
        .split(['\t', ' '])
        .filter_map(|part| part.split_once('='))
        .map(|(k, v)| (k.trim().to_ascii_lowercase(), v.trim().to_string()))
        .collect()
}

/// The fields of a command the terminal accepted.
///
/// A user record is split on tabs only, because names contain spaces and the
/// `Name=` value must not be cut at one.
fn accepted_fields(kind: &str, payload: &str) -> std::collections::HashMap<String, String> {
    match kind {
        // `DATA UPDATE user Pin=..<TAB>Name=..`: drop the three-word prefix.
        "user_upsert" => payload
            .splitn(4, ' ')
            .nth(3)
            .unwrap_or("")
            .split('\t')
            .filter_map(|part| part.split_once('='))
            .map(|(k, v)| (k.trim().to_ascii_lowercase(), v.trim().to_string()))
            .collect(),
        _ => command_fields(payload),
    }
}

/// Applies a command the terminal just accepted to the roster copy.
///
/// Only commands that change who or what the terminal holds matter here: a user
/// record, a user deletion, a biometric written back. Everything else is ignored.
async fn note_accepted_command(repo: &RepositoryContext, terminal_id: i64, kind: &str, payload: &str) {
    let fields = accepted_fields(kind, payload);
    let Some(pin) = fields.get("pin").filter(|p| !p.is_empty()).cloned() else {
        return;
    };

    let result = match kind {
        "user_upsert" => {
            device_access::store_accepted_user(
                &repo.pool,
                terminal_id,
                &pin,
                fields.get("name").map(String::as_str),
                fields.get("starttime").map(String::as_str),
                fields.get("endtime").map(String::as_str),
            )
            .await
        }
        "user_delete" => device_access::remove_roster_user(&repo.pool, terminal_id, &pin).await,
        "biodata_upsert" => {
            let bio_type: u8 = fields.get("type").and_then(|v| v.parse().ok()).unwrap_or(0);
            let (method, index) = match bio_type {
                proto::BIO_TYPE_FINGERPRINT => {
                    ("finger", fields.get("no").and_then(|v| v.parse::<i64>().ok()).unwrap_or(0))
                }
                proto::BIO_TYPE_VISIBLE_FACE => ("face", 0),
                _ => return,
            };
            device_access::store_roster_bio(&repo.pool, terminal_id, &pin, method, index).await
        }
        _ => return,
    };
    if let Err(e) = result {
        log::warn!("Could not update the roster copy after {} for PIN {}: {}", kind, pin, e);
    }
}

/// Notes which faces and fingers the terminal holds, from a roster answer.
///
/// This is the device's own account of its biometrics, which is what the audit
/// compares against the app's: the app can believe a fingerprint is registered while
/// the terminal lost it (a failed write-back, a reset, a deletion at the device). The
/// templates in these rows are large and already stored where needed, so only the
/// PIN, type and finger number are kept.
fn handle_table_biodata(
    repo: &RepositoryContext,
    terminal: &crate::repository::device::DeviceTerminalRecord,
    body: &str,
) {
    let rows = proto::parse_table_rows(body, "biodata");
    if rows.is_empty() {
        return;
    }
    let pool = repo.pool.clone();
    let terminal_id = terminal.id;

    tauri::async_runtime::block_on(async move {
        for fields in rows {
            let get = |key: &str| {
                fields
                    .iter()
                    .find(|(k, _)| k.eq_ignore_ascii_case(key))
                    .map(|(_, v)| v.clone())
            };
            let Some(pin) = get("pin").filter(|p| !p.is_empty() && p != "0") else {
                continue;
            };
            // Invalid templates are placeholders, not a usable credential.
            if get("valid").as_deref() == Some("0") {
                continue;
            }
            let bio_type: u8 = get("type").and_then(|v| v.parse().ok()).unwrap_or(0);
            let (method, index) = match bio_type {
                proto::BIO_TYPE_FINGERPRINT => {
                    ("finger", get("no").and_then(|v| v.parse::<i64>().ok()).unwrap_or(0))
                }
                proto::BIO_TYPE_VISIBLE_FACE => ("face", 0),
                _ => continue,
            };
            let _ = device_access::store_roster_bio(&pool, terminal_id, &pin, method, index).await;
        }
    });
}

/// Absorbs a biometric template the terminal captured.
///
/// This is what actually completes an enrolment on access-control firmware: the
/// device posts the template to `/iclock/cdata?type=BioData` once the person has
/// presented themselves. The template itself stays on the device — only the fact of
/// it is recorded here, which is what flips the credential from "waiting at terminal"
/// to enrolled.
fn handle_biodata(
    app: &AppHandle,
    repo: &RepositoryContext,
    terminal: &crate::repository::device::DeviceTerminalRecord,
    body: &str,
) {
    let Some(upload) = proto::parse_biodata(body) else {
        device_log::warn("Received a biometric upload with no PIN; ignoring".to_string());
        return;
    };

    let method = if upload.bio_type == proto::BIO_TYPE_FINGERPRINT {
        "finger"
    } else {
        "face"
    };
    let finger_index = upload.index.clamp(0, 9);

    let app = app.clone();
    let repo = repo.clone();
    let terminal_id = terminal.id;

    tauri::async_runtime::block_on(async move {
        let Ok(Some(enrollment)) =
            device_access::find_by_pin(&repo.pool, terminal_id, &upload.pin).await
        else {
            device_log::warn(format!(
                "Terminal captured a {} for PIN {}, which this app does not recognise",
                method, upload.pin
            ));
            return;
        };

        if let Err(e) = device_access::mark_enrolled(&repo.pool, terminal_id, &upload.pin, method)
            .await
        {
            log::error!("Failed to mark enrolment for PIN {}: {}", upload.pin, e);
        }
        if let Err(e) = device_access::mark_credential_enrolled(
            &repo.pool,
            enrollment.id,
            method,
            finger_index,
        )
        .await
        {
            log::error!("Failed to mark credential for PIN {}: {}", upload.pin, e);
        }

        // Keep the template, then hand it straight back.
        //
        // The terminal does not retain what it captured — it uploads and waits for the
        // server to write the template back, which is why the user appeared on the
        // device with zero faces. Storing it also means a replacement terminal can be
        // reloaded from here rather than re-enrolling everyone in person.
        if !upload.template.is_empty() {
            if let Err(e) = device_access::store_template(
                &repo.pool,
                enrollment.id,
                method,
                finger_index,
                &upload.template,
                &upload.major_ver,
                &upload.minor_ver,
            )
            .await
            {
                log::error!("Failed to store template for PIN {}: {}", upload.pin, e);
            }

            // Fingerprint uploads carry no version of their own, so fall back to
            // the one the device announced about itself at registration. Inventing
            // a value got the write-back rejected with -30.
            let mut upload = upload.clone();
            if upload.major_ver.is_empty() {
                if let Ok(Some(t)) =
                    crate::repository::device::get_by_id(&repo.pool, terminal_id).await
                {
                    if let Some(v) = t.fp_version {
                        upload.major_ver = v;
                    }
                }
            }
            let payload = proto::biodata_upsert(&upload);
            if let Err(e) = device_access::enqueue(
                &repo.pool,
                device_access::NewCommand {
                    terminal_id,
                    class: device_access::CLASS_DURABLE,
                    kind: "biodata_upsert",
                    payload: &payload,
                    subject_type: Some(&enrollment.subject_type),
                    subject_id: Some(enrollment.subject_id),
                    expires_at: None,
                },
            )
            .await
            {
                log::error!("Failed to queue template write-back for {}: {}", upload.pin, e);
            }
        }

        device_log::info(format!(
            "{} registered for {} #{} (PIN {})",
            if method == "face" {
                "Face".to_string()
            } else {
                format!("Fingerprint {}", finger_index + 1)
            },
            enrollment.subject_type,
            enrollment.subject_id,
            upload.pin
        ));

        let _ = app.emit(
            "device:enroll_result",
            serde_json::json!({
                "pin": upload.pin,
                "method": method,
                "finger_index": finger_index,
                "subject_type": enrollment.subject_type,
                "subject_id": enrollment.subject_id,
            }),
        );
    });
}

/// The terminal reports a completed enrolment through the operation log.
fn handle_operlog(
    app: &AppHandle,
    repo: &RepositoryContext,
    terminal: &crate::repository::device::DeviceTerminalRecord,
    body: &str,
) {
    for line in body.lines() {
        let upper = line.to_uppercase();
        let is_bio = upper.starts_with("BIODATA") || upper.starts_with("FP") || upper.contains("FACE");
        if !is_bio {
            continue;
        }
        let Some(pin) = proto::parse_pin_field(line) else {
            continue;
        };

        let kind = if upper.contains("FACE") || upper.contains("TYPE=9") {
            "face"
        } else {
            "finger"
        };

        // Fingerprints carry which finger was captured, so the right credential slot
        // is marked rather than collapsing every finger onto one record.
        let finger_index = if kind == "finger" {
            field_value(line, "FID")
                .or_else(|| field_value(line, "NO"))
                .and_then(|v| v.parse::<i64>().ok())
                .unwrap_or(0)
                .clamp(0, 9)
        } else {
            0
        };

        let app = app.clone();
        let repo = repo.clone();
        let terminal_id = terminal.id;
        tauri::async_runtime::block_on(async move {
            if let Err(e) =
                device_access::mark_enrolled(&repo.pool, terminal_id, &pin, kind).await
            {
                log::error!("PUSH: failed to mark enrolment for PIN {}: {}", pin, e);
                return;
            }

            let subject = device_access::find_by_pin(&repo.pool, terminal_id, &pin)
                .await
                .ok()
                .flatten();

            if let Some(ref enrollment) = subject {
                if let Err(e) = device_access::mark_credential_enrolled(
                    &repo.pool,
                    enrollment.id,
                    kind,
                    finger_index,
                )
                .await
                {
                    log::error!("PUSH: failed to mark credential for PIN {}: {}", pin, e);
                }
            }

            log::info!(
                "PUSH: {} enrolment captured for PIN {} (index {})",
                kind,
                pin,
                finger_index
            );

            let _ = app.emit(
                "device:enroll_result",
                serde_json::json!({
                    "pin": pin,
                    "method": kind,
                    "finger_index": finger_index,
                    "subject_type": subject.as_ref().map(|s| s.subject_type.clone()),
                    "subject_id": subject.as_ref().map(|s| s.subject_id),
                }),
            );
        });
    }
}

/// The terminal polls here; we hand back at most one queued command per poll,
/// which is what the protocol expects.
fn handle_getrequest(app: &AppHandle, repo: &RepositoryContext, serial: &str) -> String {
    let Some(terminal) = resolve_terminal(repo, serial) else {
        return "OK\n".to_string();
    };

    let repo = repo.clone();
    let app = app.clone();
    let result: Result<Option<(i64, String)>, sqlx::Error> =
        tauri::async_runtime::block_on(async move {
            let Some(cmd) = device_access::next_queued(&repo.pool, terminal.id).await? else {
                return Ok(None);
            };
            device_access::mark_sent(&repo.pool, cmd.id).await?;
            let pending = device_access::count_pending(&repo.pool, terminal.id)
                .await
                .unwrap_or(0);
            let _ = app.emit(
                "device:queue",
                serde_json::json!({ "pending": pending, "dispatched": cmd.kind }),
            );
            Ok(Some((cmd.id, cmd.payload)))
        });

    match result {
        Ok(Some((id, payload))) => {
            device_log::info(format!("Sent command #{}: {}", id, payload));
            format!("{}\n", proto::wrap_command(id, &payload))
        }
        Ok(None) => "OK\n".to_string(),
        Err(e) => {
            log::error!("PUSH: failed to dequeue command: {}", e);
            "OK\n".to_string()
        }
    }
}

fn handle_devicecmd(
    app: &AppHandle,
    repo: &RepositoryContext,
    serial: &str,
    body: &str,
) -> String {
    let Some(terminal) = resolve_terminal(repo, serial) else {
        return "OK\n".to_string();
    };

    for chunk in body.split('\n') {
        let chunk = chunk.trim();
        if chunk.is_empty() {
            continue;
        }
        let Some((id, return_code, cmd)) = proto::parse_device_cmd_result(chunk) else {
            continue;
        };

        let app = app.clone();
        let repo = repo.clone();
        let terminal_id = terminal.id;
        tauri::async_runtime::block_on(async move {
            match device_access::complete(&repo.pool, terminal_id, id, return_code).await {
                Ok(Some(record)) => {
                    if return_code == 0 {
                        device_log::info(format!("Command #{} ({}) accepted", id, record.kind));

                        // Keep the copy of what the terminal holds in step, so the
                        // member list and the audit reflect this at once rather than
                        // after the next full roster read.
                        note_accepted_command(&repo, terminal_id, &record.kind, &record.payload).await;

                        // Confirmed delivery is what reconciliation compares against;
                        // recording it at queue time would hide every rejection.
                        if record.kind == "user_upsert" {
                            if let (Some(st), Some(sid)) =
                                (record.subject_type.as_deref(), record.subject_id)
                            {
                                let _ = crate::service::device_sync::mark_subject_pushed(
                                    &repo, st, sid,
                                )
                                .await;
                            }
                        }
                    } else {
                        // A rejected command used to be invisible in the UI, which made
                        // a refused user record look like a silent enrolment failure.
                        device_log::error(format!(
                            "Command #{} ({}) REJECTED by device, code {} | {}",
                            id, record.kind, return_code, record.payload
                        ));

                        // Enrolling against a user the device refused to create just
                        // captures a face it then discards, so drop the follow-on.
                        if record.kind == "user_upsert" {
                            if let (Some(st), Some(sid)) =
                                (record.subject_type.as_deref(), record.subject_id)
                            {
                                // Count it against the breaker so automatic retrying
                                // gives up rather than re-sending a doomed record
                                // every sweep for ever.
                                let failures = device_access::record_push_failure(
                                    &repo.pool,
                                    terminal_id,
                                    st,
                                    sid,
                                    &format!("device returned {}", return_code),
                                )
                                .await
                                .unwrap_or(0);
                                if failures >= device_access::MAX_PUSH_FAILURES {
                                    device_log::error(format!(
                                        "Giving up on {} #{} after {} rejections - automatic retrying stopped. Review it in Settings -> Access Device.",
                                        st, sid, failures
                                    ));
                                }

                                // Deliberately NOT cancelling the queued enrolment.
                                //
                                // Cancelling assumed the terminal would have nothing
                                // to attach a biometric to, but this firmware accepts
                                // ENROLL_BIO and prompts the member regardless of
                                // whether the user record was taken. Cancelling
                                // removed the one command that still worked and made
                                // the device look completely dead.
                                device_log::warn(format!(
                                    "The terminal refused the user record for {} #{}. Enrolment is still queued, but anything captured may not stick until the record is accepted.",
                                    st, sid
                                ));
                            }
                        }
                    }

                    if record.kind == "unlock" {
                        let _ = device_access::log_door_event(
                            &repo.pool,
                            device_access::DoorEvent {
                                terminal_id,
                                action: "remote_unlock",
                                actor_user_id: None,
                                subject_type: None,
                                subject_id: None,
                                reason: None,
                                result: if return_code == 0 { "ok" } else { "failed" },
                                detail: Some(if return_code == 0 {
                                    "terminal confirmed the lock released"
                                } else {
                                    "terminal refused the unlock"
                                }),
                            },
                        )
                        .await;
                    }

                    let _ = app.emit(
                        "device:command_result",
                        serde_json::json!({
                            "id": id,
                            "kind": record.kind,
                            "return_code": return_code,
                            "ok": return_code == 0,
                            "subject_type": record.subject_type,
                            "subject_id": record.subject_id,
                        }),
                    );
                }
                Ok(None) => log::warn!("PUSH: result for unknown command {} ({})", id, cmd),
                Err(e) => log::error!("PUSH: failed to complete command {}: {}", id, e),
            }
        });
    }

    "OK\n".to_string()
}

/// Parses the terminal's wall-clock timestamp into UTC.
///
/// The device reports local time with no offset, so it is interpreted in this
/// machine's local zone — the same assumption the handshake's `TimeZone` sets up.
fn parse_device_time(raw: &str) -> Option<DateTime<Utc>> {
    let naive = NaiveDateTime::parse_from_str(raw.trim(), "%Y-%m-%d %H:%M:%S")
        .or_else(|_| NaiveDateTime::parse_from_str(raw.trim(), "%Y-%m-%dT%H:%M:%S"))
        .ok()?;
    chrono::Local
        .from_local_datetime(&naive)
        .single()
        .map(|dt| dt.with_timezone(&Utc))
}

/// Reads one tab-separated `Key=Value` field out of an upload line.
fn field_value(line: &str, key: &str) -> Option<String> {
    for part in line.split('\t') {
        let mut kv = part.splitn(2, '=');
        if let (Some(k), Some(v)) = (kv.next(), kv.next()) {
            if k.trim().eq_ignore_ascii_case(key) {
                let v = v.trim();
                if !v.is_empty() {
                    return Some(v.to_string());
                }
            }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    #[test]
    fn accepted_user_record_keeps_names_with_spaces() {
        let payload = proto::ac_user_upsert("986", "Abebe Kebede", true, None, None, None, None);
        let f = super::accepted_fields("user_upsert", &payload);
        assert_eq!(f.get("pin").map(String::as_str), Some("986"));
        assert_eq!(f.get("name").map(String::as_str), Some("Abebe Kebede"));
        assert_eq!(f.get("endtime").map(String::as_str), Some("0"));
    }

    #[test]
    fn accepted_delete_and_biodata_expose_pin() {
        let f = super::accepted_fields("user_delete", &proto::ac_user_delete("42"));
        assert_eq!(f.get("pin").map(String::as_str), Some("42"));

        let upload = proto::BioDataUpload {
            pin: "42".into(),
            bio_type: proto::BIO_TYPE_FINGERPRINT,
            index: 2,
            template: "abc".into(),
            major_ver: String::new(),
            minor_ver: String::new(),
        };
        let f = super::accepted_fields("biodata_upsert", &proto::biodata_upsert(&upload));
        assert_eq!(f.get("pin").map(String::as_str), Some("42"));
        assert_eq!(f.get("no").map(String::as_str), Some("2"));
        assert_eq!(f.get("type").map(String::as_str), Some("1"));
    }

    use super::*;

    /// Each test owns a terminal id so the shared offset map cannot cross-talk.
    #[test]
    fn a_scan_is_live_even_when_the_terminal_clock_has_drifted() {
        // The BioFace D1 ran an hour fast, which made every real-time scan look like
        // replayed backlog: recorded silently, never shown on the attendance screen.
        let drift = chrono::Duration::hours(1);
        note_clock_offset(9001, Utc::now() + drift);
        assert!(
            is_recent(9001, Utc::now() + drift),
            "a scan the terminal timestamps as now must count as live"
        );
    }

    #[test]
    fn genuine_backlog_is_still_recognised_on_a_drifted_clock() {
        let drift = chrono::Duration::hours(1);
        note_clock_offset(9002, Utc::now() + drift);
        // Two days old by the terminal's own reckoning - a replay, not someone at the door.
        assert!(!is_recent(9002, Utc::now() + drift - chrono::Duration::days(2)));
    }

    #[test]
    fn an_unheard_terminal_falls_back_to_our_own_clock() {
        assert!(is_recent(9003, Utc::now()));
        assert!(!is_recent(9003, Utc::now() - chrono::Duration::hours(3)));
    }
}

/// Absorbs the tables a `CHECK` makes the terminal send back.
///
/// The roster arrives here in pages (`count=128`) rather than on `/iclock/cdata`,
/// and this is the only way to learn what the device actually holds — `DATA QUERY
/// user` is refused outright by this firmware.
///
/// Only the `user` table is read. A CHECK also sends `biodata`, `biophoto` and
/// `userpic` — tens of megabytes of templates and JPEGs the device already holds and
/// the app has no use for. They are acknowledged and dropped.
fn handle_querydata(
    app: &AppHandle,
    repo: &RepositoryContext,
    serial: &str,
    table: &str,
    body: &str,
) -> String {
    let Some(terminal) = resolve_terminal(repo, serial) else {
        return OK_RESPONSE.to_string();
    };

    let is_user = table.eq_ignore_ascii_case("user");
    let is_bio = table.eq_ignore_ascii_case("biodata");
    if is_user || is_bio {
        // Before storing the rows, so they land on or after the new cutoff. Whichever
        // table arrives first starts the answer.
        let pool = repo.pool.clone();
        let terminal_id = terminal.id;
        let _ = tauri::async_runtime::block_on(async move {
            device_access::mark_roster_answer_started(&pool, terminal_id).await
        });
        if is_user {
            handle_table_user(repo, &terminal, body);
        } else {
            handle_table_biodata(repo, &terminal, body);
        }
        // Lets the audit page reload when the pages stop arriving, instead of
        // guessing how long the terminal will take.
        let _ = app.emit("device:roster", serde_json::json!({ "terminal_id": terminal.id }));
    }

    OK_RESPONSE.to_string()
}
