-- The seeded terminal defaulted to 'senseface7a', which was wrong for the installed
-- base: every existing gym runs the ZK9500 USB reader.
--
-- The member modal now decides which enrolment UI to show from `kind` rather than
-- from whether the terminal is switched on, so that a gym can register access
-- methods before the terminal is connected. That makes the default visible: left as
-- it was, an upgrading gym would open the member form and find the fingerprint
-- button replaced by face and card options for hardware it does not own.
--
-- Only rows that were never configured are touched. A terminal with a serial number,
-- or one that has been enabled, has been set up deliberately and is left alone.
UPDATE device_terminal
SET kind = 'zk9500',
    updated_at = CURRENT_TIMESTAMP
WHERE kind = 'senseface7a'
  AND enabled = 0
  AND (serial_number IS NULL OR TRIM(serial_number) = '')
  AND last_seen_at IS NULL;
