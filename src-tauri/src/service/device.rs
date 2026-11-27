//! Access-control terminal configuration.
//!
//! This module owns how the app reaches a door terminal. It deliberately knows
//! nothing about enrolment, matching, or attendance — those arrive over the
//! sidecar protocol once a terminal is configured and connected.

use crate::repository::{self, RepositoryContext};
use serde::{Deserialize, Serialize};

pub const KIND_SENSEFACE_7A: &str = "senseface7a";
pub const KIND_ZK9500: &str = "zk9500";
/// Daosafe DS-F881 face terminals. Unlike the SenseFace, the app dials each terminal's
/// REST API, and a gym runs several of them as one roster. See `service::dsf881`.
pub const KIND_DSF881: &str = "dsf881";
/// The terminal dials in to the app. The only supported mode: the alternative
/// (app dials the terminal over the binary SDK) needs a registered COM DLL on every
/// gym PC and cannot buffer scans while the computer is off.
pub const TRANSPORT_PUSH: &str = "push";

const MIN_UNLOCK_MS: i64 = 500;
const MAX_UNLOCK_MS: i64 = 30_000;
const PROBE_TIMEOUT_MS: u64 = 3_000;
/// How recently the terminal must have been in touch to count as connected.
///
/// The one definition of "connected": the header flag, the gate button, the
/// watchdog and the connection test all read it, so they can never disagree about
/// whether the door is reachable. The terminal polls every two seconds, but after a
/// failed request it waits `ErrorDelay` (30s, see the handshake) before trying again,
/// so a single dropped request leaves a normal 30-second gap. 45 seconds clears that
/// with margin without taking minutes to notice a real outage.
pub const CONNECTED_WINDOW_SECS: i64 = 45;

/// True when the terminal was heard from within [`CONNECTED_WINDOW_SECS`].
pub fn is_connected(last_seen_at: Option<chrono::DateTime<chrono::Utc>>) -> bool {
    last_seen_at
        .map(|seen| {
            chrono::Utc::now().signed_duration_since(seen)
                < chrono::Duration::seconds(CONNECTED_WINDOW_SECS)
        })
        .unwrap_or(false)
}

#[derive(Debug, thiserror::Error)]
pub enum DeviceError {
    #[error("validation: {0}")]
    Validation(String),
    #[error("database: {0}")]
    Database(String),
}

impl From<sqlx::Error> for DeviceError {
    fn from(e: sqlx::Error) -> Self {
        DeviceError::Database(e.to_string())
    }
}

/// What the settings screen reads and writes. `comm_key` is returned so the
/// field round-trips on save; it is a device pairing password, not a user credential.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DeviceConfig {
    pub id: i64,
    pub name: String,
    pub kind: String,
    pub enabled: bool,
    pub transport: String,
    pub ip_address: String,
    pub port: i64,
    pub serial_number: String,
    pub comm_key: String,
    pub push_server_port: i64,
    pub unlock_duration_ms: i64,
    pub last_seen_at: Option<String>,
    pub last_error: Option<String>,
    pub sync_paused: bool,
    /// Heard from within [`CONNECTED_WINDOW_SECS`]. Computed here so the UI does not
    /// keep its own copy of the window.
    pub connected: bool,
}

impl From<repository::device::DeviceTerminalRecord> for DeviceConfig {
    fn from(r: repository::device::DeviceTerminalRecord) -> Self {
        let is_dsf881 = r.kind == KIND_DSF881;
        DeviceConfig {
            id: r.id,
            name: r.name,
            kind: r.kind,
            enabled: r.enabled != 0,
            transport: r.transport,
            ip_address: r.ip_address.unwrap_or_default(),
            port: r.port,
            serial_number: r.serial_number.unwrap_or_default(),
            // For a DS-F881 this column is the terminal's admin password. The terminal
            // list manages it and it is never sent to the UI.
            comm_key: if is_dsf881 {
                String::new()
            } else {
                r.comm_key.unwrap_or_default()
            },
            push_server_port: r.push_server_port,
            unlock_duration_ms: r.unlock_duration_ms,
            connected: is_connected(r.last_seen_at),
            last_seen_at: r.last_seen_at.map(|d| d.to_rfc3339()),
            last_error: r.last_error,
            sync_paused: r.sync_paused != 0,
        }
    }
}

