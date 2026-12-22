-- Off-peak (and other restricted-hours) plans.
--
-- An access schedule is a set of weekly time ranges, up to three a day, during which
-- people on a plan that uses it may pass the door. The app writes each schedule to the
-- ZKTeco terminal as one of its numbered Time Rules (`time_rule_id`, 2 and up; rule 1
-- stays the built-in always-open rule everyone else uses), and the terminal enforces it
-- on its own clock, so it holds even while this computer is off.
--
-- `windows` is JSON: seven lists (Sunday first), each of up to three [start, end] pairs
-- in minutes after midnight, for example [[], [[360, 960]], ...] for Monday 06:00-16:00.
-- `terminal_synced_at` / `terminal_error` record what the terminal last said about it.
--
-- Additive only: a new table and one nullable column. Existing plans get NULL, which
-- keeps their door access exactly as it is (any hour). Neither is synced to the website.

CREATE TABLE IF NOT EXISTS access_schedule (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  name TEXT NOT NULL,
  time_rule_id INTEGER NOT NULL UNIQUE,
  windows TEXT NOT NULL DEFAULT '[[],[],[],[],[],[],[]]',
  terminal_synced_at DATETIME,
  terminal_error TEXT,
  created_at DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP,
  updated_at DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP
);

ALTER TABLE service ADD COLUMN access_schedule_id INTEGER REFERENCES access_schedule(id) ON DELETE SET NULL;
