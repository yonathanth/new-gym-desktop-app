-- DS-F881 terminals (several per gym; the app calls each one's HTTP API).
--
-- Additive only: two new columns on device_terminal. No existing row is rewritten,
-- and nothing reads them for the SenseFace or the USB reader, so a gym on either of
-- those is unaffected. Older app versions select device_terminal columns by name,
-- so they ignore both.

-- How far scans have been collected from this terminal: the highest recognition
-- RecordID already read. Scans made while the app was closed are picked up from here
-- on the next start. NULL until the first collection. Changes with every scan, so it
-- stays on this computer (UNSENT_COLUMNS in db/sync_triggers.rs).
ALTER TABLE device_terminal ADD COLUMN last_record_id INTEGER;

-- The terminal the member screen offers for enrolment unless staff pick another.
-- At most one row is set; the app clears the others when one is chosen.
ALTER TABLE device_terminal ADD COLUMN is_enroll_default INTEGER NOT NULL DEFAULT 0;
