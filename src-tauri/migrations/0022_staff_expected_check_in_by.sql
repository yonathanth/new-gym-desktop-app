-- Per-staff "expected check-in by" time (HH:MM). If staff scans after this time, attendance is not recorded and "You're late" is shown.
ALTER TABLE staff ADD COLUMN expected_check_in_by TEXT;
