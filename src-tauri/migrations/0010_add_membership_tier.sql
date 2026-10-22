-- Add computed membership tier (silver/gold/platinum/bright)
ALTER TABLE member ADD COLUMN membership_tier TEXT;
CREATE INDEX IF NOT EXISTS idx_member_membership_tier ON member(membership_tier);





