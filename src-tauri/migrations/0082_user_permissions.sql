-- Per-user permissions, and who recorded each transaction.
--
-- Additive only: three new local tables and one trigger. No existing table or row is
-- changed, and none of these tables is sent by the sync (they are not in the sync
-- table lists), so the website sees nothing new.

-- An admin's exceptions to a person's role defaults. No row means "use the role
-- default"; 'grant' adds a permission the role lacks, 'deny' takes one away. Admins
-- always hold everything and never get rows here.
CREATE TABLE IF NOT EXISTS user_permission (
  user_id INTEGER NOT NULL REFERENCES app_user(id) ON DELETE CASCADE,
  permission TEXT NOT NULL,
  effect TEXT NOT NULL CHECK (effect IN ('grant', 'deny')),
  created_by INTEGER,
  created_at DATETIME DEFAULT CURRENT_TIMESTAMP NOT NULL,
  PRIMARY KEY (user_id, permission)
);

-- Who is at the till, for the trigger below. One row, written at sign-in and cleared
-- at sign-out. A trigger cannot see the app's session, so the app tells it here.
CREATE TABLE IF NOT EXISTS current_actor (
  id INTEGER PRIMARY KEY CHECK (id = 1),
  user_id INTEGER
);

-- Who recorded each transaction, so a receptionist can see their own entries for the
-- day. Its own table rather than a column on "transaction": that table is synced and
-- written from many places, and this way neither changes. Transactions recorded before
-- this update have no row, so they belong to nobody's "own" list.
CREATE TABLE IF NOT EXISTS transaction_recorder (
  transaction_id INTEGER PRIMARY KEY REFERENCES "transaction"(id) ON DELETE CASCADE,
  user_id INTEGER NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_transaction_recorder_user ON transaction_recorder(user_id);

CREATE TRIGGER IF NOT EXISTS trg_transaction_recorder
AFTER INSERT ON "transaction"
WHEN (SELECT user_id FROM current_actor WHERE id = 1) IS NOT NULL
BEGIN
  INSERT OR IGNORE INTO transaction_recorder (transaction_id, user_id)
  VALUES (NEW.id, (SELECT user_id FROM current_actor WHERE id = 1));
END;
