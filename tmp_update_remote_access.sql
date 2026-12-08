ALTER TABLE devices ADD COLUMN remote_port INT NULL COMMENT 'FRP remote port';
ALTER TABLE devices ADD COLUMN remote_url VARCHAR(255) NULL COMMENT 'FRP remote url';

UPDATE devices
SET remote_port = 18081,
    remote_url = 'http://60.205.127.117:18081'
WHERE serial = 'f26c1e9b7319ed69'
   OR fingerprint = 'f26c1e9b7319ed69';

SELECT serial, fingerprint, lan_ip, web_port, remote_port, remote_url
FROM devices
WHERE serial = 'f26c1e9b7319ed69'
   OR fingerprint = 'f26c1e9b7319ed69';
