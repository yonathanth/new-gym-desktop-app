//! Renewing a membership before it runs out.
//!
//! The payment is booked the day it is taken; the period it pays for waits in
//! `member_queued_plan` and takes over when the current one ends, by date or, on a
//! visit-limited plan, by visits. Until then the member keeps their current plan,
//! visit count and dates, so nothing about the period they already paid for moves.

use chrono::{DateTime, Duration, Utc};
use serde::{Deserialize, Serialize};

use crate::repository::{
    financial as financial_repo, plan_history, service as service_repo,
    subscription_change as repo, RepositoryContext,
};
use crate::service::financial::CreateTransactionInput;
use crate::service::status::{
    discounted_charge, trainer_add_on_payment, validate_trainer_add_on_amount, StatusError,
};

#[derive(Debug, Deserialize)]
pub struct RenewAheadInput {
    pub new_service_id: i64,
    pub payment_method_id: Option<i64>,
    #[serde(default)]
    pub includes_trainer: Option<bool>,
    #[serde(default)]
    pub trainer_add_on_amount: Option<f64>,
    #[serde(default)]
    pub discount_code: Option<String>,
    /// Set only by the online payments inbox; see `status::ReactivateMemberInput`.
    #[serde(skip)]
    pub prepaid: Option<crate::service::status::Prepaid>,
}

/// A renewal waiting to start, with the dates it is expected to cover.
#[derive(Debug, Serialize)]
pub struct QueuedPlanDto {
    #[serde(flatten)]
    pub plan: repo::QueuedPlan,
    /// When it takes over, as things stand: the current period's end. Visits running
    /// out first, or a freeze, moves it.
    pub expected_start: DateTime<Utc>,
    pub expected_end: DateTime<Utc>,
}

pub async fn get_queued_plan(
    repo_ctx: &RepositoryContext,
    member_id: i64,
) -> Result<Option<QueuedPlanDto>, StatusError> {
    let Some(plan) = repo::queued_plan(&repo_ctx.pool, member_id).await? else {
        return Ok(None);
    };
    let (end,): (DateTime<Utc>,) = sqlx::query_as("SELECT subscription_end_date FROM member WHERE id = ?")
        .bind(member_id)
        .fetch_one(&repo_ctx.pool)
        .await?;
    Ok(Some(QueuedPlanDto {
        expected_end: end + Duration::days(plan.period_days),
        expected_start: end,
        plan,
    }))
}

