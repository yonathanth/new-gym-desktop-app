-- What the terminal says it holds for a person.
--
-- The device volunteers its own user rows (table=tabledata&tablename=user), and
-- those were only being written to the activity log. Keeping them means the member
-- screen can show the device's version of the record beside the app's, so a
-- mismatch is visible where someone would actually notice it rather than needing a
-- walk to the terminal.
ALTER TABLE device_enrollment ADD COLUMN device_name TEXT;
ALTER TABLE device_enrollment ADD COLUMN device_start_time TEXT;
ALTER TABLE device_enrollment ADD COLUMN device_end_time TEXT;
ALTER TABLE device_enrollment ADD COLUMN device_disabled INTEGER;
ALTER TABLE device_enrollment ADD COLUMN device_snapshot_at DATETIME;
