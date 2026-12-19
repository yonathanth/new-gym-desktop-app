//! Who may pass the door.
//!
//! The terminal enforces access locally — it must, since the gym PC may be off — so
//! every piece of app-side state has to compile down to just two fields the device
//! understands: an enable flag and a validity window.
//!
//! The validity window is the important half. Pushing an expiry *date* rather than
//! sending a "block now" signal at expiry means an expired member is refused by the
//! terminal's own clock even if this computer is asleep, crashed, or unplugged. A
//! signal-on-expiry design fails open in exactly those cases. The enable flag then
//! covers the states a date cannot express: freezes, suspensions, and usage caps.
//!
//! This module is deliberately pure. It touches no database and no network so the
//! subscription rules can be tested exhaustively without a device on the desk.

use chrono::{DateTime, Utc};

/// Members and staff share one PIN namespace on the terminal, so staff are offset
/// clear of any plausible member id. The mapping is still stored in
/// `device_enrollment`, which stays the source of truth — this is only the allocator
/// for a subject that does not have a PIN yet.
pub const STAFF_PIN_OFFSET: i64 = 900_000_000;

/// Default PIN for a subject. The terminal accepts up to 14 digits, so there is
/// ample room above the offset.
pub fn default_pin(subject_type: &str, subject_id: i64) -> String {
    match subject_type {
        "staff" => (STAFF_PIN_OFFSET + subject_id).to_string(),
        _ => subject_id.to_string(),
    }
}

/// Why a subject is or is not allowed through. Surfaced in the door audit log.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AccessReason {
    Active,
    Expired,
    Frozen,
    Pending,
    Inactive,
    UsageExhausted,
    StaffActive,
    StaffSuspended,
    StaffTerminated,
    /// Let in on a day pass: until a set number of hours after it was bought.
    DayPass,
}

impl AccessReason {
    pub fn as_str(self) -> &'static str {
        match self {
            AccessReason::Active => "active",
            AccessReason::Expired => "expired",
            AccessReason::Frozen => "frozen",
            AccessReason::Pending => "pending",
            AccessReason::Inactive => "inactive",
            AccessReason::UsageExhausted => "usage_exhausted",
            AccessReason::StaffActive => "staff_active",
            AccessReason::StaffSuspended => "staff_suspended",
            AccessReason::StaffTerminated => "staff_terminated",
            AccessReason::DayPass => "day_pass",
        }
    }
}

/// The two fields a terminal actually stores, plus the reason for the audit trail.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeviceUserState {
    pub enabled: bool,
    pub valid_to: Option<DateTime<Utc>>,
    pub reason: AccessReason,
}

#[derive(Debug, Clone)]
pub struct MemberAccessInput {
    pub status: String,
    pub subscription_end_date: DateTime<Utc>,
    pub subscription_used_count: i64,
    pub max_usage_count: Option<i64>,
    /// The length of a renewal already paid ahead, if one is waiting. The next period
    /// takes over the moment this one runs out, so the door must not close in between.
    pub renewal_period_days: Option<i64>,
}

#[derive(Debug, Clone)]
pub struct StaffAccessInput {
    pub status: String,
    pub access_valid_to: Option<DateTime<Utc>>,
}

/// Maps a member's subscription state onto the terminal's access fields.
///
/// `valid_to` is carried through even when the member is blocked, so that lifting a
/// freeze does not also silently grant access past the paid-for end date.
/// A walk-in's day pass: in until `expires_at`, which the terminal enforces by its own
/// clock, then out.
pub fn day_pass_state(expires_at: DateTime<Utc>, now: DateTime<Utc>) -> DeviceUserState {
    if now < expires_at {
        DeviceUserState { enabled: true, valid_to: Some(expires_at), reason: AccessReason::DayPass }
    } else {
        DeviceUserState { enabled: false, valid_to: Some(expires_at), reason: AccessReason::Expired }
    }
}

/// A member who bought a day pass is let in until it ends, whatever their membership
/// says (lapsed, pending, frozen, out of visits): they paid for today. Someone already
/// allowed in keeps their own, longer access.
pub fn with_day_pass(state: DeviceUserState, day_pass_until: Option<DateTime<Utc>>, now: DateTime<Utc>) -> DeviceUserState {
    match day_pass_until {
        Some(until) if until > now && !state.enabled => {
            DeviceUserState { enabled: true, valid_to: Some(until), reason: AccessReason::DayPass }
        }
        _ => state,
    }
}

