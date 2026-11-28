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

/// Protocol fields whose values must never reach a log: door passwords, card
/// numbers and biometric templates or photos.
const SECRET_FIELDS: &[&str] = &["password", "passwd", "cardno", "card", "tmp", "biophoto", "content"];

/// Replaces the value of every `Field=value` pair named in `SECRET_FIELDS` with
/// its length, so a line still shows that a card or template was sent.
///
/// Values end at a tab, newline, `&`, space or comma: the separators used by the
/// PUSH wire format, query strings and this module's own summaries.
pub fn redact(message: &str) -> String {
    let bytes = message.as_bytes();
    let lower = message.to_ascii_lowercase();
    let mut out = String::with_capacity(message.len());
    let mut i = 0;
    'scan: while i < bytes.len() {
        let at_boundary = i == 0 || !bytes[i - 1].is_ascii_alphanumeric();
        if at_boundary {
            for field in SECRET_FIELDS {
                let key_end = i + field.len();
                if lower[i..].starts_with(field) && bytes.get(key_end) == Some(&b'=') {
                    let value_start = key_end + 1;
                    let value_end = bytes[value_start..]
                        .iter()
                        .position(|b| matches!(b, b'\t' | b'\n' | b'\r' | b'&' | b' ' | b','))
                        .map_or(bytes.len(), |p| value_start + p);
                    out.push_str(&message[i..value_start]);
                    if value_end > value_start {
                        out.push_str(&format!("[redacted {}]", value_end - value_start));
                    }
                    i = value_end;
                    continue 'scan;
                }
            }
        }
        let ch = message[i..].chars().next().unwrap_or_default();
        out.push(ch);
        i += ch.len_utf8().max(1);
    }
    out
}

pub fn info(message: impl Into<String>) {
    let message = redact(&message.into());
    log::info!("[device] {}", message);
    record("info", message);
}

pub fn warn(message: impl Into<String>) {
    let message = redact(&message.into());
    log::warn!("[device] {}", message);
    record("warn", message);
}

pub fn error(message: impl Into<String>) {
    let message = redact(&message.into());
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
        record("info", redact(&message.into()));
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

    #[test]
    fn door_secrets_and_biometrics_are_redacted() {
        let line = "Sent command #7: DATA UPDATE user CardNo=12345678\tPin=42\tPassword=9876\tName=Abebe";
        assert_eq!(
            redact(line),
            "Sent command #7: DATA UPDATE user CardNo=[redacted 8]\tPin=42\tPassword=[redacted 4]\tName=Abebe"
        );
        assert_eq!(
            redact("biodata Pin=42\tNo=0\tTmp=QUJDREVGRw==\nnext"),
            "biodata Pin=42\tNo=0\tTmp=[redacted 12]\nnext"
        );
        assert_eq!(redact("user 42: Card=0011, Passwd=1, ok"), "user 42: Card=[redacted 4], Passwd=[redacted 1], ok");
        assert_eq!(redact("POST /iclock/cdata?SN=ABC&card=99"), "POST /iclock/cdata?SN=ABC&card=[redacted 2]");
    }

    #[test]
    fn similar_field_names_and_empty_values_are_left_alone() {
        assert_eq!(redact("CardType=3\tVCard=5\tPassword=\tPin=1"), "CardType=3\tVCard=5\tPassword=\tPin=1");
        assert_eq!(redact("no secrets here"), "no secrets here");
    }
}
