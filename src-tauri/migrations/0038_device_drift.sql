-- Reconciliation drift between the app and the terminal.
--
-- One-way pushes cannot prove the two sides agree: a command lost while the device
-- was rebooting leaves them disagreeing forever with nothing to notice. The sweep
-- asks the terminal for its roster (DATA QUERY USERINFO) and records every
-- disagreement here.
--
-- Nothing is ever deleted from the terminal automatically. Staff routinely enrol
-- people directly at the device, and silently wiping those would be worse than the
-- drift itself, so findings are queued for a human to review.
CREATE TABLE IF NOT EXISTS device_drift (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  terminal_id INTEGER NOT NULL,

  -- 'unknown_on_device' : the terminal holds a PIN the app has no record of
  -- 'missing_on_device' : the app expects a user the terminal did not report
  -- 'state_mismatch'    : the terminal's access state differs from the app's
  kind TEXT NOT NULL,

  device_pin TEXT,
  subject_type TEXT,
  subject_id INTEGER,
  detail TEXT,

  state TEXT NOT NULL DEFAULT 'open',   -- open | resolved | dismissed
  detected_at DATETIME DEFAULT CURRENT_TIMESTAMP NOT NULL,
  resolved_at DATETIME,

  FOREIGN KEY(terminal_id) REFERENCES device_terminal(id) ON DELETE CASCADE
);

-- One open finding per PIN per kind, so a nightly sweep does not pile up duplicates.
CREATE UNIQUE INDEX IF NOT EXISTS idx_device_drift_open
  ON device_drift(terminal_id, kind, device_pin) WHERE state = 'open';
CREATE INDEX IF NOT EXISTS idx_device_drift_state ON device_drift(state);

-- Lets the sweep tell "the terminal confirmed this user" from "the terminal has
-- never mentioned them", which is what separates real drift from a stale guess.
ALTER TABLE device_enrollment ADD COLUMN last_seen_on_device_at DATETIME;
ALTER TABLE device_terminal ADD COLUMN last_roster_query_at DATETIME;
