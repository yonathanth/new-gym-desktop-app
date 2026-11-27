//! The gym's set of DS-F881 terminals.
//!
//! A DS-F881 gym runs several terminals as one roster: whoever is registered on one
//! must work on all of them. They live in `device_terminal` like the SenseFace does.
//! The primary row is the first terminal and carries the gym-wide choice of device
//! type; every further terminal is a secondary row of the same kind.
//!
//! The terminal's admin password is kept in `comm_key`, the column that already
//! holds a terminal's communication password. It is never sent back to the UI.

use crate::repository::{self, device::DeviceTerminalRecord, RepositoryContext};
use crate::service::device::{DeviceError, KIND_DSF881};
use crate::service::dsf881::{Dsf881Client, Dsf881Error, DEFAULT_PORT};
use serde::{Deserialize, Serialize};
use std::net::Ipv4Addr;

/// One terminal as the settings screen sees it.
#[derive(Debug, Clone, Serialize)]
pub struct Dsf881Terminal {
    pub id: i64,
    pub name: String,
    pub ip_address: String,
    pub port: i64,
    /// Whether an admin password is stored. The password itself never leaves the backend.
    pub has_password: bool,
    pub serial_number: String,
    pub is_primary: bool,
    /// Last time the app talked to it successfully.
    pub last_seen_at: Option<String>,
    pub last_error: Option<String>,
    /// Offered first on the member screen for enrolment.
    pub is_enroll_default: bool,
    /// Heard from within the shared connected window.
    pub connected: bool,
    /// Changes waiting to be written to this terminal.
    pub pending: i64,
    /// People automatic retrying gave up on for this terminal.
    pub blocked: i64,
}

impl From<DeviceTerminalRecord> for Dsf881Terminal {
    fn from(r: DeviceTerminalRecord) -> Self {
        Dsf881Terminal {
            id: r.id,
            name: r.name,
            ip_address: r.ip_address.unwrap_or_default(),
            // A row that started life as a SenseFace still holds the ZK SDK port,
            // which a DS-F881 never listens on.
            port: if r.port == 4370 { DEFAULT_PORT } else { r.port },
            has_password: r.comm_key.as_deref().map(|k| !k.is_empty()).unwrap_or(false),
            serial_number: r.serial_number.unwrap_or_default(),
            is_primary: r.is_primary != 0,
            connected: crate::service::device::is_connected(r.last_seen_at),
            last_seen_at: r.last_seen_at.map(|d| d.to_rfc3339()),
            last_error: r.last_error,
            is_enroll_default: r.is_enroll_default != 0,
            pending: 0,
            blocked: 0,
        }
    }
}

