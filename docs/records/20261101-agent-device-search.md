# 代理商设备搜索修复（2026-11-01）

代理商设备页原先只把序列号和指纹搜索参数附加到管理员 API，导致代理商输入序列号后仍收到完整设备列表。现在代理商序列号搜索会传入 `/api/agent/devices`，服务端仍按当前登录代理商限制结果。

代理商页面隐藏指纹精确搜索和代理商筛选，保留序列号模糊搜索；管理员筛选能力不变。

验证：`node scripts/agent-player-permissions-ui.test.mjs` 通过，覆盖代理商搜索请求参数、筛选控件可见性和设备列表响应。

云端 release 构建：24 项 Rust 测试通过，4 项既有可选测试跳过。2026-11-01 已部署镜像 `sha256:2cfeab48bdd041eb46a9d8fafea6d2b8cd345c82c32dcd18bff152b333deb5da`；部署后 `/health` 返回 HTTP 200。源码、数据库和旧镜像备份位于 `/opt/license-server/backups/agent-device-search-20261101/`。
