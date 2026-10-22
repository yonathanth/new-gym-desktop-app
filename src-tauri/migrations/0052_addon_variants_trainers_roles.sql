-- Add-on variants, trainer assignment, and preset staff roles.

-- ---------------------------------------------------------------------------
-- Add-on variants
--
-- An add-on had one price and no period, so every subscription's dates and price
-- were typed by hand at the desk and expiry depended on whoever filled them in. A
-- variant fixes both: "Monthly - 30 days - 1,500 ETB", "Quarterly - 90 days -
-- 4,000 ETB". The subscription records which variant it was sold as, and its end
-- date is derived from the variant's period.
-- ---------------------------------------------------------------------------
CREATE TABLE IF NOT EXISTS additional_service_variant (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  additional_service_id INTEGER NOT NULL,
  name TEXT NOT NULL,
  period_days INTEGER NOT NULL CHECK (period_days > 0),
  price REAL NOT NULL DEFAULT 0 CHECK (price >= 0),
  -- A variant someone has bought is retired, never deleted, so history keeps it.
  status TEXT NOT NULL DEFAULT 'active',
  sort_order INTEGER NOT NULL DEFAULT 0,
  created_at DATETIME DEFAULT CURRENT_TIMESTAMP NOT NULL,
  updated_at DATETIME DEFAULT CURRENT_TIMESTAMP NOT NULL,
  FOREIGN KEY(additional_service_id) REFERENCES additional_service(id) ON DELETE CASCADE
);
CREATE INDEX IF NOT EXISTS idx_asv_service ON additional_service_variant(additional_service_id);

-- Every existing add-on becomes one 30-day variant at its current price, so nothing
-- on sale disappears and staff can adjust from there.
INSERT INTO additional_service_variant (additional_service_id, name, period_days, price, sort_order)
SELECT id, '30 days', 30, CASE WHEN is_free = 1 THEN 0 ELSE price END, 0
  FROM additional_service;

ALTER TABLE member_additional_subscription ADD COLUMN variant_id INTEGER
  REFERENCES additional_service_variant(id) ON DELETE SET NULL;

-- ---------------------------------------------------------------------------
-- Trainers, assigned per sale
--
-- The member's own trainer, the trainer for one add-on subscription, and whoever
-- served a drop-in. A drop-in may name someone who is not on the staff list (a
-- visiting instructor), so it also keeps a free-text name.
-- ---------------------------------------------------------------------------
ALTER TABLE member ADD COLUMN trainer_staff_id INTEGER REFERENCES staff(id) ON DELETE SET NULL;
ALTER TABLE member_additional_subscription ADD COLUMN trainer_staff_id INTEGER
  REFERENCES staff(id) ON DELETE SET NULL;
ALTER TABLE service_usage ADD COLUMN trainer_staff_id INTEGER REFERENCES staff(id) ON DELETE SET NULL;
ALTER TABLE service_usage ADD COLUMN trainer_name TEXT;

-- ---------------------------------------------------------------------------
-- Preset staff roles
--
-- `staff.role` stays free text so every existing value keeps working; this table
-- is the list the form offers. `is_trainer` marks the roles whose holders appear in
-- trainer pickers.
-- ---------------------------------------------------------------------------
CREATE TABLE IF NOT EXISTS staff_role (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  name TEXT NOT NULL UNIQUE COLLATE NOCASE,
  is_trainer INTEGER NOT NULL DEFAULT 0,
  sort_order INTEGER NOT NULL DEFAULT 0,
  created_at DATETIME DEFAULT CURRENT_TIMESTAMP NOT NULL
);

INSERT OR IGNORE INTO staff_role (name, is_trainer, sort_order) VALUES
  ('Trainer', 1, 1),
  ('Receptionist', 0, 2),
  ('Manager', 0, 3),
  ('Cleaner', 0, 4),
  ('Maintenance', 0, 5);

-- Roles already typed in keep working and become choices; anything that reads like a
-- coaching role is marked as a trainer role.
INSERT OR IGNORE INTO staff_role (name, is_trainer, sort_order)
SELECT TRIM(role),
       CASE WHEN LOWER(role) LIKE '%trainer%' OR LOWER(role) LIKE '%coach%'
                 OR LOWER(role) LIKE '%instructor%' THEN 1 ELSE 0 END,
       100
  FROM staff
 WHERE role IS NOT NULL AND TRIM(role) <> ''
 GROUP BY LOWER(TRIM(role));
