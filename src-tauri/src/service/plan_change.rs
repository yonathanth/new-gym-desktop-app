//! Changing a member's plan part way through a period.
//!
//! What they paid for the current period, times the share of it not yet used, is a
//! credit towards the new plan, which starts today. An upgrade pays the difference.
//! A downgrade leaves credit over; the admin's policy says whether that is allowed
//! and how it is settled: as extra days on the new plan, as a refund against the
//! original payments, or whichever the member prefers.
//!
//! The credit comes from what was actually paid (after any discount), never the list
//! price, and the server works out every figure itself; the screen only shows them.

use chrono::{DateTime, Duration, Utc};
use serde::{Deserialize, Serialize};

use crate::repository::{
    member as repo_member, plan_change as repo, plan_history, service as service_repo, RepositoryContext,
};
use crate::service::financial::CreateTransactionInput;
use crate::service::status::StatusError;

fn round2(v: f64) -> f64 {
    (v * 100.0).round() / 100.0
}

/// The share of the current period not yet used: by days, or by visits on a
/// visit-limited plan, whichever has less left.
pub(crate) fn unused_fraction(
    start: DateTime<Utc>,
    end: DateTime<Utc>,
    used: i64,
    max_usage: Option<i64>,
    now: DateTime<Utc>,
) -> f64 {
    let total = (end - start).num_seconds() as f64;
    let by_days = if total <= 0.0 {
        0.0
    } else {
        ((end - std::cmp::max(now, start)).num_seconds() as f64 / total).clamp(0.0, 1.0)
    };
    let by_visits = match max_usage {
        Some(m) if m > 0 => ((m - used) as f64 / m as f64).clamp(0.0, 1.0),
        _ => 1.0,
    };
    (by_days.min(by_visits) * 10_000.0).round() / 10_000.0
}

/// Days of the new plan a leftover credit buys, at its list price per day. Part days
/// are not given.
pub(crate) fn days_for_credit(leftover: f64, price: f64, period_days: i64) -> Option<i64> {
    if price <= 0.0 || period_days <= 0 {
        return None;
    }
    Some((leftover / (price / period_days as f64)).floor() as i64)
}

/// How the leftover from a downgrade may be settled under the admin's policy.
fn allowed_settlements(mode: &str) -> Vec<&'static str> {
    match mode {
        "days" => vec!["days"],
        "refund" => vec!["refund"],
        "choice" => vec!["days", "refund"],
        _ => vec![],
    }
}

/// The other way to upgrade: the new plan replaces the current period from its
/// original start, and everything paid for it counts toward the new price.
#[derive(Debug, Serialize)]
pub struct OriginalStartQuote {
    pub start: DateTime<Utc>,
    pub end: DateTime<Utc>,
    /// Everything paid for the current period.
    pub credit: f64,
    pub amount_due: f64,
}

#[derive(Debug, Serialize)]
pub struct PlanChangeQuote {
    pub from_service_id: i64,
    pub from_service_name: String,
    pub to_service_id: i64,
    pub to_service_name: String,
    /// What the current period is worth, and where that came from ("payment",
    /// "plan change", or "none" when nothing on record says what was paid).
    pub paid_basis: f64,
    pub basis_source: String,
    pub unused_fraction: f64,
    pub days_left: i64,
    pub visits_left: Option<i64>,
    pub credit: f64,
    pub new_price: f64,
    pub discount_amount: f64,
    pub discount_error: Option<String>,
    pub new_charge: f64,
    /// "upgrade", "even" or "downgrade".
    pub kind: String,
    /// What the member pays now (upgrade).
    pub amount_due: f64,
    /// Credit left over (downgrade).
    pub leftover: f64,
    /// For a downgrade: how it may be settled now ("days", "refund"); empty when
    /// downgrades are turned off.
    pub settlements: Vec<String>,
    /// For a downgrade: the extra days the leftover would buy, and the refund
    /// available. `None` when that way is not possible for this member.
    pub extra_days: Option<i64>,
    pub refundable: f64,
    pub new_start: DateTime<Utc>,
    pub new_end: DateTime<Utc>,
    /// Starting the new plan from the current period's start instead of today, when
    /// that is an upgrade with time still left in it. `None` otherwise.
    pub original: Option<OriginalStartQuote>,
}

