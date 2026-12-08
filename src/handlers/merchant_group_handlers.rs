use actix_web::{web, HttpResponse, Result};
use chrono::Utc;
use diesel::prelude::*;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::db::DbPool;
use crate::models::material_system::*;
use crate::schema::*;

// ==========================================
// 请求结构
// ==========================================

#[derive(Deserialize)]
pub struct CreateMerchantGroupRequest {
    pub group_name: String,
    pub description: Option<String>,
    pub agent_id: Option<String>,
    pub device_models: Option<Vec<String>>,
    pub download_enabled: Option<bool>,
    pub traffic_quota: Option<i64>,
}

#[derive(Deserialize)]
pub struct UpdateMerchantGroupRequest {
    pub group_name: Option<String>,
    pub description: Option<String>,
    pub download_enabled: Option<bool>,
    pub traffic_quota: Option<i64>,
}

#[derive(Deserialize)]
pub struct AddDevicesToGroupRequest {
    pub device_ids: Vec<String>,
    pub download_enabled: Option<bool>,
    pub traffic_quota: Option<i64>,
}

#[derive(Deserialize)]
pub struct UpdateDeviceDownloadRequest {
    pub download_enabled: bool,
}

#[derive(Deserialize)]
pub struct UpdateDeviceTrafficRequest {
    pub traffic_quota: Option<i64>,
}

#[derive(Deserialize)]
pub struct GroupListQuery {
    pub page: Option<i64>,
    pub page_size: Option<i64>,
    pub agent_id: Option<String>,
}
#[derive(Serialize)]
pub struct MerchantGroupDetail {
    pub id: String,
    pub agent_id: String,
    pub group_name: String,
    pub description: Option<String>,
    pub device_models: Option<serde_json::Value>,
    pub download_enabled: i8,
    pub traffic_quota: Option<i64>,
    pub traffic_used: i64,
    pub status: String,
    pub created_at: i64,
    pub updated_at: i64,
    pub device_count: i64,
    pub agent_name: Option<String>,
}

#[derive(Serialize, diesel::QueryableByName)]
pub struct UnboundDeviceRow {
    #[diesel(sql_type = diesel::sql_types::Varchar)]
    pub id: String,
    #[diesel(sql_type = diesel::sql_types::Varchar)]
    pub serial: String,
    #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Varchar>)]
    pub model: Option<String>,
    #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Varchar>)]
    pub remark: Option<String>,
}

// ==========================================
// 商家组API处理器
// ==========================================

/// 创建商家组
pub async fn create_group(
    http_req: actix_web::HttpRequest,
    pool: web::Data<DbPool>,
    body: web::Json<CreateMerchantGroupRequest>,
) -> Result<HttpResponse> {
    let mut conn = pool.get().map_err(|e| {
        log::error!("Database connection pool error: {:?}", e);
        actix_web::error::ErrorInternalServerError(format!("数据库连接失败: {}", e))
    })?;

    let claims = match crate::handlers::legacy_handlers::require_auth(&http_req, &mut conn) {
        Ok(c) => c,
        Err(r) => return Ok(r),
    };

    if body.traffic_quota.is_some_and(|v| v < 0) {
        return Err(actix_web::error::ErrorBadRequest("流量限额不能为负数"));
    }
    let now = Utc::now().timestamp();
    let device_models = body
        .device_models
        .as_ref()
        .map(|models| serde_json::to_value(models).unwrap());

    // 检查名称是否重复
    let existing_count: i64 = merchant_groups::table
        .filter(merchant_groups::agent_id.eq(&claims.sub))
        .filter(merchant_groups::group_name.eq(&body.group_name))
        .count()
        .get_result(&mut conn)
        .map_err(|e| {
            log::error!("Failed to check for duplicate merchant group: {:?}", e);
            actix_web::error::ErrorInternalServerError(format!("检查重复失败: {}", e))
        })?;

    if existing_count > 0 {
        return Ok(HttpResponse::BadRequest().json(serde_json::json!({
            "code": 400,
            "message": "分组名称已存在，请换一个"
        })));
    }

    let target_agent_id = if claims.role == "admin" {
        body.agent_id.clone().unwrap_or(claims.sub)
    } else {
        claims.sub
    };

    let new_group = NewMerchantGroup {
        id: Uuid::new_v4().to_string(),
        agent_id: target_agent_id,
        group_name: body.group_name.clone(),
        description: body.description.clone(),
        device_models,
        download_enabled: if body.download_enabled.unwrap_or(true) {
            1
        } else {
            0
        },
        traffic_quota: body.traffic_quota,
        traffic_used: 0,
        status: "active".to_string(),
        created_at: now,
        updated_at: now,
    };

    diesel::insert_into(merchant_groups::table)
        .values(&new_group)
        .execute(&mut conn)
        .map_err(|e| {
            log::error!(
                "Failed to create merchant group in DB. Error: {:?}. Data: {:?}",
                e,
                new_group
            );
            actix_web::error::ErrorInternalServerError(format!("创建商家组失败: {}", e))
        })?;

    Ok(HttpResponse::Created().json(serde_json::json!({
        "code": 0,
        "message": "创建成功",
        "data": {
            "id": new_group.id,
            "group_name": new_group.group_name
        }
    })))
}

