-- Finances counted from a date. Set it to when the app really started being used (or
-- any date after which the books are trustworthy) and every financial screen ignores
-- earlier records: lists, totals, reports, the dashboard, histories. Nothing is
-- deleted: clearing the date brings everything back, and the sync still sends it all
-- (the website has its own, separate setting).
--
-- finance_start_date is a local date, YYYY-MM-DD; NULL means everything counts.
ALTER TABLE system_settings ADD COLUMN finance_start_date TEXT;

-- What financial screens read. Writes, corrections (refunds, plan changes), the sync
-- and exports keep using "transaction" itself.
CREATE VIEW IF NOT EXISTS finance_transaction AS
  SELECT * FROM "transaction"
   WHERE (SELECT finance_start_date FROM system_settings LIMIT 1) IS NULL
      OR date(transaction_date, 'localtime') >= (SELECT finance_start_date FROM system_settings LIMIT 1);
