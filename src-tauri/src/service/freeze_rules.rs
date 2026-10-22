//! Freeze limits on plans and add-ons, checked before a freeze.
//!
//! Advisory only: the result says whether this freeze would go past the limits and
//! why, and the screen shows it; the desk can still go ahead. Limits count within
//! the current subscription period, so a renewal starts fresh.

use crate::repository::freeze_history::{self, FreezeHistoryRecord};
use crate::repository::RepositoryContext;
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq)]
pub struct FreezeRule {
    /// The shortest a single freeze should be. Judged on each freeze on its own,
    /// whatever `mode` says about the other two.
    #[serde(default)]
    pub min_days: Option<i64>,
    pub max_days: Option<i64>,
    pub max_count: Option<i64>,
    /// "any": warn when either limit is passed. "all": only when both are.
    pub mode: String,
}

impl FreezeRule {
    pub fn is_set(&self) -> bool {
        self.min_days.is_some() || self.max_days.is_some() || self.max_count.is_some()
    }
}

#[derive(Debug, Serialize)]
pub struct FreezeHistoryDto {
    pub id: i64,
    pub kind: String,
    pub subscription_id: Option<i64>,
    pub plan_name: Option<String>,
    pub start_date: String,
    pub planned_until: Option<String>,
    pub planned_days: Option<i64>,
    pub ended_at: Option<String>,
    pub days_used: i64,
    pub ongoing: bool,
    pub reason: Option<String>,
}

impl FreezeHistoryDto {
    fn from_record(r: FreezeHistoryRecord, now: DateTime<Utc>) -> Self {
        Self {
            days_used: freeze_history::days_used(&r, now),
            ongoing: r.ended_at.is_none(),
            id: r.id,
            kind: r.kind,
            subscription_id: r.subscription_id,
            plan_name: r.plan_name,
            start_date: r.start_date.to_rfc3339(),
            planned_until: r.planned_until.map(|d| d.to_rfc3339()),
            planned_days: r.planned_days,
            ended_at: r.ended_at.map(|d| d.to_rfc3339()),
            reason: r.reason,
        }
    }
}

#[derive(Debug, Serialize)]
pub struct FreezeCheckDto {
    pub rule: FreezeRule,
    /// Start of the period the limits count within.
    pub period_start: String,
    pub used_days: i64,
    pub used_count: i64,
    /// Totals if this freeze goes ahead (days unknown for an open-ended freeze).
    pub projected_days: Option<i64>,
    pub projected_count: i64,
    /// One line per limit this freeze would pass; empty when it is within the rule.
    pub warnings: Vec<String>,
    /// Would this freeze be outside the rule (combining limits by the rule's mode)?
    pub over_limit: bool,
    /// Days the current freeze has lasted, when one is running.
    pub current_frozen_days: Option<i64>,
    /// Unfreezing now would end the running freeze before the minimum.
    pub early_unfreeze: bool,
    pub history: Vec<FreezeHistoryDto>,
}

/// Which limits a freeze would pass. Pure, so the combining rule is tested directly.
pub fn evaluate(
    rule: &FreezeRule,
    used_days: i64,
    used_count: i64,
    planned_days: Option<i64>,
) -> (Vec<String>, bool) {
    let mut passed: Vec<(bool, String)> = Vec::new();

    if let Some(max) = rule.max_days {
        match planned_days {
            Some(days) => {
                let total = used_days + days;
                passed.push((
                    total > max,
                    format!("{} of {} freeze days used; this adds {}, making {}.", used_days, max, days, total),
                ));
            }
            // An open-ended freeze can only be judged on what is already used.
            None => passed.push((
                used_days >= max,
                format!("{} of {} freeze days already used, and this freeze has no end date.", used_days, max),
            )),
        }
    }
    if let Some(max) = rule.max_count {
        let total = used_count + 1;
        passed.push((
            total > max,
            format!("This would be freeze {} of {} allowed.", total, max),
        ));
    }

    // Too short is its own finding, whatever the mode says about the totals. An
    // open-ended freeze has no length yet, so it cannot be too short.
    let too_short = match (rule.min_days, planned_days) {
        (Some(min), Some(days)) if days < min => Some(format!(
            "This freeze is {} day{}; the minimum is {}.",
            days,
            if days == 1 { "" } else { "s" },
            min
        )),
        _ => None,
    };

    let over = !passed.is_empty()
        && if rule.mode == "all" {
            passed.iter().all(|(p, _)| *p)
        } else {
            passed.iter().any(|(p, _)| *p)
        };
    let mut warnings: Vec<String> = too_short.iter().cloned().collect();
    if over {
        warnings.extend(passed.into_iter().filter(|(p, _)| *p).map(|(_, m)| m));
    }
    (warnings, over || too_short.is_some())
}

