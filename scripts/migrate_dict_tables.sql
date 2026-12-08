-- ==========================================
-- 字典表全量迁移（幂等，可重复执行）
-- 包含：device_models / industry_categories / layer_type_configs / material_categories
-- materials 表补 category_id 列
-- ==========================================

-- 1. 设备型号字典表
CREATE TABLE IF NOT EXISTS `device_models` (
  `id` VARCHAR(36) NOT NULL PRIMARY KEY,
  `model_code` VARCHAR(50) NOT NULL UNIQUE,
  `model_name` VARCHAR(100) NOT NULL,
  `description` VARCHAR(500) DEFAULT NULL,
  `sort_order` INT NOT NULL DEFAULT 0,
  `is_active` TINYINT NOT NULL DEFAULT 1,
  `created_at` BIGINT NOT NULL,
  `updated_at` BIGINT NOT NULL
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_unicode_ci;

-- 2. 行业分类字典表
CREATE TABLE IF NOT EXISTS `industry_categories` (
  `id` VARCHAR(36) NOT NULL PRIMARY KEY,
  `category_code` VARCHAR(50) NOT NULL UNIQUE,
  `category_name` VARCHAR(100) NOT NULL,
  `parent_code` VARCHAR(50) DEFAULT NULL,
  `description` VARCHAR(500) DEFAULT NULL,
  `sort_order` INT NOT NULL DEFAULT 0,
  `is_active` TINYINT NOT NULL DEFAULT 1,
  `created_at` BIGINT NOT NULL,
  `updated_at` BIGINT NOT NULL
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_unicode_ci;

-- 3. 图层类型字典表
CREATE TABLE IF NOT EXISTS `layer_type_configs` (
  `id` VARCHAR(36) NOT NULL PRIMARY KEY,
  `layer_code` VARCHAR(50) NOT NULL UNIQUE,
  `layer_name` VARCHAR(100) NOT NULL,
  `description` VARCHAR(500) DEFAULT NULL,
  `sort_order` INT NOT NULL DEFAULT 0,
  `is_active` TINYINT NOT NULL DEFAULT 1,
  `created_at` BIGINT NOT NULL,
  `updated_at` BIGINT NOT NULL
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_unicode_ci;

-- 4. 素材分类字典表
CREATE TABLE IF NOT EXISTS `material_categories` (
  `id` VARCHAR(36) NOT NULL PRIMARY KEY,
  `category_code` VARCHAR(50) NOT NULL UNIQUE,
  `category_name` VARCHAR(100) NOT NULL,
  `description` VARCHAR(500) DEFAULT NULL,
  `sort_order` INT NOT NULL DEFAULT 0,
  `is_active` TINYINT NOT NULL DEFAULT 1,
  `created_at` BIGINT NOT NULL,
  `updated_at` BIGINT NOT NULL
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_unicode_ci;

-- 5. materials 表补 category_id（已有则跳过）
ALTER TABLE `materials`
  ADD COLUMN IF NOT EXISTS `category_id` VARCHAR(36) DEFAULT NULL COMMENT '素材分类ID' AFTER `md5`;

-- 6. 初始数据（INSERT IGNORE 幂等）
INSERT INTO `device_models` (`id`,`model_code`,`model_name`,`description`,`sort_order`,`is_active`,`created_at`,`updated_at`) VALUES
  (REPLACE(UUID(),'-',''),'RK3568','Rockchip RK3568','中高端AIoT芯片，支持4K解码',1,1,UNIX_TIMESTAMP(),UNIX_TIMESTAMP()),
  (REPLACE(UUID(),'-',''),'RK3588','Rockchip RK3588','旗舰级AIoT芯片，支持8K解码',2,1,UNIX_TIMESTAMP(),UNIX_TIMESTAMP()),
  (REPLACE(UUID(),'-',''),'RK3328','Rockchip RK3328','入门级芯片，支持4K解码',3,1,UNIX_TIMESTAMP(),UNIX_TIMESTAMP()),
  (REPLACE(UUID(),'-',''),'RK3399','Rockchip RK3399','中高端芯片，支持4K解码',4,1,UNIX_TIMESTAMP(),UNIX_TIMESTAMP()),
  (REPLACE(UUID(),'-',''),'v04X','v04X','授权工具设备型号 v04X',5,1,UNIX_TIMESTAMP(),UNIX_TIMESTAMP()),
  (REPLACE(UUID(),'-',''),'v03x','v03x','授权工具设备型号 v03x',6,1,UNIX_TIMESTAMP(),UNIX_TIMESTAMP()),
  (REPLACE(UUID(),'-',''),'s66x','s66x','授权工具设备型号 s66x',7,1,UNIX_TIMESTAMP(),UNIX_TIMESTAMP()),
  (REPLACE(UUID(),'-',''),'rk3566_r','rk3566_r','授权工具设备型号 rk3566_r',8,1,UNIX_TIMESTAMP(),UNIX_TIMESTAMP())
ON DUPLICATE KEY UPDATE
  `model_name` = VALUES(`model_name`),
  `description` = VALUES(`description`),
  `sort_order` = VALUES(`sort_order`),
  `is_active` = VALUES(`is_active`),
  `updated_at` = VALUES(`updated_at`);

INSERT IGNORE INTO `industry_categories` (`id`,`category_code`,`category_name`,`parent_code`,`description`,`sort_order`,`is_active`,`created_at`,`updated_at`) VALUES
  (REPLACE(UUID(),'-',''),'catering','餐饮',NULL,'餐饮行业',1,1,UNIX_TIMESTAMP(),UNIX_TIMESTAMP()),
  (REPLACE(UUID(),'-',''),'retail','零售',NULL,'零售行业',2,1,UNIX_TIMESTAMP(),UNIX_TIMESTAMP()),
  (REPLACE(UUID(),'-',''),'hotel','酒店',NULL,'酒店行业',3,1,UNIX_TIMESTAMP(),UNIX_TIMESTAMP()),
  (REPLACE(UUID(),'-',''),'entertainment','娱乐',NULL,'娱乐行业（KTV、影院等）',4,1,UNIX_TIMESTAMP(),UNIX_TIMESTAMP()),
  (REPLACE(UUID(),'-',''),'education','教育',NULL,'教育培训行业',5,1,UNIX_TIMESTAMP(),UNIX_TIMESTAMP()),
  (REPLACE(UUID(),'-',''),'healthcare','医疗',NULL,'医疗健康行业',6,1,UNIX_TIMESTAMP(),UNIX_TIMESTAMP());

INSERT IGNORE INTO `layer_type_configs` (`id`,`layer_code`,`layer_name`,`description`,`sort_order`,`is_active`,`created_at`,`updated_at`) VALUES
  (REPLACE(UUID(),'-',''),'background','背景层','主背景图层，通常全屏显示',1,1,UNIX_TIMESTAMP(),UNIX_TIMESTAMP()),
  (REPLACE(UUID(),'-',''),'foreground','前景层','前景内容图层，如文字、图片',2,1,UNIX_TIMESTAMP(),UNIX_TIMESTAMP()),
  (REPLACE(UUID(),'-',''),'overlay','覆盖层','覆盖在其他图层之上的元素',3,1,UNIX_TIMESTAMP(),UNIX_TIMESTAMP()),
  (REPLACE(UUID(),'-',''),'logo','Logo层','品牌Logo或水印',4,1,UNIX_TIMESTAMP(),UNIX_TIMESTAMP()),
  (REPLACE(UUID(),'-',''),'subtitle','字幕层','字幕或文字说明',5,1,UNIX_TIMESTAMP(),UNIX_TIMESTAMP()),
  (REPLACE(UUID(),'-',''),'effect','特效层','动画特效或转场效果',6,1,UNIX_TIMESTAMP(),UNIX_TIMESTAMP());

INSERT IGNORE INTO `material_categories` (`id`,`category_code`,`category_name`,`description`,`sort_order`,`is_active`,`created_at`,`updated_at`) VALUES
  (REPLACE(UUID(),'-',''),'ktv_bg','KTV背景','KTV场景背景素材',1,1,UNIX_TIMESTAMP(),UNIX_TIMESTAMP()),
  (REPLACE(UUID(),'-',''),'bar_effect','酒吧特效','酒吧场景特效素材',2,1,UNIX_TIMESTAMP(),UNIX_TIMESTAMP()),
  (REPLACE(UUID(),'-',''),'restaurant','餐厅氛围','餐厅场景氛围素材',3,1,UNIX_TIMESTAMP(),UNIX_TIMESTAMP()),
  (REPLACE(UUID(),'-',''),'retail_ad','零售广告','零售门店广告素材',4,1,UNIX_TIMESTAMP(),UNIX_TIMESTAMP()),
  (REPLACE(UUID(),'-',''),'hotel_lobby','酒店大堂','酒店大堂展示素材',5,1,UNIX_TIMESTAMP(),UNIX_TIMESTAMP()),
  (REPLACE(UUID(),'-',''),'common','通用素材','通用场景素材',6,1,UNIX_TIMESTAMP(),UNIX_TIMESTAMP());

SELECT 'migration done' AS status;
