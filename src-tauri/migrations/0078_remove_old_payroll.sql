-- The earlier in-app payroll was never used: payroll now lives on the website (see
-- 0077). Its tables go, and so does its 'Salaries & commissions' expense category,
-- unless something was booked under it.

DROP TABLE IF EXISTS payroll_payout;
DROP TABLE IF EXISTS staff_commission_rule;
DROP TABLE IF EXISTS staff_pay_profile;

DELETE FROM expense_category
 WHERE name = 'Salaries & commissions'
   AND NOT EXISTS (SELECT 1 FROM "transaction" t WHERE t.expense_category_id = expense_category.id);
