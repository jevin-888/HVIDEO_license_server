# App 版本识别、更新范围与设备型号过滤

日期：2026-11-07。实际工程：`D:\HVIDEO\license-server`。

## 功能

- 上传 APK 后读取 AndroidManifest.xml 中的真实包名、versionName、versionCode、硬件元数据，并返回文件大小、MD5 和 SHA256。
- 支持从 `hsvj-engine-<版本号>-<hw81或hw82>.apk` 文件名识别版本与硬件；名称与 APK 内声明冲突时拒绝上传并删除该次上传文件。包名要求 `com.hsvj.engine`，硬件要求 hw81/hw82。
- 新增全部设备、指定代理商、指定分组、指定序列号四种互斥范围，每次选择一个范围和一个目标；型号作为额外的交集条件，可选全部型号。
- 型号列表合并字典配置与已登记设备型号；选择型号后，序列号下拉列表只保留该型号。完整分页加载代理商、分组、设备，不截断首批 500 条。编辑时保留已下线型号。
- 版本列表展示范围、目标 ID、型号；删除 App 弹窗中误植的视频更新说明及上传函数无用参数、变量。

## API 对应关系

| 调用 | 请求 / 响应 |
| --- | --- |
| POST `/api/admin/apk-upload` | multipart 仅一个 `file` 字段；响应 `success/download_url/filename/file_size/md5/sha256/version_name/version_code/hardware/package_name` |
| POST `/api/admin/versions`、PATCH `/api/admin/versions/{id}` | 原版本字段增加 `target_scope`（all/agent/group/device）、`target_id`、`device_model`；all 时 target_id 为空，其他范围验证目标存在 |
| GET `/api/admin/versions` | 列表中包含三个新字段；旧记录默认 all、无型号限制 |
| POST `/api/version/check` | 原 current_version_code/hardware/signing_sha256，增加可选 device_serial/device_fingerprint/device_model；设备身份查出实际代理商、分组、序列号及登记型号后再筛选 |

提供 fingerprint 时优先按 fingerprint 查询，若同时提供的序列号冲突则不命中定向目标。型号优先使用数据库登记值，未登记时兼容请求型号。先选较高 versionCode，同版本匹配时依次优先序列号、分组、代理商、全部设备，再考虑精确硬件及型号。原有同硬件、同 versionCode 唯一限制保留。

启动自动补齐 target_scope、target_id、device_model 及索引；建表 SQL 与 Diesel schema/model 字段保持一致。

## 验证

- `cargo test --offline`（WSL Linux）：29 passed，0 failed，5 ignored。忽略项包括需要隔离 MySQL/用户表格的原有 4 项和需要 APK 路径的真实 APK 测试。
- 真实 APK 测试显式执行两次：设置 HSVJ_APK_PATH、HSVJ_APK_VERSION=3.7.7、HSVJ_APK_VERSION_CODE=2666 后执行 `cargo test --offline reads_real_release_apk -- --ignored`，HW81/HW82 均通过。
- `node scripts/app-version-targets-ui.test.mjs`：真实 Edge 浏览器，模拟业务 API，覆盖四种保存请求、APK 上传结果回填、型号筛选、第 501 台设备及旧型号编辑保留。
- `node scripts/admin-browser-dependencies.test.mjs`：真实 HTTP 页面、文件二进制哈希和 FFmpeg worker/WASM 编码通过。
- `cargo build --release --offline`：成功，最终 Linux x86-64 ELF 的 SHA256 为 `23b9b15129c6aca351cacd4cf91ed024efad89aee86d2d5b4997793cee684d65`。
- 播放器正式构建 `:app:assembleHw81StableRelease :app:assembleHw82StableRelease` 成功，3.7.7（2666）。aapt 核对包名、版本与硬件，apksigner 验证对应平台证书及 v2 签名通过。

## 交付与边界

服务端本地产物：`D:\HVIDEO\license-server\target\release\license-server`（Linux ELF，非 Windows EXE）。首次交付仅完成本地构建；随后按用户要求于 2026-11-07 15:15（北京时间）完成云端部署，详见下方发布结果。没有向生产库添加测试版本或修改真实设备归属。

