//! Triggers that keep cloud-sync bookkeeping up to date without each write having to
//! remember it.
//!
//! - A change to a column the website shows sets the row back to `pending` and bumps
//!   `sync_rev`, so the next sync sends it, and a copy already on its way is not taken
//!   as the latest.
//! - Deleting a row that had reached the website queues it in `sync_deletion`.
//!
//! They are rebuilt at every startup from the tables' current columns: a migration
//! that rebuilds a table drops its triggers, and a column added later is covered
//! without anyone remembering to list it.

use sqlx::{Row, SqlitePool};

/// Tables with their own payload field, and the columns that payload sends. Only a
/// change to one of these makes the row worth sending again.
pub const CORE_TABLES: &[(&str, &[&str])] = &[
    (
        "service",
        &[
            "name", "period", "price", "category", "description", "max_usage_count", "usage_type",
            "status", "color", "freeze_max_days", "freeze_min_days", "freeze_max_count",
            "freeze_rule_mode", "group_size", "group_pricing", "is_sponsored",
        ],
    ),
    (
        "member",
        &[
            "full_name", "phone_number", "email", "first_registered_at", "profile_image_url",
            "subscription_start_date", "subscription_end_date", "subscription_used_count",
            "subscription_status", "frozen", "frozen_start_date", "frozen_until_date",
            "frozen_reason", "freeze_duration_requested", "status", "service_id",
            "external_member_id", "date_of_birth", "gender", "organization_name", "card_no",
            "membership_tier", "goals", "blood_type", "age", "height", "telegram_username",
            "remark", "objective", "trainer_staff_id",
        ],
    ),
    ("attendance", &["member_id", "date"]),
    (
        "transaction",
        &[
            "transaction_type", "amount", "transaction_date", "description", "member_id",
            "service_id", "payment_method_id", "income_category_id", "payment_status",
            "subscription_period_start", "subscription_period_end", "expense_category_id",
            "vendor", "receipt_url", "notes", "reference_transaction_id", "original_amount",
            "discount_amount", "discount_id", "discount_code", "additional_service_id",
            "usage_service_id", "member_group_id",
        ],
    ),
    (
        "health_metric_history",
        &[
            "member_id", "measured_at", "weight", "bmi", "body_fat_percent", "heart_rate",
            "muscle_mass", "lean_body_mass", "bone_mass", "skeletal_muscle_mass", "visceral_fat",
            "subcutaneous_fat_percent", "protein_percent", "bmr", "body_age", "body_type",
        ],
    ),
    ("staff", &["full_name", "phone_number", "role", "status", "access_valid_to"]),
    ("staff_attendance", &["staff_id", "scanned_at"]),
];

/// Tables sent whole as generic records. Every column goes, so every column counts.
pub const RECORD_TABLES: &[&str] = &[
    "additional_service",
    "additional_service_variant",
    "member_additional_subscription",
    "usage_service",
    "service_usage",
    "discount",
    "finance_cut",
    "member_group",
    "member_group_member",
    "freeze_history",
    "member_plan_history",
    "member_relation",
    "schedule",
    "schedule_item",
    "audit_log",
    "income_category",
    "expense_category",
    "staff_role",
    "subscription_correction",
    "member_plan_change",
    "member_queued_plan",
    "plan_change_policy",
    "health_metric_reminders",
    "health_metric_standards",
    "sms_message",
    "discount_target",
    "finance_cut_target",
    "member_addon_period",
    "door_event_log",
    "app_user",
    "system_settings",
    "device_terminal",
    "notification",
    // Who was assigned when each payment was made: the website pays revenue shares by it.
    "payment_staff",
    // Notes on transactions (0086); permanent, so each goes once.
    "transaction_note",
    // Inventory (protocol 4; see INVENTORY_TABLES).
    "inventory_item",
    "stock_balance",
    "stock_assignment",
    "stock_count",
    "stock_movement",
];