/// Whether the new plan can replace the current period from its original start: only
/// as an upgrade (the member pays something on top of everything already paid), only
/// for a period that has begun, and only while the re-priced period still has days and
/// visits left.
pub(crate) fn original_start_option(
    start: DateTime<Utc>,
    new_period_days: i64,
    new_max_usage: Option<i64>,
    used: i64,
    paid: f64,
    new_charge: f64,
    now: DateTime<Utc>,
) -> Option<OriginalStartQuote> {
    let due = round2(new_charge - paid);
    let end = start + Duration::days(new_period_days);
    let visits_left = new_max_usage.map_or(true, |m| used < m);
    if start >= now || end <= now || !visits_left || due <= 0.005 {
        return None;
    }
    Some(OriginalStartQuote { start, end, credit: round2(paid), amount_due: due })
}

struct Context {
    member: crate::service::member::MemberDto,
    from: service_repo::ServiceRecord,
    to: service_repo::ServiceRecord,
}

async fn load(repo_ctx: &RepositoryContext, member_id: i64, new_service_id: i64) -> Result<Context, StatusError> {
    let member = crate::service::member::get_member_by_id(repo_ctx, member_id).await?;
    match member.status.as_str() {
        "active" => {}
        "frozen" => return Err(StatusError::InvalidTransition("Unfreeze the member before changing their plan.".into())),
        "inactive" => return Err(StatusError::InvalidTransition("This member's plan has ended. Use Reactivate to start them on a new one.".into())),
        _ => return Err(StatusError::InvalidTransition("Activate the member before changing their plan.".into())),
    }
    let Some(from_id) = member.service_id else {
        return Err(StatusError::Validation("This member has no plan to change from".into()));
    };
    if from_id == new_service_id {
        return Err(StatusError::Validation("That is the plan they are already on. To add time, use Renew Early.".into()));
    }
    if crate::repository::subscription_change::queued_plan(&repo_ctx.pool, member_id).await?.is_some() {
        return Err(StatusError::InvalidTransition(
            "This member has a renewal paid ahead. Cancel it before changing their plan.".into(),
        ));
    }
    let from = service_repo::get_service_by_id(&repo_ctx.pool, from_id).await?;
    let to = service_repo::get_service_by_id(&repo_ctx.pool, new_service_id)
        .await
        .map_err(|_| StatusError::Validation("Plan not found".into()))?;
    if to.status != "active" {
        return Err(StatusError::Validation(format!("'{}' is no longer on sale", to.name)));
    }
    for s in [&from, &to] {
        if crate::service::member::is_group_plan(&repo_ctx.pool, s.id).await? {
            return Err(StatusError::Validation(
                "Group plans change from the Groups page.".into(),
            ));
        }
    }
    Ok(Context { member, from, to })
}

