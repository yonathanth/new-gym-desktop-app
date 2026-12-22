//! Group plans: a set number of people (exactly N, or N or more) start together on one
//! payment, then each is managed as an ordinary member.
//!
//! Ways to start a group period:
//! - `create_group`: a new group, from new people and/or pending or inactive members,
//!   either active at once or registered pending to be activated later;
//! - `activate_group`: starts a group registered pending, charging it unless it paid
//!   when it registered;
//! - `start_members`: starts some of a group's pending members on their own day,
//!   keeping everyone else in the group;
//! - `renew_group`: the next period of an existing group;
//! - `assign_existing`: for grouping people who already registered and paid before
//!   groups existed. It moves their dates and books nothing, so it only works while a
//!   manager has it switched on in Settings.

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

use crate::repository::{
    financial as financial_repo, member_group as repo, service as service_repo, RepositoryContext,
};
use crate::service::financial::CreateTransactionInput;
use crate::service::member::{CreateMemberInput, MemberError};

/// Only people not currently on a subscription may start one with a group.
const STARTABLE: &[&str] = &["pending", "inactive"];
/// Grouping people already registered may include those on an active subscription,
/// but not someone frozen, whose held days the move would silently discard.
const ASSIGNABLE: &[&str] = &["pending", "inactive", "active"];

#[derive(Debug, Serialize)]
pub struct GroupMemberDto {
    pub member_id: i64,
    pub full_name: String,
    pub phone_number: String,
    pub status: String,
    pub subscription_start_date: DateTime<Utc>,
    pub subscription_end_date: DateTime<Utc>,
    pub joined_at: DateTime<Utc>,
    pub left_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Serialize)]
pub struct MemberGroupDto {
    pub id: i64,
    pub name: String,
    pub notes: Option<String>,
    pub service_id: Option<i64>,
    pub service_name: Option<String>,
    pub group_size: Option<i64>,
    pub group_pricing: Option<String>,
    /// `group_size` is a minimum ("N or more") rather than an exact count.
    pub group_open_ended: bool,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    /// Set while a pending group has already paid for the period it will start.
    pub paid_pending_at: Option<DateTime<Utc>>,
    pub members: Vec<GroupMemberDto>,
    pub past_members: Vec<GroupMemberDto>,
}

#[derive(Debug, Serialize)]
pub struct GroupIndexEntry {
    pub member_id: i64,
    pub group_id: i64,
    pub group_name: String,
}

