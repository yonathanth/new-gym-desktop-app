use serde::Deserialize;
use tauri::State;

use crate::service::member::{
    create_member, delete_member, get_member_by_id, list_members, update_member, get_member_counts,
    CreateMemberInput, MemberDto, MemberError, MemberListParams, PaginatedMemberListDto, UpdateMemberInput, MemberCountsDto,
};
use crate::service::ServiceContext;
use crate::service::audit;
use super::error::ApiError;

#[derive(Debug, Deserialize)]
pub struct ListMemberParams {
    pub search: Option<String>,
    pub service_filter: Option<i64>,
    pub status_filter: Option<String>,
    #[serde(default)]
    pub filter: Option<crate::repository::member::MemberFilter>,
    pub sort_by: Option<String>,
    pub sort_order: Option<String>,
    pub limit: Option<i64>,
    pub offset: Option<i64>,
}

impl From<MemberError> for ApiError {
    fn from(e: MemberError) -> Self {
        match e {
            MemberError::Validation(msg) => ApiError::Validation(msg),
            MemberError::NotFound => ApiError::NotFound,
            MemberError::Conflict(msg) => ApiError::Conflict(msg),
            MemberError::Database => ApiError::Database("Database error".to_string()),
        }
    }
}

#[tauri::command]
pub async fn api_member_create(
    app: tauri::AppHandle,
    svc: State<'_, ServiceContext>,
    input: CreateMemberInput,
) -> Result<MemberDto, ApiError> {
    crate::api::error::require_perm(&svc, "members.create")?;
    crate::api::service::require_sponsored_assign(&svc, crate::service::sponsored::Kind::Plan, input.service_id).await?;
    let created = create_member(&svc.repo, Some(&app), input)
        .await
        .map_err(ApiError::from)?;
    audit::log(
        &svc,
        audit::AREA_MEMBER,
        "create",
        "member",
        created.id,
        format!(
            "Registered {} (#{}) as {}, starting {}",
            created.full_name, created.id, created.status,
            created.subscription_start_date.date_naive()
        ),
    )
    .await;
    Ok(created)
}

#[tauri::command]
pub async fn api_member_list(
    svc: State<'_, ServiceContext>,
    params: Option<ListMemberParams>,
) -> Result<PaginatedMemberListDto, ApiError> {
    let params = params.unwrap_or(ListMemberParams {
        search: None,
        service_filter: None,
        status_filter: None,
        filter: None,
        sort_by: None,
        sort_order: None,
        limit: None,
        offset: None,
    });
    
    list_members(
        &svc.repo,
        MemberListParams {
            search: params.search,
            service_filter: params.service_filter,
            status_filter: params.status_filter,
            filter: params.filter,
            sort_by: params.sort_by,
            sort_order: params.sort_order,
            limit: params.limit,
            offset: params.offset,
        },
    )
    .await
    .map_err(ApiError::from)
}

#[tauri::command]
pub async fn api_member_counts(
    svc: State<'_, ServiceContext>,
) -> Result<MemberCountsDto, ApiError> {
    crate::api::error::require_perm(&svc, "members.stats.view")?;
    get_member_counts(&svc.repo).await.map_err(ApiError::from)
}

#[tauri::command]
pub async fn api_member_get_by_id(
    svc: State<'_, ServiceContext>,
    id: i64,
) -> Result<MemberDto, ApiError> {
    get_member_by_id(&svc.repo, id).await.map_err(ApiError::from)
}

