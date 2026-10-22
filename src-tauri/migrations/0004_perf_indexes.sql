-- Performance indexes for common sorts
CREATE INDEX IF NOT EXISTS idx_member_created_at ON member(created_at);
CREATE INDEX IF NOT EXISTS idx_service_created_at ON service(created_at);

-- Helpful for name sorts and lookups
CREATE INDEX IF NOT EXISTS idx_member_full_name ON member(full_name);

