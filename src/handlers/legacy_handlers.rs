// 旧handlers模块 - 授权系统原有功能(从main.rs.backup恢复)
use crate::auth::{extract_token_from_header, JwtUtils};
use crate::db::{
    assign_record_insert, license_issue_record_insert, license_issue_record_latest_by_device,
    token_blacklist_contains, DbConnection, Device, NewDevice, NewUser, User,
};
use crate::models::device::{
    CheckDeviceOwnershipRequest, CheckDeviceOwnershipResponse, CreateDeviceRequest,
    DeviceInfoForAgent, DeviceItemForAdmin, DeviceListAdminResponse, ImportDeviceItem,
    LicenseIssueRecordRequest, RegisterDeviceRequest, UnassignRequest,
};
use crate::models::user::{
    AgentInfo, AgentListResponse, AssignDeviceRequest, CreateRemoteUserRequest, CreateUserRequest,
    LoginRequest, LoginResponse, RefreshTokenRequest, ResetPasswordRequest, UpdateAgentRequest,
};
use actix_web::{web, HttpRequest, HttpResponse, Result};
use bcrypt::{hash, verify, DEFAULT_COST};
use chrono::{TimeZone, Utc};
use diesel::prelude::*;
use serde_json::json;
use std::net::{SocketAddr, TcpStream};
use std::time::Duration;
use uuid::Uuid;

/// 通用鉴权：从请求头取 Token，校验、黑名单检查
pub fn require_auth(
    req: &HttpRequest,
    conn: &mut DbConnection,
) -> Result<crate::auth::Claims, HttpResponse> {
    let token = extract_token_from_header(
        req.headers()
            .get("Authorization")
            .and_then(|h| h.to_str().ok()),
    );
    let token = match token {
        Some(t) => t,
        None => {
            return Err(HttpResponse::Unauthorized().json(json!({
                "code": 401,
                "message": "未登录或 Token 已失效"
            })))
        }
    };
    let claims = match JwtUtils::validate_token(&token) {
        Ok(c) => c,
        Err(_) => {
            return Err(HttpResponse::Unauthorized().json(json!({
                "code": 401,
                "message": "Token 无效或已过期"
            })))
        }
    };
    if let Some(ref jti) = claims.jti {
        if token_blacklist_contains(conn, jti).unwrap_or(true) {
            return Err(HttpResponse::Unauthorized().json(json!({
                "code": 401,
                "message": "Token 已失效（已登出）"
            })));
        }
    }
    if let Err(message) = crate::sessions::validate(conn, &claims) {
        return Err(HttpResponse::Unauthorized().json(json!({"code":401,"message":message})));
    }
    Ok(claims)
}

/// 管理员鉴权：从请求头取 Token，校验、黑名单检查并确保 role == admin
pub fn require_admin(
    req: &HttpRequest,
    conn: &mut DbConnection,
) -> Result<crate::auth::Claims, HttpResponse> {
    let claims = require_auth(req, conn)?;
    if claims.role.trim().to_lowercase().as_str() != "admin" {
        return Err(HttpResponse::Forbidden().json(json!({
            "code": 403,
            "message": "需要管理员权限"
        })));
    }
    Ok(claims)
}

fn remote_port_connected(remote_port: Option<i32>) -> bool {
    let port = match remote_port {
        Some(p) if p > 0 => p as u16,
        _ => return false,
    };
    let addr = SocketAddr::from(([127, 0, 0, 1], port));
    TcpStream::connect_timeout(&addr, Duration::from_millis(120)).is_ok()
}

pub async fn health_check() -> Result<HttpResponse> {
    Ok(HttpResponse::Ok().json(json!({
        "status": "OK",
        "message": "License Server is running"
    })))
}

/// 避免浏览器请求 /favicon.ico 报 404
pub async fn favicon() -> Result<HttpResponse> {
    Ok(HttpResponse::NoContent().finish())
}

