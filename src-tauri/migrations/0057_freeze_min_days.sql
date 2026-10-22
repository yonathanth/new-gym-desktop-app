-- The shortest a single freeze should be, per plan and per add-on. NULL = no minimum.
-- Advisory like the other limits: the desk is warned, never stopped.
ALTER TABLE service ADD COLUMN freeze_min_days INTEGER;
ALTER TABLE additional_service ADD COLUMN freeze_min_days INTEGER;