/// Fields accepted from the settings screen.
#[derive(Debug, Clone, Deserialize)]
pub struct DeviceConfigInput {
    pub name: String,
    pub kind: String,
    pub enabled: bool,
    pub transport: String,
    pub ip_address: Option<String>,
    pub port: Option<i64>,
    pub serial_number: Option<String>,
    pub comm_key: Option<String>,
    pub push_server_port: Option<i64>,
    pub unlock_duration_ms: Option<i64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DeviceConnectionTestResult {
    pub ok: bool,
    /// True only when a TCP handshake to the terminal actually completed.
    pub reachable: bool,
    pub latency_ms: Option<u64>,
    pub last_seen_at: Option<String>,
    pub message: String,
}

pub async fn get_device_config(repo_ctx: &RepositoryContext) -> Result<DeviceConfig, DeviceError> {
    let rec = repository::device::get_or_init_primary(&repo_ctx.pool).await?;
    let is_dsf881 = rec.kind == KIND_DSF881;
    let mut cfg = DeviceConfig::from(rec);
    // With several DS-F881s, "connected" means at least one terminal is reachable, so
    // enrolment and the gate button are offered while any door works. Each terminal's
    // own state is shown next to it.
    if is_dsf881 {
        cfg.connected = repository::device::list_by_kind(&repo_ctx.pool, KIND_DSF881)
            .await?
            .iter()
            .any(|t| is_connected(t.last_seen_at));
    }
    Ok(cfg)
}

pub async fn update_device_config(
    repo_ctx: &RepositoryContext,
    input: DeviceConfigInput,
) -> Result<DeviceConfig, DeviceError> {
    let current = repository::device::get_or_init_primary(&repo_ctx.pool).await?;

    let name = input.name.trim();
    if name.is_empty() {
        return Err(DeviceError::Validation(
            "Device name is required".to_string(),
        ));
    }

    let kind = input.kind.trim();
    if kind != KIND_SENSEFACE_7A && kind != KIND_ZK9500 && kind != KIND_DSF881 {
        return Err(DeviceError::Validation(format!(
            "Unsupported device type '{}'",
            kind
        )));
    }

    // Normalised rather than rejected: an older database may still hold "pull",
    // and that should quietly become the supported mode, not block saving.
    let transport = TRANSPORT_PUSH;

    let port = input.port.unwrap_or(current.port);
    validate_port(port, "Device port")?;

    let push_server_port = input.push_server_port.unwrap_or(current.push_server_port);
    validate_port(push_server_port, "Listening port")?;

    let unlock_duration_ms = input
        .unlock_duration_ms
        .unwrap_or(current.unlock_duration_ms);
    if !(MIN_UNLOCK_MS..=MAX_UNLOCK_MS).contains(&unlock_duration_ms) {
        return Err(DeviceError::Validation(format!(
            "Door release time must be between {} and {} ms",
            MIN_UNLOCK_MS, MAX_UNLOCK_MS
        )));
    }

    let ip_address = input
        .ip_address
        .as_deref()
        .unwrap_or_default()
        .trim()
        .to_string();
    let serial_number = input
        .serial_number
        .as_deref()
        .unwrap_or_default()
        .trim()
        .to_string();
    let comm_key = input
        .comm_key
        .as_deref()
        .unwrap_or_default()
        .trim()
        .to_string();

    // The terminal dials in, so its IP is useful for diagnostics but never required.

    // A DS-F881's address, port and password belong to the terminal list, which edits
    // this same row. Keep them, so saving the device type can never overwrite them
    // with stale form values, or with the blanked password the UI was given.
    let (ip_address, port, serial_number, comm_key) = if kind == KIND_DSF881 {
        (
            current.ip_address.clone().unwrap_or_default(),
            current.port,
            current.serial_number.clone().unwrap_or_default(),
            current.comm_key.clone().unwrap_or_default(),
        )
    } else {
        (ip_address, port, serial_number, comm_key)
    };

    let updated = repository::device::update_connection(
        &repo_ctx.pool,
        current.id,
        repository::device::TerminalConnectionUpdate {
            name,
            kind,
            enabled: input.enabled,
            transport,
            ip_address: opt(&ip_address),
            port,
            serial_number: opt(&serial_number),
            comm_key: opt(&comm_key),
            push_server_port,
            unlock_duration_ms,
        },
    )
    .await?;

    log::info!(
        "Device terminal updated: id={}, kind={}, transport={}, enabled={}, has_ip={}, has_serial={}",
        updated.id,
        updated.kind,
        updated.transport,
        updated.enabled != 0,
        !ip_address.is_empty(),
        !serial_number.is_empty()
    );

    Ok(DeviceConfig::from(updated))
}

/// Probes the terminal over TCP.
///
/// In push mode a terminal that has never dialled in is not an error — it may simply
/// not be configured to point at this PC yet — so that case reports `ok` with guidance
/// rather than a failure.
pub async fn test_connection(
    repo_ctx: &RepositoryContext,
) -> Result<DeviceConnectionTestResult, DeviceError> {
    let cfg = repository::device::get_or_init_primary(&repo_ctx.pool).await?;
    let last_seen_at = cfg.last_seen_at.map(|d| d.to_rfc3339());
    let ip = cfg.ip_address.clone().unwrap_or_default().trim().to_string();

    if ip.is_empty() {
        let message = {
            match &last_seen_at {
                Some(seen) => format!(
                    "No IP set. The device last contacted this computer at {}.",
                    seen
                ),
                None => format!(
                    "No IP set and the device has never contacted this computer. \
                     Point the terminal's server address at this PC on port {}.",
                    cfg.push_server_port
                ),
            }
        };
        return Ok(DeviceConnectionTestResult {
            ok: last_seen_at.is_some(),
            reachable: false,
            latency_ms: None,
            last_seen_at,
            message,
        });
    }

    let target = format!("{}:{}", ip, cfg.port);
    let probe = tokio::task::spawn_blocking(move || probe_tcp(&target))
        .await
        .map_err(|e| DeviceError::Database(format!("probe task failed: {}", e)))?;

    let recently_seen = is_connected(cfg.last_seen_at);

    {
        // In push mode the app never dials the terminal — the terminal dials us. Port
        // 4370 is the *pull* SDK port and a push-configured device usually does not
        // listen on it at all, so a refused probe is normal and must not be reported
        // as a fault. What actually proves the link is whether the terminal has been
        // in touch, so that is the verdict here.
        let outcome = match &probe {
            Ok(_) => ProbeOutcome::Open,
            Err(e) => classify_probe_error(e),
        };
        let message = push_mode_message(
            &ip,
            cfg.port,
            cfg.push_server_port,
            recently_seen,
            cfg.last_seen_at.is_some(),
            outcome,
        );

        // Deliberately no mark_error: a closed 4370 says nothing about the push link,
        // and writing it would leave the status banner reading "Connection Error"
        // while the terminal is happily reporting scans.
        return Ok(DeviceConnectionTestResult {
            ok: recently_seen,
            reachable: probe.is_ok(),
            latency_ms: probe.ok(),
            last_seen_at,
            message,
        });
    }

    // Pull mode: the app really does open connections to the terminal, so the probe
    // is the test and a failure is a genuine fault worth recording.
    match probe {
        Ok(latency_ms) => {
            let _ = repository::device::mark_seen(&repo_ctx.pool, cfg.id).await;
            Ok(DeviceConnectionTestResult {
                ok: true,
                reachable: true,
                latency_ms: Some(latency_ms),
                last_seen_at,
                message: format!("Reached {}:{} in {} ms.", ip, cfg.port, latency_ms),
            })
        }
        Err(err) => {
            let message = format!("Could not reach {}:{} — {}", ip, cfg.port, err);
            let _ = repository::device::mark_error(&repo_ctx.pool, cfg.id, &message).await;
            Ok(DeviceConnectionTestResult {
                ok: false,
                reachable: false,
                latency_ms: None,
                last_seen_at,
                message,
            })
        }
    }
}

/// What a TCP probe actually told us. The distinction matters for diagnosis:
/// a refusal proves a host is there, a timeout does not.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProbeOutcome {
    Open,
    /// A host answered and reset the connection — it exists, but nothing is
    /// listening on that port.
    Refused,
    /// Nothing answered at all: wrong address, powered off, or blocked.
    Unreachable,
}

