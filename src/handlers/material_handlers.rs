use actix_web::{web, HttpResponse, Result};
use chrono::Utc;
use diesel::prelude::*;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::db::DbPool;
use crate::models::material_system::*;
use crate::schema::*;
use crate::services::LocalStorage;

// ==========================================
// 请求/响应结构
// ==========================================

#[derive(Deserialize)]
pub struct CreateMaterialRequest {
    pub upload_token: String,
    pub name: String,
    pub description: Option<String>,
    pub file_type: String,
    pub duration: Option<i32>,
    pub resolution: Option<String>,
    pub category_id: Option<String>,
    pub industry_tags: Option<Vec<String>>,
    pub device_models: Option<Vec<String>>,
    pub layer_types: Option<Vec<String>>,
}

#[derive(Serialize)]
pub struct MaterialResponse {
    pub id: String,
    pub material_code: String,
    pub name: String,
    pub description: Option<String>,
    pub file_type: String,
    pub file_size: i64,
    pub duration: i32,
    pub resolution: Option<String>,
    pub cdn_url: String,
    pub md5: String,
    pub industry_tags: Option<serde_json::Value>,
    pub device_models: Option<serde_json::Value>,
    pub layer_types: Option<serde_json::Value>,
    pub download_count: i32,
    pub status: String,
    pub created_at: i64,
}

#[derive(Deserialize)]
pub struct MaterialListQuery {
    pub page: Option<i64>,
    pub page_size: Option<i64>,
    pub file_type: Option<String>,
    pub status: Option<String>,
    pub created_by: Option<String>,
    pub name: Option<String>,
    pub category_id: Option<String>,
    pub device_model: Option<String>,
    pub industry_tag: Option<String>,
    pub layer_type: Option<String>,
}

#[derive(Deserialize)]
pub struct ReviewMaterialRequest {
    pub action: String, // approve/reject
    pub comment: Option<String>,
}

#[derive(Serialize)]
pub struct MaterialStatistics {
    pub total_count: i64,    // 总素材数
    pub video_count: i64,    // 视频数量
    pub image_count: i64,    // 图片数量
    pub audio_count: i64,    // 音频数量
    pub total_size: i64,     // 总文件大小(字节)
    pub video_size: i64,     // 视频总大小
    pub image_size: i64,     // 图片总大小
    pub audio_size: i64,     // 音频总大小
    pub approved_count: i64, // 已审核通过数量
    pub pending_count: i64,  // 待审核数量
}

// ==========================================
// API处理器
// ==========================================

/// Upload a material to the deployment server; the returned ticket authorizes metadata creation.
pub async fn upload_material_file(
    http_req: actix_web::HttpRequest,
    storage: web::Data<LocalStorage>,
    payload: web::Payload,
) -> Result<HttpResponse> {
    use actix_web::HttpMessage;
    let uid = http_req
        .extensions()
        .get::<crate::auth::Claims>()
        .ok_or_else(|| actix_web::error::ErrorUnauthorized("请登录"))?
        .sub
        .clone();
    let upload =
        crate::uploads::receive(&http_req, payload, &storage.root, 4 * 1024 * 1024 * 1024).await?;
    let extension = std::path::Path::new(&upload.filename)
        .extension()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    if ![
        "mp4", "mkv", "webm", "avi", "mov", "mpeg", "mpg", "ts", "mp3", "wav", "flac", "aac",
        "ogg", "m4a", "jpg", "jpeg", "png", "webp", "gif", "bmp",
    ]
    .contains(&extension.as_str())
    {
        storage
            .delete(&upload.relative_path)
            .await
            .map_err(actix_web::error::ErrorInternalServerError)?;
        return Err(actix_web::error::ErrorBadRequest("不支持的素材文件格式"));
    }
    let ticket = crate::services::local_storage::FileTicket {
        typ: "material-upload".into(),
        sub: uid,
        key: upload.relative_path,
        size: upload.size,
        md5: upload.md5,
        sha256: upload.sha256,
        exp: (Utc::now().timestamp() + 86400) as usize,
    };
    let token =
        LocalStorage::encode(&ticket).map_err(actix_web::error::ErrorInternalServerError)?;
    Ok(HttpResponse::Ok().json(serde_json::json!({"code":0,"data":{"upload_token":token,"file_size":ticket.size,"md5":ticket.md5,"sha256":ticket.sha256}})))
}

