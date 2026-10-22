-- What the terminal says it holds, in its own words.
--
-- Until now a roster upload was only useful if it matched a link the app already
-- had: rows for unknown PINs were logged and dropped, so "who is on the device but
-- not in the app" could not be answered at all. Keeping the roster makes both
-- directions of the comparison possible, and gives the reconcile page something to
-- offer when a person links a member to a user already enrolled at the door.
--
-- This is a cache of the device's state, never a source of truth about membership.
CREATE TABLE IF NOT EXISTS device_roster (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  terminal_id INTEGER NOT NULL,
  device_pin TEXT NOT NULL,
  device_name TEXT,
  start_time TEXT,
  end_time TEXT,
  disabled INTEGER NOT NULL DEFAULT 0,
  -- When the terminal last listed this user. A CHECK re-reports everyone it holds,
  -- so anything not refreshed by the newest pass is no longer on the device.
  seen_at DATETIME DEFAULT CURRENT_TIMESTAMP NOT NULL,

  FOREIGN KEY(terminal_id) REFERENCES device_terminal(id) ON DELETE CASCADE
);

CREATE UNIQUE INDEX IF NOT EXISTS idx_device_roster_pin
  ON device_roster(terminal_id, device_pin);
