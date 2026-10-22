-- Additional Services Catalog
CREATE TABLE IF NOT EXISTS additional_service (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    name TEXT NOT NULL,
    category TEXT NOT NULL, -- 'classes', 'personal_trainer', 'recovery_wellness', 'beauty_services', 'others'
    description TEXT,
    price REAL NOT NULL DEFAULT 0.0,
    is_free INTEGER NOT NULL DEFAULT 0,
    status TEXT NOT NULL DEFAULT 'active', -- 'active', 'inactive'
    allowed_membership_ids TEXT, -- JSON array of service.id, e.g. '[1, 2]' or NULL for all
    color TEXT,
    created_at DATETIME DEFAULT CURRENT_TIMESTAMP NOT NULL,
    updated_at DATETIME DEFAULT CURRENT_TIMESTAMP NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_additional_service_category ON additional_service(category);
CREATE INDEX IF NOT EXISTS idx_additional_service_status ON additional_service(status);

-- Member Additional Subscriptions
CREATE TABLE IF NOT EXISTS member_additional_subscription (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    member_id INTEGER NOT NULL,
    additional_service_id INTEGER NOT NULL,
    start_date DATETIME NOT NULL,
    end_date DATETIME NOT NULL,
    price_paid REAL NOT NULL DEFAULT 0.0,
    payment_method_id INTEGER,
    status TEXT NOT NULL DEFAULT 'active', -- 'active', 'expired', 'frozen', 'canceled'
    frozen INTEGER NOT NULL DEFAULT 0,
    frozen_start_date DATETIME,
    frozen_until_date DATETIME, -- NULL if indefinite
    freeze_duration_requested INTEGER, -- days if frozen by period
    frozen_reason TEXT,
    notes TEXT,
    created_at DATETIME DEFAULT CURRENT_TIMESTAMP NOT NULL,
    updated_at DATETIME DEFAULT CURRENT_TIMESTAMP NOT NULL,
    FOREIGN KEY(member_id) REFERENCES member(id) ON DELETE CASCADE,
    FOREIGN KEY(additional_service_id) REFERENCES additional_service(id) ON DELETE RESTRICT,
    FOREIGN KEY(payment_method_id) REFERENCES payment_method(id) ON DELETE SET NULL
);
CREATE INDEX IF NOT EXISTS idx_mas_member_id ON member_additional_subscription(member_id);
CREATE INDEX IF NOT EXISTS idx_mas_service_id ON member_additional_subscription(additional_service_id);
CREATE INDEX IF NOT EXISTS idx_mas_status ON member_additional_subscription(status);
CREATE INDEX IF NOT EXISTS idx_mas_end_date ON member_additional_subscription(end_date);