/// Create metadata only for a file uploaded by this account.
pub async fn create_material(
    http_req: actix_web::HttpRequest,
    pool: web::Data<DbPool>,
    storage: web::Data<LocalStorage>,
    req: web::Json<CreateMaterialRequest>,
) -> Result<HttpResponse> {
    let mut conn = pool.get().map_err(|e| {
        actix_web::error::ErrorInternalServerError(format!("数据库连接失败: {}", e))
    })?;

    let claims = match crate::handlers::legacy_handlers::require_auth(&http_req, &mut conn) {
        Ok(c) => c,
        Err(r) => return Ok(r),
    };

    let ticket = LocalStorage::decode(&req.upload_token, "material-upload")
        .map_err(actix_web::error::ErrorBadRequest)?;
    if ticket.sub != claims.sub {
        return Err(actix_web::error::ErrorForbidden("上传文件不属于当前账号"));
    }
    if !["video", "image", "audio"].contains(&req.file_type.as_str()) {
        return Err(actix_web::error::ErrorBadRequest("素材类型无效"));
    }
    let path = storage
        .path(&ticket.key)
        .map_err(actix_web::error::ErrorBadRequest)?;
    if std::fs::metadata(path)?.len() != ticket.size {
        return Err(actix_web::error::ErrorConflict("文件内容已改变"));
    }
    if materials::table
        .filter(materials::storage_key.eq(&ticket.key))
        .count()
        .get_result::<i64>(&mut conn)
        .map_err(actix_web::error::ErrorInternalServerError)?
        != 0
    {
        return Err(actix_web::error::ErrorConflict("该上传文件已登记"));
    }
    let now = Utc::now();
    let material_code = format!(
        "MAT-{}-{}",
        now.format("%Y%m%d"),
        &Uuid::new_v4().simple().to_string()[..12]
    );
    let cdn_url = storage
        .build_url(&ticket.key)
        .map_err(actix_web::error::ErrorInternalServerError)?;
    // 转换标签为JSON
    let industry_tags = req
        .industry_tags
        .as_ref()
        .map(|tags| serde_json::to_value(tags).unwrap());
    let device_models = req
        .device_models
        .as_ref()
        .map(|models| serde_json::to_value(models).unwrap());
    let layer_types = req
        .layer_types
        .as_ref()
        .map(|types| serde_json::to_value(types).unwrap());

    let new_material = NewMaterial {
        id: Uuid::new_v4().to_string(),
        material_code,
        name: req.name.clone(),
        description: req.description.clone(),
        file_type: req.file_type.clone(),
        file_size: ticket.size as i64,
        duration: req.duration.unwrap_or(0),
        resolution: req.resolution.clone(),
        storage_key: ticket.key,
        storage_sha256: Some(ticket.sha256),
        storage_backend: "local".into(),
        cdn_url,
        md5: ticket.md5,
        category_id: req.category_id.clone(),
        industry_tags,
        device_models,
        layer_types,
        download_count: 0,
        total_traffic: 0,
        status: "pending".to_string(),
        reviewed_by: None,
        reviewed_at: None,
        review_comment: None,
        created_by: claims.sub, // 从认证信息中获取
        created_at: now.timestamp(),
        updated_at: now.timestamp(),
    };

    diesel::insert_into(materials::table)
        .values(&new_material)
        .execute(&mut conn)
        .map_err(|e| actix_web::error::ErrorInternalServerError(format!("创建素材失败: {}", e)))?;

    Ok(HttpResponse::Created().json(serde_json::json!({
        "code": 0,
        "message": "创建成功",
        "data": {
            "id": new_material.id,
            "material_code": new_material.material_code,
            "status": new_material.status
        }
    })))
}

