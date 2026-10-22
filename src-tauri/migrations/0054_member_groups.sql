-- Group plans: people who sign up together, pay together, and are then managed one by
-- one like everybody else.
--
-- A member's subscription stays on their own row. The group is only a record of who
-- started together and on which payment, so freezing, expiry, attendance and the door
-- keep working per person with nothing to learn about groups.

-- A plan with `group_size` set can only be taken by exactly that many people at once.
-- `group_pricing` says what `price` means for it: 'total' is the price of the whole
-- group and is booked as one payment against the group; 'per_person' is each
-- person's price and is booked as one payment per member. Both NULL on an ordinary
-- plan, which is every plan that existed before this.
ALTER TABLE service ADD COLUMN group_size INTEGER;
ALTER TABLE service ADD COLUMN group_pricing TEXT;

CREATE TABLE IF NOT EXISTS member_group (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  name TEXT NOT NULL,
  -- The group plan of the latest period started, kept for display and renewal.
  service_id INTEGER,
  notes TEXT,
  created_at DATETIME DEFAULT CURRENT_TIMESTAMP NOT NULL,
  updated_at DATETIME DEFAULT CURRENT_TIMESTAMP NOT NULL,
  FOREIGN KEY(service_id) REFERENCES service(id) ON DELETE SET NULL
);
CREATE INDEX IF NOT EXISTS idx_member_group_name ON member_group(name);

-- Who is or was in a group. `left_at` is set when someone renews on their own or is
-- dropped from a group renewal; the row stays so the history is not lost.
CREATE TABLE IF NOT EXISTS member_group_member (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  group_id INTEGER NOT NULL,
  member_id INTEGER NOT NULL,
  joined_at DATETIME DEFAULT CURRENT_TIMESTAMP NOT NULL,
  left_at DATETIME,
  FOREIGN KEY(group_id) REFERENCES member_group(id) ON DELETE CASCADE,
  FOREIGN KEY(member_id) REFERENCES member(id) ON DELETE CASCADE
);
CREATE INDEX IF NOT EXISTS idx_mgm_group ON member_group_member(group_id);
CREATE INDEX IF NOT EXISTS idx_mgm_member ON member_group_member(member_id);
-- One current group per member.
CREATE UNIQUE INDEX IF NOT EXISTS idx_mgm_one_current
  ON member_group_member(member_id) WHERE left_at IS NULL;

-- The group a payment was taken for. A 'total' payment has this and no member; a
-- 'per_person' payment has both, so each row still belongs to its member.
ALTER TABLE "transaction" ADD COLUMN member_group_id INTEGER REFERENCES member_group(id) ON DELETE SET NULL;
CREATE INDEX IF NOT EXISTS idx_transaction_member_group ON "transaction"(member_group_id);
