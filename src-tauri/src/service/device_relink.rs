//! Relink all: rebuilds the app's member/staff <-> device-user links from the users
//! the terminal says it holds.
//!
//! For restoring from a backup that did not carry the links, and for people enrolled
//! directly at the terminal under their app ID. It reads only what the app already
//! cached from the terminal and writes only app records: nothing is sent to the
//! terminal, so the door's own users, faces and fingers are untouched.
//!
//! A device user is linked only when its ID is the one the app would have issued
//! (the member ID, or the staff offset plus the staff ID) and its name agrees with
//! the app's. Everything else is reported for someone to look at.

use serde::Serialize;
use sqlx::Row;

use crate::repository::device_access::ROSTER_CURRENT;
use crate::repository::RepositoryContext;
use crate::service::device_policy::STAFF_PIN_OFFSET;

#[derive(Debug, Serialize, Clone)]
pub struct RelinkItem {
    pub device_pin: String,
    pub device_name: Option<String>,
    pub subject_type: Option<String>,
    pub subject_id: Option<i64>,
    pub app_name: Option<String>,
}

#[derive(Debug, Serialize, Default)]
pub struct RelinkResult {
    /// Linked by this run.
    pub linked: Vec<RelinkItem>,
    /// The ID points at someone whose name does not match the terminal's.
    pub name_mismatch: Vec<RelinkItem>,
    /// No member or staff record has this device user's ID.
    pub no_record: Vec<RelinkItem>,
    /// The person this ID points at is already linked to a different device user.
    pub already_linked_elsewhere: Vec<RelinkItem>,
    /// Users in the terminal's latest list.
    pub roster_size: i64,
    /// When that list began arriving; None if the terminal has never sent one.
    pub roster_read_at: Option<String>,
}

