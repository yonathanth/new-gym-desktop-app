use serde::{Deserialize, Serialize};
use crate::repository::{self, RepositoryContext};
use base64::Engine;
use sqlx::{Column, Row, TypeInfo, ValueRef};
use std::collections::BTreeMap;

#[derive(Debug, Serialize, Deserialize)]
pub struct ExportBundleV1 {
    /// 1: typed sections plus a few whole tables (older builds).
    /// 2: every table, whole, in `tables`; the typed sections are empty.
    pub version: u8,
    #[serde(default)]
    pub services: Vec<repository::service::ServiceRecord>,
    #[serde(default)]
    pub members: Vec<repository::member::MemberRecord>,
    #[serde(default)]
    pub payment_methods: Option<Vec<repository::financial::PaymentMethodRecord>>,
    #[serde(default)]
    pub income_categories: Option<Vec<repository::financial::IncomeCategoryRecord>>,
    #[serde(default)]
    pub expense_categories: Option<Vec<repository::financial::ExpenseCategoryRecord>>,
    #[serde(default)]
    pub transactions: Option<Vec<repository::financial::TransactionRecord>>,
    #[serde(default)]
    pub health_metric_history: Option<Vec<repository::health_metrics::HealthMetricHistoryRecord>>,
    #[serde(default)]
    pub health_metric_standards: Option<Vec<repository::health_metrics::HealthMetricStandardRecord>>,
    #[serde(default)]
    pub health_metric_reminders: Option<Vec<repository::health_metrics::HealthMetricReminderRecord>>,
    #[serde(default)]
    pub staff: Option<Vec<repository::staff::StaffRecord>>,
    #[serde(default)]
    pub staff_attendance: Option<Vec<repository::staff::StaffAttendanceRecord>>,
    #[serde(default)]
    pub additional_services: Option<Vec<repository::additional_service::AdditionalServiceRecord>>,
    #[serde(default)]
    pub member_additional_subscriptions: Option<Vec<repository::additional_service::MemberAdditionalSubscriptionRecord>>,

    /// Tables carried verbatim, keyed by table name.
    ///
    /// Everything above is a hand-written struct with a hand-written INSERT, which is
    /// why the bundle silently lost whole features as the schema grew: discounts,
    /// drop-ins, schedules and leads were simply never added. These are dumped and
    /// restored column-by-column instead, so a new column travels without anyone
    /// remembering to widen a struct.
    #[serde(default)]
    pub tables: Option<BTreeMap<String, TableRows>>,
}

/// Rows of one table, each a map of column name to value.
pub type TableRows = Vec<serde_json::Map<String, serde_json::Value>>;

/// The current bundle format: every table, whole.
pub const BUNDLE_VERSION: u8 = 2;

/// Tables a backup deliberately leaves out. Everything else in the database is
/// carried, so a table added by a future migration is backed up without anyone
/// having to remember it.
///
/// - `_sqlx_migrations`: the schema history belongs to the build, not the data;
/// - `device_command`: queued terminal instructions. Replayed on another computer
///   they would write stale state to the door.
/// `sync_deletion` and `sync_event` belong to this computer's link with the website: a
/// restored computer must not replay the old one's deletions or notifications.
pub const EXCLUDED_TABLES: &[&str] = &[
    "_sqlx_migrations",
    // Who is signed in on this computer, and the restore's own switch (0082, 0084): state of
    // the running app, not gym data.
    "current_actor",
    "device_command",
    "history_pause",
    "sync_deletion",
    "sync_event",
];

/// Every table a version 2 backup carries, read from the database itself.
pub async fn backup_tables(pool: &sqlx::SqlitePool) -> Result<Vec<String>, ImportExportError> {
    let names: Vec<String> = sqlx::query_scalar(
        "SELECT name FROM sqlite_master WHERE type = 'table' AND name NOT LIKE 'sqlite_%' ORDER BY name",
    )
    .fetch_all(pool)
    .await?;
    Ok(names
        .into_iter()
        .filter(|n| !EXCLUDED_TABLES.contains(&n.as_str()))
        .collect())
}

