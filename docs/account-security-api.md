# 管理账号密码与登录记录

工程：`D:\HVIDEO\license-server`；新增日期：2026-11-07。

## 修改当前账号密码

`POST /auth/change-password`，必须携带当前账号的 access token：

```json
{"current_password":"原密码","new_password":"新密码"}
```

新密码要求 8～72 UTF-8 字节，不能全为空格或与原密码相同。成功返回 HTTP 200、`{"code":0,"message":"密码修改成功，请重新登录"}`。原密码不正确或新密码不合规则返回 HTTP 400，未登录/过期返回 HTTP 401，同时修改密码导致冲突返回 HTTP 409。仅修改令牌所属账号，不接收目标账号 ID。

密码更新和该账号所有会话撤销位于同一事务；已签发的 access/refresh token 全部失效。后台顶部“修改密码”入口适用于管理员及已登录的其他账号。成功后清理本地凭证并跳转登录页。

## 查询登录记录

`GET /api/admin/login-records`，仅管理员 access token 可访问。代理商返回 HTTP 403，未登录返回 HTTP 401。

| 参数 | 规则 |
| --- | --- |
| `page` | 默认 1，限制 1～1000000 |
| `page_size` | 默认 20，限制 1～100 |
| `username` | 可选，完整账号匹配 |
| `ip` | 可选，完整 IP 匹配 |
| `outcome` | 可选，`success`、`invalid_credentials`、`disabled`；空值查询全部 |

成功返回结构：

```json
{"code":0,"data":{"list":[{"id":"记录UUID","user_id":"账号ID或null","username":"admin","role":"admin","ip":"1.2.3.4","region":"国家 / 省份 / 城市","outcome":"success","user_agent":"浏览器标识","created_at":1794000000}],"total":1,"page":1,"page_size":20}}
```

`created_at` 为服务器收到请求的 UTC Unix 秒数，后台按浏览器本地时区显示。排序为时间降序、UUID 降序；同秒记录不表示严格发生先后。账号不存在与密码错误统一显示“账号或密码错误”；记录不包含密码或令牌。成功登录的会话创建与记录入库使用同一数据库事务，写记录失败时不签发可用会话。失败登录也入库，账号查询/数据库连接等基础设施错误只进入服务日志。

`login_records` 表在服务启动时自动创建，可重复执行。记录与账号、业务数据还原独立保存；还原业务备份不会清空/覆盖登录审计表。启用前的历史登录没有地区数据可补录。

## IP 与地区来源

默认使用 TCP 连接的对端 IP，不信任客户端自报 `X-Forwarded-For`。`LOGIN_TRUSTED_PROXIES` 可填写以逗号分隔的可信反向代理**实际对端 IP**；服务从右向左检查转发链，在第一个非可信节点停止。代理必须覆盖或正确追加转发头，禁止将任意客户端地址加入可信列表。Docker 端口直接映射的部署保持空值；经反向代理部署时须核对实际网络后配置。

默认 `LOGIN_GEO_LOOKUP=true`。公网 IP 通过 HTTPS 请求 `ipwho.is/<IP>?lang=zh-CN` 查询国家/省份/城市，仅发送 IP，超时上限 2 秒，地区结果在登录时保存。地区是 IP 归属地，不代表人员实际位置；内网、保留地址显示“内网/保留地址”，查询失败显示“地区查询失败”，不会阻止登录。设置 `LOGIN_GEO_LOOKUP=false` 可关闭外部查询并显示“未启用地区查询”。两个 Compose 文件与 `.env.example` 已提供对应设置。

## 验证入口

`node scripts/account-security-ui.test.mjs` 验证页面交互与角色隔离。

`scripts/account-security-regression.py` 仅在 `regression-test.py` 创建的隔离数据库/127.0.0.1:18080 测试实例上执行，覆盖真实登录审计、原密码校验、会话失效和审计事务回滚；完成后执行原隔离套件的 `clean` 动作删除容器、测试账号/数据库和文件。
