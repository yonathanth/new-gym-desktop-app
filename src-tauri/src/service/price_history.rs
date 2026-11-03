//! What each plan, add-on (and its variants) and drop-in type cost, and when.
//!
//! The rows are written by database triggers whenever a price is set (migration 0083),
//! so every path that changes a price is covered without each one remembering to.

use serde::Serialize;
use sqlx::SqlitePool;

#[derive(Debug, Serialize, sqlx::FromRow)]
pub struct PriceHistoryRow {
    pub id: i64,
    pub item_type: String,
    pub item_id: i64,
    /// The variant's name for add-on variants; none for the item itself.
    pub variant_name: Option<String>,
    pub price: f64,
    /// None: the price was already in place when history began (`recorded_at`).
    pub valid_from: Option<String>,
    /// None: still the price today.
    pub valid_to: Option<String>,
    pub changed_by: Option<String>,
    pub recorded_at: String,
}

pub const ITEM_TYPES: &[&str] = &["service", "additional_service", "usage_service"];

/// Newest first. For an add-on this includes its variants' prices too.
pub async fn for_item(pool: &SqlitePool, item_type: &str, item_id: i64) -> Result<Vec<PriceHistoryRow>, sqlx::Error> {
    sqlx::query_as::<_, PriceHistoryRow>(
        "SELECT ph.id, ph.item_type, ph.item_id, v.name AS variant_name, ph.price, \
                ph.valid_from, ph.valid_to, u.username AS changed_by, ph.recorded_at \
           FROM price_history ph \
           LEFT JOIN additional_service_variant v \
             ON ph.item_type = 'additional_service_variant' AND v.id = ph.item_id \
           LEFT JOIN app_user u ON u.id = ph.changed_by \
          WHERE (ph.item_type = ?1 AND ph.item_id = ?2) \
             OR (?1 = 'additional_service' AND ph.item_type = 'additional_service_variant' \
                 AND ph.item_id IN (SELECT id FROM additional_service_variant WHERE additional_service_id = ?2)) \
          ORDER BY COALESCE(ph.valid_from, ph.recorded_at) DESC, ph.id DESC",
    )
    .bind(item_type)
    .bind(item_id)
    .fetch_all(pool)
    .await
}

#[cfg(test)]
mod tests {
    use super::*;

    fn block_on<F: std::future::Future>(fut: F) -> F::Output {
        tokio::runtime::Runtime::new().expect("tokio runtime").block_on(fut)
    }

    #[test]
    fn a_price_change_closes_the_old_price_and_opens_the_new_one() {
        block_on(async {
            let pool = crate::db::test_pool().await;
            let id = sqlx::query(
                "INSERT INTO usage_service (name, category, price) VALUES ('Sauna', 'sauna_steam', 100)",
            )
            .execute(&pool)
            .await
            .unwrap()
            .last_insert_rowid();

            // Saving other fields leaves the history alone.
            sqlx::query("UPDATE usage_service SET name = 'Sauna 30' WHERE id = ?")
                .bind(id)
                .execute(&pool)
                .await
                .unwrap();
            assert_eq!(for_item(&pool, "usage_service", id).await.unwrap().len(), 1);

            sqlx::query("UPDATE usage_service SET price = 150 WHERE id = ?")
                .bind(id)
                .execute(&pool)
                .await
                .unwrap();
            let rows = for_item(&pool, "usage_service", id).await.unwrap();
            assert_eq!(rows.len(), 2);
            assert_eq!(rows.iter().filter(|r| r.valid_to.is_none()).count(), 1);
            let current = rows.iter().find(|r| r.valid_to.is_none()).unwrap();
            assert_eq!(current.price, 150.0);
            let old = rows.iter().find(|r| r.valid_to.is_some()).unwrap();
            assert_eq!(old.price, 100.0);
        });
    }

    #[test]
    fn an_addon_shows_its_variants_prices() {
        block_on(async {
            let pool = crate::db::test_pool().await;
            let addon = sqlx::query("INSERT INTO additional_service (name, category, price) VALUES ('PT', 'personal_trainer', 0)")
                .execute(&pool)
                .await
                .unwrap()
                .last_insert_rowid();
            let variant = sqlx::query(
                "INSERT INTO additional_service_variant (additional_service_id, name, period_days, price) VALUES (?, '1 month', 30, 2000)",
            )
            .bind(addon)
            .execute(&pool)
            .await
            .unwrap()
            .last_insert_rowid();
            sqlx::query("UPDATE additional_service_variant SET price = 2500 WHERE id = ?")
                .bind(variant)
                .execute(&pool)
                .await
                .unwrap();
            let rows = for_item(&pool, "additional_service", addon).await.unwrap();
            let variant_rows: Vec<_> = rows.iter().filter(|r| r.variant_name.as_deref() == Some("1 month")).collect();
            assert_eq!(variant_rows.len(), 2);
        });
    }
}