/// Tables carried verbatim by version 1 bundles, parents before children.
///
/// The order is the insert order and its reverse is the delete order, so foreign keys
/// hold in both directions. Anything referencing `member`, `staff`, `transaction` or
/// `payment_method` comes last, since those are written by the typed section above.
const VERBATIM_TABLES: &[&str] = &[
    "usage_service",
    "discount",
    "discount_target",
    "finance_cut",
    "finance_cut_target",
    "schedule",
    "schedule_item",
    "potential_customer",
    "service_usage",
    "app_user",
    "system_settings",
    "member_group",
    "member_group_member",
];

#[derive(Debug, thiserror::Error)]
pub enum ImportExportError {
    /// Carries the underlying message. Discarding it left "Database error" as the
    /// only clue when an export failed, which is no clue at all.
    #[error("database_error: {0}")]
    Database(String),
    #[error("invalid_format: {0}")]
    InvalidFormat(String),
}

impl From<sqlx::Error> for ImportExportError {
    fn from(e: sqlx::Error) -> Self {
        ImportExportError::Database(e.to_string())
    }
}

pub async fn export_all(repo_ctx: &RepositoryContext) -> Result<ExportBundleV1, ImportExportError> {
    let mut tables = BTreeMap::new();
    for name in backup_tables(&repo_ctx.pool).await? {
        let rows = dump_table(&repo_ctx.pool, &name).await?;
        tables.insert(name, rows);
    }
    Ok(ExportBundleV1 {
        version: BUNDLE_VERSION,
        services: Vec::new(),
        members: Vec::new(),
        payment_methods: None,
        income_categories: None,
        expense_categories: None,
        transactions: None,
        health_metric_history: None,
        health_metric_standards: None,
        health_metric_reminders: None,
        staff: None,
        staff_attendance: None,
        additional_services: None,
        member_additional_subscriptions: None,
        tables: Some(tables),
    })
}

fn bundle_has_financial_data(bundle: &ExportBundleV1) -> bool {
    bundle.transactions.as_ref().map_or(false, |t| !t.is_empty())
        || bundle.payment_methods.as_ref().map_or(false, |p| !p.is_empty())
        || bundle.income_categories.as_ref().map_or(false, |i| !i.is_empty())
        || bundle.expense_categories.as_ref().map_or(false, |e| !e.is_empty())
}

fn bundle_has_health_data(bundle: &ExportBundleV1) -> bool {
    bundle.health_metric_history.as_ref().map_or(false, |h| !h.is_empty())
        || bundle.health_metric_standards.as_ref().map_or(false, |s| !s.is_empty())
        || bundle.health_metric_reminders.as_ref().map_or(false, |r| !r.is_empty())
}

fn bundle_has_staff_data(bundle: &ExportBundleV1) -> bool {
    bundle.staff.as_ref().map_or(false, |s| !s.is_empty())
        || bundle.staff_attendance.as_ref().map_or(false, |a| !a.is_empty())
}

pub async fn import_bundle(repo_ctx: &RepositoryContext, bundle: ExportBundleV1) -> Result<(), ImportExportError> {
    match bundle.version {
        1 => import_v1(repo_ctx, bundle).await,
        2 => import_v2(repo_ctx, bundle).await,
        _ => Err(ImportExportError::InvalidFormat(
            "This backup was made by a newer version of the app. Update the app, then import it.".into(),
        )),
    }
}

/// Refuses to import over a database that already holds a gym's data.
async fn ensure_empty(tx: &mut sqlx::Transaction<'_, sqlx::Sqlite>) -> Result<(), ImportExportError> {
    let (svc_count, mem_count): (i64, i64) = sqlx::query_as(
        "SELECT (SELECT COUNT(1) FROM service) as svc, (SELECT COUNT(1) FROM member) as mem"
    ).fetch_one(&mut **tx).await?;
    if svc_count > 0 || mem_count > 0 {
        return Err(ImportExportError::InvalidFormat("database_not_empty".into()));
    }
    Ok(())
}

