-- Let several members share one phone number, and record how they are related.
--
-- A parent registering two children, or a couple on one line, had to invent a fake
-- number to get past the UNIQUE constraint — which is worse than a shared one: the
-- gym then cannot reach either of them, and the duplicate is invisible.
--
-- SQLite cannot drop a column constraint, so the table is rebuilt.
--
-- Built under a temporary name, filled, and only then renamed into place. Renaming the
-- *old* table out of the way first would be simpler to read but rewrites every child
-- table's foreign key to follow it, and `PRAGMA legacy_alter_table` cannot prevent that
-- from inside the transaction a migration runs in. Nothing references `member_new`, so
-- renaming it in is safe.
CREATE TABLE member_new (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  full_name TEXT NOT NULL,
  -- No longer UNIQUE. Shared numbers are legitimate and now carry a relation instead.
  phone_number TEXT NOT NULL,
  email TEXT,
  first_registered_at DATETIME DEFAULT CURRENT_TIMESTAMP NOT NULL,
  profile_image_url TEXT,
  fingerprint_template BLOB,

  subscription_start_date DATETIME NOT NULL,
  subscription_end_date DATETIME NOT NULL,
  subscription_used_count INTEGER NOT NULL DEFAULT 0,
  subscription_status TEXT NOT NULL,

  frozen INTEGER NOT NULL DEFAULT 0,
  frozen_start_date DATETIME,
  frozen_until_date DATETIME,
  frozen_reason TEXT,
  freeze_duration_requested INTEGER,

  status TEXT NOT NULL,
  service_id INTEGER,

  created_at DATETIME DEFAULT CURRENT_TIMESTAMP NOT NULL,
  updated_at DATETIME DEFAULT CURRENT_TIMESTAMP NOT NULL,
  sync_status TEXT DEFAULT 'pending',
  last_synced_at DATETIME,
  external_member_id TEXT,
  date_of_birth DATETIME,
  gender TEXT,
  organization_name TEXT,
  card_no TEXT,
  membership_tier TEXT,
  goals TEXT,
  blood_type TEXT,
  age INTEGER,
  height TEXT,
  telegram_username TEXT,
  remark TEXT,
  objective TEXT,

  FOREIGN KEY(service_id) REFERENCES service(id) ON DELETE RESTRICT
);

INSERT INTO member_new (
  id, full_name, phone_number, email, first_registered_at, profile_image_url,
  fingerprint_template, subscription_start_date, subscription_end_date,
  subscription_used_count, subscription_status, frozen, frozen_start_date,
  frozen_until_date, frozen_reason, freeze_duration_requested, status, service_id,
  created_at, updated_at, sync_status, last_synced_at, external_member_id,
  date_of_birth, gender, organization_name, card_no, membership_tier, goals,
  blood_type, age, height, telegram_username, remark, objective
)
SELECT
  id, full_name, phone_number, email, first_registered_at, profile_image_url,
  fingerprint_template, subscription_start_date, subscription_end_date,
  subscription_used_count, subscription_status, frozen, frozen_start_date,
  frozen_until_date, frozen_reason, freeze_duration_requested, status, service_id,
  created_at, updated_at, sync_status, last_synced_at, external_member_id,
  date_of_birth, gender, organization_name, card_no, membership_tier, goals,
  blood_type, age, height, telegram_username, remark, objective
FROM member;

DROP TABLE member;
ALTER TABLE member_new RENAME TO member;

CREATE INDEX IF NOT EXISTS idx_member_status ON member(status);
CREATE INDEX IF NOT EXISTS idx_member_subscription_end_date ON member(subscription_end_date);
CREATE INDEX IF NOT EXISTS idx_member_service_id ON member(service_id);
CREATE INDEX IF NOT EXISTS idx_member_phone_number ON member(phone_number);
CREATE INDEX IF NOT EXISTS idx_member_created_at ON member(created_at);
CREATE INDEX IF NOT EXISTS idx_member_full_name ON member(full_name);
CREATE INDEX IF NOT EXISTS idx_member_sync_status ON member(sync_status);
CREATE INDEX IF NOT EXISTS idx_member_external_member_id ON member(external_member_id);
CREATE INDEX IF NOT EXISTS idx_member_membership_tier ON member(membership_tier);

-- How two members are connected.
--
-- Stored once per pair with the lower id first, so "A is B's parent" and "B is A's
-- child" cannot both exist as separate rows that could later disagree. The label
-- describes the *first* member's role toward the second, which the UI reverses when
-- read from the other side.
CREATE TABLE IF NOT EXISTS member_relation (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  member_id INTEGER NOT NULL,
  related_member_id INTEGER NOT NULL,
  -- parent | child | spouse | sibling | guardian | other
  relation TEXT NOT NULL,
  note TEXT,
  created_at DATETIME DEFAULT CURRENT_TIMESTAMP NOT NULL,

  FOREIGN KEY(member_id) REFERENCES member(id) ON DELETE CASCADE,
  FOREIGN KEY(related_member_id) REFERENCES member(id) ON DELETE CASCADE,
  CHECK (member_id < related_member_id)
);

CREATE UNIQUE INDEX IF NOT EXISTS idx_member_relation_pair
  ON member_relation(member_id, related_member_id);
CREATE INDEX IF NOT EXISTS idx_member_relation_related
  ON member_relation(related_member_id);
