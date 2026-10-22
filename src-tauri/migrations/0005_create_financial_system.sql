-- Unified transaction table for income and expenses
CREATE TABLE IF NOT EXISTS "transaction" (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  
  -- Core fields
  transaction_type TEXT NOT NULL CHECK(transaction_type IN ('income', 'expense', 'positive_return', 'negative_return')),
  amount REAL NOT NULL CHECK(amount > 0),
  transaction_date DATETIME NOT NULL,
  description TEXT NOT NULL,
  
  -- Income-specific fields (NULL for expenses)
  member_id INTEGER,
  service_id INTEGER,
  payment_method_id INTEGER,  -- FK to payment_method table
  income_category_id INTEGER,  -- FK to income_category table
  payment_status TEXT NOT NULL DEFAULT 'paid' 
    CHECK(payment_status IN ('paid', 'pending', 'cancelled', 'refunded')),
  
  -- Subscription period linking (for income)
  subscription_period_start DATETIME,
  subscription_period_end DATETIME,
  
  -- Expense-specific fields (NULL for income)
  expense_category_id INTEGER,  -- FK to expense_category table
  vendor TEXT,
  
  -- Common fields
  receipt_url TEXT,
  notes TEXT,
  
  -- Reference to original transaction for returns
  reference_transaction_id INTEGER,
  
  created_at DATETIME DEFAULT CURRENT_TIMESTAMP NOT NULL,
  updated_at DATETIME DEFAULT CURRENT_TIMESTAMP NOT NULL,
  
  FOREIGN KEY(member_id) REFERENCES member(id) ON DELETE SET NULL,
  FOREIGN KEY(service_id) REFERENCES service(id) ON DELETE SET NULL,
  FOREIGN KEY(payment_method_id) REFERENCES payment_method(id) ON DELETE SET NULL,
  FOREIGN KEY(income_category_id) REFERENCES income_category(id) ON DELETE SET NULL,
  FOREIGN KEY(expense_category_id) REFERENCES expense_category(id) ON DELETE SET NULL
);

-- Payment method lookup table (user-manageable)
CREATE TABLE IF NOT EXISTS payment_method (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  name TEXT NOT NULL UNIQUE,
  description TEXT,
  is_active INTEGER NOT NULL DEFAULT 1,
  created_at DATETIME DEFAULT CURRENT_TIMESTAMP NOT NULL,
  updated_at DATETIME DEFAULT CURRENT_TIMESTAMP NOT NULL
);

-- Income category lookup table (user-manageable)
CREATE TABLE IF NOT EXISTS income_category (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  name TEXT NOT NULL UNIQUE,
  description TEXT,
  is_active INTEGER NOT NULL DEFAULT 1,
  created_at DATETIME DEFAULT CURRENT_TIMESTAMP NOT NULL,
  updated_at DATETIME DEFAULT CURRENT_TIMESTAMP NOT NULL
);

-- Expense category lookup table (user-manageable)
CREATE TABLE IF NOT EXISTS expense_category (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  name TEXT NOT NULL UNIQUE,
  description TEXT,
  is_active INTEGER NOT NULL DEFAULT 1,
  created_at DATETIME DEFAULT CURRENT_TIMESTAMP NOT NULL,
  updated_at DATETIME DEFAULT CURRENT_TIMESTAMP NOT NULL
);

-- Indexes
CREATE INDEX IF NOT EXISTS idx_transaction_type ON "transaction"(transaction_type);
CREATE INDEX IF NOT EXISTS idx_transaction_date ON "transaction"(transaction_date);
CREATE INDEX IF NOT EXISTS idx_transaction_member_id ON "transaction"(member_id);
CREATE INDEX IF NOT EXISTS idx_transaction_service_id ON "transaction"(service_id);
CREATE INDEX IF NOT EXISTS idx_transaction_payment_status ON "transaction"(payment_status);
CREATE INDEX IF NOT EXISTS idx_transaction_payment_method_id ON "transaction"(payment_method_id);
CREATE INDEX IF NOT EXISTS idx_transaction_income_category_id ON "transaction"(income_category_id);
CREATE INDEX IF NOT EXISTS idx_transaction_expense_category_id ON "transaction"(expense_category_id);
CREATE INDEX IF NOT EXISTS idx_transaction_reference_id ON "transaction"(reference_transaction_id);

-- Insert default payment methods
INSERT INTO payment_method (name, description) VALUES
  ('Cash', 'Cash payment'),
  ('Card', 'Card payment'),
  ('Mobile Money', 'Mobile money transfer'),
  ('Bank Transfer', 'Bank transfer');

-- Insert default income categories
INSERT INTO income_category (name, description) VALUES
  ('Subscription', 'Membership subscription payments'),
  ('Renewal', 'Subscription renewal payments'),
  ('Registration fee', 'One-time registration or sign-up fee'),
  ('Drop-in', 'Daily pass or walk-in fees'),
  ('Personal Training', 'Personal training session fees'),
  ('Merchandise', 'Sales of goods and products'),
  ('Other', 'Other income sources');

-- Insert default expense categories
INSERT INTO expense_category (name, description) VALUES
  ('Rent', 'Rent/lease payments'),
  ('Utilities', 'Electricity, water, internet'),
  ('Equipment', 'Gym equipment purchases'),
  ('Staff', 'Staff salaries and wages'),
  ('Marketing', 'Marketing and advertising'),
  ('Maintenance', 'Maintenance and repairs'),
  ('Other', 'Other expenses');

























