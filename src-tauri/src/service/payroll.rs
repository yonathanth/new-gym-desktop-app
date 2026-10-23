//! Payroll and revenue sharing.
//!
//! Each member of staff can have a pay profile (a base per pay period or per day, with
//! optional deductions for absent work days) and commission rules (a share of payments).
//! Pay periods run monthly from the profile's start day, or every N days.
//!
//! A payout is kept per period: 'building' while it runs (recomputed, a live estimate),
//! 'due' once it ends (its figures frozen), and 'recorded' once an admin approved it on
//! the website and this app booked the expense. Who was assigned to a payment is
//! captured when the payment is made (payment_staff), so reassigning a member later
//! never moves money already earned.

use chrono::{Datelike, Duration, Local, Months, NaiveDate, Utc, Weekday};
use serde::{Deserialize, Serialize};
use sqlx::{Row, SqlitePool};

use crate::repository::RepositoryContext;

#[derive(Debug, thiserror::Error)]
pub enum PayrollError {
    #[error("{0}")]
    Validation(String),
    #[error("not found")]
    NotFound,
    #[error("database: {0}")]
    Database(String),
}

impl From<sqlx::Error> for PayrollError {
    fn from(e: sqlx::Error) -> Self {
        PayrollError::Database(e.to_string())
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PayProfile {
    pub staff_id: i64,
    /// none | monthly | daily
    pub base_type: String,
    pub base_amount: f64,
    /// monthly | days
    pub cycle: String,
    pub cycle_days: i64,
    /// First day of the first pay period, YYYY-MM-DD
    pub cycle_start: String,
    pub deduct_absence: bool,
    /// ISO weekdays (1 = Monday) the person is expected at work
    pub work_days: Vec<u32>,
    pub active: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CommissionRule {
    #[serde(default)]
    pub id: i64,
    pub staff_id: i64,
    /// assigned_members | addon_trainer | drop_in_instructor | service
    pub scope: String,
    /// plan | addon | drop_in, with target_id: one plan, add-on or drop-in only
    pub target_kind: Option<String>,
    pub target_id: Option<i64>,
    /// percent | fixed (per payment)
    pub rate_type: String,
    pub rate: f64,
    #[serde(default = "yes")]
    pub active: bool,
    /// For display: what it applies to, in words
    #[serde(default)]
    pub description: String,
}

fn yes() -> bool {
    true
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PayoutLine {
    /// base | deduction | commission
    pub kind: String,
    pub label: String,
    pub amount: f64,
    #[serde(default)]
    pub detail: serde_json::Value,
}

#[derive(Debug, Clone, Serialize)]
pub struct Payout {
    pub id: i64,
    pub staff_id: i64,
    pub staff_name: String,
    pub period_start: String,
    /// The day after the last day of the period
    pub period_end: String,
    pub status: String,
    pub calculated_amount: f64,
    pub lines: Vec<PayoutLine>,
    pub paid_amount: Option<f64>,
    pub paid_date: Option<String>,
    pub payment_method: Option<String>,
    pub note: Option<String>,
    pub approved_by: Option<String>,
    pub approved_at: Option<String>,
    pub transaction_id: Option<i64>,
}

const ISO_FMT: &str = "%Y-%m-%d";

fn round2(v: f64) -> f64 {
    (v * 100.0).round() / 100.0
}

fn parse_date(s: &str) -> Result<NaiveDate, PayrollError> {
    NaiveDate::parse_from_str(s.trim(), ISO_FMT).map_err(|_| PayrollError::Validation("Enter dates as YYYY-MM-DD".into()))
}

fn parse_work_days(s: &str) -> Vec<u32> {
    let mut v: Vec<u32> = s.split(',').filter_map(|d| d.trim().parse().ok()).filter(|d| (1..=7).contains(d)).collect();
    v.sort_unstable();
    v.dedup();
    v
}

// ---- Profiles and rules -----------------------------------------------------------

pub async fn get_profile(pool: &SqlitePool, staff_id: i64) -> Result<Option<PayProfile>, PayrollError> {
    let row = sqlx::query(
        "SELECT base_type, base_amount, cycle, cycle_days, cycle_start, deduct_absence, work_days, active
           FROM staff_pay_profile WHERE staff_id = ?",
    )
    .bind(staff_id)
    .fetch_optional(pool)
    .await?;
    Ok(row.map(|r| PayProfile {
        staff_id,
        base_type: r.get(0),
        base_amount: r.get(1),
        cycle: r.get(2),
        cycle_days: r.get(3),
        cycle_start: r.get(4),
        deduct_absence: r.get::<i64, _>(5) != 0,
        work_days: parse_work_days(&r.get::<String, _>(6)),
        active: r.get::<i64, _>(7) != 0,
    }))
}

pub async fn save_profile(pool: &SqlitePool, p: &PayProfile) -> Result<PayProfile, PayrollError> {
    if !["none", "monthly", "daily"].contains(&p.base_type.as_str()) {
        return Err(PayrollError::Validation("Base pay must be none, monthly or daily".into()));
    }
    if !["monthly", "days"].contains(&p.cycle.as_str()) {
        return Err(PayrollError::Validation("Pay cycle must be monthly or every N days".into()));
    }
    if !(7..=62).contains(&p.cycle_days) {
        return Err(PayrollError::Validation("A pay period is 7 to 62 days".into()));
    }
    if !(p.base_amount.is_finite() && p.base_amount >= 0.0) {
        return Err(PayrollError::Validation("Enter a base amount of 0 or more".into()));
    }
    parse_date(&p.cycle_start)?;
    let work_days: Vec<u32> = p.work_days.iter().copied().filter(|d| (1..=7).contains(d)).collect();
    if p.deduct_absence && work_days.is_empty() {
        return Err(PayrollError::Validation("Choose the days they are expected at work".into()));
    }
    let exists: Option<i64> = sqlx::query_scalar("SELECT id FROM staff WHERE id = ?").bind(p.staff_id).fetch_optional(pool).await?;
    if exists.is_none() {
        return Err(PayrollError::NotFound);
    }
    let work = work_days.iter().map(|d| d.to_string()).collect::<Vec<_>>().join(",");
    sqlx::query(
        "INSERT INTO staff_pay_profile (staff_id, base_type, base_amount, cycle, cycle_days, cycle_start, deduct_absence, work_days, active)
         VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?)
         ON CONFLICT(staff_id) DO UPDATE SET base_type = excluded.base_type, base_amount = excluded.base_amount,
           cycle = excluded.cycle, cycle_days = excluded.cycle_days, cycle_start = excluded.cycle_start,
           deduct_absence = excluded.deduct_absence, work_days = excluded.work_days, active = excluded.active,
           updated_at = CURRENT_TIMESTAMP",
    )
    .bind(p.staff_id)
    .bind(&p.base_type)
    .bind(round2(p.base_amount))
    .bind(&p.cycle)
    .bind(p.cycle_days)
    .bind(p.cycle_start.trim())
    .bind(p.deduct_absence as i64)
    .bind(&work)
    .bind(p.active as i64)
    .execute(pool)
    .await?;
    get_profile(pool, p.staff_id).await?.ok_or(PayrollError::NotFound)
}

async fn describe_rule(pool: &SqlitePool, r: &CommissionRule) -> String {
    let target = match (r.target_kind.as_deref(), r.target_id) {
        (Some(kind), Some(id)) => {
            let table = match kind {
                "plan" => "service",
                "addon" => "additional_service",
                _ => "usage_service",
            };
            sqlx::query_scalar::<_, String>(&format!("SELECT name FROM {} WHERE id = ?", table))
                .bind(id)
                .fetch_optional(pool)
                .await
                .ok()
                .flatten()
        }
        _ => None,
    };
    let rate = if r.rate_type == "percent" { format!("{}%", r.rate) } else { format!("{} ETB per payment", r.rate) };
    let what = match r.scope.as_str() {
        "assigned_members" => match &target {
            Some(t) => format!("{} payments from members assigned to them", t),
            None => "membership payments from members assigned to them".to_string(),
        },
        "addon_trainer" => match &target {
            Some(t) => format!("{} add-on payments they train", t),
            None => "add-on payments they train".to_string(),
        },
        "drop_in_instructor" => match &target {
            Some(t) => format!("{} drop-ins they ran", t),
            None => "drop-ins they ran".to_string(),
        },
        _ => format!("every {} payment", target.unwrap_or_else(|| "service".into())),
    };
    format!("{} of {}", rate, what)
}

pub async fn list_rules(pool: &SqlitePool, staff_id: Option<i64>) -> Result<Vec<CommissionRule>, PayrollError> {
    let rows = sqlx::query(
        "SELECT id, staff_id, scope, target_kind, target_id, rate_type, rate, active FROM staff_commission_rule
          WHERE (? IS NULL OR staff_id = ?) ORDER BY staff_id, id",
    )
    .bind(staff_id)
    .bind(staff_id)
    .fetch_all(pool)
    .await?;
    let mut out = Vec::with_capacity(rows.len());
    for r in rows {
        let mut rule = CommissionRule {
            id: r.get(0),
            staff_id: r.get(1),
            scope: r.get(2),
            target_kind: r.get(3),
            target_id: r.get(4),
            rate_type: r.get(5),
            rate: r.get(6),
            active: r.get::<i64, _>(7) != 0,
            description: String::new(),
        };
        rule.description = describe_rule(pool, &rule).await;
        out.push(rule);
    }
    Ok(out)
}

/// Revenue shares assigned on one plan, add-on or drop-in.
pub async fn list_service_shares(pool: &SqlitePool, kind: &str, target_id: i64) -> Result<Vec<CommissionRule>, PayrollError> {
    Ok(list_rules(pool, None)
        .await?
        .into_iter()
        .filter(|r| r.scope == "service" && r.target_kind.as_deref() == Some(kind) && r.target_id == Some(target_id))
        .collect())
}

fn check_rule(r: &CommissionRule) -> Result<(), PayrollError> {
    if !["assigned_members", "addon_trainer", "drop_in_instructor", "service"].contains(&r.scope.as_str()) {
        return Err(PayrollError::Validation("Unknown kind of commission".into()));
    }
    if !["percent", "fixed"].contains(&r.rate_type.as_str()) {
        return Err(PayrollError::Validation("A share is a percentage or a fixed amount".into()));
    }
    if !(r.rate.is_finite() && r.rate >= 0.0) || (r.rate_type == "percent" && r.rate > 100.0) {
        return Err(PayrollError::Validation("Enter a percentage from 0 to 100, or an amount of 0 or more".into()));
    }
    let wanted = match r.scope.as_str() {
        "assigned_members" => "plan",
        "addon_trainer" => "addon",
        "drop_in_instructor" => "drop_in",
        _ => "",
    };
    match (r.scope.as_str(), r.target_kind.as_deref(), r.target_id) {
        ("service", Some("plan" | "addon" | "drop_in"), Some(_)) => Ok(()),
        ("service", _, _) => Err(PayrollError::Validation("Choose the plan, add-on or drop-in".into())),
        (_, None, None) => Ok(()),
        (_, Some(k), Some(_)) if k == wanted => Ok(()),
        _ => Err(PayrollError::Validation("That choice does not fit this kind of commission".into())),
    }
}

pub async fn save_rule(pool: &SqlitePool, r: &CommissionRule) -> Result<i64, PayrollError> {
    check_rule(r)?;
    let id = if r.id > 0 {
        let done = sqlx::query(
            "UPDATE staff_commission_rule SET scope = ?, target_kind = ?, target_id = ?, rate_type = ?, rate = ?, active = ?,
                    updated_at = CURRENT_TIMESTAMP WHERE id = ? AND staff_id = ?",
        )
        .bind(&r.scope)
        .bind(&r.target_kind)
        .bind(r.target_id)
        .bind(&r.rate_type)
        .bind(r.rate)
        .bind(r.active as i64)
        .bind(r.id)
        .bind(r.staff_id)
        .execute(pool)
        .await?;
        if done.rows_affected() == 0 {
            return Err(PayrollError::NotFound);
        }
        r.id
    } else {
        sqlx::query(
            "INSERT INTO staff_commission_rule (staff_id, scope, target_kind, target_id, rate_type, rate, active)
             VALUES (?, ?, ?, ?, ?, ?, ?)",
        )
        .bind(r.staff_id)
        .bind(&r.scope)
        .bind(&r.target_kind)
        .bind(r.target_id)
        .bind(&r.rate_type)
        .bind(r.rate)
        .bind(r.active as i64)
        .execute(pool)
        .await?
        .last_insert_rowid()
    };
    Ok(id)
}

pub async fn delete_rule(pool: &SqlitePool, id: i64) -> Result<(), PayrollError> {
    sqlx::query("DELETE FROM staff_commission_rule WHERE id = ?").bind(id).execute(pool).await?;
    Ok(())
}

// ---- Pay periods ------------------------------------------------------------------

/// The pay period containing `day`: monthly periods keep the start's day of the month
/// (the 31st becomes the last day in shorter months); others are every N days.
pub fn period_containing(p: &PayProfile, day: NaiveDate) -> Option<(NaiveDate, NaiveDate)> {
    let start = NaiveDate::parse_from_str(&p.cycle_start, ISO_FMT).ok()?;
    if day < start {
        return None;
    }
    if p.cycle == "days" {
        let n = p.cycle_days.max(1);
        let k = (day - start).num_days() / n;
        let s = start + Duration::days(k * n);
        return Some((s, s + Duration::days(n)));
    }
    let months_between = (day.year() - start.year()) * 12 + day.month() as i32 - start.month() as i32;
    let mut k = months_between.max(0) as u32;
    loop {
        let s = start.checked_add_months(Months::new(k))?;
        let e = start.checked_add_months(Months::new(k + 1))?;
        if day < s && k > 0 {
            k -= 1;
            continue;
        }
        if day >= e {
            k += 1;
            continue;
        }
        return Some((s, e));
    }
}

/// Every period that ended on or before `today`, oldest first (at most the last `max`).
pub fn closed_periods(p: &PayProfile, today: NaiveDate, max: usize) -> Vec<(NaiveDate, NaiveDate)> {
    let Some(start) = NaiveDate::parse_from_str(&p.cycle_start, ISO_FMT).ok() else { return vec![] };
    let mut out = Vec::new();
    let mut day = start;
    while let Some((s, e)) = period_containing(p, day) {
        if e > today {
            break;
        }
        out.push((s, e));
        day = e;
    }
    let skip = out.len().saturating_sub(max);
    out.split_off(skip)
}

fn work_days_between(work_days: &[u32], from: NaiveDate, to: NaiveDate) -> i64 {
    let mut n = 0;
    let mut d = from;
    while d < to {
        let iso = match d.weekday() {
            Weekday::Mon => 1,
            Weekday::Tue => 2,
            Weekday::Wed => 3,
            Weekday::Thu => 4,
            Weekday::Fri => 5,
            Weekday::Sat => 6,
            Weekday::Sun => 7,
        };
        if work_days.contains(&iso) {
            n += 1;
        }
        d += Duration::days(1);
    }
    n
}

// ---- Calculation ------------------------------------------------------------------

/// What a period earns, as lines. `until` limits a running period to today.
pub async fn calculate(
    pool: &SqlitePool,
    p: &PayProfile,
    start: NaiveDate,
    end: NaiveDate,
    until: NaiveDate,
) -> Result<(f64, Vec<PayoutLine>), PayrollError> {
    let counted_end = end.min(until + Duration::days(1));
    let s = start.format(ISO_FMT).to_string();
    let e = end.format(ISO_FMT).to_string();
    let mut lines = Vec::new();

    let attended: i64 = sqlx::query_scalar(
        "SELECT COUNT(DISTINCT date(scanned_at, 'localtime')) FROM staff_attendance
          WHERE staff_id = ? AND date(scanned_at, 'localtime') >= ? AND date(scanned_at, 'localtime') < ?",
    )
    .bind(p.staff_id)
    .bind(&s)
    .bind(&e)
    .fetch_one(pool)
    .await?;

    match p.base_type.as_str() {
        "monthly" => {
            lines.push(PayoutLine {
                kind: "base".into(),
                label: "Base pay".into(),
                amount: round2(p.base_amount),
                detail: serde_json::Value::Null,
            });
            if p.deduct_absence {
                let expected_full = work_days_between(&p.work_days, start, end);
                let expected = work_days_between(&p.work_days, start, counted_end);
                let absent = (expected - attended).max(0);
                if absent > 0 && expected_full > 0 {
                    lines.push(PayoutLine {
                        kind: "deduction".into(),
                        label: format!("{} absent work day{}", absent, if absent == 1 { "" } else { "s" }),
                        amount: -round2(p.base_amount / expected_full as f64 * absent as f64),
                        detail: serde_json::json!({ "expected": expected, "attended": attended, "work_days_in_period": expected_full }),
                    });
                }
            }
        }
        "daily" => lines.push(PayoutLine {
            kind: "base".into(),
            label: format!("{} day{} at {}", attended, if attended == 1 { "" } else { "s" }, round2(p.base_amount)),
            amount: round2(p.base_amount * attended as f64),
            detail: serde_json::json!({ "attended": attended }),
        }),
        _ => {}
    }

    for rule in list_rules(pool, Some(p.staff_id)).await?.into_iter().filter(|r| r.active) {
        let (amount, payments, base) = commission(pool, &rule, &s, &e).await?;
        if payments == 0 {
            continue;
        }
        lines.push(PayoutLine {
            kind: "commission".into(),
            label: rule.description.clone(),
            amount,
            detail: serde_json::json!({ "rule_id": rule.id, "payments": payments, "revenue": base }),
        });
    }
    let total = round2(lines.iter().map(|l| l.amount).sum::<f64>()).max(0.0);
    Ok((total, lines))
}

/// A rule's share of the payments made from `s` up to `e` (local dates): the amount,
/// how many payments, and their total (less refunds).
async fn commission(pool: &SqlitePool, r: &CommissionRule, s: &str, e: &str) -> Result<(f64, i64, f64), PayrollError> {
    let kind_filter = match r.scope.as_str() {
        "assigned_members" => {
            "t.service_id IS NOT NULL AND t.additional_service_id IS NULL AND t.usage_service_id IS NULL
             AND t.stock_count_id IS NULL AND ps.member_trainer_id = ?1
             AND (?2 IS NULL OR t.service_id = ?2)"
        }
        "addon_trainer" => "t.additional_service_id IS NOT NULL AND ps.addon_trainer_id = ?1 AND (?2 IS NULL OR t.additional_service_id = ?2)",
        "drop_in_instructor" => {
            "t.usage_service_id IS NOT NULL AND (?2 IS NULL OR t.usage_service_id = ?2)
             AND EXISTS (SELECT 1 FROM service_usage su WHERE su.transaction_id = t.id AND su.trainer_staff_id = ?1)"
        }
        _ => match r.target_kind.as_deref() {
            Some("plan") => "?1 IS NOT NULL AND t.service_id = ?2 AND t.additional_service_id IS NULL AND t.usage_service_id IS NULL AND t.stock_count_id IS NULL",
            Some("addon") => "?1 IS NOT NULL AND t.additional_service_id = ?2",
            _ => "?1 IS NOT NULL AND t.usage_service_id = ?2",
        },
    };
    let sql = format!(
        "SELECT COUNT(*), CAST(COALESCE(SUM(t.amount), 0) AS REAL),
                CAST(COALESCE(SUM((SELECT COALESCE(SUM(rf.amount), 0) FROM \"transaction\" rf
                                    WHERE rf.reference_transaction_id = t.id AND rf.transaction_type = 'negative_return')), 0) AS REAL)
           FROM \"transaction\" t LEFT JOIN payment_staff ps ON ps.transaction_id = t.id
          WHERE t.transaction_type = 'income'
            AND COALESCE(t.payment_status, 'paid') NOT IN ('cancelled', 'refunded', 'pending')
            AND date(t.transaction_date, 'localtime') >= ?3 AND date(t.transaction_date, 'localtime') < ?4
            AND {}",
        kind_filter
    );
    let row = sqlx::query(&sql).bind(r.staff_id).bind(r.target_id).bind(s).bind(e).fetch_one(pool).await?;
    let count: i64 = row.get(0);
    let revenue = round2(row.get::<f64, _>(1) - row.get::<f64, _>(2));
    let amount = if r.rate_type == "percent" { revenue * r.rate / 100.0 } else { count as f64 * r.rate };
    Ok((round2(amount.max(0.0)), count, revenue))
}

// ---- Payouts ----------------------------------------------------------------------

async fn upsert_payout(
    pool: &SqlitePool,
    staff_id: i64,
    start: NaiveDate,
    end: NaiveDate,
    status: &str,
    amount: f64,
    lines: &[PayoutLine],
) -> Result<(), PayrollError> {
    // A due or recorded payout is never recalculated: its figures are what was approved.
    sqlx::query(
        "INSERT INTO payroll_payout (staff_id, period_start, period_end, status, calculated_amount, lines, computed_at)
         VALUES (?, ?, ?, ?, ?, ?, CURRENT_TIMESTAMP)
         ON CONFLICT(staff_id, period_start) DO UPDATE SET
           period_end = excluded.period_end, status = excluded.status,
           calculated_amount = excluded.calculated_amount, lines = excluded.lines,
           computed_at = excluded.computed_at, updated_at = CURRENT_TIMESTAMP
         WHERE payroll_payout.status = 'building'",
    )
    .bind(staff_id)
    .bind(start.format(ISO_FMT).to_string())
    .bind(end.format(ISO_FMT).to_string())
    .bind(status)
    .bind(amount)
    .bind(serde_json::to_string(lines).unwrap_or_else(|_| "[]".into()))
    .execute(pool)
    .await?;
    Ok(())
}

/// Brings one person's payouts up to date: periods that ended become due (frozen),
/// and the running period's estimate is recalculated.
pub async fn refresh_staff(pool: &SqlitePool, staff_id: i64, today: NaiveDate) -> Result<(), PayrollError> {
    let Some(p) = get_profile(pool, staff_id).await? else { return Ok(()) };
    if !p.active {
        return Ok(());
    }
    for (s, e) in closed_periods(&p, today, 12) {
        let status: Option<String> =
            sqlx::query_scalar("SELECT status FROM payroll_payout WHERE staff_id = ? AND period_start = ?")
                .bind(staff_id)
                .bind(s.format(ISO_FMT).to_string())
                .fetch_optional(pool)
                .await?;
        if matches!(status.as_deref(), Some("due") | Some("recorded")) {
            continue;
        }
        let (amount, lines) = calculate(pool, &p, s, e, e - Duration::days(1)).await?;
        upsert_payout(pool, staff_id, s, e, "due", amount, &lines).await?;
    }
    if let Some((s, e)) = period_containing(&p, today) {
        let (amount, lines) = calculate(pool, &p, s, e, today).await?;
        upsert_payout(pool, staff_id, s, e, "building", amount, &lines).await?;
    }
    Ok(())
}

pub async fn refresh_all(pool: &SqlitePool) -> Result<(), PayrollError> {
    let today = Local::now().date_naive();
    let ids: Vec<i64> = sqlx::query_scalar("SELECT staff_id FROM staff_pay_profile WHERE active = 1").fetch_all(pool).await?;
    for id in ids {
        refresh_staff(pool, id, today).await?;
    }
    Ok(())
}

pub async fn list_payouts(pool: &SqlitePool, staff_id: Option<i64>, limit: i64) -> Result<Vec<Payout>, PayrollError> {
    let rows = sqlx::query(
        "SELECT p.id, p.staff_id, s.full_name, p.period_start, p.period_end, p.status, p.calculated_amount, p.lines,
                p.paid_amount, p.paid_date, p.payment_method, p.note, p.approved_by, p.approved_at, p.transaction_id
           FROM payroll_payout p JOIN staff s ON s.id = p.staff_id
          WHERE (? IS NULL OR p.staff_id = ?)
          ORDER BY p.period_start DESC, s.full_name LIMIT ?",
    )
    .bind(staff_id)
    .bind(staff_id)
    .bind(limit.clamp(1, 500))
    .fetch_all(pool)
    .await?;
    Ok(rows
        .into_iter()
        .map(|r| Payout {
            id: r.get(0),
            staff_id: r.get(1),
            staff_name: r.get(2),
            period_start: r.get(3),
            period_end: r.get(4),
            status: r.get(5),
            calculated_amount: r.get(6),
            lines: serde_json::from_str(&r.get::<String, _>(7)).unwrap_or_default(),
            paid_amount: r.get(8),
            paid_date: r.get(9),
            payment_method: r.get(10),
            note: r.get(11),
            approved_by: r.get(12),
            approved_at: r.get(13),
            transaction_id: r.get(14),
        })
        .collect())
}

/// An admin's approval on the website, as the desktop collects it.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Approval {
    pub id: i64,
    pub payout_local_id: i64,
    pub paid_amount: f64,
    pub paid_date: String,
    pub payment_method: Option<String>,
    pub note: Option<String>,
    pub approved_by_name: String,
    pub approved_at: String,
}

/// Books an approved payout as a salary expense and locks it. Returns the expense's
/// transaction id; doing it again for the same approval changes nothing.
pub async fn record_approval(repo: &RepositoryContext, a: &Approval) -> Result<i64, PayrollError> {
    let pool = &repo.pool;
    let row = sqlx::query("SELECT p.status, p.transaction_id, p.approval_id, s.full_name, p.period_start, p.period_end
                             FROM payroll_payout p JOIN staff s ON s.id = p.staff_id WHERE p.id = ?")
        .bind(a.payout_local_id)
        .fetch_optional(pool)
        .await?
        .ok_or(PayrollError::NotFound)?;
    let status: String = row.get(0);
    if status == "recorded" {
        return row.get::<Option<i64>, _>(1).ok_or(PayrollError::Validation("Recorded without an expense".into()));
    }
    if status != "due" {
        return Err(PayrollError::Validation("Only a finished pay period can be paid out".into()));
    }
    if !(a.paid_amount.is_finite() && a.paid_amount >= 0.0) {
        return Err(PayrollError::Validation("The amount paid is not valid".into()));
    }
    let paid_date = parse_date(&a.paid_date)?;
    let staff_name: String = row.get(3);
    let (start, end): (String, String) = (row.get(4), row.get(5));
    let category: Option<i64> = sqlx::query_scalar("SELECT id FROM expense_category WHERE name = 'Salaries & commissions'")
        .fetch_optional(pool)
        .await?;
    let method_id: Option<i64> = match a.payment_method.as_deref().map(str::trim).filter(|m| !m.is_empty()) {
        Some(m) => sqlx::query_scalar("SELECT id FROM payment_method WHERE LOWER(name) = LOWER(?)")
            .bind(m)
            .fetch_optional(pool)
            .await?,
        None => None,
    };
    let mut transaction_id = None;
    if a.paid_amount > 0.0 {
        let when = paid_date
            .and_hms_opt(12, 0, 0)
            .and_then(|d| d.and_local_timezone(Local).single())
            .map(|d| d.with_timezone(&Utc))
            .unwrap_or_else(Utc::now);
        let created = crate::service::financial::create_transaction(
            repo,
            crate::service::financial::CreateTransactionInput {
                transaction_type: "expense".into(),
                amount: round2(a.paid_amount),
                transaction_date: when,
                description: format!("Payout to {} for {} to {}", staff_name, start, end),
                member_id: None,
                service_id: None,
                payment_method_id: method_id,
                income_category_id: None,
                payment_status: Some("paid".into()),
                subscription_period_start: None,
                subscription_period_end: None,
                expense_category_id: category,
                vendor: Some(staff_name.clone()),
                receipt_url: None,
                notes: Some(format!(
                    "Approved by {} on the website{}",
                    a.approved_by_name,
                    a.note.as_deref().map(|n| format!(": {}", n)).unwrap_or_default()
                )),
                reference_transaction_id: None,
                original_amount: None,
                discount_amount: None,
                discount_id: None,
                discount_code: None,
                additional_service_id: None,
                usage_service_id: None,
            },
        )
        .await
        .map_err(|e| PayrollError::Database(e.to_string()))?;
        transaction_id = Some(created.id);
    }
    sqlx::query(
        "UPDATE payroll_payout SET status = 'recorded', paid_amount = ?, paid_date = ?, payment_method = ?, note = ?,
                approved_by = ?, approved_at = ?, approval_id = ?, transaction_id = ?, recorded_at = CURRENT_TIMESTAMP,
                updated_at = CURRENT_TIMESTAMP
          WHERE id = ? AND status = 'due'",
    )
    .bind(round2(a.paid_amount))
    .bind(paid_date.format(ISO_FMT).to_string())
    .bind(&a.payment_method)
    .bind(&a.note)
    .bind(&a.approved_by_name)
    .bind(&a.approved_at)
    .bind(a.id)
    .bind(transaction_id)
    .bind(a.payout_local_id)
    .execute(pool)
    .await?;
    Ok(transaction_id.unwrap_or(0))
}

// ---- Personal-training add-ons and the member's trainer ---------------------------------

/// The active personal-training add-on that set a member's trainer, if any:
/// (subscription id, trainer staff id, end date).
pub async fn active_pt_lock(pool: &SqlitePool, member_id: i64) -> Result<Option<(i64, i64, String)>, PayrollError> {
    Ok(sqlx::query_as(
        "SELECT s.id, s.trainer_staff_id, s.end_date FROM member_additional_subscription s
           JOIN additional_service a ON a.id = s.additional_service_id
          WHERE s.member_id = ? AND a.category = 'personal_trainer' AND s.trainer_staff_id IS NOT NULL
            AND s.status IN ('active', 'frozen') AND julianday(s.end_date) >= julianday('now')
          ORDER BY s.id DESC LIMIT 1",
    )
    .bind(member_id)
    .fetch_optional(pool)
    .await?)
}

/// Before a personal-training add-on with this trainer starts: refused while another
/// one with a different trainer is still running.
pub async fn check_pt_trainer(pool: &SqlitePool, member_id: i64, trainer_staff_id: i64, except: Option<i64>) -> Result<(), PayrollError> {
    if let Some((id, trainer, end)) = active_pt_lock(pool, member_id).await? {
        if trainer != trainer_staff_id && Some(id) != except {
            return Err(PayrollError::Validation(format!(
                "This member already has personal training with another trainer until {}. Cancel that add-on first.",
                end.get(..10).unwrap_or(&end)
            )));
        }
    }
    Ok(())
}

/// A personal-training add-on makes its trainer the member's trainer.
pub async fn assign_pt_trainer(pool: &SqlitePool, member_id: i64, trainer_staff_id: i64, subscription_id: i64) -> Result<(), PayrollError> {
    sqlx::query("UPDATE member SET trainer_staff_id = ?, trainer_via_subscription_id = ? WHERE id = ?")
        .bind(trainer_staff_id)
        .bind(subscription_id)
        .bind(member_id)
        .execute(pool)
        .await?;
    Ok(())
}

/// Removes trainers that came from personal-training add-ons which have ended or
/// were cancelled. Returns how many members changed.
pub async fn release_ended_pt_trainers(pool: &SqlitePool) -> Result<u64, PayrollError> {
    let done = sqlx::query(
        "UPDATE member SET trainer_staff_id = NULL, trainer_via_subscription_id = NULL
          WHERE trainer_via_subscription_id IS NOT NULL
            AND NOT EXISTS (SELECT 1 FROM member_additional_subscription s
                             WHERE s.id = member.trainer_via_subscription_id
                               AND s.status IN ('active', 'frozen') AND julianday(s.end_date) >= julianday('now'))",
    )
    .execute(pool)
    .await?;
    Ok(done.rows_affected())
}

// ---- Approvals from the website ----------------------------------------------------

/// Collects payouts approved on the website, books them, and tells the website.
pub async fn pull_approvals(repo: &RepositoryContext) -> Result<usize, PayrollError> {
    let config = match crate::service::sync::get_sync_config(repo).await {
        Ok(c) => c,
        Err(_) => return Ok(0), // Sync is off: nothing to collect.
    };
    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(30))
        .build()
        .map_err(|e| PayrollError::Database(e.to_string()))?;
    let url = crate::service::sync::sync_api_url(&config.api_url, "payroll/approvals/pending");
    let resp = client
        .get(&url)
        .header("Authorization", format!("Bearer {}", config.api_key))
        .header("X-API-Key", &config.api_key)
        .send()
        .await
        .map_err(|e| PayrollError::Database(format!("Could not reach the website: {}", e)))?;
    if !resp.status().is_success() {
        // An older website without payroll: nothing to collect.
        return Ok(0);
    }
    let approvals: Vec<Approval> = resp.json().await.unwrap_or_default();
    let mut acks = Vec::new();
    for a in &approvals {
        match record_approval(repo, a).await {
            Ok(tx) => acks.push(serde_json::json!({ "id": a.id, "transactionLocalId": if tx > 0 { Some(tx) } else { None } })),
            Err(e) => log::warn!("[PAYROLL] Approval {} for payout {} not recorded: {}", a.id, a.payout_local_id, e),
        }
    }
    if !acks.is_empty() {
        let ack_url = crate::service::sync::sync_api_url(&config.api_url, "payroll/approvals/ack");
        let _ = client
            .post(&ack_url)
            .header("Authorization", format!("Bearer {}", config.api_key))
            .header("X-API-Key", &config.api_key)
            .json(&serde_json::json!({ "recorded": acks }))
            .send()
            .await;
    }
    Ok(acks.len())
}

/// Every few minutes while the app is open: personal-training trainers that ended are
/// released, payouts brought up to date, and approvals from the website recorded.
pub async fn run_scheduler_loop(repo: RepositoryContext) {
    loop {
        if let Err(e) = release_ended_pt_trainers(&repo.pool).await {
            log::warn!("[PAYROLL] Releasing personal-training trainers failed: {}", e);
        }
        if let Err(e) = refresh_all(&repo.pool).await {
            log::warn!("[PAYROLL] Refreshing payouts failed: {}", e);
        }
        match pull_approvals(&repo).await {
            Ok(n) if n > 0 => log::info!("[PAYROLL] Recorded {} approved payout(s)", n),
            Ok(_) => {}
            Err(e) => log::debug!("[PAYROLL] Approvals not collected: {}", e),
        }
        tokio::time::sleep(std::time::Duration::from_secs(600)).await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn profile(cycle: &str, days: i64, start: &str) -> PayProfile {
        PayProfile {
            staff_id: 1,
            base_type: "monthly".into(),
            base_amount: 3000.0,
            cycle: cycle.into(),
            cycle_days: days,
            cycle_start: start.into(),
            deduct_absence: true,
            work_days: vec![1, 2, 3, 4, 5, 6],
            active: true,
        }
    }

    fn d(s: &str) -> NaiveDate {
        NaiveDate::parse_from_str(s, ISO_FMT).unwrap()
    }

    #[test]
    fn monthly_periods_keep_the_start_day_and_handle_short_months() {
        let p = profile("monthly", 30, "2026-10-01");
        assert_eq!(period_containing(&p, d("2026-10-15")), Some((d("2026-10-01"), d("2026-11-01"))));
        assert_eq!(period_containing(&p, d("2026-11-01")), Some((d("2026-11-01"), d("2026-12-01"))));
        assert_eq!(period_containing(&p, d("2026-09-30")), None);
        let late = profile("monthly", 30, "2026-01-31");
        assert_eq!(period_containing(&late, d("2026-02-15")), Some((d("2026-01-31"), d("2026-02-28"))));
        assert_eq!(period_containing(&late, d("2026-03-05")), Some((d("2026-02-28"), d("2026-03-31"))));
        let every30 = profile("days", 30, "2026-10-01");
        assert_eq!(period_containing(&every30, d("2026-10-31")), Some((d("2026-10-31"), d("2026-11-30"))));
        assert_eq!(closed_periods(&p, d("2027-01-10"), 12).len(), 3);
    }

    #[test]
    fn absent_work_days_reduce_a_monthly_base() {
        tokio::runtime::Runtime::new().unwrap().block_on(async {
            let pool = crate::db::test_pool().await;
            sqlx::query("INSERT INTO staff (id, full_name) VALUES (1, 'Hana')").execute(&pool).await.unwrap();
            // Two weeks Mon-Sat: 12 work days; attended 10 of them.
            for day in ["05", "06", "07", "08", "09", "12", "13", "14", "15", "16"] {
                sqlx::query("INSERT INTO staff_attendance (staff_id, scanned_at) VALUES (1, ?)")
                    .bind(format!("2026-10-{} 09:00:00", day))
                    .execute(&pool)
                    .await
                    .unwrap();
            }
            let mut p = profile("days", 14, "2026-10-05");
            p.base_amount = 1200.0;
            let (total, lines) = calculate(&pool, &p, d("2026-10-05"), d("2026-10-19"), d("2026-10-18")).await.unwrap();
            assert_eq!(lines[1].kind, "deduction");
            assert_eq!(lines[1].amount, -200.0, "2 of 12 work days absent");
            assert_eq!(total, 1000.0);
        });
    }

    #[test]
    fn commissions_follow_who_was_assigned_when_paid() {
        tokio::runtime::Runtime::new().unwrap().block_on(async {
            let pool = crate::db::test_pool().await;
            for sql in [
                "INSERT INTO staff (id, full_name) VALUES (1, 'Hana'), (2, 'Kebede')",
                "INSERT INTO service (id, name, period, price, category, usage_type, status) VALUES (1, 'Monthly', 30, 1000, 'gym', 'unlimited', 'active')",
                "INSERT INTO member (id, full_name, phone_number, subscription_start_date, subscription_end_date, subscription_status, status, service_id, trainer_staff_id)
                 VALUES (1, 'Abebe', '0911', '2026-10-01', '2026-10-31', 'active', 'active', 1, 1)",
                "INSERT INTO \"transaction\" (transaction_type, amount, transaction_date, description, member_id, service_id) VALUES ('income', 1000, '2026-10-10 09:00:00', 'x', 1, 1)",
                // Reassigned afterwards: the October payment stays Hana's.
                "UPDATE member SET trainer_staff_id = 2 WHERE id = 1",
                "INSERT INTO \"transaction\" (transaction_type, amount, transaction_date, description, member_id, service_id) VALUES ('income', 1000, '2026-10-20 09:00:00', 'y', 1, 1)",
            ] {
                sqlx::query(sql).execute(&pool).await.unwrap();
            }
            let rule = |staff: i64| CommissionRule {
                id: 0,
                staff_id: staff,
                scope: "assigned_members".into(),
                target_kind: None,
                target_id: None,
                rate_type: "percent".into(),
                rate: 10.0,
                active: true,
                description: String::new(),
            };
            for staff in [1, 2] {
                save_rule(&pool, &rule(staff)).await.unwrap();
            }
            let mut p = profile("monthly", 30, "2026-10-01");
            p.base_type = "none".into();
            let (hana, _) = calculate(&pool, &p, d("2026-10-01"), d("2026-11-01"), d("2026-10-31")).await.unwrap();
            p.staff_id = 2;
            let (kebede, _) = calculate(&pool, &p, d("2026-10-01"), d("2026-11-01"), d("2026-10-31")).await.unwrap();
            assert_eq!((hana, kebede), (100.0, 100.0));
            assert!(save_rule(&pool, &CommissionRule { rate: 150.0, ..rule(1) }).await.is_err(), "over 100%");
        });
    }

    #[test]
    fn personal_training_sets_locks_and_releases_the_trainer() {
        tokio::runtime::Runtime::new().unwrap().block_on(async {
            let pool = crate::db::test_pool().await;
            for sql in [
                "INSERT INTO staff (id, full_name) VALUES (1, 'Hana'), (2, 'Kebede')",
                "INSERT INTO service (id, name, period, price, category, usage_type, status) VALUES (1, 'Monthly', 30, 1000, 'gym', 'unlimited', 'active')",
                "INSERT INTO member (id, full_name, phone_number, subscription_start_date, subscription_end_date, subscription_status, status, service_id)
                 VALUES (1, 'Abebe', '0911', '2026-10-01', '2099-10-31', 'active', 'active', 1)",
                "INSERT INTO additional_service (id, name, category, price, status) VALUES (1, 'PT 1 month', 'personal_trainer', 2000, 'active')",
                "INSERT INTO member_additional_subscription (id, member_id, additional_service_id, start_date, end_date, status, trainer_staff_id)
                 VALUES (7, 1, 1, '2026-10-01', '2099-11-01', 'active', 1)",
            ] {
                sqlx::query(sql).execute(&pool).await.unwrap();
            }
            assign_pt_trainer(&pool, 1, 1, 7).await.unwrap();
            assert!(check_pt_trainer(&pool, 1, 2, None).await.is_err(), "a second trainer waits");
            assert!(check_pt_trainer(&pool, 1, 1, None).await.is_ok(), "the same trainer is fine");
            assert_eq!(active_pt_lock(&pool, 1).await.unwrap().map(|l| l.1), Some(1));

            assert_eq!(release_ended_pt_trainers(&pool).await.unwrap(), 0, "still running");
            sqlx::query("UPDATE member_additional_subscription SET status = 'canceled' WHERE id = 7").execute(&pool).await.unwrap();
            assert_eq!(release_ended_pt_trainers(&pool).await.unwrap(), 1);
            let trainer: Option<i64> = sqlx::query_scalar("SELECT trainer_staff_id FROM member WHERE id = 1").fetch_one(&pool).await.unwrap();
            assert_eq!(trainer, None, "removed when the add-on ends");
        });
    }
}