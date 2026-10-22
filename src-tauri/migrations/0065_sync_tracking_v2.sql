-- Cloud sync, second version: every table the website shows is tracked, and deletions
-- reach the website too.
--
-- sync_status / last_synced_at work as on the original synced tables: 'pending' or a
-- NULL last_synced_at means the row still has to go. sync_rev counts changes, so a row
-- edited while its copy was on the way is not marked synced by that earlier copy.
--
-- The triggers that keep these columns up to date are created by the app at startup
-- (db::sync_triggers), from each table's current columns, because a migration that
-- rebuilds a table drops its triggers.

ALTER TABLE service ADD COLUMN sync_rev INTEGER NOT NULL DEFAULT 0;
ALTER TABLE member ADD COLUMN sync_rev INTEGER NOT NULL DEFAULT 0;
ALTER TABLE attendance ADD COLUMN sync_rev INTEGER NOT NULL DEFAULT 0;
ALTER TABLE "transaction" ADD COLUMN sync_rev INTEGER NOT NULL DEFAULT 0;
ALTER TABLE health_metric_history ADD COLUMN sync_rev INTEGER NOT NULL DEFAULT 0;
ALTER TABLE staff ADD COLUMN sync_rev INTEGER NOT NULL DEFAULT 0;
ALTER TABLE staff_attendance ADD COLUMN sync_rev INTEGER NOT NULL DEFAULT 0;

-- Rows already synced lack the columns the website has gained since (discounts, add-on
-- and drop-in links, trainer, freeze rules, staff status), so they are sent once more.
UPDATE service SET sync_status = 'pending';
UPDATE member SET sync_status = 'pending';
UPDATE "transaction" SET sync_status = 'pending';
UPDATE staff SET sync_status = 'pending';

ALTER TABLE additional_service ADD COLUMN sync_status TEXT DEFAULT 'pending';
ALTER TABLE additional_service ADD COLUMN last_synced_at DATETIME;
ALTER TABLE additional_service ADD COLUMN sync_rev INTEGER NOT NULL DEFAULT 0;

ALTER TABLE additional_service_variant ADD COLUMN sync_status TEXT DEFAULT 'pending';
ALTER TABLE additional_service_variant ADD COLUMN last_synced_at DATETIME;
ALTER TABLE additional_service_variant ADD COLUMN sync_rev INTEGER NOT NULL DEFAULT 0;

ALTER TABLE member_additional_subscription ADD COLUMN sync_status TEXT DEFAULT 'pending';
ALTER TABLE member_additional_subscription ADD COLUMN last_synced_at DATETIME;
ALTER TABLE member_additional_subscription ADD COLUMN sync_rev INTEGER NOT NULL DEFAULT 0;

ALTER TABLE usage_service ADD COLUMN sync_status TEXT DEFAULT 'pending';
ALTER TABLE usage_service ADD COLUMN last_synced_at DATETIME;
ALTER TABLE usage_service ADD COLUMN sync_rev INTEGER NOT NULL DEFAULT 0;

ALTER TABLE service_usage ADD COLUMN sync_status TEXT DEFAULT 'pending';
ALTER TABLE service_usage ADD COLUMN last_synced_at DATETIME;
ALTER TABLE service_usage ADD COLUMN sync_rev INTEGER NOT NULL DEFAULT 0;

ALTER TABLE discount ADD COLUMN sync_status TEXT DEFAULT 'pending';
ALTER TABLE discount ADD COLUMN last_synced_at DATETIME;
ALTER TABLE discount ADD COLUMN sync_rev INTEGER NOT NULL DEFAULT 0;

ALTER TABLE finance_cut ADD COLUMN sync_status TEXT DEFAULT 'pending';
ALTER TABLE finance_cut ADD COLUMN last_synced_at DATETIME;
ALTER TABLE finance_cut ADD COLUMN sync_rev INTEGER NOT NULL DEFAULT 0;

ALTER TABLE member_group ADD COLUMN sync_status TEXT DEFAULT 'pending';
ALTER TABLE member_group ADD COLUMN last_synced_at DATETIME;
ALTER TABLE member_group ADD COLUMN sync_rev INTEGER NOT NULL DEFAULT 0;

ALTER TABLE member_group_member ADD COLUMN sync_status TEXT DEFAULT 'pending';
ALTER TABLE member_group_member ADD COLUMN last_synced_at DATETIME;
ALTER TABLE member_group_member ADD COLUMN sync_rev INTEGER NOT NULL DEFAULT 0;

ALTER TABLE freeze_history ADD COLUMN sync_status TEXT DEFAULT 'pending';
ALTER TABLE freeze_history ADD COLUMN last_synced_at DATETIME;
ALTER TABLE freeze_history ADD COLUMN sync_rev INTEGER NOT NULL DEFAULT 0;

ALTER TABLE member_plan_history ADD COLUMN sync_status TEXT DEFAULT 'pending';
ALTER TABLE member_plan_history ADD COLUMN last_synced_at DATETIME;
ALTER TABLE member_plan_history ADD COLUMN sync_rev INTEGER NOT NULL DEFAULT 0;

ALTER TABLE member_relation ADD COLUMN sync_status TEXT DEFAULT 'pending';
ALTER TABLE member_relation ADD COLUMN last_synced_at DATETIME;
ALTER TABLE member_relation ADD COLUMN sync_rev INTEGER NOT NULL DEFAULT 0;

ALTER TABLE schedule ADD COLUMN sync_status TEXT DEFAULT 'pending';
ALTER TABLE schedule ADD COLUMN last_synced_at DATETIME;
ALTER TABLE schedule ADD COLUMN sync_rev INTEGER NOT NULL DEFAULT 0;

ALTER TABLE schedule_item ADD COLUMN sync_status TEXT DEFAULT 'pending';
ALTER TABLE schedule_item ADD COLUMN last_synced_at DATETIME;
ALTER TABLE schedule_item ADD COLUMN sync_rev INTEGER NOT NULL DEFAULT 0;

-- Rows deleted after they reached the website, waiting to be deleted there too.
-- local_id is the row's id here, except for potential_customer where it is the
-- cloud id (leads come from the website).
CREATE TABLE IF NOT EXISTS sync_deletion (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  entity TEXT NOT NULL,
  local_id INTEGER NOT NULL,
  deleted_at DATETIME DEFAULT CURRENT_TIMESTAMP NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_sync_deletion_entity ON sync_deletion(entity, local_id);

-- The sync protocol the website last reported (0 = not asked yet). When it rises to 2,
-- rows sent under protocol 1 went without their newer fields and are sent again.
ALTER TABLE sync_state ADD COLUMN api_protocol INTEGER NOT NULL DEFAULT 0;

-- The lead status last reported to the website; differs from status until it is sent.
ALTER TABLE potential_customer ADD COLUMN cloud_status_pushed TEXT;
UPDATE potential_customer SET cloud_status_pushed = 'pending';
