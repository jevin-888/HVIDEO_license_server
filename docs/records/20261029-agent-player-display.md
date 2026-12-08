# 2026-10-29 代理商播放器授权入口显示修正

## 用户要求与实现

- 项目：`D:\HVIDEO\license-server`，云端 `/opt/license-server`。
- 代理商管理 → 编辑，仅保留“显示播放器授权模块”复选框；移除 TV、投屏、霸屏等逐项授权功能白名单。
- 管理员提交 `player_license_permission: {enabled: boolean}`。开启后代理商显示播放器授权入口，授权页面可选择全部有效功能；关闭后隐藏入口并立即禁止相关 API。
- 仍限定代理商操作自己名下设备，仍校验账号状态、签发输入和有效授权功能。此修改不更改设备已有授权。
- 删除旧白名单验证和前端编辑逻辑；数据库旧 `modules_json` 列仅保留备份兼容，保存为空数组，不再参与权限判断。
- 修复编辑弹窗复选框被全宽输入框样式拉伸，宽高固定 16px。
- 前一版实现和部署历史保留在 `20261029-agent-player-permissions.md`，本记录为后续纠正。

## 测试与编译

- WSL `cargo test --locked`、云端候选镜像 release 测试：20 passed、4 ignored、0 failed；release 编译成功。
- 候选镜像隔离 HTTP/MySQL：代理商权限 5 组、播放器授权 3 组、后台与服务器授权 16 组通过；测试数据库、账号和容器已清理。
- 候选实际后台页面 Playwright 测试通过：开关保存 true/false、入口显示、全部有效功能选择、跨角色拒绝、390/1440px 复选框尺寸。播放器及服务器授权 UI 回归通过。
- 最终 UI 测试脚本补充关闭开关和尺寸断言，已同步云端 scripts；业务源文件与候选构建哈希一致。
- 已测试后台 HTML SHA256：`5900bcf4fa0b27a436f5969f69ab1f23e38b1b11831e6f0d2541576d04344620`。

## 云端部署

- 部署时间：2026-10-29 06:02:03 北京时间（UTC 2026-10-28T22:02:03Z）。
- 固定镜像：`license-server:agent-player-modules-display-20261029`。
- 镜像摘要：`sha256:b2d297705d7402a8694b043f838bcc15702428a2f456a2cbd547011757653fcc`。
- 部署前镜像：`sha256:9e9bec9a91a979d32bfa8f6c21b8086704aae55a23d968625b783ad13c17c62e`。
- 备份：`/opt/license-server/backups/agent-player-display-20261029/`，包含数据库、源码、原配置及部署验证记录。
- 部署前核对源码、候选镜像与配置；18 条歌曲更新全完成、124 条上传会话全完成，无近期上传、媒体句柄、临时上传文件和活动 HTTP 连接。
- 使用仅覆盖 image 的临时 Compose 配置部署固定镜像，不重建、不使用 latest；临时覆盖文件已清理。
- 部署后容器摘要正确，`/health`、`/admin` HTTP 200，后台 HTML 与候选一致，匿名授权管理 API 返回 401。
- VOD 保持 49 个文件、14,419,301,798 字节；未改动客户程序、配置、授权、曲库或视频。未自动给任何代理商开启开关。

## 环境与清理

- 构建期间云端根盘曾满；仅删除本次未使用的中间构建镜像，保留线上镜像和回滚镜像。部署时可用空间约 589 MB，建议另行清理确认不再需要的历史构建缓存。
- 本次打包命令和本机临时文件清理命令均曾被自动审批拒绝且未执行；未绕过拒绝。打包命令涉及的 `/tmp/license-server-modules-display-20261029` 路径未由本任务创建。
- 云端已清理本次上传包、隔离测试数据库/账号/容器、隔离测试根目录及临时 Compose 覆盖；备份、候选构建、回归结果和部署脚本保留作回滚/审计证据。
- 以下本机临时文件仍需手动删除：`%TEMP%\agent-display-4f4a8b5e-3965-4bfc-b744-9375723816e3.tar`、`%TEMP%\candidate-admin-20261029.html`、`%TEMP%\agent-display-preview-20261029.png`、`%TEMP%\agent-display-final.png`、`%TEMP%\original-agent-player-permissions-record.md`、`D:\HVIDEO\license-server\scripts\__pycache__\agent-player-permissions-regression.cpython-314.pyc`、`D:\HVIDEO\license-server\scripts\__pycache__\regression-test.cpython-314.pyc`。