pub async fn list_groups(
    http_req: actix_web::HttpRequest,
    pool: web::Data<DbPool>,
    query: web::Query<GroupListQuery>,
) -> Result<HttpResponse> {
    let mut conn = pool.get().map_err(|e| {
        actix_web::error::ErrorInternalServerError(format!("数据库连接失败: {}", e))
    })?;

    let claims = match crate::handlers::legacy_handlers::require_auth(&http_req, &mut conn) {
        Ok(c) => c,
        Err(r) => return Ok(r),
    };

    let page = query.page.unwrap_or(1);
    let page_size = query.page_size.unwrap_or(20);
    let offset = (page - 1) * page_size;

    // 非管理员强制只能看到自己的分组
    let effective_agent_id = if claims.role == "admin" {
        query.agent_id.clone()
    } else {
        Some(claims.sub.clone())
    };

    let mut count_query = merchant_groups::table.into_boxed();

    if let Some(ref aid) = effective_agent_id {
        count_query = count_query.filter(merchant_groups::agent_id.eq(aid));
    }

    let total = count_query
        .count()
        .get_result::<i64>(&mut conn)
        .map_err(|e| actix_web::error::ErrorInternalServerError(format!("查询总数失败: {}", e)))?;

    let mut data_query = merchant_groups::table.into_boxed();

    if let Some(ref aid) = effective_agent_id {
        data_query = data_query.filter(merchant_groups::agent_id.eq(aid));
    }

    let groups = data_query
        .select(MerchantGroup::as_select())
        .order(merchant_groups::created_at.desc())
        .limit(page_size)
        .offset(offset)
        .load::<MerchantGroup>(&mut conn)
        .map_err(|e| {
            actix_web::error::ErrorInternalServerError(format!("查询商家组失败: {}", e))
        })?;

    let mut result_list = Vec::new();
    for g in groups {
        let d_count = device_group_relations::table
            .filter(device_group_relations::group_id.eq(&g.id))
            .count()
            .get_result::<i64>(&mut conn)
            .unwrap_or(0);
        let agent_info: Option<(String, Option<String>)> = users::table
            .find(&g.agent_id)
            .select((users::username, users::name))
            .first::<(String, Option<String>)>(&mut conn)
            .optional()
            .unwrap_or(None);

        let agent_display = agent_info.map(|(uname, fname)| fname.unwrap_or(uname));

        result_list.push(MerchantGroupDetail {
            id: g.id,
            agent_id: g.agent_id,
            group_name: g.group_name,
            description: g.description,
            device_models: g.device_models,
            download_enabled: g.download_enabled,
            traffic_quota: g.traffic_quota,
            traffic_used: g.traffic_used,
            status: g.status,
            created_at: g.created_at,
            updated_at: g.updated_at,
            device_count: d_count,
            agent_name: agent_display,
        });
    }

    Ok(HttpResponse::Ok().json(serde_json::json!({
        "code": 0,
        "list": result_list,
        "total": total,
        "page": page
    })))
}