/// 获取素材列表
pub async fn list_materials(
    pool: web::Data<DbPool>,
    query: web::Query<MaterialListQuery>,
) -> Result<HttpResponse> {
    let mut conn = pool.get().map_err(|e| {
        actix_web::error::ErrorInternalServerError(format!("数据库连接失败: {}", e))
    })?;

    let page = query.page.unwrap_or(1);
    let page_size = query.page_size.unwrap_or(20);
    let offset = (page - 1) * page_size;

    // 查询总数
    let mut count_query = materials::table.into_boxed();

    if let Some(ref file_type) = query.file_type {
        count_query = count_query.filter(materials::file_type.eq(file_type));
    }
    if let Some(ref status) = query.status {
        count_query = count_query.filter(materials::status.eq(status));
    }
    if let Some(ref created_by) = query.created_by {
        count_query = count_query.filter(materials::created_by.eq(created_by));
    }
    if let Some(ref name) = query.name {
        count_query = count_query.filter(materials::name.like(format!("%{}%", name)));
    }
    if let Some(ref category_id) = query.category_id {
        count_query = count_query.filter(materials::category_id.eq(category_id));
    }
    if let Some(ref model) = query.device_model {
        count_query = count_query.filter(
            diesel::dsl::sql::<diesel::sql_types::Bool>("JSON_CONTAINS(device_models, JSON_QUOTE(")
                .bind::<diesel::sql_types::VarChar, _>(model)
                .sql("))"),
        );
    }
    if let Some(ref tag) = query.industry_tag {
        count_query = count_query.filter(
            diesel::dsl::sql::<diesel::sql_types::Bool>("JSON_CONTAINS(industry_tags, JSON_QUOTE(")
                .bind::<diesel::sql_types::VarChar, _>(tag)
                .sql("))"),
        );
    }
    if let Some(ref layer) = query.layer_type {
        count_query = count_query.filter(
            diesel::dsl::sql::<diesel::sql_types::Bool>("JSON_CONTAINS(layer_types, JSON_QUOTE(")
                .bind::<diesel::sql_types::VarChar, _>(layer)
                .sql("))"),
        );
    }

    let total = count_query
        .count()
        .get_result::<i64>(&mut conn)
        .map_err(|e| actix_web::error::ErrorInternalServerError(format!("查询总数失败: {}", e)))?;

    // 查询数据
    let mut data_query = materials::table.into_boxed();

    if let Some(ref file_type) = query.file_type {
        data_query = data_query.filter(materials::file_type.eq(file_type));
    }
    if let Some(ref status) = query.status {
        data_query = data_query.filter(materials::status.eq(status));
    }
    if let Some(ref created_by) = query.created_by {
        data_query = data_query.filter(materials::created_by.eq(created_by));
    }
    if let Some(ref name) = query.name {
        data_query = data_query.filter(materials::name.like(format!("%{}%", name)));
    }
    if let Some(ref category_id) = query.category_id {
        data_query = data_query.filter(materials::category_id.eq(category_id));
    }
    if let Some(ref model) = query.device_model {
        data_query = data_query.filter(
            diesel::dsl::sql::<diesel::sql_types::Bool>("JSON_CONTAINS(device_models, JSON_QUOTE(")
                .bind::<diesel::sql_types::VarChar, _>(model)
                .sql("))"),
        );
    }
    if let Some(ref tag) = query.industry_tag {
        data_query = data_query.filter(
            diesel::dsl::sql::<diesel::sql_types::Bool>("JSON_CONTAINS(industry_tags, JSON_QUOTE(")
                .bind::<diesel::sql_types::VarChar, _>(tag)
                .sql("))"),
        );
    }
    if let Some(ref layer) = query.layer_type {
        data_query = data_query.filter(
            diesel::dsl::sql::<diesel::sql_types::Bool>("JSON_CONTAINS(layer_types, JSON_QUOTE(")
                .bind::<diesel::sql_types::VarChar, _>(layer)
                .sql("))"),
        );
    }

    let items = data_query
        .select(Material::as_select())
        .order(materials::created_at.desc())
        .limit(page_size)
        .offset(offset)
        .load::<Material>(&mut conn)
        .map_err(|e| {
            actix_web::error::ErrorInternalServerError(format!("查询素材列表失败: {}", e))
        })?;

    let material_responses: Vec<MaterialResponse> = items
        .into_iter()
        .map(|m| MaterialResponse {
            id: m.id,
            material_code: m.material_code,
            name: m.name,
            description: m.description,
            file_type: m.file_type,
            file_size: m.file_size,
            duration: m.duration,
            resolution: m.resolution,
            cdn_url: m.cdn_url,
            md5: m.md5,
            industry_tags: m.industry_tags,
            device_models: m.device_models,
            layer_types: m.layer_types,
            download_count: m.download_count,
            status: m.status,
            created_at: m.created_at,
        })
        .collect();

    Ok(HttpResponse::Ok().json(serde_json::json!({
        "code": 0,
        "list": material_responses,
        "total": total,
        "page": page,
        "page_size": page_size
    })))
}