播放器工程：`D:\HVIDEO\Hplayer`。其现有自动更新使用点歌服务器 `/api/v1/player-updates/check`，该接口有严格字段检查，与云端 `/api/version/check` 是独立契约。已撤回把云端 device_serial/device_model 字段直接添加到此本地请求的改动，避免 HTTP 422；也撤回了为此扩大 MainActivity 方法可见性的改动。当前 APK 不宣称已接入云端定向自动更新；需要另行打通云端检查与下载链路才能用于真实播放器定向下发。

正式 APK：

- `D:\HVIDEO\Hplayer\app\build\outputs\apk\hw81Stable\release\hsvj-engine-3.7.7-hw81.apk`，SHA256 `986fc291b583bb71dab755c6ad08d7d9e0e3b164ead4bd382d096dcee45edfff`，证书 SHA256 `c8a2e9bccf597c2fb6dc66bee293fc13f2fc47ec77bc6b2b0d52c11f51192ab8`。
- `D:\HVIDEO\Hplayer\app\build\outputs\apk\hw82Stable\release\hsvj-engine-3.7.7-hw82.apk`，SHA256 `fd0ab0bb4468a2b5c3fb8b4051e44d1b74ad103c56c235a223c8c80e957b2507`，证书 SHA256 `2d370c21f5dfd553d2a796314b70925fb38adeef90864c920bbbbb12887d3522`。

清理：浏览器测试不落地伪 APK，Rust tempfile 测试目录自动释放；Gradle 正式输出目录只保留本次 3.7.7 产物及对应元数据。保留可重复执行的回归脚本和正式构建产物，不清理其他任务的历史目录。

## 云端发布结果

- 用户于本任务明确要求部署到云端，2026-11-07 15:15:06（北京时间）切换成功。
- 云端重新构建固定镜像 `license-server:app-version-targets-20261107`，摘要 `sha256:a1b7c8e6c476fef0c636186f1c57290dc2528090a0584e41f53c8bed09c7db70`；沿用生产已验证的 MariaDB 客户端 ABI，不直接替换为本机 WSL 二进制。
- 构建镜像内 release 测试 29 passed、0 failed、5 ignored；release 编译成功。
- 使用生产库备份恢复出独立测试库、单独用户及容器，以真实 `hsvj-engine-3.7.7-hw81.apk` 验证上传、元数据、摘要、文件名与包内版本冲突拒绝、失败上传清理、版本创建/编辑/发布/删除、四种范围命中、非目标设备排除及型号交集。全部通过。测试库、测试用户、测试容器和上传文件均已清理。
- 生产只读验证：App 版本列表、代理商列表、分组列表、设备列表、型号字典接口均正常；三个新字段及两个索引已生效；未登录管理接口返回 401。公网 `/health` 和 `/admin` 均 HTTP 200，容器重启计数 0。
- 从公网下载实际后台 HTML，使用模拟业务 API 执行 `ADMIN_UI_HTML=<线上HTML> node scripts/app-version-targets-ui.test.mjs`，四种范围、型号筛选、APK 元数据回填、第 501 台设备和旧型号编辑保留通过；没有向真实生产 API 提交测试版本。
- 后台入口：`http://60.205.127.117:8080/admin#app-versions`。刷新后测试，旧页面可用 Ctrl+F5 强制刷新。
- 旧镜像 `sha256:05cab6d1273de8f89e9e3fb75d9c2552a6b8bb66804bd68aba2a0f97653ec2d9` 已保留为 `license-server:before-app-version-targets-20261107`。
- 回滚与备份：`/opt/license-server/backups/app-version-targets-20261107/`，包括切换前数据库、源码前后归档、构建日志、隔离测试结果、部署结果与验证脚本。使用持久配置 `/opt/license-server/docker-compose.release.yml` 固定发布镜像；原环境、密钥和三类上传目录保持原位置。
- 缺失的 buildx 仅解压到本次临时构建目录，构建结束后清理；没有改动系统 Docker 安装。云端临时构建目录、测试 APK、上传归档已清理，保留正式镜像和回滚材料。本机 `D:\HVIDEO\license-server\.deploy-app-version-targets-20261107` 删除在进程启动前被自动审批拒绝（blocked by policy），尚未清理，留待用户手动删除；没有绕过拒绝执行其他删除命令。

播放器云端定向链路的边界仍与上文一致；本次部署的是 License 云端后台及其 `/api/version/check` API。