/// Record tables only an API on protocol 4 or later stores as inventory. They wait,
/// pending, for such an API rather than being filed as generic records by an older one.
pub const INVENTORY_TABLES: &[&str] =
    &["inventory_item", "stock_balance", "stock_assignment", "stock_count", "stock_movement"];

/// Columns of a record table that stay on this computer: secrets the website has no
/// use for, and values the door terminal rewrites every few seconds.
const UNSENT_COLUMNS: &[(&str, &[&str])] = &[
    ("app_user", &["pin"]),
    (
        "system_settings",
        &[
            "license_token",
            "installation_code",
            "sync_api_key",
            "sms_afro_token",
            "clock_last_trusted_at",
            "sms_absence_last_run",
            "sms_inactive_last_run",
            "sms_renewal_last_run",
            "finance_start_date",
        ],
    ),
    (
        "device_terminal",
        &["comm_key", "last_roster_query_at", "roster_answer_started_at", "last_record_id"],
    ),
];

/// Record tables keyed by something other than `id`.
const RECORD_KEYS: &[(&str, &str)] = &[("member_queued_plan", "member_id"), ("payment_staff", "transaction_id")];

/// Record tables only some of whose rows are sent. A granted door scan is already an
/// attendance row, and there is one per visit.
const RECORD_FILTERS: &[(&str, &str)] = &[("door_event_log", "action <> 'granted'")];

/// Bookkeeping columns: never sent, and changing them is not a change worth sending.
pub const BOOKKEEPING_COLUMNS: &[&str] =
    &["sync_status", "last_synced_at", "sync_rev", "created_at", "updated_at"];

/// The sync's own columns. Record tables send their timestamps (an audit entry without
/// its time says little); these never go.
pub const SYNC_COLUMNS: &[&str] = &["sync_status", "last_synced_at", "sync_rev"];

/// The column a record table is keyed by.
pub fn record_key(table: &str) -> &'static str {
    RECORD_KEYS.iter().find(|(t, _)| *t == table).map_or("id", |(_, k)| *k)
}

/// Whether a record table's column is sent to the website.
pub fn is_sent(table: &str, column: &str) -> bool {
    !SYNC_COLUMNS.contains(&column)
        && !UNSENT_COLUMNS
            .iter()
            .any(|(t, cols)| *t == table && cols.contains(&column))
}

/// SQL condition picking the rows of a record table that are sent, if not all of them.
pub fn record_filter(table: &str) -> Option<&'static str> {
    RECORD_FILTERS.iter().find(|(t, _)| *t == table).map(|(_, f)| *f)
}

/// The columns a table has right now.
pub async fn table_columns(pool: &SqlitePool, table: &str) -> Result<Vec<(String, String)>, sqlx::Error> {
    Ok(sqlx::query(&format!("PRAGMA table_info(\"{}\")", table))
        .fetch_all(pool)
        .await?
        .iter()
        .map(|r| (r.get::<String, _>("name"), r.get::<String, _>("type")))
        .collect())
}

fn quote(name: &str) -> String {
    format!("\"{}\"", name.replace('"', "\"\""))
}

fn update_trigger(table: &str, key: &str, watched: &[String]) -> String {
    let cols = watched.iter().map(|c| quote(c)).collect::<Vec<_>>().join(", ");
    let changed = watched
        .iter()
        .map(|c| format!("OLD.{0} IS NOT NEW.{0}", quote(c)))
        .collect::<Vec<_>>()
        .join(" OR ");
    // `UPDATE OF` the watched columns only: the trigger's own update and the sync's
    // marking touch none of them, so neither sets it off again.
    format!(
        "CREATE TRIGGER {name} AFTER UPDATE OF {cols} ON {t} WHEN {changed} \
         BEGIN UPDATE {t} SET sync_status = 'pending', sync_rev = sync_rev + 1 WHERE {k} = NEW.{k}; END",
        name = quote(&format!("sync_upd_{}", table)),
        t = quote(table),
        k = quote(key),
    )
}

