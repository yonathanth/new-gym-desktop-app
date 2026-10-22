-- Access-control terminals (ZKTeco SenseFace 7A and compatible networked devices).
--
-- Unlike the ZK9500 USB reader, these terminals are standalone: they hold their own
-- user database, match biometrics on-device, and drive a door relay directly. This
-- table stores how the app reaches a terminal, not what is enrolled on it.
--
-- One row per physical door. The UI currently manages a single primary terminal,
-- but the schema is keyed so additional doors can be added without a migration.
CREATE TABLE IF NOT EXISTS device_terminal (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  name TEXT NOT NULL DEFAULT 'Main Entrance',
  kind TEXT NOT NULL DEFAULT 'senseface7a',        -- 'senseface7a' | 'zk9500'
  enabled INTEGER NOT NULL DEFAULT 0,

  -- Connection.
  -- 'push': the terminal dials in to the HTTP server the app hosts (recommended;
  --         no COM registration, survives NAT, buffers and replays while offline).
  -- 'pull': the app dials out to the terminal over the ZK standalone SDK port.
  transport TEXT NOT NULL DEFAULT 'push',
  ip_address TEXT,
  port INTEGER NOT NULL DEFAULT 4370,
  serial_number TEXT,                              -- device SN: the identity a PUSH device reports
  comm_key TEXT,                                   -- device communication password
  push_server_port INTEGER NOT NULL DEFAULT 8090,  -- port the app's embedded PUSH server listens on

  -- Door control. The terminal drives the magnetic lock; this is how long it holds
  -- the relay open for a granted scan or a remote unlock.
  unlock_duration_ms INTEGER NOT NULL DEFAULT 5000,

  -- Liveness, written by the device layer rather than the settings screen.
  last_seen_at DATETIME,
  last_error TEXT,

  is_primary INTEGER NOT NULL DEFAULT 0,

  created_at DATETIME DEFAULT CURRENT_TIMESTAMP NOT NULL,
  updated_at DATETIME DEFAULT CURRENT_TIMESTAMP NOT NULL
);

CREATE UNIQUE INDEX IF NOT EXISTS idx_device_terminal_serial
  ON device_terminal(serial_number) WHERE serial_number IS NOT NULL;
CREATE INDEX IF NOT EXISTS idx_device_terminal_enabled ON device_terminal(enabled);

-- Seed the primary terminal so the settings screen always has a row to edit,
-- mirroring how system_settings is initialised.
INSERT INTO device_terminal (name, kind, enabled, is_primary)
SELECT 'Main Entrance', 'senseface7a', 0, 1
WHERE NOT EXISTS (SELECT 1 FROM device_terminal WHERE is_primary = 1);
