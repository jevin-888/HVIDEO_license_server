# App 更新指定多个序列号

日期：2026-11-07。实际工程：`D:\HVIDEO\license-server`；部署目录：`/opt/license-server`。

- “指定序列号”改为可搜索的设备多选列表，支持跨搜索保留勾选、全选搜索结果、清空及移除已选标签。展示已选总数，以及当前型号条件匹配的台数。每次最多选择 1000 台设备。
- 型号与选择的设备构成交集；切换型号不丢弃已选设备，界面明确显示匹配数量。其他三种范围仍按原目标选择。
- 版本列表显示指定设备数量，编辑支持回显多选，同时兼容历史 target_id 中保存的单台 ID 或序列号。
- 新增 app_versions.target_ids JSON 可空列，建表 SQL、启动迁移、Diesel schema 和模型同步。
- POST `/api/admin/versions`、PATCH `/api/admin/versions/{id}` 新增可选 `target_ids` 字符串数组。设备范围会验证列表中每一项、去重并归一为设备 ID；不存在/歧义/空值/错误类型/超过 1000 项均拒绝，整次请求不写入部分结果。
- 单台设备同时保留 target_id，多台时 target_id 为 null；读取旧记录时 target_ids 为 null 则兼容原 target_id。切换到全部设备、代理商或分组时清除 target_ids。
- GET 版本列表与 POST `/api/version/check` 命中响应包含 target_ids。版本检查对列表中的任一设备命中，继续叠加型号、硬件和签名条件；空列表不放宽到全部设备。

验证：`cargo test --offline` 31 passed、0 failed、5 ignored；浏览器回归覆盖多台选择、跨搜索勾选、全选结果、型号交集、旧单台序列号与新多台记录编辑回显、空选校验、切换范围清除设备列表，以及原有上传、键盘和响应式布局。截图位于 `docs/verification/app-version-multiserial-20261107/`，使用模拟业务数据。

本次不涉及播放器 APK。

## 云端发布结果

- 2026-11-07 15:53:13（北京时间）部署完成。镜像：`license-server:app-multiple-serials-20261107`；摘要：`sha256:d1ff3e6980dd22d396e04bc9a61c7b632820b654fae4789b7d9fda42044a7f8c`。
- 云端 release 构建测试：31 passed、0 failed、5 ignored；构建成功。`target_ids` 迁移字段已生效。
- 独立测试库验证真实 APK 上传、四种范围、多个设备同时命中、未选设备排除、型号交集、重复别名去重、空/错误/超限数组原子拒绝、旧单设备配置兼容、切换范围清除列表，全部通过。测试库、测试用户、测试容器和上传文件已清理。
- 切换后公网 `/health`、`/admin` 均 HTTP 200，匿名管理接口仍为 401，容器重启计数 0。下载公网 HTML 后再次执行多序列号浏览器回归，通过。
- 后台入口：`http://60.205.127.117:8080/admin#app-versions`。选择“指定序列号”后可搜索、勾选多台设备，最后保存为草稿并发布。
- 回滚镜像：`license-server:before-app-multiple-serials-20261107`，原摘要 `sha256:2074583b4ace3577bddbd49e545af899520eeb9ba526af37273440da085552e3`。
- 备份：`/opt/license-server/backups/app-multiple-serials-20261107/`，保留数据库、源码归档、构建日志、隔离测试结果、部署记录和回滚材料。云端临时构建工具与测试资源已清理。