#[cfg(test)]
mod day_pass_tests {
    use super::*;
    use chrono::TimeZone;

    #[test]
    fn a_lapsed_member_with_a_day_pass_is_let_in_until_it_ends() {
        let now = Utc.with_ymd_and_hms(2026, 11, 24, 9, 0, 0).unwrap();
        let until = now + chrono::Duration::hours(8);
        let lapsed = DeviceUserState { enabled: false, valid_to: Some(now), reason: AccessReason::Expired };
        let s = with_day_pass(lapsed.clone(), Some(until), now);
        assert!(s.enabled);
        assert_eq!(s.valid_to, Some(until));
        assert_eq!(s.reason, AccessReason::DayPass);
        assert_eq!(with_day_pass(lapsed.clone(), Some(now - chrono::Duration::hours(1)), now), lapsed, "a pass run out changes nothing");
        assert_eq!(with_day_pass(lapsed.clone(), None, now), lapsed);
        let active = DeviceUserState { enabled: true, valid_to: Some(now + chrono::Duration::days(20)), reason: AccessReason::Active };
        assert_eq!(with_day_pass(active.clone(), Some(until), now), active, "a member already in keeps their own access");
    }
}

pub fn member_access_state(input: &MemberAccessInput, now: DateTime<Utc>) -> DeviceUserState {
    // With the next period paid for, access runs to its end; the hand-over happens in
    // the app when the member is next seen or the status engine runs.
    let valid_to = Some(match input.renewal_period_days {
        Some(days) => input.subscription_end_date + chrono::Duration::days(days),
        None => input.subscription_end_date,
    });
    let renewal_waiting = input.renewal_period_days.is_some();

    // A usage-capped package is exhausted independently of the calendar. The device
    // cannot count sessions against our rules, so this one has to be an enable flag.
    let usage_exhausted = match input.max_usage_count {
        Some(max) => input.subscription_used_count >= max,
        None => false,
    };

    match input.status.as_str() {
        "active" if renewal_waiting => {
            DeviceUserState { enabled: true, valid_to, reason: AccessReason::Active }
        }
        "active" => {
            if input.subscription_end_date <= now {
                // Status has not caught up with the calendar yet; the status engine
                // will flip it on its next run. Block now rather than wait for it.
                DeviceUserState { enabled: false, valid_to, reason: AccessReason::Expired }
            } else if usage_exhausted {
                DeviceUserState { enabled: false, valid_to, reason: AccessReason::UsageExhausted }
            } else {
                DeviceUserState { enabled: true, valid_to, reason: AccessReason::Active }
            }
        }
        "frozen" => DeviceUserState { enabled: false, valid_to, reason: AccessReason::Frozen },
        "pending" => DeviceUserState { enabled: false, valid_to, reason: AccessReason::Pending },
        // Covers "inactive" and any status this build does not know about: an
        // unrecognised state must never be treated as permission to enter.
        _ => DeviceUserState { enabled: false, valid_to, reason: AccessReason::Inactive },
    }
}

