-- Price history for everything the gym sells: membership plans (service), add-ons
-- (additional_service) and their variants, and drop-in types (usage_service).
--
-- Additive only: one new local table and triggers that write to it. No existing table
-- or row is changed, and the table is not in the sync lists, so the website sees
-- nothing new.
--
-- Each row is one price and the period it applied: valid_from up to valid_to (NULL =
-- still the price). The current prices are written once now with valid_from NULL,
-- because when they started is not known: nothing recorded price changes before this.
-- From here on the triggers record every change as it happens.
CREATE TABLE IF NOT EXISTS price_history (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  item_type TEXT NOT NULL CHECK (item_type IN ('service', 'additional_service', 'additional_service_variant', 'usage_service')),
  item_id INTEGER NOT NULL,
  price REAL NOT NULL,
  valid_from DATETIME,
  valid_to DATETIME,
  -- The account signed in when the price was set (see current_actor, 0082).
  changed_by INTEGER,
  recorded_at DATETIME DEFAULT CURRENT_TIMESTAMP NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_price_history_item ON price_history(item_type, item_id);

INSERT INTO price_history (item_type, item_id, price, valid_from)
  SELECT 'service', id, price, NULL FROM service
   WHERE id NOT IN (SELECT item_id FROM price_history WHERE item_type = 'service');
INSERT INTO price_history (item_type, item_id, price, valid_from)
  SELECT 'additional_service', id, price, NULL FROM additional_service
   WHERE id NOT IN (SELECT item_id FROM price_history WHERE item_type = 'additional_service');
INSERT INTO price_history (item_type, item_id, price, valid_from)
  SELECT 'additional_service_variant', id, price, NULL FROM additional_service_variant
   WHERE id NOT IN (SELECT item_id FROM price_history WHERE item_type = 'additional_service_variant');
INSERT INTO price_history (item_type, item_id, price, valid_from)
  SELECT 'usage_service', id, price, NULL FROM usage_service
   WHERE id NOT IN (SELECT item_id FROM price_history WHERE item_type = 'usage_service');

-- Plans
CREATE TRIGGER IF NOT EXISTS trg_price_history_service_ins AFTER INSERT ON service
BEGIN
  INSERT INTO price_history (item_type, item_id, price, valid_from, changed_by)
  VALUES ('service', NEW.id, NEW.price, CURRENT_TIMESTAMP, (SELECT user_id FROM current_actor WHERE id = 1));
END;
CREATE TRIGGER IF NOT EXISTS trg_price_history_service_upd AFTER UPDATE OF price ON service
WHEN OLD.price IS NOT NEW.price
BEGIN
  UPDATE price_history SET valid_to = CURRENT_TIMESTAMP
   WHERE item_type = 'service' AND item_id = NEW.id AND valid_to IS NULL;
  INSERT INTO price_history (item_type, item_id, price, valid_from, changed_by)
  VALUES ('service', NEW.id, NEW.price, CURRENT_TIMESTAMP, (SELECT user_id FROM current_actor WHERE id = 1));
END;

-- Add-ons
CREATE TRIGGER IF NOT EXISTS trg_price_history_addon_ins AFTER INSERT ON additional_service
BEGIN
  INSERT INTO price_history (item_type, item_id, price, valid_from, changed_by)
  VALUES ('additional_service', NEW.id, NEW.price, CURRENT_TIMESTAMP, (SELECT user_id FROM current_actor WHERE id = 1));
END;
CREATE TRIGGER IF NOT EXISTS trg_price_history_addon_upd AFTER UPDATE OF price ON additional_service
WHEN OLD.price IS NOT NEW.price
BEGIN
  UPDATE price_history SET valid_to = CURRENT_TIMESTAMP
   WHERE item_type = 'additional_service' AND item_id = NEW.id AND valid_to IS NULL;
  INSERT INTO price_history (item_type, item_id, price, valid_from, changed_by)
  VALUES ('additional_service', NEW.id, NEW.price, CURRENT_TIMESTAMP, (SELECT user_id FROM current_actor WHERE id = 1));
END;

-- Add-on variants
CREATE TRIGGER IF NOT EXISTS trg_price_history_variant_ins AFTER INSERT ON additional_service_variant
BEGIN
  INSERT INTO price_history (item_type, item_id, price, valid_from, changed_by)
  VALUES ('additional_service_variant', NEW.id, NEW.price, CURRENT_TIMESTAMP, (SELECT user_id FROM current_actor WHERE id = 1));
END;
CREATE TRIGGER IF NOT EXISTS trg_price_history_variant_upd AFTER UPDATE OF price ON additional_service_variant
WHEN OLD.price IS NOT NEW.price
BEGIN
  UPDATE price_history SET valid_to = CURRENT_TIMESTAMP
   WHERE item_type = 'additional_service_variant' AND item_id = NEW.id AND valid_to IS NULL;
  INSERT INTO price_history (item_type, item_id, price, valid_from, changed_by)
  VALUES ('additional_service_variant', NEW.id, NEW.price, CURRENT_TIMESTAMP, (SELECT user_id FROM current_actor WHERE id = 1));
END;

-- Drop-in types
CREATE TRIGGER IF NOT EXISTS trg_price_history_usage_ins AFTER INSERT ON usage_service
BEGIN
  INSERT INTO price_history (item_type, item_id, price, valid_from, changed_by)
  VALUES ('usage_service', NEW.id, NEW.price, CURRENT_TIMESTAMP, (SELECT user_id FROM current_actor WHERE id = 1));
END;
CREATE TRIGGER IF NOT EXISTS trg_price_history_usage_upd AFTER UPDATE OF price ON usage_service
WHEN OLD.price IS NOT NEW.price
BEGIN
  UPDATE price_history SET valid_to = CURRENT_TIMESTAMP
   WHERE item_type = 'usage_service' AND item_id = NEW.id AND valid_to IS NULL;
  INSERT INTO price_history (item_type, item_id, price, valid_from, changed_by)
  VALUES ('usage_service', NEW.id, NEW.price, CURRENT_TIMESTAMP, (SELECT user_id FROM current_actor WHERE id = 1));
END;
