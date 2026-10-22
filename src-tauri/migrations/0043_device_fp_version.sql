-- The template version the terminal reports about itself at registration.
--
-- Fingerprint uploads arrive with no MAJOR_VER/MINOR_VER, but the write-back that
-- makes them stick needs one. Guessing a value got the write-back rejected with -30,
-- so the device's own `~ZKFPVersion` is recorded and echoed back instead.
ALTER TABLE device_terminal ADD COLUMN fp_version TEXT;
