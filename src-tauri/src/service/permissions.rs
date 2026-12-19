//! What each account may do on this till.
//!
//! A role gives a starting set of permissions (`role_defaults`); an admin can then
//! grant an extra permission to one person or deny them one their role has. The
//! exceptions live in `user_permission`, local to this computer: the website keeps its
//! own, separate set, and nothing here is synced.
//!
//! Admins always hold every permission and can't be restricted, so no admin can be
//! locked out by a stray row. Keys marked `admin_only` can never be granted to anyone
//! else; they are listed so the permission screen can show them.

use std::collections::HashSet;

use serde::Serialize;
use sqlx::SqlitePool;

#[derive(Debug, Clone, Copy, Serialize)]
pub struct PermissionDef {
    pub key: &'static str,
    pub area: &'static str,
    /// view | create | edit | delete | approve | manage
    pub action: &'static str,
    pub label: &'static str,
    pub supervisor: bool,
    pub staff: bool,
    pub admin_only: bool,
}

const fn p(
    key: &'static str,
    area: &'static str,
    action: &'static str,
    label: &'static str,
    supervisor: bool,
    staff: bool,
) -> PermissionDef {
    PermissionDef { key, area, action, label, supervisor, staff, admin_only: false }
}

const fn admin(key: &'static str, area: &'static str, action: &'static str, label: &'static str) -> PermissionDef {
    PermissionDef { key, area, action, label, supervisor: false, staff: false, admin_only: true }
}

