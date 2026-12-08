# 2026-10-29 素材批量上传与自动命名

## 修改

- 项目：`D:\HVIDEO\license-server`。
- 素材上传窗口支持一次选择多个文件，分类、设备型号、行业标签、图层类型和描述对整批共用。
- 单文件选择后自动填入去掉扩展名的文件名，仍可手动修改；批量选择时每个素材自动使用各自文件名。
- 文件按顺序上传并登记，单个文件失败不会中止整批；失败文件会保留在选择框中，可直接重试，成功文件不会重复上传。
- 保留现有视频格式检查/优化、上传进度、签名上传接口和素材权限校验；FFmpeg 初始化改为共享加载 Promise，避免批量上传重复初始化。
- 上传完成后刷新素材列表和统计；失败结果显示具体文件，上传窗口支持滚动显示长批次状态。

## 验证

- `node scripts/material-batch-upload-ui.test.mjs`：通过，覆盖批量选择、文件名自动命名、逐个登记、中途失败继续、失败文件保留和失败项重试。
- `node --test scripts/admin-server-tabs.test.mjs`：通过。
- `node scripts/server-storage-ui.test.mjs`：通过，现有云端存储页面回归未受影响。
- 6 个内联后台脚本 `node --check`：通过。

## 发布

## 云端部署

- 部署时间：2026-10-29 16:10:45（北京时间，容器启动时间）。
- 发布前确认歌曲更新记录为 `status=2` 共 18 条，未完成 VOD 分块会话为 0，服务端口无活动连接。
- 镜像内 `cargo test --release --locked`：20 passed、0 failed、4 ignored（需要独立环境或用户文件）；Release 编译成功。
- 候选镜像通过构建内 Rust 测试后固定为 `license-server:material-batch-upload-20261029`，摘要 `sha256:d493bfcbf9fd41858f44179d808b4d8bfe25f887365eed6d4bb7609a516f1a20`。
- 部署前镜像摘要 `sha256:36989835cc1eab619ec5ba3e89a273e07fd6af744fc80dfc9e797a9543bbfd1c`；回滚备份：`/opt/license-server/backups/material-batch-upload-20261029/`。
- 通过仅覆盖 image 的临时 Compose 配置部署，临时配置已删除；容器摘要正确、运行中、重启计数为 0。
- `/health` HTTP 200；`/admin` 页面包含“批量上传素材”和“按文件名自动命名”；线上 `/opt/license-server/src/admin.html` SHA256 与本机一致。
- 部署后歌曲更新仍为 18 条完成记录，未完成 VOD 上传会话为 0；素材目录约 1.5 GB。
- 公网健康检查和后台页面均 HTTP 200；根盘剩余约 15 GB。

未修改数据库结构、已有素材文件、客户设备、授权或曲库。

## 清理

- 临时 Compose 配置及云端上传包已清理。
- 本机临时文件清理命令被自动审批 `blocked by policy` 拒绝，未绕过或改用批处理执行；以下文件仍保留，需手动清理：
  - `C:\Users\T14S\AppData\Local\Temp\license-server-release-20261029-160512.tar`
  - `C:\Users\T14S\AppData\Local\Temp\admin-script-1.js` 至 `admin-script-6.js`
  - `C:\Users\T14S\AppData\Local\Temp\admin-script-check-1.js` 至 `admin-script-check-6.js`
