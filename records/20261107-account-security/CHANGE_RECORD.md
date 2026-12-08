# 2026-11-07 管理员改密与登录审计

实际工程：`D:\HVIDEO\license-server`。工程入口：`Cargo.toml`、`src/main.rs`。本地没有可用 Git 仓库，未执行提交，也未借用其他项目仓库。

## 修改内容

- 管理后台顶部新增“修改密码”：验证原密码和两次新密码，限制新密码为 8～72 UTF-8 字节；后台只接受当前登录账号作为修改目标。
- 密码修改与该账号全部会话撤销使用同一事务；所有旧 access/refresh token 失效，其他账号会话不受影响。
- 新增管理员专用“登录记录”页，展示账号、角色、成功/失败原因、登录时间、IP、地区和浏览器/客户端；支持账号、IP、结果筛选及分页。
- 记录正常登录、密码错误、未知账号、禁用账号。日志不含密码/令牌。成功登录的会话与审计记录原子入库；入库失败时回滚会话。
- 使用真实 TCP 对端 IP；只有显式配置的可信代理允许读取 X-Forwarded-For，并从右向左解析链。默认不信任客户端自报 IP。
- 公网 IP 通过 HTTPS ipwho.is 查询归属地，最多等待 2 秒；内网、保留地址、查询失败和关闭查询均明确标注。仅将 IP 发送给地区服务。
- 服务启动时自动创建 login_records 表；业务备份还原不会覆盖/清空审计。未记录的旧登录无法追溯补录。
- 新增配置 LOGIN_GEO_LOOKUP、LOGIN_TRUSTED_PROXIES，已对齐两个 Compose 配置及 .env.example。

接口逐一对应：

| 功能 | 接口 | 后端实现 | 前端调用 |
| --- | --- | --- | --- |
| 修改本人密码 | POST /auth/change-password | src/account_security.rs::change_password | src/admin.html 的 change-password-form |
| 查询登录审计 | GET /api/admin/login-records | src/account_security.rs::login_records | src/admin.html 的 loadLoginRecords |
| 登录并记录来源 | POST /auth/login（原接口） | legacy_handlers.rs::login + account_security.rs::LoginAttempt | 原登录页，无请求/返回协议变更 |

完整请求/返回与配置说明见 `docs/account-security-api.md`，README API 列表同步更新。

## 验证

- Linux amd64 Release：`cargo test --release --locked` 33 通过、0 失败、5 个原有依赖专用环境的测试跳过；`cargo build --release --locked` 成功。完整日志：release-build.log。
- 真实 HTTP/MySQL 安全回归：4 组全部通过，覆盖权限、成功/错误/未知/禁用登录审计、筛选分页、参数注入、IP 防伪、审计失败回滚、原密码/新密码规则、全会话撤销、新凭证登录及其他用户会话隔离。证据：account-security-regression.json。
- 原项目完整服务回归：11 组全部通过，含授权边界、刷新并发、退出、上传/Range、JSON 查询、流量、设备同步、版本分页及备份还原。证据：server-regression.json。
- 地区集成：可信代理测试链 `1.1.1.1, 60.205.127.117` 正确使用右侧首个非可信 IP；实际保存 `60.205.127.117` → `中国 / 北京市 / 北京`。重启自动迁移、业务备份还原后审计记录保留。证据：geo-and-persistence-result.json。
- 浏览器自动化通过：account-security-ui、admin-backups、admin-server-tabs、app-version-targets；覆盖改密验证/失败/成功/退出、审计筛选分页/加载失败/XSS、代理商隐藏登录记录，以及原导航/备份/版本目标交互。
- 管理后台 3 段内联 JavaScript 语法通过；新增回归 Python 语法和修改 Rust 文件 rustfmt 检查通过。

