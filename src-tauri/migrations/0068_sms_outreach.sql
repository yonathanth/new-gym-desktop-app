-- SMS to members the gym has not seen lately (service::sms_outreach).
--
-- Absent: active members whose last visit was exactly one of sms_absence_days ago
-- (a JSON list, e.g. [3,5,7]), checked once a day.
-- Inactive: members whose membership has lapsed, at least sms_inactive_min_days ago
-- (NULL: all of them), texted once a week or once a month.
--
-- *_last_run hold the local date of the last automatic run, so a day or a period is
-- covered once even if the app is restarted, and still covered if it opens after 9:00.

ALTER TABLE system_settings ADD COLUMN sms_absence_enabled INTEGER NOT NULL DEFAULT 0;
ALTER TABLE system_settings ADD COLUMN sms_absence_days TEXT;
ALTER TABLE system_settings ADD COLUMN sms_absence_template TEXT;
ALTER TABLE system_settings ADD COLUMN sms_absence_last_run TEXT;

ALTER TABLE system_settings ADD COLUMN sms_inactive_enabled INTEGER NOT NULL DEFAULT 0;
ALTER TABLE system_settings ADD COLUMN sms_inactive_frequency TEXT NOT NULL DEFAULT 'monthly';
ALTER TABLE system_settings ADD COLUMN sms_inactive_min_days INTEGER DEFAULT 30;
ALTER TABLE system_settings ADD COLUMN sms_inactive_template TEXT;
ALTER TABLE system_settings ADD COLUMN sms_inactive_last_run TEXT;
