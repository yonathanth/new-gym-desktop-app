-- Cloud sync, third version: the rest of the app's own data reaches the website, and
-- notifications say who made the change.
--
-- Every table below is sent whole as a generic record, like the tables added in 0065,
-- apart from what db::sync_triggers keeps local: login PINs, licence and API keys, the
-- door terminal's comm key, and the door log's granted scans (attendance has those).
-- Biometric templates and the device queues are not synced at all.
--
-- The rows already here are sent once, as the defaults below leave them pending.

ALTER TABLE audit_log ADD COLUMN sync_status TEXT DEFAULT 'pending';
ALTER TABLE audit_log ADD COLUMN last_synced_at DATETIME;
ALTER TABLE audit_log ADD COLUMN sync_rev INTEGER NOT NULL DEFAULT 0;

ALTER TABLE income_category ADD COLUMN sync_status TEXT DEFAULT 'pending';
ALTER TABLE income_category ADD COLUMN last_synced_at DATETIME;
ALTER TABLE income_category ADD COLUMN sync_rev INTEGER NOT NULL DEFAULT 0;

ALTER TABLE expense_category ADD COLUMN sync_status TEXT DEFAULT 'pending';
ALTER TABLE expense_category ADD COLUMN last_synced_at DATETIME;
ALTER TABLE expense_category ADD COLUMN sync_rev INTEGER NOT NULL DEFAULT 0;

ALTER TABLE staff_role ADD COLUMN sync_status TEXT DEFAULT 'pending';
ALTER TABLE staff_role ADD COLUMN last_synced_at DATETIME;
ALTER TABLE staff_role ADD COLUMN sync_rev INTEGER NOT NULL DEFAULT 0;

ALTER TABLE subscription_correction ADD COLUMN sync_status TEXT DEFAULT 'pending';
ALTER TABLE subscription_correction ADD COLUMN last_synced_at DATETIME;
ALTER TABLE subscription_correction ADD COLUMN sync_rev INTEGER NOT NULL DEFAULT 0;

ALTER TABLE member_plan_change ADD COLUMN sync_status TEXT DEFAULT 'pending';
ALTER TABLE member_plan_change ADD COLUMN last_synced_at DATETIME;
ALTER TABLE member_plan_change ADD COLUMN sync_rev INTEGER NOT NULL DEFAULT 0;

ALTER TABLE member_queued_plan ADD COLUMN sync_status TEXT DEFAULT 'pending';
ALTER TABLE member_queued_plan ADD COLUMN last_synced_at DATETIME;
ALTER TABLE member_queued_plan ADD COLUMN sync_rev INTEGER NOT NULL DEFAULT 0;

ALTER TABLE plan_change_policy ADD COLUMN sync_status TEXT DEFAULT 'pending';
ALTER TABLE plan_change_policy ADD COLUMN last_synced_at DATETIME;
ALTER TABLE plan_change_policy ADD COLUMN sync_rev INTEGER NOT NULL DEFAULT 0;

ALTER TABLE health_metric_reminders ADD COLUMN sync_status TEXT DEFAULT 'pending';
ALTER TABLE health_metric_reminders ADD COLUMN last_synced_at DATETIME;
ALTER TABLE health_metric_reminders ADD COLUMN sync_rev INTEGER NOT NULL DEFAULT 0;

ALTER TABLE health_metric_standards ADD COLUMN sync_status TEXT DEFAULT 'pending';
ALTER TABLE health_metric_standards ADD COLUMN last_synced_at DATETIME;
ALTER TABLE health_metric_standards ADD COLUMN sync_rev INTEGER NOT NULL DEFAULT 0;

ALTER TABLE sms_message ADD COLUMN sync_status TEXT DEFAULT 'pending';
ALTER TABLE sms_message ADD COLUMN last_synced_at DATETIME;
ALTER TABLE sms_message ADD COLUMN sync_rev INTEGER NOT NULL DEFAULT 0;

ALTER TABLE discount_target ADD COLUMN sync_status TEXT DEFAULT 'pending';
ALTER TABLE discount_target ADD COLUMN last_synced_at DATETIME;
ALTER TABLE discount_target ADD COLUMN sync_rev INTEGER NOT NULL DEFAULT 0;

ALTER TABLE finance_cut_target ADD COLUMN sync_status TEXT DEFAULT 'pending';
ALTER TABLE finance_cut_target ADD COLUMN last_synced_at DATETIME;
ALTER TABLE finance_cut_target ADD COLUMN sync_rev INTEGER NOT NULL DEFAULT 0;

ALTER TABLE member_addon_period ADD COLUMN sync_status TEXT DEFAULT 'pending';
ALTER TABLE member_addon_period ADD COLUMN last_synced_at DATETIME;
ALTER TABLE member_addon_period ADD COLUMN sync_rev INTEGER NOT NULL DEFAULT 0;

ALTER TABLE door_event_log ADD COLUMN sync_status TEXT DEFAULT 'pending';
ALTER TABLE door_event_log ADD COLUMN last_synced_at DATETIME;
ALTER TABLE door_event_log ADD COLUMN sync_rev INTEGER NOT NULL DEFAULT 0;

ALTER TABLE app_user ADD COLUMN sync_status TEXT DEFAULT 'pending';
ALTER TABLE app_user ADD COLUMN last_synced_at DATETIME;
ALTER TABLE app_user ADD COLUMN sync_rev INTEGER NOT NULL DEFAULT 0;

ALTER TABLE system_settings ADD COLUMN sync_status TEXT DEFAULT 'pending';
ALTER TABLE system_settings ADD COLUMN last_synced_at DATETIME;
ALTER TABLE system_settings ADD COLUMN sync_rev INTEGER NOT NULL DEFAULT 0;

ALTER TABLE device_terminal ADD COLUMN sync_status TEXT DEFAULT 'pending';
ALTER TABLE device_terminal ADD COLUMN last_synced_at DATETIME;
ALTER TABLE device_terminal ADD COLUMN sync_rev INTEGER NOT NULL DEFAULT 0;

ALTER TABLE "notification" ADD COLUMN sync_status TEXT DEFAULT 'pending';
ALTER TABLE "notification" ADD COLUMN last_synced_at DATETIME;
ALTER TABLE "notification" ADD COLUMN sync_rev INTEGER NOT NULL DEFAULT 0;

-- Who made the change behind a notification, and the audit entry that records it.
-- Filled in by service::audit when the entry is written, moments after the change.
ALTER TABLE sync_event ADD COLUMN audit_id INTEGER;
ALTER TABLE sync_event ADD COLUMN actor_user_id INTEGER;
ALTER TABLE sync_event ADD COLUMN actor_username TEXT;
ALTER TABLE sync_event ADD COLUMN actor_role TEXT;