本机 cargo 测试最初因缺少 MySQL 客户端开发库无法编译，已改用服务器隔离目录中的 Docker Release 构建和真实隔离数据库完成验证。服务器构建客户端缺少 buildx，临时工具仅放在本次构建目录，未全局安装。安全测试首次运行后遗留的禁用 fixture 已修正为恢复 active，并重建隔离环境重新全量验证成功。

## 编译产物与状态

- 镜像：`license-server:account-security-20261107`。
- 镜像 ID：`sha256:934380eb46237c1177ecce6dae57bd8d6923667f3069ee689eb18613a0623382`。
- 交付包：`D:\HVIDEO\license-server\artifacts\license-server-account-security-20261107-linux-amd64.docker.tar.gz`。
- 交付包 SHA256：`3324b712286fb781e54d5c1468af5effeffa7791fe386ab563f501a4518196a0`。
- 可使用 `docker load -i <交付包>` 导入；运行环境沿用项目现有 MySQL、JWT、存储与签名密钥配置，不在镜像中写入部署凭证。
- 已按用户“部署到云端”指令于 2026-11-07T19:20:58.680164+08:00 部署。线上镜像为 `license-server:account-security-20261107`；未修改真实账号密码，原有管理员会话仍有效。无需重新打包桌面后台 EXE，刷新即可加载新的云端页面。

## 清理

隔离测试容器、数据库、数据库用户、测试媒体/凭证目录均由 regression-test.py clean 删除。测试代码作为长期回归入口保留。

导出交付包/日志后，清理构建目录及临时文件的命令被自动审批以 `blocked by policy` 拒绝，整个清理命令未执行；未换工具或脚本绕过。按用户要求生成 `cleanup-build.cmd`（配套 `cleanup-remote.py`）供用户手动执行，未自动运行。

待手动清理：远端 `/opt/license-server-account-security-build-20261107`（含临时 buildx/打包文件）、`/tmp/license-server-account-security-20261107.tar`、`/tmp/license-server-account-security-20261107-build.log`、`/tmp/license-server-account-security-20261107-final-build.log`；本机 `C:\Users\T14S\AppData\Local\Temp\license-server-account-security-20261107.tar`、`C:\Users\T14S\AppData\Local\Temp\license-account-buildx-20261107`。正式源码、Release 交付包、可复用候选镜像和修改记录需保留。


## 云端部署与外网验证

- 部署前完整数据库备份、源码/配置备份：`/opt/license-server/backups/account-security-20261107`（目录权限 0700，数据库和环境配置备份权限 0600）。旧镜像保留为 `license-server:before-account-security-20261107`。
- 直接使用已测镜像，未重新构建。部署脚本只同步本次 11 个变更文件，校验全部 66 个源码/资源文件与候选构建一致，保留既有生产环境配置。
- 首次上线验证脚本将原有版本列表接口误按 `code` 封装检查，触发自动回滚；随后仅修正部署验证脚本，保留首次完整备份，再次部署成功。产品代码及候选镜像均未变更。
- 云端健康/管理页面 HTTP 200；登录记录认证查询 HTTP 200；匿名查询记录和改密均 HTTP 401；新密码长度不合规返回 HTTP 400且不会修改密码；原有账号、设备、版本、字典读取通过。镜像与测试 ID 完全一致，容器无重启。
- 外网浏览器实际打开管理后台登录记录页，验证顶部改密对话框原密码/新密码/确认密码字段及取消交互；无页面脚本错误。
- 外网提交唯一不存在的验证账号，实际记录失败结果、客户端公网 IP 与地区；伪造 `X-Forwarded-For: 8.8.8.8` 被忽略。确认结果后按 UUID、唯一测试账号、空 user_id、失败 outcome 精确删除仅该条合成验证记录，保留所有真实日志。
- 部署证据：`deployment.json`；外网与页面证据：`live-verification.json`、`live-login-records.png`。验证期间未提交真实账号改密，不改变真实用户凭证。
- 此前被自动审批拒绝的构建临时目录清理仍待用户手动运行 cleanup-build.cmd，本次未重试/绕过；正式部署备份必须保留。