#[derive(Debug, Deserialize)]
pub struct NewGroupPerson {
    pub full_name: String,
    pub phone_number: String,
    #[serde(default)]
    pub email: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct GroupPaymentInput {
    #[serde(default)]
    pub payment_method_id: Option<i64>,
    #[serde(default)]
    /// One discount off the whole group's charge, by code; the server works out the amount.
    pub discount_code: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct CreateGroupInput {
    pub name: String,
    #[serde(default)]
    pub notes: Option<String>,
    pub service_id: i64,
    /// Pending or inactive members joining.
    #[serde(default)]
    pub member_ids: Vec<i64>,
    /// People registered as members as part of this.
    #[serde(default)]
    pub new_members: Vec<NewGroupPerson>,
    pub subscription_start_date: DateTime<Utc>,
    /// Registration fee charged to each newly registered person.
    #[serde(default)]
    pub registration_fee_amount: Option<f64>,
    /// Start everyone now. Otherwise they are all registered pending, to be
    /// activated together later.
    #[serde(default = "default_true")]
    pub activate_now: bool,
    /// For a pending group: the money was taken now, so activating it later does not
    /// charge again.
    #[serde(default)]
    pub record_payment: Option<bool>,
    #[serde(flatten)]
    pub payment: GroupPaymentInput,
}

fn default_true() -> bool {
    true
}

#[derive(Debug, Deserialize)]
pub struct ActivateGroupInput {
    pub service_id: i64,
    /// Everyone starting. Current members left out leave the group.
    pub member_ids: Vec<i64>,
    pub subscription_start_date: DateTime<Utc>,
    /// Only consulted when the group already paid while pending: a deliberate yes
    /// takes a further payment. A group with nothing on record is always charged.
    #[serde(default)]
    pub record_payment: Option<bool>,
    #[serde(flatten)]
    pub payment: GroupPaymentInput,
}

#[derive(Debug, Deserialize)]
pub struct StartMembersInput {
    /// Pending members of the group starting now. The rest stay in the group as they are.
    pub member_ids: Vec<i64>,
    pub subscription_start_date: DateTime<Utc>,
    /// Only consulted when the group already paid: a deliberate yes takes a further payment.
    #[serde(default)]
    pub record_payment: Option<bool>,
    #[serde(flatten)]
    pub payment: GroupPaymentInput,
}

/// A group period that started, and what it did, for the activity log.
pub struct StartReport {
    pub group: MemberGroupDto,
    pub detail: serde_json::Value,
}

/// What a payment booking recorded.
#[derive(Default)]
struct Booked {
    total: f64,
    rows: usize,
    discount_code: Option<String>,
    discount_amount: f64,
    /// (member, transaction) for each per-person share booked.
    shares: Vec<(i64, i64)>,
}

/// The period a renewal paid ahead is expected to cover: from the end of the
/// current one. Only a guess for a frozen member, whose end moves when the freeze
/// ends; the renewal queue rewrites the payment's period when it actually starts.
type AheadPeriods = std::collections::HashMap<i64, (DateTime<Utc>, DateTime<Utc>)>;

#[derive(Debug, Deserialize)]
pub struct RenewGroupInput {
    pub service_id: i64,
    /// Everyone starting the new period. Current members left out leave the group.
    pub member_ids: Vec<i64>,
    pub subscription_start_date: DateTime<Utc>,
    #[serde(flatten)]
    pub payment: GroupPaymentInput,
}

#[derive(Debug, Deserialize)]
pub struct AddMemberInput {
    pub member_id: i64,
    pub subscription_start_date: DateTime<Utc>,
}

#[derive(Debug, Deserialize)]
pub struct AssignExistingInput {
    pub name: String,
    #[serde(default)]
    pub notes: Option<String>,
    pub service_id: i64,
    pub member_ids: Vec<i64>,
    pub subscription_start_date: DateTime<Utc>,
}

#[derive(Debug, Deserialize)]
pub struct UpdateGroupInput {
    pub name: String,
    #[serde(default)]
    pub notes: Option<String>,
}

#[derive(Debug, thiserror::Error, Serialize)]
pub enum GroupError {
    #[error("validation_failed: {0}")]
    Validation(String),
    #[error("not_found")]
    NotFound,
    #[error("database_error: {0}")]
    Database(String),
}

impl From<sqlx::Error> for GroupError {
    fn from(e: sqlx::Error) -> Self {
        match e {
            sqlx::Error::RowNotFound => GroupError::NotFound,
            other => GroupError::Database(other.to_string()),
        }
    }
}

impl From<repo::StartError> for GroupError {
    fn from(e: repo::StartError) -> Self {
        match e {
            repo::StartError::Refused(m) => GroupError::Validation(m),
            repo::StartError::Db(e) => GroupError::from(e),
        }
    }
}

impl From<MemberError> for GroupError {
    fn from(e: MemberError) -> Self {
        match e {
            MemberError::Validation(m) | MemberError::Conflict(m) => GroupError::Validation(m),
            MemberError::NotFound => GroupError::NotFound,
            MemberError::Database => GroupError::Database("Database error".into()),
        }
    }
}

fn to_member_dto(r: repo::GroupMemberRecord) -> GroupMemberDto {
    GroupMemberDto {
        member_id: r.member_id,
        full_name: r.full_name,
        phone_number: r.phone_number,
        status: r.status,
        subscription_start_date: r.subscription_start_date,
        subscription_end_date: r.subscription_end_date,
        joined_at: r.joined_at,
        left_at: r.left_at,
    }
}

async fn assemble(
    repo_ctx: &RepositoryContext,
    groups: Vec<repo::MemberGroupRecord>,
) -> Result<Vec<MemberGroupDto>, GroupError> {
    let ids: Vec<i64> = groups.iter().map(|g| g.id).collect();
    let mut rows = repo::members_of(&repo_ctx.pool, &ids).await?;
    Ok(groups
        .into_iter()
        .map(|g| {
            let (mine, rest): (Vec<_>, Vec<_>) = rows.drain(..).partition(|r| r.group_id == g.id);
            rows = rest;
            let (current, past): (Vec<_>, Vec<_>) = mine.into_iter().partition(|r| r.left_at.is_none());
            MemberGroupDto {
                id: g.id,
                name: g.name,
                notes: g.notes,
                service_id: g.service_id,
                service_name: g.service_name,
                group_size: g.group_size,
                group_pricing: g.group_pricing,
                group_open_ended: g.group_open_ended,
                created_at: g.created_at,
                updated_at: g.updated_at,
                paid_pending_at: g.paid_pending_at,
                members: current.into_iter().map(to_member_dto).collect(),
                past_members: past.into_iter().map(to_member_dto).collect(),
            }
        })
        .collect())
}

pub async fn list_groups(
    repo_ctx: &RepositoryContext,
    search: Option<&str>,
) -> Result<Vec<MemberGroupDto>, GroupError> {
    let groups = repo::list_groups(&repo_ctx.pool, search).await?;
    assemble(repo_ctx, groups).await
}

pub async fn get_group(repo_ctx: &RepositoryContext, id: i64) -> Result<MemberGroupDto, GroupError> {
    let g = repo::get_group(&repo_ctx.pool, id).await?;
    assemble(repo_ctx, vec![g])
        .await?
        .pop()
        .ok_or(GroupError::NotFound)
}

pub async fn group_for_member(
    repo_ctx: &RepositoryContext,
    member_id: i64,
) -> Result<Option<MemberGroupDto>, GroupError> {
    match repo::current_group_of(&repo_ctx.pool, member_id).await? {
        Some(id) => Ok(Some(get_group(repo_ctx, id).await?)),
        None => Ok(None),
    }
}

pub async fn group_index(repo_ctx: &RepositoryContext) -> Result<Vec<GroupIndexEntry>, GroupError> {
    Ok(repo::index(&repo_ctx.pool)
        .await?
        .into_iter()
        .map(|r| GroupIndexEntry {
            member_id: r.member_id,
            group_id: r.group_id,
            group_name: r.group_name,
        })
        .collect())
}

pub async fn update_group(
    repo_ctx: &RepositoryContext,
    id: i64,
    input: UpdateGroupInput,
) -> Result<MemberGroupDto, GroupError> {
    let name = input.name.trim();
    if name.is_empty() {
        return Err(GroupError::Validation("Group name is required".into()));
    }
    let notes = input.notes.as_deref().map(str::trim).filter(|s| !s.is_empty());
    if repo::update_group(&repo_ctx.pool, id, name, notes).await? == 0 {
        return Err(GroupError::NotFound);
    }
    get_group(repo_ctx, id).await
}

/// Takes someone out of a group. Their subscription is untouched.
pub async fn remove_member(
    repo_ctx: &RepositoryContext,
    group_id: i64,
    member_id: i64,
) -> Result<MemberGroupDto, GroupError> {
    if repo::remove_member(&repo_ctx.pool, group_id, member_id).await? == 0 {
        return Err(GroupError::Validation("That member is not in this group".into()));
    }
    get_group(repo_ctx, group_id).await
}

/// The group plan to start, checked against how many people are starting it.
async fn group_plan(
    repo_ctx: &RepositoryContext,
    service_id: i64,
    people: usize,
) -> Result<(service_repo::ServiceRecord, i64), GroupError> {
    let service = service_repo::get_service_by_id(&repo_ctx.pool, service_id)
        .await
        .map_err(|_| GroupError::Validation("Plan not found".into()))?;
    if service.status != "active" {
        return Err(GroupError::Validation(format!("'{}' is not on sale", service.name)));
    }
    let Some(size) = service.group_size else {
        return Err(GroupError::Validation(format!("'{}' is not a group plan", service.name)));
    };
    if service.group_open_ended {
        // "N or more": priced per person, so any number from the minimum up is
        // charged correctly. The same ceiling as a fixed group's size.
        if (people as i64) < size || people > 50 {
            return Err(GroupError::Validation(format!(
                "'{}' is for {} or more people (up to 50); {} selected",
                service.name, size, people
            )));
        }
    } else if people as i64 != size {
        return Err(GroupError::Validation(format!(
            "'{}' is for exactly {} people; {} selected",
            service.name, size, people
        )));
    }
    Ok((service, size))
}

fn distinct(ids: &[i64]) -> Result<(), GroupError> {
    let mut seen = std::collections::HashSet::new();
    if ids.iter().all(|id| seen.insert(*id)) {
        Ok(())
    } else {
        Err(GroupError::Validation("The same member was selected twice".into()))
    }
}

/// Splits `total` into `n` two-decimal shares that add back up exactly; the first
/// share carries the rounding.
fn split_evenly(total: f64, n: usize) -> Vec<f64> {
    if n == 0 {
        return Vec::new();
    }
    let cents = (total * 100.0).round() as i64;
    let each = cents / n as i64;
    let first = cents - each * (n as i64 - 1);
    std::iter::once(first)
        .chain(std::iter::repeat(each).take(n - 1))
        .map(|c| c as f64 / 100.0)
        .collect()
}

/// Books the payment for a group period the way the plan says: one payment against
/// the group for 'total', one per member for 'per_person', plus any registration fees,
/// all or none. On failure nothing is left booked and the discount use is given back;
/// the caller then undoes the period it started.
#[allow(clippy::too_many_arguments)]
async fn book_payment(
    repo_ctx: &RepositoryContext,
    group_id: i64,
    group_name: &str,
    service: &service_repo::ServiceRecord,
    member_ids: &[i64],
    start: DateTime<Utc>,
    end: DateTime<Utc>,
    category: &str,
    payment: &GroupPaymentInput,
    fees: Vec<CreateTransactionInput>,
    ahead: &AheadPeriods,
) -> Result<Booked, String> {
    let category_id = financial_repo::get_income_category_by_name(&repo_ctx.pool, category)
        .await
        .ok()
        .flatten()
        .map(|c| c.id);
    let n = member_ids.len();
    let per_person = service.group_pricing.as_deref() == Some("per_person");
    let gross = if per_person { service.price * n as f64 } else { service.price };

    // One discount on the whole group, counted as one use.
    let charge = crate::service::status::discounted_charge(
        repo_ctx,
        gross,
        payment.discount_code.as_deref(),
        service.id,
    )
    .await?;
    let label = match &charge.discount_code {
        Some(code) => format!("{} (Discount: {})", service.name, code),
        None => service.name.clone(),
    };

    let base = |amount: f64, member_id: Option<i64>, description: String| CreateTransactionInput {
        transaction_type: "income".to_string(),
        amount,
        transaction_date: Utc::now(),
        description,
        member_id,
        service_id: Some(service.id),
        payment_method_id: payment.payment_method_id,
        income_category_id: category_id,
        payment_status: Some("paid".to_string()),
        subscription_period_start: Some(start),
        subscription_period_end: Some(end),
        expense_category_id: None,
        vendor: None,
        receipt_url: None,
        notes: Some(format!("Group '{}' ({} people)", group_name, n)),
        reference_transaction_id: None,
        original_amount: None,
        discount_amount: None,
        discount_id: charge.discount_id,
        discount_code: charge.discount_code.clone(),
        additional_service_id: None,
        usage_service_id: None,
    };

    let mut rows: Vec<CreateTransactionInput> = Vec::new();
    if per_person {
        let shares = split_evenly(charge.discount_amount.unwrap_or(0.0), n);
        for (i, member_id) in member_ids.iter().enumerate() {
            let off = shares[i];
            let mut row = base(
                (service.price - off).max(0.0),
                Some(*member_id),
                format!("{} payment for {} (group: {})", category, label, group_name),
            );
            if charge.discount_id.is_some() {
                row.original_amount = Some(service.price);
                row.discount_amount = Some(off);
            }
            if let Some(&(s, e)) = ahead.get(member_id) {
                row.subscription_period_start = Some(s);
                row.subscription_period_end = Some(e);
                row.description = format!(
                    "{} paid ahead for {} (group: {})",
                    category, label, group_name
                );
            }
            rows.push(row);
        }
    } else {
        let mut row = base(
            charge.amount,
            None,
            format!("Group {} payment for {} ({})", category.to_lowercase(), label, group_name),
        );
        row.original_amount = charge.original_amount;
        row.discount_amount = charge.discount_amount;
        rows.push(row);
    }

    let mut booked = Booked {
        discount_code: charge.discount_code.clone(),
        discount_amount: charge.discount_amount.unwrap_or(0.0),
        ..Booked::default()
    };
    // `book_payments` skips amounts of nothing, so count what it will actually book.
    let group_rows = rows.iter().filter(|r| r.amount > 0.0).count();
    let mut all = rows;
    all.extend(fees);
    let txs = match crate::service::financial::book_payments(repo_ctx, all).await {
        Ok(txs) => txs,
        Err(e) => {
            if let Some(id) = charge.discount_id {
                let _ = crate::repository::discount::decrement_discount_usage(&repo_ctx.pool, id).await;
            }
            return Err(crate::service::financial::payment_failed_message(&e));
        }
    };
    for t in &txs {
        booked.total += t.amount;
        booked.rows += 1;
    }
    for t in txs.iter().take(group_rows) {
        if let Err(e) = repo::tag_transaction(&repo_ctx.pool, t.id, group_id).await {
            log::warn!("group {}: could not link payment {}: {}", group_id, t.id, e);
        }
        if let Some(mid) = t.member_id {
            booked.shares.push((mid, t.id));
            // A share paid ahead belongs to the period still to come; the renewal
            // queue attaches it when that period starts.
            if !ahead.contains_key(&mid) {
                crate::repository::plan_history::attach_payment(&repo_ctx.pool, mid, t.id).await;
            }
        }
    }
    Ok(booked)
}

/// Everything a group start changes, as it was before, so a start whose payment then
/// fails can be put back: the members' rows (and their plan history), who was in the
/// group, and the group's own plan and paid-while-pending mark.
struct GroupUndo {
    members: Vec<crate::repository::member::MemberSnapshot>,
    /// People this call registered; undoing removes them again.
    created: Vec<i64>,
    group: Option<GroupBefore>,
}

struct GroupBefore {
    id: i64,
    service_id: Option<i64>,
    paid_pending_at: Option<String>,
    last_link_id: i64,
    links: Vec<(i64, Option<String>)>,
}

impl GroupUndo {
    async fn capture(
        pool: &sqlx::SqlitePool,
        group_id: Option<i64>,
        existing_members: &[i64],
        created: &[i64],
    ) -> Result<Self, sqlx::Error> {
        let mut members = Vec::new();
        for &id in existing_members.iter().filter(|id| !created.contains(id)) {
            members.push(crate::repository::member::snapshot_member(pool, id).await?);
        }
        let group = match group_id {
            None => None,
            Some(id) => {
                let (service_id, paid_pending_at): (Option<i64>, Option<String>) = sqlx::query_as(
                    "SELECT service_id, CAST(paid_pending_at AS TEXT) FROM member_group WHERE id = ?",
                )
                .bind(id)
                .fetch_one(pool)
                .await?;
                let links: Vec<(i64, Option<String>)> = sqlx::query_as(
                    "SELECT id, CAST(left_at AS TEXT) FROM member_group_member WHERE group_id = ?",
                )
                .bind(id)
                .fetch_all(pool)
                .await?;
                let (last_link_id,): (i64,) = sqlx::query_as("SELECT COALESCE(MAX(id), 0) FROM member_group_member")
                    .fetch_one(pool)
                    .await?;
                Some(GroupBefore { id, service_id, paid_pending_at, last_link_id, links })
            }
        };
        Ok(Self { members, created: created.to_vec(), group })
    }

    /// Puts everything back. `started` is the group the start used, which for a new
    /// group did not exist before and goes again.
    async fn apply(&self, repo_ctx: &RepositoryContext, started: i64) {
        let pool = &repo_ctx.pool;
        let mut problems = Vec::new();
        for snap in &self.members {
            if let Err(e) = crate::repository::member::restore_member(pool, snap).await {
                problems.push(e.to_string());
            }
        }
        match &self.group {
            Some(g) => {
                let steps = async {
                    sqlx::query("DELETE FROM member_group_member WHERE group_id = ? AND id > ?")
                        .bind(g.id)
                        .bind(g.last_link_id)
                        .execute(pool)
                        .await?;
                    for (id, left_at) in &g.links {
                        sqlx::query("UPDATE member_group_member SET left_at = ? WHERE id = ?")
                            .bind(left_at)
                            .bind(id)
                            .execute(pool)
                            .await?;
                    }
                    sqlx::query("UPDATE member_group SET service_id = ?, paid_pending_at = ? WHERE id = ?")
                        .bind(g.service_id)
                        .bind(&g.paid_pending_at)
                        .bind(g.id)
                        .execute(pool)
                        .await?;
                    Ok::<(), sqlx::Error>(())
                };
                if let Err(e) = steps.await {
                    problems.push(e.to_string());
                }
            }
            None => {
                if let Err(e) = sqlx::query("DELETE FROM member_group WHERE id = ?").bind(started).execute(pool).await {
                    problems.push(e.to_string());
                }
            }
        }
        for &id in &self.created {
            let _ = crate::service::member::delete_member(repo_ctx, id).await;
        }
        if !problems.is_empty() {
            log::error!("group {}: undoing a start whose payment failed was incomplete: {:?}", started, problems);
        }
    }
}

/// Refuses a payment method that no longer exists before anyone's membership changes,
/// the likeliest reason a group's payment would fail.
async fn ensure_payment_method(repo_ctx: &RepositoryContext, id: Option<i64>) -> Result<(), GroupError> {
    if let Some(id) = id {
        let exists: bool = sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM payment_method WHERE id = ?)")
            .bind(id)
            .fetch_one(&repo_ctx.pool)
            .await?;
        if !exists {
            return Err(GroupError::Validation(
                "That payment method no longer exists. Choose another one; nothing was changed.".into(),
            ));
        }
    }
    Ok(())
}

/// Current members of a group who are not among `member_ids`, i.e. who a new period
/// will take out of it.
async fn leaving(repo_ctx: &RepositoryContext, group_id: i64, member_ids: &[i64]) -> Vec<String> {
    repo::members_of(&repo_ctx.pool, &[group_id])
        .await
        .unwrap_or_default()
        .into_iter()
        .filter(|m| m.left_at.is_none() && !member_ids.contains(&m.member_id))
        .map(|m| format!("{} (#{})", m.full_name, m.member_id))
        .collect()
}

/// The facts of a group period for the activity log: who, which plan, which dates,
/// and what was charged.
#[allow(clippy::too_many_arguments)]
fn report_detail(
    g: &MemberGroupDto,
    service: &service_repo::ServiceRecord,
    status: &str,
    start: DateTime<Utc>,
    end: DateTime<Utc>,
    booked: Option<&Booked>,
    payment_method_id: Option<i64>,
    extra: serde_json::Value,
) -> serde_json::Value {
    let mut d = serde_json::json!({
        "group": g.name,
        "plan": service.name,
        "group_size": service.group_size,
        "pricing": service.group_pricing,
        "status": status,
        "start": start.date_naive().to_string(),
        "end": end.date_naive().to_string(),
        "members": g.members.iter().map(|m| format!("{} (#{})", m.full_name, m.member_id)).collect::<Vec<_>>(),
    });
    let o = d.as_object_mut().expect("object");
    match booked {
        Some(b) => {
            o.insert("charged".into(), serde_json::json!(b.total));
            o.insert("payments_recorded".into(), serde_json::json!(b.rows));
            o.insert("payment_method_id".into(), serde_json::json!(payment_method_id));
            if let Some(code) = &b.discount_code {
                o.insert("discount".into(), serde_json::json!({ "code": code, "amount": b.discount_amount }));
            }
        }
        None => {
            o.insert("charged".into(), serde_json::json!(0));
        }
    }
    if let Some(extra) = extra.as_object() {
        for (k, v) in extra {
            o.insert(k.clone(), v.clone());
        }
    }
    d
}

async fn registration_fee_row(
    repo_ctx: &RepositoryContext,
    member_id: i64,
    amount: f64,
    payment_method_id: Option<i64>,
) -> CreateTransactionInput {
    let category_id = financial_repo::get_income_category_by_name(&repo_ctx.pool, "Registration fee")
        .await
        .ok()
        .flatten()
        .map(|c| c.id);
    CreateTransactionInput {
        transaction_type: "income".to_string(),
        amount,
        transaction_date: Utc::now(),
        description: "Registration fee".to_string(),
        member_id: Some(member_id),
        service_id: None,
        payment_method_id,
        income_category_id: category_id,
        payment_status: Some("paid".to_string()),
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
    }
}

/// Everything that follows a member's subscription changing outside the usual paths.
async fn after_start(repo_ctx: &RepositoryContext, member_ids: &[i64]) {
    for &id in member_ids {
        let _ = crate::repository::freeze_history::close_membership(&repo_ctx.pool, id).await;
        let _ = crate::service::sync::mark_for_sync(&repo_ctx.pool, "member", id).await;
        crate::service::device_sync::queue_subject_sync_quiet(repo_ctx, "member", id).await;
    }
}

fn new_person_input(
    p: &NewGroupPerson,
    service_id: i64,
    start: DateTime<Utc>,
) -> CreateMemberInput {
    CreateMemberInput {
        full_name: p.full_name.trim().to_string(),
        service_id,
        phone_number: p.phone_number.trim().to_string(),
        email: p.email.clone(),
        profile_image_url: None,
        fingerprint_template: None,
        // Registered pending, then started with the rest of the group below.
        status: Some("pending".to_string()),
        subscription_start_date: Some(start),
        payment_method_id: None,
        registration_fee_amount: None,
        includes_trainer: None,
        trainer_add_on_amount: None,
        record_payment: Some(false),
        goals: None,
        blood_type: None,
        age: None,
        height: None,
        telegram_username: None,
        remark: None,
        objective: None,
        heard_from: None,
        discount_code: None,
        prepaid: None,
    }
}

pub async fn create_group(
    repo_ctx: &RepositoryContext,
    input: CreateGroupInput,
) -> Result<StartReport, GroupError> {
    let name = input.name.trim();
    if name.is_empty() {
        return Err(GroupError::Validation("Group name is required".into()));
    }
    distinct(&input.member_ids)?;
    let fee = input.registration_fee_amount.unwrap_or(0.0);
    if !fee.is_finite() || fee < 0.0 {
        return Err(GroupError::Validation("Registration fee must be a non-negative amount".into()));
    }
    let people = input.member_ids.len() + input.new_members.len();
    let (service, _) = group_plan(repo_ctx, input.service_id, people).await?;
    let paying = input.activate_now || input.record_payment == Some(true);
    if paying {
        ensure_payment_method(repo_ctx, input.payment.payment_method_id).await?;
    }
    let start = input.subscription_start_date;
    let end = start + chrono::Duration::days(service.period);

    // Check the people already on file before registering anyone new, so a refusal
    // does not leave half a group behind as stray pending members.
    for &id in &input.member_ids {
        let row: Option<(String, String)> =
            sqlx::query_as("SELECT full_name, status FROM member WHERE id = ?")
                .bind(id)
                .fetch_optional(&repo_ctx.pool)
                .await?;
        match row {
            None => return Err(GroupError::Validation(format!("Member #{} was not found", id))),
            Some((n, s)) if !STARTABLE.contains(&s.as_str()) => {
                return Err(GroupError::Validation(format!(
                    "{} (#{}) is {}; only pending or inactive members can join a group",
                    n, id, s
                )))
            }
            _ => {}
        }
        if repo::current_group_of(&repo_ctx.pool, id).await?.is_some() {
            return Err(GroupError::Validation(format!("Member #{} is already in a group", id)));
        }
    }
    let new_inputs: Vec<CreateMemberInput> = input
        .new_members
        .iter()
        .map(|p| new_person_input(p, service.id, start))
        .collect();
    for (i, m) in new_inputs.iter().enumerate() {
        crate::service::member::validate_create_input(repo_ctx, m, true)
            .await
            .map_err(|e| match e {
                MemberError::Validation(msg) => {
                    GroupError::Validation(format!("New person {}: {}", i + 1, msg))
                }
                other => GroupError::from(other),
            })?;
    }

    let mut member_ids = input.member_ids.clone();
    let mut created = Vec::new();
    for m in new_inputs {
        let dto = crate::service::member::create_member_for_group(repo_ctx, m).await?;
        created.push(dto.id);
        member_ids.push(dto.id);
    }

    let undo = GroupUndo::capture(&repo_ctx.pool, None, &member_ids, &created).await?;
    let started = repo::start_period(
        &repo_ctx.pool,
        repo::StartPeriod {
            group_id: None,
            name,
            notes: input.notes.as_deref().map(str::trim).filter(|s| !s.is_empty()),
            service_id: service.id,
            member_ids: &member_ids,
            start,
            end,
            allowed_statuses: STARTABLE,
            status: if input.activate_now { "active" } else { "pending" },
            keep_ids: &[],
        },
    )
    .await;
    let group_id = match started {
        Ok(id) => id,
        Err(e) => {
            // Undo the registrations this call made; they belong to a group that
            // never started.
            for &id in &created {
                let _ = crate::service::member::delete_member(repo_ctx, id).await;
            }
            return Err(e.into());
        }
    };

    // Money is taken now when the group starts now, or when the desk says a pending
    // group has already paid: the same rule as registering one member. It is booked
    // before anything else follows from the start, and if it cannot be the whole
    // start is undone.
    let mut fee_rows = Vec::new();
    if paying && fee > 0.0 {
        for &id in &created {
            fee_rows.push(registration_fee_row(repo_ctx, id, fee, input.payment.payment_method_id).await);
        }
    }
    let fees = fee * fee_rows.len() as f64;
    let booked = if paying {
        match book_payment(
            repo_ctx,
            group_id,
            name,
            &service,
            &member_ids,
            start,
            end,
            "Subscription",
            &input.payment,
            fee_rows,
            &AheadPeriods::new(),
        )
        .await
        {
            Ok(b) => Some(b),
            Err(msg) => {
                undo.apply(repo_ctx, group_id).await;
                return Err(GroupError::Validation(msg));
            }
        }
    } else {
        None
    };
    if !input.activate_now && paying {
        let _ = repo::set_paid_pending(&repo_ctx.pool, group_id, true).await;
    }
    after_start(repo_ctx, &member_ids).await;
    let group = get_group(repo_ctx, group_id).await?;
    let detail = report_detail(
        &group,
        &service,
        if input.activate_now { "active" } else { "pending" },
        start,
        end,
        booked.as_ref(),
        input.payment.payment_method_id,
        serde_json::json!({
            "new_members": created.len(),
            "registration_fees": fees,
            "paid_while_pending": !input.activate_now && paying,
        }),
    );
    Ok(StartReport { group, detail })
}

/// Starts a group that was registered pending, everyone on the same date.
pub async fn activate_group(
    repo_ctx: &RepositoryContext,
    group_id: i64,
    input: ActivateGroupInput,
) -> Result<StartReport, GroupError> {
    let group = repo::get_group(&repo_ctx.pool, group_id).await?;
    distinct(&input.member_ids)?;
    let (service, _) = group_plan(repo_ctx, input.service_id, input.member_ids.len()).await?;
    let start = input.subscription_start_date;
    let end = start + chrono::Duration::days(service.period);
    let leaving = leaving(repo_ctx, group_id, &input.member_ids).await;

    // Charged once across registration and activation, as for a single member: a
    // group that paid while pending is not charged again unless the desk says so.
    let already_paid = group.paid_pending_at.is_some();
    let charge = !already_paid || input.record_payment == Some(true);
    if charge {
        ensure_payment_method(repo_ctx, input.payment.payment_method_id).await?;
    }

    let undo = GroupUndo::capture(&repo_ctx.pool, Some(group_id), &input.member_ids, &[]).await?;
    repo::start_period(
        &repo_ctx.pool,
        repo::StartPeriod {
            group_id: Some(group_id),
            name: &group.name,
            notes: None,
            service_id: service.id,
            member_ids: &input.member_ids,
            start,
            end,
            allowed_statuses: &["pending"],
            status: "active",
            keep_ids: &[],
        },
    )
    .await?;

    let booked = if charge {
        match book_payment(
            repo_ctx,
            group_id,
            &group.name,
            &service,
            &input.member_ids,
            start,
            end,
            "Subscription",
            &input.payment,
            Vec::new(),
            &AheadPeriods::new(),
        )
        .await
        {
            Ok(b) => Some(b),
            Err(msg) => {
                undo.apply(repo_ctx, group_id).await;
                return Err(GroupError::Validation(msg));
            }
        }
    } else {
        None
    };
    let _ = repo::set_paid_pending(&repo_ctx.pool, group_id, false).await;
    after_start(repo_ctx, &input.member_ids).await;

    let g = get_group(repo_ctx, group_id).await?;
    let detail = report_detail(
        &g,
        &service,
        "active",
        start,
        end,
        booked.as_ref(),
        input.payment.payment_method_id,
        serde_json::json!({ "already_paid_while_pending": already_paid, "left_group": leaving }),
    );
    Ok(StartReport { group: g, detail })
}

/// Starts some of a group's pending members on their own date; everyone else stays in
/// the group as they are. People in one group often start on different days.
///
/// Charging, so the group's price is taken exactly once:
/// - a group that paid when it registered is not charged again (unless the desk asks);
/// - a fixed-price group not yet paid pays the whole price when its first member starts;
/// - a per-person group pays each share when that person starts.
///
/// `paid_pending_at` stays set while anyone paid for is still waiting to start, and
/// clears when the last pending member starts.
pub async fn start_members(
    repo_ctx: &RepositoryContext,
    group_id: i64,
    input: StartMembersInput,
) -> Result<StartReport, GroupError> {
    let group = repo::get_group(&repo_ctx.pool, group_id).await?;
    distinct(&input.member_ids)?;
    if input.member_ids.is_empty() {
        return Err(GroupError::Validation("Choose who is starting".into()));
    }
    let Some(service_id) = group.service_id else {
        return Err(GroupError::Validation("This group has no plan to start on".into()));
    };
    let current: Vec<repo::GroupMemberRecord> = repo::members_of(&repo_ctx.pool, &[group_id])
        .await?
        .into_iter()
        .filter(|m| m.left_at.is_none())
        .collect();
    for id in &input.member_ids {
        if !current.iter().any(|m| m.member_id == *id) {
            return Err(GroupError::Validation(format!("Member #{} is not in this group", id)));
        }
    }
    // The plan is checked against the whole group, not just today's starters.
    let (service, _) = group_plan(repo_ctx, service_id, current.len()).await?;
    let start = input.subscription_start_date;
    let end = start + chrono::Duration::days(service.period);
    let keep: Vec<i64> = current
        .iter()
        .map(|m| m.member_id)
        .filter(|id| !input.member_ids.contains(id))
        .collect();
    let still_pending = current
        .iter()
        .filter(|m| !input.member_ids.contains(&m.member_id) && m.status == "pending")
        .count();

    let per_person = service.group_pricing.as_deref() == Some("per_person");
    let already_paid = group.paid_pending_at.is_some();
    let charge = !already_paid || input.record_payment == Some(true);
    if charge {
        ensure_payment_method(repo_ctx, input.payment.payment_method_id).await?;
    }

    let undo = GroupUndo::capture(&repo_ctx.pool, Some(group_id), &input.member_ids, &[]).await?;
    repo::start_period(
        &repo_ctx.pool,
        repo::StartPeriod {
            group_id: Some(group_id),
            name: &group.name,
            notes: None,
            service_id: service.id,
            member_ids: &input.member_ids,
            start,
            end,
            allowed_statuses: &["pending"],
            status: "active",
            keep_ids: &keep,
        },
    )
    .await?;

    let booked = if charge {
        // Per person: only today's starters pay. Fixed price: the one group payment,
        // noted against everyone in the group.
        let everyone: Vec<i64> = current.iter().map(|m| m.member_id).collect();
        let payers: &[i64] = if per_person { &input.member_ids } else { &everyone };
        match book_payment(
            repo_ctx,
            group_id,
            &group.name,
            &service,
            payers,
            start,
            end,
            "Subscription",
            &input.payment,
            Vec::new(),
            &AheadPeriods::new(),
        )
        .await
        {
            Ok(b) => Some(b),
            Err(msg) => {
                undo.apply(repo_ctx, group_id).await;
                return Err(GroupError::Validation(msg));
            }
        }
    } else {
        None
    };

    // A fixed price now paid covers whoever has yet to start; a per-person group has
    // no such cover unless it paid when it registered.
    if still_pending == 0 {
        let _ = repo::set_paid_pending(&repo_ctx.pool, group_id, false).await;
    } else if charge && !per_person && !already_paid {
        let _ = repo::set_paid_pending(&repo_ctx.pool, group_id, true).await;
    }
    after_start(repo_ctx, &input.member_ids).await;

    let g = get_group(repo_ctx, group_id).await?;
    let started: Vec<String> = g
        .members
        .iter()
        .filter(|m| input.member_ids.contains(&m.member_id))
        .map(|m| format!("{} (#{})", m.full_name, m.member_id))
        .collect();
    let detail = report_detail(
        &g,
        &service,
        "active",
        start,
        end,
        booked.as_ref(),
        input.payment.payment_method_id,
        serde_json::json!({
            "started": started,
            "still_pending": still_pending,
            "already_paid": already_paid,
        }),
    );
    Ok(StartReport { group: g, detail })
}

/// The next period of a group, paid for together. People can be at different points:
/// pending or expired members start on the chosen date; active or frozen members keep
/// their current period and the group's renewal waits in the renewal queue, starting
/// when that period ends (as a renewal paid ahead does). Everyone stays in the group.
pub async fn renew_group(
    repo_ctx: &RepositoryContext,
    group_id: i64,
    input: RenewGroupInput,
    queued_by: Option<&str>,
) -> Result<StartReport, GroupError> {
    let group = repo::get_group(&repo_ctx.pool, group_id).await?;
    distinct(&input.member_ids)?;
    let (service, _) = group_plan(repo_ctx, input.service_id, input.member_ids.len()).await?;
    let start = input.subscription_start_date;
    let end = start + chrono::Duration::days(service.period);

    // Who starts now and who renews ahead, refusing anyone who can do neither.
    let mut now_ids = Vec::new();
    let mut ahead = AheadPeriods::new();
    let mut ahead_names = Vec::new();
    for &id in &input.member_ids {
        let row: Option<(String, String, DateTime<Utc>)> = sqlx::query_as(
            "SELECT full_name, status, subscription_end_date FROM member WHERE id = ?",
        )
        .bind(id)
        .fetch_optional(&repo_ctx.pool)
        .await?;
        let Some((name, status, current_end)) = row else {
            return Err(GroupError::Validation(format!("Member #{} was not found", id)));
        };
        match status.as_str() {
            "pending" | "inactive" => now_ids.push(id),
            "active" | "frozen" => {
                if let Some(q) = crate::repository::subscription_change::queued_plan(&repo_ctx.pool, id).await? {
                    return Err(GroupError::Validation(format!(
                        "{} (#{}) already has a renewal paid ahead ({}). Cancel it first, or leave them out.",
                        name, id, q.service_name
                    )));
                }
                ahead.insert(id, (current_end, current_end + chrono::Duration::days(service.period)));
                ahead_names.push(format!("{} (#{}) from {}", name, id, current_end.format("%Y-%m-%d")));
            }
            other => {
                return Err(GroupError::Validation(format!(
                    "{} (#{}) is {}; only pending, inactive, active or frozen members can renew",
                    name, id, other
                )))
            }
        }
    }
    let ahead_ids: Vec<i64> = input.member_ids.iter().copied().filter(|id| ahead.contains_key(id)).collect();
    let leaving = leaving(repo_ctx, group_id, &input.member_ids).await;
    ensure_payment_method(repo_ctx, input.payment.payment_method_id).await?;

    // Queued first, as for a single renewal ahead: a second desk renewing the same
    // person at the same moment is refused by the queue's key before money is taken.
    let mut queued: Vec<i64> = Vec::new();
    let unqueue = |ids: Vec<i64>| async move {
        for id in ids {
            let _ = crate::repository::subscription_change::delete_queued_plan(&repo_ctx.pool, id).await;
        }
    };
    for &id in &ahead_ids {
        if crate::repository::subscription_change::insert_queued_plan(&repo_ctx.pool, id, service.id, queued_by)
            .await
            .is_err()
        {
            unqueue(queued).await;
            return Err(GroupError::Validation(format!(
                "Member #{} already has a renewal paid ahead. Nothing was changed.",
                id
            )));
        }
        queued.push(id);
    }

    let undo = GroupUndo::capture(&repo_ctx.pool, Some(group_id), &now_ids, &[]).await?;
    if let Err(e) = repo::start_period(
        &repo_ctx.pool,
        repo::StartPeriod {
            group_id: Some(group_id),
            name: &group.name,
            notes: None,
            service_id: service.id,
            member_ids: &now_ids,
            start,
            end,
            allowed_statuses: STARTABLE,
            status: "active",
            keep_ids: &ahead_ids,
        },
    )
    .await
    {
        unqueue(queued).await;
        return Err(e.into());
    }

    // A one-payment ("total") group books a single row; with nobody starting now it
    // covers the earliest period still to come.
    let (pay_start, pay_end) = if now_ids.is_empty() {
        ahead.values().copied().min_by_key(|(s, _)| *s).unwrap_or((start, end))
    } else {
        (start, end)
    };
    let booked = match book_payment(
        repo_ctx,
        group_id,
        &group.name,
        &service,
        &input.member_ids,
        pay_start,
        pay_end,
        "Renewal",
        &input.payment,
        Vec::new(),
        &ahead,
    )
    .await
    {
        Ok(b) => b,
        Err(msg) => {
            undo.apply(repo_ctx, group_id).await;
            unqueue(queued).await;
            return Err(GroupError::Validation(msg));
        }
    };
    // Each share paid ahead is what a cancelled renewal would refund.
    for &(mid, tx) in &booked.shares {
        if ahead.contains_key(&mid) {
            let _ = crate::repository::subscription_change::link_queued_payments(&repo_ctx.pool, mid, Some(tx), None).await;
        }
    }
    // Whatever a pending registration had paid is spent on this period.
    let _ = repo::set_paid_pending(&repo_ctx.pool, group_id, false).await;
    after_start(repo_ctx, &now_ids).await;
    for &id in &ahead_ids {
        // The door keeps them in past the current end now the next period is paid.
        let _ = crate::service::sync::mark_for_sync(&repo_ctx.pool, "member", id).await;
        crate::service::device_sync::queue_subject_sync_quiet(repo_ctx, "member", id).await;
    }
    let g = get_group(repo_ctx, group_id).await?;
    let detail = report_detail(
        &g,
        &service,
        "active",
        start,
        end,
        Some(&booked),
        input.payment.payment_method_id,
        serde_json::json!({ "left_group": leaving, "renewed_ahead": ahead_names }),
    );
    Ok(StartReport { group: g, detail })
}

/// Adds someone to a group to correct a mistake at the desk: they move onto the
/// group's plan from `subscription_start_date`, nothing is charged, and nobody else
/// in the group changes. Only while the group has room.
pub async fn add_member(
    repo_ctx: &RepositoryContext,
    group_id: i64,
    input: AddMemberInput,
) -> Result<MemberGroupDto, GroupError> {
    let group = repo::get_group(&repo_ctx.pool, group_id).await?;
    let Some(service_id) = group.service_id else {
        return Err(GroupError::Validation("This group has no plan to put them on".into()));
    };
    let service = service_repo::get_service_by_id(&repo_ctx.pool, service_id)
        .await
        .map_err(|_| GroupError::Validation("The group's plan was not found".into()))?;
    let Some(size) = service.group_size else {
        return Err(GroupError::Validation(format!("'{}' is not a group plan", service.name)));
    };
    // The same ceiling `group_plan` puts on an open-ended group.
    let capacity = if service.group_open_ended { 50 } else { size };
    let start = input.subscription_start_date;
    let end = start + chrono::Duration::days(service.period);
    repo::add_member(&repo_ctx.pool, group_id, input.member_id, service.id, capacity, start, end).await?;
    after_start(repo_ctx, &[input.member_id]).await;
    get_group(repo_ctx, group_id).await
}

/// Groups people who already registered, typically before group plans existed. No
/// payment is booked: they paid through whatever path they came in by.
pub async fn assign_existing(
    repo_ctx: &RepositoryContext,
    input: AssignExistingInput,
) -> Result<StartReport, GroupError> {
    if !crate::repository::settings::group_assign_enabled(&repo_ctx.pool).await? {
        return Err(GroupError::Validation(
            "Grouping existing members is switched off. A manager can turn it on in Settings.".into(),
        ));
    }
    let name = input.name.trim();
    if name.is_empty() {
        return Err(GroupError::Validation("Group name is required".into()));
    }
    distinct(&input.member_ids)?;
    let (service, _) = group_plan(repo_ctx, input.service_id, input.member_ids.len()).await?;
    let start = input.subscription_start_date;
    let end = start + chrono::Duration::days(service.period);

    let group_id = repo::start_period(
        &repo_ctx.pool,
        repo::StartPeriod {
            group_id: None,
            name,
            notes: input.notes.as_deref().map(str::trim).filter(|s| !s.is_empty()),
            service_id: service.id,
            member_ids: &input.member_ids,
            start,
            end,
            allowed_statuses: ASSIGNABLE,
            status: "active",
            keep_ids: &[],
        },
    )
    .await?;

    after_start(repo_ctx, &input.member_ids).await;
    let group = get_group(repo_ctx, group_id).await?;
    let detail = report_detail(
        &group,
        &service,
        "active",
        start,
        end,
        None,
        None,
        serde_json::json!({ "payment": "none (existing members)" }),
    );
    Ok(StartReport { group, detail })
}

#[cfg(test)]
mod tests {
    use super::split_evenly;

    #[test]
    fn shares_add_back_up_to_the_whole() {
        let parts = split_evenly(100.0, 3);
        assert_eq!(parts, vec![33.34, 33.33, 33.33]);
        let sum: f64 = parts.iter().sum();
        assert!((sum - 100.0).abs() < 1e-9);
    }

    #[test]
    fn nothing_to_split_is_all_zeros() {
        assert_eq!(split_evenly(0.0, 2), vec![0.0, 0.0]);
    }
}
