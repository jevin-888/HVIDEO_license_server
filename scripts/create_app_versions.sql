-- App版本控制表
CREATE TABLE IF NOT EXISTS app_versions (
    id VARCHAR(36) PRIMARY KEY,
    version_name VARCHAR(50) NOT NULL COMMENT '版本名称，如 1.2.0',
    version_code INT NOT NULL COMMENT '版本号（整数），用于版本比较',
    hardware VARCHAR(32) NOT NULL DEFAULT 'universal' COMMENT '目标硬件签名：universal/hw81/hw82',
    signing_sha256 VARCHAR(128) COMMENT '目标APK签名证书SHA256指纹',
    target_scope VARCHAR(16) NOT NULL DEFAULT 'all' COMMENT '更新范围：all/agent/group/device',
    target_id VARCHAR(64) NULL COMMENT '更新范围目标ID，设备范围也兼容序列号',
    target_ids JSON NULL COMMENT '指定设备ID或序列号列表，兼容旧target_id',
    device_model VARCHAR(128) NULL COMMENT '设备型号过滤，空值表示全部型号',
    download_url VARCHAR(500) NOT NULL COMMENT 'APK下载地址',
    file_size BIGINT NOT NULL DEFAULT 0 COMMENT 'APK文件大小（字节）',
    md5 VARCHAR(32) NOT NULL COMMENT 'APK文件MD5校验值',
    sha256 VARCHAR(64) COMMENT 'APK文件SHA256校验值',
    release_notes TEXT COMMENT '版本更新说明',
    force_update TINYINT(1) NOT NULL DEFAULT 0 COMMENT '是否强制更新：0-否，1-是',
    min_supported_version INT COMMENT '最低支持的版本号',
    status VARCHAR(20) NOT NULL DEFAULT 'draft' COMMENT '状态：draft-草稿，published-已发布，archived-已归档',
    published_at BIGINT COMMENT '发布时间',
    created_by VARCHAR(36) COMMENT '创建者ID',
    created_at BIGINT NOT NULL,
    updated_at BIGINT NOT NULL,
    UNIQUE KEY uk_app_versions_target_version (hardware, version_code),
    INDEX idx_version_code (version_code),
    INDEX idx_app_versions_target_status (status, hardware, version_code),
    INDEX idx_app_versions_signing (status, signing_sha256, version_code),
    INDEX idx_app_versions_target (target_scope, target_id, status, version_code),
    INDEX idx_app_versions_model (device_model, status, version_code),
    INDEX idx_status (status),
    INDEX idx_created_at (created_at)
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COMMENT='App版本管理表';

-- 版本发布记录表（用于追踪版本发布历史）
CREATE TABLE IF NOT EXISTS version_publish_logs (
    id VARCHAR(36) PRIMARY KEY,
    version_id VARCHAR(36) NOT NULL COMMENT '版本ID',
    action VARCHAR(50) NOT NULL COMMENT '操作：publish-发布，archive-归档，rollback-回滚',
    operator_id VARCHAR(36) COMMENT '操作者ID',
    operator_name VARCHAR(100) COMMENT '操作者名称',
    remark VARCHAR(500) COMMENT '备注',
    created_at BIGINT NOT NULL,
    INDEX idx_version_id (version_id),
    INDEX idx_created_at (created_at)
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COMMENT='版本发布日志表';

-- 设备更新记录表（用于统计更新情况）
CREATE TABLE IF NOT EXISTS device_update_records (
    id VARCHAR(36) PRIMARY KEY,
    device_id VARCHAR(36) NOT NULL COMMENT '设备ID',
    device_fingerprint VARCHAR(100) NOT NULL COMMENT '设备指纹',
    from_version_code INT COMMENT '更新前版本号',
    to_version_code INT NOT NULL COMMENT '更新后版本号',
    update_status VARCHAR(20) NOT NULL DEFAULT 'pending' COMMENT '更新状态：pending-待更新，downloading-下载中，installing-安装中，success-成功，failed-失败',
    update_ip VARCHAR(45) COMMENT '更新时IP地址',
    error_message TEXT COMMENT '错误信息',
    started_at BIGINT COMMENT '开始更新时间',
    completed_at BIGINT COMMENT '完成更新时间',
    created_at BIGINT NOT NULL,
    INDEX idx_device_fingerprint (device_fingerprint),
    INDEX idx_to_version_code (to_version_code),
    INDEX idx_update_status (update_status),
    INDEX idx_created_at (created_at)
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COMMENT='设备更新记录表';
