//! The start-up check that the computer's date looks right.
//!
//! Most gyms run this offline, so there is no true time to compare against. What the
//! app can know is the latest time it has trusted: a date well before that means the
//! clock was put back, and a date far past it probably means it was put forward. It
//! warns and nothing more; the desk can carry on.

use chrono::{DateTime, Duration, Utc};
use serde::Serialize;
use tauri::State;

use crate::api::error::{require_admin, ApiError};
use crate::service::{audit, ServiceContext};

fn db(e: sqlx::Error) -> ApiError {
    ApiError::Database(e.to_string())
}

/// How far behind the last trusted time the clock may be before it looks wrong.
const BEHIND_LIMIT_DAYS: i64 = 1;
/// How far past it. Longer, because a gym can simply be closed for a few days.
const AHEAD_LIMIT_DAYS: i64 = 7;

#[derive(Debug, Serialize)]
pub struct ClockCheck {
    /// "ok", "behind", "ahead" or "disabled".
    pub status: &'static str,
    pub now: DateTime<Utc>,
    pub last_trusted_at: Option<DateTime<Utc>>,
    pub enabled: bool,
}

fn judge(now: DateTime<Utc>, last: Option<DateTime<Utc>>) -> &'static str {
    match last {
        Some(l) if now < l - Duration::days(BEHIND_LIMIT_DAYS) => "behind",
        Some(l) if now > l + Duration::days(AHEAD_LIMIT_DAYS) => "ahead",
        _ => "ok",
    }
}

async fn read(svc: &ServiceContext) -> Result<(bool, Option<DateTime<Utc>>), sqlx::Error> {
    let _ = crate::repository::settings::get_or_init(&svc.repo.pool).await?;
    sqlx::query_as::<_, (i64, Option<DateTime<Utc>>)>(
        "SELECT clock_check_enabled, clock_last_trusted_at FROM system_settings LIMIT 1",
    )
    .fetch_one(&svc.repo.pool)
    .await
    .map(|(e, l)| (e != 0, l))
}

/// Compares the computer's date with the last trusted one. Changes nothing.
#[tauri::command]
pub async fn api_clock_check(svc: State<'_, ServiceContext>) -> Result<ClockCheck, ApiError> {
    let (enabled, last) = read(&svc).await.map_err(db)?;
    let now = Utc::now();
    Ok(ClockCheck {
        status: if enabled { judge(now, last) } else { "disabled" },
        now,
        last_trusted_at: last,
        enabled,
    })
}

/// Moves the trusted time up to now, never back. Called while the date looks right;
/// if it does not, nothing is stored, so a wrong date the desk carried on with never
/// becomes the reference the next start-up is judged against.
#[tauri::command]
pub async fn api_clock_trust_now(svc: State<'_, ServiceContext>) -> Result<(), ApiError> {
    let (enabled, last) = read(&svc).await.map_err(db)?;
    let now = Utc::now();
    if enabled && judge(now, last) != "ok" {
        return Ok(());
    }
    sqlx::query(
        "UPDATE system_settings SET clock_last_trusted_at = ? \
          WHERE id = (SELECT id FROM system_settings LIMIT 1) \
            AND (clock_last_trusted_at IS NULL OR clock_last_trusted_at < ?)",
    )
    .bind(now)
    .bind(now)
    .execute(&svc.repo.pool)
    .await
    .map_err(db)?;
    Ok(())
}

/// Someone saw the warning and chose to carry on with the date as it is.
#[tauri::command]
pub async fn api_clock_warning_ignored(svc: State<'_, ServiceContext>) -> Result<(), ApiError> {
    let (_, last) = read(&svc).await.map_err(db)?;
    audit::record(
        &svc,
        audit::Entry {
            area: audit::AREA_SETTINGS,
            action: "clock_warning_ignored",
            entity_type: None,
            entity_id: None,
            summary: format!(
                "Carried on with the computer date {} (last trusted {})",
                Utc::now().format("%Y-%m-%d %H:%M"),
                last.map(|l| l.format("%Y-%m-%d %H:%M").to_string()).unwrap_or_else(|| "never".into())
            ),
            detail: None,
        },
    )
    .await;
    Ok(())
}

/// Someone says the date is right after all (the gym really was closed that long, or
/// the reference itself came from a wrong clock). Resets the reference to now, even
/// backwards, and records who said so.
#[tauri::command]
pub async fn api_clock_confirm_correct(svc: State<'_, ServiceContext>) -> Result<(), ApiError> {
    let (_, last) = read(&svc).await.map_err(db)?;
    let now = Utc::now();
    sqlx::query("UPDATE system_settings SET clock_last_trusted_at = ? WHERE id = (SELECT id FROM system_settings LIMIT 1)")
        .bind(now)
        .execute(&svc.repo.pool)
        .await
        .map_err(db)?;
    audit::record(
        &svc,
        audit::Entry {
            area: audit::AREA_SETTINGS,
            action: "clock_confirmed",
            entity_type: None,
            entity_id: None,
            summary: format!(
                "Confirmed the computer date {} as correct (last trusted {})",
                now.format("%Y-%m-%d %H:%M"),
                last.map(|l| l.format("%Y-%m-%d %H:%M").to_string()).unwrap_or_else(|| "never".into())
            ),
            detail: None,
        },
    )
    .await;
    Ok(())
}

/// Switches the start-up date warning on or off. Admins only.
#[tauri::command]
pub async fn api_clock_check_set_enabled(svc: State<'_, ServiceContext>, enabled: bool) -> Result<(), ApiError> {
    require_admin(&svc)?;
    let _ = crate::repository::settings::get_or_init(&svc.repo.pool).await.map_err(db)?;
    sqlx::query("UPDATE system_settings SET clock_check_enabled = ? WHERE id = (SELECT id FROM system_settings LIMIT 1)")
        .bind(enabled as i64)
        .execute(&svc.repo.pool)
        .await
        .map_err(db)?;
    audit::record(
        &svc,
        audit::Entry {
            area: audit::AREA_SETTINGS,
            action: "update",
            entity_type: None,
            entity_id: None,
            summary: format!("Turned the start-up date warning {}", if enabled { "on" } else { "off" }),
            detail: None,
        },
    )
    .await;
    Ok(())
}

/// Opens Windows' Date & time settings so the desk can correct the clock.
#[tauri::command]
pub async fn api_clock_open_settings() -> Result<(), ApiError> {
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        std::process::Command::new("cmd")
            .args(["/C", "start", "", "ms-settings:dateandtime"])
            .creation_flags(CREATE_NO_WINDOW)
            .spawn()
            .map_err(|e| ApiError::Business(format!("Could not open the date settings: {}", e)))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_day_behind_or_a_week_ahead_looks_wrong() {
        let last = Utc::now();
        assert_eq!(judge(last, None), "ok", "nothing to compare against on first run");
        assert_eq!(judge(last - Duration::hours(20), Some(last)), "ok");
        assert_eq!(judge(last - Duration::hours(25), Some(last)), "behind");
        assert_eq!(judge(last + Duration::days(6), Some(last)), "ok");
        assert_eq!(judge(last + Duration::days(8), Some(last)), "ahead");
    }
}
