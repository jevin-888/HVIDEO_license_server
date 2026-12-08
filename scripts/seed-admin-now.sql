-- 创建首个管理员（可直接执行）
-- 登录账号：admin
-- 登录密码：123456（登录后建议在管理后台或 MySQL 中修改）

INSERT INTO users (id, username, password_hash, name, contact, role, status, created_at, updated_at)
VALUES (
    REPLACE(UUID(), '-', ''),
    'admin',
    '$2b$12$.8TwDIXIiJ8Tn0E98rOIDu30QZ59iCiFZ.xURZMPsyekn84Qu7Z7e',
    '系统管理员',
    NULL,
    'admin',
    'active',
    UNIX_TIMESTAMP(),
    UNIX_TIMESTAMP()
);
