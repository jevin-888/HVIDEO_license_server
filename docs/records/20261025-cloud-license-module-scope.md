# 2026-10-25 云端授权模块重复报错

## 现象

云端“服务器授权”页面只勾选一次 `TV`，签发时返回“授权模块无效或重复: TV”。

## 原因

管理后台同时挂载服务器授权和播放器授权两个面板，两个面板的模块控件都使用 `name="module"`。服务器授权页原先通过 `document.querySelectorAll(...)` 全局读取选项，隐藏播放器面板中已勾选的同名模块也被拼进服务器授权请求，形成重复模块；续签回填还会改动隐藏播放器面板。后端 `PlayerLicense::validate` 正确拒绝重复值。图层控件目前分别使用 `enabled-layer` 与 `layer`，本次也将服务器图层读取和回填限定在自身面板，避免未来同名控件干扰。

## 修复

`src/server-license-ui/app.js` 的读取和回填均改为 `panel.querySelectorAll(...)`，只处理 `panel-server-licenses` 内的控件。没有修改 API 字段或后端授权契约。

## 验证

- `node scripts/server-license-ui.test.mjs` 通过；测试明确勾选隐藏播放器面板的 `TV` 和图层，提交内容仍只包含服务器授权面板的唯一选项。
- WSL `cargo test --quiet` 通过：19 项通过、4 项忽略、0 项失败。
- 已完成本地 WSL Release 编译：`target/release/license-server`，18,731,016 bytes，SHA256 `CCB5793722D3172C7A1B325FB325C4A7BB52603E69A3573FB74A729B8804F46E`。

## 发布状态

## 部署完成

用户于 2026-10-25 明确要求部署。已从当时线上源码快照构建固定候选镜像 `license-server:cloud-license-scope-20261025`，摘要：`sha256:d7cb424310dcdcefb15b21490f6fc71826e61701ab235610c684b4d0f0caf475`。候选只包含四处服务器授权面板选择器修复；Dockerfile 的缓存挂载仅为适配构建环境，不属于业务代码。

- 部署前两次空闲核对一致：17 条更新记录均完成；无打开媒体文件、近期临时文件或分块上传会话；VOD 文件统计为 35 条、11404094857 bytes；线上 Compose 环境、挂载、端口和重启策略未变。
- 隔离候选回归通过：Rust 镜像测试 19 项通过、4 项忽略；后台综合回归 10 组通过；云端授权回归覆盖九模块签发、导出、领取、续签、并发幂等和权限边界；候选页面 UI 回归通过，并验证播放器授权面板的同名 `TV` 不会泄漏到服务器授权请求。
- 2026-10-25 22:06:46（北京时间）切换完成。容器摘要正确、运行中、重启计数 0；公网 `/health` 和 `/admin` 均 HTTP 200；公网页面不再包含全局模块选择器，服务器/播放器两个面板均存在。
- 原有 VOD 文件数量和总大小保持不变；未修改客户设备、授权记录或业务数据。临时 Compose 文件已删除。
- 备份目录：`/opt/license-server/backups/cloud-module-scope-20261025/`，包含 `database-before.sql`、`source-before.tgz`、`image-before.txt`、`deployment.json`、候选构建日志和回归结果。数据库和源码备份权限为 0600。回滚镜像：`sha256:283d656b66c4797a0ee63ee58410f8714b8015b10ef9d5d28b06c0da2bafb5f5`。