/// Takes a renewal from a member who is still active (or frozen) and queues the
/// period it pays for behind the current one.
pub async fn renew_ahead(
    repo_ctx: &RepositoryContext,
    member_id: i64,
    input: RenewAheadInput,
    queued_by: Option<&str>,
) -> Result<QueuedPlanDto, StatusError> {
    let member = crate::service::member::get_member_by_id(repo_ctx, member_id).await?;
    if member.status != "active" && member.status != "frozen" {
        return Err(StatusError::InvalidTransition(match member.status.as_str() {
            "inactive" => "This member's plan has already ended. Use Reactivate instead.".into(),
            "pending" => "This member has not started yet. Use Activate instead.".into(),
            other => format!("A {} member cannot renew ahead", other),
        }));
    }
    if let Some(q) = repo::queued_plan(&repo_ctx.pool, member_id).await? {
        return Err(StatusError::InvalidTransition(format!(
            "{} already has a renewal paid ahead ({}). It has to start, or be cancelled, before another is taken.",
            member.full_name, q.service_name
        )));
    }

    let service = service_repo::get_service_by_id(&repo_ctx.pool, input.new_service_id)
        .await
        .map_err(|_| StatusError::Validation("Service not found".into()))?;
    if service.status != "active" {
        return Err(StatusError::Validation(format!("'{}' is no longer on sale", service.name)));
    }
    if crate::service::member::is_group_plan(&repo_ctx.pool, service.id).await? {
        return Err(StatusError::Validation(crate::service::member::GROUP_PLAN_REFUSAL.to_string()));
    }
    validate_trainer_add_on_amount(input.trainer_add_on_amount)?;

    // The discount is checked before anything is written: a code that cannot be used
    // on this plan refuses the renewal with the reason.
    let charge = match &input.prepaid {
        Some(p) => p.charge(),
        None => discounted_charge(repo_ctx, service.price, input.discount_code.as_deref(), service.id)
            .await
            .map_err(StatusError::Validation)?,
    };
    let discount_id = charge.discount_id;
    let release_discount = || async {
        if let Some(id) = discount_id {
            let _ = crate::repository::discount::decrement_discount_usage(&repo_ctx.pool, id).await;
        }
    };

    // Queued before the payment so a second desk renewing the same member at the same
    // moment is refused by the primary key rather than both taking the money.
    if repo::insert_queued_plan(&repo_ctx.pool, member_id, service.id, queued_by).await.is_err() {
        release_discount().await;
        return Err(StatusError::InvalidTransition(format!(
            "{} already has a renewal paid ahead",
            member.full_name
        )));
    }

    let expected_start = member.subscription_end_date;
    let expected_end = expected_start + Duration::days(service.period);
    let category_id = financial_repo::get_income_category_by_name(&repo_ctx.pool, "Renewal")
        .await
        .ok()
        .flatten()
        .map(|c| c.id);
    let description = match (&input.prepaid, &charge.discount_code) {
        (Some(_), _) => format!("Online renewal paid ahead for {}", service.name),
        (None, Some(code)) => format!("Renewal paid ahead for {} (Discount: {})", service.name, code),
        (None, None) => format!("Renewal paid ahead for {}", service.name),
    };
    let mut payments = vec![CreateTransactionInput {
        transaction_type: "income".to_string(),
        amount: charge.amount,
        transaction_date: input.prepaid.as_ref().map_or_else(Utc::now, |p| p.paid_at),
        description,
        member_id: Some(member_id),
        service_id: Some(service.id),
        payment_method_id: input.prepaid.as_ref().map_or(input.payment_method_id, |p| p.payment_method_id),
        income_category_id: category_id,
        payment_status: Some("paid".to_string()),
        subscription_period_start: Some(expected_start),
        subscription_period_end: Some(expected_end),
        expense_category_id: None,
        vendor: None,
        receipt_url: None,
        notes: input.prepaid.as_ref().map(|p| p.note.clone()),
        reference_transaction_id: None,
        original_amount: charge.original_amount,
        discount_amount: charge.discount_amount,
        discount_id: charge.discount_id,
        discount_code: charge.discount_code,
        additional_service_id: None,
        usage_service_id: None,
    }];
    let trainer = trainer_add_on_payment(
        repo_ctx,
        member_id,
        input.payment_method_id,
        input.includes_trainer,
        input.trainer_add_on_amount,
    )
    .await;
    payments.extend(trainer);

    let booked = match crate::service::financial::book_payments(repo_ctx, payments).await {
        Ok(txs) => txs,
        Err(e) => {
            let _ = repo::delete_queued_plan(&repo_ctx.pool, member_id).await;
            release_discount().await;
            return Err(StatusError::Validation(crate::service::financial::payment_failed_message(&e)));
        }
    };
    let plan_tx = booked.iter().find(|t| t.service_id.is_some()).map(|t| t.id);
    let trainer_tx = booked.iter().find(|t| t.service_id.is_none()).map(|t| t.id);
    repo::link_queued_payments(&repo_ctx.pool, member_id, plan_tx, trainer_tx).await?;

    // The door keeps them in past the current end now that the next period is paid.
    let _ = crate::service::sync::mark_for_sync(&repo_ctx.pool, "member", member_id).await;
    crate::service::device_sync::queue_subject_sync_quiet(repo_ctx, "member", member_id).await;

    get_queued_plan(repo_ctx, member_id)
        .await?
        .ok_or(StatusError::NotFound)
}

