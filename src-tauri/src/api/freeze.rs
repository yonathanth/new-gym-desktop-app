//! Freeze rules and freeze history.

use crate::api::error::ApiError;
use crate::service::audit;
use crate::service::freeze_rules::{self, FreezeCheckDto, FreezeHistoryDto, FreezeRule};
use crate::service::ServiceContext;
use tauri::State;

fn db(e: sqlx::Error) -> ApiError {
    ApiError::Database(e.to_string())
}

/// What a freeze dialog needs before the desk confirms: the rule, what has been
/// used this period, whether this freeze goes past it, and the history. Advisory:
/// nothing here stops the freeze.
#[tauri::command]
pub async fn api_freeze_check(
    svc: State<'_, ServiceContext>,
    member_id: i64,
    subscription_id: Option<i64>,
    planned_days: Option<i64>,
) -> Result<FreezeCheckDto, ApiError> {
    freeze_rules::check(&svc.repo, member_id, subscription_id, planned_days)
        .await
        .map_err(db)
}

/// A member's full freeze history: membership and add-ons.
#[tauri::command]
pub async fn api_freeze_history(
    svc: State<'_, ServiceContext>,
    member_id: i64,
) -> Result<Vec<FreezeHistoryDto>, ApiError> {
    freeze_rules::history(&svc.repo, member_id).await.map_err(db)
}

#[tauri::command]
pub async fn api_freeze_rule_get(
    svc: State<'_, ServiceContext>,
    kind: String,
    plan_id: i64,
) -> Result<FreezeRule, ApiError> {
    freeze_rules::get_rule(&svc.repo, &kind, plan_id).await.map_err(db)
}

#[tauri::command]
pub async fn api_freeze_rule_set(
    svc: State<'_, ServiceContext>,
    kind: String,
    plan_id: i64,
    rule: FreezeRule,
) -> Result<(), ApiError> {
    // A plan's freeze rule is saved with the plan from the service and add-on forms,
    // so whoever may create or edit plans may set it; settings.manage still may too.
    if !svc.has_perm("services.create") && !svc.has_perm("services.edit") {
        crate::api::error::require_perm(&svc, "settings.manage")?;
    }
    let before = freeze_rules::get_rule(&svc.repo, &kind, plan_id).await.map_err(db)?;
    freeze_rules::set_rule(&svc.repo, &kind, plan_id, &rule).await.map_err(db)?;
    let after = freeze_rules::get_rule(&svc.repo, &kind, plan_id).await.map_err(db)?;
    if before != after {
        let describe = |r: &FreezeRule| {
            let mut parts = Vec::new();
            let min = r.min_days.map(|d| format!("at least {} days a freeze", d));
            if let Some(d) = r.max_days {
                parts.push(format!("{} days", d));
            }
            if let Some(c) = r.max_count {
                parts.push(format!("{} freezes", c));
            }
            let totals = if parts.is_empty() {
                None
            } else {
                Some(parts.join(if r.mode == "all" { " and " } else { " or " }))
            };
            match (min, totals) {
                (None, None) => "no limit".to_string(),
                (None, Some(t)) => t,
                (Some(m), None) => m,
                (Some(m), Some(t)) => format!("{}; {}", m, t),
            }
        };
        audit::record(
            &svc,
            audit::Entry {
                area: if kind == "addon" { audit::AREA_ADDON } else { audit::AREA_SERVICE },
                action: "update",
                entity_type: Some(if kind == "addon" { "additional_service" } else { "service" }),
                entity_id: Some(plan_id),
                summary: format!("Freeze rule set to {}", describe(&after)),
                detail: audit::diff(
                    &serde_json::to_value(&before).unwrap_or_default(),
                    &serde_json::to_value(&after).unwrap_or_default(),
                ),
            },
        )
        .await;
    }
    Ok(())
}
