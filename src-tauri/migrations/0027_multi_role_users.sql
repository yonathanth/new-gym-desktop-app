-- Add role column to app_user table with default 'staff'
ALTER TABLE app_user ADD COLUMN role TEXT NOT NULL DEFAULT 'staff';

-- Ensure existing admin user has admin role
UPDATE app_user SET role = 'admin' WHERE username = 'admin';

-- Index on role
CREATE INDEX IF NOT EXISTS idx_app_user_role ON app_user(role);
