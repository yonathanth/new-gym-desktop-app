use std::path::PathBuf;

use sqlx::{
    migrate::Migrator,
    sqlite::{SqliteConnectOptions, SqlitePoolOptions},
    SqlitePool,
};
use std::str::FromStr;
use tauri::{AppHandle, Manager};

pub mod sync_triggers;

static MIGRATOR: Migrator = sqlx::migrate!("./migrations");

/// Applied migrations whose file was later edited in a way that does not matter
/// for a database that already ran it. 0034 removes placeholder PIN hashes, which
/// `ensure_default_accounts` also repairs at every start, so whichever version of
/// it a database ran, it ends up the same.
const ACCEPTED_EDITS: &[i64] = &[34];

/// Brings the recorded checksums of already-applied migrations in line with this
/// build, where only the bytes changed and not the meaning.
///
/// sqlx refuses to start when a migration's file no longer hashes to what was
/// recorded when it ran. Git converts line endings on checkout, so the same
/// migration built on another machine can arrive with CRLF instead of LF (or the
/// reverse) and the app would refuse to open a perfectly good database. A file
/// that differs only in line endings, or is listed in `ACCEPTED_EDITS`, has its
/// record updated; any other change still stops startup, as it should.
async fn reconcile_checksums(conn: &mut sqlx::SqliteConnection) -> Result<(), sqlx::Error> {
    use sha2::{Digest, Sha384};

    let has_table: Option<String> = sqlx::query_scalar(
        "SELECT name FROM sqlite_master WHERE type = 'table' AND name = '_sqlx_migrations'",
    )
    .fetch_optional(&mut *conn)
    .await?;
    if has_table.is_none() {
        return Ok(());
    }
    let applied: Vec<(i64, Vec<u8>)> = sqlx::query_as("SELECT version, checksum FROM _sqlx_migrations")
        .fetch_all(&mut *conn)
        .await?;

    for m in MIGRATOR.iter() {
        let Some((_, recorded)) = applied.iter().find(|(v, _)| *v == m.version) else {
            continue;
        };
        if recorded.as_slice() == m.checksum.as_ref() {
            continue;
        }
        let lf = m.sql.replace("\r\n", "\n");
        let crlf = lf.replace('\n', "\r\n");
        let same_sql = [lf, crlf]
            .iter()
            .any(|v| Sha384::digest(v.as_bytes()).as_slice() == recorded.as_slice());
        if !same_sql && !ACCEPTED_EDITS.contains(&m.version) {
            continue; // a real change: leave it for sqlx to report
        }
        sqlx::query("UPDATE _sqlx_migrations SET checksum = ? WHERE version = ?")
            .bind(m.checksum.as_ref())
            .bind(m.version)
            .execute(&mut *conn)
            .await?;
        log::info!(
            "Migration {} ({}) recorded with a different {}; record updated",
            m.version,
            m.description,
            if same_sql { "line ending" } else { "accepted edit" }
        );
    }
    Ok(())
}

pub async fn init_pool(app: &AppHandle) -> Result<SqlitePool, sqlx::Error> {
    let db_path = database_file_path(app);

    if let Some(parent) = db_path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| sqlx::Error::Protocol(e.to_string().into()))?;
    }

    log::info!("Using SQLite database at: {}", db_path.to_string_lossy());

    let connect_opts = SqliteConnectOptions::from_str("sqlite://")?
        .filename(&db_path)
        .create_if_missing(true)
        .foreign_keys(true)
        .journal_mode(sqlx::sqlite::SqliteJournalMode::Wal)
        .synchronous(sqlx::sqlite::SqliteSynchronous::Normal);

    let pool = SqlitePoolOptions::new().max_connections(5).connect_with(connect_opts).await?;

    // Ensure foreign keys are enforced for this connection pool
    sqlx::query("PRAGMA foreign_keys = ON;")
        .execute(&pool)
        .await?;

    // Self-healing: clear migration 28 record if checksum mismatch occurred during dev
    let _ = sqlx::query("DELETE FROM _sqlx_migrations WHERE version = 28")
        .execute(&pool)
        .await;

    // Notification triggers stay off while migrations rewrite data; ensure_sync_triggers
    // puts them back below.
    if let Err(e) = sync_triggers::drop_event_triggers(&pool).await {
        log::warn!("Failed to drop notification triggers before migrating: {}", e);
    }
    run_migrations(&pool).await?;

    // Built-in accounts: shalops / 4321 (developer) and shalops-ad, -sv, -st on 0000 (see ensure_default_accounts)
    let repo_ctx = crate::repository::RepositoryContext { pool: pool.clone() };
    if let Err(e) = crate::service::user::ensure_default_accounts(&repo_ctx).await {
        log::warn!("Failed to ensure default accounts: {:?}", e);
    }

    // If the app was built before migration 0024 was embedded, `migrate!` may not add this column.
    // Idempotent: safe when 0024 already ran.
    ensure_attendance_session_timeout_column(&pool).await?;
    ensure_trainer_add_on_default_amount_column(&pool).await?;
    ensure_registration_fee_default_amount_column(&pool).await?;
    ensure_additional_subscriptions_tables(&pool).await?;

    // Not fatal: without them the app still works; changes just wait for the next start.
    if let Err(e) = sync_triggers::ensure_sync_triggers(&pool).await {
        log::error!("Failed to set up sync triggers: {}", e);
    }

    Ok(pool)
}

/// A fully migrated in-memory database with the sync triggers in place, for tests
/// elsewhere in the crate. One connection: each in-memory connection is its own database.
#[cfg(test)]
pub async fn test_pool() -> SqlitePool {
    let opts = SqliteConnectOptions::from_str("sqlite::memory:")
        .expect("connect options")
        .foreign_keys(true);
    let pool = SqlitePoolOptions::new()
        .max_connections(1)
        .connect_with(opts)
        .await
        .expect("in-memory pool");
    run_migrations(&pool).await.expect("migrations should apply");
    sync_triggers::ensure_sync_triggers(&pool).await.expect("sync triggers");
    pool
}

/// Applies pending migrations with foreign key enforcement switched off.
///
/// A migration that rebuilds a table (create a copy, `DROP TABLE` the original, rename
/// the copy in) is the only way SQLite can change a column constraint. With foreign keys
/// on, that `DROP TABLE` counts as deleting every row, so each child table runs its
/// `ON DELETE` action: `SET NULL` unlinks every payment from its member and `CASCADE`
/// deletes attendance, add-ons and the like outright. 0048 did exactly that to every
/// gym that updated through it.
///
/// The pragma is ignored inside a transaction, and every migration runs in one, so it
/// is set on the connection beforehand. Enforcement comes back on before the connection
/// returns to the pool, and any link a migration did leave dangling is logged.
pub async fn run_migrations(pool: &SqlitePool) -> Result<(), sqlx::Error> {
    let mut conn = pool.acquire().await?;
    reconcile_checksums(&mut conn).await?;
    sqlx::query("PRAGMA foreign_keys = OFF").execute(&mut *conn).await?;
    let result = MIGRATOR.run(&mut *conn).await;
    sqlx::query("PRAGMA foreign_keys = ON").execute(&mut *conn).await?;
    result?;

    use sqlx::Row;
    let broken: Vec<String> = sqlx::query("PRAGMA foreign_key_check")
        .fetch_all(&mut *conn)
        .await
        .unwrap_or_default()
        .iter()
        .map(|r| {
            format!(
                "{} row {} -> {}",
                r.try_get::<String, _>(0).unwrap_or_default(),
                r.try_get::<i64, _>(1).unwrap_or_default(),
                r.try_get::<String, _>(2).unwrap_or_default()
            )
        })
        .collect();
    if !broken.is_empty() {
        log::warn!(
            "{} row(s) reference a missing parent after migrating, e.g. {:?}",
            broken.len(),
            broken.iter().take(10).collect::<Vec<_>>()
        );
    }
    Ok(())
}

/// Adds `attendance_session_timeout_minutes` if missing (migration 0024 or older builds).
/// Uses `ALTER` + ignore duplicate column — works on all SQLite versions (no pragma subquery).
pub async fn ensure_attendance_session_timeout_column(pool: &SqlitePool) -> Result<(), sqlx::Error> {
    let r = sqlx::query(
        "ALTER TABLE system_settings ADD COLUMN attendance_session_timeout_minutes INTEGER NOT NULL DEFAULT 150",
    )
    .execute(pool)
    .await;
    match r {
        Ok(_) => {
            log::info!("Applied attendance_session_timeout_minutes on system_settings (schema repair)");
            Ok(())
        }
        Err(e) => {
            let s = e.to_string().to_lowercase();
            if s.contains("duplicate column") {
                Ok(())
            } else {
                Err(e)
            }
        }
    }
}

/// Adds `trainer_add_on_default_amount` if missing (migration 0025 or older builds).
pub async fn ensure_trainer_add_on_default_amount_column(pool: &SqlitePool) -> Result<(), sqlx::Error> {
    let r = sqlx::query(
        "ALTER TABLE system_settings ADD COLUMN trainer_add_on_default_amount REAL NOT NULL DEFAULT 0",
    )
    .execute(pool)
    .await;
    match r {
        Ok(_) => {
            log::info!("Applied trainer_add_on_default_amount on system_settings (schema repair)");
            Ok(())
        }
        Err(e) => {
            let s = e.to_string().to_lowercase();
            if s.contains("duplicate column") {
                Ok(())
            } else {
                Err(e)
            }
        }
    }
}

/// Adds `registration_fee_default_amount` if missing.
pub async fn ensure_registration_fee_default_amount_column(pool: &SqlitePool) -> Result<(), sqlx::Error> {
    let r = sqlx::query(
        "ALTER TABLE system_settings ADD COLUMN registration_fee_default_amount REAL NOT NULL DEFAULT 200",
    )
    .execute(pool)
    .await;
    match r {
        Ok(_) => {
            log::info!("Applied registration_fee_default_amount on system_settings (schema repair)");
            Ok(())
        }
        Err(e) => {
            let s = e.to_string().to_lowercase();
            if s.contains("duplicate column") {
                Ok(())
            } else {
                Err(e)
            }
        }
    }
}

fn database_file_path(app: &AppHandle) -> PathBuf {
    // Place DB under per-user local data dir, e.g., %AppData%/Local/<app>/database.sqlite3
    let resolver = app.path();
    let mut dir = match resolver.app_local_data_dir() {
        Ok(p) => p,
        Err(_) => match resolver.resource_dir() {
            Ok(p) => p,
            Err(_) => std::env::current_dir().expect("failed to get current_dir"),
        },
    };
    dir.push("data");
    dir.push("database.sqlite3");
    dir
}

pub async fn ensure_additional_subscriptions_tables(pool: &SqlitePool) -> Result<(), sqlx::Error> {
    let statements = [
        r#"CREATE TABLE IF NOT EXISTS additional_service (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            name TEXT NOT NULL,
            category TEXT NOT NULL,
            description TEXT,
            price REAL NOT NULL DEFAULT 0.0,
            is_free INTEGER NOT NULL DEFAULT 0,
            status TEXT NOT NULL DEFAULT 'active',
            allowed_membership_ids TEXT,
            color TEXT,
            created_at DATETIME DEFAULT CURRENT_TIMESTAMP NOT NULL,
            updated_at DATETIME DEFAULT CURRENT_TIMESTAMP NOT NULL
        );"#,
        r#"CREATE INDEX IF NOT EXISTS idx_additional_service_category ON additional_service(category);"#,
        r#"CREATE INDEX IF NOT EXISTS idx_additional_service_status ON additional_service(status);"#,
        r#"CREATE TABLE IF NOT EXISTS member_additional_subscription (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            member_id INTEGER NOT NULL,
            additional_service_id INTEGER NOT NULL,
            start_date DATETIME NOT NULL,
            end_date DATETIME NOT NULL,
            price_paid REAL NOT NULL DEFAULT 0.0,
            payment_method_id INTEGER,
            status TEXT NOT NULL DEFAULT 'active',
            frozen INTEGER NOT NULL DEFAULT 0,
            frozen_start_date DATETIME,
            frozen_until_date DATETIME,
            freeze_duration_requested INTEGER,
            frozen_reason TEXT,
            notes TEXT,
            created_at DATETIME DEFAULT CURRENT_TIMESTAMP NOT NULL,
            updated_at DATETIME DEFAULT CURRENT_TIMESTAMP NOT NULL,
            FOREIGN KEY(member_id) REFERENCES member(id) ON DELETE CASCADE,
            FOREIGN KEY(additional_service_id) REFERENCES additional_service(id) ON DELETE RESTRICT,
            FOREIGN KEY(payment_method_id) REFERENCES payment_method(id) ON DELETE SET NULL
        );"#,
        r#"CREATE INDEX IF NOT EXISTS idx_mas_member_id ON member_additional_subscription(member_id);"#,
        r#"CREATE INDEX IF NOT EXISTS idx_mas_service_id ON member_additional_subscription(additional_service_id);"#,
        r#"CREATE INDEX IF NOT EXISTS idx_mas_status ON member_additional_subscription(status);"#,
        r#"CREATE INDEX IF NOT EXISTS idx_mas_end_date ON member_additional_subscription(end_date);"#,
    ];

    for stmt in statements {
        sqlx::query(stmt).execute(pool).await?;
    }

    Ok(())
}



#[cfg(test)]
mod tests {
    use super::*;

    /// In-memory SQLite is per-connection, so the pool must be capped at one
    /// connection or each query would see a different empty database.
    async fn memory_pool() -> SqlitePool {
        let opts = SqliteConnectOptions::from_str("sqlite::memory:")
            .expect("connect options")
            .foreign_keys(true);
        SqlitePoolOptions::new()
            .max_connections(1)
            .connect_with(opts)
            .await
            .expect("in-memory pool")
    }

    fn block_on<F: std::future::Future>(fut: F) -> F::Output {
        tokio::runtime::Runtime::new()
            .expect("tokio runtime")
            .block_on(fut)
    }

    /// A database migrated from files with other line endings still opens; a real
    /// change to an applied migration is still refused.
    #[test]
    fn a_line_ending_difference_does_not_stop_startup() {
        use sha2::{Digest, Sha384};
        block_on(async {
            let pool = memory_pool().await;
            run_migrations(&pool).await.expect("first run");

            let m = MIGRATOR.iter().find(|m| m.version == 12).unwrap();
            let other_endings = if m.sql.contains("\r\n") { m.sql.replace("\r\n", "\n") } else { m.sql.replace('\n', "\r\n") };
            let recorded = Sha384::digest(other_endings.as_bytes()).to_vec();
            sqlx::query("UPDATE _sqlx_migrations SET checksum = ? WHERE version = 12")
                .bind(&recorded).execute(&pool).await.unwrap();
            run_migrations(&pool).await.expect("line endings alone must not block startup");
            let now: Vec<u8> = sqlx::query_scalar("SELECT checksum FROM _sqlx_migrations WHERE version = 12")
                .fetch_one(&pool).await.unwrap();
            assert_eq!(now.as_slice(), m.checksum.as_ref());

            // An edit to 0034 is accepted; one to any other migration is not.
            for (version, ok) in [(34, true), (13, false)] {
                sqlx::query("UPDATE _sqlx_migrations SET checksum = X'00' WHERE version = ?")
                    .bind(version).execute(&pool).await.unwrap();
                assert_eq!(run_migrations(&pool).await.is_ok(), ok, "migration {}", version);
            }
        });
    }

    /// The migration chain must apply cleanly to an empty database and leave
    /// exactly one primary terminal for the settings screen to edit.
    #[test]
    fn migrations_apply_and_seed_one_primary_terminal() {
        block_on(async {
            let pool = memory_pool().await;
            MIGRATOR.run(&pool).await.expect("migrations should apply");

            let (count,): (i64,) =
                sqlx::query_as("SELECT COUNT(1) FROM device_terminal WHERE is_primary = 1")
                    .fetch_one(&pool)
                    .await
                    .expect("device_terminal table should exist");
            assert_eq!(count, 1, "expected exactly one seeded primary terminal");

            let rec = crate::repository::device::get_or_init_primary(&pool)
                .await
                .expect("primary terminal should load");
            // The networked terminal is the default now. Migration 0039 once flipped
            // this to the USB reader for the installed base of the time; 0047 turns it
            // back for fresh installs, so a new gym can configure and exercise the
            // terminal before any hardware arrives. Both migrations only touch a row
            // nobody has configured, so a real USB gym is never moved.
            assert_eq!(
                rec.kind, "senseface7a",
                "a fresh install must default to the networked terminal"
            );
            assert_eq!(rec.transport, "push");
            assert_eq!(rec.port, 4370);
            assert_eq!(rec.enabled, 0, "a new install must not arm the door device");
        });
    }

