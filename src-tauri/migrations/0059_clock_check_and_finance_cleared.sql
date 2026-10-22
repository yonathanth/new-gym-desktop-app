-- When the finance records were last exported and cleared, so the finance page can say
-- that what it shows starts there rather than looking like the gym's whole history.
ALTER TABLE system_settings ADD COLUMN finance_cleared_at DATETIME;

-- The start-up warning when the computer's date looks wrong. On by default; an admin
-- can switch it off.
ALTER TABLE system_settings ADD COLUMN clock_check_enabled INTEGER NOT NULL DEFAULT 1;

-- The latest time the app trusted. Moved forward only while the date looks right, so
-- a wrong date someone chose to carry on with never becomes the new reference.
ALTER TABLE system_settings ADD COLUMN clock_last_trusted_at DATETIME;