/// Works out a change. `discount` is what the new plan's discount takes off (already
/// checked), or the reason it cannot be used.
async fn build_quote(
    repo_ctx: &RepositoryContext,
    c: &Context,
    discount: Result<f64, String>,
    now: DateTime<Utc>,
) -> Result<PlanChangeQuote, StatusError> {
    let m = &c.member;
    let (basis, source) = match repo::current_period_value(&repo_ctx.pool, m.id).await? {
        Some((v, s)) => (round2(v), s.to_string()),
        None => (0.0, "none".to_string()),
    };
    let fraction = unused_fraction(
        m.subscription_start_date,
        m.subscription_end_date,
        m.subscription_used_count,
        c.from.max_usage_count,
        now,
    );
    let credit = round2(basis * fraction);
    let (discount_amount, discount_error) = match discount {
        Ok(d) => (round2(d.clamp(0.0, c.to.price.max(0.0))), None),
        Err(e) => (0.0, Some(e)),
    };
    let new_charge = round2((c.to.price - discount_amount).max(0.0));
    let due = round2(new_charge - credit);
    let kind = if due > 0.005 {
        "upgrade"
    } else if due < -0.005 {
        "downgrade"
    } else {
        "even"
    };
    let leftover = if kind == "downgrade" { -due } else { 0.0 };

    let mode = repo::downgrade_mode(&repo_ctx.pool).await?;
    let refundable: f64 = repo::refundable_plan_payments(&repo_ctx.pool, m.id)
        .await?
        .iter()
        .map(|(_, room, _)| room)
        .sum();
    let extra_days = if kind == "downgrade" { days_for_credit(leftover, c.to.price, c.to.period) } else { None };
    let settlements: Vec<String> = if kind == "downgrade" {
        allowed_settlements(&mode)
            .into_iter()
            .filter(|s| match *s {
                "days" => extra_days.is_some(),
                "refund" => refundable + 0.005 >= leftover,
                _ => false,
            })
            .map(String::from)
            .collect()
    } else {
        Vec::new()
    };

    let days_left = std::cmp::max(0, (m.subscription_end_date - std::cmp::max(now, m.subscription_start_date)).num_days());
    let original = original_start_option(
        m.subscription_start_date,
        c.to.period,
        c.to.max_usage_count,
        m.subscription_used_count,
        basis,
        new_charge,
        now,
    );
    Ok(PlanChangeQuote {
        from_service_id: c.from.id,
        from_service_name: c.from.name.clone(),
        to_service_id: c.to.id,
        to_service_name: c.to.name.clone(),
        paid_basis: basis,
        basis_source: source,
        unused_fraction: fraction,
        days_left,
        visits_left: c.from.max_usage_count.map(|mx| std::cmp::max(0, mx - m.subscription_used_count)),
        credit,
        new_price: c.to.price,
        discount_amount,
        discount_error,
        new_charge,
        kind: kind.to_string(),
        amount_due: if kind == "upgrade" { due } else { 0.0 },
        leftover,
        settlements,
        extra_days,
        refundable: round2(refundable),
        new_start: now,
        new_end: now + Duration::days(c.to.period),
        original,
    })
}

/// What a change would come to, for the screen. Nothing is written and no discount
/// use is taken.
pub async fn quote(
    repo_ctx: &RepositoryContext,
    member_id: i64,
    new_service_id: i64,
    discount_code: Option<&str>,
) -> Result<PlanChangeQuote, StatusError> {
    let c = load(repo_ctx, member_id, new_service_id).await?;
    let discount = match discount_code.map(str::trim).filter(|s| !s.is_empty()) {
        None => Ok(0.0),
        Some(code) => match crate::service::discount::calculate_discount(
            repo_ctx,
            code,
            Some("membership"),
            Some(c.to.id),
            c.to.price,
        )
        .await
        {
            Ok(r) if r.is_valid => Ok(r.discount_amount),
            Ok(r) => Err(r.error_message.unwrap_or_else(|| "This discount cannot be used here.".into())),
            Err(_) => Err(format!("Discount code '{}' does not exist.", code)),
        },
    };
    build_quote(repo_ctx, &c, discount, Utc::now()).await
}

#[derive(Debug, Deserialize)]
pub struct ChangePlanInput {
    pub new_service_id: i64,
    pub payment_method_id: Option<i64>,
    #[serde(default)]
    pub discount_code: Option<String>,
    /// For a downgrade: "days" or "refund", as the policy allows.
    #[serde(default)]
    pub settlement: Option<String>,
    /// "today" (the default) or "original": an upgrade that replaces the current
    /// period from its start.
    #[serde(default)]
    pub start: Option<String>,
}

