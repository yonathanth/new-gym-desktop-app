-- Add sync configuration to system_settings table
ALTER TABLE system_settings ADD COLUMN sync_enabled INTEGER DEFAULT 0;
ALTER TABLE system_settings ADD COLUMN sync_api_url TEXT;
ALTER TABLE system_settings ADD COLUMN sync_api_key TEXT;




