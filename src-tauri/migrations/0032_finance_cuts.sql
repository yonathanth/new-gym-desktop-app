-- Migration 0032: Finance Cuts & Deductions System
CREATE TABLE IF NOT EXISTS finance_cut (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  name TEXT NOT NULL,
  description TEXT,
  cut_type TEXT NOT NULL CHECK(cut_type IN ('percentage', 'flat')),
  value REAL NOT NULL CHECK(value > 0),
  applies_to_all INTEGER NOT NULL DEFAULT 1,
  is_active INTEGER NOT NULL DEFAULT 1,
  created_at DATETIME DEFAULT CURRENT_TIMESTAMP NOT NULL,
  updated_at DATETIME DEFAULT CURRENT_TIMESTAMP NOT NULL
);

CREATE TABLE IF NOT EXISTS finance_cut_target (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  cut_id INTEGER NOT NULL,
  target_type TEXT NOT NULL CHECK(target_type IN ('membership', 'addon', 'drop_in')),
  target_id INTEGER NOT NULL,
  created_at DATETIME DEFAULT CURRENT_TIMESTAMP NOT NULL,
  FOREIGN KEY(cut_id) REFERENCES finance_cut(id) ON DELETE CASCADE,
  UNIQUE(cut_id, target_type, target_id)
);

-- Establish explicit offering linkages on transactions
ALTER TABLE "transaction" ADD COLUMN additional_service_id INTEGER REFERENCES additional_service(id) ON DELETE SET NULL;
ALTER TABLE "transaction" ADD COLUMN usage_service_id INTEGER REFERENCES usage_service(id) ON DELETE SET NULL;

CREATE INDEX IF NOT EXISTS idx_finance_cut_active ON finance_cut(is_active);
CREATE INDEX IF NOT EXISTS idx_finance_cut_target ON finance_cut_target(target_type, target_id);
CREATE INDEX IF NOT EXISTS idx_transaction_addon_id ON "transaction"(additional_service_id);
CREATE INDEX IF NOT EXISTS idx_transaction_usage_id ON "transaction"(usage_service_id);
