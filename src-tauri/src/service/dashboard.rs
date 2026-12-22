//! Everything the Analytics page shows, for one date range, in one call.
//!
//! Every figure is compared with the period of the same length just before it, so a
//! number always comes with "up or down from what". Days and hours are the gym's
//! local ones (`'localtime'`), because "Monday 6pm" means the desk's Monday.

use crate::repository::RepositoryContext;
use chrono::{Duration, NaiveDate};
use serde_json::{json, Value};
use sqlx::SqlitePool;

/// When a member joined the gym: the registration date the desk recorded, not when
/// their row was created (members brought over from an older system or a spreadsheet
/// all have the day of the import as their row date).
const JOINED: &str = "COALESCE(m.first_registered_at, m.created_at)";

/// Income that counts: paid, not cancelled or refunded.
// The income here is before reversals, so an undone reversal's re-booking (the only
// income that refers to another record) is left out: the original is already counted.
const PAID_INCOME: &str = "t.transaction_type = 'income' AND t.reference_transaction_id IS NULL \
     AND COALESCE(t.payment_status, 'paid') NOT IN ('cancelled', 'refunded', 'pending')";

fn ymd(d: NaiveDate) -> String {
    d.format("%Y-%m-%d").to_string()
}

async fn scalar_f64(pool: &SqlitePool, sql: &str, from: &str, to: &str) -> Result<f64, sqlx::Error> {
    let (v,): (f64,) = sqlx::query_as(sql).bind(from).bind(to).fetch_one(pool).await?;
    Ok(v)
}

async fn scalar_i64(pool: &SqlitePool, sql: &str, from: &str, to: &str) -> Result<i64, sqlx::Error> {
    let (v,): (i64,) = sqlx::query_as(sql).bind(from).bind(to).fetch_one(pool).await?;
    Ok(v)
}

/// The period totals, for one window. Called for the chosen range and the one before.
async fn totals(pool: &SqlitePool, from: &str, to: &str) -> Result<Value, sqlx::Error> {
    let revenue = scalar_f64(
        pool,
        &format!(
            "SELECT CAST(COALESCE(SUM(t.amount), 0) AS REAL) FROM finance_transaction t \
              WHERE {} AND date(t.transaction_date, 'localtime') BETWEEN ?1 AND ?2",
            PAID_INCOME
        ),
        from,
        to,
    )
    .await?;
    let new_members = scalar_i64(
        pool,
        &format!("SELECT COUNT(*) FROM member m WHERE date({}, 'localtime') BETWEEN ?1 AND ?2", JOINED),
        from,
        to,
    )
    .await?;
    let checkins = scalar_i64(
        pool,
        "SELECT COUNT(*) FROM attendance WHERE date(date, 'localtime') BETWEEN ?1 AND ?2",
        from,
        to,
    )
    .await?;
    // Membership renewals: renewal payments not tied to an add-on.
    let renewals = scalar_i64(
        pool,
        &format!(
            "SELECT COUNT(*) FROM finance_transaction t JOIN income_category ic ON ic.id = t.income_category_id \
              WHERE {} AND ic.name = 'Renewal' AND t.additional_service_id IS NULL \
                AND date(t.transaction_date, 'localtime') BETWEEN ?1 AND ?2",
            PAID_INCOME
        ),
        from,
        to,
    )
    .await?;
    // Members whose membership ran out in the window and who are not back.
    let lapsed = scalar_i64(
        pool,
        "SELECT COUNT(*) FROM member WHERE status = 'inactive' \
            AND date(subscription_end_date, 'localtime') BETWEEN ?1 AND ?2",
        from,
        to,
    )
    .await?;
    let dropins = scalar_i64(
        pool,
        "SELECT COUNT(*) FROM service_usage WHERE date(usage_date, 'localtime') BETWEEN ?1 AND ?2",
        from,
        to,
    )
    .await?;
    let addon_sales = scalar_i64(
        pool,
        "SELECT COUNT(*) FROM member_additional_subscription WHERE date(created_at, 'localtime') BETWEEN ?1 AND ?2",
        from,
        to,
    )
    .await?;
    Ok(json!({
        "revenue": revenue,
        "new_members": new_members,
        "checkins": checkins,
        "renewals": renewals,
        "lapsed": lapsed,
        "dropins": dropins,
        "addon_sales": addon_sales,
    }))
}