/// Changes the plan, books what it comes to, and records how it was worked out. All
/// or nothing: if a payment or refund cannot be saved, the member is put back as they
/// were.
pub async fn change_plan(
    repo_ctx: &RepositoryContext,
    member_id: i64,
    input: ChangePlanInput,
    changed_by: Option<&str>,
) -> Result<repo::PlanChangeRecord, StatusError> {
    let c = load(repo_ctx, member_id, input.new_service_id).await?;
    let now = Utc::now();

    // Priced without the discount first: a discount only applies when the member pays.
    let base = build_quote(repo_ctx, &c, Ok(0.0), now).await?;
    let from_original = match input.start.as_deref() {
        None | Some("today") => false,
        Some("original") => true,
        Some(other) => return Err(StatusError::Validation(format!("Unknown start '{}'", other))),
    };
    if from_original && base.original.is_none() {
        return Err(StatusError::Validation(
            "Starting from the original date is only for an upgrade on a period that is still running.".into(),
        ));
    }
    let code = input.discount_code.as_deref().map(str::trim).filter(|s| !s.is_empty());
    if code.is_some() && base.kind != "upgrade" && !from_original {
        return Err(StatusError::Validation(
            "A discount can only be used when the member pays something for the change.".into(),
        ));
    }
    let discount = crate::service::discount::apply(repo_ctx, code, Some(("membership", c.to.id)), c.to.price)
        .await
        .map_err(StatusError::Validation)?;
    let q = build_quote(repo_ctx, &c, Ok(discount.as_ref().map_or(0.0, |d| d.amount)), now).await?;
    let release = || async {
        crate::service::discount::release_use(repo_ctx, discount.as_ref()).await;
    };
    let pays = if from_original { q.original.is_some() } else { q.kind == "upgrade" };
    if !pays && discount.is_some() {
        release().await;
        return Err(StatusError::Validation(
            "With this discount the member would pay nothing, so it cannot be used on this change.".into(),
        ));
    }

    // How a downgrade's leftover is settled, as the policy allows.
    let settlement: &str = if from_original { "upgrade" } else { match q.kind.as_str() {
        "upgrade" => "upgrade",
        "even" => "even",
        _ => {
            if q.settlements.is_empty() {
                return Err(StatusError::Validation(
                    if repo::downgrade_mode(&repo_ctx.pool).await? == "off" {
                        "Moving to a cheaper plan part way through is turned off. Use Renew Early to switch when this period ends."
                    } else {
                        "The credit left over cannot be settled for this member (no refundable payment, or the plan has no price per day)."
                    }
                    .to_string(),
                ));
            }
            let chosen = input.settlement.as_deref().unwrap_or_else(|| q.settlements[0].as_str());
            if !q.settlements.iter().any(|s| s == chosen) {
                return Err(StatusError::Validation(format!(
                    "The leftover credit cannot be settled as '{}' here",
                    chosen
                )));
            }
            if chosen == "days" { "days" } else { "refund" }
        }
    } };
    let extra_days = if settlement == "days" { q.extra_days.unwrap_or(0) } else { 0 };
    let (new_start, new_end, credit, fraction, amount_due) = match (&q.original, from_original) {
        (Some(o), true) => (o.start, o.end, o.credit, 1.0, o.amount_due),
        _ => (now, q.new_end + Duration::days(extra_days), q.credit, q.unused_fraction, q.amount_due),
    };
    // What the new period is worth, for a later change in it.
    let period_value = if settlement == "days" { q.credit } else { q.new_charge };

    let snapshot = repo_member::snapshot_member(&repo_ctx.pool, member_id).await?;
    let undo = || async {
        let _ = repo_member::restore_member(&repo_ctx.pool, &snapshot).await;
        crate::service::discount::release_use(repo_ctx, discount.as_ref()).await;
    };

    // Started today: the old period ends now and the new one begins. From the original
    // start: the period on record becomes the new plan, from the same day.
    if let Err(e) = async {
        if from_original {
            repo::switch_plan(&repo_ctx.pool, member_id, c.to.id, new_start, new_end, false).await?;
            plan_history::record(&repo_ctx.pool, member_id, plan_history::PeriodChange::Adjusted).await
        } else {
            repo::close_latest_period(&repo_ctx.pool, member_id, now).await?;
            repo::switch_plan(&repo_ctx.pool, member_id, c.to.id, now, new_end, true).await?;
            plan_history::record(&repo_ctx.pool, member_id, plan_history::PeriodChange::Started).await
        }
    }
    .await
    {
        undo().await;
        return Err(e.into());
    }

    let note = if from_original {
        format!(
            "Changed from {} from the original start, crediting all {:.2} ETB paid",
            c.from.name, credit
        )
    } else {
        format!(
            "Changed from {} with {:.2} ETB credit ({:.0}% of {:.2} unused)",
            c.from.name,
            credit,
            fraction * 100.0,
            q.paid_basis
        )
    };
    let mut transaction_id = None;
    let mut refund_transaction_id = None;
    let mut refunded = 0.0;
    match settlement {
        "upgrade" => {
            let category_id = crate::repository::financial::get_income_category_by_name(&repo_ctx.pool, "Subscription")
                .await
                .ok()
                .flatten()
                .map(|c| c.id);
            let tx = CreateTransactionInput {
                transaction_type: "income".to_string(),
                amount: amount_due,
                transaction_date: now,
                description: format!("Plan change to {}", c.to.name),
                member_id: Some(member_id),
                service_id: Some(c.to.id),
                payment_method_id: input.payment_method_id,
                income_category_id: category_id,
                payment_status: Some("paid".to_string()),
                subscription_period_start: Some(new_start),
                subscription_period_end: Some(new_end),
                expense_category_id: None,
                vendor: None,
                receipt_url: None,
                notes: Some(note.clone()),
                reference_transaction_id: None,
                original_amount: discount.as_ref().map(|_| c.to.price),
                discount_amount: discount.as_ref().map(|_| q.discount_amount),
                discount_id: discount.as_ref().map(|d| d.id),
                discount_code: discount.as_ref().map(|d| d.code.clone()),
                additional_service_id: None,
                usage_service_id: None,
            };
            match crate::service::financial::book_payments(repo_ctx, vec![tx]).await {
                Ok(txs) => transaction_id = txs.first().map(|t| t.id),
                Err(e) => {
                    undo().await;
                    return Err(StatusError::Validation(crate::service::financial::payment_failed_message(&e)));
                }
            }
        }
        "refund" => {
            // Spread over the plan payments that can still take a return, newest first.
            let mut left = q.leftover;
            let mut refunds = Vec::new();
            for (tx_id, room, method) in repo::refundable_plan_payments(&repo_ctx.pool, member_id).await? {
                if left <= 0.005 {
                    break;
                }
                let amount = round2(left.min(room));
                left = round2(left - amount);
                refunds.push(CreateTransactionInput {
                    transaction_type: "negative_return".to_string(),
                    amount,
                    transaction_date: now,
                    description: format!("Refund: plan change from {} to {}", c.from.name, c.to.name),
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
                    notes: Some(note.clone()),
                    reference_transaction_id: Some(tx_id),
                    original_amount: None,
                    discount_amount: None,
                    discount_id: None,
                    discount_code: None,
                    additional_service_id: None,
                    usage_service_id: None,
                });
            }
            refunded = round2(refunds.iter().map(|r| r.amount).sum());
            match crate::service::financial::book_payments(repo_ctx, refunds).await {
                Ok(txs) => refund_transaction_id = txs.first().map(|t| t.id),
                Err(e) => {
                    undo().await;
                    return Err(StatusError::Validation(crate::service::financial::payment_failed_message(&e)));
                }
            }
        }
        _ => {}
    }

    // What the new period carries, so a later change or a correction finds its worth:
    // the credit brought in (less any of it refunded) and the payment made now. From
    // the original start the period on record keeps everything already paid for it,
    // and is linked to the top-up instead of the first payment.
    let carried = match (from_original, settlement) {
        (true, _) => q.paid_basis,
        (false, "refund") => round2(credit - refunded),
        _ => credit,
    };
    if let Err(e) = repo::set_latest_period_value(&repo_ctx.pool, member_id, carried, transaction_id).await {
        log::warn!("plan change for member {}: period value not recorded: {}", member_id, e);
    }

    let id = repo::insert_plan_change(
        &repo_ctx.pool,
        repo::NewPlanChange {
            member_id,
            from_service_id: c.from.id,
            from_service_name: &c.from.name,
            to_service_id: c.to.id,
            to_service_name: &c.to.name,
            paid_basis: q.paid_basis,
            unused_fraction: fraction,
            credit,
            new_charge: q.new_charge,
            settlement,
            amount_paid: if settlement == "upgrade" { amount_due } else { 0.0 },
            amount_refunded: refunded,
            extra_days,
            period_start: new_start,
            period_value,
            transaction_id,
            refund_transaction_id,
            changed_by,
            start_mode: if from_original { "original" } else { "today" },
        },
    )
    .await?;

    let _ = crate::service::sync::mark_for_sync(&repo_ctx.pool, "member", member_id).await;
    crate::service::device_sync::queue_subject_sync_quiet(repo_ctx, "member", member_id).await;

    repo::list_for_member(&repo_ctx.pool, member_id)
        .await?
        .into_iter()
        .find(|r| r.id == id)
        .ok_or(StatusError::NotFound)
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeZone;

    fn at(d: u32) -> DateTime<Utc> {
        Utc.with_ymd_and_hms(2026, 10, d, 0, 0, 0).unwrap()
    }

    #[test]
    fn a_third_used_leaves_two_thirds() {
        assert_eq!(unused_fraction(at(1), at(31), 0, None, at(11)), 0.6667);
    }

    #[test]
    fn visits_count_when_they_run_out_faster_than_days() {
        // Ten days into thirty, but eight of ten visits gone.
        assert_eq!(unused_fraction(at(1), at(31), 8, Some(10), at(11)), 0.2);
    }

    #[test]
    fn a_period_not_started_is_all_unused_and_an_ended_one_none() {
        assert_eq!(unused_fraction(at(10), at(20), 0, None, at(5)), 1.0);
        assert_eq!(unused_fraction(at(1), at(5), 0, None, at(10)), 0.0);
    }

    #[test]
    fn leftover_buys_whole_days_at_the_new_plans_daily_rate() {
        // 600 a month is 20 a day; 450 left buys 22 days.
        assert_eq!(days_for_credit(450.0, 600.0, 30), Some(22));
        assert_eq!(days_for_credit(450.0, 0.0, 30), None, "a free plan has no daily rate");
    }

    #[test]
    fn starting_from_the_original_date_is_for_upgrades_still_running() {
        // Paid 900, ten days into the period, new plan 2,000 for 90 days.
        let o = original_start_option(at(1), 90, None, 0, 900.0, 2000.0, at(11)).unwrap();
        assert_eq!((o.credit, o.amount_due), (900.0, 1100.0));
        assert_eq!(o.end, at(1) + Duration::days(90));
        assert!(original_start_option(at(1), 90, None, 0, 900.0, 800.0, at(11)).is_none(), "not a downgrade");
        assert!(original_start_option(at(1), 5, None, 0, 900.0, 2000.0, at(11)).is_none(), "already over");
        assert!(original_start_option(at(20), 30, None, 0, 900.0, 2000.0, at(11)).is_none(), "not started");
        assert!(original_start_option(at(1), 90, Some(8), 8, 900.0, 2000.0, at(11)).is_none(), "visits spent");
    }

    #[test]
    fn the_policy_decides_how_a_downgrade_settles() {
        assert!(allowed_settlements("off").is_empty());
        assert_eq!(allowed_settlements("days"), vec!["days"]);
        assert_eq!(allowed_settlements("refund"), vec!["refund"]);
        assert_eq!(allowed_settlements("choice"), vec!["days", "refund"]);
    }
}
