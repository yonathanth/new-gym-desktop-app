-- The built-in accounts are shalops-ad (admin), shalops-sv (supervisor) and
-- shalops-st (staff, the receptionist). They used to be re-created whenever they were
-- missing, so deleting shalops-sv or shalops-st only lasted until the next sign-in.
--
-- Now all three are created once, on installation (or, on an existing install, once
-- more on the first start after this update, which restores any that went missing),
-- and a row here records that it happened. After that only shalops-ad is kept in
-- place; the other two may be deleted once someone else holds their role.
--
-- Its own table rather than a settings column: the settings row is created later,
-- on first use, and may not exist yet when the accounts are seeded.
CREATE TABLE IF NOT EXISTS setup_step (
  step TEXT PRIMARY KEY,
  done_at DATETIME DEFAULT CURRENT_TIMESTAMP NOT NULL
);
