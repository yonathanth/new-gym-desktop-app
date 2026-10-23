use tauri::State;

use crate::api::error::ApiError;
use crate::service::discount::{
    self as service, CalculateDiscountResult, CreateDiscountInput, DiscountDto,
    UpdateDiscountInput,
};
use crate::service::ServiceContext;
use crate::service::audit;

#[tauri::command]
pub async fn api_discount_list(
    svc: State<'_, ServiceContext>,
) -> Result<Vec<DiscountDto>, ApiError> {
    service::list_discounts(&svc.repo)
        .await
        .map_err(ApiError::from)
}

#[tauri::command]
pub async fn api_discount_get_by_id(
    svc: State<'_, ServiceContext>,
    id: i64,
) -> Result<DiscountDto, ApiError> {
    service::get_discount_by_id(&svc.repo, id)
        .await
        .map_err(ApiError::from)
}

#[tauri::command]
pub async fn api_discount_get_by_code(
    svc: State<'_, ServiceContext>,
    code: String,
) -> Result<Option<DiscountDto>, ApiError> {
    service::get_discount_by_code(&svc.repo, &code)
        .await
        .map_err(ApiError::from)
}

#[tauri::command]
pub async fn api_discount_create(
    svc: State<'_, ServiceContext>,
    input: CreateDiscountInput,
) -> Result<DiscountDto, ApiError> {
    // Prices and discounts are set by supervisors and managers only.
    crate::api::error::require_staff_manager(&svc)?;
    let d = service::create_discount(&svc.repo, input)
        .await
        .map_err(ApiError::from)?;
    audit::log(&svc, audit::AREA_DISCOUNT, "create", "discount", d.id, format!("Created discount {} ({})", d.code, describe(&d))).await;
    Ok(d)
}

/// "10%" or "200 ETB", for audit lines.
fn describe(d: &DiscountDto) -> String {
    if d.discount_type == "percentage" {
        format!("{}%", d.value)
    } else {
        format!("{} ETB", d.value)
    }
}

#[tauri::command]
pub async fn api_discount_update(
    svc: State<'_, ServiceContext>,
    id: i64,
    input: UpdateDiscountInput,
) -> Result<DiscountDto, ApiError> {
    // Prices and discounts are set by supervisors and managers only.
    crate::api::error::require_staff_manager(&svc)?;
    let before = service::get_discount_by_id(&svc.repo, id).await.ok();
    let d = service::update_discount(&svc.repo, id, input)
        .await
        .map_err(ApiError::from)?;
    let snap = |x: &DiscountDto| {
        serde_json::json!({
            "code": x.code, "name": x.name, "amount": describe(x), "active": x.is_active,
            "start": x.start_date, "end": x.end_date, "max_uses": x.max_uses,
        })
    };
    let toggled = before.as_ref().map(|b| b.is_active != d.is_active).unwrap_or(false);
    audit::record(
        &svc,
        audit::Entry {
            area: audit::AREA_DISCOUNT,
            action: if toggled { "status_change" } else { "update" },
            entity_type: Some("discount"),
            entity_id: Some(id),
            summary: if toggled {
                format!("{} discount {}", if d.is_active { "Enabled" } else { "Paused" }, d.code)
            } else {
                format!("Edited discount {}", d.code)
            },
            detail: before.as_ref().and_then(|b| audit::diff(&snap(b), &snap(&d))),
        },
    )
    .await;
    Ok(d)
}

#[tauri::command]
pub async fn api_discount_delete(
    svc: State<'_, ServiceContext>,
    id: i64,
) -> Result<bool, ApiError> {
    // Prices and discounts are set by supervisors and managers only.
    crate::api::error::require_staff_manager(&svc)?;
    let code = service::get_discount_by_id(&svc.repo, id).await.map(|d| d.code).unwrap_or_default();
    let deleted = service::delete_discount(&svc.repo, id)
        .await
        .map_err(ApiError::from)?;
    audit::log(&svc, audit::AREA_DISCOUNT, "delete", "discount", id, format!("Deleted discount {}", code)).await;
    Ok(deleted)
}

#[tauri::command]
pub async fn api_discount_get_for_target(
    svc: State<'_, ServiceContext>,
    target_type: String,
    target_id: i64,
) -> Result<Vec<DiscountDto>, ApiError> {
    service::get_active_discounts_for_target(&svc.repo, &target_type, target_id)
        .await
        .map_err(ApiError::from)
}

#[tauri::command]
pub async fn api_discount_calculate(
    svc: State<'_, ServiceContext>,
    code: String,
    target_type: Option<String>,
    target_id: Option<i64>,
    original_amount: f64,
) -> Result<CalculateDiscountResult, ApiError> {
    service::calculate_discount(
        &svc.repo,
        &code,
        target_type.as_deref(),
        target_id,
        original_amount,
    )
    .await
    .map_err(ApiError::from)
}

