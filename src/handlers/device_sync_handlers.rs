use actix_web::{web, HttpResponse, Result};
use chrono::Utc;
use diesel::prelude::*;
use serde::{Deserialize, Serialize};

use crate::db::DbPool;
use crate::models::material_system::*;
use crate::schema::*;
use crate::services::LocalStorage;

// ==========================================
// 请求/响应结构
// ==========================================

#[derive(Deserialize)]
pub struct DeviceSyncRequest {
    pub fingerprint: String,
}

#[derive(Serialize)]
pub struct PlaylistSyncData {
    pub playlist_id: String,
    pub playlist_name: String,
    pub layer_type: String,
    pub version: i64,
    pub materials: Vec<MaterialSyncData>,
}

#[derive(Serialize)]
pub struct MaterialSyncData {
    pub material_id: String,
    pub material_code: String,
    pub name: String,
    pub category_id: String,
    pub category_name: String,
    pub file_type: String, // 文件类型: video/image/audio
    pub cdn_url: String,
    pub download_token: String,
    pub file_size: i64,
    pub duration: i32,              // 时长(秒),视频/音频使用
    pub resolution: Option<String>, // 分辨率,如1920x1080
    pub md5: String,
    pub sort_index: i32,
    pub play_mode: Option<String>,
}

#[derive(Serialize)]
pub struct DeviceSyncResponse {
    pub download_enabled: bool,
    pub full_snapshot: bool,
    pub playlists: Vec<PlaylistSyncData>,
    pub traffic_info: TrafficInfo,
}

#[derive(Serialize)]
pub struct TrafficInfo {
    pub quota: Option<i64>,
    pub used: i64,
    pub remaining: Option<i64>,
}

#[derive(Deserialize)]
pub struct ReportDownloadRequest {
    pub fingerprint: String,
    pub material_id: String,
    pub file_size: i64,
    pub download_ip: Option<String>,
    pub download_token: String,
}

#[derive(Serialize)]
pub struct ReportDownloadResponse {
    pub success: bool,
    pub traffic_info: DeviceTrafficInfo,
}

#[derive(Serialize)]
pub struct DeviceTrafficInfo {
    pub device_used: i64,
    pub group_used: i64,
    pub agent_used: i64,
}

// ==========================================
// 终端同步API
// ==========================================

