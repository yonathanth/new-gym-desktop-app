//! Slows down PIN guessing at the sign-in screen.
//!
//! PINs are short, so without this every account falls to a few thousand tries.
//! After `FREE_ATTEMPTS` wrong PINs in a row an account is locked for `BASE_LOCK`,
//! doubling with each further failure up to `MAX_LOCK`; a correct PIN clears it.
//!
//! Held in memory on purpose: it needs no schema change, and restarting the app to
//! reset it already costs an attacker far more time than the lock does.

use std::collections::HashMap;
use std::sync::Mutex;
use std::time::{Duration, Instant};

const FREE_ATTEMPTS: u32 = 5;
const BASE_LOCK: Duration = Duration::from_secs(30);
const MAX_LOCK: Duration = Duration::from_secs(15 * 60);

#[derive(Default)]
struct Record {
    failures: u32,
    locked_until: Option<Instant>,
}

#[derive(Default)]
pub struct LoginThrottle {
    accounts: Mutex<HashMap<String, Record>>,
}

fn key(username: &str) -> String {
    username.trim().to_lowercase()
}

impl LoginThrottle {
    /// How long `username` must still wait, or `None` if it may try now.
    pub fn locked_for(&self, username: &str, now: Instant) -> Option<Duration> {
        let accounts = self.accounts.lock().ok()?;
        let until = accounts.get(&key(username))?.locked_until?;
        until.checked_duration_since(now).filter(|d| !d.is_zero())
    }

    pub fn record_failure(&self, username: &str, now: Instant) {
        let Ok(mut accounts) = self.accounts.lock() else { return };
        let record = accounts.entry(key(username)).or_default();
        record.failures = record.failures.saturating_add(1);
        if record.failures >= FREE_ATTEMPTS {
            let doublings = (record.failures - FREE_ATTEMPTS).min(16);
            let lock = BASE_LOCK.saturating_mul(1 << doublings).min(MAX_LOCK);
            record.locked_until = Some(now + lock);
        }
    }

    pub fn record_success(&self, username: &str) {
        if let Ok(mut accounts) = self.accounts.lock() {
            accounts.remove(&key(username));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn locks_after_free_attempts_and_doubles() {
        let t = LoginThrottle::default();
        let now = Instant::now();
        for _ in 0..FREE_ATTEMPTS - 1 {
            t.record_failure("Front", now);
        }
        assert_eq!(t.locked_for("front", now), None);

        t.record_failure(" FRONT ", now);
        assert_eq!(t.locked_for("front", now), Some(BASE_LOCK));
        assert_eq!(t.locked_for("front", now + BASE_LOCK), None);

        t.record_failure("front", now);
        assert_eq!(t.locked_for("front", now), Some(BASE_LOCK * 2));
    }

    #[test]
    fn lock_is_capped() {
        let t = LoginThrottle::default();
        let now = Instant::now();
        for _ in 0..100 {
            t.record_failure("front", now);
        }
        assert_eq!(t.locked_for("front", now), Some(MAX_LOCK));
    }

    #[test]
    fn success_clears_and_accounts_are_separate() {
        let t = LoginThrottle::default();
        let now = Instant::now();
        for _ in 0..FREE_ATTEMPTS {
            t.record_failure("front", now);
        }
        assert!(t.locked_for("front", now).is_some());
        assert_eq!(t.locked_for("manager", now), None);

        t.record_success("front");
        assert_eq!(t.locked_for("front", now), None);
    }
}
