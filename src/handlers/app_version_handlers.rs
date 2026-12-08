use actix_web::{web, HttpRequest, HttpResponse, Result};
use chrono::Utc;
use diesel::prelude::*;
use std::path::Path;
use uuid::Uuid;

use crate::db::DbPool;
use crate::models::app_version::*;
use crate::schema::{app_versions, device_group_relations, devices, merchant_groups, users};

fn normalize_hardware(value: Option<&str>) -> String {
    let v = value.unwrap_or("universal").trim().to_ascii_lowercase();
    match v.as_str() {
        "hw81" | "hw82" => v,
        _ => "universal".to_string(),
    }
}

fn normalize_sha256(value: Option<&str>) -> Option<String> {
    value
        .map(|s| s.trim().replace(':', "").to_ascii_lowercase())
        .filter(|s| !s.is_empty())
}

fn normalize_target_scope(value: Option<&str>) -> Result<&'static str> {
    match value.unwrap_or("all") {
        "all" => Ok("all"),
        "agent" => Ok("agent"),
        "group" => Ok("group"),
        "device" => Ok("device"),
        _ => Err(actix_web::error::ErrorBadRequest("无效的更新范围")),
    }
}

fn hardware_matches(version: &AppVersion, hardware: &str, signing: Option<&str>) -> bool {
    (version.hardware == hardware || version.hardware == "universal")
        && version
            .signing_sha256
            .as_deref()
            .is_none_or(|expected| normalize_sha256(Some(expected)).as_deref() == signing)
}

/// Validate a target selector and return its normalized target id.
fn validate_target(
    conn: &mut diesel::MysqlConnection,
    scope: &str,
    value: Option<&str>,
) -> Result<Option<String>, actix_web::Error> {
    if scope == "all" {
        return Ok(None);
    }
    let target = value
        .map(str::trim)
        .filter(|v| !v.is_empty())
        .ok_or_else(|| {
            actix_web::error::ErrorBadRequest("指定代理商、分组或序列号时必须选择目标")
        })?;
    match scope {
        "agent" => {
            let exists = users::table
                .filter(users::id.eq(target))
                .filter(users::role.eq("agent"))
                .count()
                .get_result::<i64>(conn)
                .map_err(|e| {
                    actix_web::error::ErrorInternalServerError(format!("检查代理商失败: {e}"))
                })?;
            if exists == 0 {
                return Err(actix_web::error::ErrorBadRequest("代理商不存在"));
            }
        }
        "group" => {
            let exists = merchant_groups::table
                .find(target)
                .count()
                .get_result::<i64>(conn)
                .map_err(|e| {
                    actix_web::error::ErrorInternalServerError(format!("检查分组失败: {e}"))
                })?;
            if exists == 0 {
                return Err(actix_web::error::ErrorBadRequest("分组不存在"));
            }
        }
        _ => return Err(actix_web::error::ErrorBadRequest("无效的更新范围")),
    }
    Ok(Some(target.to_string()))
}

fn device_target_values(req: &serde_json::Value) -> Result<Vec<String>> {
    let values = match req.get("target_ids").filter(|v| !v.is_null()) {
        Some(value) => value
            .as_array()
            .cloned()
            .ok_or_else(|| actix_web::error::ErrorBadRequest("target_ids 必须是设备列表"))?,
        None => req.get("target_id").cloned().into_iter().collect(),
    };
    if values.is_empty() || values.len() > 1000 {
        return Err(actix_web::error::ErrorBadRequest("请选择 1 至 1000 台设备"));
    }
    let mut result = Vec::new();
    for value in values {
        let target = value
            .as_str()
            .map(str::trim)
            .filter(|s| !s.is_empty() && s.len() <= 128)
            .ok_or_else(|| actix_web::error::ErrorBadRequest("设备标识必须是有效的 ID 或序列号"))?;
        if !result.iter().any(|v| v == target) {
            result.push(target.to_string());
        }
    }
    Ok(result)
}

