-- Renewal SMS message template (placeholders: {name}, {expiry_date}, {days_left}, {service})
ALTER TABLE system_settings ADD COLUMN sms_renewal_template TEXT;
