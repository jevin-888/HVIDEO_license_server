use actix_web::{web, HttpResponse, Result};
use chrono::Utc;
use diesel::prelude::*;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::db::DbPool;
use crate::models::material_system::*;
use crate::schema::*;

#[derive(Deserialize)]
pub struct CreatePlaylistRequest {
    pub group_id: String,
    pub playlist_name: String,
    pub layer_type: String,
    pub description: Option<String>,
}

#[derive(Deserialize)]
pub struct AddMaterialsToPlaylistRequest {
    pub material_ids: Vec<String>,
    pub play_mode: Option<String>,
}

#[derive(Serialize)]
pub struct PlaylistDetailResponse {
    pub id: String,
    pub group_id: String,
    pub playlist_name: String,
    pub layer_type: String,
    pub description: Option<String>,
    pub version: i64,
    pub materials: Vec<PlaylistMaterialItem>,
}

#[derive(Serialize)]
pub struct PlaylistMaterialItem {
    pub material_id: String,
    pub material_code: String,
    pub name: String,
    pub cdn_url: String,
    pub file_size: i64,
    pub md5: String,
    pub sort_index: i32,
    pub play_mode: Option<String>,
}

#[derive(Serialize)]
pub struct PlaylistInfo {
    pub id: String,
    pub group_id: String,
    pub playlist_name: String,
    pub layer_type: String,
    pub description: Option<String>,
    pub material_count: i64,
    pub updated_at: i64,
}

/// 获取播放列表列表
pub async fn list_playlists(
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

    let mut query = playlists::table.into_boxed();
    if claims.role != "admin" {
        query = query.filter(playlists::created_by.eq(&claims.sub));
    }

    let playlists_list = query
        .select(Playlist::as_select())
        .load::<Playlist>(&mut conn)
        .map_err(|e| {
            actix_web::error::ErrorInternalServerError(format!("查询播放列表失败: {}", e))
        })?;

    let mut result = Vec::new();
    for p in playlists_list {
        let count: i64 = playlist_materials::table
            .filter(playlist_materials::playlist_id.eq(&p.id))
            .count()
            .get_result(&mut conn)
            .unwrap_or(0);

        result.push(PlaylistInfo {
            id: p.id,
            group_id: p.group_id,
            playlist_name: p.playlist_name,
            layer_type: p.layer_type,
            description: p.description,
            material_count: count,
            updated_at: p.updated_at,
        });
    }

    Ok(HttpResponse::Ok().json(serde_json::json!({
        "code": 0,
        "list": result
    })))
}

/// 创建播放列表
pub async fn create_playlist(
    http_req: actix_web::HttpRequest,
    pool: web::Data<DbPool>,
    req: web::Json<CreatePlaylistRequest>,
) -> Result<HttpResponse> {
    let mut conn = pool.get().map_err(|e| {
        actix_web::error::ErrorInternalServerError(format!("数据库连接失败: {}", e))
    })?;

    let claims = match crate::handlers::legacy_handlers::require_auth(&http_req, &mut conn) {
        Ok(c) => c,
        Err(r) => return Ok(r),
    };

    if !req.group_id.is_empty() {
        if let Err(r) = crate::security::require_group(&claims, &mut conn, &req.group_id) {
            return Ok(r);
        }
    }
    let now = Utc::now().timestamp();

    let new_playlist = NewPlaylist {
        id: Uuid::new_v4().to_string(),
        group_id: req.group_id.clone(),
        playlist_name: req.playlist_name.clone(),
        layer_type: req.layer_type.clone(),
        description: req.description.clone(),
        created_by: Some(claims.sub.clone()),
        sort_order: 0,
        status: "active".to_string(),
        created_at: now,
        updated_at: now,
    };

    diesel::insert_into(playlists::table)
        .values(&new_playlist)
        .execute(&mut conn)
        .map_err(|e| {
            actix_web::error::ErrorInternalServerError(format!("创建播放列表失败: {}", e))
        })?;

    Ok(HttpResponse::Created().json(serde_json::json!({
        "id": new_playlist.id,
        "playlist_name": new_playlist.playlist_name,
        "layer_type": new_playlist.layer_type,
        "success": true
    })))
}