/// Who has used a discount, for the discount's Usage view.
///
/// Built from the income transactions that carry the discount (by id, or by code for
/// sales recorded before ids were stored), leaving out cancelled and refunded ones.
/// Returns the summary over every use plus one page of people, most frequent first.
/// Sales without a member (walk-in drop-ins) are grouped into a single row.
#[tauri::command]
pub async fn api_discount_usage(
    svc: State<'_, ServiceContext>,
    id: i64,
    limit: Option<i64>,
    offset: Option<i64>,
) -> Result<serde_json::Value, ApiError> {
    use sqlx::Row;
    let db = |e: sqlx::Error| ApiError::Database(e.to_string());
    let limit = limit.unwrap_or(20).clamp(1, 200);
    let offset = offset.unwrap_or(0).max(0);

    let code: Option<(String,)> = sqlx::query_as("SELECT code FROM discount WHERE id = ?")
        .bind(id)
        .fetch_optional(&svc.repo.pool)
        .await
        .map_err(db)?;
    let Some((code,)) = code else {
        return Err(ApiError::NotFound);
    };

    // The same set of transactions feeds the summary and the list.
    const USES: &str = "FROM finance_transaction t LEFT JOIN member m ON m.id = t.member_id \
        WHERE t.transaction_type = 'income' \
          AND COALESCE(t.payment_status, 'paid') NOT IN ('cancelled', 'refunded') \
          AND (t.discount_id = ?1 OR (t.discount_id IS NULL AND t.discount_code = ?2 COLLATE NOCASE))";

    let summary = sqlx::query(&format!(
        "SELECT COUNT(*), COUNT(DISTINCT t.member_id), \
                CAST(COALESCE(SUM(t.discount_amount), 0) AS REAL), \
                SUM(CASE WHEN t.member_id IS NULL THEN 1 ELSE 0 END) {}",
        USES
    ))
    .bind(id)
    .bind(&code)
    .fetch_one(&svc.repo.pool)
    .await
    .map_err(db)?;
    // `try_get`, never `get`: a decode mismatch must come back as a value, not panic
    // and take the whole request down with it.
    let total_uses: i64 = summary.try_get(0).unwrap_or(0);
    let unique_members: i64 = summary.try_get(1).unwrap_or(0);
    let total_discounted: f64 = summary.try_get::<Option<f64>, _>(2).ok().flatten().unwrap_or(0.0);
    let walk_in_uses: i64 = summary.try_get::<Option<i64>, _>(3).ok().flatten().unwrap_or(0);

    let (people_count,): (i64,) = sqlx::query_as(&format!(
        "SELECT COUNT(*) FROM (SELECT 1 {} GROUP BY t.member_id)",
        USES
    ))
    .bind(id)
    .bind(&code)
    .fetch_one(&svc.repo.pool)
    .await
    .map_err(db)?;

    let rows = sqlx::query(&format!(
        "SELECT t.member_id, m.full_name, m.phone_number, COUNT(*) AS uses, \
                CAST(COALESCE(SUM(t.discount_amount), 0) AS REAL) AS discounted, \
                CAST(MAX(t.transaction_date) AS TEXT) AS last_used \
           {} \
          GROUP BY t.member_id \
          ORDER BY uses DESC, discounted DESC \
          LIMIT ?3 OFFSET ?4",
        USES
    ))
    .bind(id)
    .bind(&code)
    .bind(limit)
    .bind(offset)
    .fetch_all(&svc.repo.pool)
    .await
    .map_err(db)?;

    let people: Vec<serde_json::Value> = rows
        .iter()
        .map(|r| {
            let member_id: Option<i64> = r.try_get(0).ok().flatten();
            serde_json::json!({
                "member_id": member_id,
                "full_name": r.try_get::<Option<String>, _>(1).ok().flatten()
                    .unwrap_or_else(|| if member_id.is_some() { "Deleted member".into() } else { "Walk-in customers".into() }),
                "phone_number": r.try_get::<Option<String>, _>(2).ok().flatten(),
                "uses": r.try_get::<i64, _>(3).unwrap_or(0),
                "total_discounted": r.try_get::<Option<f64>, _>(4).ok().flatten().unwrap_or(0.0),
                "last_used_at": r.try_get::<Option<String>, _>(5).ok().flatten(),
            })
        })
        .collect();

    Ok(serde_json::json!({
        "code": code,
        "total_uses": total_uses,
        "unique_members": unique_members,
        "walk_in_uses": walk_in_uses,
        "total_discounted": total_discounted,
        "people_count": people_count,
        "people": people,
    }))
}
