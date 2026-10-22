-- Fresh installs start on the networked access terminal.
--
-- Migration 0039 flipped the seeded default to 'zk9500' because every gym then in the
-- field ran the USB fingerprint reader, and an upgrading gym opening the member form
-- to find face and card options for hardware it did not own was a real problem.
--
-- That has reversed: the terminal is the supported path, and a new install should be
-- able to configure and exercise it before any hardware is plugged in. The USB reader
-- remains fully supported and selectable in Settings.
--
-- Guarded exactly as 0039 was, in the other direction: only a row nobody has touched
-- is changed. A terminal with a serial number, one that has been enabled, or one that
-- has ever called in has been set up deliberately and is left exactly as it is.
UPDATE device_terminal
SET kind = 'senseface7a',
    updated_at = CURRENT_TIMESTAMP
WHERE kind = 'zk9500'
  AND enabled = 0
  AND (serial_number IS NULL OR TRIM(serial_number) = '')
  AND last_seen_at IS NULL;
