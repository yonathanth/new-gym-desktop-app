-- Whether a plan change started the new plan today, crediting the unused part of the
-- old one ('today'), or re-priced the whole period as the new plan from its original
-- start, crediting everything paid ('original'). The second is for upgrades only.
ALTER TABLE member_plan_change ADD COLUMN start_mode TEXT NOT NULL DEFAULT 'today';
