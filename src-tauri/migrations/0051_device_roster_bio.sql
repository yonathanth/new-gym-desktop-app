-- Which faces and fingers the terminal says it holds, per user.
--
-- The app records a credential as registered when the terminal uploads the capture,
-- but the terminal can lose it afterwards: a template write-back it rejected, a
-- reset, a deletion at the device. Without the device's own list there is no way to
-- see that "registered" in the app no longer means anything at the door.
--
-- Only the fact of each biometric is kept. The templates arrive in the same rows
-- and are dropped; the ones the app needs are already stored with the credential.
-- Freshness follows `device_roster`: a row not re-reported since the latest roster
-- answer began is no longer on the device.
CREATE TABLE IF NOT EXISTS device_roster_bio (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  terminal_id INTEGER NOT NULL,
  device_pin TEXT NOT NULL,
  method TEXT NOT NULL,          -- 'face' | 'finger'
  finger_index INTEGER NOT NULL DEFAULT 0,
  seen_at DATETIME DEFAULT CURRENT_TIMESTAMP NOT NULL,

  FOREIGN KEY(terminal_id) REFERENCES device_terminal(id) ON DELETE CASCADE
);

CREATE UNIQUE INDEX IF NOT EXISTS idx_device_roster_bio_key
  ON device_roster_bio(terminal_id, device_pin, method, finger_index);
