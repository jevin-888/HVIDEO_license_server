#!/bin/bash
mysql -h 127.0.0.1 -P 3306 -u license_app -pLicenseAppPass license << 'SQLEOF'
ALTER TABLE users ADD COLUMN monthly_quota BIGINT NULL DEFAULT NULL AFTER contact;
ALTER TABLE users ADD COLUMN used_quota BIGINT NULL DEFAULT 0 AFTER monthly_quota;
SHOW COLUMNS FROM users LIKE '%quota%';
SQLEOF
