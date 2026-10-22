-- Add licensing and pin settings to system_settings
ALTER TABLE system_settings ADD COLUMN license_token TEXT;
ALTER TABLE system_settings ADD COLUMN pin_enabled INTEGER NOT NULL DEFAULT 0;

-- Ensure app_user table exists (from 0001) and can hold hashed pins
-- We'll store a single row for 'admin'. If not present, UI will create when enabling PIN.

