-- ==========================================
-- 迁移：添加素材分类表 + materials 表加 category_id
-- ==========================================

-- 1. 创建素材分类字典表
CREATE TABLE IF NOT EXISTS `material_categories` (
  `id` VARCHAR(36) NOT NULL COMMENT '主键',
  `category_code` VARCHAR(50) NOT NULL COMMENT '分类代码，如 ktv_bg',
  `category_name` VARCHAR(100) NOT NULL COMMENT '分类名称，如 KTV背景',
  `description` VARCHAR(500) DEFAULT NULL COMMENT '描述',
  `sort_order` INT NOT NULL DEFAULT 0 COMMENT '排序',
  `is_active` TINYINT NOT NULL DEFAULT 1 COMMENT '1=启用 0=禁用',
  `created_at` BIGINT NOT NULL,
  `updated_at` BIGINT NOT NULL,
  PRIMARY KEY (`id`),
  UNIQUE KEY `uk_category_code` (`category_code`)
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_unicode_ci COMMENT='素材分类字典表';

-- 2. materials 表加 category_id 列（可空，兼容历史数据）
ALTER TABLE `materials`
  ADD COLUMN IF NOT EXISTS `category_id` VARCHAR(36) DEFAULT NULL COMMENT '素材分类ID' AFTER `md5`;

-- 3. 初始数据
INSERT IGNORE INTO `material_categories` (`id`, `category_code`, `category_name`, `description`, `sort_order`, `is_active`, `created_at`, `updated_at`) VALUES
  (REPLACE(UUID(),'-',''), 'ktv_bg',      'KTV背景',    'KTV场景背景素材',    1, 1, UNIX_TIMESTAMP(), UNIX_TIMESTAMP()),
  (REPLACE(UUID(),'-',''), 'bar_effect',  '酒吧特效',   '酒吧场景特效素材',   2, 1, UNIX_TIMESTAMP(), UNIX_TIMESTAMP()),
  (REPLACE(UUID(),'-',''), 'restaurant',  '餐厅氛围',   '餐厅场景氛围素材',   3, 1, UNIX_TIMESTAMP(), UNIX_TIMESTAMP()),
  (REPLACE(UUID(),'-',''), 'retail_ad',   '零售广告',   '零售门店广告素材',   4, 1, UNIX_TIMESTAMP(), UNIX_TIMESTAMP()),
  (REPLACE(UUID(),'-',''), 'hotel_lobby', '酒店大堂',   '酒店大堂展示素材',   5, 1, UNIX_TIMESTAMP(), UNIX_TIMESTAMP()),
  (REPLACE(UUID(),'-',''), 'common',      '通用素材',   '通用场景素材',       6, 1, UNIX_TIMESTAMP(), UNIX_TIMESTAMP());
