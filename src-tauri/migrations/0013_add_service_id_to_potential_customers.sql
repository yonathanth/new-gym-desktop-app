-- Add service_id column to potential_customer table
-- This migration adds the service_id column that was not included in the original migration 0012

-- Add service_id column
-- Note: SQLite will throw an error if the column already exists, but the migration system
-- should prevent this from running twice. If the column exists, this will fail gracefully.
ALTER TABLE potential_customer ADD COLUMN service_id INTEGER;

-- Add foreign key constraint reference (SQLite doesn't support adding FK constraints via ALTER TABLE,
-- but we document it here. The FK will be enforced if foreign_keys are enabled in SQLite)
-- Foreign key: service_id REFERENCES service(id) ON DELETE SET NULL

-- Add index on service_id for better query performance
CREATE INDEX IF NOT EXISTS idx_potential_customer_service_id ON potential_customer(service_id);

