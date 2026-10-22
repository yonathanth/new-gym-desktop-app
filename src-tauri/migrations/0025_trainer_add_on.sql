ALTER TABLE system_settings ADD COLUMN trainer_add_on_default_amount REAL NOT NULL DEFAULT 0;

INSERT INTO income_category (name, description)
SELECT 'Trainer add-on', 'Personal training / trainer package add-on'
WHERE NOT EXISTS (SELECT 1 FROM income_category WHERE name = 'Trainer add-on');
