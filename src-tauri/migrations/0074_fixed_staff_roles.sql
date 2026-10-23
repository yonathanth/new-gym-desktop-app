-- Staff roles become a fixed list; new roles can no longer be made up. Only Trainer
-- can be assigned to members. Existing staff move to the closest role by what their
-- old role says; anything unclear becomes Other. The website maps Manager and Trainer
-- to its logins, so a fixed spelling also ends logins lost to a typo.

UPDATE staff SET role = CASE
    WHEN role IS NULL OR TRIM(role) = '' THEN role
    WHEN LOWER(role) LIKE '%nutrition%' OR LOWER(role) LIKE '%diet%' THEN 'Nutritionist'
    WHEN LOWER(role) LIKE '%physio%' OR LOWER(role) LIKE '%therap%' OR LOWER(role) LIKE '%massage%' THEN 'Physiotherapist'
    WHEN LOWER(role) LIKE '%train%' OR LOWER(role) LIKE '%coach%' OR LOWER(role) LIKE '%instructor%'
         OR LOWER(TRIM(role)) = 'pt' THEN 'Trainer'
    WHEN LOWER(role) LIKE '%manag%' OR LOWER(role) LIKE '%supervis%' THEN 'Manager'
    WHEN LOWER(role) LIKE '%recep%' OR LOWER(role) LIKE '%front%' OR LOWER(role) LIKE '%desk%' THEN 'Receptionist'
    WHEN LOWER(role) LIKE '%cash%' OR LOWER(role) LIKE '%account%' OR LOWER(role) LIKE '%financ%' THEN 'Cashier'
    WHEN LOWER(role) LIKE '%clean%' OR LOWER(role) LIKE '%janitor%' THEN 'Cleaner'
    WHEN LOWER(role) LIKE '%mainten%' OR LOWER(role) LIKE '%technic%' THEN 'Maintenance'
    WHEN LOWER(role) LIKE '%secur%' OR LOWER(role) LIKE '%guard%' THEN 'Security'
    ELSE 'Other'
END;

DELETE FROM staff_role WHERE name NOT IN
  ('Manager', 'Trainer', 'Receptionist', 'Cashier', 'Cleaner', 'Maintenance', 'Security',
   'Nutritionist', 'Physiotherapist', 'Other');

INSERT OR IGNORE INTO staff_role (name, is_trainer, sort_order) VALUES
  ('Manager', 0, 1),
  ('Trainer', 1, 2),
  ('Receptionist', 0, 3),
  ('Cashier', 0, 4),
  ('Cleaner', 0, 5),
  ('Maintenance', 0, 6),
  ('Security', 0, 7),
  ('Nutritionist', 0, 8),
  ('Physiotherapist', 0, 9),
  ('Other', 0, 10);

UPDATE staff_role SET
  is_trainer = CASE WHEN name = 'Trainer' THEN 1 ELSE 0 END,
  sort_order = CASE name
    WHEN 'Manager' THEN 1 WHEN 'Trainer' THEN 2 WHEN 'Receptionist' THEN 3 WHEN 'Cashier' THEN 4
    WHEN 'Cleaner' THEN 5 WHEN 'Maintenance' THEN 6 WHEN 'Security' THEN 7
    WHEN 'Nutritionist' THEN 8 WHEN 'Physiotherapist' THEN 9 ELSE 10 END;
