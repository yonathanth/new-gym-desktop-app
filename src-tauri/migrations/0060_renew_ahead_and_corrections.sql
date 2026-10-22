-- Renewing before the current period ends, and keeping hand-made changes to a period
-- on the record.
--
-- Until now the only way to take a renewal from someone still active was to wait
-- until they lapsed, or to push their start date forward by hand with no payment
-- behind it. A renewal paid ahead now waits here and takes over when the current
-- period runs out, so the money is booked the day it is taken and the period it pays
-- for still begins at the right time.
--
-- One per member: a second renewal ahead would need the first to have started.
CREATE TABLE IF NOT EXISTS member_queued_plan (
  member_id INTEGER PRIMARY KEY,
  service_id INTEGER NOT NULL,
  transaction_id INTEGER,
  trainer_transaction_id INTEGER,
  queued_by TEXT,
  created_at DATETIME DEFAULT CURRENT_TIMESTAMP NOT NULL,

  FOREIGN KEY(member_id) REFERENCES member(id) ON DELETE CASCADE,
  FOREIGN KEY(service_id) REFERENCES service(id) ON DELETE RESTRICT,
  FOREIGN KEY(transaction_id) REFERENCES "transaction"(id) ON DELETE SET NULL,
  FOREIGN KEY(trainer_transaction_id) REFERENCES "transaction"(id) ON DELETE SET NULL
);

-- Each period an add-on subscription has covered. A renewal used to overwrite the
-- subscription row, price included, so once the finance records were cleared nothing
-- said what an earlier period had been.
CREATE TABLE IF NOT EXISTS member_addon_period (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  subscription_id INTEGER NOT NULL,
  member_id INTEGER NOT NULL,
  additional_service_id INTEGER,
  service_name TEXT NOT NULL,
  variant_name TEXT,
  start_date DATETIME NOT NULL,
  end_date DATETIME NOT NULL,
  price_paid REAL NOT NULL DEFAULT 0.0,
  transaction_id INTEGER,
  created_at DATETIME DEFAULT CURRENT_TIMESTAMP NOT NULL,
  updated_at DATETIME DEFAULT CURRENT_TIMESTAMP NOT NULL,

  FOREIGN KEY(subscription_id) REFERENCES member_additional_subscription(id) ON DELETE CASCADE,
  FOREIGN KEY(member_id) REFERENCES member(id) ON DELETE CASCADE,
  FOREIGN KEY(additional_service_id) REFERENCES additional_service(id) ON DELETE SET NULL,
  FOREIGN KEY(transaction_id) REFERENCES "transaction"(id) ON DELETE SET NULL
);

CREATE INDEX IF NOT EXISTS idx_member_addon_period_sub ON member_addon_period(subscription_id, start_date);
CREATE INDEX IF NOT EXISTS idx_member_addon_period_member ON member_addon_period(member_id);

-- Every subscription as it stands is at least one period.
INSERT INTO member_addon_period (subscription_id, member_id, additional_service_id, service_name, variant_name,
                                 start_date, end_date, price_paid, created_at)
SELECT s.id, s.member_id, s.additional_service_id, a.name, v.name, s.start_date, s.end_date, s.price_paid, s.created_at
  FROM member_additional_subscription s
  JOIN additional_service a ON a.id = s.additional_service_id
  LEFT JOIN additional_service_variant v ON v.id = s.variant_id;

-- Changes made by hand to a plan or add-on period that no payment explains: who made
-- them, why, and what moved. The audit log keeps a month; these stay, because they
-- are the answer to "why did this member get extra days".
CREATE TABLE IF NOT EXISTS subscription_correction (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  member_id INTEGER NOT NULL,
  kind TEXT NOT NULL CHECK(kind IN ('plan', 'addon')),
  subscription_id INTEGER,
  summary TEXT NOT NULL,
  reason TEXT NOT NULL,
  detail TEXT,
  corrected_by TEXT,
  created_at DATETIME DEFAULT CURRENT_TIMESTAMP NOT NULL,

  FOREIGN KEY(member_id) REFERENCES member(id) ON DELETE CASCADE
);

CREATE INDEX IF NOT EXISTS idx_subscription_correction_member ON subscription_correction(member_id, created_at);