/// Takes a renewal paid ahead back off the queue and refunds what was paid for it.
///
/// Nothing of the period was used, so all of it goes back, as returns against the
/// original payments: the takings show the money in and out, not a payment that
/// quietly vanished.
pub async fn cancel_renewal(
    repo_ctx: &RepositoryContext,
    member_id: i64,
    reason: &str,
    cancelled_by: Option<&str>,
) -> Result<(), StatusError> {
    let reason = reason.trim();
    if reason.is_empty() {
        return Err(StatusError::Validation("Give a reason for cancelling the renewal".into()));
    }
    let Some(q) = repo::queued_plan(&repo_ctx.pool, member_id).await? else {
        return Err(StatusError::NotFound);
    };

    let mut refunds = Vec::new();
    for tx_id in [q.transaction_id, q.trainer_transaction_id].into_iter().flatten() {
        let row: Option<(f64, Option<i64>, String)> = sqlx::query_as(
            "SELECT t.amount - COALESCE((SELECT SUM(r.amount) FROM \"transaction\" r \
                     WHERE r.reference_transaction_id = t.id \
                       AND r.transaction_type IN ('positive_return', 'negative_return')), 0), \
                    t.payment_method_id, t.description \
               FROM \"transaction\" t WHERE t.id = ?",
        )
        .bind(tx_id)
        .fetch_optional(&repo_ctx.pool)
        .await?;
        let Some((left, method, description)) = row else { continue };
        if left <= 0.005 {
            continue;
        }
        refunds.push(CreateTransactionInput {
            transaction_type: "negative_return".to_string(),
            amount: (left * 100.0).round() / 100.0,
            transaction_date: Utc::now(),
            description: format!("Refund: {} (renewal cancelled)", description),
            member_id: Some(member_id),
            service_id: None,
            payment_method_id: method,
            income_category_id: None,
            payment_status: None,
            subscription_period_start: None,
            subscription_period_end: None,
            expense_category_id: None,
            vendor: None,
            receipt_url: None,
            notes: Some(reason.to_string()),
            reference_transaction_id: Some(tx_id),
            original_amount: None,
            discount_amount: None,
            discount_id: None,
            discount_code: None,
            additional_service_id: None,
            usage_service_id: None,
        });
    }
    let refunded: f64 = refunds.iter().map(|r| r.amount).sum();
    crate::service::financial::book_payments(repo_ctx, refunds)
        .await
        .map_err(|e| StatusError::Validation(crate::service::financial::payment_failed_message(&e)))?;
    repo::delete_queued_plan(&repo_ctx.pool, member_id).await?;

    repo::record_correction(
        &repo_ctx.pool,
        repo::NewCorrection {
            member_id,
            kind: "plan",
            subscription_id: None,
            summary: format!(
                "Cancelled the renewal paid ahead for {}; refunded {:.2} ETB",
                q.service_name, refunded
            ),
            reason,
            detail: None,
            corrected_by: cancelled_by,
        },
    )
    .await?;

    let _ = crate::service::sync::mark_for_sync(&repo_ctx.pool, "member", member_id).await;
    crate::service::device_sync::queue_subject_sync_quiet(repo_ctx, "member", member_id).await;
    Ok(())
}

/// When a queued renewal should begin, given the current period, or `None` while the
/// current period still has days and visits left.
///
/// Days run out at the period's end, and the new one begins exactly there even when
/// this runs late, so a member is never charged for days between the two that nobody
/// switched them over. Visits can run out first; the new period then begins now.
pub(crate) fn due_start(
    end: DateTime<Utc>,
    used: i64,
    max_usage: Option<i64>,
    now: DateTime<Utc>,
) -> Option<DateTime<Utc>> {
    let visits_spent = max_usage.map_or(false, |m| used >= m);
    // The status engine counts whole days, so a period with under a day left is
    // already over to it; the hand-over has to happen at the same moment or the
    // member would be marked inactive for that last part day.
    let days_spent = (end - now).num_days() <= 0;
    if !visits_spent && !days_spent {
        return None;
    }
    if visits_spent && end > now {
        Some(now)
    } else {
        Some(end)
    }
}

