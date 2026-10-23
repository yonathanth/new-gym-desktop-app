-- Inventory: things the gym sells (water, bars) and things it owns (machines).
--
-- Every quantity is a whole number of the item's base unit (a bottle, not a pack), so
-- packs and loose units always add up exactly. Stock is never edited in place:
-- each change is a row in stock_movement, and stock_balance is the running total that
-- movement leaves behind, written in the same database transaction.
--
-- Where stock is:
--   store   on the shelf (stock_balance row with holder_user_id NULL)
--   holder  with a signed-in account who accepted it (holder_user_id set)
--   pending handed over but not yet accepted (stock_assignment rows still 'pending')
-- Assets use the store balance only; they are never assigned or sold.
--
-- Sales are not entered one by one. A holder reports what is left, the difference
-- from what they held is what they sold, and that sale is booked as one income in
-- "transaction" (category "Inventory sales"), which the reports already read.

CREATE TABLE IF NOT EXISTS inventory_item (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  kind TEXT NOT NULL DEFAULT 'sellable' CHECK (kind IN ('sellable', 'asset')),
  name TEXT NOT NULL COLLATE NOCASE UNIQUE,
  sku TEXT,
  -- The base unit everything is counted in, e.g. 'bottle'.
  unit_name TEXT NOT NULL DEFAULT 'unit',
  -- Optional packaging: 1 pack = units_per_pack units. Both or neither.
  pack_name TEXT,
  units_per_pack INTEGER CHECK (units_per_pack IS NULL OR units_per_pack >= 2),
  unit_price REAL NOT NULL DEFAULT 0 CHECK (unit_price >= 0),
  -- A whole pack may sell for less than its units would; NULL means units x unit price.
  pack_price REAL CHECK (pack_price IS NULL OR pack_price >= 0),
  asset_location TEXT,
  asset_condition TEXT,
  asset_serial TEXT,
  notes TEXT,
  is_active INTEGER NOT NULL DEFAULT 1,
  created_at DATETIME DEFAULT CURRENT_TIMESTAMP NOT NULL,
  updated_at DATETIME DEFAULT CURRENT_TIMESTAMP NOT NULL,
  sync_status TEXT DEFAULT 'pending',
  last_synced_at DATETIME,
  sync_rev INTEGER NOT NULL DEFAULT 0
);

CREATE TABLE IF NOT EXISTS stock_balance (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  item_id INTEGER NOT NULL REFERENCES inventory_item(id),
  -- NULL is the store.
  holder_user_id INTEGER REFERENCES app_user(id),
  qty_base INTEGER NOT NULL DEFAULT 0 CHECK (qty_base >= 0),
  updated_at DATETIME DEFAULT CURRENT_TIMESTAMP NOT NULL,
  sync_status TEXT DEFAULT 'pending',
  last_synced_at DATETIME,
  sync_rev INTEGER NOT NULL DEFAULT 0
);
CREATE UNIQUE INDEX IF NOT EXISTS idx_stock_balance_holder
  ON stock_balance(item_id, COALESCE(holder_user_id, 0));

CREATE TABLE IF NOT EXISTS stock_assignment (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  item_id INTEGER NOT NULL REFERENCES inventory_item(id),
  -- 'assign' comes from the store, 'transfer' from another holder.
  kind TEXT NOT NULL CHECK (kind IN ('assign', 'transfer')),
  qty_base INTEGER NOT NULL CHECK (qty_base > 0),
  -- What was typed, kept for the record; qty_base is what counts.
  entered_packs INTEGER NOT NULL DEFAULT 0,
  entered_units INTEGER NOT NULL DEFAULT 0,
  from_user_id INTEGER REFERENCES app_user(id),
  to_user_id INTEGER NOT NULL REFERENCES app_user(id),
  created_by INTEGER REFERENCES app_user(id),
  status TEXT NOT NULL DEFAULT 'pending' CHECK (status IN ('pending', 'accepted', 'rejected', 'cancelled')),
  note TEXT,
  created_at DATETIME DEFAULT CURRENT_TIMESTAMP NOT NULL,
  responded_at DATETIME,
  responded_by INTEGER REFERENCES app_user(id),
  sync_status TEXT DEFAULT 'pending',
  last_synced_at DATETIME,
  sync_rev INTEGER NOT NULL DEFAULT 0
);
CREATE INDEX IF NOT EXISTS idx_stock_assignment_to ON stock_assignment(to_user_id, status);
CREATE INDEX IF NOT EXISTS idx_stock_assignment_item ON stock_assignment(item_id, status);

