use tauri::State;

use super::error::ApiError;
use crate::service::audit;
use crate::service::member_group::{
    self as groups, ActivateGroupInput, AddMemberInput, AssignExistingInput, CreateGroupInput, GroupError,
    GroupIndexEntry, MemberGroupDto, RenewGroupInput, StartMembersInput, StartReport, UpdateGroupInput,
};
use crate::service::ServiceContext;

impl From<GroupError> for ApiError {
    fn from(e: GroupError) -> Self {
        match e {
            GroupError::Validation(m) => ApiError::Validation(m),
            GroupError::NotFound => ApiError::NotFound,
            GroupError::Database(m) => ApiError::Database(m),
        }
    }
}

fn names(g: &MemberGroupDto) -> String {
    g.members
        .iter()
        .map(|m| format!("{} (#{})", m.full_name, m.member_id))
        .collect::<Vec<_>>()
        .join(", ")
}

/// One activity-log entry for a group period, with everything it did in `detail`.
async fn log_start(svc: &ServiceContext, action: &str, summary: String, report: &StartReport) {
    audit::record(
        svc,
        audit::Entry {
            area: audit::AREA_GROUP,
            action,
            entity_type: Some("member_group"),
            entity_id: Some(report.group.id),
            summary,
            detail: Some(report.detail.clone()),
        },
    )
    .await;
}

fn plan(g: &MemberGroupDto) -> &str {
    g.service_name.as_deref().unwrap_or("?")
}

#[tauri::command]
pub async fn api_member_group_list(
    svc: State<'_, ServiceContext>,
    search: Option<String>,
) -> Result<Vec<MemberGroupDto>, ApiError> {
    groups::list_groups(&svc.repo, search.as_deref())
        .await
        .map_err(ApiError::from)
}

#[tauri::command]
pub async fn api_member_group_get(
    svc: State<'_, ServiceContext>,
    group_id: i64,
) -> Result<MemberGroupDto, ApiError> {
    groups::get_group(&svc.repo, group_id).await.map_err(ApiError::from)
}

#[tauri::command]
pub async fn api_member_group_for_member(
    svc: State<'_, ServiceContext>,
    member_id: i64,
) -> Result<Option<MemberGroupDto>, ApiError> {
    groups::group_for_member(&svc.repo, member_id)
        .await
        .map_err(ApiError::from)
}

#[tauri::command]
pub async fn api_member_group_index(
    svc: State<'_, ServiceContext>,
) -> Result<Vec<GroupIndexEntry>, ApiError> {
    groups::group_index(&svc.repo).await.map_err(ApiError::from)
}

#[tauri::command]
pub async fn api_member_group_create(
    svc: State<'_, ServiceContext>,
    input: CreateGroupInput,
) -> Result<MemberGroupDto, ApiError> {
    crate::api::error::require_perm(&svc, "groups.create")?;
    crate::api::service::require_sponsored_assign(&svc, crate::service::sponsored::Kind::Plan, input.service_id).await?;
    let pending = !input.activate_now;
    let report = groups::create_group(&svc.repo, input)
        .await
        .map_err(ApiError::from)?;
    let g = &report.group;
    let summary = format!(
        "Registered group '{}' on {}{}: {}",
        g.name,
        plan(g),
        if pending { " as pending" } else { "" },
        names(g)
    );
    log_start(&svc, "create", summary, &report).await;
    Ok(report.group)
}

#[tauri::command]
pub async fn api_member_group_activate(
    svc: State<'_, ServiceContext>,
    group_id: i64,
    input: ActivateGroupInput,
) -> Result<MemberGroupDto, ApiError> {
    crate::api::error::require_perm(&svc, "groups.activate")?;
    let report = groups::activate_group(&svc.repo, group_id, input)
        .await
        .map_err(ApiError::from)?;
    let g = &report.group;
    let summary = format!("Activated group '{}' on {}: {}", g.name, plan(g), names(g));
    log_start(&svc, "status_change", summary, &report).await;
    Ok(report.group)
}

/// Starts some of a group's pending members on their own date; the rest stay in the
/// group. Same permission as activating the whole group.
#[tauri::command]
pub async fn api_member_group_start_members(
    svc: State<'_, ServiceContext>,
    group_id: i64,
    input: StartMembersInput,
) -> Result<MemberGroupDto, ApiError> {
    crate::api::error::require_perm(&svc, "groups.activate")?;
    let ids = input.member_ids.clone();
    let report = groups::start_members(&svc.repo, group_id, input)
        .await
        .map_err(ApiError::from)?;
    let g = &report.group;
    let who = g
        .members
        .iter()
        .filter(|m| ids.contains(&m.member_id))
        .map(|m| format!("{} (#{})", m.full_name, m.member_id))
        .collect::<Vec<_>>()
        .join(", ");
    let summary = format!("Started {} in group '{}' on {}", who, g.name, plan(g));
    log_start(&svc, "status_change", summary, &report).await;
    Ok(report.group)
}

