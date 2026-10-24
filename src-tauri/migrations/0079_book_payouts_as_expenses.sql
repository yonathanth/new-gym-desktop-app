-- Payouts paid on the website are booked here as expenses after all, so they count in
-- this app's finances and, once synced, the website's. Each paid payout keeps the id of
-- its expense, so a payment changed or undone on the website changes or removes it.

ALTER TABLE staff_payout_record ADD COLUMN transaction_id INTEGER;

INSERT INTO expense_category (name, description, is_active)
SELECT 'Salaries & commissions', 'Staff payouts paid on the website', 1
 WHERE NOT EXISTS (SELECT 1 FROM expense_category WHERE name = 'Salaries & commissions');
