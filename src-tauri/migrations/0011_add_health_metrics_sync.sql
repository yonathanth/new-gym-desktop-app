
-- Add sync tracking columns to health_metric_history table
-- This migration adds sync support for health metrics that were created after the initial sync tracking migration

-- Add sync tracking to health_metric_history table
ALTER TABLE health_metric_history ADD COLUMN sync_status TEXT DEFAULT 'pending';
ALTER TABLE health_metric_history ADD COLUMN last_synced_at DATETIME;

-- Mark all existing health metrics as pending for initial sync
UPDATE health_metric_history SET sync_status = 'pending' WHERE sync_status IS NULL;

-- Add index for sync queries
CREATE INDEX IF NOT EXISTS idx_health_metric_history_sync_status ON health_metric_history(sync_status);