/// Maps a staff member's employment state onto the terminal's access fields.
///
/// Lateness deliberately plays no part here. `record_staff_scan` reports a late
/// arrival as a message; turning that into a locked door would leave a late employee
/// standing outside the gym they are meant to open.
pub fn staff_access_state(input: &StaffAccessInput, now: DateTime<Utc>) -> DeviceUserState {
    match input.status.as_str() {
        "active" => {
            if let Some(valid_to) = input.access_valid_to {
                if valid_to <= now {
                    return DeviceUserState {
                        enabled: false,
                        valid_to: Some(valid_to),
                        reason: AccessReason::StaffTerminated,
                    };
                }
            }
            DeviceUserState {
                enabled: true,
                valid_to: input.access_valid_to,
                reason: AccessReason::StaffActive,
            }
        }
        "suspended" => DeviceUserState {
            enabled: false,
            valid_to: input.access_valid_to,
            reason: AccessReason::StaffSuspended,
        },
        _ => DeviceUserState {
            enabled: false,
            valid_to: input.access_valid_to,
            reason: AccessReason::StaffTerminated,
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::Duration;

    fn now() -> DateTime<Utc> {
        DateTime::parse_from_rfc3339("2026-09-19T09:00:00Z")
            .unwrap()
            .with_timezone(&Utc)
    }

    fn member(status: &str, days_left: i64) -> MemberAccessInput {
        MemberAccessInput {
            status: status.to_string(),
            subscription_end_date: now() + Duration::days(days_left),
            subscription_used_count: 0,
            max_usage_count: None,
            renewal_period_days: None,
        }
    }

    #[test]
    fn a_renewal_paid_ahead_keeps_the_door_open_past_the_current_end() {
        let mut m = member("active", -1);
        m.renewal_period_days = Some(30);
        let state = member_access_state(&m, now());
        assert!(state.enabled, "the next period is paid for");
        assert_eq!(state.valid_to, Some(now() + Duration::days(29)));

        let mut spent = member("active", 10);
        spent.max_usage_count = Some(8);
        spent.subscription_used_count = 8;
        spent.renewal_period_days = Some(30);
        assert!(member_access_state(&spent, now()).enabled);
    }

    #[test]
    fn a_renewal_paid_ahead_does_not_open_the_door_for_a_frozen_member() {
        let mut m = member("frozen", 10);
        m.renewal_period_days = Some(30);
        assert!(!member_access_state(&m, now()).enabled);
    }

    #[test]
    fn member_and_staff_pins_cannot_collide() {
        assert_eq!(default_pin("member", 42), "42");
        assert_eq!(default_pin("staff", 42), "900000042");
        // The offset must clear any member id a gym could plausibly reach.
        assert_ne!(default_pin("member", 42), default_pin("staff", 42));
    }

    #[test]
    fn active_member_in_date_is_allowed_until_their_end_date() {
        let state = member_access_state(&member("active", 10), now());
        assert!(state.enabled);
        assert_eq!(state.reason, AccessReason::Active);
        assert_eq!(state.valid_to, Some(now() + Duration::days(10)));
    }

    #[test]
    fn member_past_their_end_date_is_blocked_even_if_status_says_active() {
        // The status engine runs on a schedule, so the stored status lags the calendar
        // between runs. The door must not lag with it.
        let state = member_access_state(&member("active", -1), now());
        assert!(!state.enabled);
        assert_eq!(state.reason, AccessReason::Expired);
    }

    #[test]
    fn frozen_member_is_blocked_but_keeps_their_paid_end_date() {
        let state = member_access_state(&member("frozen", 10), now());
        assert!(!state.enabled);
        assert_eq!(state.reason, AccessReason::Frozen);
        assert_eq!(
            state.valid_to,
            Some(now() + Duration::days(10)),
            "unfreezing must not extend access past the paid period"
        );
    }

    #[test]
    fn pending_and_inactive_members_are_blocked() {
        assert!(!member_access_state(&member("pending", 30), now()).enabled);
        assert!(!member_access_state(&member("inactive", 30), now()).enabled);
    }

    #[test]
    fn unknown_status_fails_closed() {
        let state = member_access_state(&member("some_future_status", 30), now());
        assert!(!state.enabled, "an unrecognised status must never open the door");
    }

    #[test]
    fn member_who_used_their_whole_session_package_is_blocked() {
        let mut input = member("active", 30);
        input.max_usage_count = Some(12);
        input.subscription_used_count = 12;
        let state = member_access_state(&input, now());
        assert!(!state.enabled);
        assert_eq!(state.reason, AccessReason::UsageExhausted);
    }

    #[test]
    fn member_with_sessions_remaining_is_allowed() {
        let mut input = member("active", 30);
        input.max_usage_count = Some(12);
        input.subscription_used_count = 11;
        assert!(member_access_state(&input, now()).enabled);
    }

    #[test]
    fn active_staff_have_no_expiry_by_default() {
        let state = staff_access_state(
            &StaffAccessInput { status: "active".into(), access_valid_to: None },
            now(),
        );
        assert!(state.enabled);
        assert_eq!(state.valid_to, None);
    }

    #[test]
    fn suspended_and_terminated_staff_are_blocked() {
        for status in ["suspended", "terminated"] {
            let state = staff_access_state(
                &StaffAccessInput { status: status.into(), access_valid_to: None },
                now(),
            );
            assert!(!state.enabled, "{} staff must not pass", status);
        }
    }

    #[test]
    fn staff_past_their_employment_end_are_blocked() {
        let state = staff_access_state(
            &StaffAccessInput {
                status: "active".into(),
                access_valid_to: Some(now() - Duration::days(1)),
            },
            now(),
        );
        assert!(!state.enabled);
        assert_eq!(state.reason, AccessReason::StaffTerminated);
    }
}