#[tauri::command]
pub async fn api_member_update(
    app: tauri::AppHandle,
    svc: State<'_, ServiceContext>,
    id: i64,
    mut input: UpdateMemberInput,
) -> Result<MemberDto, ApiError> {
    crate::api::error::require_perm(&svc, "members.edit")?;
    // Read first so the entry can say what moved. A start date shifted back a month
    // is the change that matters here, and it looks identical to a fixed spelling
    // unless the old value is captured before it is gone.
    // Required, not best-effort: without it the checks below could not run.
    let before = Some(get_member_by_id(&svc.repo, id).await.map_err(ApiError::from)?);

    // The plan, start date and visit count decide how many days someone has paid for.
    // Changing them by hand moves those days with no payment behind it, so only an
    // admin or supervisor may, and only with a reason. A value sent back unchanged is
    // dropped first: re-saving the same start would recompute the end and quietly
    // undo any days a freeze added.
    let mut correction_reason: Option<String> = None;
    if let Some(b) = &before {
        if input.service_id.is_some() && input.service_id == b.service_id {
            input.service_id = None;
        }
        if input
            .subscription_start_date
            .is_some_and(|d| d.date_naive() == b.subscription_start_date.date_naive())
        {
            input.subscription_start_date = None;
        }
        if input.subscription_used_count == Some(b.subscription_used_count) {
            input.subscription_used_count = None;
        }
        let period_changed = input.service_id.is_some()
            || input.subscription_start_date.is_some()
            || input.subscription_used_count.is_some();
        if let Some(service_id) = input.service_id {
            crate::api::service::require_sponsored_assign(&svc, crate::service::sponsored::Kind::Plan, service_id).await?;
        }
        if period_changed {
            // Each part of the period is its own permission.
            let mut refused = Vec::new();
            if input.service_id.is_some() && !svc.has_perm("members.plan.change") {
                refused.push("plan");
            }
            if input.subscription_start_date.is_some() && !svc.has_perm("members.start_date.change") {
                refused.push("start date");
            }
            if input.subscription_used_count.is_some() && !svc.has_perm("members.override") {
                refused.push("visit count");
            }
            if !refused.is_empty() {
                return Err(ApiError::Unauthorized(format!(
                    "Your account can't change a member's {}. To extend a membership, use Renew early.",
                    refused.join(" or ")
                )));
            }
            let reason = input.change_reason.as_deref().map(str::trim).unwrap_or_default();
            if reason.is_empty() {
                return Err(ApiError::Validation(
                    "Give a reason for changing the plan, start date or visit count".to_string(),
                ));
            }
            correction_reason = Some(reason.to_string());
        }
    }

    let updated = update_member(&svc.repo, Some(&app), id, input)
        .await
        .map_err(ApiError::from)?;

    if let (Some(b), Some(reason)) = (&before, &correction_reason) {
        record_plan_correction(&svc, b, &updated, reason).await;
    }

    let changes = before.as_ref().and_then(|b| {
        audit::diff(
            &serde_json::json!({
                "full_name": b.full_name,
                "phone_number": b.phone_number,
                "service_id": b.service_id,
                "subscription_start_date": b.subscription_start_date,
                "subscription_end_date": b.subscription_end_date,
                "subscription_used_count": b.subscription_used_count,
            }),
            &serde_json::json!({
                "full_name": updated.full_name,
                "phone_number": updated.phone_number,
                "service_id": updated.service_id,
                "subscription_start_date": updated.subscription_start_date,
                "subscription_end_date": updated.subscription_end_date,
                "subscription_used_count": updated.subscription_used_count,
            }),
        )
    });

    // A save that changed nothing is not worth a row.
    if let Some(detail) = changes {
        let fields: Vec<String> = detail
            .as_object()
            .map(|o| o.keys().cloned().collect())
            .unwrap_or_default();
        audit::record(
            &svc,
            audit::Entry {
                area: audit::AREA_MEMBER,
                action: "update",
                entity_type: Some("member"),
                entity_id: Some(id),
                summary: format!(
                    "Edited {} (#{}): {}",
                    updated.full_name,
                    id,
                    fields.join(", ")
                ),
                detail: Some(detail),
            },
        )
        .await;
    }
    Ok(updated)
}

#[tauri::command]
pub async fn api_member_delete(
    svc: State<'_, ServiceContext>,
    id: i64,
) -> Result<u64, ApiError> {
    crate::api::error::require_perm(&svc, "members.delete")?;
    let before = get_member_by_id(&svc.repo, id).await.ok();
    let affected = delete_member(&svc.repo, id).await.map_err(ApiError::from)?;
    if affected > 0 {
        audit::log(
            &svc,
            audit::AREA_MEMBER,
            "delete",
            "member",
            id,
            match before {
                Some(m) => format!("Deleted {} (#{}), {}", m.full_name, id, m.phone_number),
                None => format!("Deleted member #{}", id),
            },
        )
        .await;
    }
    Ok(affected)
}

/// Members already registered under a phone number.
///
/// Asked as soon as a duplicate is typed, so the desk can link the new registration
/// to the family it belongs to while they still have the person in front of them.
#[tauri::command]
pub async fn api_members_on_phone(
    svc: State<'_, ServiceContext>,
    phone_number: String,
    exclude_id: Option<i64>,
) -> Result<Vec<serde_json::Value>, ApiError> {
    let rows = crate::repository::member_relation::others_on_phone(
        &svc.repo.pool,
        phone_number.trim(),
        exclude_id,
    )
    .await
    .map_err(|e| ApiError::Database(e.to_string()))?;

    Ok(rows
        .into_iter()
        .map(|(id, full_name, status)| {
            serde_json::json!({ "id": id, "full_name": full_name, "status": status })
        })
        .collect())
}

/// Everyone connected to this member, labelled from their point of view.
#[tauri::command]
pub async fn api_member_relations(
    svc: State<'_, ServiceContext>,
    member_id: i64,
) -> Result<Vec<serde_json::Value>, ApiError> {
    let rows = crate::repository::member_relation::list_for_member(&svc.repo.pool, member_id)
        .await
        .map_err(|e| ApiError::Database(e.to_string()))?;

    Ok(rows
        .into_iter()
        .map(|(id, full_name, relation, note)| {
            serde_json::json!({
                "member_id": id,
                "full_name": full_name,
                "relation": relation,
                "note": note,
            })
        })
        .collect())
}

