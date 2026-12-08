# 2026-10-13 磁盘缓存清理核对

实际项目路径：`D:\HVIDEO\license-server`。

已核验该项目 Rust/Tauri target 缓存与保留成品，直接删除被自动审批拒绝（blocked by policy），未执行删除。用户要求制作桌面批处理手动处理；脚本只删固定缓存子目录，保留现有程序、安装包、运行库、源码、配置、锁文件、数据库与授权资料。
未修改程序/API，未重新编译或发布。构建配置/现有程序 SHA-256 保持一致。工程入口 cargo metadata --offline --locked --no-deps 通过。播放器本次涉及真实 debug tool 子项目，未动 APK/ROM 工作区。

完整记录与手动执行日志：`D:\HVIDEO\records\20261013-disk-cleanup`。
桌面批处理：`C:\Users\T14S\Desktop\Safe-D-Drive-Cleanup-20261013.bat`。
第三项等当前 ROM 构建完成后跟进。
