-- Add sync tracking to staff and staff_attendance for desktop-to-API sync
ALTER TABLE staff ADD COLUMN sync_status TEXT DEFAULT 'pending';
ALTER TABLE staff ADD COLUMN last_synced_at DATETIME;
UPDATE staff SET sync_status = 'pending' WHERE sync_status IS NULL;
CREATE INDEX IF NOT EXISTS idx_staff_sync_status ON staff(sync_status);

ALTER TABLE staff_attendance ADD COLUMN sync_status TEXT DEFAULT 'pending';
ALTER TABLE staff_attendance ADD COLUMN last_synced_at DATETIME;
UPDATE staff_attendance SET sync_status = 'pending' WHERE sync_status IS NULL;
CREATE INDEX IF NOT EXISTS idx_staff_attendance_sync_status ON staff_attendance(sync_status);
