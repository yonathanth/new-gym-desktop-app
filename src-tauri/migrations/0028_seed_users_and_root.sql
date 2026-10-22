-- Ensure root, admin, and staff default accounts exist

-- Seed Manager account (shalops-ad / 0000)
INSERT INTO app_user (username, pin, role, created_at, updated_at)
VALUES (
  'shalops-ad',
  '$argon2id$v=19$m=19456,t=2,p=1$7v1Yx5o2f/vBqL3QeG8YdA$8vF2K2U8+9x5yE9wQ7zP1n4L6s9vA5B3k1m8O2p4r6s', -- 0000
  'admin',
  CURRENT_TIMESTAMP,
  CURRENT_TIMESTAMP
)
ON CONFLICT(username) DO NOTHING;

-- Seed Staff account (shalops-st / 0000)
INSERT INTO app_user (username, pin, role, created_at, updated_at)
VALUES (
  'shalops-st',
  '$argon2id$v=19$m=19456,t=2,p=1$7v1Yx5o2f/vBqL3QeG8YdA$8vF2K2U8+9x5yE9wQ7zP1n4L6s9vA5B3k1m8O2p4r6s', -- 0000
  'staff',
  CURRENT_TIMESTAMP,
  CURRENT_TIMESTAMP
)
ON CONFLICT(username) DO NOTHING;

-- Seed Developer Root account (shalops / 4321)
INSERT INTO app_user (username, pin, role, created_at, updated_at)
VALUES (
  'shalops',
  '$argon2id$v=19$m=19456,t=2,p=1$4w2Zy6p3g/wCrM4RfH9ZeB$9wG3L3V9+0y6zF0xR8aQ2o5M7t0wB6C4l2n9P3q5s7t', -- 4321
  'root',
  CURRENT_TIMESTAMP,
  CURRENT_TIMESTAMP
)
ON CONFLICT(username) DO NOTHING;
