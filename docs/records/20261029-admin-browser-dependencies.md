# 2026-10-29 后台刷新浏览器警告与依赖本地化

项目：`D:\HVIDEO\license-server`，云端 `/opt/license-server`。

## 原因与修复

- 原服务全局下发 COOP/COEP，但配置的公网地址使用 HTTP，浏览器忽略不可信来源的 COOP 并报警。
- 原页面向 cdnjs/unpkg 加载 CryptoJS、FFmpeg 和 WASM，Edge 跟踪防护可产生第三方存储警告，CDN 失败会影响 APK 摘要计算和视频预处理。
- 改为编译嵌入、同源版本化路径 `/admin-assets/{key}` 提供依赖。仅六个确切白名单文件可匿名 GET/HEAD，写请求及未知路径仍受认证约束；不开放目录或任意文件读取。正确设置 JS/WASM 类型、nosniff 和版本化缓存。
- 沿用 CryptoJS 4.1.1、FFmpeg 0.12.10、util 0.12.1、单线程 core 0.12.6；从 npm 官方包获取，下载逐包核对 registry SHA512 integrity；来源、版本、包许可元数据和摘要保存在 `src/vendor/browser-dependencies.json`。
- Worker 与 core/WASM 均同源加载，移除原指向不存在单线程 core worker 的配置；实际验证单线程 core 在普通 HTTP 可运行，不需要 SharedArrayBuffer。
- 仅配置的 SERVER_BASE_URL 为 HTTPS 或 loopback/localhost 时启用隔离头，不信任客户端转发头。当前公网 HTTP 不下发无效隔离头。以后 HTTPS 部署须将 SERVER_BASE_URL 设为 HTTPS。
- 保留后台登录、权限、商户分组、APK 校验与素材批量上传行为；未改客户程序、素材或授权数据。

## 验证

- `node scripts/admin-browser-dependencies.test.mjs`：真实 Edge、非安全 HTTP 来源，刷新商户分组、无第三方请求，APK 二进制摘要与 Node 标准库一致，真实 Worker/WASM 编码并清理虚拟文件，并发 FFmpeg 初始化只创建同一个实例。
- `node scripts/material-batch-upload-ui.test.mjs`：批量名称、失败继续与仅失败项重试通过。
- `node scripts/admin-server-tabs.test.mjs`：后台导航和角色隔离通过。
- 新增 Rust 来源判定、资源白名单/响应类型/内容和资源路由权限测试。
- 既有 UI fixture 继续省略可选浏览器库（此前阻断第三方 CDN）；新增真实依赖测试独立加载真实本机资源。

## 部署

## 发布结果

- 第一次候选的 HEAD 检查暴露静态资源路由遗漏，自动恢复旧镜像；修复后重新构建并验证。
- 最终镜像：`license-server:admin-browser-dependencies-20261029`，摘要 `sha256:9b25b4206fd795999911e44db270c57519a57f5846c0275d0db789263de0f101`。
- 发布前旧镜像：`sha256:d493bfcbf9fd41858f44179d808b4d8bfe25f887365eed6d4bb7609a516f1a20`。
- 最终候选镜像测试：22 passed、0 failed、4 ignored；独立 HTTP/MySQL 回归 10 组通过。
- 第二次切换时间：2026-10-29 16:33:03（北京时间，容器启动时间）。
- 生产容器已切换到 `license-server:admin-browser-dependencies-20261029`，摘要 `sha256:9b25b4206fd795999911e44db270c57519a57f5846c0275d0db789263de0f101`，重启计数为 0。
- `/health`、`/admin` HTTP 200；公网真实 Edge 访问登录页控制台无警告；另加载生产后台页面、仅在浏览器模拟管理 API 响应后验证 `admin#merchant-groups` 页面，无脚本异常、COOP/Tracking Prevention 警告或第三方请求。未使用真实账号执行业务操作。
- `/admin` 不再包含 cdnjs/unpkg 地址；六个同源 JS/WASM 资源 GET/HEAD 均可用，WASM `Content-Type` 正确。
- 第一次候选的 HEAD 验证失败后已自动恢复旧镜像且健康检查通过，没有修改数据库或素材；最终候选修复后再次隔离验证和切换成功。
- 发布备份和回滚材料：`/opt/license-server/backups/admin-browser-dependencies-20261029/`；临时 Compose 覆盖已删除。
- 隔离 HTTP/MySQL 测试容器、数据库、用户、测试媒体已清理。历史 `.tmp` 文件保持原状，部署检查使用近期更新时间、连接及媒体文件句柄判断活动状态。
- 构建过程中修正过测试 HeaderMap 访问写法；首次构建失败没有产生部署。HEAD 遗漏已经由相同生产配置函数的 GET/HEAD Rust 回归覆盖。
- 按用户项目规则生成精确文件列表的清理批处理，已执行并核对本次及上一轮遗留的上传归档、内联脚本语法检查临时文件删除成功；清理批处理本身已移除。没有清理客户文件或历史媒体分片。