/// Restores a version 2 backup: every table replaced by the backup's copy.
///
/// Foreign keys are checked once at commit rather than row by row, so tables can be
/// written in any order. Anything the backup holds that this database has no place
/// for stops the import rather than being quietly dropped.
async fn import_v2(repo_ctx: &RepositoryContext, bundle: ExportBundleV1) -> Result<(), ImportExportError> {
    let tables = bundle.tables.unwrap_or_default();
    let here = backup_tables(&repo_ctx.pool).await?;

    let unknown_tables: Vec<&String> = tables
        .keys()
        .filter(|t| !here.contains(t) && !EXCLUDED_TABLES.contains(&t.as_str()))
        .collect();
    if !unknown_tables.is_empty() {
        return Err(ImportExportError::InvalidFormat(format!(
            "This backup has data this version of the app cannot hold ({}). Update the app, then import it.",
            unknown_tables.iter().map(|s| s.as_str()).collect::<Vec<_>>().join(", ")
        )));
    }

    let mut tx = repo_ctx.pool.begin().await?;
    ensure_empty(&mut tx).await?;
    sqlx::query("PRAGMA defer_foreign_keys = ON").execute(&mut *tx).await?;
    // The restored rows bring their own history; keep the history triggers quiet.
    sqlx::query("INSERT OR IGNORE INTO history_pause (id) VALUES (1)").execute(&mut *tx).await?;

    for name in here.iter().filter(|n| tables.contains_key(*n)) {
        sqlx::query(&format!("DELETE FROM \"{}\"", name)).execute(&mut *tx).await?;
    }
    for (name, rows) in &tables {
        if EXCLUDED_TABLES.contains(&name.as_str()) {
            continue;
        }
        let dropped = restore_table(&mut tx, name, rows).await?;
        if !dropped.is_empty() {
            return Err(ImportExportError::InvalidFormat(format!(
                "This backup has fields this version of the app cannot hold ({}: {}). Update the app, then import it.",
                name,
                dropped.join(", ")
            )));
        }
    }

    // The terminal comes back switched off: a restored computer must not start
    // driving the door until someone has checked it is the right one. Nothing queued
    // for it on the old computer is carried either.
    sqlx::query("UPDATE device_terminal SET enabled = 0, last_seen_at = NULL, last_error = NULL")
        .execute(&mut *tx)
        .await?;
    sqlx::query("DELETE FROM device_command").execute(&mut *tx).await?;

    verify_restored(&mut tx, &tables).await?;
    // Restoring re-inserts every payment; those are history, not news for the website.
    sqlx::query("DELETE FROM sync_event").execute(&mut *tx).await?;
    seed_missing_price_history(&mut tx).await?;
    sqlx::query("DELETE FROM history_pause").execute(&mut *tx).await?;

    tx.commit().await?;
    Ok(())
}

/// Checks, before committing, that the database now holds what the backup did: the
/// same number of rows in every table, and every payment still attached to the member
/// it was taken from. An import that would lose either is rolled back whole, leaving
/// the database as empty as it was, rather than quietly restoring a gym with its
/// payments cut loose from its members.
async fn verify_restored(
    tx: &mut sqlx::Transaction<'_, sqlx::Sqlite>,
    tables: &BTreeMap<String, TableRows>,
) -> Result<(), ImportExportError> {
    for (name, rows) in tables {
        if EXCLUDED_TABLES.contains(&name.as_str()) {
            continue;
        }
        let (n,): (i64,) = sqlx::query_as(&format!("SELECT COUNT(*) FROM \"{}\"", name))
            .fetch_one(&mut **tx)
            .await?;
        if n != rows.len() as i64 {
            return Err(ImportExportError::InvalidFormat(format!(
                "The backup has {} row(s) in {} but only {} could be restored. Nothing was imported.",
                rows.len(),
                name,
                n
            )));
        }
    }

    if let Some(rows) = tables.get("transaction") {
        let want = rows
            .iter()
            .filter(|r| matches!(r.get("member_id"), Some(v) if !v.is_null()))
            .count() as i64;
        let (got,): (i64,) = sqlx::query_as(
            "SELECT COUNT(*) FROM \"transaction\" t WHERE EXISTS (SELECT 1 FROM member m WHERE m.id = t.member_id)",
        )
        .fetch_one(&mut **tx)
        .await?;
        if got != want {
            return Err(ImportExportError::InvalidFormat(format!(
                "{} payment(s) in the backup belong to a member but only {} are still linked after restoring. Nothing was imported.",
                want, got
            )));
        }
    }
    Ok(())
}

