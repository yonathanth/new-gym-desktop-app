-- Day passes on DS-F881 terminals.
--   day_pass_access_hours: how long a day pass opens the door, in hours after it is
--     bought. The terminals enforce it themselves through each pass's expiry time.
--   day_pass_pin_length: how many digits a walk-in's door PIN has (4 or 6).
--
-- Additive only: two columns with defaults, so every existing row reads 8 hours and
-- 6 digits, and older builds, which never select them, are unaffected. No existing
-- value is changed.
ALTER TABLE system_settings ADD COLUMN day_pass_access_hours INTEGER NOT NULL DEFAULT 8;
ALTER TABLE system_settings ADD COLUMN day_pass_pin_length INTEGER NOT NULL DEFAULT 6;
