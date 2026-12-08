# scripts 目录说明

**只有一个库 `license`**，脚本只做这几件事：

| 文件 | 用途 |
|------|------|
| **init-db.sql** | 建库 + 建表（新部署或迁库到宿主机时执行一次） |
| **seed-admin-now.sql** | 创建默认管理员 admin / 123456 |
| **grant-license-app.sql** | 宿主机 MySQL 授权：创建用户 license_app 供容器连接（迁库时执行一次） |
| **migrate.sql** | 旧库升级：缺表或缺列时执行，补齐即可（新部署用 init-db 即可，无需本文件） |
| **backup-license-db.sh** | 手动备份 license 库 |
| **cron-backup-license-db.sh** | 定时备份入口（crontab 调用 backup-license-db.sh） |
| **init_material_system.sql** | 素材、播放列表和流量管理表；首次部署时初始化 |
| **regression-test.py** | 隔离的 HTTP/MySQL 回归验证，独立测试数据库和 18080 端口，禁止用于生产数据库 |

重置 admin 密码、修正管理员名称等，直接在 MySQL 里执行一条 UPDATE 即可，见项目根目录 `docs/授权服务器排查清单.md`。
