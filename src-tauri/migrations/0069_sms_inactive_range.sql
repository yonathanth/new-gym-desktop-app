-- Inactive-member SMS can target a range: inactive at least sms_inactive_min_days and
-- at most sms_inactive_max_days (NULL: no upper limit).
ALTER TABLE system_settings ADD COLUMN sms_inactive_max_days INTEGER;
