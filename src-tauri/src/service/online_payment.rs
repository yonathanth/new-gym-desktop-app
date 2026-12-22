//! Memberships paid online on the website: members' renewals, and new people joining.
//! Collected into an inbox and applied or rejected by staff; nothing here changes a
//! member, registers one or books money on its own.
//!
//! Keep every row: never add a cleanup that deletes online payments, nor the attendance
//! that shows the period was used. The SantimPay agreement (§12) requires transaction
//! records, and proof the service was delivered, to be kept for at least a year.

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use sqlx::{FromRow, SqlitePool};

use crate::repository::RepositoryContext;
use crate::service::status::{Prepaid, StatusError};

#[derive(Debug, Clone, Serialize, FromRow)]
pub struct OnlinePayment {
    pub id: i64,
    pub reference: String,
    /// renewal | join
    pub kind: String,
    /// Empty for a join until it is applied and the member exists
    pub member_id: Option<i64>,
    pub member_name: String,
    pub contact_phone: Option<String>,
    pub email: Option<String>,
    pub potential_customer_cloud_id: Option<i64>,
    pub service_id: i64,
    pub service_name: String,
    pub service_period: i64,
    pub amount: f64,
    pub paid_via: Option<String>,
    pub phone_number: Option<String>,
    pub provider_txn_id: Option<String>,
    pub paid_at: Option<DateTime<Utc>>,
    pub status: String,
    pub decided_by: Option<String>,
    pub decided_at: Option<DateTime<Utc>>,
    pub note: Option<String>,
    pub transaction_id: Option<i64>,
    pub collected_at: DateTime<Utc>,
}

/// An inbox row with what staff need to decide: the member as they are now.
#[derive(Debug, Serialize)]
pub struct OnlinePaymentView {
    #[serde(flatten)]
    pub payment: OnlinePayment,
    pub member_status: Option<String>,
    pub member_end_date: Option<DateTime<Utc>>,
    /// The plan's price today; differs from `amount` when it changed after paying
    pub current_price: Option<f64>,
    pub has_queued_renewal: bool,
    /// A join whose number already belongs to a member here: likely a duplicate
    pub phone_member: Option<String>,
}

#[derive(Debug, Deserialize)]
struct WebOnlinePayment {
    reference: String,
    #[serde(default = "renewal")]
    kind: String,
    #[serde(rename = "memberLocalId")]
    member_id: Option<i64>,
    #[serde(rename = "memberName")]
    member_name: String,
    #[serde(rename = "contactPhone", default)]
    contact_phone: Option<String>,
    #[serde(rename = "contactEmail", default)]
    email: Option<String>,
    #[serde(rename = "potentialCustomerId", default)]
    potential_customer_cloud_id: Option<i64>,
    #[serde(rename = "serviceLocalId")]
    service_id: i64,
    #[serde(rename = "serviceName")]
    service_name: String,
    #[serde(rename = "servicePeriod")]
    service_period: i64,
    amount: f64,
    #[serde(rename = "paidVia")]
    paid_via: Option<String>,
    #[serde(rename = "phoneNumber")]
    phone_number: Option<String>,
    #[serde(rename = "providerTxnId")]
    provider_txn_id: Option<String>,
    #[serde(rename = "paidAt")]
    paid_at: Option<DateTime<Utc>>,
}

fn renewal() -> String {
    "renewal".into()
}

const COLUMNS: &str = "id, reference, kind, member_id, member_name, contact_phone, email, potential_customer_cloud_id,
                service_id, service_name, service_period, amount, paid_via, phone_number, provider_txn_id, paid_at,
                status, decided_by, decided_at, note, transaction_id, collected_at";

/// The website keeps numbers as +2519XXXXXXXX; members here are written 09XXXXXXXX.
fn local_phone(raw: &str) -> String {
    let digits: String = raw.chars().filter(|c| c.is_ascii_digit()).collect();
    match digits.len() {
        12 if digits.starts_with("251") => format!("0{}", &digits[3..]),
        9 => format!("0{}", digits),
        _ => digits,
    }
}

fn db(e: sqlx::Error) -> StatusError {
    log::error!("[ONLINE-PAY] {}", e);
    StatusError::Database
}