/// Normalize device selections to unique registered IDs; retain the legacy single target.
fn validate_version_targets(
    conn: &mut diesel::MysqlConnection,
    scope: &str,
    req: &serde_json::Value,
) -> Result<(Option<String>, Option<serde_json::Value>)> {
    if scope != "device" {
        return Ok((
            validate_target(conn, scope, req["target_id"].as_str())?,
            None,
        ));
    }
    let values = device_target_values(req)?;
    let registered = devices::table
        .filter(
            devices::id
                .eq_any(&values)
                .or(devices::serial.eq_any(&values)),
        )
        .select((devices::id, devices::serial))
        .load::<(String, String)>(conn)
        .map_err(|e| actix_web::error::ErrorInternalServerError(format!("检查设备失败: {e}")))?;
    let mut ids = Vec::new();
    for value in values {
        let mut matches = registered
            .iter()
            .filter(|(id, serial)| *id == value || *serial == value);
        let (id, _) = matches
            .next()
            .ok_or_else(|| actix_web::error::ErrorBadRequest(format!("设备不存在: {value}")))?;
        if matches.next().is_some() {
            return Err(actix_web::error::ErrorBadRequest(
                "设备标识存在歧义，请使用设备 ID",
            ));
        }
        if !ids.contains(id) {
            ids.push(id.clone());
        }
    }
    let legacy = if ids.len() == 1 {
        ids.first().cloned()
    } else {
        None
    };
    Ok((legacy, Some(serde_json::json!(ids))))
}

#[derive(Default)]
struct DeviceTargetContext {
    id: Option<String>,
    serial: Option<String>,
    agent_id: Option<String>,
    group_ids: Vec<String>,
    model: Option<String>,
}

fn load_target_context(
    conn: &mut diesel::MysqlConnection,
    serial: Option<&str>,
    fingerprint: Option<&str>,
) -> Result<DeviceTargetContext, diesel::result::Error> {
    let serial = serial.map(str::trim).filter(|v| !v.is_empty());
    let fingerprint = fingerprint.map(str::trim).filter(|v| !v.is_empty());
    if serial.is_none() && fingerprint.is_none() {
        return Ok(DeviceTargetContext::default());
    }
    let mut query = devices::table.into_boxed();
    // A supplied fingerprint is authoritative; do not OR two conflicting identities.
    if let Some(value) = fingerprint {
        query = query.filter(devices::fingerprint.eq(value));
    } else if let Some(value) = serial {
        query = query.filter(devices::serial.eq(value));
    }
    let Some(device) = query
        .select((
            devices::id,
            devices::serial,
            devices::agent_id,
            devices::model,
        ))
        .first::<(String, String, Option<String>, Option<String>)>(conn)
        .optional()?
    else {
        return Ok(DeviceTargetContext::default());
    };
    if serial.is_some_and(|value| value != device.1) {
        return Ok(DeviceTargetContext::default());
    }
    let group_ids = device_group_relations::table
        .filter(device_group_relations::device_id.eq(&device.0))
        .select(device_group_relations::group_id)
        .load::<String>(conn)?;
    Ok(DeviceTargetContext {
        id: Some(device.0),
        serial: Some(device.1),
        agent_id: device.2,
        group_ids,
        model: device.3,
    })
}

fn target_score(version: &AppVersion, context: &DeviceTargetContext) -> Option<i32> {
    match version.target_scope.as_str() {
        "all" => Some(0),
        "agent"
            if version.target_id.is_some()
                && context.agent_id.as_deref() == version.target_id.as_deref() =>
        {
            Some(1)
        }
        "group"
            if context
                .group_ids
                .iter()
                .any(|id| Some(id.as_str()) == version.target_id.as_deref()) =>
        {
            Some(2)
        }
        "device"
            if match &version.target_ids {
                Some(values) => values.as_array().is_some_and(|ids| {
                    ids.iter().filter_map(|id| id.as_str()).any(|id| {
                        context.id.as_deref() == Some(id) || context.serial.as_deref() == Some(id)
                    })
                }),
                None => {
                    version.target_id.is_some()
                        && (context.id.as_deref() == version.target_id.as_deref()
                            || context.serial.as_deref() == version.target_id.as_deref())
                }
            } =>
        {
            Some(3)
        }
        _ => None,
    }
}

