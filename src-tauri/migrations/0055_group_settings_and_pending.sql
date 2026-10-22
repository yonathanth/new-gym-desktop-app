-- Grouping members who are already registered moves their dates and records no
-- payment, so it is off until a manager switches it on. Once on, any role may use it.
ALTER TABLE system_settings ADD COLUMN group_assign_enabled INTEGER NOT NULL DEFAULT 0;

-- A group can be registered as pending and activated later, like a single member.
-- When it paid at registration, this holds when, so activating it does not charge
-- it a second time. Cleared when the group is activated.
ALTER TABLE member_group ADD COLUMN paid_pending_at DATETIME;
