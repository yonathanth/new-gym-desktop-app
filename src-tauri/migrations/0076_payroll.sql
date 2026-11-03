-- Payroll and revenue sharing.
--
-- staff_pay_profile: how one member of staff is paid. A base (none, a fixed amount per
--   pay period, or a daily rate for each day they checked in), optionally reduced for
--   expected work days they were absent. Pay periods start on cycle_start and repeat
--   monthly on that day of the month, or every cycle_days days.
-- staff_commission_rule: a share of revenue on top: payments from members assigned to
--   them, add-ons they train, drop-ins they ran, or every payment for one plan, add-on
--   or drop-in (a service's assigned staff). A percentage, or a fixed amount per payment.
-- payment_staff: who was assigned when each payment was made, captured by a trigger,
--   so a later reassignment never moves money already earned.
-- payroll_payout: one pay period of one member of staff. 'building' while the period
--   runs (a live estimate); 'due' once it ends, its figures frozen; 'recorded' once an
--   admin approved it on the website and this app booked the salary expense.
-- member.trainer_via_subscription_id: the personal-training add-on that made the
--   trainer the member's trainer; the trainer is locked while it runs and removed when
--   it ends.

CREATE TABLE IF NOT EXISTS staff_pay_profile (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  staff_id INTEGER NOT NULL UNIQUE REFERENCES staff(id) ON DELETE CASCADE,
  base_type TEXT NOT NULL DEFAULT 'none' CHECK (base_type IN ('none', 'monthly', 'daily')),
  base_amount REAL NOT NULL DEFAULT 0 CHECK (base_amount >= 0),
  cycle TEXT NOT NULL DEFAULT 'monthly' CHECK (cycle IN ('monthly', 'days')),
  cycle_days INTEGER NOT NULL DEFAULT 30 CHECK (cycle_days BETWEEN 7 AND 62),
  cycle_start TEXT NOT NULL,
  deduct_absence INTEGER NOT NULL DEFAULT 0,
  work_days TEXT NOT NULL DEFAULT '1,2,3,4,5,6',
  active INTEGER NOT NULL DEFAULT 1,
  created_at DATETIME DEFAULT CURRENT_TIMESTAMP NOT NULL,
  updated_at DATETIME DEFAULT CURRENT_TIMESTAMP NOT NULL,
  sync_status TEXT DEFAULT 'pending',
  last_synced_at DATETIME,
  sync_rev INTEGER NOT NULL DEFAULT 0
);

CREATE TABLE IF NOT EXISTS staff_commission_rule (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  staff_id INTEGER NOT NULL REFERENCES staff(id) ON DELETE CASCADE,
  scope TEXT NOT NULL CHECK (scope IN ('assigned_members', 'addon_trainer', 'drop_in_instructor', 'service')),
  target_kind TEXT CHECK (target_kind IN ('plan', 'addon', 'drop_in')),
  target_id INTEGER,
  rate_type TEXT NOT NULL CHECK (rate_type IN ('percent', 'fixed')),
  rate REAL NOT NULL CHECK (rate >= 0),
  active INTEGER NOT NULL DEFAULT 1,
  created_at DATETIME DEFAULT CURRENT_TIMESTAMP NOT NULL,
  updated_at DATETIME DEFAULT CURRENT_TIMESTAMP NOT NULL,
  sync_status TEXT DEFAULT 'pending',
  last_synced_at DATETIME,
  sync_rev INTEGER NOT NULL DEFAULT 0
);
CREATE INDEX IF NOT EXISTS idx_commission_rule_staff ON staff_commission_rule(staff_id);

CREATE TABLE IF NOT EXISTS payment_staff (
  transaction_id INTEGER PRIMARY KEY REFERENCES "transaction"(id) ON DELETE CASCADE,
  member_trainer_id INTEGER,
  addon_trainer_id INTEGER,
  captured_at DATETIME DEFAULT CURRENT_TIMESTAMP NOT NULL
);

CREATE TRIGGER IF NOT EXISTS trg_payment_staff_capture
AFTER INSERT ON "transaction"
BEGIN
  INSERT OR IGNORE INTO payment_staff (transaction_id, member_trainer_id, addon_trainer_id)
  VALUES (
    NEW.id,
    (SELECT trainer_staff_id FROM member WHERE id = NEW.member_id),
    CASE WHEN NEW.additional_service_id IS NULL THEN NULL ELSE
      (SELECT trainer_staff_id FROM member_additional_subscription
        WHERE member_id = NEW.member_id AND additional_service_id = NEW.additional_service_id
        ORDER BY id DESC LIMIT 1)
    END
  );
END;

-- Payments made before payroll existed: today's assignments are the best record there is.
INSERT OR IGNORE INTO payment_staff (transaction_id, member_trainer_id, addon_trainer_id)
SELECT t.id,
       (SELECT trainer_staff_id FROM member WHERE id = t.member_id),
       CASE WHEN t.additional_service_id IS NULL THEN NULL ELSE
         (SELECT trainer_staff_id FROM member_additional_subscription
           WHERE member_id = t.member_id AND additional_service_id = t.additional_service_id
           ORDER BY id DESC LIMIT 1)
       END
  FROM "transaction" t;

CREATE TABLE IF NOT EXISTS payroll_payout (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  staff_id INTEGER NOT NULL REFERENCES staff(id) ON DELETE CASCADE,
  period_start TEXT NOT NULL,
  period_end TEXT NOT NULL,
  status TEXT NOT NULL DEFAULT 'building' CHECK (status IN ('building', 'due', 'recorded')),
  calculated_amount REAL NOT NULL DEFAULT 0,
  lines TEXT NOT NULL DEFAULT '[]',
  computed_at DATETIME,
  paid_amount REAL,
  paid_date TEXT,
  payment_method TEXT,
  note TEXT,
  approved_by TEXT,
  approved_at TEXT,
  approval_id INTEGER UNIQUE,
  transaction_id INTEGER,
  recorded_at DATETIME,
  created_at DATETIME DEFAULT CURRENT_TIMESTAMP NOT NULL,
  updated_at DATETIME DEFAULT CURRENT_TIMESTAMP NOT NULL,
  sync_status TEXT DEFAULT 'pending',
  last_synced_at DATETIME,
  sync_rev INTEGER NOT NULL DEFAULT 0,
  UNIQUE (staff_id, period_start)
);

ALTER TABLE member ADD COLUMN trainer_via_subscription_id INTEGER;

INSERT OR IGNORE INTO expense_category (name, description, is_active)
VALUES ('Salaries & commissions', 'Staff payouts approved on the website', 1);
