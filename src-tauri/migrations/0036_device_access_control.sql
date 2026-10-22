-- Access control state shared between the app and a networked terminal.
--
-- The terminal holds its own user database and matches biometrics itself, so the
-- app's job is to keep the terminal's view of "who may pass" in sync with the
-- subscription truth held here, and to absorb the scans the terminal reports back.

-- Maps an app subject (member or staff) to the PIN the terminal knows them by.
-- The app allocates the PIN, so the link exists before enrolment: the terminal
-- never invents an identity, it only ever reports back a PIN we issued.
CREATE TABLE IF NOT EXISTS device_enrollment (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  terminal_id INTEGER NOT NULL,
  subject_type TEXT NOT NULL,              -- 'member' | 'staff'
  subject_id INTEGER NOT NULL,
  device_pin TEXT NOT NULL,

  -- What the terminal has actually captured. 'pending' until it reports back.
  biometric_kind TEXT,                     -- 'face' | 'finger' | 'card' | NULL
  enroll_state TEXT NOT NULL DEFAULT 'pending',  -- pending | enrolled | failed

  -- Last state we successfully pushed, so reconciliation can spot drift.
  pushed_enabled INTEGER,
  pushed_valid_to DATETIME,
  last_pushed_at DATETIME,

  enrolled_at DATETIME,
  created_at DATETIME DEFAULT CURRENT_TIMESTAMP NOT NULL,
  updated_at DATETIME DEFAULT CURRENT_TIMESTAMP NOT NULL,

  FOREIGN KEY(terminal_id) REFERENCES device_terminal(id) ON DELETE CASCADE
);

CREATE UNIQUE INDEX IF NOT EXISTS idx_device_enrollment_pin
  ON device_enrollment(terminal_id, device_pin);
CREATE UNIQUE INDEX IF NOT EXISTS idx_device_enrollment_subject
  ON device_enrollment(terminal_id, subject_type, subject_id);
CREATE INDEX IF NOT EXISTS idx_device_enrollment_state ON device_enrollment(enroll_state);

-- Outbound command queue. The terminal polls for these, so commands written while
-- it is offline simply wait.
--
-- `class` is load-bearing: 'durable' commands (roster state) must survive a restart
-- and replay on reconnect, but 'ephemeral' ones must NOT. A queued door unlock that
-- drains twenty minutes later opens the front door onto an empty lobby, so an unlock
-- is only ever dispatched to a terminal that is connected right now and is expired
-- rather than replayed.
CREATE TABLE IF NOT EXISTS device_command (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  terminal_id INTEGER NOT NULL,
  class TEXT NOT NULL DEFAULT 'durable',   -- 'durable' | 'ephemeral'
  kind TEXT NOT NULL,                      -- 'user_upsert' | 'user_delete' | 'enroll_bio' | 'unlock' | 'sync_time'
  payload TEXT NOT NULL,                   -- the literal command body sent after "C:<id>:"
  subject_type TEXT,
  subject_id INTEGER,

  state TEXT NOT NULL DEFAULT 'queued',    -- queued | sent | done | failed | expired
  attempts INTEGER NOT NULL DEFAULT 0,
  expires_at DATETIME,                     -- ephemeral commands only
  sent_at DATETIME,
  completed_at DATETIME,
  return_code INTEGER,
  last_error TEXT,

  created_at DATETIME DEFAULT CURRENT_TIMESTAMP NOT NULL,
  updated_at DATETIME DEFAULT CURRENT_TIMESTAMP NOT NULL,

  FOREIGN KEY(terminal_id) REFERENCES device_terminal(id) ON DELETE CASCADE
);

CREATE INDEX IF NOT EXISTS idx_device_command_pending
  ON device_command(terminal_id, state, id);
CREATE INDEX IF NOT EXISTS idx_device_command_subject
  ON device_command(subject_type, subject_id);

-- Audit of everything that opened, or was refused by, the door. Remote unlock is the
-- most abuse-prone action in the app, so it is always attributable to a user.
CREATE TABLE IF NOT EXISTS door_event_log (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  terminal_id INTEGER NOT NULL,
  action TEXT NOT NULL,                    -- 'remote_unlock' | 'granted' | 'denied'
  actor_user_id INTEGER,                   -- NULL for a decision the terminal made itself
  subject_type TEXT,
  subject_id INTEGER,
  reason TEXT,                             -- 'expired' | 'frozen' | 'not_enrolled' | ...
  result TEXT NOT NULL,                    -- 'ok' | 'failed'
  detail TEXT,
  created_at DATETIME DEFAULT CURRENT_TIMESTAMP NOT NULL,

  FOREIGN KEY(terminal_id) REFERENCES device_terminal(id) ON DELETE CASCADE
);

CREATE INDEX IF NOT EXISTS idx_door_event_created ON door_event_log(created_at);
CREATE INDEX IF NOT EXISTS idx_door_event_actor ON door_event_log(actor_user_id);

-- Staff had no revocable state: "removing" a staff member meant deleting the row.
-- Once that row controls a magnetic lock, deletion is the wrong tool — it destroys
-- the audit trail and the enrolled face along with the access.
ALTER TABLE staff ADD COLUMN status TEXT NOT NULL DEFAULT 'active';  -- active | suspended | terminated
ALTER TABLE staff ADD COLUMN access_valid_to DATETIME;               -- optional employment end

-- Attendance provenance and replay safety. A terminal that was offline replays its
-- buffer on reconnect; without a stable key those scans would insert duplicates,
-- and without the terminal's own timestamp they would all land on today.
ALTER TABLE attendance ADD COLUMN source_terminal_id INTEGER;
ALTER TABLE attendance ADD COLUMN device_log_key TEXT;

CREATE UNIQUE INDEX IF NOT EXISTS idx_attendance_device_log_key
  ON attendance(device_log_key) WHERE device_log_key IS NOT NULL;