#[derive(Debug, Clone, Deserialize)]
pub struct Dsf881TerminalInput {
    /// None adds a new terminal.
    pub id: Option<i64>,
    pub name: String,
    pub ip_address: String,
    pub port: Option<i64>,
    /// None or blank keeps the stored password.
    pub password: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Dsf881TestResult {
    pub ok: bool,
    pub serial_number: Option<String>,
    pub latency_ms: Option<u64>,
    pub message: String,
}

pub async fn list(repo: &RepositoryContext) -> Result<Vec<Dsf881Terminal>, DeviceError> {
    let rows = repository::device::list_by_kind(&repo.pool, KIND_DSF881).await?;
    let has_default = rows.iter().any(|r| r.is_enroll_default != 0);
    let mut out = Vec::with_capacity(rows.len());
    for (i, r) in rows.into_iter().enumerate() {
        let id = r.id;
        let mut t = Dsf881Terminal::from(r);
        // Until one is chosen, the first terminal is the one enrolment uses.
        if !has_default && i == 0 {
            t.is_enroll_default = true;
        }
        t.pending = repository::device_access::count_pending(&repo.pool, id).await?;
        t.blocked = repository::device_access::list_blocked_subjects(&repo.pool, id)
            .await?
            .len() as i64;
        out.push(t);
    }
    Ok(out)
}

/// Builds a client for a stored terminal.
pub fn client_for(terminal: &DeviceTerminalRecord) -> Result<Dsf881Client, Dsf881Error> {
    let port = if terminal.port == 4370 { DEFAULT_PORT } else { terminal.port };
    Dsf881Client::new(
        terminal.ip_address.as_deref().unwrap_or_default(),
        port,
        terminal.comm_key.as_deref().unwrap_or_default(),
    )
}

pub async fn save(
    repo: &RepositoryContext,
    input: Dsf881TerminalInput,
) -> Result<Dsf881Terminal, DeviceError> {
    let name = input.name.trim();
    if name.is_empty() {
        return Err(DeviceError::Validation("Terminal name is required".to_string()));
    }
    let ip = input.ip_address.trim();
    if ip.parse::<Ipv4Addr>().is_err() {
        return Err(DeviceError::Validation(format!(
            "'{}' is not a valid IP address, e.g. 192.168.1.152",
            ip
        )));
    }
    let port = input.port.unwrap_or(DEFAULT_PORT);
    if !(1..=65535).contains(&port) {
        return Err(DeviceError::Validation(
            "Port must be between 1 and 65535".to_string(),
        ));
    }
    let new_password = input
        .password
        .as_deref()
        .map(str::trim)
        .filter(|p| !p.is_empty());

    // Two entries for one address would write every member twice to the same device.
    let existing = repository::device::list_by_kind(&repo.pool, KIND_DSF881).await?;
    if let Some(clash) = existing.iter().find(|t| {
        Some(t.id) != input.id && t.ip_address.as_deref().map(str::trim) == Some(ip)
    }) {
        return Err(DeviceError::Validation(format!(
            "'{}' already uses {}",
            clash.name, ip
        )));
    }

    let saved = match input.id {
        Some(id) => {
            let current = repository::device::get_by_id(&repo.pool, id)
                .await?
                .ok_or_else(|| DeviceError::Validation("Terminal not found".to_string()))?;
            if current.kind != KIND_DSF881 {
                return Err(DeviceError::Validation(
                    "That terminal is not a DS-F881".to_string(),
                ));
            }
            let password = new_password
                .map(str::to_string)
                .or(current.comm_key.clone());
            repository::device::update_network_terminal(
                &repo.pool,
                id,
                name,
                ip,
                port,
                password.as_deref(),
            )
            .await?
        }
        None => {
            // Secondary terminals only make sense once the gym runs DS-F881s, and
            // the primary row is what says so.
            let primary = repository::device::get_or_init_primary(&repo.pool).await?;
            if primary.kind != KIND_DSF881 {
                return Err(DeviceError::Validation(
                    "Select DS-F881 as the device type and save before adding terminals"
                        .to_string(),
                ));
            }
            repository::device::insert_secondary(
                &repo.pool,
                name,
                KIND_DSF881,
                ip,
                port,
                new_password,
            )
            .await?
        }
    };

    log::info!(
        "DS-F881 terminal saved: id={}, primary={}, has_password={}",
        saved.id,
        saved.is_primary != 0,
        saved.comm_key.is_some()
    );
    Ok(Dsf881Terminal::from(saved))
}

/// Removes a secondary terminal that has no history yet.
///
/// Deleting the row would cascade to its door log and enrolment records, so a
/// terminal that has been used is refused rather than taking that history with it.
pub async fn remove(repo: &RepositoryContext, id: i64) -> Result<(), DeviceError> {
    let terminal = repository::device::get_by_id(&repo.pool, id)
        .await?
        .ok_or_else(|| DeviceError::Validation("Terminal not found".to_string()))?;
    if terminal.kind != KIND_DSF881 {
        return Err(DeviceError::Validation(
            "That terminal is not a DS-F881".to_string(),
        ));
    }
    if terminal.is_primary != 0 {
        return Err(DeviceError::Validation(
            "The first terminal cannot be removed. Change its address instead".to_string(),
        ));
    }
    if repository::device::history_count(&repo.pool, id).await? > 0 {
        return Err(DeviceError::Validation(format!(
            "'{}' already has members or door history linked to it, so it cannot be removed",
            terminal.name
        )));
    }
    if !repository::device::delete_secondary(&repo.pool, id).await? {
        return Err(DeviceError::Validation("Terminal not found".to_string()));
    }
    log::info!("DS-F881 terminal removed: id={}", id);
    Ok(())
}

/// Reaches the terminal, logs in, and records its serial number.
///
/// Answers with `ok: false` and a plain explanation rather than an error, so the
/// settings screen can show what to fix.
pub async fn test(repo: &RepositoryContext, id: i64) -> Result<Dsf881TestResult, DeviceError> {
    let terminal = repository::device::get_by_id(&repo.pool, id)
        .await?
        .ok_or_else(|| DeviceError::Validation("Terminal not found".to_string()))?;
    if terminal.kind != KIND_DSF881 {
        return Err(DeviceError::Validation(
            "That terminal is not a DS-F881".to_string(),
        ));
    }

    let outcome = probe(&terminal).await;
    match outcome {
        Ok((serial, latency_ms)) => {
            // The same physical device entered twice would get every write twice.
            let others = repository::device::list_by_kind(&repo.pool, KIND_DSF881).await?;
            if let Some(twin) = others
                .iter()
                .find(|t| t.id != id && t.serial_number.as_deref() == Some(serial.as_str()))
            {
                let message = format!(
                    "This is the same device as '{}' (serial {}). Check the IP address.",
                    twin.name, serial
                );
                let _ = repository::device::mark_error(&repo.pool, id, &message).await;
                return Ok(Dsf881TestResult {
                    ok: false,
                    serial_number: Some(serial),
                    latency_ms: Some(latency_ms),
                    message,
                });
            }
            if terminal.serial_number.as_deref() != Some(serial.as_str()) {
                repository::device::set_serial_number(&repo.pool, id, &serial).await?;
            }
            repository::device::mark_seen(&repo.pool, id).await?;
            Ok(Dsf881TestResult {
                ok: true,
                serial_number: Some(serial.clone()),
                latency_ms: Some(latency_ms),
                message: format!("Connected to {} in {} ms. Login OK.", serial, latency_ms),
            })
        }
        Err(message) => {
            let _ = repository::device::mark_error(&repo.pool, id, &message).await;
            Ok(Dsf881TestResult {
                ok: false,
                serial_number: None,
                latency_ms: None,
                message,
            })
        }
    }
}

/// Serial number and round-trip time on success; a sentence for the operator otherwise.
async fn probe(terminal: &DeviceTerminalRecord) -> Result<(String, u64), String> {
    let client = client_for(terminal).map_err(|e| e.to_string())?;
    let ip = terminal.ip_address.clone().unwrap_or_default();

    let started = std::time::Instant::now();
    let serial = client.device_sn().await.map_err(|e| match e {
        Dsf881Error::Unreachable(_) => format!(
            "Nothing answered at {}. Check the address, the cable, and that this computer is on the same network.",
            ip
        ),
        other => other.to_string(),
    })?;
    let latency_ms = started.elapsed().as_millis() as u64;

    if client.admin_password_is_empty().await.map_err(|e| e.to_string())? {
        return Err(format!(
            "The terminal has no admin password yet. Open http://{} in a browser to set one, then enter it here.",
            ip
        ));
    }
    if terminal.comm_key.as_deref().unwrap_or_default().is_empty() {
        return Err("Enter the terminal's admin password and save.".to_string());
    }

    client.verify_login().await.map_err(|e| e.to_string())?;
    Ok((serial, latency_ms))
}
