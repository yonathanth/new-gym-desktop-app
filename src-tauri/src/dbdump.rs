//! TEMPORARY diagnostic. Reads the live database read-only to inspect device state.
#[cfg(test)]
mod tests {
    use sqlx::sqlite::SqliteConnectOptions;
    use sqlx::{Row, SqlitePool};
    use std::str::FromStr;

    #[test]
    #[ignore]
    fn dump_device_state() {
        let rt = tokio::runtime::Runtime::new().unwrap();
        rt.block_on(async {
            let local = std::env::var("LOCALAPPDATA").expect("LOCALAPPDATA");
            let path = format!("{}/com.shalops.gym-system/data/database.sqlite3", local.replace(char::from(92), "/"));
            let opts = SqliteConnectOptions::from_str("sqlite://")
                .unwrap()
                .filename(&path)
                .read_only(true);
            let pool = SqlitePool::connect_with(opts).await.expect("open db");

            println!("\n=== TERMINAL ===");
            for r in sqlx::query("SELECT id,name,kind,enabled,serial_number,push_server_port FROM device_terminal")
                .fetch_all(&pool).await.unwrap() {
                println!("id={} name={} kind={} enabled={} sn={:?} port={}",
                    r.get::<i64,_>(0), r.get::<String,_>(1), r.get::<String,_>(2),
                    r.get::<i64,_>(3), r.get::<Option<String>,_>(4), r.get::<i64,_>(5));
            }

            println!("\n=== ENROLLMENTS ===");
            for r in sqlx::query("SELECT id,subject_type,subject_id,device_pin,enroll_state,last_pushed_at FROM device_enrollment")
                .fetch_all(&pool).await.unwrap() {
                println!("id={} {} #{} pin={} state={} pushed={:?}",
                    r.get::<i64,_>(0), r.get::<String,_>(1), r.get::<i64,_>(2),
                    r.get::<String,_>(3), r.get::<String,_>(4), r.get::<Option<String>,_>(5));
            }

            println!("\n=== CREDENTIALS ===");
            for r in sqlx::query("SELECT id,enrollment_id,method,finger_index,state FROM device_credential")
                .fetch_all(&pool).await.unwrap() {
                println!("id={} enr={} method={} idx={} state={}",
                    r.get::<i64,_>(0), r.get::<i64,_>(1), r.get::<String,_>(2),
                    r.get::<i64,_>(3), r.get::<String,_>(4));
            }

            println!("\n=== LAST 40 COMMANDS ===");
            for r in sqlx::query("SELECT id,kind,state,return_code,substr(payload,1,110) FROM device_command ORDER BY id DESC LIMIT 40")
                .fetch_all(&pool).await.unwrap() {
                println!("#{} {} state={} rc={:?} | {}",
                    r.get::<i64,_>(0), r.get::<String,_>(1), r.get::<String,_>(2),
                    r.get::<Option<i64>,_>(3), r.get::<String,_>(4));
            }
        });
    }
}

/// TEMPORARY diagnostic: runs a real export against the live database.
///
/// Reproduces "Database error" with the actual sqlx message, which the error type
/// used to discard. Run with:
///   cargo test --lib try_live_export -- --ignored --nocapture
#[cfg(test)]
mod export_probe {
    use sqlx::sqlite::SqliteConnectOptions;
    use sqlx::SqlitePool;
    use std::str::FromStr;

    #[test]
    #[ignore]
    fn try_live_export() {
        let rt = tokio::runtime::Runtime::new().unwrap();
        rt.block_on(async {
            let local = std::env::var("LOCALAPPDATA").expect("LOCALAPPDATA");
            let path = format!(
                "{}/com.shalops.gym-system/data/database.sqlite3",
                local.replace(char::from(92), "/")
            );
            let opts = SqliteConnectOptions::from_str("sqlite://")
                .unwrap()
                .filename(&path)
                .read_only(true);
            let pool = SqlitePool::connect_with(opts).await.expect("open db");
            let repo = crate::repository::RepositoryContext { pool };

            match crate::service::import_export::export_all(&repo).await {
                Ok(bundle) => {
                    println!("EXPORT OK");
                    println!("  members      : {}", bundle.members.len());
                    println!("  services     : {}", bundle.services.len());
                    if let Some(t) = &bundle.tables {
                        for (name, rows) in t {
                            println!("  {:<22}: {}", name, rows.len());
                        }
                    }
                    let json = serde_json::to_string(&bundle).expect("serialise");
                    println!("  json bytes   : {}", json.len());
                }
                Err(e) => println!("EXPORT FAILED: {}", e),
            }
        });
    }
}
