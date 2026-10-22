-- Biometric templates captured at the terminal.
--
-- On access-control firmware, ENROLL_BIO does not leave the template on the device:
-- the terminal captures it, uploads it to the server, and expects the server to
-- write it back with `DATA UPDATE biodata`. Without that round trip the user is
-- created but shows zero faces and zero fingerprints, which is exactly what we saw.
--
-- Keeping the template here also means a replacement terminal can be reloaded from
-- the app instead of re-enrolling every member in person.
ALTER TABLE device_credential ADD COLUMN template_data TEXT;

-- The version and format fields the device reports alongside the template. They have
-- to be echoed back verbatim or the device cannot interpret what it is given.
ALTER TABLE device_credential ADD COLUMN template_major_ver TEXT;
ALTER TABLE device_credential ADD COLUMN template_minor_ver TEXT;
