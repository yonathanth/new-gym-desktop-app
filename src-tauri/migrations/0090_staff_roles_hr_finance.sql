-- Two more staff positions: HR and Finance.
--
-- Additive only: two rows inserted into staff_role (skipped if a role of that name is
-- already there). No existing row is changed. They share Other's sort position, so the
-- list (ordered by sort_order, then name) reads ... Physiotherapist, Finance, HR, Other.
-- staff_role syncs to the website as a generic record, as every other role does.
INSERT OR IGNORE INTO staff_role (name, is_trainer, sort_order) VALUES
  ('Finance', 0, 10),
  ('HR', 0, 10);
