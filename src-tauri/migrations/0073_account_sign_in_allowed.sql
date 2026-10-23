-- Accounts can be kept from signing in without deleting them: a blocked account is
-- left off the sign-in screen and its PIN is refused. Admins block supervisors and
-- staff; supervisors block staff. Nobody blocks themselves or the root account.
ALTER TABLE app_user ADD COLUMN login_disabled INTEGER NOT NULL DEFAULT 0;
