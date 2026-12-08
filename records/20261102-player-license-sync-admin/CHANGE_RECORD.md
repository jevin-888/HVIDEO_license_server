# 2026-11-02 设备导入授权在云端后台显示

- 实际工程：`D:\HVIDEO\license-server`。线上工程：`root@60.205.127.117:/opt/license-server`。
- 问题：播放器已成功上报并写入 `player_license_sync_records`，resolve 已返回新授权，但后台列表只读 `player_license_records`，因此仍显示旧云端签发记录。
- 修改：后台列表合并设备最新导入快照和云端签发历史，标注来源及唯一当前云端授权；缺少授权内序列号时回退设备注册序列号。下载支持按原文件 SHA256 标识的同步快照，原始内容不变，旧快照被替换后返回 404。管理员和当前设备归属代理商沿用原权限校验。签发记录不因上报而修改。
- 页面：查找设备时先读取最新授权；刷新及定时加载更新未编辑的表单，保留正在编辑的续签内容；展示来源、当前标记及同步时间。
- 回归发现并修复：后台 SQL 备份/事务恢复遗漏设备授权同步表。新增导出/恢复支持，旧备份恢复设备时清理残留快照。
- 测试工具：`scripts/regression-test.py` 支持显式指定隔离测试镜像，避免更改生产默认镜像标签进行测试。
- API 契约记录：`docs/20261101-播放器本地授权同步.md`；GET 列表与下载路由保持一对一，新增列表字段 `source` 和 `isCurrent`。

## 验证

- Linux 正式镜像构建成功，`cargo test --release --locked`：25 passed、4 ignored、0 failed；忽略项为原有需专用数据库或用户数据的测试。
- 新增 `scripts/player-license-sync-admin-regression.py`：4 组通过，覆盖真实签名上报、列表/下载/resolve 一致、权限、重复上报、JSON/base64、旧快照 404、时间优先级、设备归属转移、备份恢复。使用一次性 MySQL，结束后数据库、容器、测试账号及目录均清理。
- 既有 `scripts/agent-player-permissions-regression.py`：5 组通过。
- `node --test scripts/player-license-ui.test.mjs scripts/agent-player-permissions-ui.test.mjs`：2 个脚本通过；覆盖导入来源/当前标记/表单自动更新/编辑保护/下载/权限/历史/脚本注入及布局。
- `node records/20261102-player-license-sync-admin/live-ui.mjs`：直接访问正式云端页面，2030-12-31 到期、VOD 勾选、唯一当前记录、7 条当前与历史记录、0 JavaScript 错误。截图 `cloud-authorization.png`。
- Windows 原生 `cargo check` 因缺少 libmysqlclient 无法完成，改由上述 Linux 发布构建与真实 MySQL 回归验证。全工程 fmt 检查存在原有文件格式差异；本次播放器授权 Rust 文件单独 rustfmt 检查通过。

## 交付与实机核对

- 新镜像：`license-server:player-license-sync-admin-20261102`，ID `sha256:05cab6d1273de8f89e9e3fb75d9c2552a6b8bb66804bd68aba2a0f97653ec2d9`，已上线；默认构建标签同步到新镜像，重启不回退。
- 旧镜像：`sha256:99643f3d995a953b73e115054673b96a5a16778303d5c0b49ff8d2339d164240`，保留回退标签 `license-server:before-player-license-sync-admin-20261102`。
- 上线前保留源码及数据库快照：`/opt/license-server/backups/player-license-sync-admin-20261102`。发布脚本具备健康/API 验证失败自动回退；部署及实机 API 结果见本目录 JSON/log。
- 实机 `192.168.10.109:5555`，序列号 `H202609291010`。本地 `license.dat`、`license-cloud.dat`、云端 resolve 与后台下载 SHA256 全部为 `62e49ad06ea2bbcc56605db29389ec6ba4e0948be5c2e3910c1c88975165184a`。
- 当前授权：客户 `1`，有效期至北京时间 `2030-12-31 12:00:00`；模块 `TV、投屏、霸屏、fusion、scene、vod`；输入通道 1；图层 `[1,10,40,41,60,70,71]`。后台标记“设备导入 · 当前云端授权”，同步时间 `2026-11-02 17:29:00`。
- 本次交付为云端服务器镜像，不涉及播放器 APK 源码变更。
- 清理：删除本次补丁传输压缩包、临时浏览器访问凭证、服务器隔离构建目录和临时 buildx 工具。保留必要发布备份、日志、测试源码及页面验证截图。
