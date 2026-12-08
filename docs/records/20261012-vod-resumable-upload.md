# VOD 上传失败重试、跳过已完成文件及分块续传

项目：`D:\HVIDEO\license-server`。日期：2026-10-12。

## 问题

旧页面先整文件 multipart 上传，再登记。服务传完整个文件后才检查包内重名；重复选择整批文件会卡在第一个已登记文件；一个错误停止整批；未完成 multipart 临时文件不会留存断点。

## 修复

- 上传前浏览器分段读取文件计算完整 SHA256，支持当前普通 HTTP 页面，不依赖仅 HTTPS 可用的 crypto.subtle。固定本地依赖 js-sha256 0.11.1（MIT），npm 分发包 SHA512 已核对；无运行时 CDN。
- 相同包内按文件名（空格规范化、大小写不敏感）、大小、完整摘要核对，相同文件且服务器文件存在则跳过。老记录缺 SHA256 时从磁盘计算。不同内容、文件缺失、大小不符明确提示，不覆盖旧文件。
- 新增持久化 `vod_upload_sessions` 表，4 MiB 分块、4 GiB 单文件上限。分块先 fsync，再更新数据库偏移；失败/进程中断后从确认的偏移继续，未确认尾部截断重写。重复块必须与已保存字节相同。
- 临时块在 `/var/www/vod-updates/.incomplete/<UUID>.part`，原 Compose 已挂载父目录。不可经静态服务的默认隐藏目录访问。文件完整校验后移动至 UUID 目录，在同一数据库事务中登记及更新包统计。重试返回已有记录，不重复登记。
- 会话绑定管理员账号、更新包、文件名、大小、SHA256；所有入口要求有效管理员会话。存储写入/整文件摘要在 Actix blocking worker 执行。
- 并发完成登记使用包锁、会话锁和当前读，返回同一个已登记文件 ID；在事务外查询不可变的包 ID，保证事务内先取得包锁再建立读取快照，防止两个不同文件同时完成时统计漏计。隔离回归已复现旧读序的统计失败，用于验证修复。
- 浏览器网络错误最多自动重试两次，每次重新查询服务器断点；最终失败保留文件选择并继续其他文件。分别报告新登记、已存在跳过、失败。整批重试不要求手动排除已完成文件。
- 旧 multipart/登记 API 保留兼容旧页面；新页面只使用下面三个新 API，不再两阶段登记。

## API 一对一

| 方法和路径 | 输入 | 操作 |
| --- | --- | --- |
| POST `/api/admin/vod-upload-sessions` | JSON packageId/fileName/fileSize/sha256 | 校验已有文件或创建/查询会话；返回 skipped 或 uploadId/offset/chunkSize |
| PUT `/api/admin/vod-upload-sessions/{id}/chunk?offset=N` | 原始二进制，1–4194304 字节 | 保存块，返回已确认 offset |
| POST `/api/admin/vod-upload-sessions/{id}/complete` | 无请求体 | 校验摘要、登记、统计；返回 fileId/skipped |

成功为 code=0/data；无登录401，非管理员或其他账号会话403，输入无效400，冲突409。临时文件和会话保留供续传，本次不做自动过期清理，管理员应关注磁盘空间。数据库备份/运维应包含新表；未完成字节不计入包大小。

## 验证

