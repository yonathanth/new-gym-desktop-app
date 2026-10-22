-- Things the website should hear about as they happen (a payment taken, a member's
-- package or start date changed), queued until the next sync delivers them.
--
-- Rows are written by triggers the app creates at startup (db::sync_triggers), so
-- every code path that takes a payment or moves a plan is covered. uid is random so
-- an event is never delivered twice, even from a restored or second computer whose
-- ids start over. data holds what the notification needs, as it was at that moment.
CREATE TABLE IF NOT EXISTS sync_event (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  uid TEXT NOT NULL UNIQUE,
  type TEXT NOT NULL,
  member_id INTEGER,
  transaction_id INTEGER,
  data TEXT NOT NULL,
  occurred_at DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP
);
CREATE INDEX IF NOT EXISTS idx_sync_event_occurred ON sync_event(occurred_at);
