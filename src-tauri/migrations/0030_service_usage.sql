-- 0030_service_usage.sql
-- Catalog for Daily Passes, Spa, Sauna, Pool, and Single-Use Facility Services
CREATE TABLE IF NOT EXISTS usage_service (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    name TEXT NOT NULL,
    category TEXT NOT NULL, -- 'daily_pass', 'spa', 'sauna_steam', 'swimming', 'fitness', 'recovery', 'beauty', 'other'
    description TEXT,
    price REAL NOT NULL DEFAULT 0.0,
    status TEXT NOT NULL DEFAULT 'active', -- 'active', 'inactive'
    color TEXT,
    created_at DATETIME DEFAULT CURRENT_TIMESTAMP NOT NULL,
    updated_at DATETIME DEFAULT CURRENT_TIMESTAMP NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_usage_service_category ON usage_service(category);
CREATE INDEX IF NOT EXISTS idx_usage_service_status ON usage_service(status);

-- Service Usage Records (for both registered members and walk-in / one-time customers)
CREATE TABLE IF NOT EXISTS service_usage (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    usage_service_id INTEGER NOT NULL,
    customer_type TEXT NOT NULL CHECK(customer_type IN ('member', 'walk_in')),
    member_id INTEGER, -- NULL if walk-in customer
    customer_name TEXT NOT NULL,
    customer_phone TEXT,
    quantity INTEGER NOT NULL DEFAULT 1,
    unit_price REAL NOT NULL DEFAULT 0.0,
    total_amount REAL NOT NULL DEFAULT 0.0,
    payment_method_id INTEGER,
    payment_status TEXT NOT NULL DEFAULT 'paid',
    usage_date DATETIME NOT NULL,
    notes TEXT,
    transaction_id INTEGER,
    created_at DATETIME DEFAULT CURRENT_TIMESTAMP NOT NULL,
    updated_at DATETIME DEFAULT CURRENT_TIMESTAMP NOT NULL,
    FOREIGN KEY(usage_service_id) REFERENCES usage_service(id) ON DELETE RESTRICT,
    FOREIGN KEY(member_id) REFERENCES member(id) ON DELETE SET NULL,
    FOREIGN KEY(payment_method_id) REFERENCES payment_method(id) ON DELETE SET NULL,
    FOREIGN KEY(transaction_id) REFERENCES "transaction"(id) ON DELETE SET NULL
);

CREATE INDEX IF NOT EXISTS idx_service_usage_service_id ON service_usage(usage_service_id);
CREATE INDEX IF NOT EXISTS idx_service_usage_member_id ON service_usage(member_id);
CREATE INDEX IF NOT EXISTS idx_service_usage_customer_type ON service_usage(customer_type);
CREATE INDEX IF NOT EXISTS idx_service_usage_date ON service_usage(usage_date);
