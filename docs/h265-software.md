# H.265 软件注册和发布

项目：`D:\HVIDEO\H265`；云端：`D:\HVIDEO\license-server`。
管理入口 `/admin#h265`，公开下载页面 `/h265`。
已有管理员登录体系管理此模块，代理商和匿名用户不能管理。

## API 对应表

JSON 成功响应统一为 `{code:0,data:...}`，错误使用对应 HTTP 状态及 `{code,message}`；框架输入错误和文件下载异常沿用框架响应。

| 方法 | 路径 | 权限 | 请求 / 返回 data |
|---|---|---|---|
| POST | `/api/h265/resolve` | 公开 | `{machineCode,deviceName,appVersion,nonce}` → 签名授权响应 |
| GET | `/api/admin/h265/clients` | 管理员 | 登记电脑数组，最多 5000 条 |
| PUT | `/api/admin/h265/clients/{machine}` | 管理员 | `{customer,note,enabled,expiresAt}` → `{machineCode}` |
| GET | `/api/admin/h265/releases` | 管理员 | 全部版本数组，最多 200 条 |
| POST | `/api/admin/h265/releases?version=1.1.0&notes=说明` | 管理员 | multipart 单个 `file` → `{id,version,sha256}` |
| PUT | `/api/admin/h265/releases/{id}` | 管理员 | `{published:bool}` → `{id,published}` |
| GET | `/api/h265/releases` | 公开 | 已发布版本数组，最多 200 条 |
| GET | `/api/h265/releases/{id}/download` | 公开 | EXE 附件，支持 Range；下架返回 404 |
| GET | `/h265` | 公开 | 软件下载 HTML |

电脑字段：`machineCode,deviceName,appVersion,firstSeen,lastSeen,customer,note,enabled,expiresAt,updatedAt`。`enabled` 为数据库的 0/1。机器码为八组四位十六进制；nonce 为 UUID。时间均为 Unix 秒，expiresAt 为 0 表示永久。

版本字段：`id,version,fileName,fileSize,sha256,notes,published,createdAt,downloadUrl`。版本为三段数字；上传文件名必须为 `hvideo-h265-<版本>.exe`，最大 512 MiB，检查 MZ/PE 文件头，不执行文件。版本唯一，重复上传返回 409 并清理新上传文件；发布后可下架。

授权响应：`product,machineCode,nonce,serverTime,status,expiresAt,leaseUntil,customer,signature`，product 固定 `hvideo-h265`，status 为 `pending/active/expired`。对除 signature 外按键排序的紧凑 UTF-8 JSON 使用现有云端 Ed25519 私钥签名。客户端核对签名、product、机器码、nonce 和时间。active 租约不超过 300 秒且不越过到期时间。客户端启动必须联网，60 秒心跳，处理入口复核；断网仅在现有租约期间允许新任务，不持久化可重放授权。已开始视频允许完成。

启动自动创建 `h265_clients/h265_license_events/h265_releases` 三张表。首次登记不自动授权；授权变更与审计记录在同一事务内提交。签名私钥沿用服务器只读 secret，客户端仅带公钥。

回归：`scripts/h265-regression.py` 在独立数据库、用户、端口和容器中运行，结束清理测试资源。桌面 `python -B -m unittest test_registration -v`。

## 2026-09-26 变更记录

- 新增 H.265 软件管理员页、公开下载页、机器登记/授权/续期/停用、版本上传/发布/下架。
- 桌面 1.1.0 接入签名授权；取消自动水印识别，保留手动蒙版、预览和导出。
- 部署前备份：`/opt/license-server/backups/h265-software-20260926/`，旧镜像标签 `license-server-license-server:before-h265-20260926`。本地源码备份：`D:\HVIDEO\license-server-backups\h265-software-20260926\source-before.zip`。

- 验证通过：16 项 Rust 测试，13 组隔离 HTTP/MySQL 回归；浏览器后台授权/上传/下载及代理商权限；真实 Python 客户端与 Rust 服务端签名联调、授权与停用；生产健康、签名登记、Range 下载及完整下载 SHA-256。
- 已发布 1.1.0：发布 ID `947a2611-2a68-4bef-9d3e-8d66995bb588`，377419334 字节，SHA-256 `11ef3e8c31aa20488dc4cc1d83085d4954517e7ab1fb4c027f748633e728f416`。首次版本由已授权 SSH 部署发布，发布操作记录在备份目录 `published-release.json`；后续版本可直接通过后台上传。

## 2026-09-26 软件 1.2.0 发布

- 图片去水印、CPU/GPU（DirectML）引擎与精简界面；服务端授权 API 与数据库结构保持现有规范。
- 文件 `hvideo-h265-1.2.0.exe`，388539436 字节，SHA-256 `93e278bb4b6c0886f4797ddab464eb8b7de1404d5d742fd49eeca1f1c8ed9d7c`。
- 发布 ID `054f13ab-f82c-40b5-bbfc-2b266fb8c5e6`；完整 HTTP 下载哈希与 Range 验证通过。发布记录 `/opt/license-server/backups/h265-software-20260926/published-release-1.2.0.json`。

## 2026-09-27 软件 1.2.1 发布

- 视频与图片去水印合并开始/停止按钮，支持停止等待与恢复、预览取消、正常停止不弹失败提示。
- `hvideo-h265-1.2.1.exe`，388543327 字节；SHA-256 `ffc94d4bf60d99636fa587635da3ef1665cdda0029b90790e6472acc3eb9efb3`。
- 发布 ID `a5c60231-f747-42a6-8acc-66f1efea2ce2`；公开版本列表、Range 下载及完整 HTTP 下载哈希验证通过。服务端 API 不变。
- 发布操作记录：`/opt/license-server/backups/h265-software-20260927/published-release-1.2.1.json`。

## 2026-09-27 软件 1.2.2 发布

- 格式转换、视频去水印、图片去水印统一使用一个开始/停止循环按钮。
- `hvideo-h265-1.2.2.exe`，388543265 字节；SHA-256 `6fc5f1bd4d32541c6144663749a65c1457702421e9433957e1e09860eb93f411`。
- 发布 ID `f71fd4f2-9cc1-4390-9ede-864e8c700418`；公开版本列表、Range 下载和完整 HTTP 下载哈希验证通过。