/// 获取素材详情
pub async fn get_material(
    pool: web::Data<DbPool>,
    material_id: web::Path<String>,
) -> Result<HttpResponse> {
    let mut conn = pool.get().map_err(|e| {
        actix_web::error::ErrorInternalServerError(format!("数据库连接失败: {}", e))
    })?;

    let material = materials::table
        .select(Material::as_select())
        .find(material_id.into_inner())
        .first::<Material>(&mut conn)
        .map_err(|e| actix_web::error::ErrorNotFound(format!("素材不存在: {}", e)))?;

    Ok(HttpResponse::Ok().json(MaterialResponse {
        id: material.id,
        material_code: material.material_code,
        name: material.name,
        description: material.description,
        file_type: material.file_type,
        file_size: material.file_size,
        duration: material.duration,
        resolution: material.resolution,
        cdn_url: material.cdn_url,
        md5: material.md5,
        industry_tags: material.industry_tags,
        device_models: material.device_models,
        layer_types: material.layer_types,
        download_count: material.download_count,
        status: material.status,
        created_at: material.created_at,
    }))
}

/// 审核素材(仅管理员)
pub async fn review_material(
    http_req: actix_web::HttpRequest,
    pool: web::Data<DbPool>,
    material_id: web::Path<String>,
    req: web::Json<ReviewMaterialRequest>,
) -> Result<HttpResponse> {
    let mut conn = pool.get().map_err(|e| {
        actix_web::error::ErrorInternalServerError(format!("数据库连接失败: {}", e))
    })?;

    let claims = match crate::handlers::legacy_handlers::require_admin(&http_req, &mut conn) {
        Ok(c) => c,
        Err(r) => return Ok(r),
    };

    let new_status = match req.action.as_str() {
        "approve" | "approved" => "approved",
        "reject" | "rejected" => "rejected",
        _ => {
            return Ok(HttpResponse::BadRequest().json(serde_json::json!({
                "error": format!("无效的审核操作: {}, 必须是approve或reject", req.action)
            })))
        }
    };

    let now = Utc::now().timestamp();

    let updated = diesel::update(materials::table.find(material_id.into_inner()))
        .set((
            materials::status.eq(new_status),
            materials::reviewed_by.eq(claims.sub), // 从认证信息中获取
            materials::reviewed_at.eq(now),
            materials::review_comment.eq(&req.comment),
            materials::updated_at.eq(now),
        ))
        .execute(&mut conn)
        .map_err(|e| actix_web::error::ErrorInternalServerError(format!("审核失败: {}", e)))?;

    if updated == 0 {
        return Ok(HttpResponse::Ok().json(serde_json::json!({
            "code": 404,
            "message": "素材不存在"
        })));
    }

    Ok(HttpResponse::Ok().json(serde_json::json!({
        "code": 0,
        "message": "审核成功",
        "data": {
            "status": new_status
        }
    })))
}

/// 删除素材
pub async fn delete_material(
    pool: web::Data<DbPool>,
    material_id: web::Path<String>,
) -> Result<HttpResponse> {
    let mut conn = pool.get().map_err(|e| {
        actix_web::error::ErrorInternalServerError(format!("数据库连接失败: {}", e))
    })?;

    let id = material_id.into_inner();

    // 查询素材文件信息
    let material = materials::table
        .find(&id)
        .first::<Material>(&mut conn)
        .optional()
        .map_err(|e| actix_web::error::ErrorInternalServerError(format!("查询素材失败: {}", e)))?;

    let material = match material {
        Some(m) => m,
        None => {
            return Ok(HttpResponse::Ok().json(serde_json::json!({
                "code": 404,
                "message": "素材不存在"
            })))
        }
    };

    // 2. 事务删除：删除素材及其在所有播放列表中的关联
    conn.transaction(|conn| {
        // 先删除播放列表中的关联记录
        diesel::delete(playlist_materials::table.filter(playlist_materials::material_id.eq(&id)))
            .execute(conn)?;

        // 再删除素材本身
        diesel::delete(materials::table.find(&id)).execute(conn)
    })
    .map_err(|e| {
        actix_web::error::ErrorInternalServerError(format!("从数据库删除素材失败: {}", e))
    })?;

    let storage = LocalStorage::load().map_err(actix_web::error::ErrorInternalServerError)?;
    if let Err(e) = storage.delete(&material.storage_key).await {
        log::error!("素材文件清理失败: {}: {}", material.id, e);
    }

    Ok(HttpResponse::Ok().json(serde_json::json!({
        "code": 0,
        "message": "删除成功"
    })))
}

