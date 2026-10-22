-- Access methods, one row per credential.
--
-- 0036 allowed a single `biometric_kind` per person, which cannot express what the
-- terminal actually supports: one user may hold a face, several fingerprints, a card
-- and a PIN at once, and the terminal will accept whichever is presented.
--
-- The PIN in `device_enrollment` stays one-per-person — that is the user's identity
-- on the terminal. What varies is how they prove it, and that lives here.
CREATE TABLE IF NOT EXISTS device_credential (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  enrollment_id INTEGER NOT NULL,

  -- 'face' | 'finger' | 'card' | 'password'
  --
  -- face and finger are *captured at the terminal*: the app sends ENROLL_BIO and the
  -- member presents themselves. card and password are *pushed from the app* as values
  -- on the user record, with no terminal interaction.
  method TEXT NOT NULL,

  -- Finger index 0-9 so several fingers can be enrolled; 0 for every other method.
  finger_index INTEGER NOT NULL DEFAULT 0,

  -- pending  : queued, waiting for the member to present at the terminal
  -- enrolled : the terminal confirmed it captured this credential
  -- failed   : the terminal reported the enrolment did not complete
  state TEXT NOT NULL DEFAULT 'pending',

  -- Card number or PIN, for the push-from-app methods. NULL for face and finger,
  -- whose templates never leave the device.
  value TEXT,

  last_command_id INTEGER,
  enrolled_at DATETIME,
  created_at DATETIME DEFAULT CURRENT_TIMESTAMP NOT NULL,
  updated_at DATETIME DEFAULT CURRENT_TIMESTAMP NOT NULL,

  FOREIGN KEY(enrollment_id) REFERENCES device_enrollment(id) ON DELETE CASCADE
);

-- One row per method per finger: a member may hold face + two fingers + card + PIN,
-- but not two records of the same finger.
CREATE UNIQUE INDEX IF NOT EXISTS idx_device_credential_unique
  ON device_credential(enrollment_id, method, finger_index);
CREATE INDEX IF NOT EXISTS idx_device_credential_state ON device_credential(state);

-- Carry across anything 0036 already recorded so an app that has been run once does
-- not lose its enrolments.
INSERT INTO device_credential (enrollment_id, method, finger_index, state, enrolled_at)
SELECT id,
       CASE WHEN biometric_kind = 'finger' THEN 'finger' ELSE 'face' END,
       0,
       enroll_state,
       enrolled_at
FROM device_enrollment
WHERE biometric_kind IS NOT NULL
  AND NOT EXISTS (
    SELECT 1 FROM device_credential c WHERE c.enrollment_id = device_enrollment.id
  );