/// 设备启动同步(核心接口)
pub async fn device_sync(
    pool: web::Data<DbPool>,
    storage: web::Data<LocalStorage>,
    req: web::Json<DeviceSyncRequest>,
) -> Result<HttpResponse> {
    let mut conn = pool.get().map_err(|e| {
        actix_web::error::ErrorInternalServerError(format!("数据库连接失败: {}", e))
    })?;

    // 1. 根据fingerprint查找设备
    let device = devices::table
        .filter(devices::fingerprint.eq(&req.fingerprint))
        .first::<crate::models::device::Device>(&mut conn)
        .map_err(|e| actix_web::error::ErrorNotFound(format!("设备未注册: {}", e)))?;

    log::info!(
        "[同步请求] 收到设备同步: ID={}, 序列号={}, 型号={:?}",
        device.id,
        device.serial,
        device.model
    );

    // 2. 查找设备所属商家组
    let group_relation = device_group_relations::table
        .filter(device_group_relations::device_id.eq(&device.id))
        .first::<DeviceGroupRelation>(&mut conn)
        .optional()
        .map_err(|e| {
            actix_web::error::ErrorInternalServerError(format!("查询设备组关系失败: {}", e))
        })?;

    if group_relation.is_none() {
        return Ok(HttpResponse::Ok().json(serde_json::json!({
            "download_enabled": false,
            "playlists": [],
            "full_snapshot": true,
            "traffic_info": {
                "quota": null,
                "used": 0,
                "remaining": null
            },
            "message": "设备未绑定到商家组"
        })));
    }

    let group_relation = group_relation.unwrap();

    // 3. 查找商家组
    let group = merchant_groups::table
        .find(&group_relation.group_id)
        .select(MerchantGroup::as_select())
        .first::<MerchantGroup>(&mut conn)
        .map_err(|e| actix_web::error::ErrorInternalServerError(e))?;

    // 4. 查找代理商流量配额
    let agent_quota = agent_traffic_quotas::table
        .filter(agent_traffic_quotas::agent_id.eq(&group.agent_id))
        .select(AgentTrafficQuota::as_select())
        .first::<AgentTrafficQuota>(&mut conn)
        .optional()
        .map_err(|e| actix_web::error::ErrorInternalServerError(e))?;

    let owner = crate::db::User::find_by_id(&mut conn, &group.agent_id)
        .map_err(actix_web::error::ErrorInternalServerError)?
        .ok_or_else(|| actix_web::error::ErrorForbidden("代理商不存在"))?;
    let download_enabled = device.status == "active"
        && owner.status == "active"
        && group.status == "active"
        && group.download_enabled == 1
        && group_relation.download_enabled == 1
        && agent_quota.as_ref().is_none_or(|q| q.download_enabled == 1);
    let can_download = |bytes| {
        crate::downloads::quota_allows(
            group_relation.traffic_quota,
            group_relation.traffic_used,
            bytes,
        ) && crate::downloads::quota_allows(group.traffic_quota, group.traffic_used, bytes)
            && crate::downloads::quota_allows(
                owner.monthly_quota,
                owner.used_quota.unwrap_or(0),
                bytes,
            )
            && agent_quota.as_ref().is_none_or(|q| {
                crate::downloads::quota_allows(Some(q.total_quota), q.used_quota, bytes)
            })
    };
    if !download_enabled || !can_download(0) {
        return Ok(HttpResponse::Forbidden().json(
            serde_json::json!({"download_enabled":false,"error":"设备下载已禁用或流量限额已用完"}),
        ));
    }

    // 7. 合并播放列表绑定 (两级逻辑: 设备级优先, 组级兜底)
    use std::collections::HashMap;
    let mut final_bindings: HashMap<String, String> = HashMap::new(); // layer_type -> playlist_id

    // 7.1 获取组级默认绑定 (按型号区分)
    let group_bindings = group_playlist_bindings::table
        .filter(group_playlist_bindings::group_id.eq(&group.id))
        .load::<GroupPlaylistBinding>(&mut conn)
        .map_err(|e| actix_web::error::ErrorInternalServerError(e))?;

    let dev_model = device.model.as_deref().unwrap_or("all");

    for gb in group_bindings {
        if gb.device_model.as_deref() == Some(dev_model) {
            // 精确匹配型号的优先级高
            final_bindings.insert(gb.layer_type, gb.playlist_id);
        } else if gb.device_model.as_deref() == Some("all") {
            // "所有型号"的配置作为备选
            final_bindings
                .entry(gb.layer_type)
                .or_insert(gb.playlist_id);
        }
    }

    // 7.2 获取设备专属绑定 (覆盖组级)
    let dev_bindings = device_playlist_bindings::table
        .filter(device_playlist_bindings::device_id.eq(&device.id))
        .load::<DevicePlaylistBinding>(&mut conn)
        .map_err(|e| actix_web::error::ErrorInternalServerError(e))?;

    for db in dev_bindings {
        final_bindings.insert(db.layer_type, db.playlist_id);
    }

    // 9. 构建流量信息
    let traffic_info = if let Some(ref quota) = agent_quota {
        TrafficInfo {
            quota: Some(quota.total_quota),
            used: quota.used_quota,
            remaining: if quota.total_quota > 0 {
                Some(quota.total_quota - quota.used_quota)
            } else {
                None
            },
        }
    } else {
        TrafficInfo {
            quota: None,
            used: group.traffic_used,
            remaining: None,
        }
    };

    if final_bindings.is_empty() {
        log::info!("[同步请求] 设备 {} 没有绑定任何播放列表", device.id);
        return Ok(HttpResponse::Ok().json(DeviceSyncResponse {
            download_enabled,
            full_snapshot: true,
            playlists: vec![],
            traffic_info,
        }));
    }

    // 8. 构建播放列表详情(含素材)
    log::info!(
        "[同步请求] 设备 {} 绑定了 {} 个图层配置",
        device.id,
        final_bindings.len()
    );
    let mut playlists = Vec::new();
    for (layer_type, playlist_id) in final_bindings {
        let playlist = playlists::table
            .find(&playlist_id)
            .select(Playlist::as_select())
            .first::<Playlist>(&mut conn)
            .map_err(|e| actix_web::error::ErrorInternalServerError(e))?;

        // Return a full authoritative snapshot, including rebinding to an older list.
        // 查询素材列表
        let playlist_mats = playlist_materials::table
            .filter(playlist_materials::playlist_id.eq(&playlist.id))
            .order(playlist_materials::sort_index.asc())
            .select(PlaylistMaterial::as_select())
            .load::<PlaylistMaterial>(&mut conn)
            .map_err(|e| actix_web::error::ErrorInternalServerError(e))?;

        let mut materials = Vec::new();
        for pm in playlist_mats {
            let material = materials::table
                .filter(materials::id.eq(&pm.material_id))
                .filter(materials::status.eq("approved")) // 只同步已审核的素材
                .first::<Material>(&mut conn);

            if let Ok(mat) = material {
                if mat.file_size <= 0 || !can_download(mat.file_size) {
                    continue;
                }
                let download_token =
                    crate::downloads::issue(&device.fingerprint, &device.id, &group.id, &mat)
                        .map_err(actix_web::error::ErrorInternalServerError)?;
                // 为私有资源生成签名 URL，有效期 24 小时
                let signed_url = storage
                    .signed_url(&mat.storage_key, 86400)
                    .map_err(actix_web::error::ErrorInternalServerError)?;

                let category_id = mat.category_id.clone().unwrap_or_default();
                let category_name = material_categories::table
                    .find(&category_id)
                    .select(material_categories::category_name)
                    .first::<String>(&mut conn)
                    .optional()
                    .map_err(actix_web::error::ErrorInternalServerError)?
                    .unwrap_or_default();
                materials.push(MaterialSyncData {
                    material_id: mat.id,
                    material_code: mat.material_code,
                    name: mat.name,
                    category_id,
                    category_name,
                    file_type: mat.file_type,
                    cdn_url: signed_url,
                    download_token,
                    file_size: mat.file_size,
                    duration: mat.duration,
                    resolution: mat.resolution,
                    md5: mat.md5,
                    sort_index: pm.sort_index,
                    play_mode: pm.play_mode,
                });
            }
        }

        playlists.push(PlaylistSyncData {
            playlist_id: playlist.id,
            playlist_name: playlist.playlist_name,
            layer_type,
            version: playlist.updated_at,
            materials,
        });
    }

    log::info!(
        "[同步请求] 设备 {} 同步完成, 返回 {} 个播放列表",
        device.id,
        playlists.len()
    );
    Ok(HttpResponse::Ok().json(DeviceSyncResponse {
        download_enabled,
        full_snapshot: true,
        playlists,
        traffic_info,
    }))
}

