-- Group plans that take "N or more" people instead of exactly N.
--
-- With `group_open_ended` = 1, `group_size` is the smallest group the plan allows
-- and the price is always per person, so the charge grows with the group. 0 keeps
-- the existing meaning (exactly `group_size` people), which is every plan that
-- existed before this. Ordinary plans ignore it.
--
-- Additive only: no existing row is changed. The column stays local; it is not part
-- of the sync payload.
ALTER TABLE service ADD COLUMN group_open_ended INTEGER NOT NULL DEFAULT 0;
