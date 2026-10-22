-- Health metric history table - stores time-series measurements for members
CREATE TABLE IF NOT EXISTS health_metric_history (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  member_id INTEGER NOT NULL,
  measured_at DATETIME NOT NULL,
  
  -- Core metrics
  weight REAL,
  bmi REAL,
  body_fat_percent REAL,
  heart_rate INTEGER,
  
  -- Body composition
  muscle_mass REAL,
  lean_body_mass REAL,
  bone_mass REAL,
  skeletal_muscle_mass REAL,
  visceral_fat INTEGER,
  subcutaneous_fat_percent REAL,
  protein_percent REAL,
  
  -- Metabolic and other
  bmr INTEGER,
  body_age INTEGER,
  body_type TEXT,
  
  created_at DATETIME DEFAULT CURRENT_TIMESTAMP NOT NULL,
  
  FOREIGN KEY(member_id) REFERENCES member(id) ON DELETE CASCADE
);

-- Indexes for health_metric_history
CREATE INDEX IF NOT EXISTS idx_health_metric_history_member_id ON health_metric_history(member_id);
CREATE INDEX IF NOT EXISTS idx_health_metric_history_member_id_measured_at ON health_metric_history(member_id, measured_at);
CREATE INDEX IF NOT EXISTS idx_health_metric_history_measured_at ON health_metric_history(measured_at);

-- Health metric standards table - configurable thresholds for status calculation
CREATE TABLE IF NOT EXISTS health_metric_standards (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  metric_name TEXT NOT NULL,
  age_min INTEGER,
  age_max INTEGER,
  gender TEXT,
  low_max REAL,
  standard_min REAL,
  standard_max REAL,
  high_min REAL,
  excellent_min REAL,
  
  created_at DATETIME DEFAULT CURRENT_TIMESTAMP NOT NULL,
  updated_at DATETIME DEFAULT CURRENT_TIMESTAMP NOT NULL
);

-- Index for health_metric_standards
CREATE INDEX IF NOT EXISTS idx_health_metric_standards_metric_gender_age ON health_metric_standards(metric_name, gender, age_min, age_max);

-- Health metric reminders configuration
CREATE TABLE IF NOT EXISTS health_metric_reminders (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  reminder_type TEXT NOT NULL UNIQUE,
  days_interval INTEGER NOT NULL,
  enabled INTEGER NOT NULL DEFAULT 1,
  
  created_at DATETIME DEFAULT CURRENT_TIMESTAMP NOT NULL,
  updated_at DATETIME DEFAULT CURRENT_TIMESTAMP NOT NULL
);

-- Insert default reminder configurations
INSERT INTO health_metric_reminders (reminder_type, days_interval, enabled) VALUES
  ('monthly', 30, 1),
  ('subscription_renewal', 0, 1)
ON CONFLICT(reminder_type) DO NOTHING;






