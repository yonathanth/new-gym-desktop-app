-- Sponsored plans, add-ons and drop-in types: ones the gym gives on someone else's
-- account (a sponsor, a partner, the gym itself). They are highlighted in the lists,
-- only an admin, or an account given services.sponsored.assign, can put someone on
-- one, and the website keeps them off its public price list and online sales.
--
-- Additive only: one column per table, NOT NULL with a default of 0, so every existing
-- row reads as "not sponsored" and older app versions, which never name the column,
-- keep working. No row is changed. The flag syncs: add-ons and drop-ins carry it in
-- their record data, which every API version stores; a plan sends it only to an API
-- on sync protocol 5, since an older one refuses unknown fields.
ALTER TABLE service ADD COLUMN is_sponsored INTEGER NOT NULL DEFAULT 0;
ALTER TABLE additional_service ADD COLUMN is_sponsored INTEGER NOT NULL DEFAULT 0;
ALTER TABLE usage_service ADD COLUMN is_sponsored INTEGER NOT NULL DEFAULT 0;