/// Whether ending a freeze that has run `frozen_days` would be before the minimum.
pub fn ends_early(rule: &FreezeRule, frozen_days: i64) -> bool {
    matches!(rule.min_days, Some(min) if frozen_days < min)
}

async fn rule_for(repo: &RepositoryContext, table: &str, plan_id: Option<i64>) -> Result<FreezeRule, sqlx::Error> {
    let Some(id) = plan_id else {
        return Ok(FreezeRule { mode: "any".into(), ..Default::default() });
    };
    let row: Option<(Option<i64>, Option<i64>, Option<i64>, String)> = sqlx::query_as(&format!(
        "SELECT freeze_min_days, freeze_max_days, freeze_max_count, COALESCE(freeze_rule_mode, 'any') FROM {} WHERE id = ?",
        table
    ))
    .bind(id)
    .fetch_optional(&repo.pool)
    .await?;
    Ok(row
        .map(|(min_days, max_days, max_count, mode)| FreezeRule { min_days, max_days, max_count, mode })
        .unwrap_or(FreezeRule { mode: "any".into(), ..Default::default() }))
}

/// Everything a freeze dialog shows: the rule, what has been used this period, what
/// this freeze would make it, and the history.
///
/// `subscription_id` selects an add-on subscription; without it, the membership.
pub async fn check(
    repo: &RepositoryContext,
    member_id: i64,
    subscription_id: Option<i64>,
    planned_days: Option<i64>,
) -> Result<FreezeCheckDto, sqlx::Error> {
    let now = Utc::now();
    let (rule, period_start) = match subscription_id {
        Some(sid) => {
            let (plan_id, start): (i64, DateTime<Utc>) = sqlx::query_as(
                "SELECT additional_service_id, start_date FROM member_additional_subscription WHERE id = ?",
            )
            .bind(sid)
            .fetch_one(&repo.pool)
            .await?;
            (rule_for(repo, "additional_service", Some(plan_id)).await?, start)
        }
        None => {
            let (plan_id, start): (Option<i64>, DateTime<Utc>) =
                sqlx::query_as("SELECT service_id, subscription_start_date FROM member WHERE id = ?")
                    .bind(member_id)
                    .fetch_one(&repo.pool)
                    .await?;
            (rule_for(repo, "service", plan_id).await?, start)
        }
    };

    let in_period = freeze_history::list_in_period(&repo.pool, member_id, subscription_id, period_start).await?;
    let used_days: i64 = in_period.iter().map(|r| freeze_history::days_used(r, now)).sum();
    let used_count = in_period.len() as i64;
    let (warnings, over_limit) = evaluate(&rule, used_days, used_count, planned_days);
    let current_frozen_days = in_period
        .iter()
        .find(|r| r.ended_at.is_none())
        .map(|r| freeze_history::days_used(r, now));
    let early_unfreeze = current_frozen_days.is_some_and(|d| ends_early(&rule, d));

    // The dialog shows the whole history for this membership / add-on, not just
    // this period, so earlier terms are visible too.
    let all = freeze_history::list_for_member(&repo.pool, member_id).await?;
    let history = all
        .into_iter()
        .filter(|r| match subscription_id {
            Some(sid) => r.kind == "addon" && r.subscription_id == Some(sid),
            None => r.kind == "membership",
        })
        .map(|r| FreezeHistoryDto::from_record(r, now))
        .collect();

    Ok(FreezeCheckDto {
        rule,
        period_start: period_start.to_rfc3339(),
        used_days,
        used_count,
        projected_days: planned_days.map(|d| used_days + d),
        projected_count: used_count + 1,
        warnings,
        over_limit,
        current_frozen_days,
        early_unfreeze,
        history,
    })
}

/// A member's whole freeze history (memberships and add-ons), newest first.
pub async fn history(repo: &RepositoryContext, member_id: i64) -> Result<Vec<FreezeHistoryDto>, sqlx::Error> {
    let now = Utc::now();
    Ok(freeze_history::list_for_member(&repo.pool, member_id)
        .await?
        .into_iter()
        .map(|r| FreezeHistoryDto::from_record(r, now))
        .collect())
}

