-- Add Registration fee income category for existing databases that ran 0005 before it was added to the seed
INSERT OR IGNORE INTO income_category (name, description) VALUES
  ('Registration fee', 'One-time registration or sign-up fee');