pub const CATALOG: &[PermissionDef] = &[
    // Analytics
    p("analytics.view", "Analytics", "view", "Business analytics: revenue, member totals, performance", false, false),
    // Members
    p("members.view", "Members", "view", "See members and their details", true, true),
    p("members.create", "Members", "create", "Register new members", true, true),
    p("members.detail.view", "Members", "view", "Open a member's detail view", true, false),
    p("members.edit", "Members", "edit", "Edit member details", true, false),
    p("members.renew", "Members", "create", "Renew memberships early and renew add-ons", true, true),
    p("members.freeze", "Members", "edit", "Freeze and unfreeze memberships", true, true),
    p("members.status", "Members", "approve", "Activate, deactivate and reactivate members", true, true),
    p("members.stats.view", "Members", "view", "Member totals (total, active, inactive, frozen)", false, false),
    p("members.payments.view", "Members", "view", "A member's payment history", true, false),
    p("members.override", "Members", "approve", "Change visit counts and add-on prices; cancel renewals paid ahead", true, true),
    p("members.plan.change", "Members", "approve", "Change a member's plan", true, false),
    p("members.start_date.change", "Members", "approve", "Change start dates by hand (memberships and add-ons, date corrections)", true, false),
    p("members.delete", "Members", "delete", "Delete members", false, false),
    // Services
    p("services.view", "Services", "view", "See plans, add-ons, drop-in types and discounts", true, true),
    p("services.create", "Services", "create", "Create plans, add-ons, drop-in types and discounts", false, false),
    p("services.edit", "Services", "edit", "Edit plans, add-ons, drop-in types and discounts", false, false),
    p("services.delete", "Services", "delete", "Delete plans, add-ons, drop-in types and discounts", false, false),
    p("dropins.record", "Services", "create", "Record drop-in visits", true, true),
    p("services.sponsored.assign", "Services", "approve", "Put people on sponsored plans, add-ons and drop-ins", false, false),
    // Groups
    p("groups.create", "Groups", "create", "Create groups", true, false),
    p("groups.activate", "Groups", "approve", "Activate groups registered pending", true, false),
    p("groups.renew", "Groups", "create", "Renew groups", true, true),
    p("groups.edit", "Groups", "edit", "Rename groups and edit their notes", true, false),
    p("groups.remove_member", "Groups", "edit", "Take people out of a group", true, false),
    p("groups.add_member", "Groups", "edit", "Add people to a group with room, without charging (to correct a mistake)", true, false),
    p("groups.assign", "Groups", "approve", "Group people who already paid (when switched on in Settings)", true, false),
    // Prospects
    p("prospects.delete", "Prospects", "delete", "Delete prospects", true, false),
    // Finance
    p("finance.view.own_today", "Finance", "view", "Own entries for today (no totals)", true, true),
    p("finance.view.today", "Finance", "view", "All of today's entries, with totals", true, false),
    p("finance.view.range", "Finance", "view", "Any date range, with totals", false, false),
    p("finance.income.create", "Finance", "create", "Record income by hand", true, true),
    p("finance.expense.create", "Finance", "create", "Record expenses", true, false),
    p("finance.reverse", "Finance", "approve", "Reverse (return) a transaction", false, false),
    p("finance.edit", "Finance", "edit", "Edit transactions", false, false),
    p(
        "finance.edit.details",
        "Finance",
        "edit",
        "Correct a record's payment method, category or description (never the amount or date)",
        false,
        false,
    ),
    p("finance.delete", "Finance", "delete", "Delete transactions", false, false),
    p("finance.settings", "Finance", "manage", "Payment methods, categories and finance cuts", false, false),
    p("online_payments.manage", "Finance", "approve", "Reject and refund online payments", true, false),
    admin("finance.reset", "Finance", "manage", "Export and reset the ledger"),
    p("reports.view", "Finance", "view", "Financial reports", false, false),
    // Inventory
    p("inventory.manage", "Inventory", "manage", "Verify stock counts", true, false),
    p("inventory.sales.view", "Inventory", "view", "Inventory sales and money", false, false),
    p("inventory.staff.view", "Inventory", "view", "Stock held by each member of staff", true, false),
    p("inventory.assets.view", "Inventory", "view", "Gym assets (equipment and other non-sale items)", true, false),
    p("inventory.history.view", "Inventory", "view", "Full stock history", true, false),
    // Staff and accounts
    p("staff.view", "Staff", "view", "See staff and staff attendance", true, false),
    p("staff.manage", "Staff", "manage", "Add and edit staff and staff roles", true, false),
    p("staff.delete", "Staff", "delete", "Delete staff", false, false),
    p("users.manage", "Accounts", "manage", "Manage sign-in accounts (never admins)", true, false),
    admin("users.permissions.manage", "Accounts", "manage", "Change anyone's permissions"),
    // Devices
    p("devices.queue.manage", "Devices", "manage", "Clear or pause the device queue", true, false),
    p("devices.configure", "Devices", "manage", "Device settings and relinking", false, false),
    // SMS
    p("sms.send", "SMS", "create", "Send an SMS to one member", true, true),
    p("sms.bulk", "SMS", "create", "Bulk, personalised and outreach SMS", true, false),
    p("sms.history.view", "SMS", "view", "SMS history", true, false),
    // Settings
    p("settings.general", "Settings", "manage", "General tab: calendar, attendance sessions, add-ons, default fees, member form fields", false, false),
    p("settings.manage", "Settings", "manage", "Gym name, SMS settings, health metrics, freeze rules", false, false),
    admin("settings.sync", "Settings", "manage", "Sync and website connection"),
    admin("audit.view", "Settings", "view", "Audit log"),
];

/// Keys that were split into finer ones. A person's grant or deny on the old key
/// still applies to each new key they have no row of their own for, so the split
/// neither widens nor narrows what an admin had already set. `members.override` is
/// still a key of its own; `groups.manage` is no longer offered.
pub const SPLITS: &[(&str, &[&str])] = &[
    ("members.override", &["members.plan.change", "members.start_date.change"]),
    (
        "groups.manage",
        &["groups.create", "groups.activate", "groups.renew", "groups.edit", "groups.remove_member", "groups.assign"],
    ),
    ("settings.manage", &["settings.general"]),
];

/// The old key a split key takes its default exception from, if any.
pub fn split_from(key: &str) -> Option<&'static str> {
    SPLITS.iter().find(|(_, news)| news.contains(&key)).map(|(old, _)| *old)
}

/// Exceptions carried over from an old key to the split keys with no row of their own.
pub fn inherited(overrides: &[(String, String)]) -> Vec<(String, String)> {
    let mut out = Vec::new();
    for (old, news) in SPLITS {
        if let Some((_, effect)) = overrides.iter().find(|(k, _)| k == old) {
            for new in *news {
                if !overrides.iter().any(|(k, _)| k == new) {
                    out.push((new.to_string(), effect.clone()));
                }
            }
        }
    }
    out
}

