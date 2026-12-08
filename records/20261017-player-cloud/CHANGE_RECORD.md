# 播放器云端授权发布记录

日期：2026-10-17
项目：`D:\HVIDEO\license-server`

- 增加播放器授权签发、历史、下载和按设备 resolve API。
- 签发内容与播放器 v2 `license.dat` 契约一致，默认仅 TV、投屏、霸屏、effects；scene、cave、stage、vod 默认关闭。
- VOD 未授权只隐藏 VOD 标签，不影响其他标签。
- HMAC key 通过 `/run/secrets/player-license.key` 注入，生产容器只读挂载。
- 备份导出和事务还原支持 `player_license_records`。
- 生产部署到 `60.205.127.117:8080`，`/health` 正常。
- `cargo test --locked`：19 passed，4 ignored，0 failed；播放器授权 UI 与后台标签回归通过。
- 部署前备份：`/opt/license-server/backups/player-cloud-20261017`。

- 服务端 HMAC 规范化已与 license-tool 对齐，中文和非整数欠费字段使用相同 Unicode/数字 canonical 规则；生产镜像已再次部署，健康检查通过。

- 播放器授权页改为按设备序列号查找；设备列表“授权”按钮直接跳转到播放器授权页，并自动携带序列号和所属代理商到供应商栏。
- 新增设备列表跳转和序列号查询回归测试，云端部署已更新。
- 授权历史改为显示设备序列号，接口返回 `deviceSerial`；设备指纹继续保留用于诊断。
- 普通播放器模式改为云端授权优先，云端异常回退本地 `license.dat`；网络 VOD 开启时使用 VOD 服务器授权，关闭时恢复云端优先模式。
- 生产 `60.205.127.117:8080` 已重新部署，健康检查和生产后台序列号显示验证通过。
