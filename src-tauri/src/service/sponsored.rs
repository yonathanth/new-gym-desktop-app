//! Sponsored plans, add-ons and drop-in types.
//!
//! A sponsored offering is one the gym gives on someone else's account. Anyone may see
//! one, but putting a person on it is for admins and for accounts holding
//! `services.sponsored.assign` (see permissions). The flag is a column on each catalog
//! table (0085). It syncs with the row, so the website can keep sponsored plans and
//! add-ons off its public price list and out of online sales.

use serde::Serialize;
use sqlx::SqlitePool;

pub const ASSIGN_PERM: &str = "services.sponsored.assign";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Plan,
    Addon,
    DropIn,
}

impl Kind {
    pub fn parse(s: &str) -> Option<Kind> {
        match s {
            "service" => Some(Kind::Plan),
            "additional_service" => Some(Kind::Addon),
            "usage_service" => Some(Kind::DropIn),
            _ => None,
        }
    }

    fn table(self) -> &'static str {
        match self {
            Kind::Plan => "service",
            Kind::Addon => "additional_service",
            Kind::DropIn => "usage_service",
        }
    }

    pub fn noun(self) -> &'static str {
        match self {
            Kind::Plan => "plan",
            Kind::Addon => "add-on",
            Kind::DropIn => "drop-in",
        }
    }
}

/// The ids of every sponsored offering, by kind.
#[derive(Debug, Default, Serialize)]
pub struct SponsoredIds {
    pub plans: Vec<i64>,
    pub addons: Vec<i64>,
    pub dropins: Vec<i64>,
}

async fn ids(pool: &SqlitePool, kind: Kind) -> Result<Vec<i64>, sqlx::Error> {
    sqlx::query_scalar(&format!("SELECT id FROM {} WHERE is_sponsored = 1 ORDER BY id", kind.table()))
        .fetch_all(pool)
        .await
}

pub async fn list(pool: &SqlitePool) -> Result<SponsoredIds, sqlx::Error> {
    Ok(SponsoredIds {
        plans: ids(pool, Kind::Plan).await?,
        addons: ids(pool, Kind::Addon).await?,
        dropins: ids(pool, Kind::DropIn).await?,
    })
}

/// The offering's name when it is sponsored, `None` when it is not (or does not exist).
pub async fn sponsored_name(pool: &SqlitePool, kind: Kind, id: i64) -> Result<Option<String>, sqlx::Error> {
    sqlx::query_scalar(&format!("SELECT name FROM {} WHERE id = ? AND is_sponsored = 1", kind.table()))
        .bind(id)
        .fetch_optional(pool)
        .await
}

/// The add-on behind one member's add-on subscription.
pub async fn addon_of_subscription(pool: &SqlitePool, subscription_id: i64) -> Result<Option<i64>, sqlx::Error> {
    sqlx::query_scalar("SELECT additional_service_id FROM member_additional_subscription WHERE id = ?")
        .bind(subscription_id)
        .fetch_optional(pool)
        .await
}

/// Turns the flag on or off. Returns the offering's name, or `None` when there is no
/// such offering. The sync triggers queue the row, so the website hears of it.
pub async fn set(pool: &SqlitePool, kind: Kind, id: i64, on: bool) -> Result<Option<String>, sqlx::Error> {
    sqlx::query_scalar(&format!(
        "UPDATE {} SET is_sponsored = ? WHERE id = ? RETURNING name",
        kind.table()
    ))
    .bind(on as i64)
    .bind(id)
    .fetch_optional(pool)
    .await
}

#[cfg(test)]
mod tests {
    use super::*;

    fn block_on<F: std::future::Future>(fut: F) -> F::Output {
        tokio::runtime::Runtime::new().expect("tokio runtime").block_on(fut)
    }

    #[test]
    fn flag_round_trips_for_every_kind() {
        block_on(async {
            let pool = crate::db::test_pool().await;
            let plan: i64 = sqlx::query_scalar(
                "INSERT INTO service (name, period, price, category, usage_type, status)
                 VALUES ('Partner plan', 30, 0, 'monthly', 'unlimited', 'active') RETURNING id",
            )
            .fetch_one(&pool)
            .await
            .unwrap();
            let addon: i64 = sqlx::query_scalar(
                "INSERT INTO additional_service (name, category, price) VALUES ('Sauna', 'recovery_wellness', 200) RETURNING id",
            )
            .fetch_one(&pool)
            .await
            .unwrap();
            let dropin: i64 = sqlx::query_scalar(
                "INSERT INTO usage_service (name, category, price) VALUES ('Day pass', 'daily_pass', 100) RETURNING id",
            )
            .fetch_one(&pool)
            .await
            .unwrap();

            // New rows start unsponsored.
            assert!(sponsored_name(&pool, Kind::Plan, plan).await.unwrap().is_none());

            assert_eq!(set(&pool, Kind::Plan, plan, true).await.unwrap().as_deref(), Some("Partner plan"));
            set(&pool, Kind::Addon, addon, true).await.unwrap();
            set(&pool, Kind::DropIn, dropin, true).await.unwrap();
            let all = list(&pool).await.unwrap();
            assert_eq!((all.plans, all.addons, all.dropins), (vec![plan], vec![addon], vec![dropin]));
            assert_eq!(sponsored_name(&pool, Kind::Plan, plan).await.unwrap().as_deref(), Some("Partner plan"));

            set(&pool, Kind::Plan, plan, false).await.unwrap();
            assert!(sponsored_name(&pool, Kind::Plan, plan).await.unwrap().is_none());
            assert!(set(&pool, Kind::Plan, 999_999, true).await.unwrap().is_none());
        });
    }
}
