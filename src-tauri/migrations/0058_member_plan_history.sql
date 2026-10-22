-- Which plan each member was on, and from when to when.
--
-- Until now only the current plan lived on the member row; each renewal or change
-- overwrote the last, and the only trace of earlier periods was on their payments,
-- which go when an admin clears the finance records. One row per period instead,
-- written by the repository functions that start or change a period.
--
-- The plan name is copied so the history still reads right after a plan is renamed or
-- deleted. The payment link is optional and simply clears if the payment is removed.
CREATE TABLE IF NOT EXISTS member_plan_history (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  member_id INTEGER NOT NULL,
  service_id INTEGER,
  service_name TEXT NOT NULL,
  start_date DATETIME NOT NULL,
  end_date DATETIME NOT NULL,
  transaction_id INTEGER,
  created_at DATETIME DEFAULT CURRENT_TIMESTAMP NOT NULL,
  updated_at DATETIME DEFAULT CURRENT_TIMESTAMP NOT NULL,

  FOREIGN KEY(member_id) REFERENCES member(id) ON DELETE CASCADE,
  FOREIGN KEY(service_id) REFERENCES service(id) ON DELETE SET NULL,
  FOREIGN KEY(transaction_id) REFERENCES "transaction"(id) ON DELETE SET NULL
);

CREATE INDEX IF NOT EXISTS idx_member_plan_history_member ON member_plan_history(member_id, start_date);

-- Earlier periods, as far as their payments still tell.
INSERT INTO member_plan_history (member_id, service_id, service_name, start_date, end_date, transaction_id, created_at)
SELECT t.member_id, t.service_id, s.name, t.subscription_period_start, t.subscription_period_end,
       MIN(t.id), MIN(t.created_at)
  FROM "transaction" t
  JOIN member m ON m.id = t.member_id
  JOIN service s ON s.id = t.service_id
 WHERE t.transaction_type = 'income'
   AND t.subscription_period_start IS NOT NULL
   AND t.subscription_period_end IS NOT NULL
 GROUP BY t.member_id, t.service_id, date(t.subscription_period_start);

-- The period each member is on now, unless a payment already recorded it.
INSERT INTO member_plan_history (member_id, service_id, service_name, start_date, end_date, created_at)
SELECT m.id, m.service_id, s.name, m.subscription_start_date, m.subscription_end_date, m.subscription_start_date
  FROM member m
  JOIN service s ON s.id = m.service_id
 WHERE m.status <> 'pending'
   AND NOT EXISTS (
     SELECT 1 FROM member_plan_history h
      WHERE h.member_id = m.id AND h.service_id = m.service_id
        AND date(h.start_date) = date(m.subscription_start_date)
   );

-- A period's end moves with freezes; the current one takes the member's end date.
UPDATE member_plan_history
   SET end_date = (SELECT m.subscription_end_date FROM member m WHERE m.id = member_plan_history.member_id)
 WHERE EXISTS (
   SELECT 1 FROM member m
    WHERE m.id = member_plan_history.member_id AND m.service_id = member_plan_history.service_id
      AND date(m.subscription_start_date) = date(member_plan_history.start_date)
 );
