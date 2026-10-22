-- Bounds on automatic retrying.
--
-- The periodic sweep re-sends anything the terminal has not confirmed. Left
-- unbounded that is a trap: a record the device rejects every time — a malformed
-- name, a firmware quirk, a genuinely broken terminal — would be re-queued every
-- fifteen minutes forever, and clearing the queue would not help because the next
-- sweep puts it straight back. The operator would have no way to make it stop.
--
-- So automatic retry gives up after a few consecutive rejections and hands the
-- decision to a person, and there is a switch to halt outbound sync entirely while
-- a device is being serviced.

-- Per-subject circuit breaker.
ALTER TABLE device_enrollment ADD COLUMN push_failures INTEGER NOT NULL DEFAULT 0;
ALTER TABLE device_enrollment ADD COLUMN last_push_error TEXT;

-- Global stop. Inbound scans keep working while this is on: the terminal decides
-- entry by itself, and refusing to record attendance would be worse than pausing
-- roster updates.
ALTER TABLE device_terminal ADD COLUMN sync_paused INTEGER NOT NULL DEFAULT 0;
