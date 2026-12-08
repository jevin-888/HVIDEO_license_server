# 歌曲永久下架更新包

日期：2026-10-05。云端源码：`D:\HVIDEO\license-server`；点歌服务器：`D:\HVIDEO\Hvideo_server`。

## 使用方法与 API 合约

在添加更新包中选择“歌曲下架”（`package_type=retirement`），上传一个 XLSX、XLS、CSV 或 UTF-8 TXT 编号表，点击导入后发布。支持 `song_no`、`songNo`、`编号`、`歌曲编号`；没有表头时只允许一列。编号按文本精确匹配，前导零需要在 Excel 中保存为文本。重复编号自动去重。单文件最多 32 MB、100000 个不同编号，公式、空表和非法编号均拒绝；不支持非标准 SXLS。

沿用更新包创建、文件登记、绑定、导入、发布、目录、清单及更新记录 API。云端和点歌端使用相同解析器合约。新增目录能力头 `X-HVideo-Update-Capabilities: song-retirement-v1`；不具备能力的旧客户端从目录和检查接口看不到下架包，直接请求下架清单返回 404。

文件登记、绑定限制单个编号表；导入校验大小和 SHA256，事务更新编号索引和导入状态。发布校验该文件已成功导入且含编号。类型切换会清除旧导入状态。下架包发布后即使改回草稿也不能更改文件、重新导入或修改元数据；修正需新建更新包。

## 点歌端行为

事务删除对应编号的歌曲、可点播索引、搜索索引、歌星关联和文件索引，并持久保存永久下架编号。数据库写入保护覆盖导入、扫描和手工创建；重新导入不会恢复歌曲。已经下架的视频不会因旧包完整性检查被重新下载。

物理视频清理检查绝对路径、视频扩展名、文件身份、链接及共享引用。正在播放或排队的文件延后清理；持久清理记录在每次启动后和每分钟重试。异常路径、文件发生变化、共享占用及删除权限失败会保留文件并记录原因，数据库下架立即生效。未改动远程客户程序、授权或曲库。

## 验证与产物

- 附件 `C:\Users\T14S\Desktop\tsetse.xlsx` 的 `song` 表解析得到 `60000297`，参与本机 MySQL/HTTP 导入发布回归和 Windows HTTP 下载删除回归；附件未复制入源码仓库。
- WSL `cargo test`：18 项通过，2 项外部环境测试默认忽略。另以本机独立 MySQL/MariaDB（127.0.0.1:13316、retirement_test）执行两项忽略测试，附件解析及 HTTP 创建、登记、导入、错误替换保护、发布、旧客户端兼容和发布后不可修改全部通过。
- `node --test scripts/admin-server-tabs.test.mjs` 通过。
- WSL `cargo build --release` 通过；Linux 服务产物：`D:\HVIDEO\license-server\target\release\license-server`。未部署云端。
- Windows 测试和交付程序记录见 `D:\HVIDEO\Hvideo_server\docs\records\20261005-song-retirement.md`。