fn model_matches(
    version: &AppVersion,
    context: &DeviceTargetContext,
    requested_model: Option<&str>,
) -> bool {
    let wanted = version
        .device_model
        .as_deref()
        .map(str::trim)
        .filter(|v| !v.is_empty());
    let actual = context
        .model
        .as_deref()
        .map(str::trim)
        .filter(|v| !v.is_empty())
        .or(requested_model.map(str::trim).filter(|v| !v.is_empty()));
    wanted.is_none() || actual == wanted
}

// ==========================================
// App端接口 - 版本检查
// ==========================================

/// App端检查版本更新（公开接口，无需认证）
pub async fn check_version(
    pool: web::Data<DbPool>,
    req: web::Json<serde_json::Value>,
) -> Result<HttpResponse> {
    let mut conn = pool.get().map_err(|e| {
        actix_web::error::ErrorInternalServerError(format!("数据库连接失败: {}", e))
    })?;

    let current_version_code = req["current_version_code"].as_i64().unwrap_or(0) as i32;
    let hardware = normalize_hardware(req["hardware"].as_str());
    let signing_sha256 = normalize_sha256(req["signing_sha256"].as_str());
    let target_context = load_target_context(
        &mut conn,
        req["device_serial"].as_str(),
        req["device_fingerprint"].as_str(),
    )
    .map_err(|e| actix_web::error::ErrorInternalServerError(format!("查询设备目标失败: {e}")))?;
    let requested_model = req["device_model"].as_str();

    let candidates = app_versions::table
        .filter(app_versions::status.eq("published"))
        .filter(app_versions::version_code.gt(current_version_code))
        .load::<AppVersion>(&mut conn)
        .map_err(|e| actix_web::error::ErrorInternalServerError(format!("查询版本失败: {e}")))?;
    let latest_version = candidates
        .into_iter()
        .filter(|v| {
            target_score(v, &target_context).is_some()
                && model_matches(v, &target_context, requested_model)
                && hardware_matches(v, &hardware, signing_sha256.as_deref())
        })
        .max_by_key(|v| {
            (
                v.version_code,
                target_score(v, &target_context),
                v.hardware == hardware,
                v.device_model.is_some(),
                v.published_at,
                v.id.clone(),
            )
        });

    match latest_version {
        Some(version) => {
            let response = VersionCheckResponse {
                version_name: version.version_name.clone(),
                version_code: version.version_code,
                hardware: version.hardware.clone(),
                signing_sha256: version.signing_sha256.clone(),
                target_scope: version.target_scope.clone(),
                target_id: version.target_id.clone(),
                target_ids: version.target_ids.clone(),
                device_model: version.device_model.clone(),
                download_url: version.download_url.clone(),
                file_size: version.file_size,
                md5: version.md5.clone(),
                sha256: version.sha256.clone(),
                release_notes: version.release_notes.clone().unwrap_or_default(),
                force_update: version.force_update != 0,
                min_supported_version: version.min_supported_version,
                has_update: true,
            };

            Ok(HttpResponse::Ok().json(response))
        }
        None => Ok(HttpResponse::Ok().json(serde_json::json!({
            "has_update": false,
            "message": "当前已是最新版本"
        }))),
    }
}

// ==========================================
// 管理端接口 - 版本管理
// ==========================================

/// 获取版本列表（分页）
#[derive(serde::Deserialize)]
pub struct VersionQuery {
    pub page: Option<i64>,
    pub page_size: Option<i64>,
    pub status: Option<String>,
}
impl VersionQuery {
    fn pagination(&self) -> Result<(i64, i64)> {
        let page = self.page.unwrap_or(1);
        let size = self.page_size.unwrap_or(20);
        if !(1..=1_000_000).contains(&page) || !(1..=100).contains(&size) {
            return Err(actix_web::error::ErrorBadRequest("分页参数超出范围"));
        }
        Ok((page, size))
    }
}