/// Restores a version 1 backup, from builds that exported typed sections.
async fn import_v1(repo_ctx: &RepositoryContext, bundle: ExportBundleV1) -> Result<(), ImportExportError> {
    let mut tx = repo_ctx.pool.begin().await?;
    // Payments refer to discounts, add-ons and drop-in services restored further
    // down; checking keys at commit lets each section be written in turn.
    sqlx::query("PRAGMA defer_foreign_keys = ON").execute(&mut *tx).await?;

    // Only allow import when DB is empty (no services and no members)
    ensure_empty(&mut tx).await?;
    sqlx::query("INSERT OR IGNORE INTO history_pause (id) VALUES (1)").execute(&mut *tx).await?;

    // If bundle contains financial data, clear financial tables so bundle is source of truth
    if bundle_has_financial_data(&bundle) {
        sqlx::query("DELETE FROM \"transaction\"").execute(&mut *tx).await?;
        sqlx::query("DELETE FROM payment_method").execute(&mut *tx).await?;
        sqlx::query("DELETE FROM income_category").execute(&mut *tx).await?;
        sqlx::query("DELETE FROM expense_category").execute(&mut *tx).await?;
    }

    // If bundle contains health/measurement data, clear health tables so bundle is source of truth
    if bundle_has_health_data(&bundle) {
        sqlx::query("DELETE FROM health_metric_history").execute(&mut *tx).await?;
        sqlx::query("DELETE FROM health_metric_standards").execute(&mut *tx).await?;
        sqlx::query("DELETE FROM health_metric_reminders").execute(&mut *tx).await?;
    }

    // If bundle contains staff data, clear staff tables so bundle is source of truth
    if bundle_has_staff_data(&bundle) {
        sqlx::query("DELETE FROM staff_attendance").execute(&mut *tx).await?;
        sqlx::query("DELETE FROM staff").execute(&mut *tx).await?;
    }

    // Insert services preserving IDs (safe because we require empty DB)
    for svc in bundle.services {
        sqlx::query(
            "INSERT INTO service (id, name, period, price, category, color, description, max_usage_count, usage_type, status, group_size, group_pricing, group_open_ended) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)"
        )
        .bind(svc.id)
        .bind(&svc.name)
        .bind(svc.period)
        .bind(svc.price)
        .bind(&svc.category)
        .bind(&svc.color)
        .bind(&svc.description)
        .bind(&svc.max_usage_count)
        .bind(&svc.usage_type)
        .bind(&svc.status)
        .bind(svc.group_size)
        .bind(&svc.group_pricing)
        .bind(svc.group_open_ended)
        .execute(&mut *tx)
        .await?;
    }

    // Insert members preserving IDs and foreign keys
    for m in bundle.members {
        sqlx::query(
            "INSERT INTO member (
                id, full_name, phone_number, email, profile_image_url, fingerprint_template,
                subscription_start_date, subscription_end_date, subscription_used_count,
                subscription_status, status, service_id, first_registered_at, goals, blood_type,
                membership_tier, frozen, frozen_start_date, frozen_until_date, frozen_reason,
                freeze_duration_requested, age, height, telegram_username, remark, objective,
                heard_from, created_at, updated_at
            ) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)"
        )
        .bind(m.id)
        .bind(&m.full_name)
        .bind(&m.phone_number)
        .bind(&m.email)
        .bind(&m.profile_image_url)
        .bind(&m.fingerprint_template)
        .bind(&m.subscription_start_date)
        .bind(&m.subscription_end_date)
        .bind(m.subscription_used_count)
        .bind(&m.subscription_status)
        .bind(&m.status)
        .bind(&m.service_id)
        .bind(&m.first_registered_at)
        .bind(&m.goals)
        .bind(&m.blood_type)
        .bind(&m.membership_tier)
        .bind(m.frozen)
        .bind(m.frozen_start_date)
        .bind(m.frozen_until_date)
        .bind(&m.frozen_reason)
        .bind(m.freeze_duration_requested)
        .bind(m.age)
        .bind(&m.height)
        .bind(&m.telegram_username)
        .bind(&m.remark)
        .bind(&m.objective)
        .bind(&m.heard_from)
        .bind(m.created_at)
        .bind(m.updated_at)
        .execute(&mut *tx)
        .await?;
    }

    // Insert financial data with preserved IDs when present in bundle
    if let Some(ref list) = bundle.payment_methods {
        for pm in list {
            sqlx::query(
                "INSERT INTO payment_method (id, name, description, is_active, created_at, updated_at) VALUES (?, ?, ?, ?, ?, ?)"
            )
            .bind(pm.id)
            .bind(&pm.name)
            .bind(&pm.description)
            .bind(pm.is_active)
            .bind(pm.created_at)
            .bind(pm.updated_at)
            .execute(&mut *tx)
            .await?;
        }
    }
    if let Some(ref list) = bundle.income_categories {
        for ic in list {
            sqlx::query(
                "INSERT INTO income_category (id, name, description, is_active, created_at, updated_at) VALUES (?, ?, ?, ?, ?, ?)"
            )
            .bind(ic.id)
            .bind(&ic.name)
            .bind(&ic.description)
            .bind(ic.is_active)
            .bind(ic.created_at)
            .bind(ic.updated_at)
            .execute(&mut *tx)
            .await?;
        }
    }
    if let Some(ref list) = bundle.expense_categories {
        for ec in list {
            sqlx::query(
                "INSERT INTO expense_category (id, name, description, is_active, created_at, updated_at) VALUES (?, ?, ?, ?, ?, ?)"
            )
            .bind(ec.id)
            .bind(&ec.name)
            .bind(&ec.description)
            .bind(ec.is_active)
            .bind(ec.created_at)
            .bind(ec.updated_at)
            .execute(&mut *tx)
            .await?;
        }
    }
    if let Some(ref list) = bundle.transactions {
        for t in list {
            sqlx::query(
                r#"INSERT INTO "transaction" (
                    id, transaction_type, amount, transaction_date, description,
                    member_id, service_id, payment_method_id, income_category_id, payment_status,
                    subscription_period_start, subscription_period_end,
                    expense_category_id, vendor, receipt_url, notes, reference_transaction_id,
                    original_amount, discount_amount, discount_id, discount_code,
                    additional_service_id, usage_service_id,
                    created_at, updated_at
                ) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)"#
            )
            .bind(t.id)
            .bind(&t.transaction_type)
            .bind(t.amount)
            .bind(t.transaction_date)
            .bind(&t.description)
            .bind(t.member_id)
            .bind(t.service_id)
            .bind(t.payment_method_id)
            .bind(t.income_category_id)
            .bind(&t.payment_status)
            .bind(t.subscription_period_start)
            .bind(t.subscription_period_end)
            .bind(t.expense_category_id)
            .bind(&t.vendor)
            .bind(&t.receipt_url)
            .bind(&t.notes)
            .bind(t.reference_transaction_id)
            .bind(t.original_amount)
            .bind(t.discount_amount)
            .bind(t.discount_id)
            .bind(&t.discount_code)
            .bind(t.additional_service_id)
            .bind(t.usage_service_id)
            .bind(t.created_at)
            .bind(t.updated_at)
            .execute(&mut *tx)
            .await?;
        }
    }

    // Insert health metric data when present in bundle (after members so member_id FKs exist)
    if let Some(ref list) = bundle.health_metric_history {
        for h in list {
            sqlx::query(
                r#"INSERT INTO health_metric_history (
                    id, member_id, measured_at, weight, bmi, body_fat_percent, heart_rate,
                    muscle_mass, lean_body_mass, bone_mass, skeletal_muscle_mass,
                    visceral_fat, subcutaneous_fat_percent, protein_percent,
                    bmr, body_age, body_type, created_at, sync_status
                ) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)"#
            )
            .bind(h.id)
            .bind(h.member_id)
            .bind(h.measured_at)
            .bind(h.weight)
            .bind(h.bmi)
            .bind(h.body_fat_percent)
            .bind(h.heart_rate)
            .bind(h.muscle_mass)
            .bind(h.lean_body_mass)
            .bind(h.bone_mass)
            .bind(h.skeletal_muscle_mass)
            .bind(h.visceral_fat)
            .bind(h.subcutaneous_fat_percent)
            .bind(h.protein_percent)
            .bind(h.bmr)
            .bind(h.body_age)
            .bind(h.body_type.as_deref())
            .bind(h.created_at)
            .bind("pending")
            .execute(&mut *tx)
            .await?;
        }
    }
    if let Some(ref list) = bundle.health_metric_standards {
        for s in list {
            sqlx::query(
                "INSERT INTO health_metric_standards (
                    id, metric_name, age_min, age_max, gender,
                    low_max, standard_min, standard_max, high_min, excellent_min,
                    created_at, updated_at
                ) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)"
            )
            .bind(s.id)
            .bind(&s.metric_name)
            .bind(s.age_min)
            .bind(s.age_max)
            .bind(&s.gender)
            .bind(s.low_max)
            .bind(s.standard_min)
            .bind(s.standard_max)
            .bind(s.high_min)
            .bind(s.excellent_min)
            .bind(s.created_at)
            .bind(s.updated_at)
            .execute(&mut *tx)
            .await?;
        }
    }
    if let Some(ref list) = bundle.health_metric_reminders {
        for r in list {
            sqlx::query(
                "INSERT INTO health_metric_reminders (id, reminder_type, days_interval, enabled, created_at, updated_at) VALUES (?, ?, ?, ?, ?, ?)"
            )
            .bind(r.id)
            .bind(&r.reminder_type)
            .bind(r.days_interval)
            .bind(r.enabled)
            .bind(r.created_at)
            .bind(r.updated_at)
            .execute(&mut *tx)
            .await?;
        }
    }

    // Insert staff and staff attendance when present in bundle
    if let Some(ref list) = bundle.staff {
        for s in list {
            sqlx::query(
                "INSERT INTO staff (id, full_name, phone_number, role, fingerprint_template, expected_check_in_by, status, created_at, updated_at) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?)"
            )
            .bind(s.id)
            .bind(&s.full_name)
            .bind(&s.phone_number)
            .bind(&s.role)
            .bind(&s.fingerprint_template)
            .bind(&s.expected_check_in_by)
            .bind(&s.status)
            .bind(s.created_at)
            .bind(s.updated_at)
            .execute(&mut *tx)
            .await?;
        }
    }
    if let Some(ref list) = bundle.staff_attendance {
        for a in list {
            sqlx::query(
                "INSERT INTO staff_attendance (id, staff_id, scanned_at, created_at, updated_at) VALUES (?, ?, ?, ?, ?)"
            )
            .bind(a.id)
            .bind(a.staff_id)
            .bind(a.scanned_at)
            .bind(a.created_at)
            .bind(a.updated_at)
            .execute(&mut *tx)
            .await?;
        }
    }

    if let Some(ref list) = bundle.additional_services {
        for ads in list {
            sqlx::query(
                "INSERT INTO additional_service (id, name, category, description, price, is_free, status, allowed_membership_ids, color, created_at, updated_at) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)"
            )
            .bind(ads.id)
            .bind(&ads.name)
            .bind(&ads.category)
            .bind(&ads.description)
            .bind(ads.price)
            .bind(ads.is_free)
            .bind(&ads.status)
            .bind(&ads.allowed_membership_ids)
            .bind(&ads.color)
            .bind(ads.created_at)
            .bind(ads.updated_at)
            .execute(&mut *tx)
            .await?;
        }
    }

    if let Some(ref list) = bundle.member_additional_subscriptions {
        for mas in list {
            sqlx::query(
                "INSERT INTO member_additional_subscription (id, member_id, additional_service_id, start_date, end_date, price_paid, payment_method_id, status, frozen, frozen_start_date, frozen_until_date, freeze_duration_requested, frozen_reason, notes, created_at, updated_at) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)"
            )
            .bind(mas.id)
            .bind(mas.member_id)
            .bind(mas.additional_service_id)
            .bind(mas.start_date)
            .bind(mas.end_date)
            .bind(mas.price_paid)
            .bind(mas.payment_method_id)
            .bind(&mas.status)
            .bind(mas.frozen)
            .bind(mas.frozen_start_date)
            .bind(mas.frozen_until_date)
            .bind(mas.freeze_duration_requested)
            .bind(&mas.frozen_reason)
            .bind(&mas.notes)
            .bind(mas.created_at)
            .bind(mas.updated_at)
            .execute(&mut *tx)
            .await?;
        }
    }

    // Verbatim tables last: several reference members, staff or transactions written
    // above. Cleared in reverse so a child never outlives its parent.
    if let Some(ref tables) = bundle.tables {
        for name in VERBATIM_TABLES.iter().rev() {
            if tables.contains_key(*name) {
                sqlx::query(&format!("DELETE FROM {}", name))
                    .execute(&mut *tx)
                    .await?;
            }
        }
        for name in VERBATIM_TABLES {
            if let Some(rows) = tables.get(*name) {
                let _ = restore_table(&mut tx, name, rows).await?;
            }
        }
    }

    // Which group a payment belonged to. The transaction insert above predates groups,
    // and the link can only be set once the groups themselves are back.
    if let Some(ref list) = bundle.transactions {
        for t in list.iter().filter(|t| t.member_group_id.is_some()) {
            sqlx::query("UPDATE \"transaction\" SET member_group_id = ? WHERE id = ? AND EXISTS (SELECT 1 FROM member_group WHERE id = ?)")
                .bind(t.member_group_id)
                .bind(t.id)
                .bind(t.member_group_id)
                .execute(&mut *tx)
                .await?;
        }
    }

    // Restoring re-inserts every payment; those are history, not news for the website.
    sqlx::query("DELETE FROM sync_event").execute(&mut *tx).await?;
    seed_missing_price_history(&mut tx).await?;
    sqlx::query("DELETE FROM history_pause").execute(&mut *tx).await?;

    tx.commit().await?;
    Ok(())
}



