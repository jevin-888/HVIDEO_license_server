-- 为代理商添加月度流量配额字段
-- 执行方式：mysql -u root -p license < scripts/add_agent_quota.sql

USE license;

-- 添加月度流量配额字段（单位：字节）
ALTER TABLE users 
ADD COLUMN monthly_quota BIGINT NULL DEFAULT NULL COMMENT '月度流量配额（字节）' AFTER contact;

-- 添加已使用流量字段（单位：字节）
ALTER TABLE users 
ADD COLUMN used_quota BIGINT NULL DEFAULT 0 COMMENT '已使用流量（字节）' AFTER monthly_quota;
