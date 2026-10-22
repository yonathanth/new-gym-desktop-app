-- "Relink all" on the terminal audit page rebuilds member/staff links from the users
-- the terminal holds. It is for recovering from an old backup, so it stays hidden
-- until a manager switches it on.
ALTER TABLE system_settings ADD COLUMN relink_enabled INTEGER NOT NULL DEFAULT 0;
