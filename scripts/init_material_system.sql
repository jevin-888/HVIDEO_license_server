-- 云端素材管理系统数据库初始化脚本
-- 数据库: license_system
-- 执行前请确认已连接到正确的数据库

USE license_system;

-- ==========================================
-- 1. 素材总库表 materials
-- ==========================================
CREATE TABLE IF NOT EXISTS `materials` (
  `id` VARCHAR(64) NOT NULL PRIMARY KEY,
  `material_code` VARCHAR(32) NOT NULL UNIQUE COMMENT '素材编号,如MAT-20260420-001',
  `name` VARCHAR(255) NOT NULL COMMENT '素材名称',
  `description` TEXT COMMENT '素材描述',
  `file_type` VARCHAR(32) NOT NULL COMMENT '文件类型:video/image/audio',
  `file_size` BIGINT NOT NULL COMMENT '文件大小(字节)',
  `duration` INT DEFAULT 0 COMMENT '时长(秒),视频/音频使用',
  `resolution` VARCHAR(32) COMMENT '分辨率,如1920x1080',
  
  -- 保留历史列名兼容现有数据库；当前存储在部署服务器
  `qiniu_key` VARCHAR(512) NOT NULL COMMENT '本地素材相对路径',
  `qiniu_hash` VARCHAR(128) COMMENT '文件 SHA256',
  `qiniu_bucket` VARCHAR(128) NOT NULL DEFAULT 'local',
  `cdn_url` VARCHAR(512) NOT NULL COMMENT 'CDN访问地址',
  `md5` VARCHAR(64) NOT NULL COMMENT '文件MD5校验值',
  
  -- 分类与属性
  `industry_tags` JSON COMMENT '行业属性标签,如["KTV","酒吧","餐厅"]',
  `device_models` JSON COMMENT '适用设备型号,如["RK3568","RK3588"]',
  `layer_types` JSON COMMENT '适用图层类型,如["background","effect","lyric"]',
  
  -- 统计信息
  `download_count` INT NOT NULL DEFAULT 0 COMMENT '下载次数',
  `total_traffic` BIGINT NOT NULL DEFAULT 0 COMMENT '总下载流量(字节)',
  
  -- 审核状态
  `status` VARCHAR(32) NOT NULL DEFAULT 'pending' COMMENT 'pending/approved/rejected',
  `reviewed_by` VARCHAR(64) COMMENT '审核人ID',
  `reviewed_at` BIGINT COMMENT '审核时间',
  `review_comment` VARCHAR(512) COMMENT '审核备注',
  
  `created_by` VARCHAR(64) NOT NULL COMMENT '创建人(代理商ID或admin)',
  `created_at` BIGINT NOT NULL,
  `updated_at` BIGINT NOT NULL,
  
  INDEX `idx_material_code` (`material_code`),
  INDEX `idx_file_type` (`file_type`),
  INDEX `idx_status` (`status`),
  INDEX `idx_created_by` (`created_by`)
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_unicode_ci;

-- ==========================================
-- 2. 商家组表 merchant_groups
-- ==========================================
CREATE TABLE IF NOT EXISTS `merchant_groups` (
  `id` VARCHAR(64) NOT NULL PRIMARY KEY,
  `agent_id` VARCHAR(64) NOT NULL COMMENT '所属代理商ID',
  `group_name` VARCHAR(128) NOT NULL COMMENT '商家组名称',
  `description` VARCHAR(512) COMMENT '组描述',
  `device_models` JSON COMMENT '该组支持的设备型号',
  
  -- 下载控制
  `download_enabled` TINYINT NOT NULL DEFAULT 1 COMMENT '组级下载开关:0关闭/1开启',
  `traffic_quota` BIGINT COMMENT '流量配额(字节),NULL表示不限',
  `traffic_used` BIGINT NOT NULL DEFAULT 0 COMMENT '已使用流量',
  
  `status` VARCHAR(32) NOT NULL DEFAULT 'active',
  `created_at` BIGINT NOT NULL,
  `updated_at` BIGINT NOT NULL,
  
  INDEX `idx_agent_id` (`agent_id`),
  UNIQUE KEY `uk_agent_group` (`agent_id`, `group_name`)
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_unicode_ci;

-- ==========================================
-- 3. 设备-商家组关联表 device_group_relations
-- ==========================================
CREATE TABLE IF NOT EXISTS `device_group_relations` (
  `id` VARCHAR(64) NOT NULL PRIMARY KEY,
  `device_id` VARCHAR(64) NOT NULL COMMENT '设备ID(关联devices表)',
  `group_id` VARCHAR(64) NOT NULL COMMENT '商家组ID',
  
  -- 设备级下载控制
  `download_enabled` TINYINT NOT NULL DEFAULT 1 COMMENT '设备级下载开关',
  `traffic_quota` BIGINT COMMENT '设备流量配额(字节)',
  `traffic_used` BIGINT NOT NULL DEFAULT 0 COMMENT '设备已使用流量',
  
  `bound_at` BIGINT NOT NULL,
  `bound_by` VARCHAR(64) COMMENT '操作人',
  
  UNIQUE KEY `uk_device_group` (`device_id`, `group_id`),
  INDEX `idx_group_id` (`group_id`)
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_unicode_ci;

-- ==========================================
-- 4. 播放列表表 playlists
-- ==========================================
CREATE TABLE IF NOT EXISTS `playlists` (
  `id` VARCHAR(64) NOT NULL PRIMARY KEY,
  `group_id` VARCHAR(64) NOT NULL COMMENT '所属商家组ID',
  `playlist_name` VARCHAR(128) NOT NULL COMMENT '播放列表名称',
  `layer_type` VARCHAR(32) NOT NULL COMMENT '图层类型:background/effect/lyric/overlay',
  `description` VARCHAR(512) COMMENT '列表描述',
  
  `sort_order` INT NOT NULL DEFAULT 0 COMMENT '排序权重',
  `status` VARCHAR(32) NOT NULL DEFAULT 'active',
  
  `created_at` BIGINT NOT NULL,
  `updated_at` BIGINT NOT NULL,
  
  INDEX `idx_group_id` (`group_id`),
  INDEX `idx_layer_type` (`layer_type`),
  UNIQUE KEY `uk_group_playlist` (`group_id`, `playlist_name`, `layer_type`)
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_unicode_ci;

-- ==========================================
-- 5. 播放列表-素材关联表 playlist_materials
-- ==========================================
CREATE TABLE IF NOT EXISTS `playlist_materials` (
  `id` VARCHAR(64) NOT NULL PRIMARY KEY,
  `playlist_id` VARCHAR(64) NOT NULL,
  `material_id` VARCHAR(64) NOT NULL,
  `sort_index` INT NOT NULL COMMENT '播放顺序',
  `play_mode` VARCHAR(32) DEFAULT 'sequential' COMMENT '播放模式:sequential/random/loop',
  `start_time` TIME COMMENT '素材内起始时间(可选)',
  `end_time` TIME COMMENT '素材内结束时间(可选)',
  `created_at` BIGINT NOT NULL,
  
  UNIQUE KEY `uk_playlist_material` (`playlist_id`, `material_id`),
  INDEX `idx_playlist_sort` (`playlist_id`, `sort_index`),
  INDEX `idx_material_id` (`material_id`)
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_unicode_ci;

-- ==========================================
-- 6. 设备-播放列表绑定表 device_playlist_bindings
-- ==========================================
CREATE TABLE IF NOT EXISTS `device_playlist_bindings` (
  `id` VARCHAR(64) NOT NULL PRIMARY KEY,
  `device_id` VARCHAR(64) NOT NULL,
  `playlist_id` VARCHAR(64) NOT NULL,
  `layer_type` VARCHAR(32) NOT NULL COMMENT '对应的图层类型',
  `bound_at` BIGINT NOT NULL,
  `bound_by` VARCHAR(64),
  
  UNIQUE KEY `uk_device_layer` (`device_id`, `layer_type`),
  INDEX `idx_device_id` (`device_id`),
  INDEX `idx_playlist_id` (`playlist_id`)
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_unicode_ci;

-- ==========================================
-- 7. 下载记录表 download_records
-- ==========================================
CREATE TABLE IF NOT EXISTS `download_records` (
  `id` VARCHAR(64) NOT NULL PRIMARY KEY,
  `device_id` VARCHAR(64) NOT NULL,
  `material_id` VARCHAR(64) NOT NULL,
  `file_size` BIGINT NOT NULL COMMENT '文件大小(字节)',
  `download_status` VARCHAR(32) NOT NULL DEFAULT 'success' COMMENT 'success/failed',
  `download_ip` VARCHAR(64) COMMENT '下载IP',
  `completed_at` BIGINT NOT NULL COMMENT '下载完成时间',
  `created_at` BIGINT NOT NULL,
  
  INDEX `idx_device_id` (`device_id`),
  INDEX `idx_material_id` (`material_id`),
  INDEX `idx_completed_at` (`completed_at`)
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_unicode_ci;

-- ==========================================
-- 8. 代理商流量配额表 agent_traffic_quotas
-- ==========================================
CREATE TABLE IF NOT EXISTS `agent_traffic_quotas` (
  `id` VARCHAR(64) NOT NULL PRIMARY KEY,
  `agent_id` VARCHAR(64) NOT NULL UNIQUE,
  `total_quota` BIGINT NOT NULL COMMENT '总流量配额(字节)',
  `used_quota` BIGINT NOT NULL DEFAULT 0 COMMENT '已使用流量',
  `quota_period` VARCHAR(32) DEFAULT 'permanent' COMMENT '配额周期:permanent/monthly/yearly',
  `period_start` BIGINT COMMENT '周期开始时间',
  `period_end` BIGINT COMMENT '周期结束时间',
  `download_enabled` TINYINT NOT NULL DEFAULT 1 COMMENT '下载总开关',
  `created_at` BIGINT NOT NULL,
  `updated_at` BIGINT NOT NULL,
  
  INDEX `idx_agent_id` (`agent_id`)
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_unicode_ci;

-- ==========================================
-- 初始化完成提示
-- ==========================================
SELECT '素材管理系统数据库表创建完成!' AS message;
