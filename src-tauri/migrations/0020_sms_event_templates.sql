-- SMS templates for event-triggered messages
ALTER TABLE system_settings ADD COLUMN sms_registration_template TEXT;
ALTER TABLE system_settings ADD COLUMN sms_renewal_thank_you_template TEXT;
ALTER TABLE system_settings ADD COLUMN sms_measurement_progress_template TEXT;
