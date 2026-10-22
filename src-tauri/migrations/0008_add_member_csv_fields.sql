-- Add CSV import fields to member table
ALTER TABLE member ADD COLUMN external_member_id TEXT;
ALTER TABLE member ADD COLUMN date_of_birth DATETIME;
ALTER TABLE member ADD COLUMN gender TEXT;
ALTER TABLE member ADD COLUMN organization_name TEXT;
ALTER TABLE member ADD COLUMN card_no TEXT;

-- Add index for faster CSV import lookups by external_member_id
CREATE INDEX IF NOT EXISTS idx_member_external_member_id ON member(external_member_id);

