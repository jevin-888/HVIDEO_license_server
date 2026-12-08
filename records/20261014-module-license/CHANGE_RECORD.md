# 播放器授权模块对齐

日期：2026-10-14。实际项目：`D:\HVIDEO\license-server`。

服务器授权页面和播放器模块白名单增加`scene`、`cave`、`stage`、`vod`，默认未选，统一特效管理名称。云端历史模块字段结构不变，旧授权不扩展。

Rust check通过；新增模块验证测试通过；现有服务器授权页面交互及布局回归通过。正式构建结果与产物SHA256记录于`D:\HVIDEO\Hplayer\records\20261014-module-license\VERIFICATION.json`。

没有启动服务、修改数据库或部署到远端。保留既有源码和缓存，未清理历史拒绝目录。