/// 获取素材统计信息(按文件类型)
pub async fn get_material_statistics(pool: web::Data<DbPool>) -> Result<HttpResponse> {
    let mut conn = pool.get().map_err(|e| {
        actix_web::error::ErrorInternalServerError(format!("数据库连接失败: {}", e))
    })?;

    use diesel::sql_query;
    use diesel::sql_types::{BigInt, VarChar};

    #[derive(QueryableByName, Debug)]
    struct FileTypeStat {
        #[diesel(sql_type = VarChar)]
        file_type: String,
        #[diesel(sql_type = BigInt)]
        count: i64,
        #[diesel(sql_type = BigInt)]
        total_size: i64,
    }

    // 查询总数
    let total_count = materials::table
        .count()
        .get_result::<i64>(&mut conn)
        .unwrap_or(0);

    // 查询总大小 - 使用原生SQL避免SUM返回Numeric类型的问题
    #[derive(QueryableByName)]
    struct TotalSize {
        #[diesel(sql_type = BigInt)]
        total: i64,
    }

    let total_size = sql_query("SELECT COALESCE(SUM(file_size), 0) as total FROM materials")
        .get_result::<TotalSize>(&mut conn)
        .map(|r| r.total)
        .unwrap_or(0);

    // 查询各类型统计
    let stats = sql_query(
        "SELECT file_type, COUNT(*) as count, COALESCE(SUM(file_size), 0) as total_size 
         FROM materials 
         GROUP BY file_type",
    )
    .load::<FileTypeStat>(&mut conn)
    .unwrap_or_default();

    // 查询审核状态统计
    let approved_count = materials::table
        .filter(materials::status.eq("approved"))
        .count()
        .get_result::<i64>(&mut conn)
        .unwrap_or(0);

    let pending_count = materials::table
        .filter(materials::status.eq("pending"))
        .count()
        .get_result::<i64>(&mut conn)
        .unwrap_or(0);

    // 构建统计结果
    let mut video_count = 0i64;
    let mut image_count = 0i64;
    let mut audio_count = 0i64;
    let mut video_size = 0i64;
    let mut image_size = 0i64;
    let mut audio_size = 0i64;

    for stat in stats {
        match stat.file_type.as_str() {
            "video" => {
                video_count = stat.count;
                video_size = stat.total_size;
            }
            "image" => {
                image_count = stat.count;
                image_size = stat.total_size;
            }
            "audio" => {
                audio_count = stat.count;
                audio_size = stat.total_size;
            }
            _ => {}
        }
    }

    let statistics = MaterialStatistics {
        total_count,
        video_count,
        image_count,
        audio_count,
        total_size,
        video_size,
        image_size,
        audio_size,
        approved_count,
        pending_count,
    };

    Ok(HttpResponse::Ok().json(serde_json::json!({
        "statistics": statistics
    })))
}

/// 生成私有空间临时下载 URL（有效期 1 小时）
pub async fn get_material_download_url(
    pool: web::Data<DbPool>,
    storage: web::Data<LocalStorage>,
    material_id: web::Path<String>,
) -> Result<HttpResponse> {
    let mut conn = pool.get().map_err(|e| {
        actix_web::error::ErrorInternalServerError(format!("数据库连接失败: {}", e))
    })?;

    let material = materials::table
        .select(Material::as_select())
        .find(material_id.into_inner())
        .first::<Material>(&mut conn)
        .map_err(|_| actix_web::error::ErrorNotFound("素材不存在"))?;

    // 生成私有空间签名 URL，有效期 3600 秒
    let signed_url = storage
        .signed_url(&material.storage_key, 3600)
        .map_err(|e| {
            actix_web::error::ErrorInternalServerError(format!("生成下载链接失败: {}", e))
        })?;

    Ok(HttpResponse::Ok().json(serde_json::json!({
        "code": 0,
        "data": {
            "url": signed_url,
            "expires_in": 3600
        }
    })))
}

#[cfg(test)]
mod tests {
    #[test]
    fn json_filter_has_exactly_one_bind_placeholder() {
        let expression =
            diesel::dsl::sql::<diesel::sql_types::Bool>("JSON_CONTAINS(device_models, JSON_QUOTE(")
                .bind::<diesel::sql_types::VarChar, _>("hw81")
                .sql("))");
        let sql = diesel::debug_query::<diesel::mysql::Mysql, _>(&expression).to_string();
        assert_eq!(
            sql,
            "JSON_CONTAINS(device_models, JSON_QUOTE(?)) -- binds: [\"hw81\"]"
        );
    }
}