/// GET /auth/login：返回登录页，表单提交时 POST JSON 到同路径
pub async fn login_page() -> Result<HttpResponse> {
    let html = r#"<!DOCTYPE html>
<html lang="zh-CN">
<head>
  <meta charset="UTF-8">
  <meta name="viewport" content="width=device-width, initial-scale=1">
  <title>登录 - License 服务</title>
  <style>
    * { box-sizing: border-box; }
    body { font-family: system-ui, sans-serif; margin: 0; min-height: 100vh; display: flex; align-items: center; justify-content: center; background: #f5f5f5; }
    .card { background: #fff; padding: 2rem; border-radius: 8px; box-shadow: 0 2px 8px rgba(0,0,0,.08); width: 100%; max-width: 360px; }
    h1 { margin: 0 0 1.5rem; font-size: 1.25rem; color: #333; }
    label { display: block; margin-bottom: 0.25rem; color: #555; font-size: 0.875rem; }
    input { width: 100%; padding: 0.5rem 0.75rem; margin-bottom: 1rem; border: 1px solid #ddd; border-radius: 4px; font-size: 1rem; }
    button { width: 100%; padding: 0.6rem; background: #2563eb; color: #fff; border: none; border-radius: 4px; font-size: 1rem; cursor: pointer; }
    button:hover { background: #1d4ed8; }
    button:disabled { opacity: 0.7; cursor: not-allowed; }
    #msg { margin-top: 1rem; min-height: 2.5rem; padding: 0.5rem; border-radius: 4px; font-size: 0.875rem; display: none; }
    #msg.err { display: block; background: #fef2f2; color: #b91c1c; }
    #msg.ok { display: block; background: #f0fdf4; color: #166534; word-break: break-all; }
  </style>
</head>
<body>
  <div class="card">
    <h1>登录</h1>
    <form id="f">
      <label>用户名</label>
      <input type="text" name="username" required autocomplete="username" id="username">
      <label>密码</label>
      <input type="password" name="password" required autocomplete="current-password" id="password">
      <button type="submit" id="btn">登录</button>
    </form>
    <div id="msg"></div>
  </div>
  <script>
    document.getElementById('f').addEventListener('submit', async (e) => {
      e.preventDefault();
      var form = e.target;
      var btn = document.getElementById('btn');
      var msg = document.getElementById('msg');
      var username = form.username.value.trim();
      var password = form.password.value;
      if (!username || !password) {
        msg.className = 'err'; msg.style.display = 'block'; msg.textContent = '请输入用户名和密码';
        return;
      }
      msg.className = ''; msg.style.display = 'none'; msg.textContent = '';
      btn.disabled = true;
      btn.textContent = '登录中...';
      try {
        var r = await fetch(window.location.origin + '/auth/login', {
          method: 'POST',
          headers: { 'Content-Type': 'application/json' },
          body: JSON.stringify({ username: username, password: password })
        });
        var text = await r.text();
        var j;
        try { j = text ? JSON.parse(text) : {}; } catch (_) {
          msg.className = 'err'; msg.style.display = 'block';
          msg.textContent = '服务器返回异常 (HTTP ' + r.status + ')';
          btn.disabled = false; btn.textContent = '登录';
          return;
        }
        if (j.code === 0 && j.data && j.data.access_token) {
          var t = j.data.access_token;
          sessionStorage.setItem('token', t);
          localStorage.setItem('token', t);
          // 保存代理商名称（如果有）
          if (j.data.agent_name) {
            localStorage.setItem('agent_name', j.data.agent_name);
          }
          window.location.href = window.location.origin + '/admin';
          return;
        } else {
          msg.className = 'err'; msg.style.display = 'block';
          msg.textContent = j.message || '登录失败';
        }
      } catch (err) {
        msg.className = 'err'; msg.style.display = 'block';
        msg.textContent = '请求失败: ' + (err.message || String(err));
      }
      btn.disabled = false;
      btn.textContent = '登录';
    });
  </script>
</body>
</html>"#;
    Ok(HttpResponse::Ok()
        .content_type("text/html; charset=utf-8")
        .body(html))
}

// 用户认证相关
pub async fn login(
    http_req: HttpRequest,
    pool: web::Data<crate::db::DbPool>,
    req: web::Json<LoginRequest>,
) -> Result<HttpResponse> {
    let attempt = crate::account_security::LoginAttempt::new(&http_req);
    let mut conn = match pool.get() {
        Ok(c) => c,
        Err(e) => {
            eprintln!("[login] 数据库连接失败: {}", e);
            return Ok(HttpResponse::InternalServerError().json(json!({
                "code": 500,
                "message": "服务暂时不可用，请稍后重试"
            })));
        }
    };

    let user = match User::find_by_username(&mut conn, &req.username) {
        Ok(Some(user)) => user,
        Err(e) => {
            log::error!("Login account lookup failed: {e}");
            return Ok(HttpResponse::InternalServerError().json(json!({
                "code": 500,
                "message": "账号查询失败，请稍后重试"
            })));
        }
        Ok(None) => {
            log::warn!("Login rejected: account not found");
            drop(conn);
            attempt
                .record(&pool, &req.username, None, "invalid_credentials")
                .await?;
            return Ok(HttpResponse::BadRequest().json(json!({
                "code": 400,
                "message": "账号或密码错误"
            })));
        }
    };

    if !verify(&req.password, &user.password_hash).unwrap_or(false) {
        log::warn!("Login rejected: password verification failed");
        drop(conn);
        attempt
            .record(&pool, &req.username, Some(&user), "invalid_credentials")
            .await?;
        return Ok(HttpResponse::BadRequest().json(json!({
            "code": 400,
            "message": "账号或密码错误"
        })));
    }

    if user.status != "active" {
        drop(conn);
        attempt
            .record(&pool, &req.username, Some(&user), "disabled")
            .await?;
        return Ok(HttpResponse::BadRequest().json(json!({
            "code": 400,
            "message": "账号已被禁用"
        })));
    }

    drop(conn);
    let (access_token, refresh) = attempt
        .record(&pool, &req.username, Some(&user), "success")
        .await?
        .ok_or_else(|| actix_web::error::ErrorInternalServerError("创建会话失败"))?;
    let expires_sec = crate::auth::access_expiration();
    let refresh_token = Some(refresh);
    let response = LoginResponse {
        access_token,
        refresh_token,
        expires_in: expires_sec,
        agent_id: user.id.clone(),
        agent_name: user.name,
    };

    Ok(HttpResponse::Ok().json(json!({
        "code": 0,
        "message": "success",
        "data": response
    })))
}

pub async fn logout(req: HttpRequest, pool: web::Data<crate::db::DbPool>) -> Result<HttpResponse> {
    let mut conn = pool
        .get()
        .map_err(actix_web::error::ErrorInternalServerError)?;
    let claims = match require_auth(&req, &mut conn) {
        Ok(c) => c,
        Err(r) => return Ok(r),
    };
    crate::sessions::revoke(&mut conn, claims.sid.as_deref().unwrap_or(""))
        .map_err(actix_web::error::ErrorInternalServerError)?;
    Ok(HttpResponse::Ok().json(json!({"code":0,"message":"success"})))
}

/// Refresh tokens are single-use and share the revocable login session.
pub async fn refresh(
    pool: web::Data<crate::db::DbPool>,
    body: web::Json<RefreshTokenRequest>,
) -> Result<HttpResponse> {
    let claims = match JwtUtils::validate_refresh(&body.refresh_token) {
        Ok(c) => c,
        Err(_) => {
            return Ok(
                HttpResponse::Unauthorized().json(json!({"code":401,"message":"刷新令牌无效"}))
            )
        }
    };
    let mut conn = pool
        .get()
        .map_err(actix_web::error::ErrorInternalServerError)?;
    match crate::sessions::rotate(&mut conn, &claims) {
        Ok((access_token, refresh_token)) => Ok(HttpResponse::Ok().json(json!({"code":0,"message":"success",
            "data":{"access_token":access_token,"refresh_token":refresh_token,"expires_in":crate::auth::access_expiration()}}))),
        Err(message) => Ok(HttpResponse::Unauthorized().json(json!({"code":401,"message":message}))),
    }
}

/// GET /api/agent/info：获取当前登录用户信息
pub async fn get_my_info(
    req: HttpRequest,
    conn: web::Data<crate::db::DbPool>,
) -> Result<HttpResponse> {
    let mut conn = conn.get().unwrap();
    let claims = match require_auth(&req, &mut conn) {
        Ok(c) => c,
        Err(r) => return Ok(r),
    };

    match User::find_by_id(&mut conn, &claims.sub) {
        Ok(Some(u)) => Ok(HttpResponse::Ok().json(json!({
            "code": 0,
            "message": "success",
            "data": {
                "id": u.id,
                "username": u.username,
                "name": u.name,
                "contact": u.contact,
                "monthly_quota": u.monthly_quota,
                "used_quota": u.used_quota,
                "allow_remote_access": u.allow_remote_access,
                "player_license_permission": crate::agent_player_permissions::get(&mut conn, &u.id).map_err(actix_web::error::ErrorInternalServerError)?,
                "role": u.role,
                "status": u.status,
                "created_at": u.created_at,
            }
        }))),
        _ => Ok(HttpResponse::NotFound().json(json!({ "code": 404, "message": "账户不存在" }))),
    }
}

// 管理员相关API（均需管理员 Token）
pub async fn create_agent(
    req: HttpRequest,
    conn: web::Data<crate::db::DbPool>,
    body: web::Json<CreateUserRequest>,
) -> Result<HttpResponse> {
    let mut conn = conn.get().unwrap();
    if let Err(r) = require_admin(&req, &mut conn) {
        return Ok(r);
    }
    let mut req = body.into_inner();
    if req.monthly_quota.is_some_and(|v| v < 0) {
        return Err(actix_web::error::ErrorBadRequest("流量限额不能为负数"));
    }
    req.username = req.username.trim().to_string();
    if req.username.is_empty() {
        return Ok(HttpResponse::BadRequest().json(json!({
            "code": 400,
            "message": "用户名不能为空"
        })));
    }
    if req.password.is_empty() {
        return Ok(HttpResponse::BadRequest().json(json!({
            "code": 400,
            "message": "密码不能为空"
        })));
    }

    // 检查用户名是否已存在
    if User::find_by_username(&mut conn, &req.username)
        .unwrap()
        .is_some()
    {
        return Ok(HttpResponse::BadRequest().json(json!({
                "code": 400,
                "message": format!("用户名「{}」已被使用，请换一个未使用的用户名（如 10003、10004）", req.username)
            })));
    }

    // 哈希密码
    let hashed_password = hash(&req.password, DEFAULT_COST).unwrap();

    // 生成ID
    let id = Uuid::new_v4().to_string();
    let now = Utc::now().timestamp();

    let role = if req.role.is_empty() {
        "agent"
    } else {
        req.role.as_str()
    };
    let role = if role == "admin" || role == "agent" {
        role
    } else {
        "agent"
    };
    let new_user = NewUser {
        id: id.clone(),
        username: req.username.clone(),
        password_hash: hashed_password,
        name: req.name.clone(),
        contact: req.contact.clone(),
        monthly_quota: req.monthly_quota,
        allow_remote_access: if req.allow_remote_access { 1 } else { 0 },
        parent_agent_id: None,
        role: role.to_string(),
        status: "active".to_string(),
        created_at: now,
        updated_at: now,
    };

    let user = match User::create(&mut conn, &new_user) {
        Ok(user) => {
            // 如果是代理商，自动创建流量配额记录
            if user.role.trim().to_lowercase() == "agent"
                || user.role.trim().to_lowercase() == "admin"
            {
                use crate::models::material_system::NewAgentTrafficQuota;
                use crate::schema::agent_traffic_quotas;

                let quota_id = Uuid::new_v4().to_string();
                let new_quota = NewAgentTrafficQuota {
                    id: quota_id,
                    agent_id: user.id.clone(),
                    total_quota: user.monthly_quota.unwrap_or(0),
                    used_quota: 0,
                    quota_period: Some("monthly".to_string()),
                    period_start: Some(now),
                    period_end: None,
                    download_enabled: 1,
                    created_at: now,
                    updated_at: now,
                };
                let _ = diesel::insert_into(agent_traffic_quotas::table)
                    .values(&new_quota)
                    .execute(&mut conn);
            }
            user
        }
        Err(_) => {
            return Ok(HttpResponse::InternalServerError().json(json!({
                "code": 500,
                "message": "创建用户失败"
            })));
        }
    };

    Ok(HttpResponse::Ok().json(json!({
        "code": 0,
        "message": "success",
        "data": {
            "id": user.id,
            "username": user.username,
            "name": user.name,
            "role": user.role,
            "status": user.status
        }
    })))
}

/// 将 "终端上报 at 1771752253" 或 "终端上报 at1771752253" 转为可读 "终端上报 2026-02-22 17:34"
fn normalize_remark(remark: Option<&String>) -> Option<String> {
    let s = remark.as_deref().map_or("", |v| v).trim();
    if s.is_empty() {
        return remark.cloned();
    }
    const PREFIX: &str = "终端上报 at";
    if s.starts_with(PREFIX) {
        let rest = s[PREFIX.len()..].trim_start();
        if let Ok(ts) = rest.parse::<i64>() {
            if let Some(dt) = Utc.timestamp_opt(ts, 0).single() {
                return Some(format!("终端上报 {}", dt.format("%Y-%m-%d %H:%M")));
            }
        }
    }
    remark.cloned()
}

pub async fn create_remote_user(
    req: HttpRequest,
    conn: web::Data<crate::db::DbPool>,
    body: web::Json<CreateRemoteUserRequest>,
) -> Result<HttpResponse> {
    let mut conn = conn.get().unwrap();
    let claims = match require_auth(&req, &mut conn) {
        Ok(c) => c,
        Err(r) => return Ok(r),
    };
    if !claims.role.trim().eq_ignore_ascii_case("agent")
        && !claims.role.trim().eq_ignore_ascii_case("admin")
    {
        return Ok(
            HttpResponse::Forbidden().json(json!({"code": 403, "message": "无权创建远程子账号"}))
        );
    }
    let mut req = body.into_inner();
    req.username = req.username.trim().to_string();
    if req.username.is_empty() || req.password.is_empty() {
        return Ok(HttpResponse::BadRequest()
            .json(json!({"code": 400, "message": "用户名和密码不能为空"})));
    }
    if User::find_by_username(&mut conn, &req.username)
        .unwrap_or(None)
        .is_some()
    {
        return Ok(
            HttpResponse::BadRequest().json(json!({"code": 400, "message": "用户名已被使用"}))
        );
    }
    let now = Utc::now().timestamp();
    let remote_user_id = Uuid::new_v4().to_string();
    let new_user = NewUser {
        id: remote_user_id.clone(),
        username: req.username,
        password_hash: hash(&req.password, DEFAULT_COST).unwrap(),
        name: req.name,
        contact: req.contact,
        monthly_quota: None,
        allow_remote_access: 1,
        parent_agent_id: Some(claims.sub.clone()),
        role: "remote".to_string(),
        status: "active".to_string(),
        created_at: now,
        updated_at: now,
    };
    let user = match User::create(&mut conn, &new_user) {
        Ok(u) => u,
        Err(_) => {
            return Ok(HttpResponse::InternalServerError()
                .json(json!({"code": 500, "message": "创建远程子账号失败"})))
        }
    };
    use crate::schema::remote_account_devices;
    for device_id in req.device_ids.into_iter().filter(|s| !s.trim().is_empty()) {
        let _ = diesel::insert_into(remote_account_devices::table)
            .values((
                remote_account_devices::id.eq(Uuid::new_v4().to_string()),
                remote_account_devices::remote_user_id.eq(remote_user_id.clone()),
                remote_account_devices::device_id.eq(device_id),
                remote_account_devices::created_at.eq(now),
            ))
            .execute(&mut conn);
    }
    Ok(HttpResponse::Ok().json(json!({
        "code": 0,
        "message": "success",
        "data": {
            "id": user.id,
            "username": user.username,
            "role": user.role,
            "parent_agent_id": user.parent_agent_id
        }
    })))
}

// 设备注册/心跳（终端上报）：指纹存在则校验并更新 last_seen_at 返回 OK；不存在则入库到 admin 名下
pub async fn register_device(
    conn: web::Data<crate::db::DbPool>,
    body: web::Json<RegisterDeviceRequest>,
) -> Result<HttpResponse> {
    let mut conn = conn.get().unwrap();
    let req = body;
    let now = Utc::now().timestamp();
    let mac_opt = if req.device.mac.is_empty() {
        None
    } else {
        Some(req.device.mac.as_str())
    };
    let license_start = req.device.license_start;
    let license_expiry = req.device.license_expiry;
    let reported_license_content = match req.device.license_content.as_deref() {
        Some(content) => {
            if let Err(error) =
                crate::player_licenses::validate_reported_content(content, &req.device.fingerprint)
            {
                eprintln!(
                    "[device/register] local license validation failed: {:?}",
                    error
                );
                return Ok(HttpResponse::BadRequest().json(json!({
                    "code": 400,
                    "message": "本地授权校验失败，未同步到云端"
                })));
            }
            Some(content)
        }
        None => None,
    };

    if let Ok(Some(existing)) = Device::find_by_fingerprint(&mut conn, &req.device.fingerprint) {
        let _ = Device::update_heartbeat(
            &mut conn,
            &existing.id,
            &req.device.serial,
            Some(req.device.model.as_str()),
            mac_opt,
            now,
        );
        if let Some(content) = reported_license_content {
            if let Err(error) = crate::player_licenses::sync_reported_content(
                &mut conn,
                &req.device.fingerprint,
                content,
                now,
            ) {
                eprintln!("[device/register] local license sync failed: {:?}", error);
                return Ok(HttpResponse::InternalServerError().json(json!({
                    "code": 500,
                    "message": "本地授权云端同步失败"
                })));
            }
        }
        let device_status = if existing.status.trim().to_lowercase().as_str() == "active" {
            "enabled"
        } else {
            "disabled"
        };
        return Ok(HttpResponse::Ok().json(json!({
            "code": 0,
            "message": "ok",
            "data": {
                "device_id": existing.id,
                "serial": existing.serial,
                "status": "registered",
                "device_status": device_status
            }
        })));
    }

    let admin_id = match User::get_first_admin_id(&mut conn) {
        Ok(Some(id)) => id,
        _ => {
            return Ok(HttpResponse::InternalServerError().json(json!({
                "code": 500,
                "message": "无管理员账号，无法自动入库设备"
            })))
        }
    };

    let id = Uuid::new_v4().to_string();
    let new_device = NewDevice {
        id: id.clone(),
        serial: req.device.serial.clone(),
        fingerprint: req.device.fingerprint.clone(),
        model: Some(req.device.model.clone()),
        source: "terminal".to_string(),
        agent_id: Some(admin_id),
        bound_at: None,
        remark: Some(
            Utc.timestamp_opt(req.export_time, 0)
                .single()
                .map(|dt: chrono::DateTime<Utc>| {
                    format!("终端上报 {}", dt.format("%Y-%m-%d %H:%M"))
                })
                .unwrap_or_else(|| format!("终端上报 at {}", req.export_time)),
        ),
        created_at: now,
        updated_at: now,
        mac: if req.device.mac.is_empty() {
            None
        } else {
            Some(req.device.mac.clone())
        },
        last_seen_at: Some(now),
        license_start,
        license_expiry,
        status: "inactive".to_string(), // 新设备入库为禁用，由管理员在后台启用
        is_online: 1,                   // 刚上报视为在线
        lan_ip: None,
        web_port: None,
        device_name: None,
        remote_port: None,
        remote_url: None,
    };

    let device = match Device::create(&mut conn, &new_device) {
        Ok(d) => d,
        Err(e) => {
            eprintln!("[device/register] Device::create error: {:?}", e);
            return Ok(HttpResponse::InternalServerError().json(json!({
                "code": 500,
                "message": "注册设备失败"
            })));
        }
    };

    if let Some(content) = reported_license_content {
        if let Err(error) = crate::player_licenses::sync_reported_content(
            &mut conn,
            &req.device.fingerprint,
            content,
            now,
        ) {
            eprintln!("[device/register] local license sync failed: {:?}", error);
            return Ok(HttpResponse::InternalServerError().json(json!({
                "code": 500,
                "message": "本地授权云端同步失败"
            })));
        }
    }

    Ok(HttpResponse::Ok().json(json!({
        "code": 0,
        "message": "ok",
        "data": {
            "device_id": device.id,
            "serial": device.serial,
            "status": "registered",
            "device_status": "disabled"
        }
    })))
}

// 获取代理商名下设备列表（分页、serial 模糊、fingerprint 精确）
pub async fn get_agent_devices(
    req: HttpRequest,
    conn: web::Data<crate::db::DbPool>,
    query: web::Query<std::collections::HashMap<String, String>>,
) -> Result<HttpResponse> {
    let token = extract_token_from_header(
        req.headers()
            .get("Authorization")
            .and_then(|h| h.to_str().ok()),
    );
    let token = match token {
        Some(t) => t,
        None => {
            return Ok(HttpResponse::Unauthorized().json(json!({
                "code": 401,
                "message": "未登录或Token已失效"
            })))
        }
    };
    let claims = match JwtUtils::validate_token(&token) {
        Ok(c) => c,
        Err(_) => {
            return Ok(HttpResponse::Unauthorized().json(json!({
                "code": 401,
                "message": "Token无效或已过期"
            })))
        }
    };
    let mut c = conn.get().unwrap();
    if let Some(ref jti) = claims.jti {
        if token_blacklist_contains(&mut c, jti).unwrap_or(false) {
            return Ok(HttpResponse::Unauthorized().json(json!({
                "code": 401,
                "message": "Token已失效（已登出）"
            })));
        }
    }
    let page = query.get("page").and_then(|s| s.parse().ok()).unwrap_or(1);
    let page_size = query
        .get("page_size")
        .and_then(|s| s.parse().ok())
        .unwrap_or(20);
    let serial = query.get("serial").map(String::as_str);
    let fingerprint = query.get("fingerprint").map(String::as_str);
    let (devices, total) = if claims.role.trim().eq_ignore_ascii_case("remote") {
        match Device::list_by_remote_user_id(
            &mut c,
            &claims.sub,
            page,
            page_size,
            serial,
            fingerprint,
        ) {
            Ok(x) => x,
            Err(_) => {
                return Ok(HttpResponse::InternalServerError().json(json!({
                    "code": 500,
                    "message": "获取设备列表失败"
                })))
            }
        }
    } else {
        match Device::list_by_agent_id(&mut c, &claims.sub, page, page_size, serial, fingerprint) {
            Ok(x) => x,
            Err(_) => {
                return Ok(HttpResponse::InternalServerError().json(json!({
                    "code": 500,
                    "message": "获取设备列表失败"
                })))
            }
        }
    };
    let device_ids: Vec<String> = devices.iter().map(|d| d.id.clone()).collect();
    let mut group_map = std::collections::HashMap::new();
    let mut group_id_map = std::collections::HashMap::new();

    use crate::schema::{device_group_relations, merchant_groups};
    let relations: Vec<(String, String, String)> = device_group_relations::table
        .inner_join(merchant_groups::table)
        .filter(device_group_relations::device_id.eq_any(&device_ids))
        .select((
            device_group_relations::device_id,
            merchant_groups::id,
            merchant_groups::group_name,
        ))
        .load::<(String, String, String)>(&mut c)
        .unwrap_or_default();

    for (did, gid, gname) in relations {
        group_id_map.insert(did.clone(), gid);
        group_map.insert(did, gname);
    }

    let list: Vec<DeviceInfoForAgent> = devices
        .into_iter()
        .map(|d| {
            let gid = group_id_map.get(&d.id).cloned();
            let gname = group_map.get(&d.id).cloned();
            let remote_online = d.is_online != 0;
            let remote_connected = remote_online;
            DeviceInfoForAgent {
                device_id: d.id.clone(),
                serial: d.serial,
                fingerprint: d.fingerprint,
                model: d.model,
                mac: d.mac,
                bound_at: d.bound_at.map(|t| {
                    chrono::DateTime::from_timestamp(t, 0)
                        .map(|dt| dt.naive_utc().to_string())
                        .unwrap_or_default()
                }),
                license_start: d.license_start.map(|t| {
                    chrono::DateTime::from_timestamp(t, 0)
                        .map(|dt| dt.naive_utc().to_string())
                        .unwrap_or_default()
                }),
                license_expiry: d.license_expiry.map(|t| {
                    chrono::DateTime::from_timestamp(t, 0)
                        .map(|dt| dt.naive_utc().to_string())
                        .unwrap_or_default()
                }),
                last_seen_at: d.last_seen_at.map(|t| {
                    chrono::DateTime::from_timestamp(t, 0)
                        .map(|dt| dt.naive_utc().to_string())
                        .unwrap_or_default()
                }),
                status: d.status,
                is_online: d.is_online,
                lan_ip: d.lan_ip,
                web_port: d.web_port,
                device_name: d.device_name,
                remote_port: d.remote_port,
                remote_url: d.remote_url,
                remote_online,
                remote_connected,
                remark: normalize_remark(d.remark.as_ref()),
                group_id: gid,
                group_name: gname,
            }
        })
        .collect();
    Ok(HttpResponse::Ok().json(json!({
        "code": 0,
        "message": "success",
        "data": { "list": list, "total": total }
    })))
}

/// GET /api/agent/device/check：Query 参数 serial 或 fingerprint
pub async fn check_device_ownership_get(
    req: HttpRequest,
    conn: web::Data<crate::db::DbPool>,
    query: web::Query<std::collections::HashMap<String, String>>,
) -> Result<HttpResponse> {
    let token = extract_token_from_header(
        req.headers()
            .get("Authorization")
            .and_then(|h| h.to_str().ok()),
    );
    let token = match token {
        Some(t) => t,
        None => {
            return Ok(HttpResponse::Unauthorized().json(json!({
                "code": 401,
                "message": "未登录或Token已失效"
            })))
        }
    };
    let claims = match JwtUtils::validate_token(&token) {
        Ok(c) => c,
        Err(_) => {
            return Ok(HttpResponse::Unauthorized().json(json!({
                "code": 401,
                "message": "Token无效或已过期"
            })))
        }
    };
    let mut c = conn.get().unwrap();
    if let Some(ref jti) = claims.jti {
        if token_blacklist_contains(&mut c, jti).unwrap_or(false) {
            return Ok(HttpResponse::Unauthorized().json(json!({
                "code": 401,
                "message": "Token已失效（已登出）"
            })));
        }
    }
    let serial = query.get("serial").map(String::as_str);
    let fingerprint = query.get("fingerprint").map(String::as_str);
    let device = if let Some(s) = serial {
        match Device::find_by_serial(&mut c, s) {
            Ok(opt) => opt.map(|d| (d, "serial")),
            Err(_) => {
                return Ok(HttpResponse::InternalServerError()
                    .json(json!({ "code": 500, "message": "查询失败" })))
            }
        }
    } else if let Some(f) = fingerprint {
        match Device::find_by_fingerprint(&mut c, f) {
            Ok(opt) => opt.map(|d| (d, "fingerprint")),
            Err(_) => {
                return Ok(HttpResponse::InternalServerError()
                    .json(json!({ "code": 500, "message": "查询失败" })))
            }
        }
    } else {
        None
    };
    let response = if let Some((d, _)) = device {
        let belongs = d.agent_id.as_ref() == Some(&claims.sub);
        let device_info = if belongs {
            let remote_online = d.is_online != 0;
            let remote_connected = remote_online;
            Some(DeviceInfoForAgent {
                device_id: d.id,
                serial: d.serial,
                fingerprint: d.fingerprint,
                model: d.model,
                mac: d.mac,
                bound_at: d.bound_at.map(|t| {
                    chrono::DateTime::from_timestamp(t, 0)
                        .map(|dt| dt.naive_utc().to_string())
                        .unwrap_or_default()
                }),
                license_start: d.license_start.map(|t| {
                    chrono::DateTime::from_timestamp(t, 0)
                        .map(|dt| dt.naive_utc().to_string())
                        .unwrap_or_default()
                }),
                license_expiry: d.license_expiry.map(|t| {
                    chrono::DateTime::from_timestamp(t, 0)
                        .map(|dt| dt.naive_utc().to_string())
                        .unwrap_or_default()
                }),
                last_seen_at: d.last_seen_at.map(|t| {
                    chrono::DateTime::from_timestamp(t, 0)
                        .map(|dt| dt.naive_utc().to_string())
                        .unwrap_or_default()
                }),
                status: d.status.clone(),
                is_online: d.is_online,
                lan_ip: d.lan_ip,
                web_port: d.web_port,
                device_name: d.device_name,
                remote_port: d.remote_port,
                remote_url: d.remote_url,
                remote_online,
                remote_connected,
                remark: normalize_remark(d.remark.as_ref()),
                group_id: None,
                group_name: None,
            })
        } else {
            None
        };
        CheckDeviceOwnershipResponse {
            belongs,
            device: device_info,
        }
    } else {
        CheckDeviceOwnershipResponse {
            belongs: false,
            device: None,
        }
    };
    Ok(HttpResponse::Ok().json(json!({
        "code": 0,
        "message": "success",
        "data": response
    })))
}

// 设备归属校验（POST Body）
pub async fn check_device_ownership(
    req: HttpRequest,
    conn: web::Data<crate::db::DbPool>,
    check_req: web::Json<CheckDeviceOwnershipRequest>,
) -> Result<HttpResponse> {
    let token = extract_token_from_header(
        req.headers()
            .get("Authorization")
            .and_then(|h| h.to_str().ok()),
    );
    let token = match token {
        Some(t) => t,
        None => {
            return Ok(HttpResponse::Unauthorized().json(json!({
                "code": 401,
                "message": "未登录或Token已失效"
            })))
        }
    };
    let claims = match JwtUtils::validate_token(&token) {
        Ok(c) => c,
        Err(_) => {
            return Ok(HttpResponse::Unauthorized().json(json!({
                "code": 401,
                "message": "Token无效或已过期"
            })))
        }
    };
    let mut conn = conn.get().unwrap();
    if let Some(ref jti) = claims.jti {
        if token_blacklist_contains(&mut conn, jti).unwrap_or(false) {
            return Ok(HttpResponse::Unauthorized().json(json!({
                "code": 401,
                "message": "Token已失效（已登出）"
            })));
        }
    }
    let device = if let Some(serial) = &check_req.serial {
        match Device::find_by_serial(&mut conn, serial) {
            Ok(opt) => opt.map(|d| (d, "serial")),
            Err(_) => {
                return Ok(HttpResponse::InternalServerError()
                    .json(json!({ "code": 500, "message": "查询失败" })))
            }
        }
    } else if let Some(fingerprint) = &check_req.fingerprint {
        match Device::find_by_fingerprint(&mut conn, fingerprint) {
            Ok(opt) => opt.map(|d| (d, "fingerprint")),
            Err(_) => {
                return Ok(HttpResponse::InternalServerError()
                    .json(json!({ "code": 500, "message": "查询失败" })))
            }
        }
    } else {
        None
    };

    let response = if let Some((d, _)) = device {
        // 检查设备是否属于当前代理商
        let belongs = d.agent_id.as_ref() == Some(&claims.sub);

        let device_info = if belongs {
            let remote_online = d.is_online != 0;
            let remote_connected = remote_online;
            Some(DeviceInfoForAgent {
                device_id: d.id,
                serial: d.serial,
                fingerprint: d.fingerprint,
                model: d.model,
                mac: d.mac,
                bound_at: d.bound_at.map(|t| {
                    chrono::DateTime::from_timestamp(t, 0)
                        .map(|dt| dt.naive_utc().to_string())
                        .unwrap_or_default()
                }),
                license_start: d.license_start.map(|t| {
                    chrono::DateTime::from_timestamp(t, 0)
                        .map(|dt| dt.naive_utc().to_string())
                        .unwrap_or_default()
                }),
                license_expiry: d.license_expiry.map(|t| {
                    chrono::DateTime::from_timestamp(t, 0)
                        .map(|dt| dt.naive_utc().to_string())
                        .unwrap_or_default()
                }),
                last_seen_at: d.last_seen_at.map(|t| {
                    chrono::DateTime::from_timestamp(t, 0)
                        .map(|dt| dt.naive_utc().to_string())
                        .unwrap_or_default()
                }),
                status: d.status.clone(),
                is_online: d.is_online,
                lan_ip: d.lan_ip,
                web_port: d.web_port,
                device_name: d.device_name,
                remote_port: d.remote_port,
                remote_url: d.remote_url,
                remote_online,
                remote_connected,
                remark: normalize_remark(d.remark.as_ref()),
                group_id: None,
                group_name: None,
            })
        } else {
            None
        };

        CheckDeviceOwnershipResponse {
            belongs,
            device: device_info,
        }
    } else {
        CheckDeviceOwnershipResponse {
            belongs: false,
            device: None,
        }
    };

    Ok(HttpResponse::Ok().json(json!({
        "code": 0,
        "message": "success",
        "data": response
    })))
}

// ---------- 管理员：设备 ----------
pub async fn create_device(
    req: HttpRequest,
    conn: web::Data<crate::db::DbPool>,
    body: web::Json<CreateDeviceRequest>,
) -> Result<HttpResponse> {
    let mut conn = conn.get().unwrap();
    if let Err(r) = require_admin(&req, &mut conn) {
        return Ok(r);
    }
    let r = body;

    if Device::find_by_fingerprint(&mut conn, &r.fingerprint)
        .unwrap()
        .is_some()
    {
        return Ok(HttpResponse::BadRequest().json(json!({
            "code": 400,
            "message": "设备指纹已存在"
        })));
    }
    let id = Uuid::new_v4().to_string();
    let now = Utc::now().timestamp();
    let new_device = NewDevice {
        id,
        serial: r.serial.clone(),
        fingerprint: r.fingerprint.clone(),
        model: r.model.clone(),
        source: "manual".to_string(),
        agent_id: None,
        bound_at: None,
        remark: r.remark.clone(),
        created_at: now,
        updated_at: now,
        mac: None,
        last_seen_at: None,
        license_start: None,
        license_expiry: None,
        status: "active".to_string(),
        is_online: 0,
        lan_ip: None,
        web_port: None,
        device_name: None,
        remote_port: None,
        remote_url: None,
    };
    let device = match Device::create(&mut conn, &new_device) {
        Ok(d) => d,
        Err(_) => {
            return Ok(HttpResponse::InternalServerError()
                .json(json!({ "code": 500, "message": "创建设备失败" })))
        }
    };
    Ok(HttpResponse::Ok().json(json!({
        "code": 0,
        "message": "success",
        "data": { "id": device.id, "serial": device.serial }
    })))
}

pub async fn import_devices(
    req: HttpRequest,
    conn: web::Data<crate::db::DbPool>,
    body: web::Json<Vec<ImportDeviceItem>>,
) -> Result<HttpResponse> {
    let mut conn = conn.get().unwrap();
    if let Err(r) = require_admin(&req, &mut conn) {
        return Ok(r);
    }
    let items = body.into_inner();
    let now = Utc::now().timestamp();
    let mut created = 0u32;
    let mut updated = 0u32;
    for r in items {
        if let Ok(Some(existing)) = Device::find_by_fingerprint(&mut conn, &r.fingerprint) {
            let _ =
                Device::update_info(&mut conn, &existing.id, &r.serial, r.model.as_deref(), now);
            updated += 1;
        } else if Device::find_by_serial(&mut conn, &r.serial)
            .unwrap()
            .is_none()
        {
            let id = Uuid::new_v4().to_string();
            let new_device = NewDevice {
                id,
                serial: r.serial,
                fingerprint: r.fingerprint,
                model: r.model,
                source: "import".to_string(),
                agent_id: None,
                bound_at: None,
                remark: r.remark,
                created_at: now,
                updated_at: now,
                mac: None,
                last_seen_at: None,
                license_start: None,
                license_expiry: None,
                status: "active".to_string(),
                is_online: 0,
                lan_ip: None,
                web_port: None,
                device_name: None,
                remote_port: None,
                remote_url: None,
            };
            let _ = Device::create(&mut conn, &new_device);
            created += 1;
        }
    }
    Ok(HttpResponse::Ok().json(json!({
        "code": 0,
        "message": "success",
        "data": { "created": created, "updated": updated }
    })))
}

pub async fn list_devices(
    req: HttpRequest,
    conn: web::Data<crate::db::DbPool>,
    query: web::Query<std::collections::HashMap<String, String>>,
) -> Result<HttpResponse> {
    let mut conn = conn.get().unwrap();
    if let Err(r) = require_admin(&req, &mut conn) {
        return Ok(r);
    }
    let page = query.get("page").and_then(|s| s.parse().ok()).unwrap_or(1);
    let page_size = query
        .get("page_size")
        .and_then(|s| s.parse().ok())
        .unwrap_or(20);
    let agent_id = query.get("agent_id").cloned();
    let serial = query.get("serial").map(String::as_str);
    let fingerprint = query.get("fingerprint").map(String::as_str);

    let now = Utc::now().timestamp();
    let online_threshold = now - 35 * 60; // 终端 30 分钟上报一次，超时置为离线
    let _ = Device::set_offline_stale(&mut conn, online_threshold);

    let (devices, total) =
        match Device::list_devices(&mut conn, page, page_size, agent_id, serial, fingerprint) {
            Ok(x) => x,
            Err(e) => {
                eprintln!("[admin/devices] list_devices error: {:?}", e);
                return Ok(HttpResponse::InternalServerError()
                    .json(json!({ "code": 500, "message": "查询失败" })));
            }
        };

    let agent_ids: std::collections::HashSet<_> =
        devices.iter().filter_map(|d| d.agent_id.clone()).collect();
    let mut name_map = std::collections::HashMap::new();
    for id in agent_ids {
        if let Ok(Some(u)) = User::find_by_id(&mut conn, &id) {
            name_map.insert(id, u.name.unwrap_or_else(|| u.username.clone()));
        }
    }

    let device_ids: Vec<String> = devices.iter().map(|d| d.id.clone()).collect();
    let mut group_map = std::collections::HashMap::new();
    let mut group_id_map = std::collections::HashMap::new();

    use crate::schema::{device_group_relations, merchant_groups};
    let relations: Vec<(String, String, String)> = device_group_relations::table
        .inner_join(merchant_groups::table)
        .filter(device_group_relations::device_id.eq_any(&device_ids))
        .select((
            device_group_relations::device_id,
            merchant_groups::id,
            merchant_groups::group_name,
        ))
        .load::<(String, String, String)>(&mut conn)
        .unwrap_or_default();

    for (did, gid, gname) in relations {
        group_id_map.insert(did.clone(), gid);
        group_map.insert(did, gname);
    }

    let list: Vec<DeviceItemForAdmin> = devices
        .into_iter()
        .map(|d| {
            let online = d.is_online != 0;
            let gid = group_id_map.get(&d.id).cloned();
            let gname = group_map.get(&d.id).cloned();
            let remote_connected = remote_port_connected(d.remote_port);
            DeviceItemForAdmin {
                id: d.id.clone(),
                serial: d.serial,
                fingerprint: d.fingerprint,
                model: d.model,
                source: d.source,
                agent_id: d.agent_id.clone(),
                agent_name: d.agent_id.as_ref().and_then(|id| name_map.get(id).cloned()),
                bound_at: d.bound_at,
                remark: normalize_remark(d.remark.as_ref()),
                created_at: d.created_at,
                updated_at: d.updated_at,
                mac: d.mac,
                last_seen_at: d.last_seen_at,
                license_start: d.license_start,
                license_expiry: d.license_expiry,
                lan_ip: d.lan_ip,
                web_port: d.web_port,
                device_name: d.device_name,
                remote_port: d.remote_port,
                remote_url: d.remote_url,
                remote_connected,
                online,
                device_status: d.status,
                group_id: gid,
                group_name: gname,
            }
        })
        .collect();

    let resp = DeviceListAdminResponse { list, total };
    Ok(HttpResponse::Ok().json(json!({
        "code": 0,
        "message": "success",
        "data": resp
    })))
}

pub async fn assign_devices(
    req: HttpRequest,
    conn: web::Data<crate::db::DbPool>,
    body: web::Json<AssignDeviceRequest>,
) -> Result<HttpResponse> {
    let mut conn = conn.get().unwrap();
    let admin_claims = match require_admin(&req, &mut conn) {
        Ok(c) => c,
        Err(r) => return Ok(r),
    };
    let r = body.into_inner();
    if User::find_by_id(&mut conn, &r.agent_id).unwrap().is_none() {
        return Ok(HttpResponse::BadRequest().json(json!({
            "code": 400,
            "message": "代理商不存在"
        })));
    }
    let now = Utc::now().timestamp();
    let mut device_ids = r.device_ids.unwrap_or_default();
    if let Some(serials) = r.serials {
        for serial in serials {
            if let Ok(Some(d)) = Device::find_by_serial(&mut conn, &serial) {
                device_ids.push(d.id);
            }
        }
    }
    for did in &device_ids {
        let _ = Device::assign_to_agent(&mut conn, did, &r.agent_id, now);
        let _ = assign_record_insert(
            &mut conn,
            &Uuid::new_v4().to_string(),
            did,
            &r.agent_id,
            now,
            Some(&admin_claims.sub),
        );
    }
    Ok(HttpResponse::Ok().json(json!({
        "code": 0,
        "message": "success",
        "data": { "assigned": device_ids.len() }
    })))
}

pub async fn unassign_devices(
    req: HttpRequest,
    conn: web::Data<crate::db::DbPool>,
    body: web::Json<UnassignRequest>,
) -> Result<HttpResponse> {
    let mut conn = conn.get().unwrap();
    if let Err(r) = require_admin(&req, &mut conn) {
        return Ok(r);
    }
    let r = body.into_inner();
    let now = Utc::now().timestamp();
    let mut device_ids = r.device_ids.unwrap_or_default();
    if let Some(serials) = r.serials {
        for serial in serials {
            if let Ok(Some(d)) = Device::find_by_serial(&mut conn, &serial) {
                device_ids.push(d.id);
            }
        }
    }
    for did in &device_ids {
        let _ = Device::unassign(&mut conn, did, now);
    }
    Ok(HttpResponse::Ok().json(json!({
        "code": 0,
        "message": "success",
        "data": { "unassigned": device_ids.len() }
    })))
}

// ---------- 管理员：用户 ----------
pub async fn list_agents(
    req: HttpRequest,
    conn: web::Data<crate::db::DbPool>,
    query: web::Query<std::collections::HashMap<String, String>>,
) -> Result<HttpResponse> {
    let mut conn = conn.get().unwrap();
    if let Err(r) = require_admin(&req, &mut conn) {
        return Ok(r);
    }
    let page = query.get("page").and_then(|s| s.parse().ok()).unwrap_or(1);
    let page_size = query
        .get("page_size")
        .and_then(|s| s.parse().ok())
        .unwrap_or(20);
    let search = query.get("search").map(String::as_str);

    let (users, total) = match User::list_agents(&mut conn, page, page_size, search) {
        Ok(x) => x,
        Err(_) => {
            return Ok(HttpResponse::InternalServerError()
                .json(json!({ "code": 500, "message": "查询失败" })))
        }
    };

    let list: Vec<AgentInfo> = users
        .into_iter()
        .map(|u| {
            Ok(AgentInfo {
                player_license_permission: crate::agent_player_permissions::get(&mut conn, &u.id)?,
                id: u.id,
                username: u.username,
                name: u.name,
                contact: u.contact,
                monthly_quota: u.monthly_quota,
                used_quota: u.used_quota,
                allow_remote_access: u.allow_remote_access,
                parent_agent_id: u.parent_agent_id,
                role: u.role,
                status: u.status,
                created_at: u.created_at,
                updated_at: u.updated_at,
            })
        })
        .collect::<std::result::Result<Vec<_>, diesel::result::Error>>()
        .map_err(actix_web::error::ErrorInternalServerError)?;
    let resp = AgentListResponse { list, total };
    Ok(HttpResponse::Ok().json(json!({
        "code": 0,
        "message": "success",
        "data": resp
    })))
}

pub async fn update_agent(
    req: HttpRequest,
    path: web::Path<String>,
    conn: web::Data<crate::db::DbPool>,
    body: web::Json<UpdateAgentRequest>,
) -> Result<HttpResponse> {
    if body.monthly_quota.is_some_and(|v| v < 0) {
        return Err(actix_web::error::ErrorBadRequest("流量限额不能为负数"));
    }
    let mut conn = conn.get().unwrap();
    if let Err(r) = require_admin(&req, &mut conn) {
        return Ok(r);
    }
    let id = path.into_inner();

    // 检查用户是否存在
    let user = match User::find_by_id(&mut conn, &id) {
        Ok(Some(u)) => u,
        _ => {
            return Ok(
                HttpResponse::NotFound().json(json!({ "code": 404, "message": "用户不存在" }))
            );
        }
    };

    if body.player_license_permission.is_some() && user.role != "agent" {
        return Ok(HttpResponse::BadRequest()
            .json(json!({"code":400,"message":"仅可为代理商分配播放器授权权限"})));
    }
    let now = Utc::now().timestamp();

    // 更新状态
    if let Some(status) = &body.status {
        if status != "active" && status != "inactive" {
            return Ok(HttpResponse::BadRequest().json(json!({
                "code": 400,
                "message": "status 须为 active 或 inactive"
            })));
        }
        if let Err(_) = User::update_status(&mut conn, &id, status, now) {
            return Ok(
                HttpResponse::NotFound().json(json!({ "code": 404, "message": "用户不存在" }))
            );
        }
    }

    // 更新名称、联系方式、流量配额
    let name = body.name.clone().or(user.name.clone());
    let contact = body.contact.clone().or(user.contact.clone());
    let monthly_quota = body.monthly_quota.or(user.monthly_quota);
    let allow_remote_access = body
        .allow_remote_access
        .map(|v| if v { 1 } else { 0 })
        .unwrap_or(user.allow_remote_access);

    let permission_update = body
        .player_license_permission
        .as_ref()
        .map(|permission| crate::agent_player_permissions::save(&mut conn, &id, permission, now));
    if permission_update.as_ref().is_some_and(Result::is_err)
        || User::update_info(
            &mut conn,
            &id,
            name.as_deref(),
            contact.as_deref(),
            monthly_quota,
            allow_remote_access,
            now,
        )
        .is_err()
    {
        return Ok(
            HttpResponse::InternalServerError().json(json!({ "code": 500, "message": "更新失败" }))
        );
    }

    // 同步更新流量配额表
    if let Some(q) = monthly_quota {
        use crate::schema::agent_traffic_quotas;
        let _ = diesel::update(
            agent_traffic_quotas::table.filter(agent_traffic_quotas::agent_id.eq(&id)),
        )
        .set(agent_traffic_quotas::total_quota.eq(q))
        .execute(&mut conn);
    }

    Ok(HttpResponse::Ok().json(json!({
        "code": 0,
        "message": "success"
    })))
}

pub async fn reset_agent_password(
    req: HttpRequest,
    path: web::Path<String>,
    conn: web::Data<crate::db::DbPool>,
    body: web::Json<ResetPasswordRequest>,
) -> Result<HttpResponse> {
    let mut conn = conn.get().unwrap();
    if let Err(r) = require_admin(&req, &mut conn) {
        return Ok(r);
    }
    let id = path.into_inner();
    if User::find_by_id(&mut conn, &id).unwrap().is_none() {
        return Ok(HttpResponse::NotFound().json(json!({
            "code": 404,
            "message": "用户不存在"
        })));
    }
    let hashed = match hash(&body.password, DEFAULT_COST) {
        Ok(h) => h,
        Err(_) => {
            return Ok(HttpResponse::InternalServerError()
                .json(json!({ "code": 500, "message": "密码加密失败" })))
        }
    };
    let now = Utc::now().timestamp();
    if let Err(_) = User::update_password(&mut conn, &id, &hashed, now) {
        return Ok(
            HttpResponse::InternalServerError().json(json!({ "code": 500, "message": "更新失败" }))
        );
    }
    Ok(HttpResponse::Ok().json(json!({
        "code": 0,
        "message": "success"
    })))
}

/// DELETE /api/admin/agent/{id}：删除代理商（不允许删除管理员；删除前会先取消其名下设备分配）
pub async fn delete_agent(
    req: HttpRequest,
    path: web::Path<String>,
    conn: web::Data<crate::db::DbPool>,
) -> Result<HttpResponse> {
    let mut conn = conn.get().unwrap();
    if let Err(r) = require_admin(&req, &mut conn) {
        return Ok(r);
    }
    let id = path.into_inner();
    let user = match User::find_by_id(&mut conn, &id) {
        Ok(Some(u)) => u,
        Ok(None) => {
            return Ok(
                HttpResponse::NotFound().json(json!({ "code": 404, "message": "用户不存在" }))
            )
        }
        Err(_) => {
            return Ok(HttpResponse::InternalServerError()
                .json(json!({ "code": 500, "message": "查询失败" })))
        }
    };
    if user.role.trim().to_lowercase().as_str() == "admin" {
        return Ok(HttpResponse::BadRequest().json(json!({
            "code": 400,
            "message": "不允许删除管理员账号"
        })));
    }
    let now = Utc::now().timestamp();
    let _ = Device::unassign_all_by_agent_id(&mut conn, &id, now);
    match User::delete_by_id(&mut conn, &id) {
        Ok(_) => Ok(HttpResponse::Ok().json(json!({ "code": 0, "message": "success" }))),
        Err(_) => {
            Ok(HttpResponse::InternalServerError()
                .json(json!({ "code": 500, "message": "删除失败" })))
        }
    }
}

/// DELETE /api/admin/device/{id}：删除设备
pub async fn delete_device(
    req: HttpRequest,
    path: web::Path<String>,
    conn: web::Data<crate::db::DbPool>,
) -> Result<HttpResponse> {
    let mut conn = conn.get().unwrap();
    if let Err(r) = require_admin(&req, &mut conn) {
        return Ok(r);
    }
    let id = path.into_inner();
    match Device::delete_by_id(&mut conn, &id) {
        Ok(0) => Ok(HttpResponse::NotFound().json(json!({ "code": 404, "message": "设备不存在" }))),
        Ok(_) => Ok(HttpResponse::Ok().json(json!({ "code": 0, "message": "success" }))),
        Err(_) => {
            Ok(HttpResponse::InternalServerError()
                .json(json!({ "code": 500, "message": "删除失败" })))
        }
    }
}

/// GET /api/admin/backup：云端留存后下载应用数据备份（SQL 文件）
pub async fn backup_db(
    req: HttpRequest,
    conn: web::Data<crate::db::DbPool>,
) -> Result<HttpResponse> {
    let mut conn = conn.get().unwrap();
    if let Err(r) = require_admin(&req, &mut conn) {
        return Ok(r);
    }
    let (record, sql) = match crate::backups::snapshot(&mut conn, "download") {
        Ok(s) => s,
        Err(e) => {
            return Ok(HttpResponse::InternalServerError().json(json!({
                "code": 500,
                "message": format!("导出失败: {}", e)
            })))
        }
    };
    Ok(crate::backups::download_response(sql, &record.id))
}

/// POST /api/admin/restore：上传 SQL 文件还原（body 为原始 SQL 文本，最大 10MB）
pub async fn restore_db(
    req: HttpRequest,
    conn: web::Data<crate::db::DbPool>,
    body: web::Bytes,
) -> Result<HttpResponse> {
    let mut conn = conn.get().unwrap();
    if let Err(r) = require_admin(&req, &mut conn) {
        return Ok(r);
    }
    if body.len() > crate::backups::MAX_BYTES {
        return Ok(HttpResponse::BadRequest().json(json!({
            "code": 400,
            "message": "备份文件过大（最大 10MB）"
        })));
    }
    let sql = match std::str::from_utf8(&body) {
        Ok(s) => s,
        Err(_) => {
            return Ok(HttpResponse::BadRequest().json(json!({
                "code": 400,
                "message": "请上传 UTF-8 编码的 SQL 文件"
            })))
        }
    };
    match crate::backups::restore_saved_sql(&mut conn, sql, true) {
        Ok(()) => Ok(HttpResponse::Ok()
            .json(json!({ "code": 0, "message": "还原成功，还原前数据已自动备份，请重新登录" }))),
        Err(e) => Ok(HttpResponse::BadRequest().json(json!({
            "code": 400,
            "message": format!("还原失败: {}", e)
        }))),
    }
}

/// 签发记录上报（持久化到 license_issue_records）
pub async fn license_issue_record(
    req: HttpRequest,
    conn: web::Data<crate::db::DbPool>,
    body: web::Json<LicenseIssueRecordRequest>,
) -> Result<HttpResponse> {
    let token = extract_token_from_header(
        req.headers()
            .get("Authorization")
            .and_then(|h| h.to_str().ok()),
    );
    let token = match token {
        Some(t) => t,
        None => {
            return Ok(HttpResponse::Unauthorized().json(json!({
                "code": 401,
                "message": "未登录或 Token 已失效"
            })))
        }
    };
    let claims = match JwtUtils::validate_token(&token) {
        Ok(c) => c,
        Err(_) => {
            return Ok(HttpResponse::Unauthorized().json(json!({
                "code": 401,
                "message": "Token 无效或已过期"
            })))
        }
    };
    let body = body.into_inner();
    let record_id = Uuid::new_v4().to_string();
    let now = Utc::now().timestamp();
    let modules_json = body
        .modules
        .as_ref()
        .and_then(|m| serde_json::to_string(m).ok());
    let enabled_layers_json = body
        .enabled_layers
        .as_ref()
        .and_then(|m| serde_json::to_string(m).ok());
    let mut c = conn.get().unwrap();
    if let Err(_) = license_issue_record_insert(
        &mut c,
        &record_id,
        &claims.sub,
        &body.device_fingerprint,
        body.device_serial.as_deref(),
        body.customer_name.as_deref(),
        body.customer_address.as_deref(),
        body.customer_contact.as_deref(),
        body.expiry_time,
        body.input_channel_count,
        modules_json.as_deref(),
        enabled_layers_json.as_deref(),
        body.usage_mode.as_deref(),
        body.arrears_amount,
        body.payment_qr_url.as_deref(),
        body.issue_time,
        now,
    ) {
        return Ok(HttpResponse::InternalServerError().json(json!({
            "code": 500,
            "message": "记录失败"
        })));
    }
    Ok(HttpResponse::Ok().json(json!({
        "code": 0,
        "message": "success",
        "data": { "record_id": record_id }
    })))
}

pub async fn license_issue_latest(
    req: HttpRequest,
    conn: web::Data<crate::db::DbPool>,
    path: web::Path<String>,
) -> Result<HttpResponse> {
    let mut c = conn.get().unwrap();
    let claims = match require_auth(&req, &mut c) {
        Ok(v) => v,
        Err(resp) => return Ok(resp),
    };
    let fingerprint = path.into_inner();
    match license_issue_record_latest_by_device(&mut c, &claims.sub, &fingerprint) {
        Ok(Some(r)) => {
            let modules: Vec<String> = r
                .modules_json
                .as_deref()
                .and_then(|s| serde_json::from_str(s).ok())
                .unwrap_or_default();
            let enabled_layers: Vec<i32> = r
                .enabled_layers_json
                .as_deref()
                .and_then(|s| serde_json::from_str(s).ok())
                .unwrap_or_default();
            Ok(HttpResponse::Ok().json(json!({
                "code": 0,
                "message": "success",
                "data": {
                    "record_id": r.id,
                    "device_fingerprint": r.device_fingerprint,
                    "device_serial": r.device_serial,
                    "customer_name": r.customer_name,
                    "customer_address": r.customer_address,
                    "customer_contact": r.customer_contact,
                    "expiry_time": r.expiry_time,
                    "input_channel_count": r.input_channel_count,
                    "modules": modules,
                    "enabled_layers": enabled_layers,
                    "usage_mode": r.usage_mode,
                    "arrears_amount": r.arrears_amount,
                    "payment_qr_url": r.payment_qr_url,
                    "issue_time": r.issue_time,
                    "created_at": r.created_at
                }
            })))
        }
        Ok(None) => Ok(HttpResponse::Ok().json(json!({
            "code": 0,
            "message": "success",
            "data": null
        }))),
        Err(_) => Ok(HttpResponse::InternalServerError().json(json!({
            "code": 500,
            "message": "查询授权历史失败"
        }))),
    }
}

/// GET /api/device/license-status?fingerprint=...
pub async fn get_device_license_status(
    conn: web::Data<crate::db::DbPool>,
    query: web::Query<std::collections::HashMap<String, String>>,
) -> Result<HttpResponse> {
    let mut conn = conn.get().unwrap();
    let fingerprint = match query.get("fingerprint") {
        Some(f) => f,
        None => {
            return Ok(HttpResponse::BadRequest().json(json!({
                "code": 400,
                "message": "缺少 fingerprint 参数"
            })))
        }
    };

    match Device::find_by_fingerprint(&mut conn, fingerprint) {
        Ok(Some(d)) => {
            let now = Utc::now().timestamp();
            let lan_ip = query
                .get("lan_ip")
                .map(|s| s.trim())
                .filter(|s| !s.is_empty());
            let web_port = query.get("web_port").and_then(|s| s.parse::<i32>().ok());
            let device_name = query
                .get("device_name")
                .map(|s| s.trim())
                .filter(|s| !s.is_empty());
            let frp_dynamic = query.get("frp_dynamic").map(|s| s == "1").unwrap_or(false);
            let d = if lan_ip.is_some() || web_port.is_some() || device_name.is_some() {
                Device::update_report_address(&mut conn, &d.id, lan_ip, web_port, device_name, now)
                    .unwrap_or(d)
            } else {
                d
            };
            let d = if frp_dynamic {
                Device::ensure_remote_access(&mut conn, &d, now).unwrap_or(d)
            } else {
                d
            };
            Ok(HttpResponse::Ok().json(json!({
                "code": 0,
                "message": "success",
                "data": {
                    "license_start": d.license_start,
                    "license_expiry": d.license_expiry,
                    "status": d.status,
                    "server_time": now,
                    "remote_port": d.remote_port,
                    "remote_url": d.remote_url
                }
            })))
        }
        Ok(None) => Ok(HttpResponse::NotFound().json(json!({
            "code": 404,
            "message": "设备未注册"
        }))),
        Err(_) => Ok(HttpResponse::InternalServerError().json(json!({
            "code": 500,
            "message": "查询失败"
        }))),
    }
}

/// PATCH /api/admin/device/{id}：更新设备信息（备注、状态、授权时间）
pub async fn update_device(
    req: HttpRequest,
    path: web::Path<String>,
    conn: web::Data<crate::db::DbPool>,
    body: web::Json<serde_json::Value>,
) -> Result<HttpResponse> {
    let mut conn = conn.get().unwrap();
    if let Err(r) = require_admin(&req, &mut conn) {
        return Ok(r);
    }
    let id = path.into_inner();
    let now = Utc::now().timestamp();

    let remark = body.get("remark").and_then(|v| v.as_str());
    let status = body.get("status").and_then(|v| v.as_str());
    let license_start = body.get("license_start").and_then(|v| v.as_i64());
    let license_expiry = body.get("license_expiry").and_then(|v| v.as_i64());

    if let Err(e) = Device::update_device_info(
        &mut conn,
        &id,
        remark,
        status,
        license_start,
        license_expiry,
        now,
    ) {
        eprintln!("[admin/device] update error: {:?}", e);
        return Ok(
            HttpResponse::InternalServerError().json(json!({ "code": 500, "message": "更新失败" }))
        );
    }
    Ok(HttpResponse::Ok().json(json!({ "code": 0, "message": "success" })))
}

/// GET /admin：管理后台页，需先登录（Token 在 sessionStorage）
pub async fn admin_page() -> Result<HttpResponse> {
    let html = crate::admin_ui::render();
    return Ok(HttpResponse::Ok()
        .content_type("text/html; charset=utf-8")
        .insert_header(("Cache-Control", "no-store, no-cache, must-revalidate"))
        .insert_header(("Pragma", "no-cache"))
        .body(html));
}
