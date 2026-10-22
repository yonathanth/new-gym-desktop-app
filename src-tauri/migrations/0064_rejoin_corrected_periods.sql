-- A correction that moved a member's start date past the end of their paid period
-- used to record a second, unpaid period instead of fixing the first, so the payment
-- stayed behind on a period that never happened and a later plan change found nothing
-- to credit. Corrections now fix the period in place; this puts back the ones already
-- split: where a recorded correction made the member's newest period, that period
-- takes over the payment of the one before it, which goes.

CREATE TEMP TABLE split_period AS
SELECT latest.id AS keep_id, prev.id AS drop_id, prev.transaction_id AS tx, prev.credit_value AS credit
  FROM member_plan_history latest
  JOIN member_plan_history prev
    ON prev.id = (SELECT MAX(id) FROM member_plan_history p
                   WHERE p.member_id = latest.member_id AND p.id < latest.id)
 WHERE latest.id = (SELECT MAX(id) FROM member_plan_history WHERE member_id = latest.member_id)
   AND latest.transaction_id IS NULL
   AND latest.credit_value = 0
   AND (prev.transaction_id IS NOT NULL OR prev.credit_value > 0)
   AND EXISTS (
     SELECT 1 FROM subscription_correction c
      WHERE c.member_id = latest.member_id AND c.kind = 'plan'
        AND ABS(julianday(c.created_at) - julianday(latest.created_at)) < 5.0 / 86400.0);

UPDATE member_plan_history
   SET transaction_id = (SELECT tx FROM split_period WHERE keep_id = member_plan_history.id),
       credit_value = (SELECT credit FROM split_period WHERE keep_id = member_plan_history.id),
       updated_at = CURRENT_TIMESTAMP
 WHERE id IN (SELECT keep_id FROM split_period);

DELETE FROM member_plan_history WHERE id IN (SELECT drop_id FROM split_period);

DROP TABLE split_period;
