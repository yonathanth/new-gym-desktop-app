-- Who changed what, and when.
--
-- The app already records money and attendance, but nothing said which of the four
-- accounts moved a subscription start date back a month, deleted a member, or edited
-- a service price. With several people sharing a till that is the difference between
-- a mistake that can be traced and one that cannot.
--
-- Deliberately append-only in use: nothing in the app updates or deletes these rows.
CREATE TABLE IF NOT EXISTS audit_log (
  id INTEGER PRIMARY KEY AUTOINCREMENT,

  -- Who. Kept as text as well as an id: the account may be renamed or deleted later,
  -- and an audit entry that can no longer say who did it is worth very little.
  actor_user_id INTEGER,
  actor_username TEXT,
  actor_role TEXT,

  -- What area of the app: finance | member | staff | service | settings | sms |
  -- drop_in | addon | user | device | discount
  area TEXT NOT NULL,
  -- create | update | delete | status_change | send | login
  action TEXT NOT NULL,

  entity_type TEXT,
  entity_id INTEGER,
  -- One line a person can read without opening the detail.
  summary TEXT NOT NULL,
  -- Optional JSON with before/after values.
  detail TEXT,

  created_at DATETIME DEFAULT CURRENT_TIMESTAMP NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_audit_created ON audit_log(created_at DESC);
CREATE INDEX IF NOT EXISTS idx_audit_area ON audit_log(area, created_at DESC);
CREATE INDEX IF NOT EXISTS idx_audit_actor ON audit_log(actor_user_id, created_at DESC);
CREATE INDEX IF NOT EXISTS idx_audit_entity ON audit_log(entity_type, entity_id);