- 浏览器 `node scripts/vod-upload-progress-ui.test.mjs`：HTTP 环境完整摘要与 Node 对照；已完成跳过；同名冲突后继续；从4MiB续传10MiB；模拟块响应丢失、登记响应丢失；页面重载后重选；重试上限及失败选择保留。
- `node scripts/vod-folder-upload-ui.test.mjs`：目录子文件、筛选、同批重名预检、选择器切换通过。
- `node scripts/admin-server-tabs.test.mjs`：管理后台导航回归通过。
- 隔离 MariaDB `127.0.0.1:13316/vod_resume_test`，`cargo test mysql_http_resume_lifecycle -- --ignored --nocapture` 通过：真实鉴权、路径/大小/摘要校验、跨账号拒绝、重复块、错位块、重启会话恢复、未确认尾部截断、完成重试、真实文件摘要、统计不重复、大小写同名、老记录缺摘要、损坏文件重置、磁盘缺失拒绝。
- 本机隔离数据库、进程与测试缓存目录已清理。最终 WSL `cargo test --quiet`：18 项通过、4 项需隔离环境的测试忽略；三组浏览器测试再次全部通过。
- 云端候选 `license-server:vod-resume-20261012` 已以并发修复源码重建；镜像 ID：`sha256:3694988da3ff718c9307dd388c955ccb0bfbfb8c2560ad4b2370daf569e2dffd`。隔离候选回归通过：上传专项全部通过，后台综合回归 10 组全部通过。生产容器仍是原镜像 `sha256:36758cc18d6c53c3dad7e9d1281cca14a3b4374303b828472bd1967630d644bf`。
- WSL Release 构建成功：`target/release/license-server`，大小 18,601,416 bytes，SHA256 `14C4D730544AD452958EDDB7D3075F1EC6C1601C545CBE79D999F02ACA043CDB`（构建产物未部署）。
- Windows 原生 Cargo 缺少 libmysqlclient，改用已配置的本机 WSL/Linux 工具链构建服务器。Windows 失败构建留下的 mysqlclient-sys 缓存删除被自动审批拒绝，未绕过；手动清理目录见本记录末尾。

## 线上状态与限制

部署前只读查询生产：原镜像为 `license-server:vod-duplicate-guard-20261003`；20261011 包为草稿，有6个视频，总1951691608字节。server_update_records 共13条均status=2。候选源码和镜像在云端 backups/vod-resume-20261012 目录构建并使用独立数据库、端口、容器测试；每次回归均清理隔离资源。

## 生产部署完成

用户明确批准“现在部署，空闲后切换”。2026-10-12 08:54:18（北京时间）部署完成，使用已测试的固定镜像 `license-server:vod-resume-20261012`，摘要 `sha256:3694988da3ff718c9307dd388c955ccb0bfbfb8c2560ad4b2370daf569e2dffd`，未重新构建或使用 latest。

- 切换前、数据库备份后分别确认空闲：13 条歌曲更新记录均完成；无打开的媒体文件、近期上传临时文件或 HTTP 传输连接；文件统计和最新上报时间两次一致。Compose 环境参数、挂载、端口、重启策略与原容器一致。
- 原源码与构建基线逐文件比较一致，候选源码摘要校验通过。采用只覆盖 image 的临时 Compose 文件重建服务，临时文件已删除。
- 备份目录 `/opt/license-server/backups/vod-resume-20261012/`：`database-before.sql`（410613 bytes）、`source-before.tgz`（210946 bytes）、`image-before.txt`、`deployment.json`、`verified-source.sha256`；数据库/源码备份权限均为 0600。首次部署前检查发现备份尚在临时目录，校验其 SHA256 与本地备份一致后归档，期间未切换服务。
- 线上容器摘要正确、运行中、重启计数 0；内网及公网 `/health` HTTP 200；公网 `/admin` HTTP 200，新分块 API 和 SHA256 脚本已嵌入；三个上传 API 未登录均返回 401；`vod_upload_sessions` 表自动迁移成功。完整上传行为已在该镜像的隔离环境验证。
- 原有上传记录共 12 条，总大小 3245371995 bytes，部署前后不变；本轮未改动客户设备。生产源码已同步为候选源码并通过摘要复核。
- 回滚镜像保留：`sha256:36758cc18d6c53c3dad7e9d1281cca14a3b4374303b828472bd1967630d644bf`。后续 Compose 发布应显式固定本次镜像；原 Compose 中的通用 image 字段未改动。

浏览器刷新后台后可重选整批：相同已登记文件自动跳过；新版上传保存的分块可续传。旧版未保存的半截文件无法恢复历史断点。本机工作区和 WSL 二进制包含此前歌曲下架、云端备份等既有改动；本次生产镜像基于原生产源码构建，仅包含上传修复。

## 清理提示

Windows 原生 Cargo 因缺少 libmysqlclient 构建失败后，自动清理被策略拒绝。确认不再需要 Windows 失败构建缓存后可手动删除：

`D:\HVIDEO\license-server\target\debug\build\mysqlclient-sys-538b45640b74d2b1`

`D:\HVIDEO\license-server\target\debug\build\mysqlclient-sys-723df1dd1c39e2d8`

`D:\HVIDEO\license-server\target\debug\build\mysqlclient-sys-e09122cef8a6d645`

`D:\HVIDEO\license-server\target\debug\build\mysqlclient-sys-edfac081baa8b257`

