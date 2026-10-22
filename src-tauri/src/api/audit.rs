use crate::api::error::{require_admin, ApiError};
use crate::service::audit;
use crate::service::ServiceContext;
use sqlx::Row;
use tauri::State;

/// How long entries are kept. The log answers "who changed this recently"; older
/// history lives in the records themselves (payments, freezes, attendance).
pub const RETENTION_DAYS: i64 = 30;

fn db(e: sqlx::Error) -> ApiError {
    ApiError::Database(e.to_string())
}

/// Deletes entries older than the retention window. Cheap (indexed on created_at);
/// run at startup and whenever the log is opened, so it never grows past a month.
pub async fn purge_old(pool: &sqlx::SqlitePool) -> Result<u64, sqlx::Error> {
    Ok(sqlx::query("DELETE FROM audit_log WHERE julianday(created_at) < julianday('now', ?)")
        .bind(format!("-{} days", RETENTION_DAYS))
        .execute(pool)
        .await?
        .rows_affected())
}

/// Appends the shared WHERE conditions. Every filter is optional.
fn push_filters<'a>(
    qb: &mut sqlx::QueryBuilder<'a, sqlx::Sqlite>,
    area: &'a Option<String>,
    action: &'a Option<String>,
    actor_user_id: Option<i64>,
    search: &'a Option<String>,
    from: &'a Option<String>,
    to: &'a Option<String>,
) {
    qb.push(" WHERE 1 = 1");
    if let Some(a) = area {
        qb.push(" AND area = ").push_bind(a.as_str());
    }
    if let Some(a) = action {
        qb.push(" AND action = ").push_bind(a.as_str());
    }
    if let Some(id) = actor_user_id {
        // -1 is "nobody signed in": failed sign-ins and background jobs.
        if id < 0 {
            qb.push(" AND actor_user_id IS NULL");
        } else {
            qb.push(" AND actor_user_id = ").push_bind(id);
        }
    }
    if let Some(s) = search {
        qb.push(" AND (summary LIKE ")
            .push_bind(s.as_str())
            .push(" OR actor_username LIKE ")
            .push_bind(s.as_str())
            .push(" OR detail LIKE ")
            .push_bind(s.as_str())
            .push(")");
    }
    if let Some(f) = from {
        qb.push(" AND julianday(created_at) >= julianday(").push_bind(f.as_str()).push(")");
    }
    if let Some(t) = to {
        qb.push(" AND julianday(created_at) < julianday(").push_bind(t.as_str()).push(", '+1 day')");
    }
}

fn clean(v: Option<String>) -> Option<String> {
    v.map(|s| s.trim().to_string()).filter(|s| !s.is_empty() && s != "all")
}

/// Reads the audit history, newest first.
///
/// Admin only, and guarded here rather than only in the UI: the whole point of the
/// log is that it records what people with access did, so who may read it has to be
/// decided somewhere they cannot reach.
#[tauri::command]
#[allow(clippy::too_many_arguments)]
pub async fn api_audit_log_list(
    svc: State<'_, ServiceContext>,
    area: Option<String>,
    action: Option<String>,
    actor_user_id: Option<i64>,
    search: Option<String>,
    from: Option<String>,
    to: Option<String>,
    limit: Option<i64>,
    offset: Option<i64>,
) -> Result<serde_json::Value, ApiError> {
    require_admin(&svc)?;
    let _ = purge_old(&svc.repo.pool).await;

    let limit = limit.unwrap_or(50).clamp(1, 500);
    let offset = offset.unwrap_or(0).max(0);
    let area = clean(area);
    let action = clean(action);
    let search = clean(search).map(|s| format!("%{}%", s));
    let from = clean(from);
    let to = clean(to);

    let mut qb = sqlx::QueryBuilder::<sqlx::Sqlite>::new(
        "SELECT id, actor_user_id, actor_username, actor_role, area, action, \
                entity_type, entity_id, summary, detail, CAST(created_at AS TEXT) FROM audit_log",
    );
    push_filters(&mut qb, &area, &action, actor_user_id, &search, &from, &to);
    qb.push(" ORDER BY created_at DESC, id DESC LIMIT ")
        .push_bind(limit)
        .push(" OFFSET ")
        .push_bind(offset);
    let rows = qb.build().fetch_all(&svc.repo.pool).await.map_err(db)?;

    let mut cq = sqlx::QueryBuilder::<sqlx::Sqlite>::new("SELECT COUNT(*) FROM audit_log");
    push_filters(&mut cq, &area, &action, actor_user_id, &search, &from, &to);
    let (total,): (i64,) = cq.build_query_as().fetch_one(&svc.repo.pool).await.map_err(db)?;

    let entries: Vec<serde_json::Value> = rows
        .iter()
        .map(|r| {
            serde_json::json!({
                "id": r.try_get::<i64, _>(0).unwrap_or(0),
                "actor_user_id": r.try_get::<Option<i64>, _>(1).ok().flatten(),
                "actor_username": r.try_get::<Option<String>, _>(2).ok().flatten(),
                "actor_role": r.try_get::<Option<String>, _>(3).ok().flatten(),
                "area": r.try_get::<String, _>(4).unwrap_or_default(),
                "action": r.try_get::<String, _>(5).unwrap_or_default(),
                "entity_type": r.try_get::<Option<String>, _>(6).ok().flatten(),
                "entity_id": r.try_get::<Option<i64>, _>(7).ok().flatten(),
                "summary": r.try_get::<String, _>(8).unwrap_or_default(),
                "detail": r.try_get::<Option<String>, _>(9).ok().flatten(),
                "created_at": r.try_get::<Option<String>, _>(10).ok().flatten().unwrap_or_default(),
            })
        })
        .collect();

    Ok(serde_json::json!({ "entries": entries, "total": total, "retention_days": RETENTION_DAYS }))
}