pub fn classify_probe_error(err: &str) -> ProbeOutcome {
    let lower = err.to_ascii_lowercase();
    if lower.contains("refused") || lower.contains("10061") {
        ProbeOutcome::Refused
    } else {
        ProbeOutcome::Unreachable
    }
}

/// Explains the push-mode result in terms of what the operator should do next.
pub fn push_mode_message(
    ip: &str,
    device_port: i64,
    listening_port: i64,
    recently_seen: bool,
    ever_seen: bool,
    outcome: ProbeOutcome,
) -> String {
    if recently_seen {
        return format!(
            "Connected. The terminal is contacting this computer on port {}.",
            listening_port
        );
    }

    let address_note = match outcome {
        // A refusal is good news when nothing has arrived yet: the address is right
        // and something is powered on there.
        ProbeOutcome::Refused => format!(
            "A device did answer at {}, so the address is reachable (port {} is closed, \
             which is normal for a terminal in push mode).",
            ip, device_port
        ),
        ProbeOutcome::Open => format!("{} is reachable.", ip),
        ProbeOutcome::Unreachable => format!(
            "Nothing answered at {} — check the address and that the terminal is powered on.",
            ip
        ),
    };

    let next_step = if ever_seen {
        format!(
            "The terminal has contacted this computer before but not recently. Check it is \
             powered on and still pointed at this PC on port {}.",
            listening_port
        )
    } else {
        format!(
            "The terminal has never contacted this computer. On the device set the cloud \
             server address to this PC and the port to {}, and allow that port through \
             Windows Firewall.",
            listening_port
        )
    };

    format!("{} {}", address_note, next_step)
}

