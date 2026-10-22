-- What each plan period is worth travels with the period.
--
-- A period's value was found by matching its plan and start day to a payment, so a
-- correction to either (a plan fixed, a start date moved) lost the payment and the
-- member's credit with it. The period now keeps its payment link through corrections,
-- and this holds any value carried into it that is not a payment: the credit from a
-- plan change. Its worth is this plus what its linked payment still holds.
ALTER TABLE member_plan_history ADD COLUMN credit_value REAL NOT NULL DEFAULT 0;

-- Periods already started by a plan change carry its credit.
UPDATE member_plan_history
   SET credit_value = (
     SELECT CASE c.settlement
              WHEN 'refund' THEN c.credit - c.amount_refunded
              WHEN 'upgrade' THEN CASE WHEN c.start_mode = 'original' THEN c.paid_basis ELSE c.credit END
              ELSE c.credit END
       FROM member_plan_change c
      WHERE c.member_id = member_plan_history.member_id
        AND c.to_service_id = member_plan_history.service_id
        AND date(c.period_start) = date(member_plan_history.start_date)
      ORDER BY c.id DESC LIMIT 1)
 WHERE EXISTS (
   SELECT 1 FROM member_plan_change c
    WHERE c.member_id = member_plan_history.member_id
      AND c.to_service_id = member_plan_history.service_id
      AND date(c.period_start) = date(member_plan_history.start_date));