fn delete_trigger(table: &str, key: &str) -> String {
    // A row the website never had needs nothing done there.
    format!(
        "CREATE TRIGGER {name} AFTER DELETE ON {t} WHEN OLD.last_synced_at IS NOT NULL \
         BEGIN INSERT INTO sync_deletion (entity, local_id) VALUES ('{table}', OLD.{k}); END",
        name = quote(&format!("sync_del_{}", table)),
        t = quote(table),
        k = quote(key),
    )
}

/// Drops and recreates every sync trigger. Safe to run at any time.
pub async fn ensure_sync_triggers(pool: &SqlitePool) -> Result<(), sqlx::Error> {
    let mut plans: Vec<(String, Option<String>, String)> = Vec::new();

    for (table, sent) in CORE_TABLES {
        let have: Vec<String> = table_columns(pool, table).await?.into_iter().map(|(n, _)| n).collect();
        if !have.iter().any(|c| c == "sync_rev") {
            log::warn!("[SYNC] {} has no sync_rev column; its triggers are skipped", table);
            continue;
        }
        let watched: Vec<String> =
            sent.iter().filter(|c| have.iter().any(|h| h == *c)).map(|c| c.to_string()).collect();
        let upd = (!watched.is_empty()).then(|| update_trigger(table, "id", &watched));
        plans.push((table.to_string(), upd, delete_trigger(table, "id")));
    }

    for table in RECORD_TABLES {
        let have = table_columns(pool, table).await?;
        if !have.iter().any(|(c, _)| c == "sync_rev") {
            log::warn!("[SYNC] {} has no sync_rev column; its triggers are skipped", table);
            continue;
        }
        let key = record_key(table);
        let watched: Vec<String> = have
            .into_iter()
            .map(|(c, _)| c)
            .filter(|c| {
                c != key && !BOOKKEEPING_COLUMNS.contains(&c.as_str()) && is_sent(table, c)
            })
            .collect();
        let upd = (!watched.is_empty()).then(|| update_trigger(table, key, &watched));
        plans.push((table.to_string(), upd, delete_trigger(table, key)));
    }

    let mut tx = pool.begin().await?;
    for (table, upd, del) in &plans {
        sqlx::query(&format!("DROP TRIGGER IF EXISTS {}", quote(&format!("sync_upd_{}", table))))
            .execute(&mut *tx)
            .await?;
        sqlx::query(&format!("DROP TRIGGER IF EXISTS {}", quote(&format!("sync_del_{}", table))))
            .execute(&mut *tx)
            .await?;
        if let Some(sql) = upd {
            sqlx::query(sql).execute(&mut *tx).await?;
        }
        sqlx::query(del).execute(&mut *tx).await?;
    }

    // Leads come from the website, so a deleted one is queued by its cloud id: the
    // website then stops offering it back as pending.
    sqlx::query("DROP TRIGGER IF EXISTS sync_del_potential_customer").execute(&mut *tx).await?;
    sqlx::query(
        "CREATE TRIGGER sync_del_potential_customer AFTER DELETE ON potential_customer \
         BEGIN INSERT INTO sync_deletion (entity, local_id) VALUES ('potential_customer', OLD.cloud_id); END",
    )
    .execute(&mut *tx)
    .await?;

    for name in EVENT_TRIGGERS {
        sqlx::query(&format!("DROP TRIGGER IF EXISTS {}", name)).execute(&mut *tx).await?;
    }
    for sql in event_trigger_sql() {
        sqlx::query(&sql).execute(&mut *tx).await?;
    }

    tx.commit().await?;
    log::info!("[SYNC] Sync triggers in place on {} tables", plans.len() + 1);
    Ok(())
}

/// Triggers that queue website notifications in `sync_event`.
const EVENT_TRIGGERS: &[&str] = &["sync_evt_payment_insert", "sync_evt_payment_paid", "sync_evt_member_plan"];