/// Rough check that two IPv4 addresses sit on the same /24.
///
/// A heuristic, not a routing decision: the real mask is not known here. It exists to
/// catch the common commissioning mistake of typing an address for the wrong network
/// into the terminal — the sort of slip that produces total silence and no error
/// anywhere, because the terminal is dialling a host that does not exist.
pub fn looks_same_subnet(a: &str, b: &str) -> Option<bool> {
    let octets = |v: &str| -> Option<Vec<u8>> {
        let parts: Vec<&str> = v.trim().split('.').collect();
        if parts.len() != 4 {
            return None;
        }
        parts.iter().map(|p| p.parse::<u8>().ok()).collect()
    };
    let (a, b) = (octets(a)?, octets(b)?);
    Some(a[0] == b[0] && a[1] == b[1] && a[2] == b[2])
}

/// Chooses what to route toward when working out this machine's address.
///
/// Routing toward the terminal is the whole point. A gym PC commonly has WiFi for
/// the internet and a separate wired link to the door terminal, and that wired
/// adapter deliberately has no default gateway. Probing a public address would
/// select the WiFi interface and report an address the terminal cannot reach, which
/// is precisely the wrong answer.
fn probe_target_for(device_ip: Option<&str>) -> String {
    match device_ip.map(str::trim).filter(|s| !s.is_empty()) {
        // Port 9 is discard; nothing is ever sent, so the port is irrelevant.
        Some(ip) => format!("{}:9", ip),
        // With no terminal address configured yet, the default route is the only
        // guess available.
        None => "8.8.8.8:80".to_string(),
    }
}

/// This machine's address as seen from the terminal — the value to type into the
/// terminal's cloud-server setting.
///
/// `connect` on a UDP socket sends no packet; it only asks the kernel which
/// interface would carry traffic to that destination and binds the matching local
/// address. That makes it an accurate, dependency-free way to pick the right
/// adapter on a multi-homed machine.
pub fn host_ip_for_device(device_ip: Option<&str>) -> Option<String> {
    use std::net::UdpSocket;

    let socket = UdpSocket::bind("0.0.0.0:0").ok()?;
    socket.connect(probe_target_for(device_ip)).ok()?;
    let ip = socket.local_addr().ok()?.ip();
    if ip.is_loopback() || ip.is_unspecified() {
        return None;
    }
    Some(ip.to_string())
}

fn probe_tcp(target: &str) -> Result<u64, String> {
    use std::net::{TcpStream, ToSocketAddrs};
    use std::time::{Duration, Instant};

    let mut addrs = target
        .to_socket_addrs()
        .map_err(|e| format!("invalid address: {}", e))?;
    let addr = addrs.next().ok_or_else(|| "address not found".to_string())?;

    let started = Instant::now();
    TcpStream::connect_timeout(&addr, Duration::from_millis(PROBE_TIMEOUT_MS))
        .map_err(|e| e.to_string())?;
    Ok(started.elapsed().as_millis() as u64)
}

