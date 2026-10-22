//! Field-by-field comparison of what the app says about each person with what the
//! terminal says it holds for them.
//!
//! The roster lists answer "is this person on the door at all". This answers the
//! harder question for everyone who is: does the door hold the *right* record? A
//! name edited on the device, an expiry that never got pushed, a member blocked in
//! the app who the door still admits, a fingerprint the app shows as registered that
//! the terminal lost. Each of these fails silently at the door, and none of them is
//! visible from either side alone.
//!
//! The expected values come from the same code that builds the record sent to the
//! terminal (`member_access_state` / `staff_access_state` and `access_window`), so the
//! audit cannot drift into disagreeing with what the app actually sends.

use crate::repository::device_access::ROSTER_CURRENT;
use crate::repository::RepositoryContext;
use crate::service::device_policy::{
    member_access_state, staff_access_state, MemberAccessInput, StaffAccessInput,
};
use crate::service::device_protocol as proto;
use chrono::{DateTime, Utc};
use serde::Serialize;
use std::collections::{BTreeSet, HashMap};

/// One way a person's terminal record disagrees with the app.
#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct AuditIssue {
    /// `name` | `expiry` | `access` | `disabled` | `bio_missing` | `bio_extra`
    pub kind: &'static str,
    /// What the app holds, ready to display.
    pub app: String,
    /// What the terminal holds, ready to display.
    pub device: String,
}

/// A person on both sides whose records disagree.
#[derive(Debug, Clone, Serialize)]
pub struct AuditDifference {
    pub subject_type: String,
    pub subject_id: i64,
    pub full_name: String,
    pub status: Option<String>,
    pub device_pin: String,
    pub issues: Vec<AuditIssue>,
}

#[derive(Debug, Clone, Serialize)]
pub struct AuditResult {
    pub differences: Vec<AuditDifference>,
    /// People on both sides whose records match in every field checked.
    pub in_sync: usize,
    /// False when the terminal has not reported any biometrics, in which case
    /// biometrics are not compared: absence would prove nothing.
    pub biometrics_compared: bool,
}

/// The app's view of one person, reduced to what the terminal record carries.
#[derive(Debug, Clone)]
pub struct AppSide {
    pub name: String,
    pub enabled: bool,
    /// `EndTime` the app would send: `0` for open-ended, else `YYYYMMDD`.
    pub end: String,
    pub bios: BTreeSet<(String, i64)>,
}

/// The terminal's view of the same person.
#[derive(Debug, Clone)]
pub struct DeviceSide {
    pub name: Option<String>,
    pub end: Option<String>,
    pub disabled: bool,
    pub bios: BTreeSet<(String, i64)>,
}

fn normalize_name(name: &str) -> String {
    name.split_whitespace().collect::<Vec<_>>().join(" ").to_lowercase()
}

/// Terminals cap the name field (commonly 24 characters) and cut the rest, so a
/// long name that arrives shortened is still the same name.
fn names_match(app: &str, device: &str) -> bool {
    let (a, d) = (normalize_name(app), normalize_name(device));
    if a == d {
        return true;
    }
    !d.is_empty() && d.chars().count() >= 20 && a.starts_with(&d)
}

fn bio_label(method: &str, index: i64) -> String {
    if method == "finger" {
        format!("Fingerprint {}", index + 1)
    } else {
        "Face".to_string()
    }
}

/// `20261020` as `20/10/2026`; `0` as open-ended.
fn display_date(raw: &str) -> String {
    let raw = raw.trim();
    if raw == "0" {
        return "no expiry".to_string();
    }
    if raw.len() == 8 && raw.chars().all(|c| c.is_ascii_digit()) {
        return format!("{}/{}/{}", &raw[6..8], &raw[4..6], &raw[0..4]);
    }
    raw.to_string()
}

/// A terminal `EndTime` that still admits someone on `today` (`YYYYMMDD`).
fn end_admits(end: &str, today: &str) -> bool {
    let end = end.trim();
    end == "0" || end >= today
}

