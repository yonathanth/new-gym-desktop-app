-- Notes on transactions. Anyone signed in can add one to a transaction they can see; a
-- transaction can carry any number. A note is permanent once written: it cannot be
-- edited or deleted on its own, only removed together with its transaction.
--
-- Additive only: one new table, its index and one trigger. No existing table or row
-- is changed. The table syncs to the website as generic records (RECORD_TABLES in
-- db/sync_triggers.rs), which every API version already stores, so nothing about the
-- existing sync changes.
CREATE TABLE IF NOT EXISTS transaction_note (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  transaction_id INTEGER NOT NULL REFERENCES "transaction"(id) ON DELETE CASCADE,
  body TEXT NOT NULL CHECK (length(trim(body)) > 0),
  -- Who wrote it, copied at the time so the note still says so if the account goes.
  author_user_id INTEGER,
  author_name TEXT NOT NULL,
  author_role TEXT,
  created_at DATETIME DEFAULT CURRENT_TIMESTAMP NOT NULL,
  sync_status TEXT DEFAULT 'pending',
  last_synced_at DATETIME,
  sync_rev INTEGER NOT NULL DEFAULT 0
);

CREATE INDEX IF NOT EXISTS idx_transaction_note_transaction ON transaction_note(transaction_id);

-- The words, the author and the time never change. The sync columns are left free.
CREATE TRIGGER IF NOT EXISTS trg_transaction_note_permanent
BEFORE UPDATE OF transaction_id, body, author_user_id, author_name, author_role, created_at ON transaction_note
BEGIN
  SELECT RAISE(ABORT, 'A transaction note cannot be changed once written');
END;