fn validate_port(port: i64, label: &str) -> Result<(), DeviceError> {
    if !(1..=65535).contains(&port) {
        return Err(DeviceError::Validation(format!(
            "{} must be between 1 and 65535",
            label
        )));
    }
    Ok(())
}

fn opt(value: &str) -> Option<&str> {
    if value.is_empty() {
        None
    } else {
        Some(value)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_terminal_on_another_network_is_detected() {
        // The exact failure this guards: the PC is 192.168.1.50 but an address on a
        // different network was entered, so the terminal dials into nothing.
        assert_eq!(looks_same_subnet("192.168.1.50", "192.168.1.201"), Some(true));
        assert_eq!(looks_same_subnet("10.131.242.101", "192.168.1.201"), Some(false));
        assert_eq!(looks_same_subnet("192.168.2.50", "192.168.1.201"), Some(false));
    }

    #[test]
    fn subnet_comparison_gives_up_rather_than_guessing_on_bad_input() {
        assert_eq!(looks_same_subnet("not-an-ip", "192.168.1.201"), None);
        assert_eq!(looks_same_subnet("192.168.1", "192.168.1.201"), None);
        assert_eq!(looks_same_subnet("192.168.1.999", "192.168.1.201"), None);
    }

    #[test]
    fn the_host_ip_probe_routes_toward_the_terminal_when_we_know_it() {
        // A gym PC often has WiFi for the internet and a separate wired link to the
        // door. Probing a public address picks the WiFi adapter and reports an
        // address the terminal cannot reach.
        assert_eq!(probe_target_for(Some("192.168.1.201")), "192.168.1.201:9");
        assert_eq!(probe_target_for(Some("  192.168.1.201  ")), "192.168.1.201:9");
    }

    #[test]
    fn the_host_ip_probe_falls_back_to_the_default_route_when_no_device_is_set() {
        assert_eq!(probe_target_for(None), "8.8.8.8:80");
        assert_eq!(probe_target_for(Some("   ")), "8.8.8.8:80");
    }

    #[test]
    fn a_refused_connection_is_distinguished_from_an_unreachable_one() {
        // Windows reports a reset as 10061. It proves a host is there, which is
        // materially different from nothing answering at all.
        assert_eq!(
            classify_probe_error(
                "No connection could be made because the target machine actively refused it. (os error 10061)"
            ),
            ProbeOutcome::Refused
        );
        assert_eq!(
            classify_probe_error("connection refused"),
            ProbeOutcome::Refused
        );
        assert_eq!(
            classify_probe_error("timed out"),
            ProbeOutcome::Unreachable
        );
    }

    #[test]
    fn push_mode_reports_connected_when_the_terminal_has_been_in_touch() {
        // Port 4370 being closed is normal for a push device and must not turn a
        // working link into a reported failure.
        let msg = push_mode_message("192.168.1.201", 4370, 8090, true, true, ProbeOutcome::Refused);
        assert!(msg.starts_with("Connected."), "got: {}", msg);
        assert!(!msg.to_lowercase().contains("refused"));
    }

    #[test]
    fn push_mode_treats_a_refusal_as_evidence_the_address_is_right() {
        let msg = push_mode_message("192.168.1.201", 4370, 8090, false, false, ProbeOutcome::Refused);
        assert!(msg.contains("did answer"), "got: {}", msg);
        assert!(msg.contains("normal for a terminal in push mode"), "got: {}", msg);
        // And still tells the operator what to actually do.
        assert!(msg.contains("8090"), "got: {}", msg);
        assert!(msg.contains("Firewall"), "got: {}", msg);
    }

    #[test]
    fn push_mode_flags_a_silent_address_as_the_likely_problem() {
        let msg =
            push_mode_message("192.168.1.201", 4370, 8090, false, false, ProbeOutcome::Unreachable);
        assert!(msg.contains("Nothing answered"), "got: {}", msg);
    }

    #[test]
    fn push_mode_distinguishes_never_seen_from_went_quiet() {
        let never =
            push_mode_message("10.0.0.5", 4370, 8090, false, false, ProbeOutcome::Refused);
        let quiet = push_mode_message("10.0.0.5", 4370, 8090, false, true, ProbeOutcome::Refused);
        assert!(never.contains("never contacted"), "got: {}", never);
        assert!(quiet.contains("before but not recently"), "got: {}", quiet);
    }
}