/// A backup from before price history existed restores items with no history; give
/// each its current price, as migration 0083 did, so its history starts somewhere.
async fn seed_missing_price_history(tx: &mut sqlx::Transaction<'_, sqlx::Sqlite>) -> Result<(), sqlx::Error> {
    for (item_type, table) in [
        ("service", "service"),
        ("additional_service", "additional_service"),
        ("additional_service_variant", "additional_service_variant"),
        ("usage_service", "usage_service"),
    ] {
        sqlx::query(&format!(
            "INSERT INTO price_history (item_type, item_id, price, valid_from)              SELECT '{t}', id, price, NULL FROM {table}               WHERE id NOT IN (SELECT item_id FROM price_history WHERE item_type = '{t}')",
            t = item_type,
            table = table
        ))
        .execute(&mut **tx)
        .await?;
    }
    Ok(())
}

/// Reads one table into plain JSON rows, keyed by column name.
///
/// Deliberately untyped: the bundle's purpose is to carry whatever the table holds,
/// and a struct here would have to be widened by hand every time a migration adds a
/// column — which is exactly how discounts, drop-ins and schedules came to be absent
/// from exports for so long.
async fn dump_table(
    pool: &sqlx::SqlitePool,
    table: &str,
) -> Result<TableRows, ImportExportError> {
    let rows = sqlx::query(&format!("SELECT * FROM \"{}\" ORDER BY rowid ASC", table))
        .fetch_all(pool)
        .await?;

    let mut out: TableRows = Vec::with_capacity(rows.len());
    for row in rows {
        let mut obj = serde_json::Map::new();
        for (i, col) in row.columns().iter().enumerate() {
            let raw = row.try_get_raw(i)?;
            let value = if raw.is_null() {
                serde_json::Value::Null
            } else {
                // SQLite stores what it was given, so the declared type is a hint
                // rather than a guarantee. Ask for the concrete type and fall back to
                // text, which every value can represent.
                match raw.type_info().name() {
                    "INTEGER" | "BIGINT" | "INT8" => row
                        .try_get::<i64, _>(i)
                        .map(serde_json::Value::from)
                        .unwrap_or(serde_json::Value::Null),
                    "REAL" | "DOUBLE" | "FLOAT" => row
                        .try_get::<f64, _>(i)
                        .map(serde_json::Value::from)
                        .unwrap_or(serde_json::Value::Null),
                    // Tagged, so a restore writes bytes back as bytes rather than
                    // as the text of their encoding.
                    "BLOB" => row
                        .try_get::<Vec<u8>, _>(i)
                        .map(|b| {
                            serde_json::json!({
                                BLOB_TAG: base64::engine::general_purpose::STANDARD.encode(b)
                            })
                        })
                        .unwrap_or(serde_json::Value::Null),
                    _ => row
                        .try_get::<String, _>(i)
                        .map(serde_json::Value::from)
                        .unwrap_or(serde_json::Value::Null),
                }
            };
            obj.insert(col.name().to_string(), value);
        }
        out.push(obj);
    }
    Ok(out)
}

