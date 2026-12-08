# 2026-10-25 播放器授权快捷期限

## 原因和修改

播放器授权面板只有日期输入框，未提供服务器授权面板已有的快捷期限选择。

- 在 `src/player-license-ui/panel.html` 增加 1 个月、3 个月、6 个月、1 年、3 年、永久六个快捷按钮。
- `src/player-license-ui/app.js` 从当前本地日期计算期限，按自然月计算并限制到目标月份最后一天，避免月末溢出；永久沿用现有服务器授权的 100 年期限约定。
- 按钮高亮和 `aria-pressed` 同步；手动输入日期、切换设备或回填历史授权时清除快捷选中状态，历史记录的到期日期保持原值。
- 所有新增按钮查询限定在播放器面板内，不修改服务器授权期限，不改变 API 字段或签发接口。
- 在 `src/player-license-ui/main.css` 增加自动换行样式，支持窄屏。

## 验证

- `node scripts/player-license-ui.test.mjs` 通过。新增六种期限、闰年 1 月 31 日到 2 月 29 日、月末截断、永久、手动日期清除高亮、历史续签日期保留和服务器期限隔离检查；既有重试幂等、签发、下载和 390/900/1440px 布局回归通过。
- `node scripts/server-license-ui.test.mjs` 通过。
- WSL `cargo test --quiet`：19 项通过，4 项忽略，0 项失败。
- WSL `cargo build --release --quiet` 编译成功。产物：`D:\HVIDEO\license-server\target\release\license-server`，18,735,112 bytes；SHA256：`F57A4FCFB188F245963BFE735BE381B3EC3BAE2870D3493CA5E2E5D03353EDDB`。

## 发布状态

2026-10-25 23:08:36（北京时间）已部署云端。

- 用户明确要求：本项目以后修改并测试通过后直接部署云端，无需重复询问；切换前检查活动上传和歌曲更新，空闲后切换，并保留备份和失败回滚。
- 从当前云端源码快照构建固定镜像 `license-server:player-license-quick-dates-20261025`，镜像摘要 `sha256:54ddbeb02a0646c023f021effec1fd73d7bec32288f45faf5b39fd73c596bbb1`。业务源码仅修改播放器 UI 的三个文件；Dockerfile 仅移除当前构建环境不支持的缓存挂载语法。
- 候选镜像 Rust 测试 19 项通过、4 项忽略；隔离 HTTP/MySQL 回归：16 组后台及服务器授权检查、3 组播放器签发/续签/备份恢复检查通过。隔离脚本补齐 fixture 路径，并将旧播放器测试验签的 Unicode 编码调整为现有生产协议的 ASCII 转义；没有修改业务签名代码。
- `scripts/player-license-ui.test.mjs` 新增 `ADMIN_UI_HTML` 输入，播放器和服务器 UI 回归均针对候选实际返回页面运行并通过。
- 切换前源码和镜像无漂移，Compose 环境、挂载、端口和重启策略一致。17 条歌曲更新记录全部完成，无活动上传/媒体文件/HTTP 连接；79 条历史上传会话全部传完且无近期活动，未删除这些历史记录。
- 部署后容器镜像摘要正确、重启计数 0；公网 `/health`、`/admin` 均 HTTP 200，公网页面与经过 UI 测试的候选完全一致，包含六个快捷期限。匿名服务器及播放器授权接口均 HTTP 401，之前的模块选择器隔离修复仍有效。
- 生产 VOD 文件统计仍为 35 条、11,404,094,857 bytes。未改动客户设备、授权记录或歌曲数据。
- 备份：`/opt/license-server/backups/player-quick-dates-20261025/`，保存数据库、源码、原配置、镜像摘要和验证/部署记录；回滚镜像为 `sha256:d7cb424310dcdcefb15b21490f6fc71826e61701ab235610c684b4d0f0caf475`。
- 临时 Compose 已删除，隔离测试容器、数据库、用户及运行文件已清理。云端备份目录保留构建与验证证据。本地 `.deploy-player-quick-dates` 的递归清理被自动审批以 `blocked by policy` 拒绝，已生成 `D:\HVIDEO\license-server\cleanup-player-quick-dates.cmd`，待用户手动运行。