-- A holder's report of what they have left. The only thing that books a sale.
CREATE TABLE IF NOT EXISTS stock_count (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  item_id INTEGER NOT NULL REFERENCES inventory_item(id),
  holder_user_id INTEGER NOT NULL REFERENCES app_user(id),
  -- What the holder had when they reported; a report made against an older figure is refused.
  expected_qty_base INTEGER NOT NULL CHECK (expected_qty_base >= 0),
  remaining_qty_base INTEGER NOT NULL CHECK (remaining_qty_base >= 0),
  sold_qty_base INTEGER NOT NULL CHECK (sold_qty_base >= 0),
  -- Prices as they were, so a later price change never rewrites a past sale.
  unit_price REAL NOT NULL,
  pack_price REAL,
  units_per_pack INTEGER,
  amount REAL NOT NULL DEFAULT 0,
  payment_method_id INTEGER REFERENCES payment_method(id),
  transaction_id INTEGER REFERENCES "transaction"(id) ON DELETE SET NULL,
  reported_by INTEGER REFERENCES app_user(id),
  created_at DATETIME DEFAULT CURRENT_TIMESTAMP NOT NULL,
  voided_at DATETIME,
  voided_by INTEGER REFERENCES app_user(id),
  void_reason TEXT,
  void_transaction_id INTEGER REFERENCES "transaction"(id) ON DELETE SET NULL,
  sync_status TEXT DEFAULT 'pending',
  last_synced_at DATETIME,
  sync_rev INTEGER NOT NULL DEFAULT 0
);
CREATE INDEX IF NOT EXISTS idx_stock_count_item ON stock_count(item_id, created_at);
CREATE INDEX IF NOT EXISTS idx_stock_count_holder ON stock_count(holder_user_id, created_at);

-- The ledger. Rows are only ever added.
CREATE TABLE IF NOT EXISTS stock_movement (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  item_id INTEGER NOT NULL REFERENCES inventory_item(id),
  type TEXT NOT NULL CHECK (type IN (
    'stock_in', 'adjust_in', 'adjust_out', 'assign_out', 'transfer_out', 'accept',
    'reject_back', 'cancel_back', 'return_to_store', 'sale', 'sale_void',
    'asset_add', 'asset_dispose'
  )),
  qty_base INTEGER NOT NULL CHECK (qty_base > 0),
  -- Where it moved: 'outside' (bought in, written off), 'store', 'pending', 'holder', 'sold'.
  from_bucket TEXT NOT NULL,
  from_user_id INTEGER REFERENCES app_user(id),
  to_bucket TEXT NOT NULL,
  to_user_id INTEGER REFERENCES app_user(id),
  assignment_id INTEGER REFERENCES stock_assignment(id),
  count_id INTEGER REFERENCES stock_count(id),
  unit_price REAL,
  amount REAL,
  transaction_id INTEGER REFERENCES "transaction"(id) ON DELETE SET NULL,
  actor_user_id INTEGER,
  actor_username TEXT,
  reason TEXT,
  created_at DATETIME DEFAULT CURRENT_TIMESTAMP NOT NULL,
  sync_status TEXT DEFAULT 'pending',
  last_synced_at DATETIME,
  sync_rev INTEGER NOT NULL DEFAULT 0
);
CREATE INDEX IF NOT EXISTS idx_stock_movement_item ON stock_movement(item_id, created_at);
CREATE INDEX IF NOT EXISTS idx_stock_movement_created ON stock_movement(created_at);

-- The income a stock report booked. Lets reports keep inventory sales apart.
ALTER TABLE "transaction" ADD COLUMN stock_count_id INTEGER;
CREATE INDEX IF NOT EXISTS idx_transaction_stock_count ON "transaction"(stock_count_id);

INSERT OR IGNORE INTO income_category (name, description, is_active)
VALUES ('Inventory sales', 'Products sold from inventory stock', 1);