pub async fn list_versions(
    pool: web::Data<DbPool>,
    query: web::Query<VersionQuery>,
) -> Result<HttpResponse> {
    let mut conn = pool.get().map_err(|e| {
        actix_web::error::ErrorInternalServerError(format!("数据库连接失败: {}", e))
    })?;

    let (page, page_size) = query.pagination()?;
    let offset = (page - 1) * page_size;

    let mut query_builder = app_versions::table.into_boxed();
    let mut count_builder = app_versions::table.into_boxed();

    // 按状态筛选
    if let Some(status) = query.status.as_deref() {
        if !status.is_empty() && status != "all" {
            query_builder = query_builder.filter(app_versions::status.eq(status));
            count_builder = count_builder.filter(app_versions::status.eq(status));
        }
    }

    // 查询总数
    let total = count_builder
        .count()
        .get_result::<i64>(&mut conn)
        .map_err(|e| {
            actix_web::error::ErrorInternalServerError(format!("查询版本总数失败: {}", e))
        })?;

    // 查询数据
    let versions = query_builder
        .order(app_versions::created_at.desc())
        .limit(page_size)
        .offset(offset)
        .load::<AppVersion>(&mut conn)
        .map_err(|e| {
            actix_web::error::ErrorInternalServerError(format!("查询版本列表失败: {}", e))
        })?;

    let response = VersionListResponse {
        versions,
        total,
        page,
        page_size,
    };

    Ok(HttpResponse::Ok().json(response))
}

pub async fn get_version_statistics(pool: web::Data<DbPool>) -> Result<HttpResponse> {
    let mut conn = pool.get().map_err(|e| {
        actix_web::error::ErrorInternalServerError(format!("数据库连接失败: {}", e))
    })?;

    let total = app_versions::table
        .count()
        .get_result::<i64>(&mut conn)
        .map_err(|e| {
            actix_web::error::ErrorInternalServerError(format!("查询版本总数失败: {}", e))
        })?;

    let published = app_versions::table
        .filter(app_versions::status.eq("published"))
        .count()
        .get_result::<i64>(&mut conn)
        .map_err(|e| {
            actix_web::error::ErrorInternalServerError(format!("查询已发布版本数失败: {}", e))
        })?;

    let draft = app_versions::table
        .filter(app_versions::status.eq("draft"))
        .count()
        .get_result::<i64>(&mut conn)
        .map_err(|e| {
            actix_web::error::ErrorInternalServerError(format!("查询草稿版本数失败: {}", e))
        })?;

    let archived = app_versions::table
        .filter(app_versions::status.eq("archived"))
        .count()
        .get_result::<i64>(&mut conn)
        .map_err(|e| {
            actix_web::error::ErrorInternalServerError(format!("查询归档版本数失败: {}", e))
        })?;

    Ok(HttpResponse::Ok().json(serde_json::json!({
        "total": total,
        "published": published,
        "draft": draft,
        "archived": archived
    })))
}

