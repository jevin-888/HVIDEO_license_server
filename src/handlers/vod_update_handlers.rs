use actix_web::{web, HttpRequest, HttpResponse, Result};
use calamine::{open_workbook_auto, Data, Reader};
use chrono::Utc;
use diesel::prelude::*;
use diesel::sql_types::BigInt;
use serde::Deserialize;
use std::fs;
use std::path::Path;
use uuid::Uuid;

use crate::db::DbPool;
use crate::models::vod_update::*;
use crate::schema::{cloud_vod_songs, vod_update_files, vod_update_packages};

const VOD_UPDATE_DIR: &str = "/var/www/vod-updates";

fn retirement_capable(req: &HttpRequest) -> bool {
    req.headers()
        .get("X-HVideo-Update-Capabilities")
        .and_then(|v| v.to_str().ok())
        .is_some_and(|v| v.split(',').any(|part| part.trim() == "song-retirement-v1"))
}

fn ensure_retirement_editable(conn: &mut crate::db::DbConnection, id: &str) -> Result<()> {
    let package = vod_update_packages::table
        .find(id)
        .first::<VodUpdatePackage>(conn)
        .map_err(actix_web::error::ErrorInternalServerError)?;
    if package.package_type == "retirement" && package.published_at.is_some() {
        return Err(
            actix_web::error::ErrorBadRequest("歌曲下架包发布后不可修改，请创建新下架包").into(),
        );
    }
    Ok(())
}

fn is_video_file(name: &str) -> bool {
    Path::new(name)
        .extension()
        .and_then(|v| v.to_str())
        .is_some_and(|ext| {
            matches!(
                ext.to_ascii_lowercase().as_str(),
                "hvideo" | "mp4" | "mpg" | "mpeg" | "avi" | "mkv" | "mov" | "ts"
            )
        })
}

fn package_kind(conn: &mut crate::db::DbConnection, id: &str) -> Result<String> {
    vod_update_packages::table
        .find(id)
        .select(vod_update_packages::package_type)
        .first::<String>(conn)
        .optional()
        .map_err(actix_web::error::ErrorInternalServerError)?
        .ok_or_else(|| actix_web::error::ErrorNotFound("更新包不存在"))
}

pub(crate) fn check_package_file(kind: &str, name: &str, role: &str) -> Result<()> {
    if kind == "video" && (role != "video" || !is_video_file(name)) {
        return Err(actix_web::error::ErrorBadRequest(
            "视频版本更新只允许视频文件，不支持上传歌曲数据库",
        ));
    }
    if kind == "retirement" {
        let ext = Path::new(name)
            .extension()
            .and_then(|v| v.to_str())
            .unwrap_or("")
            .to_ascii_lowercase();
        if role != "source" || !matches!(ext.as_str(), "xlsx" | "xls" | "csv" | "txt") {
            return Err(actix_web::error::ErrorBadRequest(
                "歌曲下架包只允许上传一个 Excel、CSV 或 TXT 编号表",
            ));
        }
    }
    Ok(())
}

fn check_package_publication(conn: &mut crate::db::DbConnection, id: &str) -> Result<()> {
    let files = vod_update_files::table
        .filter(vod_update_files::package_id.eq(Some(id)))
        .load::<VodUpdateFile>(conn)
        .map_err(actix_web::error::ErrorInternalServerError)?;
    check_unique_file_names(files.iter().map(|file| file.file_name.as_str()))?;
    let kind = package_kind(conn, id)?;
    if kind == "video" {
        if files.is_empty() {
            return Err(actix_web::error::ErrorBadRequest(
                "请先上传视频再发布视频版本更新",
            ));
        }
        for file in &files {
            check_package_file("video", &file.file_name, &file.file_role)?;
        }
    }
    if kind == "retirement" {
        if files.len() != 1 {
            return Err(actix_web::error::ErrorBadRequest(
                "歌曲下架包必须包含一个编号表",
            ));
        }
        check_package_file("retirement", &files[0].file_name, &files[0].file_role)?;
        if files[0].import_status != "imported" {
            return Err(actix_web::error::ErrorBadRequest("请先导入歌曲下架编号表").into());
        }
        let count: i64 = cloud_vod_songs::table
            .filter(cloud_vod_songs::package_id.eq(id))
            .filter(cloud_vod_songs::source_file_id.eq(&files[0].id))
            .count()
            .get_result(conn)
            .map_err(actix_web::error::ErrorInternalServerError)?;
        if count == 0 {
            return Err(actix_web::error::ErrorBadRequest(
                "请先导入歌曲下架编号表，再发布更新包",
            ));
        }
    }
    Ok(())
}

// Client downloads share one directory, including on case-insensitive Windows.
fn check_unique_file_names<'a>(names: impl IntoIterator<Item = &'a str>) -> Result<()> {
    let mut seen = std::collections::HashSet::new();
    for name in names {
        if !seen.insert(name.to_lowercase()) {
            let message = format!(
                "更新包已存在同名文件：{name}。请勿重复上传；需要替换时，请先在详情中移除原文件。"
            );
            return Err(actix_web::error::InternalError::from_response(
                message.clone(),
                HttpResponse::BadRequest().json(serde_json::json!({"code":400,"message":message})),
            )
            .into());
        }
    }
    Ok(())
}

