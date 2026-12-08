# License Server — 云端授权管理后端

与 [云端用户与设备管理系统设计](../docs/云端用户与设备管理系统设计.md)、[云端认证与授权接口设计](../docs/云端认证与授权接口设计.md) 对齐的 REST API 服务，提供终端上报、管理端设备/用户管理、代理商登录与名下设备查询等。

## 技术栈

- Rust + Actix-web + Diesel (MySQL)

## 环境要求

- 使用 Dockerfile 中的 Rust 工具链（依赖版本锁定于 Cargo.lock）
- MySQL 8.0（或 MariaDB）
- 本地开发：需安装 MySQL 客户端库（如 Windows 下 vcpkg 或本机 MySQL 开发包）

## 配置

复制 `.env.example` 为 `.env` 并填写（或使用环境变量）：

| 变量 | 说明 |
|------|------|
| `DATABASE_URL` | MySQL 连接串，如 `mysql://user:pass@host:3306/dbname` |
| `JWT_SECRET` | 至少 32 字符的随机 JWT 签名密钥，无默认值 |
| `JWT_EXPIRATION` | Token 有效秒数，默认 7200 |
| `SERVER_PORT` | 服务端口，默认 8080 |
| `SERVER_BASE_URL` | 设备可访问的服务器地址，例如 `http://60.205.127.117:8080` |
| `MATERIAL_STORAGE_DIR` | 素材保存目录，默认 `/var/www/materials`，生产使用宿主机持久化挂载 |

## 本地运行

1. 创建数据库并执行 `scripts/init-db.sql`、`scripts/init_material_system.sql` 建表。
2. 创建首个管理员：在 MySQL 中插入一条 `users` 记录，`role='admin'`，`password_hash` 为密码的 bcrypt 哈希；或直接执行 `scripts/seed-admin-now.sql`（默认 admin / 123456）。
3. 启动服务：

```bash
cargo run
```

登录服务器（免密）：`ssh root@60.205.127.117`

**方案 A（推荐）**：license 库已迁到**宿主机 MySQL**（与小程序同实例），不再使用 Docker 内 MySQL，避免容器被停导致库损坏。使用方式见 [迁库到宿主机 MySQL](../docs/迁库到宿主机MySQL.md)；启动命令为：
`docker compose -f docker-compose.host-mysql.yml --env-file .env.host-mysql up -d`

服务默认监听 `http://127.0.0.1:8080`。

## 一键部署到云端

本机已配置 **免密登录** 时，在 **license-server 目录** 执行（将服务器改为你的 SSH 地址）：

- **全量部署**（首次或整目录替换）：`.\deploy-full.ps1 -Server "root@60.205.127.117"`
- **增量部署**（日常发版）：`.\deploy-incremental.ps1 -Server "root@60.205.127.117"`

当前仅支持**宿主机 MySQL**；首次需在服务器建好 `license` 库并配置 `.env.host-mysql`，见 [部署说明](docs/部署说明.md) 与项目根目录 [迁库到宿主机 MySQL](../docs/迁库到宿主机MySQL.md)。

部署完成后：服务 `http://你的IP:8080`，管理后台 `http://60.205.127.117:8080/admin`，默认账号 `admin` / `123456`。

## Docker 部署

**本地/服务器直接 Docker（含 MySQL）**：参见 [部署说明](docs/部署说明.md)。当前生产推荐宿主机 MySQL + `docker-compose.host-mysql.yml`。

```bash
# 本地/服务器：构建并启动（含 MySQL）
docker compose up -d

# 查看日志
docker compose logs -f license-server
```

- MySQL 首次启动会自动执行 `scripts/init-db.sql` 建表。
- 默认 root 密码为 `root`，数据库名为 `license`；可通过环境变量 `MYSQL_ROOT_PASSWORD`、`MYSQL_DATABASE` 覆盖。
- 首次部署后需在 MySQL 中手动插入一名 `role=admin` 的用户（或执行 `scripts/seed-admin-now.sql`），否则无法调用管理端接口。

**重要 — 避免数据库反复丢失**：停服务时**切勿**使用 `docker compose down -v`（`-v` 会删掉数据卷）。若已多次出现「数据库没了」，请见项目根目录 `docs/授权服务器排查清单.md` 第 9.5 节；并建议配置每天自动备份（见 `docs/数据库备份与恢复.md`）。

仅构建镜像：

```bash
docker build -t license-server:latest .
```

## 接口一览

| 用途 | 方法 | 路径 | 鉴权 |
|------|------|------|------|
| 健康检查 | GET | /health | 无 |
| 登录 | POST | /auth/login | 无 |
| 修改当前账号密码 | POST | /auth/change-password | 当前账号 Bearer，原密码校验，成功后全部旧会话失效 |
| 管理员-登录记录 | GET | /api/admin/login-records | 管理员 Bearer；账号/IP/结果筛选与分页，见 docs/account-security-api.md |
| 登出 | POST | /auth/logout | Bearer access token |
| 终端上报设备 | POST | /api/device/register | 无 |
| 代理商-名下设备 | GET | /api/agent/devices | Bearer |
| 代理商-设备归属校验 | POST | /api/agent/device/check | Bearer |
| 签发记录上报 | POST | /api/agent/license/issue-record | Bearer |
| 管理员-创建代理商 | POST | /api/admin/agent | 管理员 Bearer |
| 管理员-代理商列表 | GET | /api/admin/agents | 管理员 Bearer |
| 管理员-更新代理商状态 | PATCH | /api/admin/agent/{id} | 管理员 Bearer |
| 管理员-重置密码 | POST | /api/admin/agent/{id}/reset-password | 管理员 Bearer |
| 管理员-新建设备 | POST | /api/admin/device | 管理员 Bearer |
| 管理员-批量导入设备 | POST | /api/admin/device/import | 管理员 Bearer |
| 管理员-设备列表 | GET | /api/admin/devices | 管理员 Bearer |
| 管理员-下发设备 | POST | /api/admin/device/assign | 管理员 Bearer |
| 管理员-取消下发 | POST | /api/admin/device/unassign | 管理员 Bearer |

