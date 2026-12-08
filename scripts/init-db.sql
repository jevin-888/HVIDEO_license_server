-- 云端用户与设备管理：建表脚本（与 db/schema 一致）
-- 仅在 MySQL 数据目录首次初始化时执行（docker-entrypoint-initdb.d）
-- 显式创建库并 USE，避免因 MYSQL_DATABASE 未传入或卷被重建导致缺少 license 库

CREATE DATABASE IF NOT EXISTS license CHARACTER SET utf8mb4 COLLATE utf8mb4_unicode_ci;
USE license;

CREATE TABLE IF NOT EXISTS users (
    id VARCHAR(36) PRIMARY KEY,
    username VARCHAR(255) NOT NULL,
    password_hash VARCHAR(255) NOT NULL,
    name VARCHAR(255) NULL,
    contact VARCHAR(255) NULL,
    role VARCHAR(32) NOT NULL,
    status VARCHAR(32) NOT NULL,
    created_at BIGINT NOT NULL,
    updated_at BIGINT NOT NULL,
    UNIQUE KEY uk_username (username)
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4;

CREATE TABLE IF NOT EXISTS devices (
    id VARCHAR(36) PRIMARY KEY,
    serial VARCHAR(255) NOT NULL,
    fingerprint VARCHAR(512) NOT NULL,
    model VARCHAR(255) NULL,
    source VARCHAR(32) NOT NULL,
    agent_id VARCHAR(36) NULL,
    bound_at BIGINT NULL,
    remark VARCHAR(512) NULL,
    created_at BIGINT NOT NULL,
    updated_at BIGINT NOT NULL,
    mac VARCHAR(255) NULL COMMENT '终端上报 MAC',
    last_seen_at BIGINT NULL COMMENT '最后上报时间(unix ts)',
    license_start BIGINT NULL COMMENT '授权开始时间(unix ts)',
    license_expiry BIGINT NULL COMMENT '授权到期时间(unix ts)',
    status VARCHAR(32) NOT NULL DEFAULT 'active' COMMENT 'active=启用, inactive=禁用',
    is_online TINYINT NOT NULL DEFAULT 0 COMMENT '0=离线, 1=在线',
    lan_ip VARCHAR(64) NULL COMMENT '终端上报局域网IP',
    web_port INT NULL COMMENT '终端上报Web端口',
    device_name VARCHAR(255) NULL COMMENT '终端上报设备名称',
    UNIQUE KEY uk_fingerprint (fingerprint(255)),
    KEY idx_agent_id (agent_id),
    KEY idx_serial (serial(64))
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4;

-- 可选：插入默认管理员（密码为 admin123，请首次登录后修改）
-- INSERT INTO users (id, username, password_hash, name, contact, role, status, created_at, updated_at)
-- VALUES (
--     'admin-default-id',
--     'admin',
--     '$2b$12$LQv3c1yqBWVHxkd0LHAkCOYz6TtxMQJqhN8/X4.G2n7gKqKqKqKqK',
--     '系统管理员',
--     NULL,
--     'admin',
--     'active',
--     UNIX_TIMESTAMP(),
--     UNIX_TIMESTAMP()
-- );
-- 说明：上面哈希为占位，需用 bcrypt 生成 admin123 后替换，或通过首台机器本地创建管理员后禁用此条。

-- Token 黑名单（登出后使 Token 失效）
CREATE TABLE IF NOT EXISTS token_blacklist (
    jti VARCHAR(64) PRIMARY KEY,
    expires_at BIGINT NOT NULL,
    KEY idx_expires (expires_at)
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4;

-- 签发记录（审计）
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

-- 下发记录（历史）
CREATE TABLE IF NOT EXISTS assign_records (
    id VARCHAR(36) PRIMARY KEY,
    device_id VARCHAR(36) NOT NULL,
    agent_id VARCHAR(36) NOT NULL,
    assigned_at BIGINT NOT NULL,
    assigned_by VARCHAR(36) NULL,
    KEY idx_device (device_id),
    KEY idx_agent (agent_id)
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4;