pub async fn list(pool: &SqlitePool, status: Option<&str>) -> Result<Vec<OnlinePaymentView>, StatusError> {
    let rows: Vec<OnlinePayment> = sqlx::query_as(&format!(
        "SELECT {COLUMNS}
           FROM online_payment WHERE (? IS NULL OR status = ?)
          ORDER BY CASE status WHEN 'waiting' THEN 0 WHEN 'rejected' THEN 1 ELSE 2 END, id DESC
          LIMIT 300"
    ))
    .bind(status)
    .bind(status)
    .fetch_all(pool)
    .await
    .map_err(db)?;
    let mut out = Vec::with_capacity(rows.len());
    for p in rows {
        let member: Option<(String, DateTime<Utc>)> = match p.member_id {
            Some(id) => sqlx::query_as("SELECT status, subscription_end_date FROM member WHERE id = ?")
                .bind(id)
                .fetch_optional(pool)
                .await
                .map_err(db)?,
            None => None,
        };
        let current_price: Option<f64> = sqlx::query_scalar("SELECT price FROM service WHERE id = ?")
            .bind(p.service_id)
            .fetch_optional(pool)
            .await
            .map_err(db)?;
        let has_queued_renewal = match p.member_id {
            Some(id) => crate::repository::subscription_change::queued_plan(pool, id)
                .await
                .map_err(db)?
                .is_some(),
            None => false,
        };
        let phone_member: Option<String> = match (&p.kind[..], p.status.as_str(), p.contact_phone.as_deref()) {
            ("join", "waiting", Some(phone)) => {
                let key: String = local_phone(phone).chars().rev().take(9).collect::<Vec<_>>().into_iter().rev().collect();
                sqlx::query_scalar(
                    "SELECT full_name FROM member
                      WHERE substr(replace(replace(replace(phone_number, ' ', ''), '-', ''), '+', ''), -9) = ?
                      LIMIT 1",
                )
                .bind(key)
                .fetch_optional(pool)
                .await
                .map_err(db)?
            }
            _ => None,
        };
        out.push(OnlinePaymentView {
            member_status: member.as_ref().map(|m| m.0.clone()),
            member_end_date: member.map(|m| m.1),
            current_price,
            has_queued_renewal,
            phone_member,
            payment: p,
        });
    }
    Ok(out)
}

pub async fn waiting_count(pool: &SqlitePool) -> Result<i64, StatusError> {
    sqlx::query_scalar("SELECT COUNT(*) FROM online_payment WHERE status IN ('waiting', 'rejected')")
        .fetch_one(pool)
        .await
        .map_err(db)
}

async fn get(pool: &SqlitePool, id: i64) -> Result<OnlinePayment, StatusError> {
    sqlx::query_as(&format!("SELECT {COLUMNS} FROM online_payment WHERE id = ?"))
    .bind(id)
    .fetch_optional(pool)
    .await
    .map_err(db)?
    .ok_or(StatusError::NotFound)
}

/// Starts the period the member paid for: queued behind the current one while they are
/// still on it, from today when it has ended. A join registers the person as a new
/// member starting today. The online payment is recorded as the plan's payment
/// (SantimPay, dated when they paid); nothing is charged again.
pub async fn apply(repo: &RepositoryContext, id: i64, by: Option<&str>) -> Result<OnlinePayment, StatusError> {
    let p = get(&repo.pool, id).await?;
    if p.status != "waiting" {
        return Err(StatusError::InvalidTransition(format!("This payment is already {}", p.status)));
    }
    let method: Option<i64> = sqlx::query_scalar("SELECT id FROM payment_method WHERE name = 'SantimPay'")
        .fetch_optional(&repo.pool)
        .await
        .map_err(db)?;
    let prepaid = Prepaid {
        amount: p.amount,
        paid_at: p.paid_at.unwrap_or_else(Utc::now),
        payment_method_id: method,
        note: format!(
            "Paid online via {} (SantimPay ref {}{})",
            p.paid_via.as_deref().unwrap_or("SantimPay"),
            p.reference,
            p.provider_txn_id.as_deref().map(|t| format!(", txn {}", t)).unwrap_or_default()
        ),
    };
    let member_id = match p.member_id {
        Some(member_id) => member_id,
        None => return apply_join(repo, &p, prepaid, method, by).await,
    };
    let member = crate::service::member::get_member_by_id(repo, member_id).await?;
    if member.status == "active" || member.status == "frozen" {
        crate::service::renewal::renew_ahead(
            repo,
            member_id,
            crate::service::renewal::RenewAheadInput {
                new_service_id: p.service_id,
                payment_method_id: method,
                includes_trainer: None,
                trainer_add_on_amount: None,
                discount_code: None,
                prepaid: Some(prepaid),
            },
            by,
        )
        .await?;
    } else {
        crate::service::status::reactivate_member(
            repo,
            member_id,
            crate::service::status::ReactivateMemberInput {
                new_service_id: p.service_id,
                subscription_start_date: Utc::now(),
                payment_method_id: method,
                includes_trainer: None,
                trainer_add_on_amount: None,
                discount_code: None,
                prepaid: Some(prepaid),
            },
        )
        .await?;
    }
    // The renewal just booked carries this payment's reference in its notes.
    let tx: Option<i64> = sqlx::query_scalar(
        "SELECT id FROM \"transaction\" WHERE member_id = ? AND notes LIKE ? ORDER BY id DESC LIMIT 1",
    )
    .bind(member_id)
    .bind(format!("%{}%", p.reference))
    .fetch_optional(&repo.pool)
    .await
    .map_err(db)?;
    mark_applied(repo, id, member_id, tx, by).await
}

