//! In-memory activity log for the access-control device.
//!
//! Commissioning a terminal is a back-and-forth between two machines, and the
//! question is almost always "did anything arrive at all". Answering that from
//! rotating log files on disk is slow, and slower still in `tauri dev` where the
//! interesting output scrolls past in a terminal. This keeps the last few hundred
//! device events in memory so the settings screen can show them directly.
//!
//! Deliberately a ring buffer and not a table: this is diagnostic noise with a
//! short useful life, and it must never grow the database or slow the PUSH thread.

use once_cell::sync::Lazy;
use serde::Serialize;
use std::collections::VecDeque;
use std::sync::Mutex;

const CAPACITY: usize = 300;

#[derive(Debug, Clone, Serialize)]
pub struct DeviceLogEntry {
    pub at: String,
    /// "info" | "warn" | "error"
    pub level: String,
    pub message: String,
}

static BUFFER: Lazy<Mutex<VecDeque<DeviceLogEntry>>> =
    Lazy::new(|| Mutex::new(VecDeque::with_capacity(CAPACITY)));

fn record(level: &str, message: String) {
    let entry = DeviceLogEntry {
        at: chrono::Local::now().format("%H:%M:%S").to_string(),
        level: level.to_string(),
        message,
    };

    // A poisoned lock must not take down the PUSH thread; losing a diagnostic line
    // is always preferable to dropping a scan.
    if let Ok(mut buf) = BUFFER.lock() {
        if buf.len() == CAPACITY {
            buf.pop_front();
        }
        buf.push_back(entry);
    }
}

pub fn info(message: impl Into<String>) {
    let message = message.into();
    log::info!("[device] {}", message);
    record("info", message);
}

pub fn warn(message: impl Into<String>) {
    let message = message.into();
    log::warn!("[device] {}", message);
    record("warn", message);
}

pub fn error(message: impl Into<String>) {
    let message = message.into();
    log::error!("[device] {}", message);
    record("error", message);
}

static LAST_HEARTBEAT: Lazy<Mutex<Option<std::time::Instant>>> = Lazy::new(|| Mutex::new(None));

/// How often a routine poll is worth mentioning.
const HEARTBEAT_INTERVAL_SECS: u64 = 60;

/// Records routine polling at most once a minute.
///
/// The terminal asks for commands every couple of seconds. Logging each one would
/// push every genuine event out of the buffer within minutes, so the heartbeat is
/// collapsed into a periodic "still talking to us" line. Presence still matters —
/// its absence is how you tell a live terminal from a dead one.
pub fn heartbeat(message: impl Into<String>) {
    let now = std::time::Instant::now();
    let due = match LAST_HEARTBEAT.lock() {
        Ok(mut last) => {
            let due = last
                .map(|prev| now.duration_since(prev).as_secs() >= HEARTBEAT_INTERVAL_SECS)
                .unwrap_or(true);
            if due {
                *last = Some(now);
            }
            due
        }
        Err(_) => false,
    };

    if due {
        record("info", message.into());
    }
}

/// Most recent entries first, capped at `limit`.
pub fn tail(limit: usize) -> Vec<DeviceLogEntry> {
    let Ok(buf) = BUFFER.lock() else {
        return Vec::new();
    };
    buf.iter().rev().take(limit.min(CAPACITY)).cloned().collect()
}

pub fn clear() {
    if let Ok(mut buf) = BUFFER.lock() {
        buf.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The buffer is process-global, so these tests would clear it out from under
    /// each other if the harness ran them in parallel.
    static TEST_LOCK: Mutex<()> = Mutex::new(());

    #[test]
    fn newest_entries_come_first() {
        let _guard = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        clear();
        info("first");
        info("second");
        let entries = tail(10);
        assert_eq!(entries[0].message, "second");
        assert_eq!(entries[1].message, "first");
    }

    #[test]
    fn the_buffer_is_bounded_so_a_chatty_device_cannot_grow_it_forever() {
        let _guard = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        clear();
        for i in 0..(CAPACITY + 50) {
            info(format!("entry {}", i));
        }
        let entries = tail(CAPACITY * 2);
        assert_eq!(entries.len(), CAPACITY);
        // The oldest were evicted, the newest survive.
        assert_eq!(entries[0].message, format!("entry {}", CAPACITY + 49));
    }
}