/// The package of a member who joined (their package), or of a renewal (the package
/// paid for, else the member's). 0 when there is none; the same expression filters
/// the people lists, so a package's count and its list always agree.
const NEW_PLAN: &str = "COALESCE(m.service_id, 0)";
const RENEWAL_PLAN: &str = "COALESCE(t.service_id, m.service_id, 0)";

/// How a member heard about the gym, '' when it was not recorded. Also the filter of
/// the people list, so a source's count and its list always agree.
const HEARD_FROM: &str = "COALESCE(TRIM(m.heard_from), '')";

/// New members in a window per source: (source, count).
async fn by_source(pool: &SqlitePool, from: &str, to: &str) -> Result<Vec<(String, i64)>, sqlx::Error> {
    sqlx::query_as(&format!(
        "SELECT {source} AS src, COUNT(*) FROM member m \
          WHERE date({joined}, 'localtime') BETWEEN ?1 AND ?2 \
          GROUP BY src ORDER BY src = '', 2 DESC, src",
        source = HEARD_FROM,
        joined = JOINED,
    ))
    .bind(from)
    .bind(to)
    .fetch_all(pool)
    .await
}

/// A package's name, or what to call the lack of one.
fn plan_label(id: &str) -> String {
    format!(
        "COALESCE((SELECT name FROM service WHERE id = {0}), \
                  CASE WHEN {0} = 0 THEN 'No package' ELSE 'Removed package' END)",
        id
    )
}

/// New members and renewals in a window, per package: (package id, name, count, paid).
async fn by_plan(
    pool: &SqlitePool,
    from: &str,
    to: &str,
) -> Result<(Vec<(i64, String, i64)>, Vec<(i64, String, i64, f64)>), sqlx::Error> {
    let joined: Vec<(i64, String, i64)> = sqlx::query_as(&format!(
        "SELECT {plan} AS pid, {label}, COUNT(*) FROM member m \
          WHERE date({joined}, 'localtime') BETWEEN ?1 AND ?2 \
          GROUP BY pid ORDER BY 3 DESC",
        plan = NEW_PLAN,
        label = plan_label(NEW_PLAN),
        joined = JOINED,
    ))
    .bind(from)
    .bind(to)
    .fetch_all(pool)
    .await?;
    // Same rows as the renewals total: a renewal without a member still counts.
    let renewed: Vec<(i64, String, i64, f64)> = sqlx::query_as(&format!(
        "SELECT {plan} AS pid, {label}, COUNT(*), CAST(COALESCE(SUM(t.amount), 0) AS REAL) \
           FROM finance_transaction t JOIN income_category ic ON ic.id = t.income_category_id \
           LEFT JOIN member m ON m.id = t.member_id \
          WHERE {paid} AND ic.name = 'Renewal' AND t.additional_service_id IS NULL \
            AND date(t.transaction_date, 'localtime') BETWEEN ?1 AND ?2 \
          GROUP BY pid ORDER BY 3 DESC",
        plan = RENEWAL_PLAN,
        label = plan_label(RENEWAL_PLAN),
        paid = PAID_INCOME,
    ))
    .bind(from)
    .bind(to)
    .fetch_all(pool)
    .await?;
    Ok((joined, renewed))
}