/// 创建新版本
pub async fn create_version(
    pool: web::Data<DbPool>,
    req: web::Json<serde_json::Value>,
) -> Result<HttpResponse> {
    let mut conn = pool.get().map_err(|e| {
        actix_web::error::ErrorInternalServerError(format!("数据库连接失败: {}", e))
    })?;

    let version_name = req["version_name"]
        .as_str()
        .ok_or_else(|| actix_web::error::ErrorBadRequest("缺少version_name参数"))?;

    let version_code = req["version_code"]
        .as_i64()
        .ok_or_else(|| actix_web::error::ErrorBadRequest("缺少version_code参数"))?
        as i32;

    let download_url = req["download_url"]
        .as_str()
        .ok_or_else(|| actix_web::error::ErrorBadRequest("缺少download_url参数"))?;

    let md5 = req["md5"]
        .as_str()
        .ok_or_else(|| actix_web::error::ErrorBadRequest("缺少md5参数"))?;
    let hardware = normalize_hardware(req["hardware"].as_str());
    let signing_sha256 = normalize_sha256(req["signing_sha256"].as_str());
    let target_scope = normalize_target_scope(req["target_scope"].as_str())?;
    let (target_id, target_ids) = validate_version_targets(&mut conn, target_scope, &req)?;
    let device_model = req["device_model"]
        .as_str()
        .map(str::trim)
        .filter(|v| !v.is_empty())
        .map(str::to_string);

    // 同一硬件下版本号不能重复；HW81/HW82 可使用相同 version_code。
    let existing = app_versions::table
        .filter(app_versions::version_code.eq(version_code))
        .filter(app_versions::hardware.eq(&hardware))
        .first::<AppVersion>(&mut conn)
        .optional()
        .map_err(|e| actix_web::error::ErrorInternalServerError(format!("查询版本失败: {}", e)))?;

    if existing.is_some() {
        return Ok(HttpResponse::BadRequest().json(serde_json::json!({
            "error": "该硬件目标下版本号已存在"
        })));
    }

    let now = Utc::now().timestamp_millis();
    let id = Uuid::new_v4().to_string();
    let new_version = NewAppVersion {
        id: id.clone(),
        version_name: version_name.to_string(),
        version_code,
        hardware,
        signing_sha256,
        target_scope: target_scope.to_string(),
        target_id,
        target_ids,
        device_model,
        download_url: download_url.to_string(),
        file_size: req["file_size"].as_i64().unwrap_or(0),
        md5: md5.to_string(),
        sha256: req["sha256"].as_str().map(|s| s.to_string()),
        release_notes: req["release_notes"].as_str().map(|s| s.to_string()),
        force_update: if req["force_update"].as_bool().unwrap_or(false)
            || req["force_update"].as_i64().unwrap_or(0) != 0
        {
            1
        } else {
            0
        },
        min_supported_version: req["min_supported_version"].as_i64().map(|v| v as i32),
        status: "draft".to_string(),
        published_at: None,
        created_by: req["created_by"].as_str().map(|s| s.to_string()),
        created_at: now,
        updated_at: now,
    };

    diesel::insert_into(app_versions::table)
        .values(&new_version)
        .execute(&mut conn)
        .map_err(|e| actix_web::error::ErrorInternalServerError(format!("创建版本失败: {}", e)))?;

    Ok(HttpResponse::Created().json(serde_json::json!({
        "success": true,
        "id": id,
        "message": "版本创建成功"
    })))
}

/// 上传 APK 文件
pub async fn upload_apk(req: HttpRequest, payload: web::Payload) -> Result<HttpResponse> {
    let upload = crate::uploads::receive(
        &req,
        payload,
        Path::new("/var/www/downloads"),
        512 * 1024 * 1024,
    )
    .await?;
    let server_base = std::env::var("SERVER_BASE_URL").unwrap_or_else(|_| {
        let info = req.connection_info();
        format!("{}://{}", info.scheme(), info.host())
    });
    let url = format!(
        "{}/downloads/{}",
        server_base.trim_end_matches('/'),
        upload.relative_path
    );
    let path = upload.path.clone();
    let filename = upload.filename.clone();
    let inspected = web::block(move || {
        let manifest = crate::apk_manifest::read(&path)?;
        anyhow::ensure!(
            manifest.package == "com.hsvj.engine",
            "APK 包名必须为 com.hsvj.engine"
        );
        anyhow::ensure!(
            matches!(manifest.hardware.as_str(), "hw81" | "hw82"),
            "APK 未声明有效硬件型号"
        );
        let inferred = parse_apk_filename(&filename);
        if let Some((name, hardware)) = inferred {
            anyhow::ensure!(
                manifest.version_name == name,
                "文件名版本与 APK 内实际版本不一致"
            );
            if let Some(hardware) = hardware {
                anyhow::ensure!(
                    manifest.hardware == hardware,
                    "文件名硬件与 APK 内硬件不一致"
                );
                return Ok::<_, anyhow::Error>((manifest, hardware));
            }
        }
        let hardware = normalize_hardware(Some(&manifest.hardware));
        Ok((manifest, hardware))
    })
    .await;
    let (manifest, hardware) = match inspected {
        Ok(Ok(result)) => result,
        error => {
            let _ = tokio::fs::remove_file(&upload.path).await;
            if let Some(parent) = upload.path.parent() {
                let _ = tokio::fs::remove_dir(parent).await;
            }
            let message = match error {
                Ok(Err(e)) => format!("APK 解析失败: {e}"),
                _ => "APK 解析任务失败".to_string(),
            };
            return Ok(HttpResponse::BadRequest()
                .json(serde_json::json!({"success":false,"message":message})));
        }
    };
    Ok(
        HttpResponse::Ok().json(serde_json::json!({"success":true,"download_url":url,
        "filename":upload.filename,"file_size":upload.size,"md5":upload.md5,"sha256":upload.sha256,
        "version_name":manifest.version_name,"version_code":manifest.version_code,
        "hardware":hardware,"package_name":manifest.package})),
    )
}

