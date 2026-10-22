-- SMS config columns on system_settings (single row)
ALTER TABLE system_settings ADD COLUMN sms_afro_token TEXT;
ALTER TABLE system_settings ADD COLUMN sms_sender_name TEXT;
ALTER TABLE system_settings ADD COLUMN sms_identifier_id TEXT;
ALTER TABLE system_settings ADD COLUMN sms_auto_send_enabled INTEGER DEFAULT 0;
ALTER TABLE system_settings ADD COLUMN sms_reminder_days TEXT;

-- SMS message history
CREATE TABLE IF NOT EXISTS sms_message (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  message_id TEXT,
  member_id INTEGER,
  phone_number TEXT NOT NULL,
  message TEXT NOT NULL,
  status TEXT NOT NULL DEFAULT 'queued',
  campaign_id TEXT,
  sent_at TEXT,
  delivered_at TEXT,
  error_message TEXT,
  created_at TEXT DEFAULT (datetime('now')) NOT NULL,
  FOREIGN KEY (member_id) REFERENCES member(id) ON DELETE SET NULL
);
CREATE INDEX IF NOT EXISTS idx_sms_message_message_id ON sms_message(message_id);
CREATE INDEX IF NOT EXISTS idx_sms_message_member_id ON sms_message(member_id);
CREATE INDEX IF NOT EXISTS idx_sms_message_created_at ON sms_message(created_at);
CREATE INDEX IF NOT EXISTS idx_sms_message_status ON sms_message(status);
