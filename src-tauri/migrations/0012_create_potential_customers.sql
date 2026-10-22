-- Create potential_customer table for storing potential customers fetched from cloud
CREATE TABLE IF NOT EXISTS potential_customer (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    cloud_id INTEGER UNIQUE NOT NULL,
    full_name TEXT NOT NULL,
    phone_number TEXT NOT NULL,
    email TEXT,
    registered_at DATETIME NOT NULL,
    status TEXT DEFAULT 'pending' NOT NULL,
    converted_at DATETIME,
    converted_to_member_id INTEGER,
    notes TEXT,
    last_synced_at DATETIME,
    created_at DATETIME DEFAULT CURRENT_TIMESTAMP NOT NULL,
    updated_at DATETIME DEFAULT CURRENT_TIMESTAMP NOT NULL,
    FOREIGN KEY (converted_to_member_id) REFERENCES member(id) ON DELETE SET NULL
);

-- Create indexes for better query performance
CREATE INDEX IF NOT EXISTS idx_potential_customer_cloud_id ON potential_customer(cloud_id);
CREATE INDEX IF NOT EXISTS idx_potential_customer_phone_number ON potential_customer(phone_number);
CREATE INDEX IF NOT EXISTS idx_potential_customer_status ON potential_customer(status);
CREATE INDEX IF NOT EXISTS idx_potential_customer_registered_at ON potential_customer(registered_at);