pub fn find(key: &str) -> Option<&'static PermissionDef> {
    CATALOG.iter().find(|d| d.key == key)
}

/// Every key, for admins.
pub fn all() -> HashSet<String> {
    CATALOG.iter().map(|d| d.key.to_string()).collect()
}

pub fn role_defaults(role: &str) -> HashSet<String> {
    match role {
        "admin" | "root" => all(),
        "supervisor" => CATALOG.iter().filter(|d| d.supervisor).map(|d| d.key.to_string()).collect(),
        // Anything else, including an unknown role, gets the receptionist's set.
        _ => CATALOG.iter().filter(|d| d.staff).map(|d| d.key.to_string()).collect(),
    }
}

/// Role defaults plus grants, minus denies, including those carried over from a split
/// key (see `SPLITS`). Unknown and admin-only keys are ignored.
pub fn effective(role: &str, overrides: &[(String, String)]) -> HashSet<String> {
    if matches!(role, "admin" | "root") {
        return all();
    }
    let mut set = role_defaults(role);
    let carried = inherited(overrides);
    for (key, effect) in overrides.iter().chain(carried.iter()) {
        match find(key) {
            Some(def) if !def.admin_only => match effect.as_str() {
                "grant" => {
                    set.insert(key.clone());
                }
                "deny" => {
                    set.remove(key);
                }
                _ => {}
            },
            _ => {}
        }
    }
    set
}

pub async fn overrides_for(pool: &SqlitePool, user_id: i64) -> Result<Vec<(String, String)>, sqlx::Error> {
    sqlx::query_as::<_, (String, String)>(
        "SELECT permission, effect FROM user_permission WHERE user_id = ?",
    )
    .bind(user_id)
    .fetch_all(pool)
    .await
}

/// What `user_id` may do now. A failed read falls back to the role defaults rather
/// than to nothing, so a hiccup never locks the till.
pub async fn load(pool: &SqlitePool, user_id: i64, role: &str) -> HashSet<String> {
    match overrides_for(pool, user_id).await {
        Ok(rows) => effective(role, &rows),
        Err(e) => {
            log::warn!("permissions: could not read overrides for user {}: {}", user_id, e);
            role_defaults(role)
        }
    }
}

/// Replaces one person's exceptions. `None` clears a key back to the role default.
pub async fn set_overrides(
    pool: &SqlitePool,
    user_id: i64,
    changes: &[(String, Option<String>)],
    by: Option<i64>,
) -> Result<(), sqlx::Error> {
    let mut tx = pool.begin().await?;
    for (key, effect) in changes {
        match effect {
            Some(effect) => {
                sqlx::query(
                    "INSERT INTO user_permission (user_id, permission, effect, created_by) VALUES (?, ?, ?, ?) \
                     ON CONFLICT(user_id, permission) DO UPDATE SET effect = excluded.effect, \
                       created_by = excluded.created_by, created_at = CURRENT_TIMESTAMP",
                )
                .bind(user_id)
                .bind(key)
                .bind(effect)
                .bind(by)
                .execute(&mut *tx)
                .await?;
            }
            None => {
                sqlx::query("DELETE FROM user_permission WHERE user_id = ? AND permission = ?")
                    .bind(user_id)
                    .bind(key)
                    .execute(&mut *tx)
                    .await?;
            }
        }
    }
    tx.commit().await
}