#[derive(Debug, thiserror::Error)]
pub enum RelinkError {
    #[error("{0}")]
    NotConfigured(String),
    #[error("Relink all is switched off. A manager can turn it on in Settings.")]
    Disabled,
    #[error("database_error: {0}")]
    Database(#[from] sqlx::Error),
}

/// Lowercase, single-spaced: how two spellings of one name are compared.
fn normalize(name: &str) -> String {
    name.split_whitespace()
        .map(str::to_lowercase)
        .collect::<Vec<_>>()
        .join(" ")
}

/// Whether the terminal's name for someone is the app's. Terminals cut long names,
/// so a device name that is the start of the app's counts when it is long enough
/// not to match by accident.
pub fn names_agree(device: &str, app: &str) -> bool {
    let (d, a) = (normalize(device), normalize(app));
    if d.is_empty() || a.is_empty() {
        return false;
    }
    d == a || (d.chars().count() >= 10 && a.starts_with(&d))
}

/// Which app record a device user ID would belong to under the app's own scheme.
pub fn subject_for_pin(pin: &str) -> Option<(&'static str, i64)> {
    let n: i64 = pin.trim().parse().ok()?;
    if n <= 0 {
        None
    } else if n > STAFF_PIN_OFFSET {
        Some(("staff", n - STAFF_PIN_OFFSET))
    } else if n < STAFF_PIN_OFFSET {
        Some(("member", n))
    } else {
        None
    }
}

pub async fn relink_all(repo_ctx: &RepositoryContext) -> Result<RelinkResult, RelinkError> {
    let pool = &repo_ctx.pool;
    if !crate::repository::settings::relink_enabled(pool).await? {
        return Err(RelinkError::Disabled);
    }
    let terminal = crate::repository::device::get_primary(pool)
        .await?
        .ok_or_else(|| RelinkError::NotConfigured("No access terminal is configured".into()))?;

    let mut result = RelinkResult::default();
    result.roster_read_at = sqlx::query_scalar(
        "SELECT CAST(roster_answer_started_at AS TEXT) FROM device_terminal WHERE id = ?",
    )
    .bind(terminal.id)
    .fetch_one(pool)
    .await?;
    result.roster_size = sqlx::query_scalar(&format!(
        "SELECT COUNT(*) FROM device_roster r WHERE r.terminal_id = ? AND {}",
        ROSTER_CURRENT
    ))
    .bind(terminal.id)
    .fetch_one(pool)
    .await?;

    // Device users on the terminal now that no app record is linked to.
    let unlinked = sqlx::query(&format!(
        "SELECT r.device_pin, r.device_name, r.start_time, r.end_time, r.disabled, \
                CAST(r.seen_at AS TEXT) \
           FROM device_roster r \
          WHERE r.terminal_id = ? AND {} \
            AND NOT EXISTS (SELECT 1 FROM device_enrollment e \
                             WHERE e.terminal_id = r.terminal_id AND e.device_pin = r.device_pin) \
          ORDER BY r.device_pin",
        ROSTER_CURRENT
    ))
    .bind(terminal.id)
    .fetch_all(pool)
    .await?;

    let mut tx = pool.begin().await?;
    for row in unlinked {
        let pin: String = row.get(0);
        let device_name: Option<String> = row.get(1);
        let start_time: Option<String> = row.get(2);
        let end_time: Option<String> = row.get(3);
        let disabled: i64 = row.get(4);
        let seen_at: Option<String> = row.get(5);

        let mut item = RelinkItem {
            device_pin: pin.clone(),
            device_name: device_name.clone(),
            subject_type: None,
            subject_id: None,
            app_name: None,
        };

        let Some((subject_type, subject_id)) = subject_for_pin(&pin) else {
            result.no_record.push(item);
            continue;
        };
        item.subject_type = Some(subject_type.to_string());
        item.subject_id = Some(subject_id);

        let app_name: Option<String> = sqlx::query_scalar(&format!(
            "SELECT full_name FROM {} WHERE id = ?",
            if subject_type == "staff" { "staff" } else { "member" }
        ))
        .bind(subject_id)
        .fetch_optional(&mut *tx)
        .await?;
        let Some(app_name) = app_name else {
            result.no_record.push(item);
            continue;
        };
        item.app_name = Some(app_name.clone());

        let linked_elsewhere: Option<String> = sqlx::query_scalar(
            "SELECT device_pin FROM device_enrollment \
              WHERE terminal_id = ? AND subject_type = ? AND subject_id = ?",
        )
        .bind(terminal.id)
        .bind(subject_type)
        .bind(subject_id)
        .fetch_optional(&mut *tx)
        .await?;
        if linked_elsewhere.is_some() {
            result.already_linked_elsewhere.push(item);
            continue;
        }

        if !names_agree(device_name.as_deref().unwrap_or(""), &app_name) {
            result.name_mismatch.push(item);
            continue;
        }

        // What the terminal holds for them now: faces and fingers (the fact of
        // them; the terminal keeps the templates).
        let bios: Vec<(String, i64)> = sqlx::query_as(
            "SELECT b.method, b.finger_index FROM device_roster_bio b \
              WHERE b.terminal_id = ? AND b.device_pin = ? \
                AND b.seen_at >= COALESCE((SELECT t.roster_answer_started_at FROM device_terminal t \
                                            WHERE t.id = b.terminal_id), '')",
        )
        .bind(terminal.id)
        .bind(&pin)
        .fetch_all(&mut *tx)
        .await?;

        sqlx::query(
            "INSERT INTO device_enrollment \
               (terminal_id, subject_type, subject_id, device_pin, enroll_state, enrolled_at, \
                device_name, device_start_time, device_end_time, device_disabled, \
                device_snapshot_at, last_seen_on_device_at) \
             VALUES (?, ?, ?, ?, ?, CASE WHEN ? THEN ? END, ?, ?, ?, ?, ?, ?)",
        )
        .bind(terminal.id)
        .bind(subject_type)
        .bind(subject_id)
        .bind(&pin)
        .bind(if bios.is_empty() { "pending" } else { "enrolled" })
        .bind(!bios.is_empty())
        .bind(&seen_at)
        .bind(&device_name)
        .bind(&start_time)
        .bind(&end_time)
        .bind(disabled)
        .bind(&seen_at)
        .bind(&seen_at)
        .execute(&mut *tx)
        .await?;
        let enrollment_id: i64 = sqlx::query_scalar("SELECT last_insert_rowid()")
            .fetch_one(&mut *tx)
            .await?;

        for (method, finger_index) in bios {
            sqlx::query(
                "INSERT OR IGNORE INTO device_credential \
                   (enrollment_id, method, finger_index, state, enrolled_at) \
                 VALUES (?, ?, ?, 'enrolled', ?)",
            )
            .bind(enrollment_id)
            .bind(&method)
            .bind(finger_index)
            .bind(&seen_at)
            .execute(&mut *tx)
            .await?;
        }

        // The "unknown on device" finding for this user has been dealt with.
        sqlx::query(
            "UPDATE device_drift SET state = 'resolved' \
              WHERE terminal_id = ? AND device_pin = ? AND state = 'open'",
        )
        .bind(terminal.id)
        .bind(&pin)
        .execute(&mut *tx)
        .await?;

        result.linked.push(item);
    }
    tx.commit().await?;
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ids_map_to_the_record_the_app_would_have_issued_them_for() {
        assert_eq!(subject_for_pin("57"), Some(("member", 57)));
        assert_eq!(subject_for_pin("900000012"), Some(("staff", 12)));
        assert_eq!(subject_for_pin("A12"), None);
        assert_eq!(subject_for_pin("0"), None);
    }

    #[test]
    fn names_match_ignoring_case_spacing_and_a_cut_off_tail() {
        assert!(names_agree("abebe  KEBEDE", "Abebe Kebede"));
        assert!(names_agree("Abebe Kebede Ta", "Abebe Kebede Tadesse"));
        assert!(!names_agree("Abebe", "Abebe Kebede"), "too short to trust as a cut-off name");
        assert!(!names_agree("Sara Tadesse", "Abebe Kebede"));
        assert!(!names_agree("", "Abebe Kebede"));
    }
}