请求/响应格式详见上述设计文档。

## 故障排查：设备注册返回 500「注册设备失败」

若终端上报 `/api/device/register` 返回 `{"code":500,"message":"注册设备失败"}`，多为数据库 `devices` 表缺少列（旧库未执行迁移）。请在 MySQL 中执行：

```bash
# 宿主机 MySQL：mysql -uroot license < scripts/migrate.sql
# 若使用 Docker 内 MySQL：docker exec -i license-server-mysql-1 mysql -uroot -p你的密码 license < scripts/migrate.sql
```

若仅缺 `status` 列，可单独执行：`ALTER TABLE devices ADD COLUMN status VARCHAR(32) NOT NULL DEFAULT 'active';`

执行后无需重启服务，再次上报即可。

**设备列表说明**：列表按「最近更新时间」排序，终端刚上报或心跳的设备会排在最前。终端上报的设备指纹为 64 位十六进制，基于型号/CPU/存储等与网络无关的硬件信息，同一设备在有线/无线等不同网络环境下指纹保持不变。若某条显示短指纹（如 `1003`）、序列号/型号与终端不一致，多为早期手动或导入的数据，可看第一条（最近更新）是否为当前终端。

## 可选：为服务配置 HTTPS（免费证书）

若希望对外提供 `https://你的域名`，可在服务器上用 **Let's Encrypt** 申请免费证书，并用 Nginx/Caddy 做反向代理：

```bash
# 示例：用 certbot 申请证书（需先有域名解析到该机）
apt install certbot
certbot certonly --standalone -d api.yourdomain.com

# 用 Nginx 反向代理到本机 8080，并挂上证书
# 或使用 Caddy，自动申请与续期证书：caddy reverse-proxy --from api.yourdomain.com --to 127.0.0.1:8080
```

本服务本身只监听 HTTP（如 8080），HTTPS 与证书由前置代理负责。


## VOD 更新包发布范围

在“云端VOD更新”创建或编辑更新包时，可选择“全部服务器”或“指定服务器”。指定服务器支持按客户名称、联系人、机器码搜索，多选最多 500 台；列表来自现有服务器注册和授权档案。旧包迁移后默认为全部服务器。指定范围不能为空，服务器身份以现有签名授权中的机器码为准，客户端无需升级。

`POST /api/admin/vod-updates` 和 `PATCH /api/admin/vod-updates/{id}` 增加 `target_scope`（`all` 或 `servers`）及 `target_machines`（机器码数组）。读取管理列表返回这两个字段，旧 PATCH 未携带它们时保留原范围。范围同时作用于 catalog、check、base、manifest 及实际文件 GET/HEAD/Range；未选择的服务器不显示更新，直接链接返回 404。管理员保留预览权限，过期或伪造签名仍被拒绝。发布后范围修改对后续请求生效，已经下载或安装的内容不会撤回。

云端验证：`python3 scripts/vod-audience-regression.py` 使用隔离数据库和测试端口，验证多台签名身份、范围切换、隐藏更新、下载隔离及现有业务回归；`node scripts/vod-package-edit-ui.test.mjs` 验证选择器与编辑流程。

## 数据保留与后台维护

服务启动后执行一次维护，此后每 6 小时运行一次。登录记录保留最近 30 天（按 UTC 时间戳计算，边界时刻保留），已过期的登录会话及 Token 黑名单定期移除。清理任务使用独立阻塞线程，按每批 1000 条提交，每张表每轮最多清理 10000 条；积压会在后续周期继续处理。任务失败会记录日志并在下个周期重试。有效登录会话、授权、设备、更新历史和流量计费记录不按该策略删除，未完成上传暂不自动过期，以免破坏断点续传。

两套 Docker Compose 配置均将服务的 `nofile` 软硬上限设为 65536，避免沿用容器默认的 1024；容器日志按每份 10 MB、最多 3 份轮转。更改后需要重建容器才能生效。

## 独立服务器授权模块

管理后台点击“服务器授权”，或访问 `/server-licenses`。支持与本地 `server_license-tool` 相同的 server.lic v2 签发、续签、历史和文件导出；模块包括 `TV`、`投屏`、`霸屏`、`fusion`、`effects`、`scene`、`cave`、`stage`、`vod`，其中新增四项默认不勾选。点歌服务器云端优先、本地保底；VOD 授权只控制播放器 VOD 配置标签显示。接口、签发密钥挂载、回退规则和测试见 [服务器云端授权](docs/20260924_服务器云端授权.md)。