fn check_new_file_name(conn: &mut crate::db::DbConnection, id: &str, name: &str) -> Result<()> {
    let names = vod_update_files::table
        .filter(vod_update_files::package_id.eq(Some(id)))
        .select(vod_update_files::file_name)
        .load::<String>(conn)
        .map_err(actix_web::error::ErrorInternalServerError)?;
    check_unique_file_names(
        names
            .iter()
            .map(String::as_str)
            .chain(std::iter::once(name)),
    )
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UploadPackageQuery {
    package_id: Option<String>,
}

#[derive(Deserialize)]
pub struct CreateVodPackageRequest {
    pub package_name: String,
    pub package_type: Option<String>,
    pub version_code: i64,
    pub description: Option<String>,
    pub target_scope: Option<String>,
    pub target_machines: Option<serde_json::Value>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct UpdateVodPackageRequest {
    pub package_name: Option<String>,
    pub package_type: Option<String>,
    pub version_code: Option<i64>,
    pub description: Option<String>,
    pub target_scope: Option<String>,
    pub target_machines: Option<serde_json::Value>,
}

#[derive(Debug, thiserror::Error)]
pub(crate) enum PackageEditError {
    #[error(transparent)]
    Database(#[from] diesel::result::Error),
    #[error(transparent)]
    Request(#[from] actix_web::Error),
}

impl PackageEditError {
    pub(crate) fn into_http(self) -> actix_web::Error {
        match self {
            Self::Request(error) => error,
            Self::Database(error) => actix_web::error::ErrorInternalServerError(error),
        }
    }
}

pub(crate) fn lock_package_kind(conn: &mut crate::db::DbConnection, id: &str) -> Result<String> {
    let package = vod_update_packages::table
        .find(id)
        .for_update()
        .first::<VodUpdatePackage>(conn)
        .optional()
        .map_err(actix_web::error::ErrorInternalServerError)?
        .ok_or_else(|| actix_web::error::ErrorNotFound("更新包不存在"))?;
    if package.package_type == "retirement" && package.published_at.is_some() {
        return Err(
            actix_web::error::ErrorBadRequest("歌曲下架包发布后不可修改，请创建新下架包").into(),
        );
    }
    Ok(package.package_type)
}

pub async fn update_vod_update_package(
    pool: web::Data<DbPool>,
    http_req: HttpRequest,
    path: web::Path<String>,
    req: web::Json<UpdateVodPackageRequest>,
) -> Result<HttpResponse> {
    let mut conn = pool
        .get()
        .map_err(actix_web::error::ErrorInternalServerError)?;
    if let Err(response) = crate::handlers::legacy_handlers::require_admin(&http_req, &mut conn) {
        return Ok(response);
    }
    let id = path.into_inner();
    let package = conn.transaction::<VodUpdatePackage, PackageEditError, _>(|conn| {
        let mut package = vod_update_packages::table.find(&id).for_update()
            .first::<VodUpdatePackage>(conn).optional()
            .map_err(actix_web::error::ErrorInternalServerError)?
            .ok_or_else(|| actix_web::error::ErrorNotFound("更新包不存在"))?;
        if package.package_type == "retirement" && package.published_at.is_some() {
            return Err(actix_web::error::ErrorBadRequest("歌曲下架包发布后不可修改，请创建新下架包").into());
        }
        let previous_kind = package.package_type.clone();
        if req.target_scope.is_some() || req.target_machines.is_some() {
            let scope = req.target_scope.as_deref().unwrap_or(&package.target_scope);
            let machines = if scope == "all" && req.target_scope.is_some() && req.target_machines.is_none() {
                None
            } else { req.target_machines.as_ref().or(package.target_machines.as_ref()) };
            let targets = crate::vod_audience::validate(conn, scope, machines)?;
            package.target_scope = scope.to_string();
            package.target_machines = targets;
        }
        if let Some(name) = &req.package_name {
            let name = name.trim();
            if name.is_empty() || name.chars().count() > 255 {
                return Err(actix_web::error::ErrorBadRequest("更新包名称不能为空且不能超过 255 个字符").into());
            }
            package.package_name = name.to_string();
        }
        if let Some(kind) = &req.package_type {
            if !matches!(kind.as_str(), "base" | "incremental" | "video" | "retirement") {
                return Err(actix_web::error::ErrorBadRequest("请选择基础包、增量包、视频版本更新或歌曲下架").into());
            }
            if kind == "retirement" && package.published_at.is_some() {
                return Err(actix_web::error::ErrorBadRequest("已发布更新包不能改为歌曲下架").into());
            }
            package.package_type = kind.clone();
        }
        if let Some(version) = req.version_code {
            if version <= 0 {
                return Err(actix_web::error::ErrorBadRequest("版本号必须为正整数").into());
            }
            package.version_code = version;
        }
        if let Some(description) = &req.description {
            package.description = if description.trim().is_empty() { None } else { Some(description.trim().to_string()) };
        }
        if package.package_type == "video" {
            let files = vod_update_files::table.filter(vod_update_files::package_id.eq(Some(&id)))
                .load::<VodUpdateFile>(conn).map_err(actix_web::error::ErrorInternalServerError)?;
            if files.iter().any(|file| check_package_file("video", &file.file_name, &file.file_role).is_err()) {
                return Err(actix_web::error::ErrorBadRequest("包内含源数据库或非视频文件，请先在“详情”中移除这些文件，再改为视频版本更新；已有视频无需重新上传").into());
            }
            if package.status == "published" && files.is_empty() {
                return Err(actix_web::error::ErrorBadRequest("已发布的更新包至少需要一个视频，才能改为视频版本更新").into());
            }
        }
        if package.package_type == "retirement" {
            let files = vod_update_files::table.filter(vod_update_files::package_id.eq(Some(&id)))
                .load::<VodUpdateFile>(conn).map_err(actix_web::error::ErrorInternalServerError)?;
            if files.len() > 1 || files.iter().any(|file| check_package_file("retirement", &file.file_name, &file.file_role).is_err()) {
                return Err(actix_web::error::ErrorBadRequest("改为歌曲下架前，请先移除其他文件").into());
            }
        }
        package.updated_at = Utc::now().timestamp_millis();
        if previous_kind != package.package_type && (previous_kind == "retirement" || package.package_type == "retirement") {
            diesel::delete(cloud_vod_songs::table.filter(cloud_vod_songs::package_id.eq(&id))).execute(conn)?;
            diesel::update(vod_update_files::table.filter(vod_update_files::package_id.eq(Some(&id))))
                .set((vod_update_files::import_status.eq("uploaded"),vod_update_files::imported_at.eq(None::<i64>))).execute(conn)?;
            recalculate_package_stats(conn, &id, package.updated_at)?;
        }
        diesel::update(vod_update_packages::table.find(&id)).set((
            vod_update_packages::package_name.eq(&package.package_name),
            vod_update_packages::package_type.eq(&package.package_type),
            vod_update_packages::version_code.eq(package.version_code),
            vod_update_packages::description.eq(&package.description),
            vod_update_packages::updated_at.eq(package.updated_at),
            vod_update_packages::target_scope.eq(&package.target_scope),
            vod_update_packages::target_machines.eq(&package.target_machines),
        )).execute(conn).map_err(actix_web::error::ErrorInternalServerError)?;
        Ok(package)
    }).map_err(PackageEditError::into_http)?;
    Ok(HttpResponse::Ok().json(serde_json::json!({"code":0,"data":package})))
}

#[derive(Deserialize)]
pub struct BindFilesRequest {
    pub file_ids: Vec<String>,
}

#[derive(Deserialize)]
pub struct CheckVodUpdateRequest {
    pub current_version_code: i64,
    pub package_type: Option<String>,
}

#[derive(Deserialize)]
pub struct UpdatePackageStatusRequest {
    pub status: String,
}

pub(crate) fn server_base_url(req: &HttpRequest) -> String {
    std::env::var("SERVER_BASE_URL").ok().unwrap_or_else(|| {
        let connection_info = req.connection_info();
        format!("{}://{}", connection_info.scheme(), connection_info.host())
    })
}

pub(crate) fn detect_file_role(file_name: &str) -> String {
    let lower = file_name.to_ascii_lowercase();
    if lower.ends_with(".txt")
        || lower.ends_with(".csv")
        || lower.ends_with(".sxls")
        || lower.ends_with(".xls")
        || lower.ends_with(".xlsx")
    {
        "source".to_string()
    } else {
        "video".to_string()
    }
}

fn parse_source_line(
    line: &str,
) -> Option<(
    String,
    String,
    Option<String>,
    Option<String>,
    Option<String>,
)> {
    let trimmed = line.trim().trim_matches('\u{feff}');
    if trimmed.is_empty() || trimmed.starts_with('#') {
        return None;
    }
    let delimiter = if trimmed.contains('\t') {
        '\t'
    } else if trimmed.contains('|') {
        '|'
    } else {
        ','
    };
    let parts: Vec<String> = trimmed
        .split(delimiter)
        .map(|s| s.trim().to_string())
        .collect();
    if parts.len() < 2 {
        return None;
    }
    if parts[0].eq_ignore_ascii_case("songNo")
        || parts[0].eq_ignore_ascii_case("song_no")
        || parts[0].contains("编号")
    {
        return None;
    }
    let song_no = parts[0].clone();
    let song_name = parts[1].clone();
    if song_no.is_empty() || song_name.is_empty() {
        return None;
    }
    let singer_name = parts.get(2).filter(|s| !s.is_empty()).cloned();
    let song_path = parts.get(3).filter(|s| !s.is_empty()).cloned();
    let video_file_name = parts.get(4).filter(|s| !s.is_empty()).cloned().or_else(|| {
        song_path.as_ref().and_then(|p| {
            Path::new(p)
                .file_name()
                .map(|v| v.to_string_lossy().to_string())
        })
    });
    Some((song_no, song_name, singer_name, song_path, video_file_name))
}

fn is_excel_file(file_name: &str) -> bool {
    let lower = file_name.to_ascii_lowercase();
    lower.ends_with(".xlsx") || lower.ends_with(".xls") || lower.ends_with(".sxls")
}

fn cell_to_string(cell: Option<&Data>) -> String {
    cell.map(|v| match v {
        Data::Empty => String::new(),
        Data::String(s) => s.trim().to_string(),
        Data::Float(n) => {
            if n.fract() == 0.0 {
                format!("{:.0}", n)
            } else {
                n.to_string()
            }
        }
        Data::Int(n) => n.to_string(),
        Data::Bool(b) => b.to_string(),
        Data::DateTime(n) => format!("{:?}", n),
        Data::DateTimeIso(s) => s.clone(),
        Data::DurationIso(s) => s.clone(),
        Data::Error(e) => format!("{:?}", e),
    })
    .unwrap_or_default()
}

type ExcelSongFields = (
    String,
    String,
    Option<String>,
    Option<String>,
    Option<String>,
);

fn excel_song_fields(row: &[Data], headers: Option<&[String]>) -> Option<ExcelSongFields> {
    let cell = |aliases: &[&str], fallback: usize| {
        let index = match headers {
            Some(headers) => headers
                .iter()
                .position(|name| aliases.contains(&name.as_str())),
            None => Some(fallback),
        };
        let value = cell_to_string(index.and_then(|index| row.get(index)));
        if value.is_empty() {
            None
        } else {
            Some(value)
        }
    };
    let song_no = cell(&["songno", "歌曲编号", "编号"], 0)?;
    let song_name = cell(&["songname", "歌曲名称", "歌名"], 1)?;
    let singer = cell(&["singername", "歌手", "歌星"], 2);
    let path = cell(&["songpath", "歌曲路径"], 3);
    let video = cell(&["videofilename", "视频文件名"], 4)
        .or_else(|| {
            path.as_ref()
                .and_then(|p| p.rsplit(['/', '\\']).next().map(str::to_string))
        })
        .or_else(|| cell(&["videofiletype"], usize::MAX).map(|ext| format!("{song_no}.{ext}")));
    Some((song_no, song_name, singer, path, video))
}

fn parse_excel_sources(
    path: &str,
) -> std::result::Result<
    Vec<(
        String,
        String,
        Option<String>,
        Option<String>,
        Option<String>,
        String,
    )>,
    String,
> {
    let mut workbook = open_workbook_auto(path).map_err(|e| format!("打开Excel失败: {}", e))?;
    let mut rows = Vec::new();
    for sheet_name in workbook.sheet_names().to_owned() {
        if let Ok(range) = workbook.worksheet_range(&sheet_name) {
            let mut headers: Option<Vec<String>> = None;
            for row in range.rows() {
                let first = cell_to_string(row.first());
                if first.eq_ignore_ascii_case("songNo")
                    || first.eq_ignore_ascii_case("song_no")
                    || first.contains("编号")
                {
                    headers = Some(
                        row.iter()
                            .map(|c| cell_to_string(Some(c)).replace('_', "").to_lowercase())
                            .collect(),
                    );
                    continue;
                }
                let (song_no, song_name, singer_name, song_path, video_file_name) =
                    match excel_song_fields(row, headers.as_deref()) {
                        Some(fields) => fields,
                        None => continue,
                    };
                let raw_line = row
                    .iter()
                    .map(|c| cell_to_string(Some(c)))
                    .collect::<Vec<_>>()
                    .join(",");
                rows.push((
                    song_no,
                    song_name,
                    singer_name,
                    song_path,
                    video_file_name,
                    raw_line,
                ));
            }
        }
    }
    Ok(rows)
}

pub(crate) fn recalculate_package_stats(
    conn: &mut crate::db::DbConnection,
    package_id: &str,
    now: i64,
) -> std::result::Result<(), diesel::result::Error> {
    let source_count = vod_update_files::table
        .filter(vod_update_files::package_id.eq(Some(package_id.to_string())))
        .filter(vod_update_files::file_role.eq("source"))
        .count()
        .get_result::<i64>(conn)
        .unwrap_or(0) as i32;
    let video_count = vod_update_files::table
        .filter(vod_update_files::package_id.eq(Some(package_id.to_string())))
        .filter(vod_update_files::file_role.eq("video"))
        .count()
        .get_result::<i64>(conn)
        .unwrap_or(0) as i32;
    let song_count = cloud_vod_songs::table
        .filter(cloud_vod_songs::package_id.eq(package_id))
        .count()
        .get_result::<i64>(conn)
        .unwrap_or(0) as i32;
    let total_size = vod_update_files::table
        .filter(vod_update_files::package_id.eq(Some(package_id.to_string())))
        .select(diesel::dsl::sql::<BigInt>("COALESCE(SUM(file_size), 0)"))
        .first::<i64>(conn)
        .unwrap_or(0);
    diesel::update(vod_update_packages::table.filter(vod_update_packages::id.eq(package_id)))
        .set((
            vod_update_packages::source_file_count.eq(source_count),
            vod_update_packages::video_file_count.eq(video_count),
            vod_update_packages::song_count.eq(song_count),
            vod_update_packages::total_size.eq(total_size),
            vod_update_packages::updated_at.eq(now),
        ))
        .execute(conn)?;
    Ok(())
}

pub async fn upload_vod_update_file(
    pool: web::Data<DbPool>,
    req: HttpRequest,
    payload: web::Payload,
    query: web::Query<UploadPackageQuery>,
) -> Result<HttpResponse> {
    let mut conn = pool.get().map_err(|e| {
        actix_web::error::ErrorInternalServerError(format!("数据库连接失败: {}", e))
    })?;
    if let Err(r) = crate::handlers::legacy_handlers::require_admin(&req, &mut conn) {
        return Ok(r);
    }
    let kind = query
        .package_id
        .as_deref()
        .map(|id| package_kind(&mut conn, id))
        .transpose()?;
    drop(conn);
    let upload = crate::uploads::receive(
        &req,
        payload,
        Path::new(VOD_UPDATE_DIR),
        4 * 1024 * 1024 * 1024,
    )
    .await?;
    if let Err(error) = check_package_file(
        kind.as_deref().unwrap_or(""),
        &upload.filename,
        &detect_file_role(&upload.filename),
    ) {
        let _ = tokio::fs::remove_file(&upload.path).await;
        if let Some(parent) = upload.path.parent() {
            let _ = tokio::fs::remove_dir(parent).await;
        }
        return Err(error);
    }
    if let Some(id) = query.package_id.as_deref() {
        let mut conn = pool
            .get()
            .map_err(actix_web::error::ErrorInternalServerError)?;
        if let Err(error) = check_new_file_name(&mut conn, id, &upload.filename) {
            let _ = tokio::fs::remove_file(&upload.path).await;
            if let Some(parent) = upload.path.parent() {
                let _ = tokio::fs::remove_dir(parent).await;
            }
            return Err(error);
        }
    }
    let url = format!(
        "{}/vod-updates/{}",
        server_base_url(&req).trim_end_matches('/'),
        upload.relative_path
    );
    Ok(HttpResponse::Ok().json(serde_json::json!({"code":0,"data":{
        "fileName":upload.filename,"storedFileName":upload.relative_path,
        "fileRole":detect_file_role(&upload.filename),"storagePath":upload.path,
        "downloadUrl":url,"fileSize":upload.size,"md5":upload.md5,"sha256":upload.sha256
    }})))
}

pub async fn create_vod_update_package(
    pool: web::Data<DbPool>,
    http_req: HttpRequest,
    req: web::Json<CreateVodPackageRequest>,
) -> Result<HttpResponse> {
    let mut conn = pool.get().map_err(|e| {
        actix_web::error::ErrorInternalServerError(format!("数据库连接失败: {}", e))
    })?;
    let claims = match crate::handlers::legacy_handlers::require_admin(&http_req, &mut conn) {
        Ok(c) => c,
        Err(r) => return Ok(r),
    };
    let now = Utc::now().timestamp_millis();
    let package_type = req
        .package_type
        .clone()
        .unwrap_or_else(|| "incremental".to_string());
    if !matches!(
        package_type.as_str(),
        "base" | "incremental" | "video" | "retirement"
    ) {
        return Ok(HttpResponse::BadRequest()
            .json(serde_json::json!({"code":400,"message":"请选择基础包、增量包、视频版本更新或歌曲下架"})));
    }
    let target_scope = req.target_scope.as_deref().unwrap_or("all");
    let target_machines = crate::vod_audience::validate(&mut conn, target_scope, req.target_machines.as_ref())?;
    let new_package = NewVodUpdatePackage {
        id: Uuid::new_v4().to_string(),
        package_name: req.package_name.clone(),
        package_type,
        version_code: req.version_code,
        status: "draft".to_string(),
        description: req.description.clone(),
        source_file_count: 0,
        video_file_count: 0,
        song_count: 0,
        total_size: 0,
        published_at: None,
        created_by: Some(claims.sub),
        created_at: now,
        updated_at: now,
        target_scope: target_scope.to_string(),
        target_machines,
    };
    diesel::insert_into(vod_update_packages::table)
        .values(&new_package)
        .execute(&mut conn)
        .map_err(|e| {
            actix_web::error::ErrorInternalServerError(format!("创建更新包失败: {}", e))
        })?;
    Ok(HttpResponse::Created().json(serde_json::json!({"code":0,"data":new_package.id})))
}

pub async fn register_vod_update_file(
    pool: web::Data<DbPool>,
    http_req: HttpRequest,
    req: web::Json<serde_json::Value>,
) -> Result<HttpResponse> {
    let mut conn = pool.get().map_err(|e| {
        actix_web::error::ErrorInternalServerError(format!("数据库连接失败: {}", e))
    })?;
    if let Err(r) = crate::handlers::legacy_handlers::require_admin(&http_req, &mut conn) {
        return Ok(r);
    }
    let now = Utc::now().timestamp_millis();
    let file_name = req["fileName"]
        .as_str()
        .ok_or_else(|| actix_web::error::ErrorBadRequest("缺少fileName"))?
        .to_string();
    let new_file = NewVodUpdateFile {
        id: Uuid::new_v4().to_string(),
        package_id: req["packageId"].as_str().map(|s| s.to_string()),
        file_role: req["fileRole"]
            .as_str()
            .map(|s| s.to_string())
            .unwrap_or_else(|| detect_file_role(&file_name)),
        file_name,
        storage_path: req["storagePath"]
            .as_str()
            .ok_or_else(|| actix_web::error::ErrorBadRequest("缺少storagePath"))?
            .to_string(),
        download_url: req["downloadUrl"]
            .as_str()
            .ok_or_else(|| actix_web::error::ErrorBadRequest("缺少downloadUrl"))?
            .to_string(),
        file_size: req["fileSize"].as_i64().unwrap_or(0),
        md5: req["md5"]
            .as_str()
            .ok_or_else(|| actix_web::error::ErrorBadRequest("缺少md5"))?
            .to_string(),
        sha256: req["sha256"].as_str().map(|s| s.to_string()),
        import_status: "uploaded".to_string(),
        imported_at: None,
        created_at: now,
        updated_at: now,
    };
    conn.transaction::<_, PackageEditError, _>(|conn| {
        if let Some(id) = new_file.package_id.as_deref() {
            let kind = lock_package_kind(conn, id)?;
            check_package_file(&kind, &new_file.file_name, &new_file.file_role)?;
            if kind == "retirement"
                && vod_update_files::table
                    .filter(vod_update_files::package_id.eq(Some(id)))
                    .count()
                    .get_result::<i64>(conn)?
                    != 0
            {
                return Err(
                    actix_web::error::ErrorBadRequest("歌曲下架包只能包含一个编号表").into(),
                );
            }
            check_new_file_name(conn, id, &new_file.file_name)?;
        }
        diesel::insert_into(vod_update_files::table)
            .values(&new_file)
            .execute(conn)?;
        if let Some(id) = new_file.package_id.as_deref() {
            recalculate_package_stats(conn, id, now)?;
        }
        Ok(())
    })
    .map_err(PackageEditError::into_http)?;
    Ok(HttpResponse::Created().json(serde_json::json!({"code":0,"data":{"id":new_file.id}})))
}

pub async fn bind_vod_update_files(
    pool: web::Data<DbPool>,
    http_req: HttpRequest,
    path: web::Path<String>,
    req: web::Json<BindFilesRequest>,
) -> Result<HttpResponse> {
    let mut conn = pool.get().map_err(|e| {
        actix_web::error::ErrorInternalServerError(format!("数据库连接失败: {}", e))
    })?;
    if let Err(r) = crate::handlers::legacy_handlers::require_admin(&http_req, &mut conn) {
        return Ok(r);
    }
    let package_id = path.into_inner();
    conn.transaction::<_, PackageEditError, _>(|conn| {
        let kind = lock_package_kind(conn, &package_id)?;
        if kind == "retirement"
            && (req.file_ids.len() != 1
                || vod_update_files::table
                    .filter(vod_update_files::package_id.eq(Some(&package_id)))
                    .filter(vod_update_files::id.ne_all(&req.file_ids))
                    .count()
                    .get_result::<i64>(conn)?
                    != 0)
        {
            return Err(actix_web::error::ErrorBadRequest("歌曲下架包只能绑定一个编号表").into());
        }
        let files = vod_update_files::table
            .filter(vod_update_files::id.eq_any(&req.file_ids))
            .load::<VodUpdateFile>(conn)
            .map_err(actix_web::error::ErrorInternalServerError)?;
        if files.len() != req.file_ids.len()
            || files.iter().any(|file| {
                file.package_id
                    .as_deref()
                    .is_some_and(|id| id != package_id)
            })
        {
            return Err(actix_web::error::ErrorBadRequest(
                "文件不存在或已绑定其他更新包，不能移动",
            )
            .into());
        }
        let existing_names = vod_update_files::table
            .filter(vod_update_files::package_id.eq(Some(&package_id)))
            .filter(vod_update_files::id.ne_all(&req.file_ids))
            .select(vod_update_files::file_name)
            .load::<String>(conn)
            .map_err(actix_web::error::ErrorInternalServerError)?;
        check_unique_file_names(
            existing_names
                .iter()
                .map(String::as_str)
                .chain(files.iter().map(|file| file.file_name.as_str())),
        )?;
        for file in files {
            check_package_file(&kind, &file.file_name, &file.file_role)?;
        }
        let now = Utc::now().timestamp_millis();
        diesel::update(vod_update_files::table.filter(vod_update_files::id.eq_any(&req.file_ids)))
            .set((
                vod_update_files::package_id.eq(Some(package_id.clone())),
                vod_update_files::updated_at.eq(now),
            ))
            .execute(conn)
            .map_err(|e| {
                actix_web::error::ErrorInternalServerError(format!("绑定更新文件失败: {}", e))
            })?;
        recalculate_package_stats(conn, &package_id, now).map_err(|e| {
            actix_web::error::ErrorInternalServerError(format!("更新包统计失败: {}", e))
        })?;
        Ok(())
    })
    .map_err(PackageEditError::into_http)?;
    Ok(HttpResponse::Ok().json(serde_json::json!({"code":0,"message":"绑定成功"})))
}

pub async fn import_vod_update_sources(
    pool: web::Data<DbPool>,
    http_req: HttpRequest,
    path: web::Path<String>,
) -> Result<HttpResponse> {
    let mut conn = pool.get().map_err(|e| {
        actix_web::error::ErrorInternalServerError(format!("数据库连接失败: {}", e))
    })?;
    if let Err(r) = crate::handlers::legacy_handlers::require_admin(&http_req, &mut conn) {
        return Ok(r);
    }
    let package_id = path.into_inner();
    ensure_retirement_editable(&mut conn, &package_id)?;
    let kind = package_kind(&mut conn, &package_id)?;
    if kind == "video" {
        return Err(actix_web::error::ErrorBadRequest(
            "视频版本更新无需导入源文件，下载后按本地源数据库对照入库",
        ));
    }
    let files = vod_update_files::table
        .filter(vod_update_files::package_id.eq(Some(package_id.clone())))
        .filter(vod_update_files::file_role.eq("source"))
        .load::<VodUpdateFile>(&mut conn)
        .map_err(|e| {
            actix_web::error::ErrorInternalServerError(format!("查询源文件失败: {}", e))
        })?;

    if kind == "retirement" {
        if files.len() != 1 {
            return Err(actix_web::error::ErrorBadRequest(
                "歌曲下架包必须包含一个编号表",
            ));
        }
        let file = &files[0];
        check_package_file("retirement", &file.file_name, &file.file_role)?;
        use sha2::{Digest, Sha256};
        if fs::metadata(&file.storage_path)
            .map_err(actix_web::error::ErrorInternalServerError)?
            .len()
            > crate::retirement_numbers::MAX_BYTES
        {
            return Err(actix_web::error::ErrorBadRequest("编号表不能超过 32 MB").into());
        }
        let bytes =
            fs::read(&file.storage_path).map_err(actix_web::error::ErrorInternalServerError)?;
        if bytes.len() as i64 != file.file_size
            || file.sha256.as_deref() != Some(format!("{:x}", Sha256::digest(&bytes)).as_str())
        {
            return Err(actix_web::error::ErrorBadRequest(
                "编号表大小或 SHA256 不一致，请重新上传",
            )
            .into());
        }
        let numbers = crate::retirement_numbers::parse(Path::new(&file.storage_path))
            .map_err(actix_web::error::ErrorBadRequest)?;
        let now = Utc::now().timestamp_millis();
        conn.transaction::<_, PackageEditError, _>(|conn| {
            if lock_package_kind(conn, &package_id)? != "retirement" {
                return Err(
                    actix_web::error::ErrorBadRequest("更新包类型已变化，请刷新后重试").into(),
                );
            }
            let current = vod_update_files::table
                .filter(vod_update_files::package_id.eq(Some(&package_id)))
                .for_update()
                .load::<VodUpdateFile>(conn)?;
            if current.len() != 1 || current[0].id != file.id || current[0].sha256 != file.sha256 {
                return Err(actix_web::error::ErrorBadRequest("编号表已变化，请刷新后重试").into());
            }
            diesel::delete(
                cloud_vod_songs::table.filter(cloud_vod_songs::package_id.eq(&package_id)),
            )
            .execute(conn)?;
            for song_no in &numbers {
                diesel::insert_into(cloud_vod_songs::table)
                    .values(NewCloudVodSong {
                        id: Uuid::new_v4().to_string(),
                        package_id: package_id.clone(),
                        source_file_id: file.id.clone(),
                        song_no: song_no.clone(),
                        song_name: String::new(),
                        singer_name: None,
                        song_path: None,
                        video_file_name: None,
                        raw_line: Some(song_no.clone()),
                        created_at: now,
                        updated_at: now,
                    })
                    .execute(conn)?;
            }
            diesel::update(vod_update_files::table.find(&file.id))
                .set((
                    vod_update_files::import_status.eq("imported"),
                    vod_update_files::imported_at.eq(Some(now)),
                    vod_update_files::updated_at.eq(now),
                ))
                .execute(conn)?;
            recalculate_package_stats(conn, &package_id, now)?;
            Ok(())
        })
        .map_err(PackageEditError::into_http)?;
        return Ok(HttpResponse::Ok()
            .json(serde_json::json!({"code":0,"data":{"importedSongCount":numbers.len()}})));
    }

    diesel::delete(cloud_vod_songs::table.filter(cloud_vod_songs::package_id.eq(&package_id)))
        .execute(&mut conn)
        .map_err(|e| {
            actix_web::error::ErrorInternalServerError(format!("清理旧导入数据失败: {}", e))
        })?;

    let now = Utc::now().timestamp_millis();
    let mut imported_count = 0i32;
    for file in files {
        let lower = file.file_name.to_ascii_lowercase();
        if lower.ends_with(".txt") || lower.ends_with(".csv") {
            let content = fs::read_to_string(&file.storage_path).map_err(|e| {
                actix_web::error::ErrorInternalServerError(format!("读取源文件失败: {}", e))
            })?;
            for line in content.lines() {
                if let Some((song_no, song_name, singer_name, song_path, video_file_name)) =
                    parse_source_line(line)
                {
                    let song = NewCloudVodSong {
                        id: Uuid::new_v4().to_string(),
                        package_id: package_id.clone(),
                        source_file_id: file.id.clone(),
                        song_no,
                        song_name,
                        singer_name,
                        song_path,
                        video_file_name,
                        raw_line: Some(line.to_string()),
                        created_at: now,
                        updated_at: now,
                    };
                    diesel::insert_into(cloud_vod_songs::table)
                        .values(&song)
                        .execute(&mut conn)
                        .map_err(|e| {
                            actix_web::error::ErrorInternalServerError(format!(
                                "写入歌曲索引失败: {}",
                                e
                            ))
                        })?;
                    imported_count += 1;
                }
            }
        } else if is_excel_file(&file.file_name) {
            let rows = parse_excel_sources(&file.storage_path)
                .map_err(actix_web::error::ErrorBadRequest)?;
            for (song_no, song_name, singer_name, song_path, video_file_name, raw_line) in rows {
                let song = NewCloudVodSong {
                    id: Uuid::new_v4().to_string(),
                    package_id: package_id.clone(),
                    source_file_id: file.id.clone(),
                    song_no,
                    song_name,
                    singer_name,
                    song_path,
                    video_file_name,
                    raw_line: Some(raw_line),
                    created_at: now,
                    updated_at: now,
                };
                diesel::insert_into(cloud_vod_songs::table)
                    .values(&song)
                    .execute(&mut conn)
                    .map_err(|e| {
                        actix_web::error::ErrorInternalServerError(format!(
                            "写入歌曲索引失败: {}",
                            e
                        ))
                    })?;
                imported_count += 1;
            }
        } else {
            continue;
        }
        diesel::update(vod_update_files::table.filter(vod_update_files::id.eq(&file.id)))
            .set((
                vod_update_files::import_status.eq("imported"),
                vod_update_files::imported_at.eq(Some(now)),
                vod_update_files::updated_at.eq(now),
            ))
            .execute(&mut conn)
            .map_err(|e| {
                actix_web::error::ErrorInternalServerError(format!("标注源文件导入状态失败: {}", e))
            })?;
    }

    recalculate_package_stats(&mut conn, &package_id, now).map_err(|e| {
        actix_web::error::ErrorInternalServerError(format!("更新包统计失败: {}", e))
    })?;

    Ok(HttpResponse::Ok()
        .json(serde_json::json!({"code":0,"data":{"importedSongCount":imported_count}})))
}

pub async fn publish_vod_update_package(
    pool: web::Data<DbPool>,
    http_req: HttpRequest,
    path: web::Path<String>,
) -> Result<HttpResponse> {
    let mut conn = pool.get().map_err(|e| {
        actix_web::error::ErrorInternalServerError(format!("数据库连接失败: {}", e))
    })?;
    if let Err(r) = crate::handlers::legacy_handlers::require_admin(&http_req, &mut conn) {
        return Ok(r);
    }
    let package_id = path.into_inner();
    let now = Utc::now().timestamp_millis();
    let affected = conn
        .transaction::<_, PackageEditError, _>(|conn| {
            vod_update_packages::table
                .find(&package_id)
                .for_update()
                .first::<VodUpdatePackage>(conn)?;
            check_package_publication(conn, &package_id)?;
            diesel::update(
                vod_update_packages::table.filter(vod_update_packages::id.eq(&package_id)),
            )
            .set((
                vod_update_packages::status.eq("published"),
                vod_update_packages::published_at.eq(Some(now)),
                vod_update_packages::updated_at.eq(now),
            ))
            .execute(conn)
            .map_err(PackageEditError::from)
        })
        .map_err(PackageEditError::into_http)?;
    Ok(HttpResponse::Ok().json(serde_json::json!({"code":0,"success":affected > 0})))
}

pub async fn update_vod_update_package_status(
    pool: web::Data<DbPool>,
    http_req: HttpRequest,
    path: web::Path<String>,
    req: web::Json<UpdatePackageStatusRequest>,
) -> Result<HttpResponse> {
    let mut conn = pool.get().map_err(|e| {
        actix_web::error::ErrorInternalServerError(format!("数据库连接失败: {}", e))
    })?;
    if let Err(r) = crate::handlers::legacy_handlers::require_admin(&http_req, &mut conn) {
        return Ok(r);
    }
    if req.status != "draft"
        && req.status != "published"
        && req.status != "archived"
        && req.status != "disabled"
    {
        return Ok(
            HttpResponse::BadRequest().json(serde_json::json!({"code":400,"message":"无效状态"}))
        );
    }
    let now = Utc::now().timestamp_millis();
    let package_id = path.into_inner();
    let affected = conn
        .transaction::<_, PackageEditError, _>(|conn| {
            let package = vod_update_packages::table
                .find(&package_id)
                .for_update()
                .first::<VodUpdatePackage>(conn)?;
            if req.status == "published" {
                check_package_publication(conn, &package_id)?;
            }
            diesel::update(
                vod_update_packages::table.filter(vod_update_packages::id.eq(&package_id)),
            )
            .set((
                vod_update_packages::status.eq(&req.status),
                vod_update_packages::published_at.eq(if req.status == "published" {
                    Some(package.published_at.unwrap_or(now))
                } else {
                    package.published_at
                }),
                vod_update_packages::updated_at.eq(now),
            ))
            .execute(conn)
            .map_err(PackageEditError::from)
        })
        .map_err(PackageEditError::into_http)?;
    Ok(HttpResponse::Ok().json(serde_json::json!({"code":0,"success":affected > 0})))
}

pub async fn delete_vod_update_package(
    pool: web::Data<DbPool>,
    http_req: HttpRequest,
    path: web::Path<String>,
) -> Result<HttpResponse> {
    let mut conn = pool.get().map_err(|e| {
        actix_web::error::ErrorInternalServerError(format!("数据库连接失败: {}", e))
    })?;
    if let Err(r) = crate::handlers::legacy_handlers::require_admin(&http_req, &mut conn) {
        return Ok(r);
    }
    let package_id = path.into_inner();
    let package = vod_update_packages::table
        .filter(vod_update_packages::id.eq(&package_id))
        .first::<VodUpdatePackage>(&mut conn)
        .optional()
        .map_err(|e| {
            actix_web::error::ErrorInternalServerError(format!("查询更新包失败: {}", e))
        })?;
    if let Some(p) = package {
        if p.status == "published" {
            return Ok(HttpResponse::BadRequest().json(
                serde_json::json!({"code":400,"message":"已发布更新包请先归档或禁用后再删除"}),
            ));
        }
    } else {
        return Ok(
            HttpResponse::NotFound().json(serde_json::json!({"code":404,"message":"更新包不存在"}))
        );
    }
    let files = vod_update_files::table
        .filter(vod_update_files::package_id.eq(Some(package_id.clone())))
        .load::<VodUpdateFile>(&mut conn)
        .unwrap_or_default();
    diesel::delete(cloud_vod_songs::table.filter(cloud_vod_songs::package_id.eq(&package_id)))
        .execute(&mut conn)
        .map_err(|e| {
            actix_web::error::ErrorInternalServerError(format!("删除歌曲索引失败: {}", e))
        })?;
    diesel::delete(
        vod_update_files::table.filter(vod_update_files::package_id.eq(Some(package_id.clone()))),
    )
    .execute(&mut conn)
    .map_err(|e| actix_web::error::ErrorInternalServerError(format!("删除文件记录失败: {}", e)))?;
    let affected =
        diesel::delete(vod_update_packages::table.filter(vod_update_packages::id.eq(&package_id)))
            .execute(&mut conn)
            .map_err(|e| {
                actix_web::error::ErrorInternalServerError(format!("删除更新包失败: {}", e))
            })?;
    for file in files {
        if Path::new(&file.storage_path).starts_with(VOD_UPDATE_DIR) {
            let _ = fs::remove_file(&file.storage_path);
        }
    }
    Ok(HttpResponse::Ok().json(serde_json::json!({"code":0,"success":affected > 0})))
}

pub async fn list_vod_update_packages(
    pool: web::Data<DbPool>,
    http_req: HttpRequest,
) -> Result<HttpResponse> {
    let mut conn = pool.get().map_err(|e| {
        actix_web::error::ErrorInternalServerError(format!("数据库连接失败: {}", e))
    })?;
    if let Err(r) = crate::handlers::legacy_handlers::require_admin(&http_req, &mut conn) {
        return Ok(r);
    }
    let list = vod_update_packages::table
        .order(vod_update_packages::version_code.desc())
        .load::<VodUpdatePackage>(&mut conn)
        .map_err(|e| {
            actix_web::error::ErrorInternalServerError(format!("查询更新包失败: {}", e))
        })?;
    Ok(HttpResponse::Ok().json(serde_json::json!({"code":0,"data":list})))
}

pub async fn list_vod_update_files(
    pool: web::Data<DbPool>,
    http_req: HttpRequest,
    path: web::Path<String>,
) -> Result<HttpResponse> {
    let mut conn = pool.get().map_err(|e| {
        actix_web::error::ErrorInternalServerError(format!("数据库连接失败: {}", e))
    })?;
    if let Err(r) = crate::handlers::legacy_handlers::require_admin(&http_req, &mut conn) {
        return Ok(r);
    }
    let package_id = path.into_inner();
    let files = vod_update_files::table
        .filter(vod_update_files::package_id.eq(Some(package_id)))
        .order((
            vod_update_files::file_role.asc(),
            vod_update_files::created_at.desc(),
        ))
        .load::<VodUpdateFile>(&mut conn)
        .map_err(|e| {
            actix_web::error::ErrorInternalServerError(format!("查询更新文件失败: {}", e))
        })?;
    Ok(HttpResponse::Ok().json(serde_json::json!({"code":0,"data":files})))
}

pub async fn delete_vod_update_file(
    pool: web::Data<DbPool>,
    http_req: HttpRequest,
    path: web::Path<(String, String)>,
) -> Result<HttpResponse> {
    let mut conn = pool.get().map_err(|e| {
        actix_web::error::ErrorInternalServerError(format!("数据库连接失败: {}", e))
    })?;
    if let Err(r) = crate::handlers::legacy_handlers::require_admin(&http_req, &mut conn) {
        return Ok(r);
    }
    let (package_id, file_id) = path.into_inner();
    let file = conn
        .transaction::<_, PackageEditError, _>(|conn| {
            lock_package_kind(conn, &package_id)?;
            let file = vod_update_files::table
                .filter(vod_update_files::id.eq(&file_id))
                .filter(vod_update_files::package_id.eq(Some(package_id.clone())))
                .first::<VodUpdateFile>(conn)
                .optional()
                .map_err(|e| {
                    actix_web::error::ErrorInternalServerError(format!("查询更新文件失败: {}", e))
                })?;
            let Some(file) = file else {
                return Ok(None);
            };
            diesel::delete(
                cloud_vod_songs::table.filter(cloud_vod_songs::source_file_id.eq(&file_id)),
            )
            .execute(conn)
            .map_err(|e| {
                actix_web::error::ErrorInternalServerError(format!("删除歌曲索引失败: {}", e))
            })?;
            diesel::delete(vod_update_files::table.filter(vod_update_files::id.eq(&file_id)))
                .execute(conn)
                .map_err(|e| {
                    actix_web::error::ErrorInternalServerError(format!("删除文件记录失败: {}", e))
                })?;
            recalculate_package_stats(conn, &package_id, Utc::now().timestamp_millis()).map_err(
                |e| actix_web::error::ErrorInternalServerError(format!("更新包统计失败: {}", e)),
            )?;
            Ok(Some(file))
        })
        .map_err(PackageEditError::into_http)?;
    let Some(file) = file else {
        return Ok(
            HttpResponse::NotFound().json(serde_json::json!({"code":404,"message":"文件不存在"}))
        );
    };
    if Path::new(&file.storage_path).starts_with(VOD_UPDATE_DIR) {
        let _ = fs::remove_file(&file.storage_path);
    }
    Ok(HttpResponse::Ok().json(serde_json::json!({"code":0,"success":true})))
}

pub async fn check_vod_update(
    pool: web::Data<DbPool>,
    http_req: HttpRequest,
    req: web::Json<CheckVodUpdateRequest>,
) -> Result<HttpResponse> {
    let mut conn = pool.get().map_err(|e| {
        actix_web::error::ErrorInternalServerError(format!("数据库连接失败: {}", e))
    })?;
    let latest = vod_update_packages::table
        .filter(vod_update_packages::status.eq("published"))
        .filter(diesel::dsl::sql::<diesel::sql_types::Bool>(&crate::vod_audience::visibility(&http_req)?))
        .filter(vod_update_packages::version_code.gt(req.current_version_code))
        .filter(
            vod_update_packages::package_type.eq(req
                .package_type
                .clone()
                .unwrap_or_else(|| "incremental".to_string())),
        )
        .order(vod_update_packages::version_code.desc())
        .first::<VodUpdatePackage>(&mut conn)
        .optional()
        .map_err(|e| actix_web::error::ErrorInternalServerError(format!("检查更新失败: {}", e)))?;
    let latest = latest.filter(|p| p.package_type != "retirement" || retirement_capable(&http_req));
    Ok(HttpResponse::Ok()
        .json(serde_json::json!({"code":0,"hasUpdate":latest.is_some(),"data":latest})))
}

pub async fn get_vod_update_base_package(pool: web::Data<DbPool>, http_req: HttpRequest) -> Result<HttpResponse> {
    let mut conn = pool.get().map_err(|e| {
        actix_web::error::ErrorInternalServerError(format!("数据库连接失败: {}", e))
    })?;
    let package = vod_update_packages::table
        .filter(vod_update_packages::status.eq("published"))
        .filter(diesel::dsl::sql::<diesel::sql_types::Bool>(&crate::vod_audience::visibility(&http_req)?))
        .filter(vod_update_packages::package_type.eq("base"))
        .order(vod_update_packages::version_code.desc())
        .first::<VodUpdatePackage>(&mut conn)
        .optional()
        .map_err(|e| {
            actix_web::error::ErrorInternalServerError(format!("查询基础包失败: {}", e))
        })?;
    Ok(HttpResponse::Ok().json(serde_json::json!({"code":0,"data":package})))
}

pub async fn get_vod_update_manifest(
    pool: web::Data<DbPool>,
    http_req: HttpRequest,
    path: web::Path<String>,
) -> Result<HttpResponse> {
    let mut conn = pool.get().map_err(|e| {
        actix_web::error::ErrorInternalServerError(format!("数据库连接失败: {}", e))
    })?;
    let package_id = path.into_inner();
    let package = vod_update_packages::table
        .filter(vod_update_packages::id.eq(&package_id))
        .filter(vod_update_packages::status.eq("published"))
        .filter(diesel::dsl::sql::<diesel::sql_types::Bool>(&crate::vod_audience::visibility(&http_req)?))
        .first::<VodUpdatePackage>(&mut conn)
        .optional()
        .map_err(|e| {
            actix_web::error::ErrorInternalServerError(format!("查询已发布更新包失败: {}", e))
        })?
        .ok_or_else(|| actix_web::error::ErrorNotFound("更新包不存在"))?;
    if package.package_type == "retirement" && !retirement_capable(&http_req) {
        return Err(actix_web::error::ErrorNotFound("更新包不存在").into());
    }
    let files = vod_update_files::table
        .filter(vod_update_files::package_id.eq(Some(package_id)))
        .order(vod_update_files::file_role.asc())
        .load::<VodUpdateFile>(&mut conn)
        .map_err(|e| {
            actix_web::error::ErrorInternalServerError(format!("查询更新文件失败: {}", e))
        })?;
    Ok(HttpResponse::Ok()
        .json(serde_json::json!({"code":0,"data":{"package":package,"files":files}})))
}

/// Published manifests in install order, including files added after publication.
pub async fn get_vod_update_catalog(
    pool: web::Data<DbPool>,
    http_req: HttpRequest,
) -> Result<HttpResponse> {
    let pool = pool.get_ref().clone();
    let include_retirement = retirement_capable(&http_req);
    let visibility = crate::vod_audience::visibility(&http_req)?;
    let catalog = web::block(move || -> std::result::Result<Vec<serde_json::Value>, String> {
        let mut conn = pool.get().map_err(|e| e.to_string())?;
        conn.transaction::<_, diesel::result::Error, _>(|conn| {
            let packages = vod_update_packages::table
                .filter(vod_update_packages::status.eq("published"))
                .filter(diesel::dsl::sql::<diesel::sql_types::Bool>(&visibility))
                .order((vod_update_packages::version_code.asc(), vod_update_packages::id.asc()))
                .load::<VodUpdatePackage>(conn)?;
            let packages: Vec<_> = packages.into_iter().filter(|p| include_retirement || p.package_type != "retirement").collect();
            let ids: Vec<_> = packages.iter().map(|p| p.id.clone()).collect();
            let files = vod_update_files::table
                .filter(vod_update_files::package_id.eq_any(&ids))
                .order(vod_update_files::id.asc())
                .load::<VodUpdateFile>(conn)?;
            // Exclude header rows imported by older releases when presenting song counts.
            let counts = cloud_vod_songs::table
                .filter(cloud_vod_songs::package_id.eq_any(&ids))
                .filter(cloud_vod_songs::song_no.ne_all(["song_no", "songNo", "编号", "歌曲编号"]))
                .group_by(cloud_vod_songs::package_id)
                .select((cloud_vod_songs::package_id, diesel::dsl::count_star()))
                .load::<(String, i64)>(conn)?;
            Ok(packages.into_iter().map(|p| {
                let public_files: Vec<_> = files.iter().filter(|f| f.package_id.as_deref() == Some(&p.id))
                    .map(|f| serde_json::json!({"id":f.id,"file_role":f.file_role,"file_name":f.file_name,
                        "download_url":f.download_url,"file_size":f.file_size,"sha256":f.sha256})).collect();
                serde_json::json!({"package":{"id":p.id,"package_name":p.package_name,
                    "package_type":p.package_type,"version_code":p.version_code,"song_count":counts.iter().find(|(id,_)| id == &p.id).map(|(_,count)| *count).unwrap_or(0)},
                    "files":public_files})
            }).collect())
        }).map_err(|e| e.to_string())
    }).await.map_err(actix_web::error::ErrorInternalServerError)?
        .map_err(actix_web::error::ErrorInternalServerError)?;
    Ok(HttpResponse::Ok().json(serde_json::json!({"code":0,"data":catalog})))
}

#[cfg(test)]
mod catalog_tests {
    use super::*;
    #[actix_web::test]
    #[ignore = "Requires disposable local MySQL on 127.0.0.1:13316/retirement_test"]
    async fn retirement_mysql_http_lifecycle() {
        use actix_web::{dev::Service, HttpMessage};
        use actix_web::{
            http::{Method, StatusCode},
            test, App,
        };
        use serde_json::json;
        use sha2::{Digest, Sha256};
        let url = std::env::var("RETIREMENT_TEST_DATABASE_URL").unwrap();
        assert_eq!(url, "mysql://root@127.0.0.1:13316/retirement_test");
        let manager = diesel::r2d2::ConnectionManager::<diesel::mysql::MysqlConnection>::new(url);
        let pool = diesel::r2d2::Pool::builder()
            .max_size(4)
            .build(manager)
            .unwrap();
        {
            let mut conn = pool.get().unwrap();
            for sql in [
                "CREATE TABLE IF NOT EXISTS users(id VARCHAR(64) PRIMARY KEY,username VARCHAR(255),password_hash VARCHAR(255),name VARCHAR(255),contact VARCHAR(255),monthly_quota BIGINT,used_quota BIGINT,allow_remote_access TINYINT NOT NULL DEFAULT 0,parent_agent_id VARCHAR(64),role VARCHAR(32),status VARCHAR(32),created_at BIGINT,updated_at BIGINT)",
                "CREATE TABLE IF NOT EXISTS materials(id VARCHAR(64) PRIMARY KEY,qiniu_key VARCHAR(255))",
                "CREATE TABLE IF NOT EXISTS token_blacklist(jti VARCHAR(64) PRIMARY KEY,expires_at BIGINT)",
            ] {diesel::sql_query(sql).execute(&mut conn).unwrap();}
            crate::sessions::migrate(&mut conn).unwrap();
        }
        crate::db::ensure_vod_update_tables(&pool);
        crate::vod_audience::migrate(&mut pool.get().unwrap()).unwrap();
        let token = {
            let mut conn = pool.get().unwrap();
            let user = crate::db::User {
                id: Uuid::new_v4().to_string(),
                username: "retirement-test".into(),
                password_hash: Uuid::new_v4().to_string(),
                name: None,
                contact: None,
                monthly_quota: None,
                used_quota: None,
                allow_remote_access: 0,
                parent_agent_id: None,
                role: "admin".into(),
                status: "active".into(),
                created_at: 0,
                updated_at: 0,
            };
            diesel::insert_into(crate::schema::users::table)
                .values(&user)
                .execute(&mut conn)
                .unwrap();
            std::env::set_var(
                "JWT_SECRET",
                format!("{}{}", Uuid::new_v4(), Uuid::new_v4()),
            );
            crate::sessions::create(&mut conn, &user).unwrap().0
        };
        let app = test::init_service(
            App::new()
                .app_data(web::Data::new(pool.clone()))
                .wrap_fn(|req, service| {
                    req.extensions_mut().insert(crate::vod_audience::ServerIdentity(
                        "AAAA-BBBB-CCCC-DDDD-EEEE-FFFF-1111-2222".into(),
                    ));
                    service.call(req)
                })
                .route("/packages", web::post().to(create_vod_update_package))
                .route("/files", web::post().to(register_vod_update_file))
                .route(
                    "/packages/{id}/import",
                    web::post().to(import_vod_update_sources),
                )
                .route(
                    "/packages/{id}/publish",
                    web::post().to(publish_vod_update_package),
                )
                .route(
                    "/packages/{id}/status",
                    web::post().to(update_vod_update_package_status),
                )
                .route(
                    "/packages/{id}/files/{file}",
                    web::delete().to(delete_vod_update_file),
                )
                .route("/packages/{id}", web::patch().to(update_vod_update_package))
                .route("/catalog", web::get().to(get_vod_update_catalog))
                .route("/manifest/{id}", web::get().to(get_vod_update_manifest))
                .route("/check", web::post().to(check_vod_update)),
        )
        .await;
        macro_rules! request {
            ($method:expr,$url:expr,$body:expr) => {
                test::TestRequest::default()
                    .method($method)
                    .uri($url)
                    .insert_header(("Authorization", format!("Bearer {}", token)))
                    .set_json($body)
                    .to_request()
            };
        }
        let created=test::call_service(&app,request!(Method::POST,"/packages",&json!({"package_name":"retirement-regression","package_type":"retirement","version_code":Utc::now().timestamp_millis()}))).await;
        assert_eq!(created.status(), StatusCode::CREATED);
        let created: serde_json::Value = test::read_body_json(created).await;
        let id = created["data"].as_str().unwrap();
        let dir = tempfile::tempdir().unwrap();
        let (name, contents) = if let Ok(sheet) = std::env::var("RETIREMENT_SHEET") {
            ("retire.xlsx", fs::read(sheet).unwrap())
        } else {
            (
                "retire.csv",
                b"song_no,name\n60000297,test\n60000297,duplicate\n".to_vec(),
            )
        };
        let path = dir.path().join(name);
        fs::write(&path, &contents).unwrap();
        let file = json!({"packageId":id,"fileName":name,"fileRole":"source","storagePath":path,"downloadUrl":"http://127.0.0.1/sheet","fileSize":contents.len(),"md5":"test","sha256":format!("{:x}",Sha256::digest(&contents))});
        let registered = test::call_service(&app, request!(Method::POST, "/files", &file)).await;
        assert_eq!(registered.status(), StatusCode::CREATED);
        let registered: serde_json::Value = test::read_body_json(registered).await;
        let file_id = registered["data"]["id"].as_str().unwrap();
        assert_eq!(
            test::call_service(&app, request!(Method::POST, "/files", &file))
                .await
                .status(),
            StatusCode::BAD_REQUEST
        );
        let publish = format!("/packages/{id}/publish");
        let import = format!("/packages/{id}/import");
        assert_eq!(
            test::call_service(&app, request!(Method::POST, &publish, &json!({})))
                .await
                .status(),
            StatusCode::BAD_REQUEST
        );
        let imported = test::call_service(&app, request!(Method::POST, &import, &json!({}))).await;
        assert_eq!(imported.status(), StatusCode::OK);
        let imported: serde_json::Value = test::read_body_json(imported).await;
        assert_eq!(imported["data"]["importedSongCount"], 1);
        // A broken replacement cannot clear previously imported numbers.
        fs::write(&path, "song_no\n../invalid").unwrap();
        assert_eq!(
            test::call_service(&app, request!(Method::POST, &import, &json!({})))
                .await
                .status(),
            StatusCode::BAD_REQUEST
        );
        assert_eq!(
            cloud_vod_songs::table
                .filter(cloud_vod_songs::package_id.eq(id))
                .count()
                .get_result::<i64>(&mut pool.get().unwrap())
                .unwrap(),
            1
        );
        fs::write(&path, &contents).unwrap();
        assert_eq!(
            test::call_service(&app, request!(Method::POST, &publish, &json!({})))
                .await
                .status(),
            StatusCode::OK
        );
        let catalog: serde_json::Value = test::call_and_read_body_json(
            &app,
            test::TestRequest::get().uri("/catalog").to_request(),
        )
        .await;
        assert!(catalog["data"]
            .as_array()
            .unwrap()
            .iter()
            .all(|p| p["package"]["package_type"] != "retirement"));
        let catalog: serde_json::Value = test::call_and_read_body_json(
            &app,
            test::TestRequest::get()
                .uri("/catalog")
                .insert_header(("X-HVideo-Update-Capabilities", "song-retirement-v1"))
                .to_request(),
        )
        .await;
        assert!(catalog["data"]
            .as_array()
            .unwrap()
            .iter()
            .any(|p| p["package"]["id"] == id && p["package"]["song_count"] == 1));
        assert_eq!(
            test::call_service(
                &app,
                test::TestRequest::get()
                    .uri(&format!("/manifest/{id}"))
                    .to_request()
            )
            .await
            .status(),
            StatusCode::NOT_FOUND
        );
        assert_eq!(
            test::call_service(
                &app,
                test::TestRequest::get()
                    .uri(&format!("/manifest/{id}"))
                    .insert_header(("X-HVideo-Update-Capabilities", "song-retirement-v1"))
                    .to_request()
            )
            .await
            .status(),
            StatusCode::OK
        );
        let check: serde_json::Value = test::call_and_read_body_json(
            &app,
            request!(
                Method::POST,
                "/check",
                &json!({"current_version_code":0,"package_type":"retirement"})
            ),
        )
        .await;
        assert_eq!(check["hasUpdate"], false);
        for request in [
            request!(Method::POST, &import, &json!({})),
            request!(
                Method::PATCH,
                &format!("/packages/{id}"),
                &json!({"version_code":999})
            ),
            request!(
                Method::DELETE,
                &format!("/packages/{id}/files/{file_id}"),
                &json!({})
            ),
        ] {
            assert_eq!(
                test::call_service(&app, request).await.status(),
                StatusCode::BAD_REQUEST
            );
        }
        assert_eq!(
            test::call_service(
                &app,
                request!(
                    Method::POST,
                    &format!("/packages/{id}/status"),
                    &json!({"status":"draft"})
                )
            )
            .await
            .status(),
            StatusCode::OK
        );
        assert_eq!(
            test::call_service(&app, request!(Method::POST, &import, &json!({})))
                .await
                .status(),
            StatusCode::BAD_REQUEST
        );
        println!("PASS: create, register, deduplicate, import, invalid replacement, publish, old-client filtering, manifest capability and immutable retirement package");
    }
    #[test]
    fn duplicate_names_match_windows_client_rules() {
        assert!(check_unique_file_names(["60000150.hvideo", "60000150.HVIDEO"]).is_err());
        assert!(check_unique_file_names(["歌曲.mp4", "歌曲.mp4"]).is_err());
        assert!(check_unique_file_names(["60000150.hvideo", "60000244.hvideo"]).is_ok());
    }
    #[test]
    fn standard_catalog_uses_named_columns_and_skips_header() {
        let headers = [
            "songno",
            "songname",
            "songnamefirstchar",
            "track",
            "languagecode",
            "singername",
            "videofiletype",
        ]
        .map(str::to_string);
        let row = [
            "80000101",
            "三十岁的女人(人物)",
            "SSSDNR",
            "3",
            "1",
            "Zhao Lei",
            "mp4",
        ]
        .map(|v| Data::String(v.into()));
        let fields = excel_song_fields(&row, Some(&headers)).unwrap();
        assert_eq!(fields.2.as_deref(), Some("Zhao Lei"));
        assert_eq!(fields.3, None);
        assert_eq!(fields.4.as_deref(), Some("80000101.mp4"));
        assert!(parse_source_line("song_no,song_name,singer_name").is_none());
        let simple = ["123", "Song", "Singer", "D:/123.mp4", ""].map(|v| Data::String(v.into()));
        assert_eq!(
            excel_song_fields(&simple, None).unwrap().4.as_deref(),
            Some("123.mp4")
        );
    }
}