fn parse_apk_filename(filename: &str) -> Option<(String, Option<String>)> {
    let stem = filename.get(..filename.len().checked_sub(4)?)?;
    if !filename
        .get(filename.len() - 4..)?
        .eq_ignore_ascii_case(".apk")
    {
        return None;
    }
    let parts: Vec<&str> = stem.split(['-', '_']).collect();
    let version = parts.iter().position(|part| {
        let value = part.trim_start_matches(['v', 'V']);
        let segments: Vec<&str> = value.split('.').collect();
        (2..=3).contains(&segments.len())
            && segments
                .iter()
                .all(|s| !s.is_empty() && s.chars().all(|c| c.is_ascii_digit()))
    })?;
    let name = parts[version].trim_start_matches(['v', 'V']).to_string();
    let hardware = parts
        .iter()
        .skip(version + 1)
        .map(|s| s.to_ascii_lowercase())
        .find(|s| matches!(s.as_str(), "hw81" | "hw82" | "universal"));
    Some((name, hardware))
}

pub async fn update_version(
    pool: web::Data<DbPool>,
    path: web::Path<String>,
    req: web::Json<serde_json::Value>,
) -> Result<HttpResponse> {
    let mut conn = pool.get().map_err(|e| {
        actix_web::error::ErrorInternalServerError(format!("数据库连接失败: {}", e))
    })?;
    let id = path.into_inner();
    let now = Utc::now().timestamp_millis();
    let force_update_value = if req["force_update"].as_bool().unwrap_or(false)
        || req["force_update"].as_i64().unwrap_or(0) != 0
    {
        1
    } else {
        0
    };
    let hardware = normalize_hardware(req["hardware"].as_str());
    let signing_sha256 = normalize_sha256(req["signing_sha256"].as_str());
    let target_scope = normalize_target_scope(req["target_scope"].as_str())?;
    let (target_id, target_ids) = validate_version_targets(&mut conn, target_scope, &req)?;
    let device_model = req["device_model"]
        .as_str()
        .map(str::trim)
        .filter(|v| !v.is_empty())
        .map(str::to_string);
    let affected = diesel::update(app_versions::table.filter(app_versions::id.eq(&id)))
        .set((
            app_versions::version_name
                .eq(req["version_name"].as_str().unwrap_or_default().to_string()),
            app_versions::version_code.eq(req["version_code"].as_i64().unwrap_or(0) as i32),
            app_versions::hardware.eq(hardware),
            app_versions::signing_sha256.eq(signing_sha256),
            app_versions::target_scope.eq(target_scope),
            app_versions::target_id.eq(target_id),
            app_versions::target_ids.eq(target_ids),
            app_versions::device_model.eq(device_model),
            app_versions::download_url
                .eq(req["download_url"].as_str().unwrap_or_default().to_string()),
            app_versions::file_size.eq(req["file_size"].as_i64().unwrap_or(0)),
            app_versions::md5.eq(req["md5"].as_str().unwrap_or_default().to_string()),
            app_versions::sha256.eq(req["sha256"].as_str().map(|s| s.to_string())),
            app_versions::release_notes.eq(req["release_notes"].as_str().map(|s| s.to_string())),
            app_versions::force_update.eq(force_update_value),
            app_versions::min_supported_version
                .eq(req["min_supported_version"].as_i64().map(|v| v as i32)),
            app_versions::updated_at.eq(now),
        ))
        .execute(&mut conn)
        .map_err(|e| actix_web::error::ErrorInternalServerError(format!("更新版本失败: {}", e)))?;
    Ok(HttpResponse::Ok().json(serde_json::json!({ "success": affected > 0, "message": if affected > 0 { "版本更新成功" } else { "版本不存在" } })))
}

