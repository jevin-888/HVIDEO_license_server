# 2026-10-29 云端 License 管理后台 EXE

## 实现

- 新增 `D:\HVIDEO\license-server\desktop-admin` 独立 Tauri 桌面壳。
- Windows EXE 默认打开云端 `http://60.205.127.117:8080/admin`，登录和后台功能继续由云端 License 服务提供。
- EXE 不启动本地 License 服务，不改动播放器、PAD、设备、授权或曲库，也不依赖系统浏览器窗口。
- 可通过环境变量 `HVIDEO_LICENSE_ADMIN_URL` 切换云端地址。
- 窗口标题、进程名和安装包名称统一为“`HVIDEO管理后台`”。

## 验证与产物

- `cargo test --manifest-path desktop-admin/Cargo.toml`：1 passed、0 failed。
- `cargo build --manifest-path desktop-admin/Cargo.toml --release --features custom-protocol`：成功。
- Tauri NSIS 打包：成功。
- 实际启动 EXE 验证：窗口标题为“`HVIDEO管理后台`”，WebView 文档为云端 `/auth/login` 登录页；测试进程已关闭。
- EXE：`desktop-admin/target/release/HVIDEO管理后台.exe`。
- 安装包：`desktop-admin/target/release/bundle/nsis/HVIDEO管理后台_1.0.0_x64-setup.exe`。
- 安装包 SHA256：构建后以该目录实际文件为准；安装包版本 `1.0.0`，目标 `x64`。
- 旧英文命名的构建产物仍在 `desktop-admin/target/release/HVideo License Admin.exe` 和对应 NSIS 目录；清理命令被自动审批拒绝，未绕过审批删除。

## 2026-10-29 黑屏修正（1.0.1）

- 原启动流程在 Tauri 初始本地文档的 `setup` 回调中调用 `window.location.replace`。在部分机器/启动时序下可能早于 WebView 文档准备好，导致黑屏；此前仅验证本机已安装 WebView2 的环境，覆盖不足。
- 修正为创建窗口前设置外部云端 URL；允许 HTTP/HTTPS，拒绝脚本、本地文件和携带账号密码的 URL。窗口初始化失败使用原生提示框说明需安装 WebView2。
- NSIS 配置为 `downloadBootstrapper`：缺少 WebView2 Runtime 时安装包会联网下载引导安装；不是离线完整运行库包。此前尝试打包 `offlineInstaller`，官方下载地址连接超时，未生成离线安装包。
- `cargo test --manifest-path desktop-admin/Cargo.toml`：2 passed、0 failed；release EXE 与 NSIS 安装包构建成功。
- 实际运行 1.0.1 EXE 并检查 Windows 桌面窗口：显示完整云端登录表单，窗口响应正常。
- EXE：`desktop-admin/target/release/HVIDEO管理后台.exe`；安装包：`desktop-admin/target/release/bundle/nsis/HVIDEO管理后台_1.0.1_x64-setup.exe`。
- EXE SHA256：`43b9182a4af93789260394a0b1e9196712bf3f8491177257d94b6d00b81723b6`。
- 安装包 SHA256：`9cb7a67a281dd6409a740f8e9694c87de7d589dd149109dfcccd88d46d5b8c5d`。
- EXE 直接运行仍要求目标 Windows 已安装 Microsoft Edge WebView2 Runtime；缺少时使用 NSIS 安装包，它会联网下载/安装 Runtime。管理页本身也需要网络连接云端。
