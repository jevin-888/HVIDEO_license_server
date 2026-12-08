# HVIDEO 管理后台桌面端

这是云端 License 管理后台的 Windows 桌面 EXE。窗口及安装程序显示为“`HVIDEO管理后台`”，直接打开云端 `/admin` 页面，不启动本地 License 服务，也不依赖系统浏览器窗口。EXE 依赖 Microsoft Edge WebView2 Runtime；NSIS 安装包检测到缺少 Runtime 时会联网下载并安装，需能访问微软下载服务。

默认地址：`http://60.205.127.117:8080/admin`

单独复制 EXE 时，目标电脑必须已安装 WebView2 Runtime。建议分发安装包；安装包会先确认/安装 Runtime，再安装应用。如需临时切换云端地址，可在启动 EXE 前设置环境变量 `HVIDEO_LICENSE_ADMIN_URL`。云端地址变化后无需重新编译。

构建：

```powershell
cargo tauri build --config tauri.conf.json
```

产物目录：`desktop-admin/target/release/bundle/nsis/`

1.0.1 修正：创建窗口前设置云端地址，移除启动时 JavaScript 跳转的加载时序风险。无效地址、窗口初始化失败显示原生提示框。管理业务仍需要连接云端网络；安装包不包含离线 WebView2 运行库。