pub async fn get_rule(repo: &RepositoryContext, kind: &str, plan_id: i64) -> Result<FreezeRule, sqlx::Error> {
    rule_for(repo, table_for(kind), Some(plan_id)).await
}

pub async fn set_rule(repo: &RepositoryContext, kind: &str, plan_id: i64, rule: &FreezeRule) -> Result<(), sqlx::Error> {
    let mode = if rule.mode == "all" { "all" } else { "any" };
    sqlx::query(&format!(
        "UPDATE {} SET freeze_min_days = ?, freeze_max_days = ?, freeze_max_count = ?, freeze_rule_mode = ? WHERE id = ?",
        table_for(kind)
    ))
    .bind(rule.min_days.filter(|d| *d > 0))
    .bind(rule.max_days.filter(|d| *d > 0))
    .bind(rule.max_count.filter(|c| *c > 0))
    .bind(mode)
    .bind(plan_id)
    .execute(&repo.pool)
    .await?;
    Ok(())
}

/// Only two tables carry rules; anything else is the membership plan.
fn table_for(kind: &str) -> &'static str {
    if kind == "addon" {
        "additional_service"
    } else {
        "service"
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rule(days: Option<i64>, count: Option<i64>, mode: &str) -> FreezeRule {
        FreezeRule { min_days: None, max_days: days, max_count: count, mode: mode.into() }
    }

    fn with_min(min: i64, r: FreezeRule) -> FreezeRule {
        FreezeRule { min_days: Some(min), ..r }
    }

    #[test]
    fn a_freeze_shorter_than_the_minimum_is_flagged() {
        let r = with_min(7, rule(None, None, "any"));
        let (w, over) = evaluate(&r, 0, 0, Some(3));
        assert!(over);
        assert_eq!(w, vec!["This freeze is 3 days; the minimum is 7.".to_string()]);
        assert!(!evaluate(&r, 0, 0, Some(7)).1, "exactly the minimum is fine");
        assert!(!evaluate(&r, 0, 0, None).1, "an open-ended freeze is not too short");
    }

    #[test]
    fn the_minimum_is_judged_whatever_the_mode_says_about_totals() {
        // "all" needs both totals passed; a too-short freeze is flagged regardless.
        let r = with_min(7, rule(Some(30), Some(3), "all"));
        let (w, over) = evaluate(&r, 0, 0, Some(2));
        assert!(over);
        assert_eq!(w.len(), 1);
    }

    #[test]
    fn unfreezing_before_the_minimum_is_early() {
        let r = with_min(7, rule(None, None, "any"));
        assert!(ends_early(&r, 3));
        assert!(!ends_early(&r, 7));
        assert!(!ends_early(&rule(None, None, "any"), 0), "no minimum, never early");
    }

    #[test]
    fn no_rule_never_warns() {
        let (w, over) = evaluate(&rule(None, None, "any"), 90, 9, Some(30));
        assert!(w.is_empty() && !over);
    }

    #[test]
    fn days_limit_counts_what_this_freeze_adds() {
        let r = rule(Some(30), None, "any");
        assert!(!evaluate(&r, 10, 1, Some(20)).1, "exactly at the limit is allowed");
        let (w, over) = evaluate(&r, 10, 1, Some(21));
        assert!(over);
        assert_eq!(w.len(), 1);
    }

    #[test]
    fn count_limit_counts_this_freeze() {
        let r = rule(None, Some(2), "any");
        assert!(!evaluate(&r, 0, 1, Some(5)).1);
        assert!(evaluate(&r, 0, 2, Some(5)).1);
    }

    #[test]
    fn any_mode_warns_on_either_limit() {
        let r = rule(Some(30), Some(3), "any");
        let (w, over) = evaluate(&r, 0, 3, Some(5));
        assert!(over);
        assert_eq!(w.len(), 1, "only the limit actually passed is listed");
    }

    #[test]
    fn all_mode_warns_only_when_both_pass() {
        let r = rule(Some(30), Some(3), "all");
        assert!(!evaluate(&r, 0, 3, Some(5)).1, "count passed, days not");
        let (w, over) = evaluate(&r, 28, 3, Some(5));
        assert!(over);
        assert_eq!(w.len(), 2);
    }

    #[test]
    fn open_ended_freeze_is_judged_on_days_already_used() {
        let r = rule(Some(30), None, "any");
        assert!(!evaluate(&r, 10, 0, None).1);
        assert!(evaluate(&r, 30, 0, None).1);
    }
}
