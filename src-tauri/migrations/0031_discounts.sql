-- Migration 0031: Discounts System
CREATE TABLE IF NOT EXISTS discount (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  code TEXT NOT NULL UNIQUE,
  name TEXT NOT NULL,
  description TEXT,
  discount_type TEXT NOT NULL CHECK(discount_type IN ('percentage', 'flat')),
  value REAL NOT NULL CHECK(value > 0),
  start_date DATETIME,
  end_date DATETIME,
  is_active INTEGER NOT NULL DEFAULT 1,
  max_uses INTEGER,
  times_used INTEGER NOT NULL DEFAULT 0,
  applies_to_all INTEGER NOT NULL DEFAULT 1,
  created_at DATETIME DEFAULT CURRENT_TIMESTAMP NOT NULL,
  updated_at DATETIME DEFAULT CURRENT_TIMESTAMP NOT NULL
);

CREATE TABLE IF NOT EXISTS discount_target (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  discount_id INTEGER NOT NULL,
  target_type TEXT NOT NULL CHECK(target_type IN ('membership', 'addon', 'drop_in')),
  target_id INTEGER NOT NULL,
  created_at DATETIME DEFAULT CURRENT_TIMESTAMP NOT NULL,
  FOREIGN KEY(discount_id) REFERENCES discount(id) ON DELETE CASCADE,
  UNIQUE(discount_id, target_type, target_id)
);

ALTER TABLE "transaction" ADD COLUMN original_amount REAL;
ALTER TABLE "transaction" ADD COLUMN discount_amount REAL DEFAULT 0;
ALTER TABLE "transaction" ADD COLUMN discount_id INTEGER REFERENCES discount(id) ON DELETE SET NULL;
ALTER TABLE "transaction" ADD COLUMN discount_code TEXT;

CREATE INDEX IF NOT EXISTS idx_discount_code ON discount(code);
CREATE INDEX IF NOT EXISTS idx_discount_active ON discount(is_active);
CREATE INDEX IF NOT EXISTS idx_discount_target ON discount_target(target_type, target_id);
