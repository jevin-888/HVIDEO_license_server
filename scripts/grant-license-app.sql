CREATE USER IF NOT EXISTS 'license_app'@'172.18.%' IDENTIFIED BY 'LicenseAppPass';
CREATE USER IF NOT EXISTS 'license_app'@'%' IDENTIFIED BY 'LicenseAppPass';
GRANT ALL PRIVILEGES ON license.* TO 'license_app'@'172.18.%';
GRANT ALL PRIVILEGES ON license.* TO 'license_app'@'%';
FLUSH PRIVILEGES;