/// 更新商家组
pub async fn update_group(
    pool: web::Data<DbPool>,
    group_id: web::Path<String>,
    req: web::Json<UpdateMerchantGroupRequest>,
) -> Result<HttpResponse> {
    let mut conn = pool.get().map_err(|e| {
        actix_web::error::ErrorInternalServerError(format!("数据库连接失败: {}", e))
    })?;

    let now = Utc::now().timestamp();
    let group_id_str = group_id.into_inner();

    if req.traffic_quota.is_some_and(|v| v < 0) {
        return Err(actix_web::error::ErrorBadRequest("流量限额不能为负数"));
    }
    let updated = diesel::update(merchant_groups::table.find(&group_id_str))
        .set((
            req.group_name
                .as_ref()
                .map(|v| merchant_groups::group_name.eq(v)),
            req.description
                .as_ref()
                .map(|v| merchant_groups::description.eq(Some(v))),
            req.download_enabled
                .map(|v| merchant_groups::download_enabled.eq(if v { 1 } else { 0 })),
            req.traffic_quota
                .map(|v| merchant_groups::traffic_quota.eq(Some(v))),
            merchant_groups::updated_at.eq(now),
        ))
        .execute(&mut conn)
        .map_err(actix_web::error::ErrorInternalServerError)?;

    if updated == 0 {
        return Ok(HttpResponse::NotFound().json(serde_json::json!({
            "error": "商家组不存在"
        })));
    }

    Ok(HttpResponse::Ok().json(serde_json::json!({
        "success": true
    })))
}

/// 添加设备到商家组
pub async fn add_devices_to_group(
    http_req: actix_web::HttpRequest,
    pool: web::Data<DbPool>,
    group_id: web::Path<String>,
    req: web::Json<AddDevicesToGroupRequest>,
) -> Result<HttpResponse> {
    let mut conn = pool.get().map_err(|e| {
        actix_web::error::ErrorInternalServerError(format!("数据库连接失败: {}", e))
    })?;

    let claims = match crate::handlers::legacy_handlers::require_auth(&http_req, &mut conn) {
        Ok(c) => c,
        Err(r) => return Ok(r),
    };
    if let Err(r) = crate::security::require_group(&claims, &mut conn, group_id.as_str()) {
        return Ok(r);
    }
    for id in &req.device_ids {
        if let Err(r) = crate::security::require_device(&claims, &mut conn, id) {
            return Ok(r);
        }
    }
    if req.traffic_quota.is_some_and(|v| v < 0) {
        return Err(actix_web::error::ErrorBadRequest("流量限额不能为负数"));
    }
    let now = Utc::now().timestamp();
    let group_id_str = group_id.as_str();
    let mut added_count = 0;

    for device_id in &req.device_ids {
        let relation = NewDeviceGroupRelation {
            id: Uuid::new_v4().to_string(),
            device_id: device_id.clone(),
            group_id: group_id_str.to_string(),
            download_enabled: if req.download_enabled.unwrap_or(true) {
                1
            } else {
                0
            },
            traffic_quota: req.traffic_quota,
            traffic_used: 0,
            bound_at: now,
            bound_by: Some(claims.sub.clone()),
        };

        let result = diesel::insert_into(device_group_relations::table)
            .values(&relation)
            .execute(&mut conn);

        if result.is_ok() {
            added_count += 1;
        }
    }

    Ok(HttpResponse::Ok().json(serde_json::json!({
        "success": true,
        "added_count": added_count
    })))
}