pub async fn publish_version(
    pool: web::Data<DbPool>,
    path: web::Path<String>,
) -> Result<HttpResponse> {
    let mut conn = pool.get().map_err(|e| {
        actix_web::error::ErrorInternalServerError(format!("数据库连接失败: {}", e))
    })?;
    let id = path.into_inner();
    let now = Utc::now().timestamp_millis();
    let affected = diesel::update(app_versions::table.filter(app_versions::id.eq(&id)))
        .set((
            app_versions::status.eq("published"),
            app_versions::published_at.eq(Some(now)),
            app_versions::updated_at.eq(now),
        ))
        .execute(&mut conn)
        .map_err(|e| actix_web::error::ErrorInternalServerError(format!("发布版本失败: {}", e)))?;
    Ok(HttpResponse::Ok().json(serde_json::json!({ "success": affected > 0, "message": if affected > 0 { "发布成功" } else { "版本不存在" } })))
}

pub async fn archive_version(
    pool: web::Data<DbPool>,
    path: web::Path<String>,
) -> Result<HttpResponse> {
    let mut conn = pool.get().map_err(|e| {
        actix_web::error::ErrorInternalServerError(format!("数据库连接失败: {}", e))
    })?;
    let id = path.into_inner();
    let now = Utc::now().timestamp_millis();
    let affected = diesel::update(app_versions::table.filter(app_versions::id.eq(&id)))
        .set((
            app_versions::status.eq("archived"),
            app_versions::updated_at.eq(now),
        ))
        .execute(&mut conn)
        .map_err(|e| actix_web::error::ErrorInternalServerError(format!("归档版本失败: {}", e)))?;
    Ok(HttpResponse::Ok().json(serde_json::json!({ "success": affected > 0, "message": if affected > 0 { "归档成功" } else { "版本不存在" } })))
}