/// Every way `device` disagrees with `app`. Pure, so it is tested without a device.
pub fn compare(app: &AppSide, device: &DeviceSide, today: &str, compare_bios: bool) -> Vec<AuditIssue> {
    let mut issues = Vec::new();

    let device_name = device.name.clone().unwrap_or_default();
    if !names_match(&app.name, &device_name) {
        issues.push(AuditIssue {
            kind: "name",
            app: app.name.clone(),
            device: if device_name.trim().is_empty() {
                "(no name)".to_string()
            } else {
                device_name
            },
        });
    }

    // Access is judged on what the door would do today, not on the exact string:
    // a blocked member is sent a window that closed in 2000, but any window that has
    // already closed blocks them just as well.
    let device_end = device.end.clone().unwrap_or_default();
    let device_admits = !device_end.is_empty() && end_admits(&device_end, today);
    if app.enabled != device_admits {
        issues.push(AuditIssue {
            kind: "access",
            app: if app.enabled {
                format!("allowed, {}", display_date(&app.end))
            } else {
                "blocked".to_string()
            },
            device: if device_end.is_empty() {
                "no validity window".to_string()
            } else if device_admits {
                format!("allowed, {}", display_date(&device_end))
            } else {
                format!("blocked (window ended {})", display_date(&device_end))
            },
        });
    } else if app.enabled && device_end.trim() != app.end {
        // Both allow entry today, but they will stop at different times.
        issues.push(AuditIssue {
            kind: "expiry",
            app: display_date(&app.end),
            device: display_date(&device_end),
        });
    }

    // The app never disables a user; the flag can only have been set at the terminal.
    if device.disabled {
        issues.push(AuditIssue {
            kind: "disabled",
            app: "enabled".to_string(),
            device: "disabled at the terminal".to_string(),
        });
    }

    if compare_bios {
        for (method, index) in app.bios.difference(&device.bios) {
            issues.push(AuditIssue {
                kind: "bio_missing",
                app: format!("{} registered", bio_label(method, *index)),
                device: "not on the terminal".to_string(),
            });
        }
        for (method, index) in device.bios.difference(&app.bios) {
            issues.push(AuditIssue {
                kind: "bio_extra",
                app: "not registered in the app".to_string(),
                device: format!("{} on the terminal", bio_label(method, *index)),
            });
        }
    }

    issues
}