/// 获取商家组设备列表
pub async fn get_group_devices(
    pool: web::Data<DbPool>,
    group_id: web::Path<String>,
) -> Result<HttpResponse> {
    let mut conn = pool.get().map_err(|e| {
        actix_web::error::ErrorInternalServerError(format!("数据库连接失败: {}", e))
    })?;

    let group_id_str = group_id.into_inner();

    let list = device_group_relations::table
        .inner_join(devices::table.on(device_group_relations::device_id.eq(devices::id)))
        .filter(device_group_relations::group_id.eq(&group_id_str))
        .select((
            device_group_relations::all_columns,
            devices::serial,
            devices::model.nullable(),
        ))
        .load::<(DeviceGroupRelation, String, Option<String>)>(&mut conn)
        .map_err(|e| {
            actix_web::error::ErrorInternalServerError(format!("查询关联设备失败: {}", e))
        })?;

    let mut result: Vec<serde_json::Value> = Vec::new();
    for (rel, serial, model) in list {
        let mut val = serde_json::to_value(rel.clone()).unwrap();
        if let Some(obj) = val.as_object_mut() {
            obj.insert("serial".to_string(), serde_json::to_value(serial).unwrap());
            obj.insert("model".to_string(), serde_json::to_value(model).unwrap());

            // 查询该设备专属绑定的播放列表名称
            let binding_info: Vec<(String, String)> = device_playlist_bindings::table
                .inner_join(
                    playlists::table.on(device_playlist_bindings::playlist_id.eq(playlists::id)),
                )
                .filter(device_playlist_bindings::device_id.eq(&rel.device_id))
                .select((playlists::playlist_name, playlists::layer_type))
                .load::<(String, String)>(&mut conn)
                .unwrap_or_default();

            let bindings_val = binding_info
                .into_iter()
                .map(|(name, ltype)| format!("{}({})", name, ltype))
                .collect::<Vec<_>>()
                .join(", ");

            obj.insert(
                "bound_playlists".to_string(),
                serde_json::to_value(bindings_val).unwrap(),
            );
        }
        result.push(val);
    }

    Ok(HttpResponse::Ok().json(serde_json::json!({
        "devices": result,
        "total": result.len()
    })))
}

pub async fn update_device_traffic(
    pool: web::Data<DbPool>,
    path: web::Path<(String, String)>,
    req: web::Json<UpdateDeviceTrafficRequest>,
) -> Result<HttpResponse> {
    let (group_id, device_id) = path.into_inner();
    let mut conn = pool.get().map_err(|e| {
        actix_web::error::ErrorInternalServerError(format!("数据库连接失败: {}", e))
    })?;

    if req.traffic_quota.is_some_and(|v| v < 0) {
        return Err(actix_web::error::ErrorBadRequest("流量限额不能为负数"));
    }
    // 1. 验证限额不能超过代理商总限额
    if let Some(new_quota) = req.traffic_quota {
        let group = merchant_groups::table
            .find(&group_id)
            .first::<MerchantGroup>(&mut conn)
            .map_err(|_| actix_web::error::ErrorNotFound("商户组不存在"))?;

        let agent = crate::db::User::find_by_id(&mut conn, &group.agent_id)
            .map_err(|e| {
                actix_web::error::ErrorInternalServerError(format!("获取代理商信息失败: {}", e))
            })?
            .ok_or_else(|| actix_web::error::ErrorNotFound("代理商不存在"))?;

        if let Some(agent_quota) = agent.monthly_quota {
            if agent_quota > 0 && new_quota > agent_quota {
                return Ok(HttpResponse::BadRequest().json(serde_json::json!({
                    "code": 400,
                    "message": format!("设备限额不能大于代理商配额 ({:.2} GB)", agent_quota as f64 / 1073741824.0)
                })));
            }
        }
    }

    let updated = diesel::update(
        device_group_relations::table.filter(
            device_group_relations::group_id
                .eq(&group_id)
                .and(device_group_relations::device_id.eq(&device_id)),
        ),
    )
    .set(device_group_relations::traffic_quota.eq(req.traffic_quota))
    .execute(&mut conn)
    .map_err(|e| {
        actix_web::error::ErrorInternalServerError(format!("更新设备流量限额失败: {}", e))
    })?;

    if updated == 0 {
        return Ok(HttpResponse::NotFound().json(serde_json::json!({
            "error": "设备关联不存在"
        })));
    }

    Ok(HttpResponse::Ok().json(serde_json::json!({
        "success": true
    })))
}

