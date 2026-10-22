-- Add user profile fields to member
ALTER TABLE member ADD COLUMN age INTEGER;
ALTER TABLE member ADD COLUMN height TEXT;
ALTER TABLE member ADD COLUMN telegram_username TEXT;
ALTER TABLE member ADD COLUMN remark TEXT;
ALTER TABLE member ADD COLUMN objective TEXT;

-- Add same fields to potential_customer (for registration and conversion)
ALTER TABLE potential_customer ADD COLUMN age INTEGER;
ALTER TABLE potential_customer ADD COLUMN height TEXT;
ALTER TABLE potential_customer ADD COLUMN telegram_username TEXT;
ALTER TABLE potential_customer ADD COLUMN remark TEXT;
ALTER TABLE potential_customer ADD COLUMN objective TEXT;