#[tauri::command]
pub async fn api_member_group_renew(
    svc: State<'_, ServiceContext>,
    group_id: i64,
    input: RenewGroupInput,
) -> Result<MemberGroupDto, ApiError> {
    crate::api::error::require_perm(&svc, "groups.renew")?;
    crate::api::service::require_sponsored_assign(&svc, crate::service::sponsored::Kind::Plan, input.service_id).await?;
    let by = crate::api::subscription_change::signed_in_name(&svc);
    let report = groups::renew_group(&svc.repo, group_id, input, by.as_deref())
        .await
        .map_err(ApiError::from)?;
    let g = &report.group;
    let summary = format!("Renewed group '{}' on {}: {}", g.name, plan(g), names(g));
    log_start(&svc, "renew", summary, &report).await;
    Ok(report.group)
}

/// Needs `groups.assign`, and only works while a manager has it switched on in
/// Settings; the service refuses it otherwise.
#[tauri::command]
pub async fn api_member_group_assign_existing(
    svc: State<'_, ServiceContext>,
    input: AssignExistingInput,
) -> Result<MemberGroupDto, ApiError> {
    crate::api::error::require_perm(&svc, "groups.assign")?;
    crate::api::service::require_sponsored_assign(&svc, crate::service::sponsored::Kind::Plan, input.service_id).await?;
    let report = groups::assign_existing(&svc.repo, input)
        .await
        .map_err(ApiError::from)?;
    let g = &report.group;
    let summary = format!(
        "Grouped existing members as '{}' on {} (no payment): {}",
        g.name,
        plan(g),
        names(g)
    );
    log_start(&svc, "create", summary, &report).await;
    Ok(report.group)
}

#[tauri::command]
pub async fn api_member_group_update(
    svc: State<'_, ServiceContext>,
    group_id: i64,
    input: UpdateGroupInput,
) -> Result<MemberGroupDto, ApiError> {
    crate::api::error::require_perm(&svc, "groups.edit")?;
    let before = groups::get_group(&svc.repo, group_id).await.ok();
    let g = groups::update_group(&svc.repo, group_id, input)
        .await
        .map_err(ApiError::from)?;
    let snap = |x: &MemberGroupDto| serde_json::json!({ "name": x.name, "notes": x.notes });
    let detail = before.as_ref().and_then(|b| audit::diff(&snap(b), &snap(&g)));
    // A save that changed nothing is not worth a row.
    if detail.is_some() {
        audit::record(
            &svc,
            audit::Entry {
                area: audit::AREA_GROUP,
                action: "update",
                entity_type: Some("member_group"),
                entity_id: Some(g.id),
                summary: match before.as_ref() {
                    Some(b) if b.name != g.name => format!("Renamed group '{}' to '{}'", b.name, g.name),
                    _ => format!("Edited group '{}'", g.name),
                },
                detail,
            },
        )
        .await;
    }
    Ok(g)
}

/// Correction: adds someone to a group with room, on the group's plan from the date
/// given, without charging. Needs `groups.add_member` (supervisors and admins).
#[tauri::command]
pub async fn api_member_group_add_member(
    svc: State<'_, ServiceContext>,
    group_id: i64,
    input: AddMemberInput,
) -> Result<MemberGroupDto, ApiError> {
    crate::api::error::require_perm(&svc, "groups.add_member")?;
    let member_id = input.member_id;
    let start = input.subscription_start_date;
    let g = groups::add_member(&svc.repo, group_id, input)
        .await
        .map_err(ApiError::from)?;
    let added = g.members.iter().find(|m| m.member_id == member_id);
    let who = added.map(|m| m.full_name.clone()).unwrap_or_else(|| "Member".into());
    audit::record(
        &svc,
        audit::Entry {
            area: audit::AREA_GROUP,
            action: "update",
            entity_type: Some("member_group"),
            entity_id: Some(g.id),
            summary: format!(
                "Added {} (#{}) to group '{}' as a correction (no payment), on {} from {}",
                who,
                member_id,
                g.name,
                plan(&g),
                start.format("%Y-%m-%d")
            ),
            detail: Some(serde_json::json!({
                "added": format!("{} (#{})", who, member_id),
                "start": start,
                "end": added.map(|m| m.subscription_end_date),
                "payment": "none (correction)",
                "members": g.members.iter().map(|m| format!("{} (#{})", m.full_name, m.member_id)).collect::<Vec<_>>(),
            })),
        },
    )
    .await;
    Ok(g)
}

#[tauri::command]
pub async fn api_member_group_remove_member(
    svc: State<'_, ServiceContext>,
    group_id: i64,
    member_id: i64,
) -> Result<MemberGroupDto, ApiError> {
    crate::api::error::require_perm(&svc, "groups.remove_member")?;
    let g = groups::remove_member(&svc.repo, group_id, member_id)
        .await
        .map_err(ApiError::from)?;
    let who = g
        .past_members
        .iter()
        .find(|m| m.member_id == member_id)
        .map(|m| m.full_name.clone())
        .unwrap_or_else(|| "Member".into());
    audit::record(
        &svc,
        audit::Entry {
            area: audit::AREA_GROUP,
            action: "update",
            entity_type: Some("member_group"),
            entity_id: Some(g.id),
            summary: format!("Took {} (#{}) out of group '{}'", who, member_id, g.name),
            detail: Some(serde_json::json!({
                "removed": format!("{} (#{})", who, member_id),
                "remaining": g.members.iter().map(|m| format!("{} (#{})", m.full_name, m.member_id)).collect::<Vec<_>>(),
            })),
        },
    )
    .await;
    Ok(g)
}
