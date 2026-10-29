-- Renewals members paid for online (SantimPay, on the website). Collected into an inbox;
-- nothing changes a member until staff apply one. A rejected payment is refunded by hand
-- and was never booked as income here, so the books only ever hold applied ones.

CREATE TABLE IF NOT EXISTS online_payment (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  reference TEXT NOT NULL UNIQUE,
  member_id INTEGER NOT NULL,
  member_name TEXT NOT NULL,
  service_id INTEGER NOT NULL,
  service_name TEXT NOT NULL,
  service_period INTEGER NOT NULL,
  amount REAL NOT NULL,
  paid_via TEXT,
  phone_number TEXT,
  provider_txn_id TEXT,
  paid_at DATETIME,
  -- waiting | applied | rejected | refunded
  status TEXT NOT NULL DEFAULT 'waiting',
  decided_by TEXT,
  decided_at DATETIME,
  note TEXT,
  transaction_id INTEGER,
  -- the status the website was last told, so a decision made offline is sent later
  reported_status TEXT,
  collected_at DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP
);
CREATE INDEX IF NOT EXISTS idx_online_payment_status ON online_payment (status);
CREATE INDEX IF NOT EXISTS idx_online_payment_member ON online_payment (member_id);

INSERT INTO payment_method (name, description, is_active)
SELECT 'SantimPay', 'Paid online on the website', 1
 WHERE NOT EXISTS (SELECT 1 FROM payment_method WHERE name = 'SantimPay');