async fn mark_applied(
    repo: &RepositoryContext,
    id: i64,
    member_id: i64,
    tx: Option<i64>,
    by: Option<&str>,
) -> Result<OnlinePayment, StatusError> {
    sqlx::query(
        "UPDATE online_payment SET status = 'applied', decided_by = ?, decided_at = CURRENT_TIMESTAMP,
                transaction_id = ?, member_id = ? WHERE id = ? AND status = 'waiting'",
    )
    .bind(by)
    .bind(tx)
    .bind(member_id)
    .bind(id)
    .execute(&repo.pool)
    .await
    .map_err(db)?;
    get(&repo.pool, id).await
}

/// Someone who joined on the website: registered as an active member from today on the
/// plan they paid for, with that payment booked. Their registration, if it has arrived
/// among the leads, is marked converted so no one registers them twice.
async fn apply_join(
    repo: &RepositoryContext,
    p: &OnlinePayment,
    prepaid: Prepaid,
    method: Option<i64>,
    by: Option<&str>,
) -> Result<OnlinePayment, StatusError> {
    let phone = local_phone(p.contact_phone.as_deref().or(p.phone_number.as_deref()).unwrap_or_default());
    let member = crate::service::member::create_member(
        repo,
        None,
        crate::service::member::CreateMemberInput {
            full_name: p.member_name.clone(),
            service_id: p.service_id,
            phone_number: phone,
            email: p.email.clone(),
            profile_image_url: None,
            fingerprint_template: None,
            status: Some("active".into()),
            subscription_start_date: Some(Utc::now()),
            payment_method_id: method,
            registration_fee_amount: None,
            includes_trainer: None,
            trainer_add_on_amount: None,
            record_payment: Some(true),
            goals: None,
            blood_type: None,
            age: None,
            height: None,
            telegram_username: None,
            remark: None,
            objective: None,
            heard_from: None,
            discount_code: None,
            prepaid: Some(prepaid),
        },
    )
    .await?;
    if let Some(cloud_id) = p.potential_customer_cloud_id {
        if let Ok(Some(lead)) = crate::repository::potential_customer::find_by_cloud_id(&repo.pool, cloud_id).await {
            if lead.status != "converted" {
                let _ = crate::repository::potential_customer::mark_as_converted(&repo.pool, lead.id, member.id).await;
            }
        }
    }
    let tx: Option<i64> = sqlx::query_scalar(
        "SELECT id FROM \"transaction\" WHERE member_id = ? AND notes LIKE ? ORDER BY id DESC LIMIT 1",
    )
    .bind(member.id)
    .bind(format!("%{}%", p.reference))
    .fetch_optional(&repo.pool)
    .await
    .map_err(db)?;
    mark_applied(repo, p.id, member.id, tx, by).await
}

/// Not applied: the money goes back to the member by hand. Nothing was booked for it.
pub async fn reject(pool: &SqlitePool, id: i64, reason: &str, by: Option<&str>) -> Result<OnlinePayment, StatusError> {
    let reason = reason.trim();
    if reason.is_empty() {
        return Err(StatusError::Validation("Give a reason; the member sees it".into()));
    }
    let done = sqlx::query(
        "UPDATE online_payment SET status = 'rejected', note = ?, decided_by = ?, decided_at = CURRENT_TIMESTAMP
          WHERE id = ? AND status = 'waiting'",
    )
    .bind(reason)
    .bind(by)
    .bind(id)
    .execute(pool)
    .await
    .map_err(db)?;
    if done.rows_affected() == 0 {
        return Err(StatusError::InvalidTransition("Only a waiting payment can be rejected".into()));
    }
    get(pool, id).await
}

/// The money of a rejected payment has been sent back to the member.
pub async fn mark_refunded(pool: &SqlitePool, id: i64, note: Option<&str>, by: Option<&str>) -> Result<OnlinePayment, StatusError> {
    let p = get(pool, id).await?;
    let note = match note.map(str::trim).filter(|n| !n.is_empty()) {
        Some(n) => format!("{} | Refunded: {}", p.note.unwrap_or_default(), n),
        None => p.note.unwrap_or_default(),
    };
    let done = sqlx::query(
        "UPDATE online_payment SET status = 'refunded', note = ?, decided_by = ?, decided_at = CURRENT_TIMESTAMP
          WHERE id = ? AND status = 'rejected'",
    )
    .bind(note)
    .bind(by)
    .bind(id)
    .execute(pool)
    .await
    .map_err(db)?;
    if done.rows_affected() == 0 {
        return Err(StatusError::InvalidTransition("Only a rejected payment can be marked refunded".into()));
    }
    get(pool, id).await
}