/// The whole dashboard for `from..=to` (local dates).
pub async fn dashboard(repo: &RepositoryContext, from: NaiveDate, to: NaiveDate) -> Result<Value, sqlx::Error> {
    let pool = &repo.pool;
    let (from, to) = if from <= to { (from, to) } else { (to, from) };
    let days = (to - from).num_days() + 1;
    let prev_to = from - Duration::days(1);
    let prev_from = prev_to - Duration::days(days - 1);
    let (f, t) = (ymd(from), ymd(to));

    let current = totals(pool, &f, &t).await?;
    let previous = totals(pool, &ymd(prev_from), &ymd(prev_to)).await?;

    // New members and renewals per package, each with the period before for comparison.
    let (joined_now, renewed_now) = by_plan(pool, &f, &t).await?;
    let (joined_before, renewed_before) = by_plan(pool, &ymd(prev_from), &ymd(prev_to)).await?;
    let before_joined: std::collections::HashMap<i64, i64> =
        joined_before.iter().map(|(id, _, c)| (*id, *c)).collect();
    let before_renewed: std::collections::HashMap<i64, i64> =
        renewed_before.iter().map(|(id, _, c, _)| (*id, *c)).collect();
    let new_by_plan: Vec<Value> = joined_now
        .into_iter()
        .map(|(id, label, count)| {
            json!({ "plan_id": id, "label": label, "count": count,
                    "previous": before_joined.get(&id).copied().unwrap_or(0) })
        })
        .collect();
    let renewals_by_plan: Vec<Value> = renewed_now
        .into_iter()
        .map(|(id, label, count, amount)| {
            json!({ "plan_id": id, "label": label, "count": count, "amount": amount,
                    "previous": before_renewed.get(&id).copied().unwrap_or(0) })
        })
        .collect();

    // Where new members came from, with the period before for comparison.
    let source_before: std::collections::HashMap<String, i64> =
        by_source(pool, &ymd(prev_from), &ymd(prev_to)).await?.into_iter().collect();
    let new_by_source: Vec<Value> = by_source(pool, &f, &t)
        .await?
        .into_iter()
        .map(|(source, count)| {
            let previous = source_before.get(&source).copied().unwrap_or(0);
            json!({ "source": source, "count": count, "previous": previous })
        })
        .collect();

    // Right now, independent of the range.
    let (active, frozen, pending): (i64, i64, i64) = sqlx::query_as(
        "SELECT COALESCE(SUM(status = 'active'), 0), COALESCE(SUM(status = 'frozen'), 0), \
                COALESCE(SUM(status = 'pending'), 0) FROM member",
    )
    .fetch_one(pool)
    .await?;
    let (expiring_7d,): (i64,) = sqlx::query_as(
        "SELECT COUNT(*) FROM member WHERE status = 'active' \
            AND julianday(subscription_end_date) BETWEEN julianday('now') AND julianday('now', '+7 days')",
    )
    .fetch_one(pool)
    .await?;
    let (active_addons,): (i64,) = sqlx::query_as(
        "SELECT COUNT(*) FROM member_additional_subscription \
          WHERE status = 'active' AND frozen = 0 AND julianday(end_date) > julianday('now')",
    )
    .fetch_one(pool)
    .await?;

    // Series by day.
    let revenue_by_day: Vec<(String, f64)> = sqlx::query_as(&format!(
        "SELECT date(t.transaction_date, 'localtime') d, CAST(SUM(t.amount) AS REAL) FROM finance_transaction t \
          WHERE {} AND date(t.transaction_date, 'localtime') BETWEEN ?1 AND ?2 GROUP BY d ORDER BY d",
        PAID_INCOME
    ))
    .bind(&f)
    .bind(&t)
    .fetch_all(pool)
    .await?;
    let checkins_by_day: Vec<(String, i64)> = sqlx::query_as(
        "SELECT date(date, 'localtime') d, COUNT(*) FROM attendance \
          WHERE date(date, 'localtime') BETWEEN ?1 AND ?2 GROUP BY d ORDER BY d",
    )
    .bind(&f)
    .bind(&t)
    .fetch_all(pool)
    .await?;
    let new_members_by_day: Vec<(String, i64)> = sqlx::query_as(
        &format!(
            "SELECT date({0}, 'localtime') d, COUNT(*) FROM member m \
              WHERE date({0}, 'localtime') BETWEEN ?1 AND ?2 GROUP BY d ORDER BY d",
            JOINED
        ),
    )
    .bind(&f)
    .bind(&t)
    .fetch_all(pool)
    .await?;

    // Where the money came from. Add-ons, drop-ins and inventory are named by what was
    // sold, since their payments sit under the general Subscription/Renewal categories.
    let revenue_by_source: Vec<(String, f64)> = sqlx::query_as(&format!(
        "SELECT CASE WHEN t.stock_count_id IS NOT NULL THEN 'Inventory' \
                     WHEN t.additional_service_id IS NOT NULL THEN 'Add-ons' \
                     WHEN t.usage_service_id IS NOT NULL THEN 'Drop-ins' \
                     ELSE COALESCE(ic.name, 'Other') END src, \
                CAST(SUM(t.amount) AS REAL) \
           FROM finance_transaction t LEFT JOIN income_category ic ON ic.id = t.income_category_id \
          WHERE {} AND date(t.transaction_date, 'localtime') BETWEEN ?1 AND ?2 \
          GROUP BY src ORDER BY 2 DESC",
        PAID_INCOME
    ))
    .bind(&f)
    .bind(&t)
    .fetch_all(pool)
    .await?;
    let revenue_by_method: Vec<(String, f64)> = sqlx::query_as(&format!(
        "SELECT COALESCE(pm.name, 'Unspecified'), CAST(SUM(t.amount) AS REAL) \
           FROM finance_transaction t LEFT JOIN payment_method pm ON pm.id = t.payment_method_id \
          WHERE {} AND date(t.transaction_date, 'localtime') BETWEEN ?1 AND ?2 \
          GROUP BY 1 ORDER BY 2 DESC",
        PAID_INCOME
    ))
    .bind(&f)
    .bind(&t)
    .fetch_all(pool)
    .await?;

    // When people come: weekday (0 = Sunday) by hour.
    let heatmap: Vec<(i64, i64, i64)> = sqlx::query_as(
        "SELECT CAST(strftime('%w', date, 'localtime') AS INTEGER), \
                CAST(strftime('%H', date, 'localtime') AS INTEGER), COUNT(*) \
           FROM attendance WHERE date(date, 'localtime') BETWEEN ?1 AND ?2 GROUP BY 1, 2",
    )
    .bind(&f)
    .bind(&t)
    .fetch_all(pool)
    .await?;

    // Plans and add-ons by who is on them now.
    let plans: Vec<(String, i64, i64)> = sqlx::query_as(
        "SELECT s.name, COALESCE(SUM(m.status = 'active'), 0), COUNT(m.id) \
           FROM service s LEFT JOIN member m ON m.service_id = s.id \
          GROUP BY s.id HAVING COUNT(m.id) > 0 ORDER BY 2 DESC, 3 DESC",
    )
    .fetch_all(pool)
    .await?;
    let addons: Vec<(String, i64, i64)> = sqlx::query_as(
        "SELECT ads.name, \
                COALESCE(SUM(CASE WHEN mas.status = 'active' AND mas.frozen = 0 \
                                   AND julianday(mas.end_date) > julianday('now') THEN 1 ELSE 0 END), 0), \
                COALESCE(SUM(CASE WHEN julianday(mas.end_date) <= julianday('now') AND mas.frozen = 0 \
                                   AND mas.status <> 'canceled' THEN 1 ELSE 0 END), 0) \
           FROM additional_service ads JOIN member_additional_subscription mas ON mas.additional_service_id = ads.id \
          GROUP BY ads.id ORDER BY 2 DESC",
    )
    .fetch_all(pool)
    .await?;

    // Lists to act on.
    let expiring: Vec<(i64, String, String, Option<String>, String)> = sqlx::query_as(
        "SELECT m.id, m.full_name, m.phone_number, s.name, CAST(m.subscription_end_date AS TEXT) \
           FROM member m LEFT JOIN service s ON s.id = m.service_id \
          WHERE m.status = 'active' \
            AND julianday(m.subscription_end_date) BETWEEN julianday('now') AND julianday('now', '+7 days') \
          ORDER BY julianday(m.subscription_end_date) LIMIT 25",
    )
    .fetch_all(pool)
    .await?;
    let lapsed_list: Vec<(i64, String, String, Option<String>, String)> = sqlx::query_as(
        "SELECT m.id, m.full_name, m.phone_number, s.name, CAST(m.subscription_end_date AS TEXT) \
           FROM member m LEFT JOIN service s ON s.id = m.service_id \
          WHERE m.status = 'inactive' AND date(m.subscription_end_date, 'localtime') BETWEEN ?1 AND ?2 \
          ORDER BY julianday(m.subscription_end_date) DESC LIMIT 25",
    )
    .bind(&f)
    .bind(&t)
    .fetch_all(pool)
    .await?;
    let top_attendees: Vec<(i64, String, i64)> = sqlx::query_as(
        "SELECT m.id, m.full_name, COUNT(*) c FROM attendance a JOIN member m ON m.id = a.member_id \
          WHERE date(a.date, 'localtime') BETWEEN ?1 AND ?2 GROUP BY m.id ORDER BY c DESC LIMIT 10",
    )
    .bind(&f)
    .bind(&t)
    .fetch_all(pool)
    .await?;

    let person = |(id, name, phone, plan, end): (i64, String, String, Option<String>, String)| {
        json!({ "id": id, "full_name": name, "phone_number": phone, "plan": plan, "end_date": end })
    };

    Ok(json!({
        "range": { "from": f, "to": t, "days": days, "prev_from": ymd(prev_from), "prev_to": ymd(prev_to) },
        "current": current,
        "previous": previous,
        "new_by_plan": new_by_plan,
        "renewals_by_plan": renewals_by_plan,
        "new_by_source": new_by_source,
        "now": {
            "active_members": active,
            "frozen_members": frozen,
            "pending_members": pending,
            "expiring_7d": expiring_7d,
            "active_addons": active_addons,
        },
        "revenue_by_day": revenue_by_day.into_iter().map(|(d, v)| json!({ "date": d, "value": v })).collect::<Vec<_>>(),
        "checkins_by_day": checkins_by_day.into_iter().map(|(d, v)| json!({ "date": d, "value": v })).collect::<Vec<_>>(),
        "new_members_by_day": new_members_by_day.into_iter().map(|(d, v)| json!({ "date": d, "value": v })).collect::<Vec<_>>(),
        "revenue_by_source": revenue_by_source.into_iter().map(|(l, v)| json!({ "label": l, "value": v })).collect::<Vec<_>>(),
        "revenue_by_method": revenue_by_method.into_iter().map(|(l, v)| json!({ "label": l, "value": v })).collect::<Vec<_>>(),
        "heatmap": heatmap.into_iter().map(|(w, h, c)| json!({ "weekday": w, "hour": h, "count": c })).collect::<Vec<_>>(),
        "plans": plans.into_iter().map(|(l, a, tot)| json!({ "label": l, "active": a, "total": tot })).collect::<Vec<_>>(),
        "addons": addons.into_iter().map(|(l, a, e)| json!({ "label": l, "active": a, "expired": e })).collect::<Vec<_>>(),
        "expiring": expiring.into_iter().map(person).collect::<Vec<_>>(),
        "lapsed": lapsed_list.into_iter().map(person).collect::<Vec<_>>(),
        "top_attendees": top_attendees.into_iter().map(|(id, n, c)| json!({ "id": id, "full_name": n, "count": c })).collect::<Vec<_>>(),
    }))
}

