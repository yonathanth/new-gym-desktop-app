-- Services
CREATE TABLE IF NOT EXISTS service (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  name TEXT NOT NULL,
  period INTEGER NOT NULL,
  price REAL NOT NULL,
  category TEXT NOT NULL,
  description TEXT,
  max_usage_count INTEGER,
  usage_type TEXT NOT NULL,
  status TEXT NOT NULL,

  created_at DATETIME DEFAULT CURRENT_TIMESTAMP NOT NULL,
  updated_at DATETIME DEFAULT CURRENT_TIMESTAMP NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_service_status ON service(status);
CREATE INDEX IF NOT EXISTS idx_service_name ON service(name);

-- Members
CREATE TABLE IF NOT EXISTS member (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  full_name TEXT NOT NULL,
  phone_number TEXT NOT NULL UNIQUE,
  email TEXT,
  first_registered_at DATETIME DEFAULT CURRENT_TIMESTAMP NOT NULL,
  profile_image_url TEXT,
  fingerprint_template BLOB,

  subscription_start_date DATETIME NOT NULL,
  subscription_end_date DATETIME NOT NULL,
  subscription_used_count INTEGER NOT NULL DEFAULT 0,
  subscription_status TEXT NOT NULL,

  frozen INTEGER NOT NULL DEFAULT 0,
  frozen_start_date DATETIME,
  frozen_until_date DATETIME,
  frozen_reason TEXT,
  freeze_duration_requested INTEGER,

  status TEXT NOT NULL,

  service_id INTEGER,

  created_at DATETIME DEFAULT CURRENT_TIMESTAMP NOT NULL,
  updated_at DATETIME DEFAULT CURRENT_TIMESTAMP NOT NULL,

  FOREIGN KEY(service_id) REFERENCES service(id) ON DELETE RESTRICT
);
CREATE INDEX IF NOT EXISTS idx_member_status ON member(status);
CREATE INDEX IF NOT EXISTS idx_member_subscription_end_date ON member(subscription_end_date);
CREATE INDEX IF NOT EXISTS idx_member_service_id ON member(service_id);
CREATE INDEX IF NOT EXISTS idx_member_phone_number ON member(phone_number);

-- Attendance
CREATE TABLE IF NOT EXISTS attendance (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  member_id INTEGER NOT NULL,
  date DATETIME DEFAULT CURRENT_TIMESTAMP NOT NULL,

  created_at DATETIME DEFAULT CURRENT_TIMESTAMP NOT NULL,
  updated_at DATETIME DEFAULT CURRENT_TIMESTAMP NOT NULL,

  UNIQUE(member_id, date),
  FOREIGN KEY(member_id) REFERENCES member(id) ON DELETE CASCADE
);
CREATE INDEX IF NOT EXISTS idx_attendance_member_id ON attendance(member_id);
CREATE INDEX IF NOT EXISTS idx_attendance_date ON attendance(date);

-- App Users
CREATE TABLE IF NOT EXISTS app_user (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  username TEXT NOT NULL UNIQUE,
  pin TEXT NOT NULL,

  created_at DATETIME DEFAULT CURRENT_TIMESTAMP NOT NULL,
  updated_at DATETIME DEFAULT CURRENT_TIMESTAMP NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_app_user_username ON app_user(username);

-- Notifications (general)
CREATE TABLE IF NOT EXISTS notification (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  title TEXT NOT NULL,
  message TEXT NOT NULL,
  type TEXT NOT NULL,
  read INTEGER NOT NULL DEFAULT 0,

  created_at DATETIME DEFAULT CURRENT_TIMESTAMP NOT NULL,
  updated_at DATETIME DEFAULT CURRENT_TIMESTAMP NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_notification_type ON notification(type);
CREATE INDEX IF NOT EXISTS idx_notification_read ON notification(read);
CREATE INDEX IF NOT EXISTS idx_notification_created_at ON notification(created_at);

-- System Settings
CREATE TABLE IF NOT EXISTS system_settings (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  installation_code TEXT NOT NULL UNIQUE,
  website_url TEXT,
  calendar_system TEXT NOT NULL DEFAULT 'gc',

  created_at DATETIME DEFAULT CURRENT_TIMESTAMP NOT NULL,
  updated_at DATETIME DEFAULT CURRENT_TIMESTAMP NOT NULL
);

