# App 版本管理界面重设计

日期：2026-11-07。实际工程：`D:\HVIDEO\license-server`；云端目录：`/opt/license-server`。

## 改动

- 将版本页面调整为标题及主操作、紧凑统计卡片、版本记录表三个区域，减少大面积彩色背景。记录表合并版本/包大小、范围、硬件/型号、状态、说明、时间与操作，增加空列表和无筛选结果提示。
- 重做新建/编辑弹窗：桌面双栏，左侧安装包、识别后的版本及硬件、更新说明；右侧四种范围、目标设备型号及更新策略。小屏自动单栏。
- APK 上传区域支持选择与拖放，展示文件名、大小、识别结果及进度。MD5/SHA256、下载地址、签名和最低版本统一放入折叠的高级设置。
- 标题栏和底部操作固定，只有内容区滚动；草稿提示和保存按钮保持可见。上传与保存时阻止重复提交及关闭；失败后清除旧包信息并恢复操作，重新上传可恢复。
- 范围使用原生单选控件，型号仍作为交集筛选序列号。新增 Escape 关闭、焦点限制、关闭后返回原按钮、可访问标签、错误提示及减少动画偏好支持。
- 删除冗余的上传成功 Toast，使用上传区内的成功状态，避免提示遮挡内容。

四种范围、设备型号、上传与保存的 API 路径和字段契约保持一致；本次没有修改服务端业务规则或播放器 APK。

## 验证

- `node scripts/app-version-targets-ui.test.mjs`：通过，覆盖四种范围、型号、上传识别、拖放上传、分页第 501 台设备、旧型号编辑保留、上传失败禁止保存、空状态、键盘焦点/Escape、1440×1000 桌面、1280×720 短屏和 390×844 手机布局。高级设置展开后底部按钮仍在视口内，手机无内容横向溢出。
- `node scripts/admin-browser-dependencies.test.mjs`：通过，同源浏览器依赖、文件哈希、FFmpeg worker/WASM 编码及 HTTP 刷新。
- `node scripts/admin-server-tabs.test.mjs`：通过，导航、唯一 ID、面板归属、草稿保留及代理商限制。
- Edge 实际截图已人工检查，位于 `docs/verification/app-release-redesign-20261107/`。截图使用模拟业务 API，不是生产测试版本。

## 部署

- 2026-11-07 15:33:34（北京时间）已部署云端，镜像 `license-server:app-release-redesign-20261107`，摘要 `sha256:2074583b4ace3577bddbd49e545af899520eeb9ba526af37273440da085552e3`。
- 云端 release 构建与测试通过：29 passed、0 failed、5 ignored。继续使用原生产已验证的 MariaDB 客户端 ABI。
- 切换前以独立数据库、用户、容器和媒体目录使用真实 `hsvj-engine-3.7.7-hw81.apk` 验证上传元数据、摘要、文件名冲突拒绝与清理、四种范围及型号交集、非目标设备排除、版本 CRUD 生命周期，全部通过。没有向生产库创建测试版本。
- 切换后公网 `/health`、`/admin` 均 HTTP 200，版本、代理商、分组、设备、字典管理 API 只读验证通过，匿名管理请求 HTTP 401，容器运行正常、重启计数 0。
- 下载公网实际返回的 HTML，使用 `ADMIN_UI_HTML` 再次执行完整浏览器回归并截图，全部通过。
- 入口：`http://60.205.127.117:8080/admin#app-versions`，Ctrl+F5 强制刷新查看新界面。
- 回滚镜像：`license-server:before-app-release-redesign-20261107`（原摘要 `sha256:a1b7c8e6c476fef0c636186f1c57290dc2528090a0584e41f53c8bed09c7db70`）。
- 备份与验证材料：`/opt/license-server/backups/app-release-redesign-20261107/`，保留源码前后归档、切换前数据库、构建日志、隔离测试结果、部署记录与脚本。原环境、密钥、上传目录位置不变。
- 已清理本次临时构建工具、构建目录、测试 APK、测试数据库/用户/容器及隔离上传目录。本机上一轮已被拒绝删除的 `.deploy-app-version-targets-20261107` 不属于本次清理，继续保留供手动处理。
- 本机临时文件 `%TEMP%\license-app-release-redesign-20261107.tgz`、`%TEMP%\license-app-release-redesign-live-20261107.html` 删除在进程启动前被自动审批拒绝（blocked by policy），仍保留供手动处理；没有绕过拒绝执行其他删除方式。