/// Drops the notification triggers. Called before migrations run, so a migration that
/// rewrites payments or plans in bulk does not notify the website of each row; they
/// come back with the other triggers right after.
pub async fn drop_event_triggers(pool: &SqlitePool) -> Result<(), sqlx::Error> {
    for name in EVENT_TRIGGERS {
        sqlx::query(&format!("DROP TRIGGER IF EXISTS {}", name)).execute(pool).await?;
    }
    Ok(())
}

/// What a payment notification says, captured when the payment is made: names are
/// looked up now, so a later rename does not change what was paid for.
const PAYMENT_EVENT_DATA: &str = "json_object(
    'amount', NEW.amount,
    'original_amount', NEW.original_amount,
    'discount_amount', NEW.discount_amount,
    'discount_code', NEW.discount_code,
    'description', NEW.description,
    'transaction_date', NEW.transaction_date,
    'period_start', NEW.subscription_period_start,
    'period_end', NEW.subscription_period_end,
    'member_name', (SELECT full_name FROM member WHERE id = NEW.member_id),
    'payment_method', (SELECT name FROM payment_method WHERE id = NEW.payment_method_id),
    'service_name', (SELECT name FROM service WHERE id = NEW.service_id),
    'addon_name', (SELECT name FROM additional_service WHERE id = NEW.additional_service_id),
    'drop_in_name', (SELECT name FROM usage_service WHERE id = NEW.usage_service_id))";

fn event_trigger_sql() -> Vec<String> {
    let insert_payment = format!(
        "INSERT INTO sync_event (uid, type, member_id, transaction_id, data)          VALUES (lower(hex(randomblob(16))), 'payment', NEW.member_id, NEW.id, {})",
        PAYMENT_EVENT_DATA
    );
    // A start date compared by day: a time-of-day rewrite is not a change anyone made.
    let same_day = |col: &str| format!("COALESCE(date(OLD.{0}), OLD.{0}) IS COALESCE(date(NEW.{0}), NEW.{0})", col);
    vec![
        // Income taken as paid. Refunds, expenses and unpaid invoices are not payments,
        // and neither is an inventory sale: a stock report is staff settling up, and the
        // reports carry it.
        format!(
            "CREATE TRIGGER sync_evt_payment_insert AFTER INSERT ON \"transaction\"              WHEN NEW.transaction_type = 'income' AND COALESCE(NEW.payment_status, 'paid') = 'paid'                   AND NEW.stock_count_id IS NULL              BEGIN {}; END",
            insert_payment
        ),
        // An invoice left pending and paid later is a payment at that moment.
        format!(
            "CREATE TRIGGER sync_evt_payment_paid AFTER UPDATE OF payment_status ON \"transaction\"              WHEN NEW.transaction_type = 'income' AND NEW.payment_status = 'paid'                   AND COALESCE(OLD.payment_status, 'paid') <> 'paid'              BEGIN {}; END",
            insert_payment
        ),
        // One event per change: a new package (which usually moves the dates too) or,
        // with the same package, a new start date (a renewal, a correction).
        format!(
            "CREATE TRIGGER sync_evt_member_plan AFTER UPDATE OF service_id, subscription_start_date ON member              WHEN OLD.service_id IS NOT NEW.service_id OR NOT ({same_start})              BEGIN INSERT INTO sync_event (uid, type, member_id, data) VALUES (                lower(hex(randomblob(16))),                CASE WHEN OLD.service_id IS NOT NEW.service_id THEN 'package_changed' ELSE 'start_date_changed' END,                NEW.id,                json_object(                  'member_name', NEW.full_name,                  'status', NEW.status,                  'old_service_id', OLD.service_id,                  'new_service_id', NEW.service_id,                  'old_service_name', (SELECT name FROM service WHERE id = OLD.service_id),                  'new_service_name', (SELECT name FROM service WHERE id = NEW.service_id),                  'old_start_date', OLD.subscription_start_date,                  'new_start_date', NEW.subscription_start_date,                  'old_end_date', OLD.subscription_end_date,                  'new_end_date', NEW.subscription_end_date)); END",
            same_start = same_day("subscription_start_date"),
        ),
    ]
}
