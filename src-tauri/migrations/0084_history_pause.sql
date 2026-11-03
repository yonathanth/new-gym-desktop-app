-- Keeps the history triggers from 0082 and 0083 quiet during a backup restore.
--
-- A restore re-inserts every row inside one transaction, and those rows already carry
-- their history in the backup: recording them again would duplicate price history and
-- clash with the restored transaction_recorder rows. While a row is in history_pause
-- (the restore adds it and removes it before committing) the triggers do nothing.
--
-- Additive only: one new empty table, and the same triggers recreated with that check.
-- Dropping and recreating a trigger changes no data. 0082 and 0083 are left exactly as
-- they were applied.
CREATE TABLE IF NOT EXISTS history_pause (
  id INTEGER PRIMARY KEY CHECK (id = 1)
);

DROP TRIGGER IF EXISTS trg_transaction_recorder;
CREATE TRIGGER trg_transaction_recorder
AFTER INSERT ON "transaction"
WHEN (SELECT user_id FROM current_actor WHERE id = 1) IS NOT NULL
  AND NOT EXISTS (SELECT 1 FROM history_pause)
BEGIN
  INSERT OR IGNORE INTO transaction_recorder (transaction_id, user_id)
  VALUES (NEW.id, (SELECT user_id FROM current_actor WHERE id = 1));
END;

-- Plans
DROP TRIGGER IF EXISTS trg_price_history_service_ins;
CREATE TRIGGER trg_price_history_service_ins AFTER INSERT ON service
WHEN NOT EXISTS (SELECT 1 FROM history_pause)
BEGIN
  INSERT INTO price_history (item_type, item_id, price, valid_from, changed_by)
  VALUES ('service', NEW.id, NEW.price, CURRENT_TIMESTAMP, (SELECT user_id FROM current_actor WHERE id = 1));
END;
DROP TRIGGER IF EXISTS trg_price_history_service_upd;
CREATE TRIGGER trg_price_history_service_upd AFTER UPDATE OF price ON service
WHEN OLD.price IS NOT NEW.price AND NOT EXISTS (SELECT 1 FROM history_pause)
BEGIN
  UPDATE price_history SET valid_to = CURRENT_TIMESTAMP
   WHERE item_type = 'service' AND item_id = NEW.id AND valid_to IS NULL;
  INSERT INTO price_history (item_type, item_id, price, valid_from, changed_by)
  VALUES ('service', NEW.id, NEW.price, CURRENT_TIMESTAMP, (SELECT user_id FROM current_actor WHERE id = 1));
END;

-- Add-ons
DROP TRIGGER IF EXISTS trg_price_history_addon_ins;
CREATE TRIGGER trg_price_history_addon_ins AFTER INSERT ON additional_service
WHEN NOT EXISTS (SELECT 1 FROM history_pause)
BEGIN
  INSERT INTO price_history (item_type, item_id, price, valid_from, changed_by)
  VALUES ('additional_service', NEW.id, NEW.price, CURRENT_TIMESTAMP, (SELECT user_id FROM current_actor WHERE id = 1));
END;
DROP TRIGGER IF EXISTS trg_price_history_addon_upd;
CREATE TRIGGER trg_price_history_addon_upd AFTER UPDATE OF price ON additional_service
WHEN OLD.price IS NOT NEW.price AND NOT EXISTS (SELECT 1 FROM history_pause)
BEGIN
  UPDATE price_history SET valid_to = CURRENT_TIMESTAMP
   WHERE item_type = 'additional_service' AND item_id = NEW.id AND valid_to IS NULL;
  INSERT INTO price_history (item_type, item_id, price, valid_from, changed_by)
  VALUES ('additional_service', NEW.id, NEW.price, CURRENT_TIMESTAMP, (SELECT user_id FROM current_actor WHERE id = 1));
END;

-- Add-on variants
DROP TRIGGER IF EXISTS trg_price_history_variant_ins;
CREATE TRIGGER trg_price_history_variant_ins AFTER INSERT ON additional_service_variant
WHEN NOT EXISTS (SELECT 1 FROM history_pause)
BEGIN
  INSERT INTO price_history (item_type, item_id, price, valid_from, changed_by)
  VALUES ('additional_service_variant', NEW.id, NEW.price, CURRENT_TIMESTAMP, (SELECT user_id FROM current_actor WHERE id = 1));
END;
DROP TRIGGER IF EXISTS trg_price_history_variant_upd;
CREATE TRIGGER trg_price_history_variant_upd AFTER UPDATE OF price ON additional_service_variant
WHEN OLD.price IS NOT NEW.price AND NOT EXISTS (SELECT 1 FROM history_pause)
BEGIN
  UPDATE price_history SET valid_to = CURRENT_TIMESTAMP
   WHERE item_type = 'additional_service_variant' AND item_id = NEW.id AND valid_to IS NULL;
  INSERT INTO price_history (item_type, item_id, price, valid_from, changed_by)
  VALUES ('additional_service_variant', NEW.id, NEW.price, CURRENT_TIMESTAMP, (SELECT user_id FROM current_actor WHERE id = 1));
END;

-- Drop-in types
DROP TRIGGER IF EXISTS trg_price_history_usage_ins;
CREATE TRIGGER trg_price_history_usage_ins AFTER INSERT ON usage_service
WHEN NOT EXISTS (SELECT 1 FROM history_pause)
BEGIN
  INSERT INTO price_history (item_type, item_id, price, valid_from, changed_by)
  VALUES ('usage_service', NEW.id, NEW.price, CURRENT_TIMESTAMP, (SELECT user_id FROM current_actor WHERE id = 1));
END;
DROP TRIGGER IF EXISTS trg_price_history_usage_upd;
CREATE TRIGGER trg_price_history_usage_upd AFTER UPDATE OF price ON usage_service
WHEN OLD.price IS NOT NEW.price AND NOT EXISTS (SELECT 1 FROM history_pause)
BEGIN
  UPDATE price_history SET valid_to = CURRENT_TIMESTAMP
   WHERE item_type = 'usage_service' AND item_id = NEW.id AND valid_to IS NULL;
  INSERT INTO price_history (item_type, item_id, price, valid_from, changed_by)
  VALUES ('usage_service', NEW.id, NEW.price, CURRENT_TIMESTAMP, (SELECT user_id FROM current_actor WHERE id = 1));
END;