/// Starts a member's queued renewal if the current period is over. Returns whether
/// it did. Called by the status engine before it would mark someone inactive.
pub async fn start_due_renewal(repo_ctx: &RepositoryContext, member_id: i64) -> Result<bool, StatusError> {
    let Some(q) = repo::queued_plan(&repo_ctx.pool, member_id).await? else {
        return Ok(false);
    };
    let row: Option<(String, DateTime<Utc>, i64, Option<i64>)> = sqlx::query_as(
        "SELECT m.status, m.subscription_end_date, m.subscription_used_count, s.max_usage_count \
           FROM member m LEFT JOIN service s ON s.id = m.service_id WHERE m.id = ?",
    )
    .bind(member_id)
    .fetch_optional(&repo_ctx.pool)
    .await?;
    let Some((status, end, used, max_usage)) = row else { return Ok(false) };
    // A frozen member's period is on hold; the freeze ending moves its end out first.
    if status != "active" {
        return Ok(false);
    }
    let Some(start) = due_start(end, used, max_usage, Utc::now()) else {
        return Ok(false);
    };
    let new_end = start + Duration::days(q.period_days);
    if !repo::start_queued_plan(&repo_ctx.pool, member_id, q.service_id, start, new_end).await? {
        return Ok(false);
    }

    plan_history::record_quiet(&repo_ctx.pool, member_id, plan_history::PeriodChange::Started).await;
    if let Some(tx) = q.transaction_id {
        plan_history::attach_payment(&repo_ctx.pool, member_id, tx).await;
        if let Err(e) = repo::set_transaction_period(&repo_ctx.pool, tx, start, new_end).await {
            log::warn!("renewal payment {} keeps its expected period: {}", tx, e);
        }
    }
    // Renewing on an individual plan is how someone carries on alone, as on reactivation.
    // A group plan here was queued by a group renewal, so they stay in their group.
    let group_renewal = crate::service::member::is_group_plan(&repo_ctx.pool, q.service_id)
        .await
        .unwrap_or(false);
    if !group_renewal {
        let _ = crate::repository::member_group::leave_current_group(&repo_ctx.pool, member_id).await;
    }
    let _ = crate::service::sync::mark_for_sync(&repo_ctx.pool, "member", member_id).await;
    crate::service::device_sync::queue_subject_sync_quiet(repo_ctx, "member", member_id).await;
    log::info!("Member {} moved onto the renewal paid ahead ({})", member_id, q.service_name);
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::due_start;
    use chrono::{Duration, TimeZone, Utc};

    #[test]
    fn nothing_starts_while_days_and_visits_remain() {
        let now = Utc.with_ymd_and_hms(2026, 10, 1, 12, 0, 0).unwrap();
        assert_eq!(due_start(now + Duration::days(5), 3, Some(10), now), None);
        assert_eq!(due_start(now + Duration::days(5), 0, None, now), None);
    }

    #[test]
    fn a_lapsed_period_hands_over_at_its_end_not_when_noticed() {
        let now = Utc.with_ymd_and_hms(2026, 10, 10, 9, 0, 0).unwrap();
        let end = now - Duration::days(3);
        assert_eq!(due_start(end, 0, None, now), Some(end), "the three days in between are the new period's");
    }

    #[test]
    fn the_last_part_day_hands_over_at_the_end() {
        let now = Utc.with_ymd_and_hms(2026, 10, 10, 9, 0, 0).unwrap();
        let end = now + Duration::hours(5);
        assert_eq!(due_start(end, 0, None, now), Some(end));
    }

    #[test]
    fn spent_visits_start_the_next_period_now() {
        let now = Utc.with_ymd_and_hms(2026, 10, 10, 9, 0, 0).unwrap();
        assert_eq!(due_start(now + Duration::days(12), 10, Some(10), now), Some(now));
    }
}