    /// 0039 retargets the default device kind, but must only touch rows nobody has
    /// configured. A gym that already set up a terminal keeps it.
    #[test]
    fn default_kind_migration_leaves_a_configured_terminal_alone() {
        block_on(async {
            let pool = memory_pool().await;
            MIGRATOR.run(&pool).await.expect("migrations should apply");

            let terminal = crate::repository::device::get_or_init_primary(&pool)
                .await
                .expect("terminal");

            // Simulate a gym that configured and enabled a real terminal.
            sqlx::query(
                "UPDATE device_terminal SET kind = 'senseface7a', enabled = 1,                  serial_number = 'SN-REAL-1' WHERE id = ?",
            )
            .bind(terminal.id)
            .execute(&pool)
            .await
            .expect("configure");

            // Re-running the migration body must not undo that.
            sqlx::query(
                "UPDATE device_terminal SET kind = 'zk9500'                  WHERE kind = 'senseface7a' AND enabled = 0                  AND (serial_number IS NULL OR TRIM(serial_number) = '')                  AND last_seen_at IS NULL",
            )
            .execute(&pool)
            .await
            .expect("re-run migration body");

            let after = crate::repository::device::get_primary(&pool)
                .await
                .expect("load")
                .expect("row");
            assert_eq!(
                after.kind, "senseface7a",
                "a configured terminal must survive the default change"
            );
        });
    }

    /// Enrolment takes over the terminal screen, so a second one must not be handed
    /// out while the member is still presenting themselves for the first. Registering
    /// a face plus two fingers would otherwise interrupt itself twice.
    #[test]
    fn a_second_enrolment_waits_while_one_is_in_flight() {
        block_on(async {
            let pool = memory_pool().await;
            MIGRATOR.run(&pool).await.expect("migrations");
            let terminal = crate::repository::device::get_or_init_primary(&pool)
                .await
                .expect("terminal");
            use crate::repository::device_access as da;

            let mut ids = Vec::new();
            for _ in 0..3 {
                ids.push(
                    da::enqueue(
                        &pool,
                        da::NewCommand {
                            terminal_id: terminal.id,
                            class: da::CLASS_DURABLE,
                            kind: "enroll_bio",
                            payload: "ENROLL_BIO",
                            subject_type: Some("member"),
                            subject_id: Some(7),
                            expires_at: None,
                        },
                    )
                    .await
                    .expect("enqueue"),
                );
            }

            let first = da::next_queued(&pool, terminal.id).await.unwrap().expect("first");
            assert_eq!(first.id, ids[0]);
            da::mark_sent(&pool, first.id).await.unwrap();

            assert!(
                da::next_queued(&pool, terminal.id).await.unwrap().is_none(),
                "a second enrolment must not interrupt the first"
            );

            // Once the terminal reports the first done, the next is released.
            da::complete(&pool, first.id, 0).await.unwrap();
            let second = da::next_queued(&pool, terminal.id).await.unwrap().expect("second");
            assert_eq!(second.id, ids[1]);
        });
    }

    /// Roster updates must not be held up by an enrolment sitting on the screen.
    #[test]
    fn other_commands_still_flow_while_an_enrolment_is_in_flight() {
        block_on(async {
            let pool = memory_pool().await;
            MIGRATOR.run(&pool).await.expect("migrations");
            let terminal = crate::repository::device::get_or_init_primary(&pool)
                .await
                .expect("terminal");
            use crate::repository::device_access as da;

            let enroll = da::enqueue(
                &pool,
                da::NewCommand {
                    terminal_id: terminal.id,
                    class: da::CLASS_DURABLE,
                    kind: "enroll_bio",
                    payload: "ENROLL_BIO",
                    subject_type: Some("member"),
                    subject_id: Some(7),
                    expires_at: None,
                },
            )
            .await
            .unwrap();
            let upsert = da::enqueue(
                &pool,
                da::NewCommand {
                    terminal_id: terminal.id,
                    class: da::CLASS_DURABLE,
                    kind: "user_upsert",
                    payload: "DATA UPDATE USERINFO",
                    subject_type: Some("member"),
                    subject_id: Some(9),
                    expires_at: None,
                },
            )
            .await
            .unwrap();

            let first = da::next_queued(&pool, terminal.id).await.unwrap().unwrap();
            assert_eq!(first.id, enroll);
            da::mark_sent(&pool, first.id).await.unwrap();

            let next = da::next_queued(&pool, terminal.id).await.unwrap().expect("roster update");
            assert_eq!(next.id, upsert, "roster work must not be blocked by enrolment");
        });
    }

    /// A late arrival must still be recorded. The check used to return early with
    /// an error before writing the row, so staff who arrived late had no attendance
    /// at all - losing the record for exactly the people it matters most for.
    #[test]
    fn a_late_staff_scan_is_still_recorded() {
        block_on(async {
            let pool = memory_pool().await;
            MIGRATOR.run(&pool).await.expect("migrations");
            let repo = crate::repository::RepositoryContext { pool: pool.clone() };

            // Expected in at the very start of the day, so any scan today is late.
            let staff = crate::repository::staff::insert_staff(
                &pool, "Late Riser", None, None, None, Some("00:00"),
            )
            .await
            .expect("insert staff");

            let dto = crate::service::staff::record_staff_scan(&repo, staff.id)
                .await
                .expect("a late scan must not be an error");

            let (rows,): (i64,) = sqlx::query_as(
                "SELECT COUNT(1) FROM staff_attendance WHERE staff_id = ?",
            )
            .bind(staff.id)
            .fetch_one(&pool)
            .await
            .expect("count");
            assert_eq!(rows, 1, "the visit must be recorded even when late");
            assert_eq!(dto.expected_by.as_deref(), Some("00:00"));
        });
    }

    /// Staff with no expected start time are never flagged late.
    #[test]
    fn staff_without_an_expected_time_are_never_late() {
        block_on(async {
            let pool = memory_pool().await;
            MIGRATOR.run(&pool).await.expect("migrations");
            let repo = crate::repository::RepositoryContext { pool: pool.clone() };

            let staff = crate::repository::staff::insert_staff(
                &pool, "No Schedule", None, None, None, None,
            )
            .await
            .expect("insert staff");

            let dto = crate::service::staff::record_staff_scan(&repo, staff.id)
                .await
                .expect("scan");
            assert!(!dto.late);
            assert_eq!(dto.expected_by, None);
        });
    }

    /// Reconciliation must stay sound once both members and staff are enrolled, and
    /// must not be poisoned by someone who has since been deleted.
    #[test]
    fn reconciliation_handles_members_staff_and_deleted_people() {
        block_on(async {
            let pool = memory_pool().await;
            MIGRATOR.run(&pool).await.expect("migrations");
            let repo = crate::repository::RepositoryContext { pool: pool.clone() };
            use crate::repository::device_access as da;

            let terminal = crate::repository::device::get_or_init_primary(&pool)
                .await
                .expect("terminal");
            sqlx::query("UPDATE device_terminal SET kind = ?, enabled = 1 WHERE id = ?")
                .bind(crate::service::device::KIND_SENSEFACE_7A)
                .bind(terminal.id)
                .execute(&pool)
                .await
                .expect("enable terminal");

            let staff = crate::repository::staff::insert_staff(
                &pool, "Front Desk", None, None, None, None,
            )
            .await
            .expect("staff");

            // A staff member who exists, and a mapping for one who does not.
            crate::service::device_sync::queue_subject_sync(&repo, "staff", staff.id)
                .await
                .expect("sync staff");
            da::ensure_enrollment(&pool, terminal.id, "staff", 9999, "900009999")
                .await
                .expect("orphan enrolment");

            assert_eq!(
                da::list_enrollments(&pool, terminal.id).await.unwrap().len(),
                2
            );

            let purged = crate::service::device_sync::purge_orphaned_enrollments(&repo)
                .await
                .expect("purge");
            assert_eq!(purged, 1, "the deleted person should be cleared");

            let left = da::list_enrollments(&pool, terminal.id).await.unwrap();
            assert_eq!(left.len(), 1);
            assert_eq!(left[0].subject_id, staff.id, "the real staff member survives");

            // And a full reconcile now completes without accumulating errors about
            // people who no longer exist.
            let result = crate::service::device_sync::reconcile_all(&repo)
                .await
                .expect("reconcile");
            assert!(
                result.errors.is_empty(),
                "reconcile should be clean, got: {:?}",
                result.errors
            );
            // Sync Now must never push people in bulk. Re-sending every linked record
            // put ~1900 commands on the wire per press and filled a 500-user terminal
            // with 955 records nobody asked it to hold. It asks the terminal what it
            // holds and tidies up; sending a person is a per-person act.
            assert_eq!(result.members_queued, 0, "reconcile must not bulk-push members");
            assert_eq!(result.staff_queued, 0, "reconcile must not bulk-push staff");
            assert!(
                result.roster_query_queued,
                "it should still ask the terminal what it holds"
            );
        });
    }


    /// The whole point of linking by hand is that a person cannot be in two places at
    /// once. Both directions must be refused, and by the database rather than by a
    /// check some future caller could forget.
    #[test]
    fn a_device_user_cannot_be_linked_to_two_people() {
        block_on(async {
            let pool = memory_pool().await;
            MIGRATOR.run(&pool).await.expect("migrations should apply");
            let terminal = crate::repository::device::get_or_init_primary(&pool)
                .await
                .expect("terminal");
            use crate::repository::device_access as da;

            da::link_subject_to_pin(&pool, terminal.id, "member", 1, "55")
                .await
                .expect("first link");

            // Same device user, different member.
            let clash = da::link_subject_to_pin(&pool, terminal.id, "member", 2, "55").await;
            assert!(clash.is_err(), "PIN 55 must not belong to two members");

            // And the same member cannot hold two device users: re-linking moves them.
            da::link_subject_to_pin(&pool, terminal.id, "member", 1, "66")
                .await
                .expect("re-link");
            let rows = da::list_enrollments(&pool, terminal.id).await.expect("list");
            assert_eq!(rows.len(), 1, "re-linking moves the link, it does not add one");
            assert_eq!(rows[0].device_pin, "66");

            // Freed up, PIN 55 can now be claimed by someone else.
            da::link_subject_to_pin(&pool, terminal.id, "member", 2, "55")
                .await
                .expect("55 is free once member 1 moved off it");

            // Unlinking releases the device user without touching the terminal.
            da::unlink_subject(&pool, terminal.id, "member", 2)
                .await
                .expect("unlink");
            da::link_subject_to_pin(&pool, terminal.id, "staff", 9, "55")
                .await
                .expect("an unlinked device user is free again");
        });
    }

    /// Discounts, drop-ins, schedules and leads were absent from every export until
    /// now, so a "full backup" quietly dropped whole features. This is the guard: if a
    /// table stops travelling, the round trip loses it and this fails.
    #[test]
    fn the_bundle_carries_discounts_dropins_schedules_and_leads() {
        block_on(async {
            let pool = memory_pool().await;
            MIGRATOR.run(&pool).await.expect("migrations should apply");
            let repo = crate::repository::RepositoryContext { pool: pool.clone() };

            sqlx::query(
                "INSERT INTO usage_service (id, name, category, price, status) VALUES (1, 'Sauna', 'facility', 100.0, 'active')",
            )
            .execute(&pool)
            .await
            .expect("usage service");
            sqlx::query(
                "INSERT INTO discount (id, code, name, discount_type, value, is_active, applies_to_all) VALUES (1, 'WELCOME', 'Welcome offer', 'percentage', 10.0, 1, 1)",
            )
            .execute(&pool)
            .await
            .expect("discount");
            sqlx::query(
                "INSERT INTO discount_target (id, discount_id, target_type, target_id) VALUES (1, 1, 'membership', 1)",
            )
            .execute(&pool)
            .await
            .expect("discount target");
            sqlx::query(
                "INSERT INTO potential_customer (id, cloud_id, full_name, phone_number, status, registered_at) VALUES (1, 'lead-1', 'Alem Tadesse', '0911000000', 'new', '2026-01-01 00:00:00')",
            )
            .execute(&pool)
            .await
            .expect("lead");

            // A staff row must exist for the export to decode one. Without it the
            // hand-written SELECT is never asked for a column it forgot, which is how
            // a missing `status` failed every real export while tests stayed green.
            sqlx::query(
                "INSERT INTO staff (id, full_name, phone_number, role, status) VALUES (1, 'Desk', NULL, 'manager', 'active')",
            )
            .execute(&pool)
            .await
            .expect("staff");

            let bundle = crate::service::import_export::export_all(&repo)
                .await
                .expect("export must not fail on a fully migrated database");
            let tables = bundle.tables.clone().expect("verbatim tables");
            assert_eq!(tables["staff"].len(), 1, "staff must survive the export");
            assert_eq!(tables["discount"].len(), 1, "discounts must travel");
            assert_eq!(tables["discount_target"].len(), 1);
            assert_eq!(tables["potential_customer"].len(), 1, "leads must travel");
            assert_eq!(tables["usage_service"].len(), 1, "drop-in services must travel");
            assert_eq!(
                tables["discount"][0]["code"],
                serde_json::json!("WELCOME"),
                "values must survive, not just row counts"
            );

            // Round-trip into a database that has never seen any of it.
            let fresh = memory_pool().await;
            MIGRATOR.run(&fresh).await.expect("migrations");
            let fresh_repo = crate::repository::RepositoryContext { pool: fresh.clone() };
            crate::service::import_export::import_bundle(&fresh_repo, bundle)
                .await
                .expect("import");

            let (discounts,): (i64,) = sqlx::query_as("SELECT COUNT(*) FROM discount")
                .fetch_one(&fresh)
                .await
                .expect("count");
            assert_eq!(discounts, 1, "the discount must exist after restore");
            let (code,): (String,) = sqlx::query_as("SELECT code FROM discount WHERE id = 1")
                .fetch_one(&fresh)
                .await
                .expect("code");
            assert_eq!(code, "WELCOME");
            let (leads,): (i64,) = sqlx::query_as("SELECT COUNT(*) FROM potential_customer")
                .fetch_one(&fresh)
                .await
                .expect("leads");
            assert_eq!(leads, 1, "the lead must exist after restore");

            let (status,): (String,) = sqlx::query_as("SELECT status FROM staff WHERE id = 1")
                .fetch_one(&fresh)
                .await
                .expect("staff status");
            assert_eq!(status, "active", "staff status must round-trip, not reset");
        });
    }
    /// A nightly sweep re-reports the same disagreement every run. The partial
    /// unique index plus ON CONFLICT must collapse those into one open finding,
    /// and must not reset when it was first noticed.
    #[test]
    fn repeated_sweeps_do_not_pile_up_duplicate_drift_findings() {
        block_on(async {
            let pool = memory_pool().await;
            MIGRATOR.run(&pool).await.expect("migrations should apply");
            let terminal = crate::repository::device::get_or_init_primary(&pool)
                .await
                .expect("terminal");

            for _ in 0..3 {
                crate::repository::device_access::record_drift(
                    &pool,
                    terminal.id,
                    crate::repository::device_access::DRIFT_UNKNOWN_ON_DEVICE,
                    Some("777"),
                    None,
                    None,
                    Some("terminal holds an unknown user"),
                )
                .await
                .expect("record drift");
            }

            let open = crate::repository::device_access::list_open_drift(&pool, terminal.id)
                .await
                .expect("list drift");
            assert_eq!(open.len(), 1, "three sweeps must leave one open finding");

            // Resolving it lets a genuinely new occurrence be reported again.
            crate::repository::device_access::clear_open_drift(
                &pool,
                terminal.id,
                crate::repository::device_access::DRIFT_UNKNOWN_ON_DEVICE,
            )
            .await
            .expect("clear");
            assert!(crate::repository::device_access::list_open_drift(&pool, terminal.id)
                .await
                .expect("list")
                .is_empty());

            crate::repository::device_access::record_drift(
                &pool,
                terminal.id,
                crate::repository::device_access::DRIFT_UNKNOWN_ON_DEVICE,
                Some("777"),
                None,
                None,
                Some("seen again"),
            )
            .await
            .expect("re-record");
            assert_eq!(
                crate::repository::device_access::list_open_drift(&pool, terminal.id)
                    .await
                    .expect("list")
                    .len(),
                1,
                "a finding must be reportable again after being resolved"
            );
        });
    }

    /// The seed is also expressed in `get_or_init_primary` for databases that
    /// predate 0035; calling it repeatedly must not create extra rows.
    #[test]
    fn get_or_init_primary_is_idempotent() {
        block_on(async {
            let pool = memory_pool().await;
            MIGRATOR.run(&pool).await.expect("migrations should apply");

            let first = crate::repository::device::get_or_init_primary(&pool)
                .await
                .expect("first call");
            let second = crate::repository::device::get_or_init_primary(&pool)
                .await
                .expect("second call");
            assert_eq!(first.id, second.id);

            let (count,): (i64,) = sqlx::query_as("SELECT COUNT(1) FROM device_terminal")
                .fetch_one(&pool)
                .await
                .expect("count");
            assert_eq!(count, 1, "get_or_init must not insert a duplicate");
        });
    }

