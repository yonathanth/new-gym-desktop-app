-- Payroll moves to the website. Pay setup, revenue shares, calculation and paying all
-- happen there; this app keeps only a record of what was paid, which is not booked in
-- its finances.
--
-- payment_staff (who was assigned when each payment was made) is now synced, so the
-- website pays revenue shares to whoever was assigned at the time. Existing rows go
-- out as pending with the next sync.
-- staff_payout_record: payouts the website marked paid, keyed by the website's id.
-- staff_pay_profile, staff_commission_rule and payroll_payout are no longer used or
-- synced; they are left in place, and their sync triggers removed.

ALTER TABLE payment_staff ADD COLUMN sync_status TEXT DEFAULT 'pending';
ALTER TABLE payment_staff ADD COLUMN last_synced_at DATETIME;
ALTER TABLE payment_staff ADD COLUMN sync_rev INTEGER NOT NULL DEFAULT 0;

CREATE TABLE IF NOT EXISTS staff_payout_record (
  id INTEGER PRIMARY KEY,
  staff_id INTEGER NOT NULL,
  staff_name TEXT NOT NULL,
  period_start TEXT NOT NULL,
  period_last TEXT NOT NULL,
  calculated_amount REAL NOT NULL DEFAULT 0,
  lines TEXT NOT NULL DEFAULT '[]',
  paid_amount REAL NOT NULL,
  paid_date TEXT NOT NULL,
  payment_method TEXT,
  note TEXT,
  paid_by_name TEXT,
  paid_at TEXT,
  revision INTEGER NOT NULL DEFAULT 0,
  received_at DATETIME DEFAULT CURRENT_TIMESTAMP NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_staff_payout_record_staff ON staff_payout_record(staff_id);

DROP TRIGGER IF EXISTS sync_upd_staff_pay_profile;
DROP TRIGGER IF EXISTS sync_del_staff_pay_profile;
DROP TRIGGER IF EXISTS sync_upd_staff_commission_rule;
DROP TRIGGER IF EXISTS sync_del_staff_commission_rule;
DROP TRIGGER IF EXISTS sync_upd_payroll_payout;
DROP TRIGGER IF EXISTS sync_del_payroll_payout;