/// 更新设备下载开关
pub async fn update_device_download(
    pool: web::Data<DbPool>,
    path: web::Path<(String, String)>,
    req: web::Json<UpdateDeviceDownloadRequest>,
) -> Result<HttpResponse> {
    let (group_id, device_id) = path.into_inner();
    let mut conn = pool.get().map_err(|e| {
        actix_web::error::ErrorInternalServerError(format!("数据库连接失败: {}", e))
    })?;

    let updated = diesel::update(
        device_group_relations::table.filter(
            device_group_relations::group_id
                .eq(&group_id)
                .and(device_group_relations::device_id.eq(&device_id)),
        ),
    )
    .set(device_group_relations::download_enabled.eq(if req.download_enabled { 1 } else { 0 }))
    .execute(&mut conn)
    .map_err(|e| {
        actix_web::error::ErrorInternalServerError(format!("更新设备下载开关失败: {}", e))
    })?;

    if updated == 0 {
        return Ok(HttpResponse::NotFound().json(serde_json::json!({
            "error": "设备关联不存在"
        })));
    }

    Ok(HttpResponse::Ok().json(serde_json::json!({
        "success": true
    })))
}
/// 删除商家组
pub async fn delete_group(
    pool: web::Data<DbPool>,
    group_id: web::Path<String>,
) -> Result<HttpResponse> {
    let mut conn = pool.get().map_err(|e| {
        actix_web::error::ErrorInternalServerError(format!("数据库连接失败: {}", e))
    })?;

    // 1. 删除关联关系
    diesel::delete(
        device_group_relations::table
            .filter(device_group_relations::group_id.eq(group_id.as_str())),
    )
    .execute(&mut conn)
    .map_err(|e| actix_web::error::ErrorInternalServerError(format!("删除关联关系失败: {}", e)))?;

    // 2. 删除分组
    let deleted =
        diesel::delete(merchant_groups::table.filter(merchant_groups::id.eq(group_id.as_str())))
            .execute(&mut conn)
            .map_err(|e| {
                actix_web::error::ErrorInternalServerError(format!("删除商家组失败: {}", e))
            })?;

    if deleted == 0 {
        return Ok(HttpResponse::NotFound().json(serde_json::json!({
            "code": 404,
            "message": "商家组不存在"
        })));
    }

    Ok(HttpResponse::Ok().json(serde_json::json!({
        "code": 0,
        "message": "删除成功"
    })))
}

/// 获取未绑定到任何商家组的设备
pub async fn get_unbound_devices(
    http_req: actix_web::HttpRequest,
    pool: web::Data<DbPool>,
) -> Result<HttpResponse> {
    let mut conn = pool.get().map_err(|e| {
        actix_web::error::ErrorInternalServerError(format!("数据库连接失败: {}", e))
    })?;

    let claims = match crate::handlers::legacy_handlers::require_auth(&http_req, &mut conn) {
        Ok(c) => c,
        Err(r) => return Ok(r),
    };

    // 构造原生 SQL
    let is_admin = claims.role == "admin";
    let sql = if is_admin {
        "SELECT d.id, d.serial, d.model, d.remark FROM devices d LEFT JOIN device_group_relations r ON d.id = r.device_id COLLATE utf8mb4_unicode_ci WHERE r.id IS NULL"
    } else {
        "SELECT d.id, d.serial, d.model, d.remark FROM devices d LEFT JOIN device_group_relations r ON d.id = r.device_id COLLATE utf8mb4_unicode_ci WHERE r.id IS NULL AND d.agent_id = ?"
    };

    let list = if is_admin {
        diesel::sql_query(sql).load::<UnboundDeviceRow>(&mut conn)
    } else {
        diesel::sql_query(sql)
            .bind::<diesel::sql_types::Varchar, _>(&claims.sub)
            .load::<UnboundDeviceRow>(&mut conn)
    }
    .map_err(|e| actix_web::error::ErrorInternalServerError(format!("查询失败: {}", e)))?;

    Ok(HttpResponse::Ok().json(serde_json::json!({
        "code": 0,
        "list": list
    })))
}

