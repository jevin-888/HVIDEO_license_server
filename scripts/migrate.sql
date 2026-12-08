-- 旧库升级：若 license 库是早期版本建的，缺表或缺列，执行本脚本补齐（新部署直接用 init-db.sql 即可）
-- 执行：mysql -uroot license < scripts/migrate.sql  （列已存在时会报错，忽略即可）

USE license;

-- 1. 补表（若无）
CREATE TABLE IF NOT EXISTS token_blacklist (
    jti VARCHAR(64) PRIMARY KEY,
    expires_at BIGINT NOT NULL,
    KEY idx_expires (expires_at)
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4;

CREATE TABLE IF NOT EXISTS license_issue_records (
    id VARCHAR(36) PRIMARY KEY,
    agent_id VARCHAR(36) NOT NULL,
    device_fingerprint VARCHAR(512) NOT NULL,
    device_serial VARCHAR(255) NULL,
    customer_name VARCHAR(255) NULL,
    expiry_time BIGINT NULL,
    modules_json VARCHAR(512) NULL,
    created_at BIGINT NOT NULL,
    KEY idx_agent (agent_id),
    KEY idx_created (created_at)
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4;

CREATE TABLE IF NOT EXISTS assign_records (
    id VARCHAR(36) PRIMARY KEY,
    device_id VARCHAR(36) NOT NULL,
    agent_id VARCHAR(36) NOT NULL,
    assigned_at BIGINT NOT NULL,
    assigned_by VARCHAR(36) NULL,
    KEY idx_device (device_id),
    KEY idx_agent (agent_id)
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4;

-- 2. 为 devices 补列（若列已存在会报错，跳过该行即可）
ALTER TABLE devices ADD COLUMN mac VARCHAR(255) NULL COMMENT '终端上报 MAC';
ALTER TABLE devices ADD COLUMN last_seen_at BIGINT NULL COMMENT '最后上报时间(unix ts)';
ALTER TABLE devices ADD COLUMN license_start BIGINT NULL COMMENT '授权开始时间(unix ts)';
ALTER TABLE devices ADD COLUMN license_expiry BIGINT NULL COMMENT '授权到期时间(unix ts)';
ALTER TABLE devices ADD COLUMN status VARCHAR(32) NOT NULL DEFAULT 'active' COMMENT 'active=启用, inactive=禁用';
ALTER TABLE devices ADD COLUMN is_online TINYINT NOT NULL DEFAULT 0 COMMENT '0=离线, 1=在线';