/// What the filters can offer: who has entries, in which areas, doing what, with
/// counts, over the retained window. One small grouped query each.
#[tauri::command]
pub async fn api_audit_log_facets(svc: State<'_, ServiceContext>) -> Result<serde_json::Value, ApiError> {
    require_admin(&svc)?;
    let actors: Vec<(Option<i64>, Option<String>, Option<String>, i64)> = sqlx::query_as(
        "SELECT actor_user_id, MAX(actor_username), MAX(actor_role), COUNT(*) FROM audit_log \
          GROUP BY actor_user_id ORDER BY COUNT(*) DESC",
    )
    .fetch_all(&svc.repo.pool)
    .await
    .map_err(db)?;
    let areas: Vec<(String, i64)> =
        sqlx::query_as("SELECT area, COUNT(*) FROM audit_log GROUP BY area ORDER BY COUNT(*) DESC")
            .fetch_all(&svc.repo.pool)
            .await
            .map_err(db)?;
    let actions: Vec<(String, i64)> =
        sqlx::query_as("SELECT action, COUNT(*) FROM audit_log GROUP BY action ORDER BY COUNT(*) DESC")
            .fetch_all(&svc.repo.pool)
            .await
            .map_err(db)?;

    Ok(serde_json::json!({
        "actors": actors.into_iter().map(|(id, name, role, count)| serde_json::json!({
            "user_id": id.unwrap_or(-1),
            "username": name.unwrap_or_else(|| "No one signed in".into()),
            "role": role,
            "count": count,
        })).collect::<Vec<_>>(),
        "areas": areas.into_iter().map(|(area, count)| serde_json::json!({ "area": area, "count": count })).collect::<Vec<_>>(),
        "actions": actions.into_iter().map(|(action, count)| serde_json::json!({ "action": action, "count": count })).collect::<Vec<_>>(),
    }))
}

/// Records a change made only on this computer (settings kept in the browser's
/// storage), so the log still says who switched a feature on or off.
#[tauri::command]
pub async fn api_audit_note(
    svc: State<'_, ServiceContext>,
    area: String,
    action: String,
    summary: String,
) -> Result<(), ApiError> {
    let summary: String = summary.chars().take(300).collect();
    audit::record(
        &svc,
        audit::Entry {
            // Only known areas; anything else is filed under settings.
            area: match area.as_str() {
                "addon" => audit::AREA_ADDON,
                "member" => audit::AREA_MEMBER,
                "staff" => audit::AREA_STAFF,
                "service" => audit::AREA_SERVICE,
                "device" => audit::AREA_DEVICE,
                "discount" => audit::AREA_DISCOUNT,
                _ => audit::AREA_SETTINGS,
            },
            action: if action == "status_change" { "status_change" } else { "update" },
            entity_type: Some("local_setting"),
            entity_id: None,
            summary,
            detail: None,
        },
    )
    .await;
    Ok(())
}