#[tauri::command]
pub async fn api_member_link_relation(
    svc: State<'_, ServiceContext>,
    member_id: i64,
    related_member_id: i64,
    relation: String,
    note: Option<String>,
) -> Result<(), ApiError> {
    if member_id == related_member_id {
        return Err(ApiError::Validation("A member cannot be related to themselves".into()));
    }
    if !crate::repository::member_relation::RELATIONS.contains(&relation.as_str()) {
        return Err(ApiError::Validation(format!("Unknown relation '{}'", relation)));
    }

    crate::repository::member_relation::link(
        &svc.repo.pool,
        member_id,
        related_member_id,
        &relation,
        note.as_deref().map(str::trim).filter(|s| !s.is_empty()),
    )
    .await
    .map_err(|e| ApiError::Database(e.to_string()))?;
    let names = relation_names(&svc, member_id, related_member_id).await;
    audit::log(
        &svc,
        audit::AREA_MEMBER,
        "update",
        "member",
        member_id,
        format!("Linked {} as {} of {}", names.1, relation, names.0),
    )
    .await;
    Ok(())
}

/// Both members' names, for relation audit lines.
async fn relation_names(svc: &ServiceContext, a: i64, b: i64) -> (String, String) {
    let name = |id: i64| async move {
        sqlx::query_as::<_, (String,)>("SELECT full_name FROM member WHERE id = ?")
            .bind(id)
            .fetch_optional(&svc.repo.pool)
            .await
            .ok()
            .flatten()
            .map(|(n,)| n)
            .unwrap_or_else(|| format!("member #{}", id))
    };
    (name(a).await, name(b).await)
}

#[tauri::command]
pub async fn api_member_unlink_relation(
    svc: State<'_, ServiceContext>,
    member_id: i64,
    related_member_id: i64,
) -> Result<(), ApiError> {
    let names = relation_names(&svc, member_id, related_member_id).await;
    crate::repository::member_relation::unlink(&svc.repo.pool, member_id, related_member_id)
        .await
        .map_err(|e| ApiError::Database(e.to_string()))?;
    audit::log(
        &svc,
        audit::AREA_MEMBER,
        "update",
        "member",
        member_id,
        format!("Unlinked {} from {}", names.1, names.0),
    )
    .await;
    Ok(())
}

/// Which plan the member was on, from when to when, newest first.
#[tauri::command]
pub async fn api_member_plan_history(
    svc: State<'_, ServiceContext>,
    member_id: i64,
) -> Result<Vec<crate::repository::plan_history::PlanHistoryRecord>, ApiError> {
    crate::repository::plan_history::list_for_member(&svc.repo.pool, member_id)
        .await
        .map_err(|e| ApiError::Database(e.to_string()))
}

/// Keeps a hand-made change to a member's period on record for good, with who made it
/// and why. The audit log has the same change but only for a month.
async fn record_plan_correction(svc: &ServiceContext, before: &MemberDto, after: &MemberDto, reason: &str) {
    let plan_name = |sid: Option<i64>| async move {
        match sid {
            Some(sid) => sqlx::query_as::<_, (String,)>("SELECT name FROM service WHERE id = ?")
                .bind(sid)
                .fetch_optional(&svc.repo.pool)
                .await
                .ok()
                .flatten()
                .map(|(n,)| n)
                .unwrap_or_else(|| format!("plan #{}", sid)),
            None => "no plan".to_string(),
        }
    };
    let mut parts = Vec::new();
    if before.service_id != after.service_id {
        parts.push(format!("plan {} → {}", plan_name(before.service_id).await, plan_name(after.service_id).await));
    }
    let (bs, as_) = (before.subscription_start_date.date_naive(), after.subscription_start_date.date_naive());
    if bs != as_ {
        parts.push(format!("start {} → {}", bs, as_));
    }
    let (be, ae) = (before.subscription_end_date.date_naive(), after.subscription_end_date.date_naive());
    if be != ae {
        parts.push(format!("end {} → {}", be, ae));
    }
    if before.subscription_used_count != after.subscription_used_count {
        parts.push(format!("visits used {} → {}", before.subscription_used_count, after.subscription_used_count));
    }
    if parts.is_empty() {
        return;
    }
    let by = crate::api::subscription_change::signed_in_name(svc);
    let r = crate::repository::subscription_change::record_correction(
        &svc.repo.pool,
        crate::repository::subscription_change::NewCorrection {
            member_id: after.id,
            kind: "plan",
            subscription_id: None,
            summary: parts.join("; "),
            reason,
            detail: Some(serde_json::json!({
                "before": {
                    "service_id": before.service_id,
                    "subscription_start_date": before.subscription_start_date,
                    "subscription_end_date": before.subscription_end_date,
                    "subscription_used_count": before.subscription_used_count,
                },
                "after": {
                    "service_id": after.service_id,
                    "subscription_start_date": after.subscription_start_date,
                    "subscription_end_date": after.subscription_end_date,
                    "subscription_used_count": after.subscription_used_count,
                },
            })),
            corrected_by: by.as_deref(),
        },
    )
    .await;
    if let Err(e) = r {
        log::warn!("correction for member {} not recorded: {}", after.id, e);
    }
}