/// Tells the transaction trigger who is at the till (`None` at sign-out).
pub async fn set_current_actor(pool: &SqlitePool, user_id: Option<i64>) {
    let result = sqlx::query(
        "INSERT INTO current_actor (id, user_id) VALUES (1, ?) \
         ON CONFLICT(id) DO UPDATE SET user_id = excluded.user_id",
    )
    .bind(user_id)
    .execute(pool)
    .await;
    if let Err(e) = result {
        log::warn!("permissions: could not record the signed-in user: {}", e);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn o(k: &str, e: &str) -> (String, String) {
        (k.to_string(), e.to_string())
    }

    #[test]
    fn keys_are_unique() {
        let mut seen = HashSet::new();
        for d in CATALOG {
            assert!(seen.insert(d.key), "duplicate key {}", d.key);
        }
    }

    #[test]
    fn admin_holds_everything_and_ignores_denies() {
        let set = effective("admin", &[o("finance.view.range", "deny")]);
        assert!(set.contains("finance.view.range"));
        assert!(set.contains("audit.view"));
    }

    #[test]
    fn defaults_follow_the_matrix() {
        let staff = role_defaults("staff");
        assert!(staff.contains("finance.view.own_today"));
        assert!(!staff.contains("members.edit"));
        assert!(!staff.contains("members.detail.view"));
        // The members Actions menu is open to the desk; details and editing are not.
        for key in ["members.renew", "members.freeze", "members.status", "members.override"] {
            assert!(staff.contains(key), "{} is in the desk's Actions menu", key);
            assert!(role_defaults("supervisor").contains(key));
        }
        assert!(!staff.contains("finance.view.today"));
        assert!(!staff.contains("services.create"));
        assert!(!staff.contains("services.sponsored.assign"));
        assert!(!role_defaults("supervisor").contains("services.sponsored.assign"));
        let sup = role_defaults("supervisor");
        assert!(sup.contains("members.override"));
        assert!(sup.contains("members.edit") && sup.contains("members.detail.view"));
        assert!(!sup.contains("analytics.view"));
        assert!(!sup.contains("services.delete"));
        assert!(role_defaults("someone_new").contains("members.view"));
        for key in ["inventory.staff.view", "inventory.assets.view", "inventory.history.view"] {
            assert!(!staff.contains(key), "{} is not the desk's business by default", key);
            assert!(sup.contains(key));
        }
    }

    #[test]
    fn plan_start_date_and_group_defaults() {
        let staff = role_defaults("staff");
        let sup = role_defaults("supervisor");
        for key in ["members.plan.change", "members.start_date.change"] {
            assert!(!staff.contains(key), "{} is off for the desk by default", key);
            assert!(sup.contains(key));
        }
        assert!(staff.contains("groups.renew"), "the desk can renew groups by default");
        for key in ["groups.create", "groups.activate", "groups.edit", "groups.remove_member", "groups.assign"] {
            assert!(!staff.contains(key), "{} is off for the desk by default", key);
            assert!(sup.contains(key));
        }
        // Every split key exists in the catalog.
        for (_, news) in SPLITS {
            for k in *news {
                assert!(find(k).is_some(), "{} is in the catalog", k);
            }
        }
    }

    #[test]
    fn exceptions_on_a_split_key_carry_over() {
        // A supervisor denied the old override loses the keys split out of it...
        let set = effective("supervisor", &[o("members.override", "deny")]);
        assert!(!set.contains("members.plan.change"));
        assert!(!set.contains("members.start_date.change"));
        // ...unless they have a row of their own.
        let set = effective(
            "supervisor",
            &[o("members.override", "deny"), o("members.plan.change", "grant")],
        );
        assert!(set.contains("members.plan.change"));
        assert!(!set.contains("members.start_date.change"));
        // A desk account granted the old group key keeps every group action.
        let set = effective("staff", &[o("groups.manage", "grant")]);
        for k in ["groups.create", "groups.activate", "groups.renew", "groups.edit", "groups.remove_member", "groups.assign"] {
            assert!(set.contains(k), "{} carried over", k);
        }
        // And a supervisor denied it loses them, renewing included.
        let set = effective("supervisor", &[o("groups.manage", "deny")]);
        assert!(!set.contains("groups.renew") && !set.contains("groups.create"));
        // Someone already allowed into settings keeps the General tab.
        let set = effective("staff", &[o("settings.manage", "grant")]);
        assert!(set.contains("settings.general"));
    }

    #[test]
    fn general_settings_are_off_for_supervisors_and_staff() {
        assert!(!role_defaults("staff").contains("settings.general"));
        assert!(!role_defaults("supervisor").contains("settings.general"));
        assert!(role_defaults("admin").contains("settings.general"));
    }

    #[test]
    fn finance_corrections_are_off_until_an_admin_grants_them() {
        for key in ["finance.reverse", "finance.edit.details"] {
            assert!(!role_defaults("staff").contains(key), "{}", key);
            assert!(!role_defaults("supervisor").contains(key), "{}", key);
            assert!(role_defaults("admin").contains(key), "{}", key);
            assert!(effective("supervisor", &[(key.to_string(), "grant".to_string())]).contains(key), "{}", key);
        }
    }

    #[test]
    fn grants_and_denies_apply() {
        let set = effective("staff", &[o("services.edit", "grant"), o("members.view", "deny")]);
        assert!(set.contains("services.edit"));
        assert!(!set.contains("members.view"));
    }

    fn block_on<F: std::future::Future>(fut: F) -> F::Output {
        tokio::runtime::Runtime::new().expect("tokio runtime").block_on(fut)
    }

    async fn add_user(pool: &SqlitePool, name: &str, role: &str) -> i64 {
        sqlx::query("INSERT INTO app_user (username, pin, role) VALUES (?, 'x', ?)")
            .bind(name)
            .bind(role)
            .execute(pool)
            .await
            .unwrap()
            .last_insert_rowid()
    }

    async fn add_income(pool: &SqlitePool) -> i64 {
        sqlx::query(
            "INSERT INTO \"transaction\" (transaction_type, amount, transaction_date, description) \
             VALUES ('income', 100, CURRENT_TIMESTAMP, 'test')",
        )
        .execute(pool)
        .await
        .unwrap()
        .last_insert_rowid()
    }

    async fn recorder_of(pool: &SqlitePool, tx: i64) -> Option<i64> {
        sqlx::query_scalar("SELECT user_id FROM transaction_recorder WHERE transaction_id = ?")
            .bind(tx)
            .fetch_optional(pool)
            .await
            .unwrap()
    }

    #[test]
    fn overrides_round_trip_through_the_table() {
        block_on(async {
            let pool = crate::db::test_pool().await;
            let sup = add_user(&pool, "sup1", "supervisor").await;
            set_overrides(
                &pool,
                sup,
                &[("analytics.view".into(), Some("grant".into())), ("staff.manage".into(), Some("deny".into()))],
                None,
            )
            .await
            .unwrap();
            let set = load(&pool, sup, "supervisor").await;
            assert!(set.contains("analytics.view"));
            assert!(!set.contains("staff.manage"));

            // Back to the role default.
            set_overrides(&pool, sup, &[("analytics.view".into(), None)], None).await.unwrap();
            assert!(!load(&pool, sup, "supervisor").await.contains("analytics.view"));

            // Deleting the account takes its exceptions with it.
            sqlx::query("DELETE FROM app_user WHERE id = ?").bind(sup).execute(&pool).await.unwrap();
            assert!(overrides_for(&pool, sup).await.unwrap().is_empty());
        });
    }

    #[test]
    fn transactions_remember_who_recorded_them() {
        block_on(async {
            let pool = crate::db::test_pool().await;
            let st = add_user(&pool, "desk1", "staff").await;

            // Nobody signed in: no owner.
            let before = add_income(&pool).await;
            assert_eq!(recorder_of(&pool, before).await, None);

            set_current_actor(&pool, Some(st)).await;
            let mine = add_income(&pool).await;
            assert_eq!(recorder_of(&pool, mine).await, Some(st));

            set_current_actor(&pool, None).await;
            let after = add_income(&pool).await;
            assert_eq!(recorder_of(&pool, after).await, None);

            // Only the recorder's own rows come back from the list filter.
            let own = crate::repository::financial::list_transactions(
                &pool, None, None, None, None, None, None, None, None, None, None, None, None, Some(st),
            )
            .await
            .unwrap();
            assert_eq!(own.iter().map(|t| t.id).collect::<Vec<_>>(), vec![mine]);
        });
    }

    #[test]
    fn admin_only_and_unknown_keys_cannot_be_granted() {
        let set = effective("supervisor", &[o("audit.view", "grant"), o("made.up", "grant")]);
        assert!(!set.contains("audit.view"));
        assert!(!set.contains("made.up"));
    }
}
