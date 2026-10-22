-- Changing a member's plan in the middle of a period.
--
-- The unused part of what they paid for the current plan becomes a credit towards the
-- new one. An upgrade pays the difference; a downgrade leaves credit over, which the
-- admin decides how to settle: not allowed at all, as extra days on the new plan, as
-- a refund, or whichever the member prefers.

-- 'off' | 'days' | 'refund' | 'choice'
CREATE TABLE IF NOT EXISTS plan_change_policy (
  id INTEGER PRIMARY KEY CHECK (id = 1),
  downgrade_mode TEXT NOT NULL DEFAULT 'off' CHECK (downgrade_mode IN ('off', 'days', 'refund', 'choice')),
  updated_at DATETIME DEFAULT CURRENT_TIMESTAMP NOT NULL
);
INSERT OR IGNORE INTO plan_change_policy (id, downgrade_mode) VALUES (1, 'off');

-- Every change, with the arithmetic behind it, so the books can always say why a
-- member paid what they did, or got what back.
CREATE TABLE IF NOT EXISTS member_plan_change (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  member_id INTEGER NOT NULL,
  from_service_id INTEGER,
  from_service_name TEXT NOT NULL,
  to_service_id INTEGER,
  to_service_name TEXT NOT NULL,
  -- What the current period was paid, and the share of it not yet used.
  paid_basis REAL NOT NULL,
  unused_fraction REAL NOT NULL,
  credit REAL NOT NULL,
  -- The new plan's price after any discount.
  new_charge REAL NOT NULL,
  -- 'upgrade' (member paid the difference), 'even', 'days' or 'refund'.
  settlement TEXT NOT NULL,
  amount_paid REAL NOT NULL DEFAULT 0,
  amount_refunded REAL NOT NULL DEFAULT 0,
  extra_days INTEGER NOT NULL DEFAULT 0,
  -- The period the change started and what it is worth: the new plan's charge, or
  -- for credit taken as days, the whole credit. A later change in the same period
  -- credits from this, since its payment may have been only a top-up or nothing.
  period_start DATETIME NOT NULL,
  period_value REAL NOT NULL,
  transaction_id INTEGER,
  refund_transaction_id INTEGER,
  changed_by TEXT,
  created_at DATETIME DEFAULT CURRENT_TIMESTAMP NOT NULL,

  FOREIGN KEY(member_id) REFERENCES member(id) ON DELETE CASCADE,
  FOREIGN KEY(from_service_id) REFERENCES service(id) ON DELETE SET NULL,
  FOREIGN KEY(to_service_id) REFERENCES service(id) ON DELETE SET NULL,
  FOREIGN KEY(transaction_id) REFERENCES "transaction"(id) ON DELETE SET NULL,
  FOREIGN KEY(refund_transaction_id) REFERENCES "transaction"(id) ON DELETE SET NULL
);

CREATE INDEX IF NOT EXISTS idx_member_plan_change_member ON member_plan_change(member_id, created_at);
