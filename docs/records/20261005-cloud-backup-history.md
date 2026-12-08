# 云端数据备份记录与在线还原

项目：`D:\HVIDEO\license-server`。日期：2026-10-05。

## 原因与修改

原后台“数据备份”页仅下载即时生成的 SQL，没有保存服务器副本或记录列表，因此不能选择历史备份在线还原。

- 新增 `database_backups` InnoDB 表，保存备份内容、UUID、时间、来源、字节数及 SHA256。启动时幂等建表；沿用宿主机 MySQL 持久化，不依赖容器内临时目录。
- 新增创建云端备份、分页列表（每页 20 条）、下载记录、在线还原。原“下载备份”也会先留存副本。
- 还原前校验内容并保存当前数据副本；保存失败阻止还原。SQL 执行和上传备份留存使用事务，失败回滚业务表。成功后撤销所有登录会话。
- 备份记录自身不属于被还原表，因此在线还原后仍可找到还原前副本。成功上传还原的 SQL 也保留在列表。
- 页面加入明确覆盖确认、防重复操作、失败提示、重新登录，以及空列表说明。全部 API 仅允许有效管理员会话。

范围沿用原 SQL 导出：users、devices、remote_account_devices、assign_records、license_issue_records、token_blacklist；不包含素材文件、歌曲视频、更新包或独立服务器授权表。单份最大 10 MiB。历史上只下载到本地的文件无法凭空生成云端记录；仍可上传还原。运维 mysqldump 文件格式不属于本应用 SQL 格式，不自动接入在线还原。

## API 对照

| 方法与路径 | 页面操作 | 返回 |
| --- | --- | --- |
| GET `/api/admin/backups?page=1` | 打开备份页、刷新、翻页 | code/list/total/page/pageSize；仅元数据 |
| POST `/api/admin/backups` | 创建云端备份 | code/data（记录元数据） |
| GET `/api/admin/backups/{id}/download` | 记录的“下载” | SQL 附件，no-store |
| POST `/api/admin/backups/{id}/restore` | 记录的“在线还原” | code/message |
| GET `/api/admin/backup` | 备份并下载 SQL（兼容原接口） | 保存后返回 SQL 附件 |
| POST `/api/admin/restore` | 上传并还原（兼容原接口） | 原始 UTF-8 SQL 请求体，code/message |

无登录返回 401、非管理员返回 403。记录不存在返回 404、无效编号返回 400、记录完整性损坏返回 409、列表查询异常返回 500，不将错误伪装成空列表。迁移失败时服务启动失败，不静默忽略。

## 验证与产物

- `cargo test --quiet`：18 通过，3 项依赖外部环境的测试默认忽略。
- 本次新增 `backup_mysql_http_lifecycle --ignored --nocapture` 已在本机独立 MariaDB `127.0.0.1:13316/backup_test` 单独通过：真实管理会话、创建/下载、重新建立服务后查到记录、设备数据恢复、还原前副本、会话撤销、上传文件留存、损坏记录拒绝、SQL 执行失败回滚、备份保存失败禁止还原、分页、401/403/404/500。
- `node scripts/admin-backups.test.mjs`：通过，覆盖空列表、创建/刷新、下载、确认取消、还原失败、查询失败显示、还原成功清除令牌并跳转登录。
- `node scripts/admin-server-tabs.test.mjs`：通过，原管理页导航、角色隔离和后台轮询未受影响。
- 临时 MariaDB 进程、数据目录 `/home/jevin/.cache/license-backup-regression-20261005` 与临时启动脚本已清理。

`cargo build --release` 成功。Linux 产物：`D:\HVIDEO\license-server\target\release\license-server`，18,302,784 字节，2026-10-05 18:27:06（本机时间）。SHA256：`613086d015c0b991598a2b220bff695139bdaee446ea2460668481a6094567ff`。

当前未修改云端运行服务和客户设备。该版本包含上一任务已完成的歌曲下架功能；上线时需要一起核对，不能用旧防重复修复镜像替代此版本。