/// 获取播放列表详情(含素材)
pub async fn get_playlist(
    http_req: actix_web::HttpRequest,
    pool: web::Data<DbPool>,
    playlist_id: web::Path<String>,
) -> Result<HttpResponse> {
    let mut conn = pool.get().map_err(|e| {
        actix_web::error::ErrorInternalServerError(format!("数据库连接失败: {}", e))
    })?;

    let claims = match crate::handlers::legacy_handlers::require_auth(&http_req, &mut conn) {
        Ok(c) => c,
        Err(r) => return Ok(r),
    };

    let playlist_id_str = playlist_id.into_inner();
    let playlist = playlists::table
        .find(&playlist_id_str)
        .select(Playlist::as_select())
        .first::<Playlist>(&mut conn)
        .map_err(|e| {
            actix_web::error::ErrorInternalServerError(format!("查询播放列表失败: {}", e))
        })?;

    // 权限检查
    if claims.role != "admin" && playlist.created_by != Some(claims.sub) {
        return Ok(HttpResponse::Forbidden().json(serde_json::json!({
            "code": 403,
            "message": "无权访问此播放列表"
        })));
    }

    // 查询素材列表
    let playlist_mats = playlist_materials::table
        .filter(playlist_materials::playlist_id.eq(&playlist.id))
        .order(playlist_materials::sort_index.asc())
        .select(PlaylistMaterial::as_select())
        .load::<PlaylistMaterial>(&mut conn)
        .map_err(|e| {
            actix_web::error::ErrorInternalServerError(format!("查询播放列表素材失败: {}", e))
        })?;

    let mut materials = Vec::new();
    for pm in playlist_mats {
        let material = materials::table
            .find(&pm.material_id)
            .select(Material::as_select())
            .first::<Material>(&mut conn)
            .optional()
            .map_err(|e| {
                actix_web::error::ErrorInternalServerError(format!("查询素材出错: {}", e))
            })?;

        if let Some(material) = material {
            materials.push(PlaylistMaterialItem {
                material_id: material.id,
                material_code: material.material_code,
                name: material.name,
                cdn_url: material.cdn_url,
                file_size: material.file_size,
                md5: material.md5,
                sort_index: pm.sort_index,
                play_mode: pm.play_mode,
            });
        }
    }

    Ok(HttpResponse::Ok().json(PlaylistDetailResponse {
        id: playlist.id,
        group_id: playlist.group_id,
        playlist_name: playlist.playlist_name,
        layer_type: playlist.layer_type,
        description: playlist.description,
        version: playlist.updated_at,
        materials,
    }))
}

/// 添加素材到播放列表
pub async fn add_materials_to_playlist(
    http_req: actix_web::HttpRequest,
    pool: web::Data<DbPool>,
    playlist_id: web::Path<String>,
    req: web::Json<AddMaterialsToPlaylistRequest>,
) -> Result<HttpResponse> {
    let mut conn = pool.get().map_err(|e| {
        actix_web::error::ErrorInternalServerError(format!("数据库连接失败: {}", e))
    })?;

    let claims = match crate::handlers::legacy_handlers::require_auth(&http_req, &mut conn) {
        Ok(c) => c,
        Err(r) => return Ok(r),
    };

    let playlist_id_str = playlist_id.into_inner();

    // 权限检查
    let playlist = playlists::table
        .find(&playlist_id_str)
        .first::<Playlist>(&mut conn)
        .map_err(|e| {
            actix_web::error::ErrorInternalServerError(format!("播放列表不存在: {}", e))
        })?;
    if claims.role != "admin" && playlist.created_by != Some(claims.sub) {
        return Ok(HttpResponse::Forbidden()
            .json(serde_json::json!({"code":403,"message":"无权操作此播放列表"})));
    }

    let now = Utc::now().timestamp();

    // 事务操作：先删除旧关联，再插入新关联
    conn.transaction(|conn| {
        // 1. 删除现有材料关联
        diesel::delete(
            playlist_materials::table.filter(playlist_materials::playlist_id.eq(&playlist_id_str)),
        )
        .execute(conn)?;

        // 2. 插入新的一组材料
        let mut sort_index = 0;
        for material_id in &req.material_ids {
            let new_pm = NewPlaylistMaterial {
                id: Uuid::new_v4().to_string(),
                playlist_id: playlist_id_str.clone(),
                material_id: material_id.clone(),
                sort_index,
                play_mode: req.play_mode.clone(),
                start_time: None,
                end_time: None,
                created_at: now,
            };

            diesel::insert_into(playlist_materials::table)
                .values(&new_pm)
                .execute(conn)?;

            sort_index += 1;
        }

        // 3. 更新播放列表版本号
        diesel::update(playlists::table.find(&playlist_id_str))
            .set(playlists::updated_at.eq(now))
            .execute(conn)?;

        Ok::<(), diesel::result::Error>(())
    })
    .map_err(|e| {
        actix_web::error::ErrorInternalServerError(format!("同步播放列表素材失败: {}", e))
    })?;

    Ok(HttpResponse::Ok().json(serde_json::json!({
        "success": true,
        "added_count": req.material_ids.len()
    })))
}

