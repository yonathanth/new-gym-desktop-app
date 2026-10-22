-- Freeze rules on plans and add-ons, and a history of every freeze.
--
-- A member's row only ever held the *current* freeze, so how often and how long
-- someone had frozen was unknowable, and "two freezes of up to 30 days a term" could
-- not even be checked. The rules are advisory: the desk is warned, never stopped.

-- How much freezing a plan or add-on allows per subscription period. NULL = no
-- limit. `freeze_rule_mode` says how two limits combine: 'any' warns when either
-- is passed, 'all' only when both are.
ALTER TABLE service ADD COLUMN freeze_max_days INTEGER;
ALTER TABLE service ADD COLUMN freeze_max_count INTEGER;
ALTER TABLE service ADD COLUMN freeze_rule_mode TEXT NOT NULL DEFAULT 'any';

ALTER TABLE additional_service ADD COLUMN freeze_max_days INTEGER;
ALTER TABLE additional_service ADD COLUMN freeze_max_count INTEGER;
ALTER TABLE additional_service ADD COLUMN freeze_rule_mode TEXT NOT NULL DEFAULT 'any';

-- One row per freeze, opened when it starts and closed when it ends by any path
-- (manual unfreeze, the automatic end of a timed freeze, reactivation, renewal).
CREATE TABLE IF NOT EXISTS freeze_history (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  member_id INTEGER NOT NULL,
  -- 'membership' | 'addon'
  kind TEXT NOT NULL CHECK (kind IN ('membership', 'addon')),
  -- The add-on subscription frozen; NULL for the membership.
  subscription_id INTEGER,
  -- The plan or add-on at the time, and its name, kept in case either is renamed.
  plan_id INTEGER,
  plan_name TEXT,
  start_date DATETIME NOT NULL,
  -- What was asked for: an end date and a length, or neither for an open-ended one.
  planned_until DATETIME,
  planned_days INTEGER,
  -- When it actually ended; NULL while still frozen.
  ended_at DATETIME,
  reason TEXT,
  created_at DATETIME DEFAULT CURRENT_TIMESTAMP NOT NULL,
  FOREIGN KEY(member_id) REFERENCES member(id) ON DELETE CASCADE
);
CREATE INDEX IF NOT EXISTS idx_freeze_history_member ON freeze_history(member_id, start_date DESC);
CREATE INDEX IF NOT EXISTS idx_freeze_history_sub ON freeze_history(kind, subscription_id);

-- Whoever is frozen right now starts the history with that freeze.
INSERT INTO freeze_history (member_id, kind, plan_id, plan_name, start_date, planned_until, planned_days, reason)
SELECT m.id, 'membership', m.service_id, s.name,
       COALESCE(m.frozen_start_date, m.updated_at), m.frozen_until_date, m.freeze_duration_requested, m.frozen_reason
  FROM member m LEFT JOIN service s ON s.id = m.service_id
 WHERE m.frozen = 1 OR m.status = 'frozen';

INSERT INTO freeze_history (member_id, kind, subscription_id, plan_id, plan_name, start_date, planned_until, planned_days, reason)
SELECT mas.member_id, 'addon', mas.id, mas.additional_service_id, ads.name,
       COALESCE(mas.frozen_start_date, mas.updated_at), mas.frozen_until_date, mas.freeze_duration_requested, mas.frozen_reason
  FROM member_additional_subscription mas
  JOIN additional_service ads ON ads.id = mas.additional_service_id
 WHERE mas.frozen = 1;
