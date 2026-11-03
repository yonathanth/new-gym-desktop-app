-- SMS through SMS Ethiopia, with every kind of message switched on or off in Settings.
--
-- The API key stays in sms_afro_token (the column name predates the switch); the
-- sender name now comes from the SMS Ethiopia campaign the key belongs to, so
-- sms_sender_name and sms_identifier_id are no longer read.
--
-- sms_welcome_enabled, sms_thank_you_enabled, sms_progress_enabled: when on, the
-- "send SMS" box in the member, payment, renewal and measurement forms starts ticked;
-- when off, the box is hidden and that message is never sent.
--
-- sms_renewal_last_run holds the local date of the last automatic renewal-reminder
-- run, so a day is covered once even if the app is restarted, and still covered if
-- it opens after 9:00.

ALTER TABLE system_settings ADD COLUMN sms_welcome_enabled INTEGER NOT NULL DEFAULT 0;
ALTER TABLE system_settings ADD COLUMN sms_thank_you_enabled INTEGER NOT NULL DEFAULT 0;
ALTER TABLE system_settings ADD COLUMN sms_progress_enabled INTEGER NOT NULL DEFAULT 0;
ALTER TABLE system_settings ADD COLUMN sms_renewal_last_run TEXT;
