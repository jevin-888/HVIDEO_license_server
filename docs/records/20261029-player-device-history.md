# 2026-10-29 播放器授权签发记录按设备过滤

## 修改

- `D:\HVIDEO\license-server\src\player-license-ui\app.js` 新增签发记录按当前 `player-device` 过滤。
- 选择设备 A 时只显示 A 的签发记录，切换设备 B 后立即刷新为 B 的记录；未选择设备或没有该设备记录时显示空表。
- 续签、下载按钮仍作用于当前设备显示的记录，设备切换时表单和模块默认值保持原有逻辑。
- 同批修正代理商编辑项文案为“播放器授权”，取消旧的“显示播放器授权模块”文字。

## 验证

- Playwright 播放器授权 UI 回归通过：A/B/C 设备记录隔离、设备切换即时刷新、续签、下载、重试幂等、响应式布局和 XSS 文本安全。
- 代理商权限 UI 回归通过。
- WSL `cargo test --locked`：20 passed、4 ignored、0 failed；`cargo build --release --locked` 成功。

## 云端部署

- 部署前更新记录 18 条全部完成，上传会话 124 条全部完成且无近期上传、媒体句柄、临时文件或活动 HTTP 连接。
- 部署时间：2026-10-29 06:51:24 北京时间（UTC 2026-10-28T22:51:24Z）。
- 固定镜像：`license-server:agent-player-device-history-20261029`。
- 摘要：`sha256:36989835cc1eab619ec5ba3e89a273e07fd6af744fc80dfc9e797a9543bbfd1c`。
- 部署前镜像：`sha256:b2d297705d7402a8694b043f838bcc15702428a2f456a2cbd547011757653fcc`。
- 部署后镜像正确，容器重启计数 0，`/health` 和 `/admin` HTTP 200；页面包含“播放器授权”，不再包含旧文案；匿名授权管理接口返回 401。
- 部署后源码哈希与候选一致，临时 Compose 覆盖已删除；备份和验证材料保存在 `/opt/license-server/backups/agent-player-label-20261029/`。
- 部署前后 VOD 统计均为 4 个文件、767,275,133 字节；本次没有修改 VOD、授权、设备或客户程序。该统计为部署当时数据库实时值。