#[derive(Debug, thiserror::Error)]
enum ReportError {
    #[error("database error: {0}")]
    Database(#[from] diesel::result::Error),
    #[error("下载权限、素材版本或流量限额已失效")]
    Denied,
}

/// Receipts count a device/content revision once, even across syncs and retries.
pub async fn report_download(
    pool: web::Data<DbPool>,
    req: web::Json<ReportDownloadRequest>,
) -> Result<HttpResponse> {
    let receipt = crate::downloads::validate(&req.download_token)
        .map_err(actix_web::error::ErrorUnauthorized)?;
    if req.file_size <= 0
        || req.file_size != receipt.file_size
        || req.fingerprint != receipt.fingerprint
        || req.material_id != receipt.material_id
    {
        return Err(actix_web::error::ErrorBadRequest(
            "上报内容与下载凭证不一致",
        ));
    }
    let mut conn = pool
        .get()
        .map_err(actix_web::error::ErrorInternalServerError)?;
    let result = conn
        .transaction::<_, ReportError, _>(|conn| {
            let device = devices::table
                .find(&receipt.device_id)
                .for_update()
                .first::<crate::models::device::Device>(conn)?;
            let rel = device_group_relations::table
                .filter(device_group_relations::device_id.eq(&device.id))
                .for_update()
                .first::<DeviceGroupRelation>(conn)?;
            let group = merchant_groups::table
                .find(&rel.group_id)
                .for_update()
                .first::<MerchantGroup>(conn)?;
            let owner = users::table
                .find(&group.agent_id)
                .for_update()
                .first::<crate::db::User>(conn)?;
            let quota = agent_traffic_quotas::table
                .filter(agent_traffic_quotas::agent_id.eq(&owner.id))
                .for_update()
                .first::<AgentTrafficQuota>(conn)
                .optional()?;
            let already = download_records::table
                .find(&receipt.id)
                .count()
                .get_result::<i64>(conn)?
                > 0;
            if already {
                return Ok(DeviceTrafficInfo {
                    device_used: rel.traffic_used,
                    group_used: group.traffic_used,
                    agent_used: owner.used_quota.unwrap_or(0),
                });
            }
            if device.fingerprint != receipt.fingerprint
                || rel.group_id != receipt.group_id
                || device.status != "active"
                || owner.status != "active"
                || group.status != "active"
                || group.download_enabled != 1
                || rel.download_enabled != 1
                || quota.as_ref().is_some_and(|q| q.download_enabled != 1)
            {
                return Err(ReportError::Denied);
            }
            let mat = materials::table
                .find(&receipt.material_id)
                .first::<Material>(conn)?;
            if mat.file_size != receipt.file_size
                || mat.md5 != receipt.md5
                || mat.status != "approved"
            {
                return Err(ReportError::Denied);
            }
            let size = mat.file_size;
            let allows = crate::downloads::quota_allows;
            if !allows(rel.traffic_quota, rel.traffic_used, size)
                || !allows(group.traffic_quota, group.traffic_used, size)
                || !allows(owner.monthly_quota, owner.used_quota.unwrap_or(0), size)
                || quota
                    .as_ref()
                    .is_some_and(|q| !allows(Some(q.total_quota), q.used_quota, size))
            {
                return Err(ReportError::Denied);
            }
            let now = Utc::now().timestamp();
            let record = NewDownloadRecord {
                id: receipt.id.clone(),
                device_id: device.id,
                material_id: mat.id.clone(),
                file_size: size,
                download_status: "success".into(),
                download_ip: req.download_ip.clone(),
                completed_at: now,
                created_at: now,
            };
            diesel::insert_into(download_records::table)
                .values(&record)
                .execute(conn)?;
            diesel::update(materials::table.find(&mat.id))
                .set((
                    materials::download_count.eq(materials::download_count + 1),
                    materials::total_traffic.eq(materials::total_traffic + size),
                ))
                .execute(conn)?;
            let device_used = rel
                .traffic_used
                .checked_add(size)
                .ok_or(ReportError::Denied)?;
            let group_used = group
                .traffic_used
                .checked_add(size)
                .ok_or(ReportError::Denied)?;
            let agent_used = owner
                .used_quota
                .unwrap_or(0)
                .checked_add(size)
                .ok_or(ReportError::Denied)?;
            diesel::update(device_group_relations::table.find(&rel.id))
                .set(device_group_relations::traffic_used.eq(device_used))
                .execute(conn)?;
            diesel::update(merchant_groups::table.find(&group.id))
                .set((
                    merchant_groups::traffic_used.eq(group_used),
                    merchant_groups::updated_at.eq(now),
                ))
                .execute(conn)?;
            diesel::update(users::table.find(&owner.id))
                .set(users::used_quota.eq(Some(agent_used)))
                .execute(conn)?;
            if let Some(q) = quota {
                let used = q.used_quota.checked_add(size).ok_or(ReportError::Denied)?;
                diesel::update(agent_traffic_quotas::table.find(&q.id))
                    .set((
                        agent_traffic_quotas::used_quota.eq(used),
                        agent_traffic_quotas::updated_at.eq(now),
                    ))
                    .execute(conn)?;
            } else {
                let q = NewAgentTrafficQuota {
                    id: uuid::Uuid::new_v4().to_string(),
                    agent_id: owner.id,
                    total_quota: owner.monthly_quota.unwrap_or(0),
                    used_quota: agent_used,
                    quota_period: Some("monthly".into()),
                    period_start: Some(now),
                    period_end: None,
                    download_enabled: 1,
                    created_at: now,
                    updated_at: now,
                };
                diesel::insert_into(agent_traffic_quotas::table)
                    .values(&q)
                    .execute(conn)?;
            }
            Ok(DeviceTrafficInfo {
                device_used,
                group_used,
                agent_used,
            })
        })
        .map_err(|e| match e {
            ReportError::Denied => actix_web::error::ErrorForbidden(e),
            ReportError::Database(_) => actix_web::error::ErrorInternalServerError(e),
        })?;
    Ok(HttpResponse::Ok().json(ReportDownloadResponse {
        success: true,
        traffic_info: result,
    }))
}
