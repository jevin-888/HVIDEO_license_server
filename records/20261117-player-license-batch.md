# 播放器批量授权

- 日期：2026-11-17；项目：`D:\HVIDEO\license-server`；当前目录无可用 Git 仓库。
- 云端：`root@60.205.127.117:/opt/license-server`；入口：`http://60.205.127.117:8080/admin#player-licenses`，顶部切换“批量授权”。

## 功能与接口

- 多序列号支持换行、空格、中英文逗号、分号，精确匹配并去重；不存在、无权访问及重号设备明确提示跳过。
- 可按代理商、分组、设备型号筛选并勾选设备或选择全部匹配结果。每批最多 500 台，设备按每页 200 条分页加载，超过 10000 台明确报错，避免静默遗漏。
- 统一配置模块、图层、通道及商业模式；默认沿用各设备已有客户和供应商资料，没有记录时采用表单默认资料及设备代理商资料（接口有提供时）。取消勾选可统一覆盖客户资料。
- 支持统一到期日，或各设备从当前有效到期日续期；过期/新设备从今天开始。按日历月计算，月底自动收敛到目标月最后一天。
- 先预览每台设备原/新到期日和替换提示，确认后顺序签发，展示逐台结果；失败项可使用原请求编号及原参数重试。执行期间需保持页面打开，不提供关闭页面后的后台队列续跑。
- 成功项可导出独立指纹绑定的 `license.dat` ZIP，目录名加序号避免重名覆盖；另支持 CSV 结果清单，含电子表格公式转义。
- 复用 `GET /api/admin/devices`、`GET /api/agent/devices`、`GET /api/admin/player-licenses`、`POST /api/admin/player-licenses`，没有重复新增批量 API。代理商仅获取和签发自己名下设备。
- 每台设备仅保留最后一份授权。设备确认完全相同的云端授权时保留现有记录及幂等请求编号；签发及设备本地授权替换使用事务与设备行锁，失败整体回滚。

## 文件

- `src/player-license-ui/batch.js` 新增批量交互；`panel.html`、`main.css`、`app.js` 集成单台/批量模式、表单读取和刷新保护。
- `src/admin_ui.rs` 嵌入批量脚本，`src/browser_assets.rs` 提供打包内 ZIP 脚本。
- `src/vendor/fflate-0.8.2/{fflate.js,LICENSE}`，`browser-dependencies.json` 登记 MIT 来源与 npm SHA512 integrity；运行时无需 CDN。
- `src/player_licenses.rs` 修复相同授权上报丢失请求编号以及失败签发提交的问题。
- `scripts/player-license-batch-ui.test.mjs` 新增交互回归，覆盖真实 ZIP 解压内容；现有 UI fixture、代理商权限 UI 测试以及三组 Python/MySQL 回归随功能更新。旧测试修正为只允许下载当前授权，并按实际 ASCII canonical JSON 校验签名。
- 代码审查修复：刷新与模式切换竞态、重复切换清空选择、预览响应边界检查；展开批量结果状态的嵌套条件。

## 验证与部署

- JS 语法检查及 Rust 单文件格式检查通过。
- WSL `cargo test --locked`：34 passed、5 ignored、0 failed；云端镜像 `cargo test --release --locked` 同样通过，随后 Release 编译成功。5 项需要额外 APK、表格或专用数据库夹具的测试按原设置忽略。
- Edge Playwright：批量授权、单台授权、代理商权限、设备列表授权跳转四个脚本通过；批量测试覆盖分页、筛选、重号/未知序列号、去重、预览不签发、资料保留、闰年月末续期、部分失败、原请求重试、ZIP/CSV、统一日期以及 1440/900/390 宽度。
- 新镜像在临时数据库运行 `player-license-regression.py`、`player-license-sync-admin-regression.py`、`agent-player-permissions-regression.py`，三组各 5 项全部通过；含真实 HMAC、并发幂等、设备确认后幂等、触发器模拟清理失败回滚、最新记录、权限撤销/归属变化和备份恢复。未对生产设备签发测试授权。
- 15:56（北京时间）使用 compose `up -d --no-build` 切换正式容器，镜像 `sha256:378eb61cf21c91fde1748566b9f5f6955ec9dfb9f14f2bd90c16c4dbbe797180`。
- 正式 `/health` 返回 OK；`/admin` 包含批量脚本；ZIP 资产返回 JavaScript 类型，与本地 SHA256 一致：`c3b34f2e9f5e74d4d7d64e01cac7a0c01954c6c406414d42185c7b53d6875ddf`。
- 下载正式 HTML 后再次通过批量、单台及代理商权限 UI 回归，API 写入均由测试拦截，不触及线上授权数据。
- 临时数据库、数据库用户、测试容器及测试目录已由回归脚本清理。本机临时文件清理命令被自动审批系统以 `blocked by policy` 拒绝，未绕过拒绝；以下三个文件需要手动清理：
  - `C:\Users\T14S\AppData\Local\Temp\license-server-release-20261117-155304.tar`
  - `C:\Users\T14S\AppData\Local\Temp\player-license-batch-review.png`
  - `C:\Users\T14S\AppData\Local\Temp\license-batch-deployed-admin-20261117.html`
