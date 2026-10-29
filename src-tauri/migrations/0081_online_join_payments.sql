-- People who are not members yet can join on the website and pay online. Their payment
-- has no member until staff apply it, which registers them, so member_id may be empty.
-- SQLite cannot drop NOT NULL in place: the table is rebuilt with every row kept.

CREATE TABLE online_payment_new (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  reference TEXT NOT NULL UNIQUE,
  -- renewal | join
  kind TEXT NOT NULL DEFAULT 'renewal',
  member_id INTEGER,
  member_name TEXT NOT NULL,
  -- a join's own number and email, as they gave them on the website
  contact_phone TEXT,
  email TEXT,
  -- the website's id for a join's registration (potential_customer.cloud_id here)
  potential_customer_cloud_id INTEGER,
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

INSERT INTO online_payment_new (id, reference, kind, member_id, member_name, service_id, service_name,
       service_period, amount, paid_via, phone_number, provider_txn_id, paid_at, status, decided_by,
       decided_at, note, transaction_id, reported_status, collected_at)
SELECT id, reference, 'renewal', member_id, member_name, service_id, service_name,
       service_period, amount, paid_via, phone_number, provider_txn_id, paid_at, status, decided_by,
       decided_at, note, transaction_id, reported_status, collected_at
  FROM online_payment;

DROP TABLE online_payment;
ALTER TABLE online_payment_new RENAME TO online_payment;
CREATE INDEX IF NOT EXISTS idx_online_payment_status ON online_payment (status);
CREATE INDEX IF NOT EXISTS idx_online_payment_member ON online_payment (member_id);
