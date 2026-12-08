# 矩阵节点云端授权

- 日期：2026-11-09
- 项目路径：`D:\HVIDEO\license-server`（该目录当前不是 Git 仓库）。
- 新增矩阵节点独立登记/授权数据库迁移、云端 nonce 解析接口、管理员列表和授权签发接口，以及后台管理标签页。
- 云端授权产品 ID：`distributed-matrix-node`；外层解析响应：`distributed-matrix-node-response`。授权内容和响应均由现有 Ed25519 云端密钥签名，授权记录不与服务器/播放器授权共用。
- 验证：WSL `cargo check`、`cargo test --no-run`、`cargo test` 通过（33 passed，5 ignored）。
- 尚未在真实 MySQL 服务中运行迁移或测试实际设备上报、后台签发和授权刷新。
- 部署：2026-11-09 已通过 `deploy-incremental.ps1` 发布到 `root@60.205.127.117:/opt/license-server`，容器已重建并运行；发布前备份为 `/opt/license-server-backups/license-server-before-matrix-20261109-0156.tar`。
- 线上验收：`/health` 返回 OK；`POST /api/matrix-node-license/resolve` 对测试序列号返回 `code=0`、`content=null` 的已签名未授权响应；未登录访问管理员列表返回 401；后台 HTML 已包含矩阵节点授权标签。测试序列号登记已清理。