pub async fn delete_version(
    pool: web::Data<DbPool>,
    path: web::Path<String>,
) -> Result<HttpResponse> {
    let mut conn = pool.get().map_err(|e| {
        actix_web::error::ErrorInternalServerError(format!("数据库连接失败: {}", e))
    })?;
    let id = path.into_inner();
    let affected = diesel::delete(app_versions::table.filter(app_versions::id.eq(&id)))
        .execute(&mut conn)
        .map_err(|e| actix_web::error::ErrorInternalServerError(format!("删除版本失败: {}", e)))?;
    Ok(HttpResponse::Ok().json(serde_json::json!({ "success": affected > 0, "message": if affected > 0 { "删除成功" } else { "版本不存在" } })))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn numeric_url_pagination() {
        let q = web::Query::<VersionQuery>::from_query("page=2&page_size=100").unwrap();
        assert_eq!(q.pagination().unwrap(), (2, 100));
        assert!(web::Query::<VersionQuery>::from_query("page=0")
            .unwrap()
            .pagination()
            .is_err());
    }

    #[test]
    fn apk_filename_metadata_is_inferred() {
        assert_eq!(
            parse_apk_filename("hsvj-engine-3.7.5-hw81.apk"),
            Some(("3.7.5".to_string(), Some("hw81".to_string())))
        );
        assert_eq!(
            parse_apk_filename("hsvj-engine-v4.2.apk"),
            Some(("4.2".to_string(), None))
        );
        assert_eq!(parse_apk_filename("release.apk"), None);
        assert_eq!(parse_apk_filename("x"), None);
        assert_eq!(
            parse_apk_filename("hsvj-engine-3.7.6-hw82.APK"),
            Some(("3.7.6".into(), Some("hw82".into())))
        );
    }

    fn version(scope: &str, target: Option<&str>, model: Option<&str>) -> AppVersion {
        serde_json::from_value(serde_json::json!({
            "id":"release", "version_name":"3.7.6", "version_code":2665,
            "hardware":"hw81", "signing_sha256":null,
            "target_scope":scope, "target_id":target, "device_model":model,
            "download_url":"/downloads/release.apk", "file_size":123,
            "md5":"hash", "sha256":null, "release_notes":null,
            "force_update":0, "min_supported_version":null, "status":"published",
            "published_at":1, "created_by":null, "created_at":1, "updated_at":1
        }))
        .unwrap()
    }

    #[test]
    fn update_scopes_and_model_filters_do_not_cross_targets() {
        let device = DeviceTargetContext {
            id: Some("device-a".into()),
            serial: Some("H1001".into()),
            agent_id: Some("agent-a".into()),
            group_ids: vec!["group-a".into()],
            model: Some("H6_POR".into()),
        };
        for (scope, target, score) in [
            ("all", None, 0),
            ("agent", Some("agent-a"), 1),
            ("group", Some("group-a"), 2),
            ("device", Some("device-a"), 3),
            ("device", Some("H1001"), 3),
        ] {
            let release = version(scope, target, Some("H6_POR"));
            assert_eq!(target_score(&release, &device), Some(score));
            assert!(model_matches(&release, &device, None));
            if scope != "all" {
                assert_eq!(
                    target_score(&release, &DeviceTargetContext::default()),
                    None
                );
                assert_eq!(
                    target_score(&version(scope, Some("other"), None), &device),
                    None
                );
            }
        }
        assert!(!model_matches(
            &version("all", None, Some("rk3566_r")),
            &device,
            Some("rk3566_r")
        ));
        assert!(model_matches(&version("all", None, None), &device, None));
        assert!(!model_matches(
            &version("all", None, Some("H6_POR")),
            &DeviceTargetContext::default(),
            None
        ));
        assert!(model_matches(
            &version("all", None, Some("H6_POR")),
            &DeviceTargetContext::default(),
            Some("H6_POR")
        ));
        assert!(normalize_target_scope(Some("unknown")).is_err());
    }

    #[test]
    fn hardware_and_signature_constraints_are_enforced() {
        let mut release = version("all", None, None);
        assert!(hardware_matches(&release, "hw81", None));
        assert!(!hardware_matches(&release, "hw82", None));
        release.signing_sha256 = Some("AA:BB".into());
        assert!(!hardware_matches(&release, "hw81", None));
        assert!(!hardware_matches(&release, "hw81", Some("ccdd")));
        assert!(hardware_matches(&release, "hw81", Some("aabb")));
        release.hardware = "universal".into();
        assert!(hardware_matches(&release, "hw82", Some("aabb")));
    }

    #[test]
    fn device_target_lists_validate_types_limits_and_legacy_inputs() {
        use serde_json::json;
        assert_eq!(
            device_target_values(&json!({"target_ids":[" a ","b","a"]})).unwrap(),
            vec!["a", "b"]
        );
        assert_eq!(
            device_target_values(&json!({"target_id":"H1001"})).unwrap(),
            vec!["H1001"]
        );
        assert_eq!(
            device_target_values(&json!({"target_ids":null,"target_id":"H1001"})).unwrap(),
            vec!["H1001"]
        );
        for value in [
            json!({}),
            json!({"target_ids":[]}),
            json!({"target_ids":"a"}),
            json!({"target_ids":[1]}),
            json!({"target_ids":[""]}),
            json!({"target_ids":["x".repeat(129)]}),
            json!({"target_ids":vec!["x";1001]}),
        ] {
            assert!(device_target_values(&value).is_err(), "{value}");
        }
        assert!(device_target_values(&json!({"target_ids":[],"target_id":"H1001"})).is_err());
    }

    #[test]
    fn every_selected_device_matches_and_other_devices_do_not() {
        let mut release = version("device", Some("legacy-device"), None);
        release.target_ids = Some(serde_json::json!(["device-a", "H1002"]));
        for device in [
            DeviceTargetContext {
                id: Some("device-a".into()),
                ..Default::default()
            },
            DeviceTargetContext {
                serial: Some("H1002".into()),
                ..Default::default()
            },
        ] {
            assert_eq!(target_score(&release, &device), Some(3));
        }
        for device in [
            DeviceTargetContext::default(),
            DeviceTargetContext {
                id: Some("other-device".into()),
                ..Default::default()
            },
            DeviceTargetContext {
                id: Some("legacy-device".into()),
                ..Default::default()
            },
        ] {
            assert_eq!(target_score(&release, &device), None);
        }
        release.target_ids = Some(serde_json::json!([]));
        assert_eq!(
            target_score(
                &release,
                &DeviceTargetContext {
                    id: Some("legacy-device".into()),
                    ..Default::default()
                }
            ),
            None
        );
        release.target_ids = None;
        assert_eq!(
            target_score(
                &release,
                &DeviceTargetContext {
                    id: Some("legacy-device".into()),
                    ..Default::default()
                }
            ),
            Some(3)
        );
    }
}
