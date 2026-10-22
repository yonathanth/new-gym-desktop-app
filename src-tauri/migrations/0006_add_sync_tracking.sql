-- Add sync tracking columns to tables

-- Add sync tracking to member table
ALTER TABLE member ADD COLUMN sync_status TEXT DEFAULT 'pending';
ALTER TABLE member ADD COLUMN last_synced_at DATETIME;

-- Add sync tracking to attendance table
ALTER TABLE attendance ADD COLUMN sync_status TEXT DEFAULT 'pending';
ALTER TABLE attendance ADD COLUMN last_synced_at DATETIME;

-- Add sync tracking to transaction table
ALTER TABLE "transaction" ADD COLUMN sync_status TEXT DEFAULT 'pending';
ALTER TABLE "transaction" ADD COLUMN last_synced_at DATETIME;

-- Add sync tracking to service table
ALTER TABLE service ADD COLUMN sync_status TEXT DEFAULT 'pending';
ALTER TABLE service ADD COLUMN last_synced_at DATETIME;

-- Create sync_state table for tracking overall sync status
CREATE TABLE IF NOT EXISTS sync_state (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    last_successful_sync DATETIME,
    last_attempted_sync DATETIME,
    sync_in_progress INTEGER DEFAULT 0,
    last_error TEXT,
    created_at DATETIME DEFAULT CURRENT_TIMESTAMP NOT NULL,
    updated_at DATETIME DEFAULT CURRENT_TIMESTAMP NOT NULL
);

-- Initialize sync_state with one row
INSERT INTO sync_state (id) VALUES (1) ON CONFLICT(id) DO NOTHING;

-- Mark all existing records as pending for initial sync
UPDATE member SET sync_status = 'pending' WHERE sync_status IS NULL;
UPDATE attendance SET sync_status = 'pending' WHERE sync_status IS NULL;
UPDATE "transaction" SET sync_status = 'pending' WHERE sync_status IS NULL;
UPDATE service SET sync_status = 'pending' WHERE sync_status IS NULL;

-- Add indexes for sync queries
CREATE INDEX IF NOT EXISTS idx_member_sync_status ON member(sync_status);
CREATE INDEX IF NOT EXISTS idx_attendance_sync_status ON attendance(sync_status);
CREATE INDEX IF NOT EXISTS idx_transaction_sync_status ON "transaction"(sync_status);
CREATE INDEX IF NOT EXISTS idx_service_sync_status ON service(sync_status);