/// 绑定播放列表到设备
pub async fn bind_playlist_to_device(
    http_req: actix_web::HttpRequest,
    pool: web::Data<DbPool>,
    device_id: web::Path<String>,
    req: web::Json<serde_json::Value>,
) -> Result<HttpResponse> {
    let mut conn = pool.get().map_err(|e| {
        actix_web::error::ErrorInternalServerError(format!("数据库连接失败: {}", e))
    })?;

    let claims = match crate::handlers::legacy_handlers::require_auth(&http_req, &mut conn) {
        Ok(c) => c,
        Err(r) => return Ok(r),
    };

    let playlist_id = req["playlist_id"]
        .as_str()
        .ok_or_else(|| actix_web::error::ErrorBadRequest("缺少playlist_id"))?;
    let playlist_id_str = playlist_id.to_string();
    let dev_id = device_id.into_inner();
    if let Err(r) = crate::security::require_device(&claims, &mut conn, &dev_id) {
        return Ok(r);
    }

    // 1. 获取播放列表详情（并检查权限）
    let playlist = playlists::table
        .find(&playlist_id_str)
        .first::<Playlist>(&mut conn)
        .map_err(|e| {
            actix_web::error::ErrorInternalServerError(format!("查询播放列表失败: {}", e))
        })?;

    if claims.role != "admin" && playlist.created_by != Some(claims.sub) {
        return Ok(HttpResponse::Forbidden()
            .json(serde_json::json!({"code":403,"message":"无权绑定他人播放列表"})));
    }

    let now = Utc::now().timestamp();
    // ... (rest of function unchanged, but using the fetched playlist)
    conn.transaction(|conn| {
        diesel::delete(
            device_playlist_bindings::table
                .filter(device_playlist_bindings::device_id.eq(&dev_id))
                .filter(device_playlist_bindings::layer_type.eq(&playlist.layer_type)),
        )
        .execute(conn)?;

        let binding = NewDevicePlaylistBinding {
            id: Uuid::new_v4().to_string(),
            device_id: dev_id,
            playlist_id: playlist_id_str,
            layer_type: playlist.layer_type.clone(),
            bound_at: now,
            bound_by: Some(claims.username.clone()),
        };

        diesel::insert_into(device_playlist_bindings::table)
            .values(&binding)
            .execute(conn)?;

        Ok::<(), diesel::result::Error>(())
    })
    .map_err(|e| {
        actix_web::error::ErrorInternalServerError(format!("绑定播放列表到设备失败: {}", e))
    })?;

    Ok(HttpResponse::Ok().json(serde_json::json!({
        "code": 0,
        "success": true
    })))
}

/// 删除播放列表
pub async fn delete_playlist(
    http_req: actix_web::HttpRequest,
    pool: web::Data<DbPool>,
    playlist_id: web::Path<String>,
) -> Result<HttpResponse> {
    let mut conn = pool.get().map_err(|e| {
        actix_web::error::ErrorInternalServerError(format!("数据库连接失败: {}", e))
    })?;

    let claims = match crate::handlers::legacy_handlers::require_auth(&http_req, &mut conn) {
        Ok(c) => c,
        Err(r) => return Ok(r),
    };

    let pid = playlist_id.into_inner();
    let playlist = playlists::table
        .find(&pid)
        .first::<Playlist>(&mut conn)
        .map_err(|e| {
            actix_web::error::ErrorInternalServerError(format!("播放列表不存在: {}", e))
        })?;

    if claims.role != "admin" && playlist.created_by != Some(claims.sub) {
        return Ok(HttpResponse::Forbidden()
            .json(serde_json::json!({"code":403,"message":"无权删除他人播放列表"})));
    }

    conn.transaction(|conn| {
        // 1. 删除关联的素材
        diesel::delete(playlist_materials::table.filter(playlist_materials::playlist_id.eq(&pid)))
            .execute(conn)?;
        // 2. 删除播放列表本身
        diesel::delete(playlists::table.find(&pid)).execute(conn)?;
        Ok::<(), diesel::result::Error>(())
    })
    .map_err(|e| actix_web::error::ErrorInternalServerError(format!("删除播放列表失败: {}", e)))?;

    Ok(HttpResponse::Ok().json(serde_json::json!({"code":0,"success":true})))
}