    /// A group renews together even when its people are at different points: the
    /// expired start on the chosen date, the active renew ahead and stay in the group
    /// when that period starts. A supervisor's correction adds someone to a group with
    /// room without booking anything.
    #[test]
    fn group_renews_with_uneven_dates_and_corrections_add_people() {
        use crate::service::member_group::{
            self as groups, AddMemberInput, CreateGroupInput, GroupPaymentInput, NewGroupPerson, RenewGroupInput,
        };
        use crate::service::service::{create_service, CreateServiceInput};

        fn no_payment() -> GroupPaymentInput {
            GroupPaymentInput { payment_method_id: None, discount_code: None }
        }
        fn person(name: &str, phone: &str) -> NewGroupPerson {
            NewGroupPerson { full_name: name.into(), phone_number: phone.into(), email: None }
        }

        block_on(async {
            let pool = memory_pool().await;
            MIGRATOR.run(&pool).await.expect("migrations should apply");
            let ctx = crate::repository::RepositoryContext { pool: pool.clone() };
            let count = |sql: &'static str| {
                let pool = pool.clone();
                async move { sqlx::query_as::<_, (i64,)>(sql).fetch_one(&pool).await.unwrap().0 }
            };

            let pair = create_service(&ctx, CreateServiceInput {
                name: "Pair each".into(), period: 30, price: 500.0, category: "others".into(), color: None,
                description: None, max_usage_count: None, usage_type: "unlimited".into(), status: "active".into(),
                group_size: Some(2), group_pricing: Some("per_person".into()), group_open_ended: false,
            }).await.unwrap();
            let start_group = |name: &'static str, a: (&'static str, &'static str), b: (&'static str, &'static str)| {
                let ctx = &ctx;
                async move {
                    groups::create_group(ctx, CreateGroupInput {
                        name: name.into(), notes: None, service_id: pair.id, member_ids: vec![],
                        new_members: vec![person(a.0, a.1), person(b.0, b.1)],
                        subscription_start_date: chrono::Utc::now(), registration_fee_amount: None,
                        activate_now: true, record_payment: None, payment: no_payment(),
                    }).await.expect("group").group
                }
            };
            let g = start_group("Uneven", ("Abebe", "0911000001"), ("Sara", "0911000002")).await;
            let abebe = g.members.iter().find(|m| m.full_name == "Abebe").unwrap().member_id;
            let sara = g.members.iter().find(|m| m.full_name == "Sara").unwrap().member_id;

            // Abebe has expired; Sara still has ten days left.
            let sara_end = chrono::Utc::now() + chrono::Duration::days(10);
            sqlx::query("UPDATE member SET status = 'inactive' WHERE id = ?").bind(abebe).execute(&pool).await.unwrap();
            sqlx::query("UPDATE member SET subscription_end_date = ? WHERE id = ?")
                .bind(sara_end).bind(sara).execute(&pool).await.unwrap();

            let chosen = chrono::Utc::now();
            let renew = || RenewGroupInput {
                service_id: pair.id, member_ids: vec![abebe, sara],
                subscription_start_date: chosen, payment: no_payment(),
            };
            let g2 = groups::renew_group(&ctx, g.id, renew(), Some("desk")).await.expect("mixed renewal").group;
            assert_eq!(g2.members.len(), 2, "nobody leaves the group");
            let a = g2.members.iter().find(|m| m.member_id == abebe).unwrap();
            let s = g2.members.iter().find(|m| m.member_id == sara).unwrap();
            assert_eq!(a.status, "active");
            assert_eq!(a.subscription_start_date.timestamp(), chosen.timestamp(), "expired start on the chosen date");
            assert_eq!(s.subscription_end_date.timestamp(), sara_end.timestamp(), "the active period is untouched");

            // Sara's share waits in the renewal queue, paying for the period after hers.
            let q = crate::repository::subscription_change::queued_plan(&pool, sara).await.unwrap().expect("queued");
            assert_eq!(q.service_id, pair.id);
            assert_eq!(q.queued_by.as_deref(), Some("desk"));
            let (tx_member, period_start): (Option<i64>, chrono::DateTime<chrono::Utc>) = sqlx::query_as(
                "SELECT member_id, subscription_period_start FROM \"transaction\" WHERE id = ?",
            ).bind(q.transaction_id.expect("share linked")).fetch_one(&pool).await.unwrap();
            assert_eq!(tx_member, Some(sara));
            assert_eq!(period_start.timestamp(), sara_end.timestamp());

            // A second renewal while hers is still queued is refused, and changes nothing.
            sqlx::query("UPDATE member SET status = 'inactive' WHERE id = ?").bind(abebe).execute(&pool).await.unwrap();
            let txs = count("SELECT COUNT(*) FROM \"transaction\"").await;
            let err = groups::renew_group(&ctx, g.id, renew(), None).await.err().expect("already queued");
            assert!(err.to_string().contains("renewal paid ahead"));
            assert_eq!(count("SELECT COUNT(*) FROM \"transaction\"").await, txs);
            sqlx::query("UPDATE member SET status = 'active' WHERE id = ?").bind(abebe).execute(&pool).await.unwrap();

            // When Sara's period ends the group plan takes over and she stays in the group.
            sqlx::query("UPDATE member SET subscription_end_date = ? WHERE id = ?")
                .bind(chrono::Utc::now() - chrono::Duration::hours(1)).bind(sara).execute(&pool).await.unwrap();
            assert!(crate::service::renewal::start_due_renewal(&ctx, sara).await.unwrap());
            let g3 = groups::get_group(&ctx, g.id).await.unwrap();
            assert_eq!(g3.members.len(), 2, "a queued group renewal keeps them in the group");
            assert!(g3.past_members.is_empty());

            // Correction: a full group takes nobody.
            let other = start_group("Other", ("Kebede", "0911000003"), ("Hana", "0911000004")).await;
            let kebede = other.members[0].member_id;
            let add = || AddMemberInput { member_id: kebede, subscription_start_date: chosen };
            assert!(groups::add_member(&ctx, g.id, add()).await.err().unwrap().to_string().contains("full"));

            // With room, someone in another group is refused until they leave it.
            groups::remove_member(&ctx, g.id, abebe).await.unwrap();
            assert!(groups::add_member(&ctx, g.id, add()).await.err().unwrap().to_string().contains("already in the group"));
            crate::repository::member_group::leave_current_group(&pool, kebede).await.unwrap();

            let txs = count("SELECT COUNT(*) FROM \"transaction\"").await;
            let g4 = groups::add_member(&ctx, g.id, add()).await.expect("correction");
            let k = g4.members.iter().find(|m| m.member_id == kebede).expect("added");
            assert_eq!(k.subscription_start_date.timestamp(), chosen.timestamp());
            assert_eq!((k.subscription_end_date - k.subscription_start_date).num_days(), 30);
            assert_eq!(count("SELECT COUNT(*) FROM \"transaction\"").await, txs, "a correction books nothing");

            // A frozen member is refused, so their held days are not lost.
            let hana = other.members[1].member_id;
            crate::repository::member_group::leave_current_group(&pool, hana).await.unwrap();
            groups::remove_member(&ctx, g.id, kebede).await.unwrap();
            sqlx::query("UPDATE member SET status = 'frozen' WHERE id = ?").bind(hana).execute(&pool).await.unwrap();
            let err = groups::add_member(&ctx, g.id, AddMemberInput { member_id: hana, subscription_start_date: chosen })
                .await.err().expect("frozen refused");
            assert!(err.to_string().contains("frozen"));
        });
    }

    /// Group plans end to end: a group starts together on one payment booked the way
    /// the plan says, individual paths refuse group plans, and someone who renews on
    /// their own leaves the group.
    #[test]
    fn group_plans_start_together_and_book_payment_by_pricing() {
        use crate::service::member_group::{
            self as groups, ActivateGroupInput, AssignExistingInput, CreateGroupInput, GroupPaymentInput,
            NewGroupPerson, RenewGroupInput,
        };
        use crate::service::service::{create_service, CreateServiceInput};
        use crate::service::status::{reactivate_member, ReactivateMemberInput};

        fn plan(name: &str, price: f64, size: Option<i64>, pricing: Option<&str>) -> CreateServiceInput {
            CreateServiceInput {
                name: name.into(),
                period: 30,
                price,
                category: "others".into(),
                color: None,
                description: None,
                max_usage_count: None,
                usage_type: "unlimited".into(),
                status: "active".into(),
                group_size: size,
                group_pricing: pricing.map(str::to_string),
                group_open_ended: false,
            }
        }
        fn person(name: &str, phone: &str) -> NewGroupPerson {
            NewGroupPerson { full_name: name.into(), phone_number: phone.into(), email: None }
        }
        fn no_payment() -> GroupPaymentInput {
            GroupPaymentInput { payment_method_id: None, discount_code: None }
        }
        fn solo_renewal(service_id: i64) -> ReactivateMemberInput {
            ReactivateMemberInput {
                new_service_id: service_id,
                subscription_start_date: chrono::Utc::now(),
                payment_method_id: None,
                includes_trainer: None,
                trainer_add_on_amount: None,
                discount_code: None,
                prepaid: None,
            }
        }

        block_on(async {
            let pool = memory_pool().await;
            MIGRATOR.run(&pool).await.expect("migrations should apply");
            let ctx = crate::repository::RepositoryContext { pool: pool.clone() };

            let couple = create_service(&ctx, plan("Couple", 1000.0, Some(2), Some("total"))).await.unwrap();
            let pair = create_service(&ctx, plan("Pair each", 500.0, Some(2), Some("per_person"))).await.unwrap();
            let solo = create_service(&ctx, plan("Solo", 600.0, None, Some("total"))).await.unwrap();
            assert_eq!(solo.group_pricing, None, "an ordinary plan keeps no pricing mode");

            // Wrong head count is refused before anyone is registered.
            let err = groups::create_group(&ctx, CreateGroupInput {
                name: "Too many".into(),
                notes: None,
                service_id: couple.id,
                member_ids: vec![],
                new_members: vec![person("A", "0911000001"), person("B", "0911000002"), person("C", "0911000003")],
                subscription_start_date: chrono::Utc::now(),
                registration_fee_amount: None,
                activate_now: true,
                record_payment: None,
                payment: no_payment(),
            })
            .await;
            assert!(err.is_err());
            let (members,): (i64,) = sqlx::query_as("SELECT COUNT(1) FROM member").fetch_one(&pool).await.unwrap();
            assert_eq!(members, 0, "a refused group must not leave people behind");

            // 'total': one payment against the group, no member on it.
            let g = groups::create_group(&ctx, CreateGroupInput {
                name: "Abebe and Sara".into(),
                notes: None,
                service_id: couple.id,
                member_ids: vec![],
                new_members: vec![person("Abebe", "0911000001"), person("Sara", "0911000002")],
                subscription_start_date: chrono::Utc::now(),
                registration_fee_amount: Some(100.0),
                activate_now: true,
                record_payment: None,
                payment: no_payment(),
            })
            .await
            .expect("group should start")
            .group;
            assert_eq!(g.members.len(), 2);
            assert!(g.members.iter().all(|m| m.status == "active"));
            assert_eq!(g.members[0].subscription_end_date, g.members[1].subscription_end_date);
            let rows: Vec<(Option<i64>, f64)> =
                sqlx::query_as("SELECT member_id, amount FROM \"transaction\" WHERE member_group_id = ?")
                    .bind(g.id)
                    .fetch_all(&pool)
                    .await
                    .unwrap();
            assert_eq!(rows, vec![(None, 1000.0)]);
            let (fees,): (i64,) =
                sqlx::query_as("SELECT COUNT(1) FROM \"transaction\" WHERE description = 'Registration fee'")
                    .fetch_one(&pool)
                    .await
                    .unwrap();
            assert_eq!(fees, 2, "each new person pays their own registration fee");

            // The group payment shows in each member's history and settles them.
            let abebe = g.members.iter().find(|m| m.full_name == "Abebe").unwrap();
            let hist = crate::repository::financial::list_transactions(
                &pool, None, None, None, Some(abebe.member_id), None, None, None, None, None, None, None, None, None,
            )
            .await
            .unwrap();
            assert!(hist
                .iter()
                .any(|t| t.member_group_id == Some(g.id) && t.group_name.as_deref() == Some("Abebe and Sara")));
            let (_, _, status) = crate::repository::financial::get_payment_status_for_member(
                &pool,
                abebe.member_id,
                abebe.subscription_start_date,
                abebe.subscription_end_date,
            )
            .await
            .unwrap();
            assert_eq!(status, "paid");

            // Individual paths refuse a group plan.
            sqlx::query("UPDATE member SET status = 'inactive' WHERE id = ?")
                .bind(abebe.member_id)
                .execute(&pool)
                .await
                .unwrap();
            assert!(reactivate_member(&ctx, abebe.member_id, solo_renewal(couple.id)).await.is_err());
            sqlx::query("UPDATE member SET status = 'active'").execute(&pool).await.unwrap();

            // Everyone expired here; renewing ahead for active members is tested on its own.
            let ids: Vec<i64> = g.members.iter().map(|m| m.member_id).collect();
            let renew = |svc: i64| RenewGroupInput {
                service_id: svc,
                member_ids: ids.clone(),
                subscription_start_date: chrono::Utc::now(),
                payment: no_payment(),
            };
            sqlx::query("UPDATE member SET status = 'inactive'").execute(&pool).await.unwrap();

            // 'per_person': one payment per member.
            let g2 = groups::renew_group(&ctx, g.id, renew(pair.id), None).await.expect("renewal").group;
            assert_eq!(g2.service_id, Some(pair.id));
            let rows: Vec<(Option<i64>, f64)> = sqlx::query_as(
                "SELECT member_id, amount FROM \"transaction\" WHERE member_group_id = ? AND service_id = ? ORDER BY id",
            )
            .bind(g.id)
            .bind(pair.id)
            .fetch_all(&pool)
            .await
            .unwrap();
            assert_eq!(rows.len(), 2);
            assert!(rows.iter().all(|(m, a)| m.is_some() && *a == 500.0));

            // Carrying on alone: renewing on an individual plan leaves the group.
            sqlx::query("UPDATE member SET status = 'inactive' WHERE id = ?")
                .bind(abebe.member_id)
                .execute(&pool)
                .await
                .unwrap();
            reactivate_member(&ctx, abebe.member_id, solo_renewal(solo.id))
                .await
                .expect("individual renewal");
            let g3 = groups::get_group(&ctx, g.id).await.unwrap();
            assert_eq!(g3.members.len(), 1);
            assert_eq!(g3.past_members.len(), 1);

            // Managers can group people already active, with no payment booked.
            let (before,): (i64,) = sqlx::query_as("SELECT COUNT(1) FROM \"transaction\"").fetch_one(&pool).await.unwrap();
            let sara = g3.members[0].member_id;
            let assign = || AssignExistingInput {
                name: "Regrouped".into(),
                notes: None,
                service_id: couple.id,
                member_ids: vec![abebe.member_id, sara],
                subscription_start_date: chrono::Utc::now(),
            };
            assert!(
                groups::assign_existing(&ctx, assign()).await.is_err(),
                "grouping existing members is off until a manager turns it on"
            );
            crate::repository::settings::update_group_assign_enabled(&pool, true).await.unwrap();
            assert!(
                groups::assign_existing(&ctx, assign()).await.is_err(),
                "someone still in a group cannot join another"
            );
            crate::repository::member_group::leave_current_group(&pool, sara).await.unwrap();
            let g4 = groups::assign_existing(&ctx, assign()).await.expect("assign existing").group;
            assert_eq!(g4.members.len(), 2);
            let (after,): (i64,) = sqlx::query_as("SELECT COUNT(1) FROM \"transaction\"").fetch_one(&pool).await.unwrap();
            assert_eq!(before, after, "grouping existing members books nothing");

            // Registered pending and paid: everyone pending, one payment now, none at
            // activation.
            let paid = groups::create_group(&ctx, CreateGroupInput {
                name: "Paid pending".into(),
                notes: None,
                service_id: couple.id,
                member_ids: vec![],
                new_members: vec![person("C", "0911000003"), person("D", "0911000004")],
                subscription_start_date: chrono::Utc::now(),
                registration_fee_amount: None,
                activate_now: false,
                record_payment: Some(true),
                payment: no_payment(),
            })
            .await
            .expect("pending group")
            .group;
            assert!(paid.members.iter().all(|m| m.status == "pending"));
            assert!(paid.paid_pending_at.is_some());
            let count = |gid: i64| {
                let pool = pool.clone();
                async move {
                    let (n,): (i64,) = sqlx::query_as("SELECT COUNT(1) FROM \"transaction\" WHERE member_group_id = ?")
                        .bind(gid)
                        .fetch_one(&pool)
                        .await
                        .unwrap();
                    n
                }
            };
            assert_eq!(count(paid.id).await, 1);
            let activate = |g: &crate::service::member_group::MemberGroupDto| ActivateGroupInput {
                service_id: couple.id,
                member_ids: g.members.iter().map(|m| m.member_id).collect(),
                subscription_start_date: chrono::Utc::now(),
                record_payment: None,
                payment: no_payment(),
            };
            let paid_active = groups::activate_group(&ctx, paid.id, activate(&paid)).await.expect("activate").group;
            assert!(paid_active.members.iter().all(|m| m.status == "active"));
            assert!(paid_active.paid_pending_at.is_none());
            assert_eq!(count(paid.id).await, 1, "a group that paid while pending is not charged again");

            // Registered pending without paying: charged on activation.
            let unpaid = groups::create_group(&ctx, CreateGroupInput {
                name: "Unpaid pending".into(),
                notes: None,
                service_id: couple.id,
                member_ids: vec![],
                new_members: vec![person("E", "0911000005"), person("F", "0911000006")],
                subscription_start_date: chrono::Utc::now(),
                registration_fee_amount: None,
                activate_now: false,
                record_payment: Some(false),
                payment: no_payment(),
            })
            .await
            .expect("pending group")
            .group;
            assert_eq!(count(unpaid.id).await, 0);
            // A pending group member cannot be activated alone.
            let one = unpaid.members[0].member_id;
            assert!(crate::service::status::activate_pending_member(&ctx, one, crate::service::status::ActivateMemberInput {
                subscription_start_date: chrono::Utc::now(),
                payment_method_id: None,
                includes_trainer: None,
                trainer_add_on_amount: None,
                record_payment: None,
                discount_code: None,
            })
            .await
            .is_err());
            groups::activate_group(&ctx, unpaid.id, activate(&unpaid)).await.expect("activate");
            assert_eq!(count(unpaid.id).await, 1);
        });
    }

    /// People in one group can start on different days: whoever has not started yet
    /// stays in the group, and the group's price is taken exactly once.
    #[test]
    fn group_members_can_start_on_different_days() {
        use crate::service::member_group::{
            self as groups, CreateGroupInput, GroupPaymentInput, NewGroupPerson, StartMembersInput,
        };
        use crate::service::service::{create_service, CreateServiceInput};

        fn plan(name: &str, price: f64, pricing: &str) -> CreateServiceInput {
            CreateServiceInput {
                name: name.into(),
                period: 30,
                price,
                category: "others".into(),
                color: None,
                description: None,
                max_usage_count: None,
                usage_type: "unlimited".into(),
                status: "active".into(),
                group_size: Some(2),
                group_pricing: Some(pricing.into()),
                group_open_ended: false,
            }
        }
        fn no_payment() -> GroupPaymentInput {
            GroupPaymentInput { payment_method_id: None, discount_code: None }
        }
        fn starting(ids: Vec<i64>, days_from_now: i64) -> StartMembersInput {
            StartMembersInput {
                member_ids: ids,
                subscription_start_date: chrono::Utc::now() + chrono::Duration::days(days_from_now),
                record_payment: None,
                payment: no_payment(),
            }
        }

        block_on(async {
            let pool = memory_pool().await;
            MIGRATOR.run(&pool).await.expect("migrations should apply");
            let ctx = crate::repository::RepositoryContext { pool: pool.clone() };

            let couple = create_service(&ctx, plan("Couple", 1000.0, "total")).await.unwrap();
            let pair = create_service(&ctx, plan("Pair each", 500.0, "per_person")).await.unwrap();

            let register = |name: &'static str, service_id: i64, paid: bool, phones: [&'static str; 2]| {
                let ctx = ctx.clone();
                async move {
                    groups::create_group(&ctx, CreateGroupInput {
                        name: name.into(),
                        notes: None,
                        service_id,
                        member_ids: vec![],
                        new_members: phones
                            .iter()
                            .map(|p| NewGroupPerson { full_name: format!("{} {}", name, p), phone_number: (*p).into(), email: None })
                            .collect(),
                        subscription_start_date: chrono::Utc::now(),
                        registration_fee_amount: None,
                        activate_now: false,
                        record_payment: Some(paid),
                        payment: no_payment(),
                    })
                    .await
                    .expect("pending group")
                    .group
                }
            };
            // (payments, total) booked against a group
            let booked = |gid: i64| {
                let pool = pool.clone();
                async move {
                    sqlx::query_as::<_, (i64, f64)>(
                        "SELECT COUNT(1), COALESCE(SUM(amount), 0.0) FROM \"transaction\" WHERE member_group_id = ?",
                    )
                    .bind(gid)
                    .fetch_one(&pool)
                    .await
                    .unwrap()
                }
            };
            let status_of = |g: &groups::MemberGroupDto, id: i64| {
                g.members.iter().find(|m| m.member_id == id).map(|m| m.status.clone()).unwrap_or_default()
            };

            // Fixed price, not yet paid: the first to start pays the whole price, the
            // other starts a day later at no charge, and nobody leaves the group.
            let g = register("Couple", couple.id, false, ["0911000101", "0911000102"]).await;
            let (a, b) = (g.members[0].member_id, g.members[1].member_id);
            let g1 = groups::start_members(&ctx, g.id, starting(vec![a], 0)).await.expect("first start").group;
            assert_eq!(g1.members.len(), 2, "whoever has not started stays in the group");
            assert_eq!(status_of(&g1, a), "active");
            assert_eq!(status_of(&g1, b), "pending");
            assert!(g1.paid_pending_at.is_some(), "the price now paid covers the one still waiting");
            assert_eq!(booked(g.id).await, (1, 1000.0));
            let g2 = groups::start_members(&ctx, g.id, starting(vec![b], 1)).await.expect("second start").group;
            assert!(g2.members.iter().all(|m| m.status == "active"));
            assert!(g2.paid_pending_at.is_none(), "cleared once everyone has started");
            assert_eq!(booked(g.id).await, (1, 1000.0), "the group's price is taken once");
            let start_a = g2.members.iter().find(|m| m.member_id == a).unwrap().subscription_start_date;
            let start_b = g2.members.iter().find(|m| m.member_id == b).unwrap().subscription_start_date;
            assert_eq!((start_b - start_a).num_days(), 1, "each keeps their own start date");

            // Only this group's pending members can be started.
            assert!(groups::start_members(&ctx, g.id, starting(vec![a], 0)).await.is_err(), "already active");
            let other = register("Other", couple.id, false, ["0911000103", "0911000104"]).await;
            assert!(
                groups::start_members(&ctx, g.id, starting(vec![other.members[0].member_id], 0)).await.is_err(),
                "not in this group"
            );

            // Per person, not yet paid: each pays their own share when they start.
            let p = register("Pair", pair.id, false, ["0911000105", "0911000106"]).await;
            let (c, d) = (p.members[0].member_id, p.members[1].member_id);
            let p1 = groups::start_members(&ctx, p.id, starting(vec![c], 0)).await.expect("first share").group;
            assert!(p1.paid_pending_at.is_none(), "the one still waiting has not paid");
            assert_eq!(booked(p.id).await, (1, 500.0));
            groups::start_members(&ctx, p.id, starting(vec![d], 2)).await.expect("second share");
            assert_eq!(booked(p.id).await, (2, 1000.0));

            // Paid at registration: nobody is charged when they start.
            let paid = register("Paid pair", pair.id, true, ["0911000107", "0911000108"]).await;
            let before = booked(paid.id).await;
            assert_eq!(before, (2, 1000.0));
            let (e, f) = (paid.members[0].member_id, paid.members[1].member_id);
            let q1 = groups::start_members(&ctx, paid.id, starting(vec![e], 0)).await.expect("paid first").group;
            assert!(q1.paid_pending_at.is_some());
            let q2 = groups::start_members(&ctx, paid.id, starting(vec![f], 3)).await.expect("paid second").group;
            assert!(q2.paid_pending_at.is_none());
            assert_eq!(booked(paid.id).await, before, "a group that paid while pending is not charged again");
        });
    }

    /// A record's payment method, category and description can be put right; its
    /// amount and date never move, and a correction needs a reason.
    #[test]
    fn a_records_details_are_corrected_but_never_its_money() {
        use crate::service::financial::{
            correct_details, create_expense_category, create_income_category, create_payment_method,
            create_transaction, CorrectDetailsInput, CreateExpenseCategoryInput, CreateIncomeCategoryInput,
            CreatePaymentMethodInput, CreateTransactionInput,
        };

        block_on(async {
            let pool = memory_pool().await;
            MIGRATOR.run(&pool).await.expect("migrations should apply");
            let ctx = crate::repository::RepositoryContext { pool: pool.clone() };

            let method = |name: &str| CreatePaymentMethodInput { name: name.into(), description: None };
            let cash = create_payment_method(&ctx, method("Test cash")).await.unwrap();
            let mobile = create_payment_method(&ctx, method("Test mobile")).await.unwrap();
            let fees = create_income_category(&ctx, CreateIncomeCategoryInput { name: "Test fees".into(), description: None })
                .await
                .unwrap();
            let rent = create_expense_category(&ctx, CreateExpenseCategoryInput { name: "Test rent".into(), description: None })
                .await
                .unwrap();
            let when = chrono::Utc::now() - chrono::Duration::days(3);
            let tx = create_transaction(&ctx, CreateTransactionInput {
                transaction_type: "income".into(),
                amount: 750.0,
                transaction_date: when,
                description: "Monthly plan".into(),
                member_id: None,
                service_id: None,
                payment_method_id: Some(cash.id),
                income_category_id: None,
                payment_status: None,
                subscription_period_start: None,
                subscription_period_end: None,
                expense_category_id: None,
                vendor: None,
                receipt_url: None,
                notes: None,
                reference_transaction_id: None,
                original_amount: None,
                discount_amount: None,
                discount_id: None,
                discount_code: None,
                additional_service_id: None,
                usage_service_id: None,
            })
            .await
            .unwrap();
            let input = |reason: &str| CorrectDetailsInput {
                payment_method_id: Some(mobile.id),
                income_category_id: Some(fees.id),
                expense_category_id: None,
                description: Some("Monthly plan (Telebirr)".into()),
                vendor: None,
                reason: reason.into(),
            };

            assert!(correct_details(&ctx, tx.id, input("  ")).await.is_err(), "a reason is required");

            let (after, changes) = correct_details(&ctx, tx.id, input("Paid by mobile, entered as cash")).await.unwrap();
            assert_eq!(after.payment_method_id, Some(mobile.id));
            assert_eq!(after.income_category_id, Some(fees.id));
            assert_eq!(after.description, "Monthly plan (Telebirr)");
            assert_eq!(after.amount, 750.0, "the amount never changes here");
            assert_eq!(after.transaction_date, tx.transaction_date, "nor the date");
            assert!(changes.contains("payment method Test cash → Test mobile"), "{}", changes);

            assert!(
                correct_details(&ctx, tx.id, input("again")).await.is_err(),
                "a correction that changes nothing is refused"
            );
            let wrong_side = CorrectDetailsInput {
                payment_method_id: None,
                income_category_id: None,
                expense_category_id: Some(rent.id),
                description: None,
                vendor: None,
                reason: "test".into(),
            };
            assert!(
                correct_details(&ctx, tx.id, wrong_side).await.is_err(),
                "an expense category can't go on income"
            );
        });
    }

    /// Reverses a record the way the Finance page does.
    async fn reverse_by_hand(ctx: &crate::repository::RepositoryContext, id: i64, amount: f64) -> i64 {
        let of = crate::service::financial::get_transaction(ctx, id).await.unwrap();
        let kind = if of.transaction_type == "income" { "negative_return" } else { "positive_return" };
        let input = serde_json::json!({
            "transaction_type": kind, "amount": amount, "transaction_date": chrono::Utc::now(),
            "description": format!("{} of #{}: Recorded by mistake", if amount == of.amount { "Reversal" } else { "Partial reversal" }, id),
            "member_id": of.member_id, "payment_method_id": of.payment_method_id, "reference_transaction_id": id,
        });
        crate::service::financial::create_transaction(ctx, serde_json::from_value(input).unwrap()).await.unwrap().id
    }

    /// Undoing a reversal keeps all three records, nets out exactly, happens once, and
    /// does not count the income twice on the dashboard.
    #[test]
    fn a_mistaken_reversal_can_be_undone_once() {
        use crate::service::financial::{create_transaction, get_transaction, reversal_undo, undo_reversal};
        block_on(async {
            let pool = memory_pool().await;
            run_migrations(&pool).await.expect("migrations");
            let ctx = crate::repository::RepositoryContext { pool: pool.clone() };
            let (renewal,): (i64,) = sqlx::query_as("SELECT id FROM income_category WHERE name = 'Renewal'").fetch_one(&pool).await.unwrap();
            let record = |kind: &str, amount: f64| serde_json::from_value(serde_json::json!({
                "transaction_type": kind, "amount": amount, "transaction_date": chrono::Utc::now(), "description": "Monthly plan",
                "payment_method_id": 1, "income_category_id": if kind == "income" { Some(renewal) } else { None },
            })).unwrap();
            let net = || async {
                let (v,): (f64,) = sqlx::query_as(
                    "SELECT CAST(SUM(CASE WHEN transaction_type IN ('income', 'positive_return') THEN amount ELSE -amount END) AS REAL) FROM \"transaction\"",
                ).fetch_one(&pool).await.unwrap();
                v
            };

            let income = create_transaction(&ctx, record("income", 3000.0)).await.unwrap();
            let reversal = reverse_by_hand(&ctx, income.id, 3000.0).await;
            assert_eq!(net().await, 0.0);
            assert!(reversal_undo(&ctx, reversal).await.unwrap().can_undo);
            assert!(undo_reversal(&ctx, reversal, "  ").await.is_err(), "a reason is required");
            assert!(undo_reversal(&ctx, income.id, "x").await.is_err(), "an income is not a reversal");

            let undo = undo_reversal(&ctx, reversal, "Reversed by mistake").await.unwrap();
            let rev = get_transaction(&ctx, reversal).await.unwrap();
            assert_eq!((undo.transaction_type.as_str(), undo.amount), ("income", 3000.0));
            assert_eq!(undo.transaction_date, rev.transaction_date, "it cancels the reversal on the reversal's own day");
            assert_eq!(undo.income_category_id, Some(renewal));
            assert_eq!(undo.reference_transaction_id, Some(reversal));
            assert_eq!(net().await, 3000.0);
            let (kept,): (i64,) = sqlx::query_as("SELECT COUNT(*) FROM \"transaction\"").fetch_one(&pool).await.unwrap();
            assert_eq!(kept, 3, "nothing is erased");

            assert!(undo_reversal(&ctx, reversal, "again").await.is_err(), "it can't be put back twice");
            assert_eq!(reversal_undo(&ctx, reversal).await.unwrap().undone_by.map(|t| t.id), Some(undo.id));

            let today = chrono::Local::now().date_naive();
            let d = crate::service::dashboard::dashboard(&ctx, today, today).await.unwrap();
            assert_eq!(d["current"]["revenue"], 3000.0, "the income counts once");
            assert_eq!(d["current"]["renewals"], 1);

            // The re-booked income can itself be reversed, and that undone, like any other.
            let again = reverse_by_hand(&ctx, undo.id, 1000.0).await;
            assert_eq!(net().await, 2000.0);
            undo_reversal(&ctx, again, "Reversed by mistake").await.unwrap();
            assert_eq!(net().await, 3000.0);
            assert_eq!(crate::repository::plan_change::net_of_returns(&pool, income.id).await.unwrap(), Some(3000.0));

            // An expense works the same way.
            let expense = create_transaction(&ctx, record("expense", 500.0)).await.unwrap();
            let back = reverse_by_hand(&ctx, expense.id, 200.0).await;
            let undone = undo_reversal(&ctx, back, "Reversed by mistake").await.unwrap();
            assert_eq!((undone.transaction_type.as_str(), undone.amount), ("expense", 200.0));
            assert_eq!(net().await, 2500.0);

            // One that belongs to a stock report is left to Inventory.
            let sale = create_transaction(&ctx, record("income", 100.0)).await.unwrap();
            let returned = reverse_by_hand(&ctx, sale.id, 100.0).await;
            sqlx::query("UPDATE \"transaction\" SET stock_count_id = 1 WHERE id = ?").bind(sale.id).execute(&pool).await.unwrap();
            assert!(undo_reversal(&ctx, returned, "x").await.is_err());
        });
    }

    /// A member whose payment was reversed by mistake keeps the credit for it once that is
    /// undone, a cancelled renewal still gives all of it back, and an automatic refund
    /// can't be undone on its own.
    #[test]
    fn an_undone_reversal_keeps_what_the_member_paid() {
        use crate::service::financial::undo_reversal;
        block_on(async {
            let pool = memory_pool().await;
            run_migrations(&pool).await.expect("migrations");
            let ctx = crate::repository::RepositoryContext { pool: pool.clone() };
            let monthly = monthly_plan(&ctx).await;
            let premium = plan(&ctx, "Premium", 2000.0).await;
            let id = ten_days_in(&pool, &ctx, monthly).await;
            let (paid,): (i64,) = sqlx::query_as("SELECT id FROM \"transaction\" WHERE member_id = ? AND amount = 900")
                .bind(id).fetch_one(&pool).await.unwrap();
            let reversal = reverse_by_hand(&ctx, paid, 900.0).await;
            undo_reversal(&ctx, reversal, "Reversed by mistake").await.unwrap();
            let q = crate::service::plan_change::quote(&ctx, id, premium, None).await.unwrap();
            assert_eq!(q.paid_basis, 900.0, "the credit is what was paid, as before the mistake");

            let queued = crate::service::renewal::renew_ahead(&ctx, id, renew_input(monthly), None).await.unwrap();
            let payment = queued.plan.transaction_id.unwrap();
            let reversal = reverse_by_hand(&ctx, payment, 400.0).await;
            undo_reversal(&ctx, reversal, "Reversed by mistake").await.unwrap();
            crate::service::renewal::cancel_renewal(&ctx, id, "Moving away", None).await.unwrap();
            assert_eq!(crate::repository::plan_change::net_of_returns(&pool, payment).await.unwrap(), Some(0.0), "all of it goes back");

            let refunds: Vec<(i64,)> = sqlx::query_as("SELECT id FROM \"transaction\" WHERE description LIKE 'Refund:%'").fetch_all(&pool).await.unwrap();
            assert_eq!(refunds.len(), 2, "one for each record holding the money");
            assert!(undo_reversal(&ctx, refunds[0].0, "x").await.is_err(), "the renewal is gone, so its refund stays");
        });
    }

    /// Every table and every column survives export and import.
    ///
    /// The export reads the table list from the database itself, so this fails if a
    /// table is ever left out, and it compares whole rows column by column, so it
    /// fails if a value comes back different: a date, a BLOB, a NULL, a freeze.
    #[test]
    fn a_backup_carries_every_table_and_every_column() {
        use crate::service::import_export::{backup_tables, export_all, import_bundle, EXCLUDED_TABLES};

        block_on(async {
            let src = memory_pool().await;
            MIGRATOR.run(&src).await.expect("migrations");
            let ctx = crate::repository::RepositoryContext { pool: src.clone() };

            // A plan, a group of two members and a staff member with the kinds of
            // values that used to go missing.
            let plan = crate::service::service::create_service(&ctx, crate::service::service::CreateServiceInput {
                name: "Couple".into(), period: 30, price: 1000.0, category: "others".into(), color: None,
                description: None, max_usage_count: None, usage_type: "unlimited".into(), status: "active".into(),
                group_size: Some(2), group_pricing: Some("total".into()), group_open_ended: false,
            }).await.unwrap();
            let g = crate::service::member_group::create_group(&ctx, crate::service::member_group::CreateGroupInput {
                name: "Pair".into(), notes: None, service_id: plan.id, member_ids: vec![],
                new_members: vec![
                    crate::service::member_group::NewGroupPerson { full_name: "Abebe Kebede".into(), phone_number: "0911000001".into(), email: None },
                    crate::service::member_group::NewGroupPerson { full_name: "Sara Tadesse".into(), phone_number: "0911000002".into(), email: None },
                ],
                subscription_start_date: chrono::Utc::now(), registration_fee_amount: None, activate_now: true,
                record_payment: None,
                payment: crate::service::member_group::GroupPaymentInput { payment_method_id: None, discount_code: None },
            }).await.unwrap().group;
            let (a, b) = (g.members[0].member_id, g.members[1].member_id);

            let exec = |sql: String| {
                let pool = src.clone();
                async move { sqlx::query(&sql).execute(&pool).await.unwrap_or_else(|e| panic!("{}: {}", sql, e)); }
            };
            exec(format!("UPDATE member SET date_of_birth = '1990-05-01 00:00:00', gender = 'female', \
                          fingerprint_template = X'00FF10', frozen = 1, status = 'frozen', \
                          frozen_start_date = '2026-09-01 00:00:00', frozen_until_date = '2026-10-01 00:00:00', \
                          frozen_reason = 'travel', card_no = 'C-7', remark = 'VIP' WHERE id = {}", a)).await;
            exec(format!("INSERT INTO attendance (member_id, date) VALUES ({}, '2026-09-20 07:00:00')", a)).await;
            exec(format!("INSERT INTO freeze_history (member_id, kind, start_date, reason) VALUES ({}, 'membership', '2026-09-01 00:00:00', 'travel')", a)).await;
            exec(format!("INSERT INTO member_relation (member_id, related_member_id, relation) VALUES ({}, {}, 'spouse')", a.min(b), a.max(b))).await;
            exec(format!("INSERT INTO sms_message (member_id, phone_number, message) VALUES ({}, '0911000001', 'Hi')", a)).await;
            exec("INSERT INTO notification (title, message, type) VALUES ('t', 'm', 'info')".into()).await;
            exec("INSERT INTO audit_log (area, action, summary) VALUES ('member', 'create', 'x')".into()).await;
            exec("INSERT INTO staff (id, full_name, fingerprint_template, status) VALUES (3, 'Desk', X'0102', 'active')".into()).await;
            exec("UPDATE device_terminal SET enabled = 1, serial_number = 'SN1', comm_key = '42', last_seen_at = CURRENT_TIMESTAMP WHERE is_primary = 1".into()).await;
            exec(format!("INSERT INTO device_enrollment (terminal_id, subject_type, subject_id, device_pin, enroll_state) \
                          SELECT id, 'member', {a}, '{a}', 'enrolled' FROM device_terminal WHERE is_primary = 1")).await;
            exec("INSERT INTO device_credential (enrollment_id, method, finger_index, state, value, template_data) \
                  SELECT id, 'face', 0, 'enrolled', NULL, 'TEMPLATE==' FROM device_enrollment".into()).await;
            exec("INSERT INTO device_credential (enrollment_id, method, finger_index, state, value) \
                  SELECT id, 'card', 0, 'enrolled', '123456' FROM device_enrollment".into()).await;
            exec("INSERT INTO device_command (terminal_id, kind, payload) SELECT id, 'user_upsert', 'x' FROM device_terminal".into()).await;
            exec("INSERT INTO door_event_log (terminal_id, action, result) SELECT id, 'granted', 'ok' FROM device_terminal".into()).await;

            // Export, write and read back as a file would be, import elsewhere.
            let bundle = export_all(&ctx).await.expect("export");
            let tables = backup_tables(&src).await.unwrap();
            assert_eq!(
                bundle.tables.as_ref().unwrap().keys().cloned().collect::<Vec<_>>(),
                tables,
                "every table except the deliberate exclusions must be in the backup"
            );
            assert_eq!(
                EXCLUDED_TABLES,
                &["_sqlx_migrations", "current_actor", "device_command", "history_pause", "sync_deletion", "sync_event"]
            );
            let text = serde_json::to_string(&bundle).unwrap();
            let parsed: crate::service::import_export::ExportBundleV1 = serde_json::from_str(&text).unwrap();

            let dst = memory_pool().await;
            MIGRATOR.run(&dst).await.expect("migrations");
            let dctx = crate::repository::RepositoryContext { pool: dst.clone() };
            import_bundle(&dctx, parsed).await.expect("import");

            let after = export_all(&dctx).await.unwrap().tables.unwrap();
            let before = bundle.tables.unwrap();
            for (name, rows) in &before {
                let mut want = rows.clone();
                if name == "device_terminal" {
                    // The terminal comes back switched off and never seen.
                    for r in want.iter_mut() {
                        r.insert("enabled".into(), serde_json::json!(0));
                        r.insert("last_seen_at".into(), serde_json::Value::Null);
                        r.insert("last_error".into(), serde_json::Value::Null);
                    }
                }
                assert_eq!(&after[name], &want, "table '{}' did not survive the round trip", name);
            }
            for t in ["attendance", "freeze_history", "member_relation", "sms_message", "audit_log",
                      "device_enrollment", "device_credential", "door_event_log", "member_group"] {
                assert!(!before[t].is_empty(), "the scenario should put data in {}", t);
            }
            let (queued,): (i64,) = sqlx::query_as("SELECT COUNT(*) FROM device_command").fetch_one(&dst).await.unwrap();
            assert_eq!(queued, 0, "terminal instructions from the old computer must not replay");
            let blob: Vec<u8> = sqlx::query_scalar("SELECT fingerprint_template FROM member WHERE id = ?")
                .bind(a).fetch_one(&dst).await.unwrap();
            assert_eq!(blob, vec![0x00, 0xFF, 0x10], "binary data must come back as bytes");
        });
    }

    /// Relink all links device users to the records the app would have issued their
    /// IDs for, only when the names agree, and never sends the terminal anything.
    #[test]
    fn relink_all_rebuilds_links_without_touching_the_terminal() {
        block_on(async {
            let pool = memory_pool().await;
            MIGRATOR.run(&pool).await.expect("migrations");
            let ctx = crate::repository::RepositoryContext { pool: pool.clone() };
            let exec = |sql: &str| {
                let pool = pool.clone();
                let sql = sql.to_string();
                async move { sqlx::query(&sql).execute(&pool).await.unwrap_or_else(|e| panic!("{}: {}", sql, e)); }
            };
            exec("INSERT INTO service (id, name, period, price, category, usage_type, status) VALUES (1, 'M', 30, 100, 'others', 'unlimited', 'active')").await;
            for (id, name) in [(5, "Abebe Kebede"), (6, "Sara Tadesse"), (7, "Kidist Alemu")] {
                exec(&format!("INSERT INTO member (id, full_name, phone_number, subscription_start_date, subscription_end_date, subscription_status, status, service_id) \
                               VALUES ({}, '{}', '0911000000', '2026-09-01', '2026-10-01', 'active', 'active', 1)", id, name)).await;
            }
            exec("INSERT INTO staff (id, full_name, status) VALUES (2, 'Desk Person', 'active')").await;
            exec("UPDATE device_terminal SET enabled = 1 WHERE is_primary = 1").await;
            // Kidist is already linked to a different device user.
            exec("INSERT INTO device_enrollment (terminal_id, subject_type, subject_id, device_pin) SELECT id, 'member', 7, '700' FROM device_terminal").await;
            for (pin, name) in [("5", "abebe kebede"), ("6", "Someone Else"), ("7", "Kidist Alemu"), ("900000002", "Desk Person"), ("88", "Walk In"), ("700", "Kidist Alemu")] {
                exec(&format!("INSERT INTO device_roster (terminal_id, device_pin, device_name) SELECT id, '{}', '{}' FROM device_terminal", pin, name)).await;
            }
            exec("INSERT INTO device_roster_bio (terminal_id, device_pin, method, finger_index) SELECT id, '5', 'face', 0 FROM device_terminal").await;
            exec("INSERT INTO device_drift (terminal_id, kind, device_pin) SELECT id, 'unknown_on_device', '5' FROM device_terminal").await;

            assert!(
                crate::service::device_relink::relink_all(&ctx).await.is_err(),
                "Relink all is off until a manager turns it on"
            );
            crate::repository::settings::update_relink_enabled(&pool, true).await.unwrap();
            let r = crate::service::device_relink::relink_all(&ctx).await.expect("relink");
            let pins = |v: &Vec<crate::service::device_relink::RelinkItem>| {
                let mut p: Vec<String> = v.iter().map(|i| i.device_pin.clone()).collect();
                p.sort();
                p
            };
            assert_eq!(pins(&r.linked), vec!["5", "900000002"]);
            assert_eq!(pins(&r.name_mismatch), vec!["6"]);
            assert_eq!(pins(&r.no_record), vec!["88"]);
            assert_eq!(pins(&r.already_linked_elsewhere), vec!["7"]);

            let (face,): (i64,) = sqlx::query_as(
                "SELECT COUNT(*) FROM device_credential c JOIN device_enrollment e ON e.id = c.enrollment_id \
                  WHERE e.device_pin = '5' AND c.method = 'face' AND c.state = 'enrolled'",
            ).fetch_one(&pool).await.unwrap();
            assert_eq!(face, 1, "the face the terminal holds is shown as registered");
            let (open,): (i64,) = sqlx::query_as("SELECT COUNT(*) FROM device_drift WHERE state = 'open'").fetch_one(&pool).await.unwrap();
            assert_eq!(open, 0, "the finding for a linked user is closed");
            let (cmds,): (i64,) = sqlx::query_as("SELECT COUNT(*) FROM device_command").fetch_one(&pool).await.unwrap();
            assert_eq!(cmds, 0, "relinking must not send the terminal anything");

            // Pressing it again changes nothing.
            let again = crate::service::device_relink::relink_all(&ctx).await.expect("relink again");
            assert!(again.linked.is_empty());
            let (links,): (i64,) = sqlx::query_as("SELECT COUNT(*) FROM device_enrollment").fetch_one(&pool).await.unwrap();
            assert_eq!(links, 3);
        });
    }

    /// A backup written by an older build still imports, and now keeps the member and
    /// payment fields those files always contained but the import used to skip.
    #[test]
    fn an_old_version_1_backup_still_imports_with_its_extra_fields() {
        block_on(async {
            let pool = memory_pool().await;
            MIGRATOR.run(&pool).await.expect("migrations");
            let ctx = crate::repository::RepositoryContext { pool: pool.clone() };
            let t = "2026-09-01T00:00:00Z";
            let bundle: crate::service::import_export::ExportBundleV1 = serde_json::from_value(serde_json::json!({
                "version": 1,
                "services": [{ "id": 1, "name": "Monthly", "period": 30, "price": 1000.0, "category": "others",
                               "description": null, "max_usage_count": null, "usage_type": "unlimited", "status": "active" }],
                "members": [{
                    "id": 12, "full_name": "Abebe Kebede", "phone_number": "0911000001", "email": null,
                    "first_registered_at": t, "membership_tier": "silver", "profile_image_url": null,
                    "fingerprint_template": null, "subscription_start_date": t, "subscription_end_date": "2026-10-01T00:00:00Z",
                    "subscription_used_count": 0, "subscription_status": "active",
                    "frozen": 1, "frozen_start_date": "2026-09-10T00:00:00Z", "frozen_until_date": "2026-09-20T00:00:00Z",
                    "frozen_reason": "travel", "freeze_duration_requested": 10, "status": "frozen", "service_id": 1,
                    "goals": null, "blood_type": "O+", "age": 30, "height": "175", "telegram_username": "abebe",
                    "remark": "VIP", "objective": "strength", "created_at": t, "updated_at": t
                }],
                "transactions": [{
                    "id": 1, "transaction_type": "income", "amount": 900.0, "transaction_date": t,
                    "description": "Subscription", "member_id": 12, "service_id": 1, "payment_method_id": null,
                    "income_category_id": null, "payment_status": "paid", "subscription_period_start": null,
                    "subscription_period_end": null, "expense_category_id": null, "vendor": null, "receipt_url": null,
                    "notes": null, "reference_transaction_id": null, "original_amount": 1000.0, "discount_amount": 100.0,
                    "discount_id": null, "discount_code": "WELCOME", "additional_service_id": null, "usage_service_id": null,
                    "created_at": t, "updated_at": t
                }]
            })).expect("a version 1 file parses");

            crate::service::import_export::import_bundle(&ctx, bundle).await.expect("import");

            let (frozen, until, telegram, remark): (i64, Option<String>, Option<String>, Option<String>) = sqlx::query_as(
                "SELECT frozen, CAST(frozen_until_date AS TEXT), telegram_username, remark FROM member WHERE id = 12",
            ).fetch_one(&pool).await.unwrap();
            assert_eq!(frozen, 1, "the freeze must survive");
            assert!(until.is_some(), "and its end date");
            assert_eq!(telegram.as_deref(), Some("abebe"));
            assert_eq!(remark.as_deref(), Some("VIP"));
            let (code, off): (Option<String>, Option<f64>) =
                sqlx::query_as("SELECT discount_code, discount_amount FROM \"transaction\" WHERE id = 1")
                    .fetch_one(&pool).await.unwrap();
            assert_eq!(code.as_deref(), Some("WELCOME"));
            assert_eq!(off, Some(100.0));
        });
    }

    /// Updating must never cost a member their records.
    ///
    /// Fills a database as it stood before 0048 (the migration that rebuilds `member`)
    /// with a member and everything that hangs off one, then brings it up to date the
    /// way the app does. Every link must still point at the member and no row may be
    /// gone. Before `run_migrations` switched enforcement off, the rebuild cleared every
    /// payment's member and deleted attendance, add-ons and measurements.
    #[test]
    fn updating_keeps_every_record_linked_to_its_member() {
        block_on(async {
            let pool = memory_pool().await;
            let before_rebuild = sqlx::migrate::Migrator {
                migrations: std::borrow::Cow::Owned(
                    MIGRATOR.migrations.iter().filter(|m| m.version < 48).cloned().collect(),
                ),
                ignore_missing: false,
                locking: true,
            };
            before_rebuild.run(&pool).await.expect("migrations up to 0047");

            let exec = |sql: &'static str| {
                let pool = pool.clone();
                async move { sqlx::query(sql).execute(&pool).await.unwrap_or_else(|e| panic!("{}: {}", sql, e)); }
            };
            exec("INSERT INTO service (id, name, period, price, category, usage_type, status) \
                  VALUES (1, 'Monthly', 30, 1000, 'gym', 'unlimited', 'active')").await;
            exec("INSERT INTO member (id, full_name, phone_number, subscription_start_date, subscription_end_date, \
                  subscription_status, status, service_id) \
                  VALUES (7, 'Abebe Kebede', '0911000001', '2026-09-01', '2026-10-01', 'active', 'active', 1)").await;
            exec("INSERT INTO \"transaction\" (transaction_type, amount, transaction_date, description, member_id, service_id) \
                  VALUES ('income', 1000, '2026-09-01', 'Subscription payment for Monthly', 7, 1)").await;
            exec("INSERT INTO attendance (member_id, date) VALUES (7, '2026-09-02 07:00:00')").await;
            exec("INSERT INTO health_metric_history (member_id, measured_at, weight) VALUES (7, '2026-09-02', 70)").await;
            exec("INSERT INTO additional_service (id, name, category, price) VALUES (1, 'Sauna', 'spa', 200)").await;
            exec("INSERT INTO member_additional_subscription (member_id, additional_service_id, start_date, end_date) \
                  VALUES (7, 1, '2026-09-01', '2026-10-01')").await;
            exec("INSERT INTO sms_message (member_id, phone_number, message) VALUES (7, '0911000001', 'Hi')").await;

            let counts = || {
                let pool = pool.clone();
                async move {
                    let mut out = Vec::new();
                    for (table, col) in [
                        ("\"transaction\"", "member_id"),
                        ("attendance", "member_id"),
                        ("health_metric_history", "member_id"),
                        ("member_additional_subscription", "member_id"),
                        ("sms_message", "member_id"),
                    ] {
                        let (n,): (i64,) = sqlx::query_as(&format!("SELECT COUNT(*) FROM {} WHERE {} = 7", table, col))
                            .fetch_one(&pool)
                            .await
                            .unwrap();
                        out.push((table, n));
                    }
                    out
                }
            };
            let before = counts().await;
            assert!(before.iter().all(|(_, n)| *n == 1), "fixture should link one row per table: {:?}", before);

            run_migrations(&pool).await.expect("the rest of the migrations");

            assert_eq!(counts().await, before, "a record lost its member while updating");
            let (fk_on,): (i64,) = sqlx::query_as("PRAGMA foreign_keys").fetch_one(&pool).await.unwrap();
            assert_eq!(fk_on, 1, "enforcement must be back on once migrations are done");
        });
    }

    fn member_input(name: &str, phone: &str, service_id: i64, payment_method_id: Option<i64>) -> crate::service::member::CreateMemberInput {
        crate::service::member::CreateMemberInput {
            full_name: name.into(), service_id, phone_number: phone.into(), email: None,
            profile_image_url: None, fingerprint_template: None, status: Some("active".into()),
            subscription_start_date: Some(chrono::Utc::now()), payment_method_id,
            registration_fee_amount: Some(200.0), includes_trainer: None, trainer_add_on_amount: None,
            record_payment: None, goals: None, blood_type: None, age: None, height: None,
            telegram_username: None, remark: None, objective: None, heard_from: None, discount_code: None,
            prepaid: None,
        }
    }

    async fn monthly_plan(ctx: &crate::repository::RepositoryContext) -> i64 {
        crate::service::service::create_service(ctx, crate::service::service::CreateServiceInput {
            name: "Monthly".into(), period: 30, price: 1000.0, category: "gym".into(), color: None,
            description: None, max_usage_count: None, usage_type: "unlimited".into(), status: "active".into(),
            group_size: None, group_pricing: None, group_open_ended: false,
        }).await.unwrap().id
    }

    /// A registration whose payment cannot be recorded leaves nothing behind: no
    /// member, no half the payments, no plan period.
    #[test]
    fn a_registration_whose_payment_fails_is_undone() {
        block_on(async {
            let pool = memory_pool().await;
            run_migrations(&pool).await.expect("migrations");
            let ctx = crate::repository::RepositoryContext { pool: pool.clone() };
            let plan = monthly_plan(&ctx).await;

            // A payment method that does not exist: the payment's foreign key refuses it.
            let err = crate::service::member::create_member(&ctx, None, member_input("Abebe", "0911000001", plan, Some(999_999)))
                .await
                .expect_err("the registration must fail when its payment does");
            assert!(format!("{:?}", err).contains("nothing was changed"), "{:?}", err);

            for table in ["member", "\"transaction\"", "member_plan_history"] {
                let (n,): (i64,) = sqlx::query_as(&format!("SELECT COUNT(*) FROM {}", table)).fetch_one(&pool).await.unwrap();
                assert_eq!(n, 0, "{} should be empty after the undo", table);
            }

            // The same registration with a real method goes through, payments linked.
            let m = crate::service::member::create_member(&ctx, None, member_input("Abebe", "0911000001", plan, None))
                .await
                .expect("registration");
            let (linked,): (i64,) = sqlx::query_as("SELECT COUNT(*) FROM \"transaction\" WHERE member_id = ?")
                .bind(m.id).fetch_one(&pool).await.unwrap();
            assert_eq!(linked, 2, "the plan and the registration fee, both on the member");
            let history = crate::repository::plan_history::list_for_member(&pool, m.id).await.unwrap();
            assert_eq!(history.len(), 1);
            assert_eq!(history[0].amount_paid, Some(1000.0), "the period is linked to its payment");
        });
    }

    /// Renewing after a lapse adds a period; a renewal whose payment fails puts the
    /// member back exactly as they were.
    #[test]
    fn renewals_add_a_period_and_a_failed_one_is_undone() {
        block_on(async {
            let pool = memory_pool().await;
            run_migrations(&pool).await.expect("migrations");
            let ctx = crate::repository::RepositoryContext { pool: pool.clone() };
            let plan = monthly_plan(&ctx).await;
            let m = crate::service::member::create_member(&ctx, None, member_input("Sara", "0911000002", plan, None))
                .await
                .unwrap();
            crate::service::status::deactivate_member(&ctx, m.id, crate::service::status::DeactivateMemberInput { reason: "left".into() })
                .await
                .unwrap();
            let before = crate::repository::member::get_member_by_id(&pool, m.id).await.unwrap();

            let renew = |pm: Option<i64>| crate::service::status::ReactivateMemberInput {
                new_service_id: plan,
                subscription_start_date: chrono::Utc::now() + chrono::Duration::days(40),
                payment_method_id: pm,
                includes_trainer: None,
                trainer_add_on_amount: None,
                discount_code: None,
                prepaid: None,
            };
            crate::service::status::reactivate_member(&ctx, m.id, renew(Some(999_999)))
                .await
                .expect_err("a renewal whose payment fails must fail");
            let after = crate::repository::member::get_member_by_id(&pool, m.id).await.unwrap();
            assert_eq!(after.status, before.status, "status put back");
            assert_eq!(after.subscription_start_date, before.subscription_start_date, "period put back");
            assert_eq!(crate::repository::plan_history::list_for_member(&pool, m.id).await.unwrap().len(), 1);

            crate::service::status::reactivate_member(&ctx, m.id, renew(None)).await.expect("renewal");
            let history = crate::repository::plan_history::list_for_member(&pool, m.id).await.unwrap();
            assert_eq!(history.len(), 2, "the renewal is a second period");
            assert!(history[0].amount_paid.is_some(), "and it is linked to its payment");
        });
    }

    /// A group start whose payment cannot be recorded is undone whole: new people are
    /// not left registered, existing members and the group go back as they were.
    #[test]
    fn a_group_start_whose_payment_fails_is_undone() {
        use crate::service::member_group as mg;
        block_on(async {
            let pool = memory_pool().await;
            run_migrations(&pool).await.expect("migrations");
            let ctx = crate::repository::RepositoryContext { pool: pool.clone() };
            let plan = crate::service::service::create_service(&ctx, crate::service::service::CreateServiceInput {
                name: "Couple".into(), period: 30, price: 1000.0, category: "others".into(), color: None,
                description: None, max_usage_count: None, usage_type: "unlimited".into(), status: "active".into(),
                group_size: Some(2), group_pricing: Some("per_person".into()), group_open_ended: false,
            }).await.unwrap();
            let no_payment = || mg::GroupPaymentInput { payment_method_id: None, discount_code: None };
            let people = || vec![
                mg::NewGroupPerson { full_name: "Abebe Kebede".into(), phone_number: "0911000001".into(), email: None },
                mg::NewGroupPerson { full_name: "Sara Tadesse".into(), phone_number: "0911000002".into(), email: None },
            ];
            let count = |sql: &'static str| {
                let pool = pool.clone();
                async move { sqlx::query_as::<_, (i64,)>(sql).fetch_one(&pool).await.unwrap().0 }
            };

            // A payment method that does not exist is refused before anything changes.
            let err = mg::create_group(&ctx, mg::CreateGroupInput {
                name: "Pair".into(), notes: None, service_id: plan.id, member_ids: vec![], new_members: people(),
                subscription_start_date: chrono::Utc::now(), registration_fee_amount: Some(100.0), activate_now: true,
                record_payment: None,
                payment: mg::GroupPaymentInput { payment_method_id: Some(999_999), discount_code: None },
            }).await.err().expect("an unknown payment method must be refused");
            assert!(format!("{:?}", err).contains("nothing was changed"), "{:?}", err);
            assert_eq!(count("SELECT COUNT(*) FROM member").await, 0);

            // A group that starts fine, then a renewal whose payments the database refuses.
            let g = mg::create_group(&ctx, mg::CreateGroupInput {
                name: "Pair".into(), notes: None, service_id: plan.id, member_ids: vec![], new_members: people(),
                subscription_start_date: chrono::Utc::now(), registration_fee_amount: Some(100.0), activate_now: true,
                record_payment: None, payment: no_payment(),
            }).await.expect("group").group;
            let ids: Vec<i64> = g.members.iter().map(|m| m.member_id).collect();
            assert_eq!(count("SELECT COUNT(*) FROM \"transaction\"").await, 4, "two shares and two fees");
            assert_eq!(count("SELECT COUNT(*) FROM member_plan_history WHERE transaction_id IS NOT NULL").await, 2);
            sqlx::query("UPDATE member SET status = 'inactive'").execute(&pool).await.unwrap();
            let before: Vec<(i64, String, String)> = sqlx::query_as(
                "SELECT id, status, CAST(subscription_start_date AS TEXT) FROM member ORDER BY id",
            ).fetch_all(&pool).await.unwrap();
            let history_before = count("SELECT COUNT(*) FROM member_plan_history").await;

            sqlx::query("CREATE TRIGGER refuse BEFORE INSERT ON \"transaction\" BEGIN SELECT RAISE(ABORT, 'refused'); END")
                .execute(&pool).await.unwrap();
            mg::renew_group(&ctx, g.id, mg::RenewGroupInput {
                service_id: plan.id, member_ids: ids.clone(),
                subscription_start_date: chrono::Utc::now() + chrono::Duration::days(40), payment: no_payment(),
            }, None).await.err().expect("a renewal whose payment fails must fail");

            let after: Vec<(i64, String, String)> = sqlx::query_as(
                "SELECT id, status, CAST(subscription_start_date AS TEXT) FROM member ORDER BY id",
            ).fetch_all(&pool).await.unwrap();
            assert_eq!(after, before, "members put back exactly");
            assert_eq!(count("SELECT COUNT(*) FROM member_plan_history").await, history_before, "no period left behind");
            assert_eq!(count("SELECT COUNT(*) FROM member_group_member WHERE left_at IS NULL").await, 2, "group unchanged");

            // Creating a new group while payments fail leaves no one registered.
            let err = mg::create_group(&ctx, mg::CreateGroupInput {
                name: "Second".into(), notes: None, service_id: plan.id, member_ids: vec![],
                new_members: vec![
                    mg::NewGroupPerson { full_name: "Kebede Alemu".into(), phone_number: "0911000003".into(), email: None },
                    mg::NewGroupPerson { full_name: "Hana Girma".into(), phone_number: "0911000004".into(), email: None },
                ],
                subscription_start_date: chrono::Utc::now(), registration_fee_amount: None, activate_now: true,
                record_payment: None, payment: no_payment(),
            }).await;
            assert!(err.is_err());
            assert_eq!(count("SELECT COUNT(*) FROM member").await, 2, "the new people are removed again");
            assert_eq!(count("SELECT COUNT(*) FROM member_group").await, 1, "the new group is removed again");
        });
    }

    /// The finance cards and drop-in figures come from the database, whole: identical
    /// records are grouped and counted, filters apply, nothing is capped.
    #[test]
    fn totals_count_every_matching_record() {
        block_on(async {
            let pool = memory_pool().await;
            run_migrations(&pool).await.expect("migrations");
            for i in 0..1200 {
                let amount = if i % 2 == 0 { 100.0 } else { 250.0 };
                sqlx::query("INSERT INTO \"transaction\" (transaction_type, amount, transaction_date, description) VALUES ('income', ?, '2026-09-10', 'x')")
                    .bind(amount).execute(&pool).await.unwrap();
            }
            sqlx::query("INSERT INTO \"transaction\" (transaction_type, amount, transaction_date, description) VALUES ('expense', 40, '2026-09-10', 'y')")
                .execute(&pool).await.unwrap();
            let groups = crate::repository::financial::summarize_transactions(&pool, None, None, None, None, None, None, None, None)
                .await.unwrap();
            let income: f64 = groups.iter().filter(|g| g.transaction_type == "income").map(|g| g.amount * g.count as f64).sum();
            assert_eq!(income, 600.0 * 100.0 + 600.0 * 250.0);
            assert_eq!(groups.len(), 3, "grouped, not listed");
            let only_expense = crate::repository::financial::summarize_transactions(&pool, Some("expense"), None, None, None, None, None, None, None)
                .await.unwrap();
            assert_eq!(only_expense.len(), 1);

            sqlx::query("INSERT INTO usage_service (id, name, category, price) VALUES (1, 'Day pass', 'gym', 150)").execute(&pool).await.unwrap();
            for i in 0..350 {
                sqlx::query("INSERT INTO service_usage (usage_service_id, customer_type, customer_name, quantity, unit_price, total_amount, usage_date) \
                             VALUES (1, ?, ?, 1, 150, 150, '2026-09-10 10:00:00')")
                    .bind(if i < 300 { "walk_in" } else { "member" })
                    .bind(if i == 7 { "Liya Seyoum" } else { "Guest" })
                    .execute(&pool).await.unwrap();
            }
            let t = crate::repository::service_usage::totals_service_usages(&pool, None, None, None, None, None, None).await.unwrap();
            assert_eq!((t.count, t.walk_ins, t.members), (350, 300, 50));
            assert_eq!(t.revenue, 350.0 * 150.0);
            let found = crate::repository::service_usage::totals_service_usages(&pool, None, None, None, None, None, Some("liya")).await.unwrap();
            assert_eq!(found.count, 1, "search reaches every record");
            let page = crate::repository::service_usage::list_service_usages(&pool, None, None, None, None, None, Some("liya"), 100, 0).await.unwrap();
            assert_eq!(page.len(), 1);
        });
    }

    fn renew_input(service_id: i64) -> crate::service::renewal::RenewAheadInput {
        crate::service::renewal::RenewAheadInput {
            new_service_id: service_id,
            payment_method_id: None,
            includes_trainer: None,
            trainer_add_on_amount: None,
            discount_code: None,
            prepaid: None,
        }
    }

    /// A renewal paid ahead is booked the day it is taken, waits while the current
    /// period runs, and takes over exactly where that period ends.
    #[test]
    fn a_renewal_paid_ahead_starts_where_the_current_period_ends() {
        block_on(async {
            let pool = memory_pool().await;
            run_migrations(&pool).await.expect("migrations");
            let ctx = crate::repository::RepositoryContext { pool: pool.clone() };
            let plan = monthly_plan(&ctx).await;
            let m = crate::service::member::create_member(&ctx, None, member_input("Abebe", "0911000001", plan, None))
                .await
                .expect("registration");

            let queued = crate::service::renewal::renew_ahead(&ctx, m.id, renew_input(plan), Some("desk"))
                .await
                .expect("renew ahead");
            assert_eq!(queued.plan.amount_paid, Some(1000.0), "the renewal is booked now");
            assert_eq!(queued.expected_start, m.subscription_end_date);

            let again = crate::service::renewal::renew_ahead(&ctx, m.id, renew_input(plan), None).await;
            assert!(again.is_err(), "one renewal ahead at a time");
            let deactivate = crate::service::status::deactivate_member(
                &ctx,
                m.id,
                crate::service::status::DeactivateMemberInput { reason: String::new() },
            )
            .await;
            assert!(deactivate.is_err(), "a paid period cannot be dropped by deactivating");

            // Still on the first period: nothing about it moved.
            let still = crate::service::member::get_member_by_id(&ctx, m.id).await.unwrap();
            assert_eq!(still.subscription_end_date, m.subscription_end_date);

            // The first period runs out three days before anyone notices.
            let old_end = chrono::Utc::now() - chrono::Duration::days(3);
            sqlx::query("UPDATE member SET subscription_end_date = ?, subscription_used_count = 7 WHERE id = ?")
                .bind(old_end).bind(m.id).execute(&pool).await.unwrap();
            crate::service::status::check_single_member_status(&ctx, None, m.id).await.unwrap();

            let after = crate::service::member::get_member_by_id(&ctx, m.id).await.unwrap();
            assert_eq!(after.status, "active", "the renewal took over instead of a lapse");
            assert_eq!(after.subscription_start_date, old_end, "it starts where the last one ended");
            assert_eq!(after.subscription_end_date, old_end + chrono::Duration::days(30));
            assert_eq!(after.subscription_used_count, 0, "a fresh visit count");
            assert!(crate::service::renewal::get_queued_plan(&ctx, m.id).await.unwrap().is_none());

            let history = crate::repository::plan_history::list_for_member(&pool, m.id).await.unwrap();
            assert_eq!(history.len(), 2, "two periods on record");
            let renewed = history
                .iter()
                .find(|h| h.transaction_id == queued.plan.transaction_id)
                .expect("the new period is linked to its payment");
            assert_eq!(renewed.start_date, old_end);
            let (period_start,): (chrono::DateTime<chrono::Utc>,) =
                sqlx::query_as("SELECT subscription_period_start FROM \"transaction\" WHERE id = ?")
                    .bind(queued.plan.transaction_id.unwrap()).fetch_one(&pool).await.unwrap();
            assert_eq!(period_start, old_end, "the payment covers the dates it really did");
        });
    }

    /// Cancelling a renewal paid ahead gives the money back as a return against the
    /// payment, and leaves the reason on record.
    #[test]
    fn a_cancelled_renewal_is_refunded_against_its_payment() {
        block_on(async {
            let pool = memory_pool().await;
            run_migrations(&pool).await.expect("migrations");
            let ctx = crate::repository::RepositoryContext { pool: pool.clone() };
            let plan = monthly_plan(&ctx).await;
            let m = crate::service::member::create_member(&ctx, None, member_input("Abebe", "0911000001", plan, None))
                .await
                .expect("registration");
            let queued = crate::service::renewal::renew_ahead(&ctx, m.id, renew_input(plan), None).await.unwrap();

            assert!(crate::service::renewal::cancel_renewal(&ctx, m.id, "  ", None).await.is_err(), "a reason is required");
            crate::service::renewal::cancel_renewal(&ctx, m.id, "Moving away", Some("supervisor")).await.unwrap();

            let (refunded,): (f64,) = sqlx::query_as(
                "SELECT amount FROM \"transaction\" WHERE transaction_type = 'negative_return' AND reference_transaction_id = ?",
            )
            .bind(queued.plan.transaction_id.unwrap()).fetch_one(&pool).await.unwrap();
            assert_eq!(refunded, 1000.0);
            assert!(crate::service::renewal::get_queued_plan(&ctx, m.id).await.unwrap().is_none());
            let corrections = crate::repository::subscription_change::corrections_for_member(&pool, m.id).await.unwrap();
            assert_eq!(corrections.len(), 1);
            assert_eq!(corrections[0].reason, "Moving away");
            assert_eq!(corrections[0].corrected_by.as_deref(), Some("supervisor"));
        });
    }

    /// The server prices a discount itself: the amount sent from the screen plays no
    /// part, and a code that cannot be used is refused with nothing booked.
    #[test]
    fn discounts_are_priced_and_checked_by_the_server() {
        block_on(async {
            let pool = memory_pool().await;
            run_migrations(&pool).await.expect("migrations");
            let ctx = crate::repository::RepositoryContext { pool: pool.clone() };
            let plan = monthly_plan(&ctx).await;
            sqlx::query("INSERT INTO discount (code, name, discount_type, value) VALUES ('TEN', 'Ten off', 'percentage', 10)")
                .execute(&pool).await.unwrap();
            sqlx::query("INSERT INTO discount (code, name, discount_type, value, is_active) VALUES ('OLD', 'Retired', 'flat', 500, 0)")
                .execute(&pool).await.unwrap();

            let mut input = member_input("Abebe", "0911000001", plan, None);
            input.discount_code = Some("TEN".into());
            let m = crate::service::member::create_member(&ctx, None, input).await.expect("registration");
            let (paid, off): (f64, f64) = sqlx::query_as(
                "SELECT amount, discount_amount FROM \"transaction\" WHERE member_id = ? AND service_id IS NOT NULL",
            )
            .bind(m.id).fetch_one(&pool).await.unwrap();
            assert_eq!((paid, off), (900.0, 100.0), "10% of 1,000, worked out by the server");

            let mut retired = member_input("Sara", "0911000002", plan, None);
            retired.discount_code = Some("OLD".into());
            let err = crate::service::member::create_member(&ctx, None, retired).await.expect_err("a switched-off code is refused");
            assert!(format!("{:?}", err).contains("deactivated"), "{:?}", err);
            let (members,): (i64,) = sqlx::query_as("SELECT COUNT(*) FROM member").fetch_one(&pool).await.unwrap();
            assert_eq!(members, 1, "nothing was saved for the refused registration");

            let (used,): (i64,) = sqlx::query_as("SELECT times_used FROM discount WHERE code = 'TEN'").fetch_one(&pool).await.unwrap();
            assert_eq!(used, 1);
        });
    }

    /// A drop-in visit is priced from the service list, whatever the screen thinks,
    /// and its one discount lands on the biggest service and counts as one use.
    #[test]
    fn a_drop_in_visit_is_priced_by_the_server() {
        block_on(async {
            let pool = memory_pool().await;
            run_migrations(&pool).await.expect("migrations");
            let ctx = crate::repository::RepositoryContext { pool: pool.clone() };
            sqlx::query("INSERT INTO usage_service (id, name, category, price) VALUES (1, 'Sauna', 'spa', 100), (2, 'Massage', 'spa', 300)")
                .execute(&pool).await.unwrap();
            sqlx::query("INSERT INTO discount (code, name, discount_type, value) VALUES ('TEN', 'Ten off', 'percentage', 10)")
                .execute(&pool).await.unwrap();

            use crate::service::service_usage::{record_visit, RecordVisitInput, VisitItemInput};
            let input = |payment_method_id: Option<i64>| RecordVisitInput {
                items: vec![
                    VisitItemInput { usage_service_id: 1, quantity: Some(1) },
                    VisitItemInput { usage_service_id: 2, quantity: Some(1) },
                ],
                customer_type: "walk_in".into(),
                member_id: None,
                customer_name: Some("Guest".into()),
                customer_phone: None,
                payment_method_id,
                usage_date: None,
                notes: None,
                trainer_staff_id: None,
                trainer_name: None,
                discount_code: Some("TEN".into()),
            };

            // No method chosen: refused, not booked under a guessed one.
            record_visit(&ctx, input(None)).await.expect_err("a paid visit needs a payment method");
            let (nothing,): (i64,) = sqlx::query_as("SELECT COUNT(*) FROM \"transaction\"").fetch_one(&pool).await.unwrap();
            assert_eq!(nothing, 0);

            let (method,): (i64,) = sqlx::query_as("SELECT id FROM payment_method ORDER BY id LIMIT 1")
                .fetch_one(&pool).await.unwrap();
            let visit = record_visit(&ctx, input(Some(method))).await.expect("visit");
            let amounts: Vec<f64> = visit.iter().map(|u| u.total_amount).collect();
            assert_eq!(amounts, vec![100.0, 260.0], "10% of 400 comes off the massage");
            let (booked, discounted): (f64, i64) = sqlx::query_as(
                "SELECT CAST(SUM(amount) AS REAL), SUM(discount_id IS NOT NULL) FROM \"transaction\"",
            )
            .fetch_one(&pool).await.unwrap();
            assert_eq!((booked, discounted), (360.0, 1));
            let (used,): (i64,) = sqlx::query_as("SELECT times_used FROM discount").fetch_one(&pool).await.unwrap();
            assert_eq!(used, 1, "one visit, one use");
        });
    }

    async fn plan(ctx: &crate::repository::RepositoryContext, name: &str, price: f64) -> i64 {
        crate::service::service::create_service(ctx, crate::service::service::CreateServiceInput {
            name: name.into(), period: 30, price, category: "gym".into(), color: None,
            description: None, max_usage_count: None, usage_type: "unlimited".into(), status: "active".into(),
            group_size: None, group_pricing: None, group_open_ended: false,
        }).await.unwrap().id
    }

    /// A member ten days into a 30-day period they paid 900 for (1,000 less 10%).
    async fn ten_days_in(pool: &SqlitePool, ctx: &crate::repository::RepositoryContext, monthly: i64) -> i64 {
        sqlx::query("INSERT INTO discount (code, name, discount_type, value) VALUES ('TEN', 'Ten off', 'percentage', 10)")
            .execute(pool).await.unwrap();
        let mut input = member_input("Abebe", "0911000001", monthly, None);
        input.discount_code = Some("TEN".into());
        let m = crate::service::member::create_member(ctx, None, input).await.unwrap();
        let start = chrono::Utc::now() - chrono::Duration::days(10);
        let end = start + chrono::Duration::days(30);
        sqlx::query("UPDATE member SET subscription_start_date = ?, subscription_end_date = ? WHERE id = ?")
            .bind(start).bind(end).bind(m.id).execute(pool).await.unwrap();
        sqlx::query("UPDATE member_plan_history SET start_date = ?, end_date = ? WHERE member_id = ?")
            .bind(start).bind(end).bind(m.id).execute(pool).await.unwrap();
        m.id
    }

    fn change(to: i64, settlement: Option<&str>) -> crate::service::plan_change::ChangePlanInput {
        crate::service::plan_change::ChangePlanInput {
            new_service_id: to,
            payment_method_id: None,
            discount_code: None,
            settlement: settlement.map(String::from),
            start: None,
        }
    }

    /// An upgrade credits what was actually paid for the unused part, after the
    /// discount, and the member pays the difference.
    #[test]
    fn an_upgrade_pays_the_difference_after_credit_for_unused_days() {
        block_on(async {
            let pool = memory_pool().await;
            run_migrations(&pool).await.expect("migrations");
            let ctx = crate::repository::RepositoryContext { pool: pool.clone() };
            let monthly = monthly_plan(&ctx).await;
            let premium = plan(&ctx, "Premium", 2000.0).await;
            let id = ten_days_in(&pool, &ctx, monthly).await;

            let q = crate::service::plan_change::quote(&ctx, id, premium, None).await.unwrap();
            assert_eq!(q.paid_basis, 900.0, "credit is from what was paid, not the 1,000 list price");
            assert_eq!(q.basis_source, "payment");
            assert!((q.credit - 600.0).abs() < 0.1, "two thirds of 900: {}", q.credit);
            assert_eq!(q.kind, "upgrade");

            let r = crate::service::plan_change::change_plan(&ctx, id, change(premium, None), Some("desk")).await.unwrap();
            assert_eq!(r.settlement, "upgrade");
            assert!((r.amount_paid - 1400.0).abs() < 0.1, "{}", r.amount_paid);
            let (paid,): (f64,) = sqlx::query_as("SELECT amount FROM \"transaction\" WHERE id = ?")
                .bind(r.transaction_id.unwrap()).fetch_one(&pool).await.unwrap();
            assert_eq!(paid, r.amount_paid);

            let m = crate::service::member::get_member_by_id(&ctx, id).await.unwrap();
            assert_eq!(m.service_id, Some(premium));
            let history = crate::repository::plan_history::list_for_member(&pool, id).await.unwrap();
            assert_eq!(history.len(), 2, "the old period closed and the new one began");

            // A second change in the same period credits from the 2,000 the plan is
            // worth, not from the top-up alone.
            let back = crate::service::plan_change::quote(&ctx, id, monthly, None).await.unwrap();
            assert_eq!(back.basis_source, "plan change");
            assert_eq!(back.paid_basis, 2000.0);
        });
    }

    /// A downgrade follows the admin's policy: refused when off, otherwise settled as
    /// days or as a refund against the original payment.
    #[test]
    fn a_downgrade_follows_the_policy() {
        block_on(async {
            let pool = memory_pool().await;
            run_migrations(&pool).await.expect("migrations");
            let ctx = crate::repository::RepositoryContext { pool: pool.clone() };
            let monthly = monthly_plan(&ctx).await;
            let basic = plan(&ctx, "Basic", 300.0).await;
            let id = ten_days_in(&pool, &ctx, monthly).await;

            let off = crate::service::plan_change::change_plan(&ctx, id, change(basic, Some("refund")), None).await;
            assert!(format!("{:?}", off.unwrap_err()).contains("turned off"));

            crate::repository::plan_change::set_downgrade_mode(&pool, "choice").await.unwrap();
            let q = crate::service::plan_change::quote(&ctx, id, basic, None).await.unwrap();
            assert_eq!(q.kind, "downgrade");
            assert_eq!(q.settlements, vec!["days".to_string(), "refund".to_string()]);
            assert!((q.leftover - 300.0).abs() < 0.1);

            let r = crate::service::plan_change::change_plan(&ctx, id, change(basic, Some("refund")), None).await.unwrap();
            assert!((r.amount_refunded - 300.0).abs() < 0.1, "{}", r.amount_refunded);
            let (reference,): (Option<i64>,) =
                sqlx::query_as("SELECT reference_transaction_id FROM \"transaction\" WHERE id = ?")
                    .bind(r.refund_transaction_id.unwrap()).fetch_one(&pool).await.unwrap();
            assert!(reference.is_some(), "the refund is a return against the original payment");
        });
    }

    #[test]
    fn a_downgrade_can_be_taken_as_extra_days() {
        block_on(async {
            let pool = memory_pool().await;
            run_migrations(&pool).await.expect("migrations");
            let ctx = crate::repository::RepositoryContext { pool: pool.clone() };
            let monthly = monthly_plan(&ctx).await;
            let basic = plan(&ctx, "Basic", 300.0).await;
            let id = ten_days_in(&pool, &ctx, monthly).await;
            crate::repository::plan_change::set_downgrade_mode(&pool, "days").await.unwrap();

            let r = crate::service::plan_change::change_plan(&ctx, id, change(basic, None), None).await.unwrap();
            assert_eq!(r.settlement, "days");
            assert_eq!(r.extra_days, 30, "300 left at 10 a day");
            let m = crate::service::member::get_member_by_id(&ctx, id).await.unwrap();
            assert_eq!((m.subscription_end_date - m.subscription_start_date).num_days(), 60);
            let (txs,): (i64,) = sqlx::query_as("SELECT COUNT(*) FROM \"transaction\" WHERE member_id = ?")
                .bind(id).fetch_one(&pool).await.unwrap();
            assert_eq!(txs, 2, "no money moved: still just the registration's plan and fee");
        });
    }

    /// An upgrade from the original start re-prices the whole period: everything paid
    /// counts, the start stays, and the visits used carry over.
    #[test]
    fn an_upgrade_can_start_from_the_original_date() {
        block_on(async {
            let pool = memory_pool().await;
            run_migrations(&pool).await.expect("migrations");
            let ctx = crate::repository::RepositoryContext { pool: pool.clone() };
            let monthly = monthly_plan(&ctx).await;
            let premium = plan(&ctx, "Premium", 2000.0).await;
            let id = ten_days_in(&pool, &ctx, monthly).await;
            sqlx::query("UPDATE member SET subscription_used_count = 4 WHERE id = ?").bind(id).execute(&pool).await.unwrap();
            let before = crate::service::member::get_member_by_id(&ctx, id).await.unwrap();

            let q = crate::service::plan_change::quote(&ctx, id, premium, None).await.unwrap();
            let o = q.original.expect("offered for an upgrade");
            assert_eq!((o.credit, o.amount_due), (900.0, 1100.0), "all 900 paid counts");

            let mut input = change(premium, None);
            input.start = Some("original".into());
            let r = crate::service::plan_change::change_plan(&ctx, id, input, None).await.unwrap();
            assert_eq!(r.start_mode, "original");
            assert_eq!(r.amount_paid, 1100.0);

            let after = crate::service::member::get_member_by_id(&ctx, id).await.unwrap();
            assert_eq!(after.service_id, Some(premium));
            assert_eq!(after.subscription_start_date, before.subscription_start_date, "same start");
            assert_eq!(after.subscription_end_date, before.subscription_start_date + chrono::Duration::days(30));
            assert_eq!(after.subscription_used_count, 4, "visits used carry over");
            let history = crate::repository::plan_history::list_for_member(&pool, id).await.unwrap();
            assert_eq!(history.len(), 1, "the period on record became the new plan");
            assert_eq!(history[0].service_id, Some(premium));
        });
    }

    fn edit_input(m: &crate::service::member::MemberDto) -> crate::service::member::UpdateMemberInput {
        crate::service::member::UpdateMemberInput {
            full_name: m.full_name.clone(), service_id: None, phone_number: m.phone_number.clone(), email: None,
            profile_image_url: None, fingerprint_template: None, subscription_start_date: None,
            subscription_used_count: None, freeze_duration_requested: None, frozen_start_date: None,
            frozen_reason: None, goals: None, blood_type: None, age: None, height: None,
            telegram_username: None, remark: None, objective: None, heard_from: None, change_reason: Some("Fixing a mistake".into()),
        }
    }

    /// How a member heard about the gym is saved on registration, kept by edits that do
    /// not mention it, changed, and cleared.
    #[test]
    fn how_a_member_heard_about_the_gym_is_kept_changed_and_cleared() {
        block_on(async {
            let pool = memory_pool().await;
            run_migrations(&pool).await.expect("migrations");
            let ctx = crate::repository::RepositoryContext { pool: pool.clone() };
            let monthly = monthly_plan(&ctx).await;
            let mut input = member_input("Abebe", "0911000001", monthly, None);
            input.status = Some("pending".into());
            input.heard_from = Some(" TikTok ".into());
            let m = crate::service::member::create_member(&ctx, None, input).await.unwrap();
            assert_eq!(m.heard_from.as_deref(), Some("TikTok"));

            for (sent, kept) in [(None, Some("TikTok")), (Some("Instagram"), Some("Instagram")), (Some(""), None)] {
                let mut fix = edit_input(&m);
                fix.heard_from = sent.map(String::from);
                let after = crate::service::member::update_member(&ctx, None, m.id, fix).await.unwrap();
                assert_eq!(after.heard_from.as_deref(), kept, "after sending {:?}", sent);
                assert_eq!(after.full_name, "Abebe");
            }

            let mut unasked = member_input("Sara", "0911000002", monthly, None);
            unasked.status = Some("pending".into());
            let m = crate::service::member::create_member(&ctx, None, unasked).await.unwrap();
            assert_eq!(m.heard_from, None);
        });
    }

    /// A corrected period keeps what was paid for it, so a plan change after a
    /// correction still credits the money.
    #[test]
    fn a_corrected_period_keeps_its_credit() {
        block_on(async {
            let pool = memory_pool().await;
            run_migrations(&pool).await.expect("migrations");
            let ctx = crate::repository::RepositoryContext { pool: pool.clone() };
            let monthly = monthly_plan(&ctx).await;
            let silver = plan(&ctx, "Silver", 1000.0).await;
            let premium = plan(&ctx, "Premium", 2000.0).await;
            let id = ten_days_in(&pool, &ctx, monthly).await;

            // The plan was entered wrongly and is corrected to Silver; then the start.
            let m = crate::service::member::get_member_by_id(&ctx, id).await.unwrap();
            let mut fix = edit_input(&m);
            fix.service_id = Some(silver);
            crate::service::member::update_member(&ctx, None, id, fix).await.unwrap();
            let m = crate::service::member::get_member_by_id(&ctx, id).await.unwrap();
            let mut fix = edit_input(&m);
            fix.subscription_start_date = Some(m.subscription_start_date - chrono::Duration::days(1));
            crate::service::member::update_member(&ctx, None, id, fix).await.unwrap();

            let history = crate::repository::plan_history::list_for_member(&pool, id).await.unwrap();
            assert_eq!(history.len(), 1, "a correction fixes the period, it does not start another");
            let q = crate::service::plan_change::quote(&ctx, id, premium, None).await.unwrap();
            assert_eq!((q.paid_basis, q.basis_source.as_str()), (900.0, "payment"), "the 900 paid still counts");
            assert!(q.credit > 0.0);
        });
    }

    /// A period started by a plan change is worth the credit it brought plus the
    /// top-up, through a later correction of its start.
    #[test]
    fn a_plan_change_period_keeps_its_worth_through_a_correction() {
        block_on(async {
            let pool = memory_pool().await;
            run_migrations(&pool).await.expect("migrations");
            let ctx = crate::repository::RepositoryContext { pool: pool.clone() };
            let monthly = monthly_plan(&ctx).await;
            let premium = plan(&ctx, "Premium", 2000.0).await;
            let id = ten_days_in(&pool, &ctx, monthly).await;
            crate::service::plan_change::change_plan(&ctx, id, change(premium, None), None).await.unwrap();

            let m = crate::service::member::get_member_by_id(&ctx, id).await.unwrap();
            let mut fix = edit_input(&m);
            fix.subscription_start_date = Some(m.subscription_start_date - chrono::Duration::days(2));
            crate::service::member::update_member(&ctx, None, id, fix).await.unwrap();

            let q = crate::service::plan_change::quote(&ctx, id, monthly, None).await.unwrap();
            assert_eq!(q.basis_source, "plan change");
            assert!((q.paid_basis - 2000.0).abs() < 0.01, "credit + top-up: {}", q.paid_basis);
        });
    }

    /// Prospects narrow by added or joined date, plan and source, and the counts
    /// follow every filter but the status.
    #[test]
    fn prospects_filter_by_date_plan_and_source() {
        block_on(async {
            let pool = memory_pool().await;
            run_migrations(&pool).await.expect("migrations");
            let ctx = crate::repository::RepositoryContext { pool: pool.clone() };
            let plan = monthly_plan(&ctx).await;
            for (cloud_id, name, added, status, joined, service) in [
                (-1i64, "Desk September", "2026-09-10 09:00:00", "pending", None, Some(plan)),
                (5, "Web September", "2026-09-20 09:00:00", "converted", Some("2026-10-02 10:00:00"), None),
                (6, "Web August", "2026-08-15 09:00:00", "pending", None, Some(plan)),
            ] {
                sqlx::query("INSERT INTO potential_customer (cloud_id, full_name, phone_number, registered_at, status, converted_at, service_id)                              VALUES (?, ?, '0900', ?, ?, ?, ?)")
                    .bind(cloud_id).bind(name).bind(added).bind(status).bind(joined).bind(service)
                    .execute(&pool).await.unwrap();
            }
            use crate::repository::potential_customer::{list_potential_customers, LeadFilter};
            let at = |s: &str| chrono::DateTime::parse_from_rfc3339(s).unwrap().with_timezone(&chrono::Utc);
            let september = LeadFilter {
                from: Some(at("2026-09-01T00:00:00Z")),
                to: Some(at("2026-09-30T23:59:59Z")),
                ..Default::default()
            };
            let names = |rows: Vec<crate::repository::potential_customer::PotentialCustomerRecord>| {
                rows.into_iter().map(|r| r.full_name).collect::<Vec<_>>()
            };
            assert_eq!(names(list_potential_customers(&pool, &september, None, None).await.unwrap()), vec!["Web September", "Desk September"]);

            let joined_october = LeadFilter {
                date_field: Some("joined".into()),
                from: Some(at("2026-10-01T00:00:00Z")),
                ..Default::default()
            };
            assert_eq!(names(list_potential_customers(&pool, &joined_october, None, None).await.unwrap()), vec!["Web September"]);

            let desk_with_plan = LeadFilter { source: Some("local".into()), service_ids: Some(vec![plan]), ..Default::default() };
            assert_eq!(names(list_potential_customers(&pool, &desk_with_plan, None, None).await.unwrap()), vec!["Desk September"]);

            let mut waiting_in_september = september.clone();
            waiting_in_september.status = Some("pending".into());
            let c = crate::service::potential_customer::counts(&ctx, &waiting_in_september).await.unwrap();
            assert_eq!((c.all, c.pending, c.converted, c.matching), (2, 1, 1, 1));
        });
    }

    /// A correction that moves the start past the end of the paid period still fixes
    /// that period, so its payment and the credit come along.
    #[test]
    fn a_start_pushed_past_the_paid_period_keeps_its_payment() {
        block_on(async {
            let pool = memory_pool().await;
            run_migrations(&pool).await.expect("migrations");
            let ctx = crate::repository::RepositoryContext { pool: pool.clone() };
            let monthly = monthly_plan(&ctx).await;
            let premium = plan(&ctx, "Premium", 2000.0).await;
            let m = crate::service::member::create_member(&ctx, None, member_input("Abebe", "0911000001", monthly, None))
                .await
                .unwrap();

            let mut fix = edit_input(&m);
            fix.subscription_start_date = Some(m.subscription_start_date + chrono::Duration::days(60));
            crate::service::member::update_member(&ctx, None, m.id, fix).await.unwrap();

            let history = crate::repository::plan_history::list_for_member(&pool, m.id).await.unwrap();
            assert_eq!(history.len(), 1, "still the one paid period, moved");
            assert!(history[0].transaction_id.is_some());
            let q = crate::service::plan_change::quote(&ctx, m.id, premium, None).await.unwrap();
            assert_eq!((q.paid_basis, q.credit), (1000.0, 1000.0), "not started yet, so all of it is credit");
        });
    }

    /// Periods split by an older push still find the payment of the period they came
    /// from, but a free plan does not inherit an old payment.
    #[test]
    fn an_old_split_period_credits_the_payment_it_came_from() {
        block_on(async {
            let pool = memory_pool().await;
            run_migrations(&pool).await.expect("migrations");
            let ctx = crate::repository::RepositoryContext { pool: pool.clone() };
            let monthly = monthly_plan(&ctx).await;
            let premium = plan(&ctx, "Premium", 2000.0).await;
            let m = crate::service::member::create_member(&ctx, None, member_input("Abebe", "0911000001", monthly, None))
                .await
                .unwrap();
            // The split as the old rule left it: a second, unpaid period on the same plan.
            let start = m.subscription_start_date + chrono::Duration::days(60);
            let end = start + chrono::Duration::days(30);
            sqlx::query("INSERT INTO member_plan_history (member_id, service_id, service_name, start_date, end_date) VALUES (?, ?, 'Monthly', ?, ?)")
                .bind(m.id).bind(monthly).bind(start).bind(end).execute(&pool).await.unwrap();
            sqlx::query("UPDATE member SET subscription_start_date = ?, subscription_end_date = ? WHERE id = ?")
                .bind(start).bind(end).bind(m.id).execute(&pool).await.unwrap();

            let q = crate::service::plan_change::quote(&ctx, m.id, premium, None).await.unwrap();
            assert_eq!(q.paid_basis, 1000.0, "the payment of the period it was moved from");

            // On a free plan the same split is worth nothing.
            sqlx::query("UPDATE service SET price = 0 WHERE id = ?").bind(monthly).execute(&pool).await.unwrap();
            let q = crate::service::plan_change::quote(&ctx, m.id, premium, None).await.unwrap();
            assert_eq!(q.paid_basis, 0.0);
        });
    }

    /// Off-peak plans end to end: a schedule becomes one of the terminal's Time Rules,
    /// members on a plan using it are authorised against that rule instead of the
    /// always-open one, and changing or removing it reaches the terminal.
    #[test]
    fn off_peak_hours_reach_the_terminal() {
        use crate::service::access_schedule::{self as sched, AccessScheduleInput, Windows};
        block_on(async {
            let pool = memory_pool().await;
            MIGRATOR.run(&pool).await.expect("migrations should apply");
            let ctx = crate::repository::RepositoryContext { pool: pool.clone() };
            for sql in [
                // Migrations may seed a default terminal; this test wants its own.
                "DELETE FROM device_terminal",
                "INSERT INTO device_terminal (name, kind, enabled, is_primary) VALUES ('Door', 'senseface7a', 1, 1)",
                "INSERT INTO service (id, name, period, price, category, usage_type, status) \
                 VALUES (1, 'Off-peak monthly', 30, 600, 'gym', 'unlimited', 'active')",
                "INSERT INTO member (id, full_name, phone_number, subscription_start_date, subscription_end_date, \
                 subscription_status, status, service_id) \
                 VALUES (7, 'Abebe Kebede', '0911000001', datetime('now', '-5 days'), datetime('now', '+25 days'), \
                 'active', 'active', 1)",
            ] {
                sqlx::query(sql).execute(&pool).await.unwrap_or_else(|e| panic!("{}: {}", sql, e));
            }
            let weekdays = |start: u16, end: u16| -> Windows {
                (0..7).map(|d| if (1..=5).contains(&d) { vec![[start, end]] } else { vec![] }).collect()
            };
            let queued = |kind: &'static str| {
                let pool = pool.clone();
                async move {
                    sqlx::query_scalar::<_, String>(
                        "SELECT payload FROM device_command WHERE kind = ? AND state = 'queued' ORDER BY id",
                    )
                    .bind(kind)
                    .fetch_all(&pool)
                    .await
                    .unwrap()
                }
            };

            // A new schedule takes rule 2 and is written to the terminal.
            let off = sched::create(&ctx, AccessScheduleInput { name: "Off-peak".into(), windows: weekdays(360, 960) })
                .await
                .expect("create");
            assert_eq!(off.time_rule_id, 2);
            assert_eq!(off.summary, "Mon-Fri 06:00-16:00");
            let tz = queued("timezone_upsert").await;
            assert_eq!(tz.len(), 1);
            assert!(tz[0].contains("TimezoneId=2\t") && tz[0].contains(&format!("MonTime1={}", (600 << 16) | 1600)));

            // Before the plan uses it, the member gets the always-open rule.
            crate::service::device_sync::queue_subject_sync(&ctx, "member", 7).await.expect("sync");
            let auth = queued("user_authorize").await;
            assert!(auth.last().unwrap().contains("AuthorizeTimezoneId=1"), "{:?}", auth);

            // Putting the plan on the hours re-sends the member, now on rule 2.
            assert_eq!(sched::set_for_service(&ctx, 1, Some(off.id)).await.expect("assign"), 1);
            assert!(queued("user_authorize").await.last().unwrap().contains("AuthorizeTimezoneId=2"));
            // The old always-open grant is deleted first: an update only adds a grant,
            // and the terminal admits on any grant, so rule 1 would otherwise survive.
            let order: Vec<(String, String)> = sqlx::query_as(
                "SELECT kind, payload FROM device_command WHERE state = 'queued' \
                 AND kind IN ('user_unauthorize','user_authorize') ORDER BY id",
            )
            .fetch_all(&pool)
            .await
            .unwrap();
            // Every grant is preceded by the delete, including the latest one.
            assert!(order.len() >= 2 && order.len() % 2 == 0, "{:?}", order);
            for pair in order.chunks(2) {
                assert_eq!(pair[0], ("user_unauthorize".to_string(), "DATA DELETE userauthorize Pin=7".to_string()));
                assert_eq!(pair[1].0, "user_authorize");
            }
            assert!(order.last().unwrap().1.contains("AuthorizeTimezoneId=2"));
            // Re-sending the plan's people (for anyone sent before that fix) does the same.
            assert_eq!(sched::resend_members(&ctx, off.id).await.expect("resend"), 1);
            assert!(queued("user_unauthorize").await.len() >= 1);
            assert!(queued("user_authorize").await.last().unwrap().contains("AuthorizeTimezoneId=2"));
            assert_eq!(sched::time_rule_for_member(&pool, 7).await, Some(2));
            assert_eq!(
                sched::describe_for_member(&pool, 7).await.as_deref(),
                Some("Off-peak: Mon-Fri 06:00-16:00")
            );
            // Setting the same hours again sends nothing.
            assert_eq!(sched::set_for_service(&ctx, 1, Some(off.id)).await.unwrap(), 0);

            // In use, so it cannot be removed.
            assert!(sched::delete(&ctx, off.id).await.is_err());

            // New hours replace the write still waiting; only the newest is queued.
            let two_ranges: Windows = (0..7)
                .map(|d| if d == 1 { vec![[19 * 60, 21 * 60], [15 * 60, 17 * 60]] } else { vec![] })
                .collect();
            let off = sched::update(&ctx, off.id, AccessScheduleInput { name: "Off-peak".into(), windows: two_ranges })
                .await
                .expect("update");
            assert_eq!(off.summary, "Mon 15:00-17:00, 19:00-21:00");
            let tz = queued("timezone_upsert").await;
            assert_eq!(tz.len(), 1, "the older write is dropped: {:?}", tz);
            assert!(tz[0].contains(&format!("MonTime1={}", (1500 << 16) | 1700)));
            assert!(tz[0].contains(&format!("MonTime2={}", (1900 << 16) | 2100)));

            // The terminal's answer is recorded.
            sched::record_terminal_result(&pool, &tz[0], 0).await;
            assert!(sched::get(&ctx, off.id).await.unwrap().terminal_synced_at.is_some());
            sched::record_terminal_result(&pool, &tz[0], -1004).await;
            let s = sched::get(&ctx, off.id).await.unwrap();
            assert!(s.terminal_synced_at.is_none() && s.terminal_error.is_some());

            // A second schedule takes the next rule; four ranges a day are refused.
            let late = sched::create(&ctx, AccessScheduleInput { name: "Late".into(), windows: weekdays(1200, 1380) })
                .await
                .unwrap();
            assert_eq!(late.time_rule_id, 3);
            let too_many: Windows =
                (0..7).map(|d| if d == 2 { vec![[60, 120], [180, 240], [300, 360], [420, 480]] } else { vec![] }).collect();
            assert!(sched::create(&ctx, AccessScheduleInput { name: "X".into(), windows: too_many }).await.is_err());

            // Reconciliation writes every schedule again, for a reset terminal.
            crate::service::device_sync::reconcile_all(&ctx).await.expect("reconcile");
            let tz = queued("timezone_upsert").await;
            assert!(tz.iter().any(|p| p.contains("TimezoneId=2\t")) && tz.iter().any(|p| p.contains("TimezoneId=3\t")));

            // Back to any hour: the member returns to rule 1, and the hours can go,
            // their rule emptied on the terminal.
            assert_eq!(sched::set_for_service(&ctx, 1, None).await.unwrap(), 1);
            assert!(queued("user_authorize").await.last().unwrap().contains("AuthorizeTimezoneId=1"));
            assert_eq!(sched::time_rule_for_member(&pool, 7).await, None);
            sched::delete(&ctx, off.id).await.expect("delete unused");
            let tz = queued("timezone_upsert").await;
            let rule2: Vec<_> = tz.iter().filter(|p| p.contains("TimezoneId=2\t")).collect();
            assert_eq!(rule2.len(), 1);
            assert!(rule2[0].contains("MonTime1=0\tMonTime2=0"));
        });
    }
}