/// Fetches newly paid online payments into the inbox, tells the website which arrived,
/// and sends it any decisions it has not heard yet. Returns how many arrived.
pub async fn sync_with_website(repo: &RepositoryContext) -> Result<usize, String> {
    let config = match crate::service::sync::get_sync_config(repo).await {
        Ok(c) => c,
        Err(_) => return Ok(0), // Sync is off: nothing to collect.
    };
    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(30))
        .build()
        .map_err(|e| e.to_string())?;
    let auth = |b: reqwest::RequestBuilder| {
        b.header("Authorization", format!("Bearer {}", config.api_key))
            .header("X-API-Key", &config.api_key)
    };

    let url = crate::service::sync::sync_api_url(&config.api_url, "online-payments/uncollected");
    let resp = auth(client.get(&url)).send().await.map_err(|e| e.to_string())?;
    let mut stored = Vec::new();
    if resp.status().is_success() {
        let rows: Vec<WebOnlinePayment> = resp.json().await.unwrap_or_default();
        for r in rows {
            let done = sqlx::query(
                "INSERT INTO online_payment (reference, kind, member_id, member_name, contact_phone, email,
                        potential_customer_cloud_id, service_id, service_name, service_period, amount, paid_via,
                        phone_number, provider_txn_id, paid_at, reported_status)
                 VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, 'paid')
                 ON CONFLICT(reference) DO NOTHING",
            )
            .bind(&r.reference)
            .bind(&r.kind)
            .bind(r.member_id)
            .bind(&r.member_name)
            .bind(&r.contact_phone)
            .bind(&r.email)
            .bind(r.potential_customer_cloud_id)
            .bind(r.service_id)
            .bind(&r.service_name)
            .bind(r.service_period)
            .bind(r.amount)
            .bind(&r.paid_via)
            .bind(&r.phone_number)
            .bind(&r.provider_txn_id)
            .bind(r.paid_at)
            .execute(&repo.pool)
            .await;
            match done {
                Ok(_) => stored.push(r.reference),
                Err(e) => log::warn!("[ONLINE-PAY] {} not stored: {}", r.reference, e),
            }
        }
    }
    if !stored.is_empty() {
        let ack = crate::service::sync::sync_api_url(&config.api_url, "online-payments/collected");
        let _ = auth(client.post(&ack))
            .json(&serde_json::json!({ "references": stored }))
            .send()
            .await;
    }

    // Decisions made while offline, or whose report failed, go now.
    let unreported: Vec<(String, String, Option<String>, Option<String>, Option<i64>)> = sqlx::query_as(
        "SELECT reference, status, decided_by, note, member_id FROM online_payment
          WHERE status IN ('applied', 'rejected', 'refunded')
            AND COALESCE(reported_status, '') <> status",
    )
    .fetch_all(&repo.pool)
    .await
    .map_err(|e| e.to_string())?;
    for (reference, status, by, note, member_id) in unreported {
        // The website walks paid -> rejected -> refunded one step at a time.
        let steps: &[&str] = match status.as_str() {
            "refunded" => &["rejected", "refunded"],
            "rejected" => &["rejected"],
            _ => &["applied"],
        };
        let mut ok = true;
        for step in steps {
            let url = crate::service::sync::sync_api_url(
                &config.api_url,
                &format!("online-payments/{}/decision", reference),
            );
            let sent = auth(client.post(&url))
                .json(&serde_json::json!({ "status": step, "by": by, "note": note, "memberLocalId": member_id }))
                .send()
                .await;
            ok = matches!(&sent, Ok(r) if r.status().is_success());
            if !ok {
                break;
            }
        }
        if ok {
            let _ = sqlx::query("UPDATE online_payment SET reported_status = ? WHERE reference = ?")
                .bind(&status)
                .bind(&reference)
                .execute(&repo.pool)
                .await;
        }
    }
    Ok(stored.len())
}

/// Every few minutes while the app is open.
pub async fn run_scheduler_loop(repo: RepositoryContext) {
    loop {
        match sync_with_website(&repo).await {
            Ok(n) if n > 0 => log::info!("[ONLINE-PAY] {} online payment(s) collected", n),
            Ok(_) => {}
            Err(e) => log::debug!("[ONLINE-PAY] Not collected: {}", e),
        }
        tokio::time::sleep(std::time::Duration::from_secs(300)).await;
    }
}
