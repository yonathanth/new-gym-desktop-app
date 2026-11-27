-- SMS to prospects (potential_customer), by hand and automatically.
--
-- Additive only: one nullable column on sms_message and five columns on
-- system_settings, all with safe defaults. No existing row is rewritten. Older app
-- versions select these tables' columns by name, so they ignore the new ones.

-- Which prospect a message went to (local potential_customer.id), like member_id for
-- members. NULL for every existing message and for messages to members. A deleted
-- prospect leaves its messages in the history with this cleared.
ALTER TABLE sms_message ADD COLUMN potential_customer_id INTEGER
  REFERENCES potential_customer(id) ON DELETE SET NULL;
CREATE INDEX IF NOT EXISTS idx_sms_message_potential_customer_id ON sms_message(potential_customer_id);

-- Automatic messages to prospects still waiting to join (status 'pending'), both off
-- until switched on in Settings → SMS.
-- Welcome: once, soon after they sign up.
ALTER TABLE system_settings ADD COLUMN sms_prospect_welcome_enabled INTEGER NOT NULL DEFAULT 0;
ALTER TABLE system_settings ADD COLUMN sms_prospect_welcome_template TEXT;
-- Follow-ups: once for each number of days after signing up (JSON array, e.g. [1,3,7]).
ALTER TABLE system_settings ADD COLUMN sms_prospect_followup_enabled INTEGER NOT NULL DEFAULT 0;
ALTER TABLE system_settings ADD COLUMN sms_prospect_followup_days TEXT;
ALTER TABLE system_settings ADD COLUMN sms_prospect_followup_template TEXT;
