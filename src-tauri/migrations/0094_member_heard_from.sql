-- How a member heard about the gym (TikTok, a friend, ...), chosen from a list when
-- the field is switched on in Settings. Empty when it was not asked.
--
-- Additive only: one nullable column. Existing members keep NULL, shown as "Not
-- recorded". It stays on this computer: it is not one of the synced member columns.
ALTER TABLE member ADD COLUMN heard_from TEXT;
