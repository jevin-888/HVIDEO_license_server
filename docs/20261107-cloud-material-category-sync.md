# 设备同步素材分类

2026-11-07，工程 `D:\HVIDEO\license-server`。

现有 POST `/api/device/sync` 的 `playlists[].materials[]` 增加字符串 `category_id` 和 `category_name`。前者取 materials.category_id，后者按 ID 查询 material_categories 当前名称；无分类或字典缺失时返回空字符串。保留原有素材、下载凭证、配额和播放字段，旧播放器忽略新增字段。

播放器 `D:\HVIDEO\Hplayer` 从 3.8.3/2672 开始持久化分类，用真实分类 ID 筛选、当前名称展示。“通用素材”等云端分类独立于磁盘目录，不移动已有文件。现有局域网 GET `/api/v1/materials` 通过 categoryId 筛选，云端分类目录项不可用于文件系统目录重命名或删除。

修改 `src/handlers/device_sync_handlers.rs` 和 `scripts/regression-test.py`；隔离回归覆盖分类 ID、分类名称、字典改名和未分类。正式 Docker 构建 33 项测试通过、5 项既有忽略；隔离 HTTP/MySQL 12 组通过。

线上镜像 `license-server:cloud-material-category-20261107`，ID `sha256:a90c0d88f778eb1a812e907fa0e4ae1100e8931c661f009b9fb890a33f591839`。当前生产源码隔离构建，上线只改本次 handler，保留其他正在维护的功能。备份、旧镜像及部署验证：`60.205.127.117:/opt/license-server/backups/cloud-material-category-20261107`。

线上设备同步返回材料 `fdfeb7da-3067-4ccf-947a-425066eb73c0` 的分类 `d98bb7a63e0411f1b3f100163e36b266` / 通用素材，与数据库一致；健康检查通过。192.168.2.16 已安装播放器 3.8.3 HW81 正式版，设备同步及生产索引查询验证分类正确、重复副本只展示一项。

完整修改与交付证据在 `D:\HVIDEO\Hplayer\records\20261107-cloud-material-categories`。云端隔离测试数据库、用户、容器及文件已清理；本次隔离构建目录已清理，必要记录/脚本保留在备份目录。未操作其他任务先前待清理的目录。