/// Key marking a BLOB value in a dumped row: `{"$blob": "<base64>"}`.
const BLOB_TAG: &str = "$blob";

/// Writes rows back, keeping only columns this database actually has, and returns
/// the names of any columns the rows carried that it does not.
///
/// An older backup may lack columns added since; those take their default. What the
/// caller does about columns this database lacks is its decision: a version 1 import
/// shrugs, a version 2 import refuses rather than lose them.
async fn restore_table(
    tx: &mut sqlx::Transaction<'_, sqlx::Sqlite>,
    table: &str,
    rows: &TableRows,
) -> Result<Vec<String>, ImportExportError> {
    if rows.is_empty() {
        return Ok(Vec::new());
    }

    let known: Vec<String> = sqlx::query(&format!("PRAGMA table_info(\"{}\")", table))
        .fetch_all(&mut **tx)
        .await?
        .iter()
        .map(|r| r.get::<String, _>("name"))
        .collect();
    let mut dropped: Vec<String> = rows
        .iter()
        .flat_map(|r| r.keys())
        .filter(|k| !known.contains(k))
        .cloned()
        .collect();
    dropped.sort();
    dropped.dedup();

    for row in rows {
        let cols: Vec<&String> = known.iter().filter(|c| row.contains_key(*c)).collect();
        if cols.is_empty() {
            continue;
        }

        let placeholders = vec!["?"; cols.len()].join(", ");
        let names = cols
            .iter()
            .map(|c| format!("\"{}\"", c))
            .collect::<Vec<_>>()
            .join(", ");
        let sql = format!(
            "INSERT INTO \"{}\" ({}) VALUES ({})",
            table, names, placeholders
        );

        let mut q = sqlx::query(&sql);
        for col in &cols {
            q = match row.get(*col) {
                Some(serde_json::Value::Null) | None => q.bind(Option::<String>::None),
                Some(serde_json::Value::Bool(b)) => q.bind(if *b { 1i64 } else { 0i64 }),
                Some(serde_json::Value::Number(n)) => {
                    if let Some(i) = n.as_i64() {
                        q.bind(i)
                    } else {
                        q.bind(n.as_f64().unwrap_or_default())
                    }
                }
                Some(serde_json::Value::String(s)) => q.bind(s.clone()),
                Some(serde_json::Value::Object(o)) if o.len() == 1 && o.contains_key(BLOB_TAG) => {
                    let encoded = o.get(BLOB_TAG).and_then(|v| v.as_str()).unwrap_or_default();
                    let bytes = base64::engine::general_purpose::STANDARD
                        .decode(encoded)
                        .map_err(|e| {
                            ImportExportError::InvalidFormat(format!("{}.{}: bad binary data: {}", table, col, e))
                        })?;
                    q.bind(bytes)
                }
                // Nested shapes have no column to land in; store their text form
                // rather than dropping the row.
                Some(other) => q.bind(other.to_string()),
            };
        }
        q.execute(&mut **tx).await?;
    }

    Ok(dropped)
}
