# 2026-10-16 云端授权模块同步

实际项目：`D:/HVIDEO/license-server`。本次确认云端授权代码必须与本地 `server_license-tool` 使用同一播放器模块契约。

## 修改

- 云端管理页面 `src/server-license-ui/app.js` 支持 `scene`、`cave`、`stage`、`vod` 四个可选模块，默认全部不勾选。
- 云端 `src/server_player_license.rs` 与签发器白名单支持九个模块：`TV`、`投屏`、`霸屏`、`fusion`、`effects`、`scene`、`cave`、`stage`、`vod`。
- 签发、导出、服务器自动 resolve、续签和历史详情继续使用同一 `license.modules` 字段；显式取消 VOD 不会改变其他模块、图层、输入通道和商业模式。
- README 与云端授权协议补充模块清单及 VOD 仅控制播放器 VOD 配置标签显示的规则。

## 验证

- `node scripts/server-license-ui.test.mjs` 通过，覆盖新增模块默认关闭、VOD 签发、自动 resolve、续签恢复、撤销 VOD、历史记录及响应式页面。
- `scripts/server-license-regression.py` 已加入九模块签名/导出/resolve 和移除 VOD 保留其他权限的回归断言；运行需要隔离 MySQL/Docker 环境。
- 云端源代码白名单和页面选项已与本地授权工具、点歌服务器播放器授权结构一致。

## 发布状态

云端源码已完成构建并部署。线上 `http://60.205.127.117:8080/admin` 返回 200，页面已实际包含 VOD配置、场景模板、CAVE校正、舞台控制四个选项；`/health` 返回正常。新 Docker 镜像 SHA256：`a3506ef30399a8560740ffb9277b27229c9a5696d970dab1f8d4de780cd9da1c`。已保留旧运行镜像 `sha256:3694988da3ff718c9307dd388c955ccb0bfbfb8c2560ad4b2370daf569e2dffd` 作为回滚依据。

线上已有授权记录不会自动增加 VOD。仍需在云端“服务器授权”页面选择目标服务器，勾选 VOD配置后重新签发；点歌服务器下一轮 60 秒刷新会收到新签名授权。未直接修改生产数据库或现有授权记录。

本次部署产生的本地临时打包文件未自动删除（清理操作受策略拦截，未重试）：

- `C:/Users/T14S/AppData/Local/Temp/license-server-release-20261017-000944.tar`
- `C:/Users/T14S/AppData/Local/Temp/license-server-release-20261017-002607.tar`
- `C:/Users/T14S/AppData/Local/Temp/license-server-release-20261017-004643.tar`