/// 绑定播放列表到商家组（设置为组级默认内容，支持按型号区分）
pub async fn bind_playlist_to_group(
    http_req: actix_web::HttpRequest,
    pool: web::Data<DbPool>,
    group_id: web::Path<String>,
    req: web::Json<serde_json::Value>,
) -> Result<HttpResponse> {
    let mut conn = pool.get().map_err(|e| {
        actix_web::error::ErrorInternalServerError(format!("数据库连接失败: {}", e))
    })?;

    let claims = match crate::handlers::legacy_handlers::require_auth(&http_req, &mut conn) {
        Ok(c) => c,
        Err(r) => return Ok(r),
    };

    let gid = group_id.into_inner();
    if let Err(r) = crate::security::require_group(&claims, &mut conn, &gid) {
        return Ok(r);
    }
    let playlist_id = req["playlist_id"]
        .as_str()
        .ok_or_else(|| actix_web::error::ErrorBadRequest("缺少playlist_id"))?;
    let target_model = req["device_model"].as_str().unwrap_or("all");

    // 1. 获取播放列表详情
    let playlist = playlists::table
        .find(playlist_id)
        .first::<Playlist>(&mut conn)
        .map_err(|e| {
            actix_web::error::ErrorInternalServerError(format!("播放列表不存在: {}", e))
        })?;

    // 2. 权限检查
    if claims.role != "admin" && playlist.created_by != Some(claims.sub) {
        return Ok(HttpResponse::Forbidden().json(serde_json::json!({
            "code": 403,
            "message": "无权绑定他人播放列表"
        })));
    }

    let now = Utc::now().timestamp();

    // 2. 事务操作：保存组级默认绑定
    conn.transaction(|conn| {
        // 删除该组、该图层、该型号的旧默认绑定
        diesel::delete(
            group_playlist_bindings::table
                .filter(group_playlist_bindings::group_id.eq(&gid))
                .filter(group_playlist_bindings::layer_type.eq(&playlist.layer_type))
                .filter(group_playlist_bindings::device_model.eq(target_model)),
        )
        .execute(conn)?;

        // 插入新组级绑定
        let binding = NewGroupPlaylistBinding {
            id: Uuid::new_v4().to_string(),
            group_id: gid,
            playlist_id: playlist_id.to_string(),
            layer_type: playlist.layer_type.clone(),
            device_model: Some(target_model.to_string()),
            bound_at: now,
        };

        diesel::insert_into(group_playlist_bindings::table)
            .values(&binding)
            .execute(conn)?;

        Ok::<(), diesel::result::Error>(())
    })
    .map_err(|e| actix_web::error::ErrorInternalServerError(format!("设置组级内容失败: {}", e)))?;

    Ok(HttpResponse::Ok().json(serde_json::json!({
        "code": 0,
        "message": "设置成功",
        "success": true
    })))
}

/// 从商家组解除设备绑定
pub async fn unbind_device_from_group(
    pool: web::Data<DbPool>,
    path: web::Path<(String, String)>,
) -> Result<HttpResponse> {
    let (group_id, device_id) = path.into_inner();
    let mut conn = pool.get().map_err(|e| {
        actix_web::error::ErrorInternalServerError(format!("数据库连接失败: {}", e))
    })?;

    let deleted = diesel::delete(
        device_group_relations::table.filter(
            device_group_relations::group_id
                .eq(&group_id)
                .and(device_group_relations::device_id.eq(&device_id)),
        ),
    )
    .execute(&mut conn)
    .map_err(|e| actix_web::error::ErrorInternalServerError(format!("解除绑定失败: {}", e)))?;

    if deleted == 0 {
        return Ok(HttpResponse::NotFound().json(serde_json::json!({
            "code": 404,
            "message": "关联关系不存在"
        })));
    }

    Ok(HttpResponse::Ok().json(serde_json::json!({
        "code": 0,
        "message": "解绑成功",
        "success": true
    })))
}