/// Audits every person linked to the primary terminal and reported by it.
///
/// A fixed handful of queries regardless of membership size: each side is read in
/// bulk and joined in memory, rather than looked up person by person.
pub async fn audit(repo: &RepositoryContext, terminal_id: i64) -> Result<AuditResult, sqlx::Error> {
    let pool = &repo.pool;
    let now = Utc::now();
    let today = now.format("%Y%m%d").to_string();

    // Linked people the terminal currently reports, with its record of them.
    let linked: Vec<(String, i64, String, Option<String>, Option<String>, i64)> =
        sqlx::query_as(&format!(
            "SELECT e.subject_type, e.subject_id, e.device_pin, r.device_name, r.end_time, r.disabled \
               FROM device_enrollment e \
               JOIN device_roster r \
                 ON r.terminal_id = e.terminal_id AND r.device_pin = e.device_pin \
              WHERE e.terminal_id = ? AND {}",
            ROSTER_CURRENT
        ))
        .bind(terminal_id)
        .fetch_all(pool)
        .await?;

    let members: Vec<(i64, String, String, DateTime<Utc>, i64, Option<i64>, Option<i64>)> = sqlx::query_as(
        "SELECT m.id, m.full_name, m.status, m.subscription_end_date, m.subscription_used_count, \
                s.max_usage_count, qs.period \
           FROM member m LEFT JOIN service s ON m.service_id = s.id \
           LEFT JOIN member_queued_plan q ON q.member_id = m.id \
           LEFT JOIN service qs ON qs.id = q.service_id \
          WHERE m.id IN (SELECT subject_id FROM device_enrollment \
                          WHERE terminal_id = ? AND subject_type = 'member')",
    )
    .bind(terminal_id)
    .fetch_all(pool)
    .await?;

    let staff: Vec<(i64, String, Option<String>, Option<DateTime<Utc>>)> = sqlx::query_as(
        "SELECT id, full_name, status, access_valid_to FROM staff \
          WHERE id IN (SELECT subject_id FROM device_enrollment \
                        WHERE terminal_id = ? AND subject_type = 'staff')",
    )
    .bind(terminal_id)
    .fetch_all(pool)
    .await?;

    let app_bios: Vec<(String, i64, String, i64)> = sqlx::query_as(
        "SELECT e.subject_type, e.subject_id, c.method, c.finger_index \
           FROM device_credential c JOIN device_enrollment e ON e.id = c.enrollment_id \
          WHERE e.terminal_id = ? AND c.state = 'enrolled' AND c.method IN ('face', 'finger')",
    )
    .bind(terminal_id)
    .fetch_all(pool)
    .await?;

    let device_bios: Vec<(String, String, i64)> = sqlx::query_as(&format!(
        "SELECT r.device_pin, r.method, r.finger_index FROM device_roster_bio r \
          WHERE r.terminal_id = ? AND {}",
        ROSTER_CURRENT
    ))
    .bind(terminal_id)
    .fetch_all(pool)
    .await?;

    // (name, status, access decision) keyed by subject.
    let mut app_people: HashMap<(String, i64), (String, Option<String>, bool, String)> =
        HashMap::new();
    for (id, name, status, end_date, used, max_usage, renewal_days) in members {
        let state = member_access_state(
            &MemberAccessInput {
                status: status.clone(),
                subscription_end_date: end_date,
                subscription_used_count: used,
                max_usage_count: max_usage,
                renewal_period_days: renewal_days,
            },
            now,
        );
        let (_, end) = proto::access_window(state.enabled, None, state.valid_to);
        app_people.insert(("member".to_string(), id), (name, Some(status), state.enabled, end));
    }
    for (id, name, status, access_valid_to) in staff {
        let state = staff_access_state(
            &StaffAccessInput {
                status: status.clone().unwrap_or_else(|| "active".to_string()),
                access_valid_to,
            },
            now,
        );
        let (_, end) = proto::access_window(state.enabled, None, state.valid_to);
        app_people.insert(("staff".to_string(), id), (name, status, state.enabled, end));
    }

    let mut app_bio_map: HashMap<(String, i64), BTreeSet<(String, i64)>> = HashMap::new();
    for (st, sid, method, idx) in app_bios {
        app_bio_map.entry((st, sid)).or_default().insert((method, idx));
    }
    let biometrics_compared = !device_bios.is_empty();
    let mut device_bio_map: HashMap<String, BTreeSet<(String, i64)>> = HashMap::new();
    for (pin, method, idx) in device_bios {
        device_bio_map.entry(pin).or_default().insert((method, idx));
    }

    let mut differences = Vec::new();
    let mut in_sync = 0;
    for (subject_type, subject_id, pin, device_name, device_end, disabled) in linked {
        let key = (subject_type.clone(), subject_id);
        // A link whose person is gone is the orphan cleanup's job, not a difference.
        let Some((name, status, enabled, end)) = app_people.get(&key) else {
            continue;
        };
        let app = AppSide {
            name: name.clone(),
            enabled: *enabled,
            end: end.clone(),
            bios: app_bio_map.get(&key).cloned().unwrap_or_default(),
        };
        let device = DeviceSide {
            name: device_name,
            end: device_end,
            disabled: disabled != 0,
            bios: device_bio_map.get(&pin).cloned().unwrap_or_default(),
        };
        let issues = compare(&app, &device, &today, biometrics_compared);
        if issues.is_empty() {
            in_sync += 1;
        } else {
            differences.push(AuditDifference {
                subject_type,
                subject_id,
                full_name: name.clone(),
                status: status.clone(),
                device_pin: pin,
                issues,
            });
        }
    }
    differences.sort_by(|a, b| a.full_name.to_lowercase().cmp(&b.full_name.to_lowercase()));

    Ok(AuditResult {
        differences,
        in_sync,
        biometrics_compared,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bios(items: &[(&str, i64)]) -> BTreeSet<(String, i64)> {
        items.iter().map(|(m, i)| (m.to_string(), *i)).collect()
    }

    fn app(end: &str, enabled: bool) -> AppSide {
        AppSide { name: "Abebe Kebede".into(), enabled, end: end.into(), bios: bios(&[("face", 0)]) }
    }

    fn device(end: &str) -> DeviceSide {
        DeviceSide {
            name: Some("Abebe Kebede".into()),
            end: Some(end.into()),
            disabled: false,
            bios: bios(&[("face", 0)]),
        }
    }

    const TODAY: &str = "20260926";

    fn kinds(issues: &[AuditIssue]) -> Vec<&'static str> {
        issues.iter().map(|i| i.kind).collect()
    }

    #[test]
    fn matching_records_have_no_issues() {
        assert!(compare(&app("20261020", true), &device("20261020"), TODAY, true).is_empty());
    }

    #[test]
    fn different_expiry_is_reported_when_both_allow_entry() {
        let issues = compare(&app("20261020", true), &device("20261101"), TODAY, true);
        assert_eq!(kinds(&issues), vec!["expiry"]);
        assert_eq!(issues[0].app, "20/10/2026");
        assert_eq!(issues[0].device, "01/11/2026");
    }

    #[test]
    fn blocked_in_app_but_admitted_by_door_is_access_issue() {
        let issues = compare(&app("20000102", false), &device("20261020"), TODAY, true);
        assert_eq!(kinds(&issues), vec!["access"]);
    }

    #[test]
    fn any_closed_window_counts_as_blocked() {
        assert!(compare(&app("20000102", false), &device("20250101"), TODAY, true).is_empty());
    }

    #[test]
    fn allowed_in_app_but_expired_on_door_is_access_issue() {
        let issues = compare(&app("20261020", true), &device("20260901"), TODAY, true);
        assert_eq!(kinds(&issues), vec!["access"]);
    }

    #[test]
    fn open_ended_matches_zero() {
        assert!(compare(&app("0", true), &device("0"), TODAY, true).is_empty());
    }

    #[test]
    fn name_differences_ignore_case_spacing_and_truncation() {
        let mut d = device("20261020");
        d.name = Some("  abebe   KEBEDE ".into());
        assert!(compare(&app("20261020", true), &d, TODAY, true).is_empty());

        let mut long_app = app("20261020", true);
        long_app.name = "Abebe Kebede Tesfaye Woldemariam".into();
        d.name = Some("Abebe Kebede Tesfaye Wo".into());
        assert!(compare(&long_app, &d, TODAY, true).is_empty());

        d.name = Some("Someone Else".into());
        assert_eq!(kinds(&compare(&long_app, &d, TODAY, true)), vec!["name"]);
    }

    #[test]
    fn biometric_mismatches_both_ways() {
        let mut a = app("20261020", true);
        a.bios = bios(&[("face", 0), ("finger", 1)]);
        let mut d = device("20261020");
        d.bios = bios(&[("face", 0), ("finger", 3)]);
        let issues = compare(&a, &d, TODAY, true);
        assert_eq!(kinds(&issues), vec!["bio_missing", "bio_extra"]);
        assert_eq!(issues[0].app, "Fingerprint 2 registered");
        assert_eq!(issues[1].device, "Fingerprint 4 on the terminal");
    }

    #[test]
    fn biometrics_skipped_when_terminal_reported_none() {
        let mut d = device("20261020");
        d.bios.clear();
        assert!(compare(&app("20261020", true), &d, TODAY, false).is_empty());
    }

    #[test]
    fn disabled_at_terminal_is_reported() {
        let mut d = device("20261020");
        d.disabled = true;
        assert_eq!(kinds(&compare(&app("20261020", true), &d, TODAY, true)), vec!["disabled"]);
    }
}