/// One page of the members who joined (`kind = "new"`) or renewed their membership
/// (`kind = "renewed"`) in `from..=to` (local dates), newest first. `q` narrows by
/// name or phone, `plan` to one package (0: none) as counted in `new_by_plan` and
/// `renewals_by_plan`, `source` new members to one source ('': not recorded) as
/// counted in `new_by_source`. Loaded on demand so the dashboard itself stays one light call.
#[allow(clippy::too_many_arguments)]
pub async fn people(
    repo: &RepositoryContext,
    kind: &str,
    from: NaiveDate,
    to: NaiveDate,
    q: Option<&str>,
    plan: Option<i64>,
    source: Option<&str>,
    page: i64,
    page_size: i64,
) -> Result<Value, sqlx::Error> {
    let pool = &repo.pool;
    let (from, to) = if from <= to { (from, to) } else { (to, from) };
    let (f, t) = (ymd(from), ymd(to));
    let page_size = page_size.clamp(1, 100);
    let offset = (page.max(1) - 1) * page_size;
    let like = format!("%{}%", q.map(str::trim).unwrap_or(""));

    if kind == "renewed" {
        let base = format!(
            "FROM finance_transaction t \
               JOIN income_category ic ON ic.id = t.income_category_id \
               JOIN member m ON m.id = t.member_id \
              WHERE {} AND ic.name = 'Renewal' AND t.additional_service_id IS NULL \
                AND date(t.transaction_date, 'localtime') BETWEEN ?1 AND ?2 \
                AND (m.full_name LIKE ?3 OR m.phone_number LIKE ?3) \
                AND (?4 IS NULL OR {} = ?4)",
            PAID_INCOME, RENEWAL_PLAN
        );
        let (total, renewals): (i64, i64) = sqlx::query_as(&format!(
            "SELECT COUNT(DISTINCT m.id), COUNT(*) {}",
            base
        ))
        .bind(&f)
        .bind(&t)
        .bind(&like)
        .bind(plan)
        .fetch_one(pool)
        .await?;
        let rows: Vec<(i64, String, String, Option<String>, String, String, i64, f64)> = sqlx::query_as(&format!(
            "SELECT m.id, m.full_name, m.phone_number, \
                    (SELECT name FROM service WHERE id = m.service_id), \
                    CAST(MAX(t.transaction_date) AS TEXT), m.status, COUNT(*), CAST(SUM(t.amount) AS REAL) \
               {} GROUP BY m.id ORDER BY MAX(julianday(t.transaction_date)) DESC LIMIT ?5 OFFSET ?6",
            base
        ))
        .bind(&f)
        .bind(&t)
        .bind(&like)
        .bind(plan)
        .bind(page_size)
        .bind(offset)
        .fetch_all(pool)
        .await?;
        return Ok(json!({
            "total": total,
            "events": renewals,
            "page": page.max(1),
            "page_size": page_size,
            "items": rows.into_iter().map(|(id, name, phone, plan, date, status, count, amount)| json!({
                "id": id, "full_name": name, "phone_number": phone, "plan": plan,
                "date": date, "status": status, "count": count, "amount": amount,
            })).collect::<Vec<_>>(),
        }));
    }

    let base = format!(
        "FROM member m WHERE date({}, 'localtime') BETWEEN ?1 AND ?2 \
           AND (m.full_name LIKE ?3 OR m.phone_number LIKE ?3) \
           AND (?4 IS NULL OR {} = ?4) AND (?5 IS NULL OR {} = ?5)",
        JOINED, NEW_PLAN, HEARD_FROM
    );
    let (total,): (i64,) = sqlx::query_as(&format!("SELECT COUNT(*) {}", base))
        .bind(&f)
        .bind(&t)
        .bind(&like)
        .bind(plan)
        .bind(source)
        .fetch_one(pool)
        .await?;
    let rows: Vec<(i64, String, String, Option<String>, String, String)> = sqlx::query_as(&format!(
        "SELECT m.id, m.full_name, m.phone_number, (SELECT name FROM service WHERE id = m.service_id), \
                CAST({joined} AS TEXT), m.status \
           {base} ORDER BY julianday({joined}) DESC LIMIT ?6 OFFSET ?7",
        joined = JOINED,
        base = base
    ))
    .bind(&f)
    .bind(&t)
    .bind(&like)
    .bind(plan)
    .bind(source)
    .bind(page_size)
    .bind(offset)
    .fetch_all(pool)
    .await?;
    Ok(json!({
        "total": total,
        "events": total,
        "page": page.max(1),
        "page_size": page_size,
        "items": rows.into_iter().map(|(id, name, phone, plan, date, status)| json!({
            "id": id, "full_name": name, "phone_number": phone, "plan": plan,
            "date": date, "status": status, "count": 1, "amount": null,
        })).collect::<Vec<_>>(),
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn block_on<F: std::future::Future>(fut: F) -> F::Output {
        tokio::runtime::Runtime::new().expect("tokio runtime").block_on(fut)
    }

    async fn exec(pool: &SqlitePool, sql: &str) {
        sqlx::query(sql).execute(pool).await.unwrap();
    }

    #[test]
    fn new_and_renewed_split_by_package_add_up_and_filter_the_lists() {
        block_on(async {
            let pool = crate::db::test_pool().await;
            let repo = RepositoryContext { pool: pool.clone() };
            exec(&pool, "INSERT INTO service (id, name, period, price, category, usage_type, status)
                         VALUES (1, 'Monthly', 30, 1000, 'gym', 'unlimited', 'active'),
                                (2, 'Quarterly', 90, 2700, 'gym', 'unlimited', 'active')").await;
            // Three new members today: two Monthly, one with no package.
            exec(&pool, "INSERT INTO member (id, full_name, phone_number, subscription_start_date, subscription_end_date,
                                             subscription_status, status, service_id)
                         VALUES (1, 'Abebe', '0911', datetime('now'), datetime('now', '+30 days'), 'active', 'active', 1),
                                (2, 'Sara', '0922', datetime('now'), datetime('now', '+30 days'), 'active', 'active', 1),
                                (3, 'Kebede', '0933', datetime('now'), datetime('now', '+30 days'), 'active', 'active', NULL)").await;
            // Brought over from the old records today, but a member since 2025: not new.
            exec(&pool, "INSERT INTO member (id, full_name, phone_number, first_registered_at, subscription_start_date,
                                             subscription_end_date, subscription_status, status, service_id)
                         VALUES (4, 'Imported', '0944', '2025-03-01 00:00:00', datetime('now'), datetime('now', '+30 days'),
                                 'active', 'active', 1)").await;
            exec(&pool, "INSERT INTO additional_service (id, name, category) VALUES (7, 'Sauna', 'wellness')").await;
            // Renewals today: Sara twice on Quarterly, Abebe once with the package left off
            // the payment (counted under his own), and one add-on renewal that is not a
            // membership renewal.
            exec(&pool, "INSERT INTO \"transaction\" (transaction_type, amount, transaction_date, description, member_id,
                                                      service_id, income_category_id, payment_status, additional_service_id)
                         VALUES ('income', 2700, datetime('now'), 'r', 2, 2, (SELECT id FROM income_category WHERE name = 'Renewal'), 'paid', NULL),
                                ('income', 2700, datetime('now'), 'r', 2, 2, (SELECT id FROM income_category WHERE name = 'Renewal'), 'paid', NULL),
                                ('income', 1000, datetime('now'), 'r', 1, NULL, (SELECT id FROM income_category WHERE name = 'Renewal'), 'paid', NULL),
                                ('income', 300, datetime('now'), 'addon', 1, NULL, (SELECT id FROM income_category WHERE name = 'Renewal'), 'paid', 7)").await;

            let today = chrono::Local::now().date_naive();
            let d = dashboard(&repo, today, today).await.unwrap();

            let new_by_plan = d["new_by_plan"].as_array().unwrap();
            let sum_new: i64 = new_by_plan.iter().map(|p| p["count"].as_i64().unwrap()).sum();
            assert_eq!(sum_new, d["current"]["new_members"].as_i64().unwrap(), "packages add up to the card");
            assert_eq!(d["current"]["new_members"], 3, "counted by when they registered, not when the row was made");
            let by_day: i64 = d["new_members_by_day"].as_array().unwrap().iter().map(|p| p["value"].as_i64().unwrap()).sum();
            assert_eq!(by_day, 3);
            assert_eq!(new_by_plan[0]["label"], "Monthly");
            assert_eq!(new_by_plan[0]["count"], 2);
            assert!(new_by_plan.iter().any(|p| p["label"] == "No package" && p["plan_id"] == 0));

            let renewals_by_plan = d["renewals_by_plan"].as_array().unwrap();
            let sum_ren: i64 = renewals_by_plan.iter().map(|p| p["count"].as_i64().unwrap()).sum();
            assert_eq!(sum_ren, d["current"]["renewals"].as_i64().unwrap(), "packages add up to the card");
            let quarterly = renewals_by_plan.iter().find(|p| p["label"] == "Quarterly").unwrap();
            assert_eq!(quarterly["count"], 2);
            assert_eq!(quarterly["amount"], 5400.0);
            assert_eq!(quarterly["previous"], 0);
            assert!(renewals_by_plan.iter().any(|p| p["label"] == "Monthly" && p["count"] == 1));

            // A package's list holds exactly the people its count is about.
            let monthly_new = people(&repo, "new", today, today, None, Some(1), None, 1, 20).await.unwrap();
            assert_eq!(monthly_new["total"], 2);
            let none_new = people(&repo, "new", today, today, None, Some(0), None, 1, 20).await.unwrap();
            assert_eq!(none_new["items"][0]["full_name"], "Kebede");
            let quarterly_ren = people(&repo, "renewed", today, today, None, Some(2), None, 1, 20).await.unwrap();
            assert_eq!((quarterly_ren["total"].as_i64(), quarterly_ren["events"].as_i64()), (Some(1), Some(2)));
            let all_ren = people(&repo, "renewed", today, today, None, None, None, 1, 20).await.unwrap();
            assert_eq!(all_ren["events"], 3, "no package filter: everything, as before");
        });
    }

    #[test]
    fn new_members_split_by_how_they_heard_add_up_and_filter_the_list() {
        block_on(async {
            let pool = crate::db::test_pool().await;
            let repo = RepositoryContext { pool: pool.clone() };
            // Today: two from TikTok, one from a friend, two not recorded (never asked,
            // or blank). Last week: one from TikTok.
            exec(&pool, "INSERT INTO member (id, full_name, phone_number, first_registered_at, subscription_start_date,
                                             subscription_end_date, subscription_status, status, heard_from)
                         VALUES (1, 'Abebe', '0911', datetime('now'), datetime('now'), datetime('now', '+30 days'), 'active', 'active', 'TikTok'),
                                (2, 'Sara', '0922', datetime('now'), datetime('now'), datetime('now', '+30 days'), 'active', 'active', 'TikTok'),
                                (3, 'Kebede', '0933', datetime('now'), datetime('now'), datetime('now', '+30 days'), 'active', 'active', 'Friend or family'),
                                (4, 'Hana', '0944', datetime('now'), datetime('now'), datetime('now', '+30 days'), 'active', 'active', NULL),
                                (5, 'Liya', '0955', datetime('now'), datetime('now'), datetime('now', '+30 days'), 'active', 'active', ' '),
                                (6, 'Dawit', '0966', datetime('now', '-7 days'), datetime('now'), datetime('now', '+30 days'), 'active', 'active', 'TikTok')").await;

            let today = chrono::Local::now().date_naive();
            let from = today - Duration::days(4);
            let d = dashboard(&repo, from, today).await.unwrap();
            let rows: Vec<(String, i64, i64)> = d["new_by_source"].as_array().unwrap().iter()
                .map(|s| (s["source"].as_str().unwrap().to_string(), s["count"].as_i64().unwrap(), s["previous"].as_i64().unwrap()))
                .collect();
            assert_eq!(
                rows,
                vec![("TikTok".into(), 2, 1), ("Friend or family".into(), 1, 0), (String::new(), 2, 0)],
                "biggest first, not recorded last"
            );
            assert_eq!(rows.iter().map(|r| r.1).sum::<i64>(), d["current"]["new_members"].as_i64().unwrap());

            for (source, count, _) in &rows {
                let list = people(&repo, "new", from, today, None, None, Some(source), 1, 20).await.unwrap();
                assert_eq!(list["total"].as_i64(), Some(*count), "the list behind '{}'", source);
                assert_eq!(list["items"].as_array().unwrap().len() as i64, *count);
            }
            let one = people(&repo, "new", from, today, Some("Sara"), None, Some("TikTok"), 1, 20).await.unwrap();
            assert_eq!(one["total"], 1, "search still narrows within a source");
        });
    }
}
