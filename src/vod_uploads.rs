//! Content-addressed, resumable VOD uploads. Acknowledged offsets live in MySQL;
//! a failed/crashed chunk is truncated back to that offset before the next write.
use crate::handlers::vod_update_handlers::{
    check_package_file, detect_file_role, lock_package_kind, recalculate_package_stats,
    server_base_url, PackageEditError,
};
use crate::{
    db::{DbConnection, DbPool},
    models::vod_update::{NewVodUpdateFile, VodUpdateFile},
    schema::{vod_update_files, vod_update_packages},
};
use actix_web::{web, HttpRequest, HttpResponse, Result};
use diesel::{
    prelude::*,
    sql_types::{BigInt, Text},
};
use serde::Deserialize;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{
    fs::{self, OpenOptions},
    io::{Read, Seek, SeekFrom, Write},
    path::{Path, PathBuf},
};

const CHUNK: usize = 4 * 1024 * 1024;
const LIMIT: i64 = 4 * 1024 * 1024 * 1024;
#[derive(Clone)]
pub struct UploadRoot(pub PathBuf);

pub fn migrate(conn: &mut DbConnection) -> QueryResult<()> {
    diesel::sql_query("CREATE TABLE IF NOT EXISTS vod_upload_sessions (id VARCHAR(36) PRIMARY KEY, identity_hash VARCHAR(64) NOT NULL UNIQUE, owner_id VARCHAR(64) NOT NULL, package_id VARCHAR(64) NOT NULL, file_name VARCHAR(255) NOT NULL, file_size BIGINT NOT NULL, sha256 VARCHAR(64) NOT NULL, received BIGINT NOT NULL DEFAULT 0, updated_at BIGINT NOT NULL) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4").execute(conn)?;
    Ok(())
}

#[derive(QueryableByName)]
struct Session {
    #[diesel(sql_type=Text)]
    id: String,
    #[diesel(sql_type=Text)]
    owner_id: String,
    #[diesel(sql_type=Text)]
    package_id: String,
    #[diesel(sql_type=Text)]
    file_name: String,
    #[diesel(sql_type=BigInt)]
    file_size: i64,
    #[diesel(sql_type=Text)]
    sha256: String,
    #[diesel(sql_type=BigInt)]
    received: i64,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Start {
    package_id: String,
    file_name: String,
    file_size: i64,
    sha256: String,
}
#[derive(Deserialize)]
pub struct Offset {
    offset: i64,
}

fn io(e: std::io::Error) -> actix_web::Error {
    log::error!("VOD upload storage: {e}");
    actix_web::error::ErrorInternalServerError("上传存储失败，已确认的分块可重试续传")
}
fn conflict(message: &str) -> actix_web::Error {
    actix_web::error::ErrorConflict(message.to_owned())
}
fn admin(req: &HttpRequest, pool: &DbPool) -> std::result::Result<String, HttpResponse> {
    let mut conn = pool
        .get()
        .map_err(|_| HttpResponse::ServiceUnavailable().finish())?;
    crate::handlers::legacy_handlers::require_admin(req, &mut conn).map(|claims| claims.sub)
}
fn root(req: &HttpRequest) -> PathBuf {
    req.app_data::<web::Data<UploadRoot>>()
        .map(|r| r.0.clone())
        .unwrap_or_else(|| PathBuf::from("/var/www/vod-updates"))
}
fn session(conn: &mut DbConnection, id: &str, owner: &str) -> Result<Session> {
    uuid::Uuid::parse_str(id).map_err(|_| actix_web::error::ErrorBadRequest("上传编号无效"))?;
    let row=diesel::sql_query("SELECT id,owner_id,package_id,file_name,file_size,sha256,received FROM vod_upload_sessions WHERE id=? FOR UPDATE")
        .bind::<Text,_>(id).get_result::<Session>(conn).optional().map_err(actix_web::error::ErrorInternalServerError)?
        .ok_or_else(||actix_web::error::ErrorNotFound("上传会话不存在，请重新选择文件"))?;
    if row.owner_id != owner {
        return Err(actix_web::error::ErrorForbidden("无权使用该上传会话"));
    }
    Ok(row)
}
fn part(root: &Path, s: &Session) -> PathBuf {
    root.join(".incomplete").join(format!("{}.part", s.id))
}
fn final_path(root: &Path, s: &Session) -> PathBuf {
    root.join(&s.id).join(&s.file_name)
}
fn digest(path: &Path) -> Result<(String, String)> {
    let mut file = fs::File::open(path).map_err(io)?;
    let mut sha = Sha256::new();
    let mut md = md5::Context::new();
    let mut buffer = vec![0u8; 1024 * 1024];
    loop {
        let n = file.read(&mut buffer).map_err(io)?;
        if n == 0 {
            break;
        }
        sha.update(&buffer[..n]);
        md.consume(&buffer[..n]);
    }
    Ok((
        format!("{:x}", sha.finalize()),
        format!("{:x}", md.compute()),
    ))
}
fn existing(
    conn: &mut DbConnection,
    package: &str,
    name: &str,
    size: i64,
    sha: &str,
) -> Result<Option<String>> {
    let files = vod_update_files::table
        .filter(vod_update_files::package_id.eq(Some(package)))
        // Use a current read for idempotent registration after lock waits.
        .for_update()
        .load::<VodUpdateFile>(conn)
        .map_err(actix_web::error::ErrorInternalServerError)?;
    if let Some(file) = files
        .iter()
        .find(|f| f.file_name.to_lowercase() == name.to_lowercase())
    {
        if file.file_size != size {
            return Err(conflict(
                "同名文件内容不同，请在更新包详情中核对并移除旧文件后再上传",
            ));
        }
        let path = Path::new(&file.storage_path);
        let meta = fs::metadata(path)
            .map_err(|_| conflict("已登记文件在服务器缺失，请在详情移除该记录后重试"))?;
        if !meta.is_file() || meta.len() != size as u64 {
            return Err(conflict("已登记文件不完整，请在详情移除该记录后重试"));
        }
        let hash = match file.sha256.as_deref().filter(|s| !s.is_empty()) {
            Some(h) => h.to_owned(),
            None => digest(path)?.0,
        };
        if !hash.eq_ignore_ascii_case(sha) {
            return Err(conflict(
                "同名文件内容不同，请在更新包详情中核对并移除旧文件后再上传",
            ));
        }
        return Ok(Some(file.id.clone()));
    }
    Ok(None)
}
fn editable(conn: &mut DbConnection, package: &str, name: &str) -> Result<()> {
    let kind = lock_package_kind(conn, package)?;
    check_package_file(&kind, name, &detect_file_role(name))?;
    if kind == "retirement"
        && vod_update_files::table
            .filter(vod_update_files::package_id.eq(Some(package)))
            .count()
            .get_result::<i64>(conn)
            .map_err(actix_web::error::ErrorInternalServerError)?
            > 0
    {
        return Err(conflict("歌曲下架包只能包含一个编号表"));
    }
    Ok(())
}
// Convert non-Send Actix errors before leaving a blocking worker.
async fn run(
    job: impl FnOnce() -> std::result::Result<Value, PackageEditError> + Send + 'static,
) -> Result<HttpResponse> {
    let result = web::block(move || {
        job().map_err(|e| {
            let e = e.into_http();
            (e.as_response_error().status_code().as_u16(), e.to_string())
        })
    })
    .await
    .map_err(actix_web::error::ErrorInternalServerError)?;
    let (code, value) = match result {
        Ok(v) => (
            v.get("code")
                .and_then(Value::as_u64)
                .filter(|c| *c >= 400)
                .unwrap_or(200) as u16,
            v,
        ),
        Err((code, message)) => (code, json!({"code":code,"message":message})),
    };
    Ok(
        HttpResponse::build(actix_web::http::StatusCode::from_u16(code).unwrap())
            .insert_header(("Cache-Control", "no-store"))
            .json(value),
    )
}

pub async fn start(
    req: HttpRequest,
    pool: web::Data<DbPool>,
    body: web::Json<Start>,
) -> Result<HttpResponse> {
    let owner = match admin(&req, &pool) {
        Ok(o) => o,
        Err(r) => return Ok(r),
    };
    let mut input = body.into_inner();
    input.file_name = crate::uploads::file_name(&input.file_name)?;
    input.sha256 = input.sha256.to_ascii_lowercase();
    if input.file_size <= 0
        || input.file_size > LIMIT
        || input.sha256.len() != 64
        || !input.sha256.bytes().all(|b| b.is_ascii_hexdigit())
    {
        return Err(actix_web::error::ErrorBadRequest(
            "文件大小或 SHA256 无效（单文件最大 4GB）",
        ));
    }
    let root = root(&req);
    run(move || {
        let mut conn=pool.get().map_err(|_|actix_web::error::ErrorServiceUnavailable("数据库暂时不可用"))?;
        conn.transaction::<_,PackageEditError,_>(|conn| {
            // Serialize with every registration against the same package.
            vod_update_packages::table.find(&input.package_id).for_update().first::<crate::models::vod_update::VodUpdatePackage>(conn)?;
            if let Some(id)=existing(conn,&input.package_id,&input.file_name,input.file_size,&input.sha256)? {
                return Ok(json!({"code":0,"data":{"skipped":true,"fileId":id,"offset":input.file_size}}));
            }
            editable(conn,&input.package_id,&input.file_name)?;
            let key=format!("{:x}",Sha256::digest(serde_json::to_vec(&(&owner,&input.package_id,&input.file_name,input.file_size,&input.sha256)).unwrap()));
            diesel::sql_query("INSERT INTO vod_upload_sessions (id,identity_hash,owner_id,package_id,file_name,file_size,sha256,received,updated_at) VALUES (?,?,?,?,?,?,?,0,?) ON DUPLICATE KEY UPDATE updated_at=VALUES(updated_at)")
                .bind::<Text,_>(uuid::Uuid::new_v4().to_string()).bind::<Text,_>(&key).bind::<Text,_>(&owner).bind::<Text,_>(&input.package_id).bind::<Text,_>(&input.file_name)
                .bind::<BigInt,_>(input.file_size).bind::<Text,_>(&input.sha256).bind::<BigInt,_>(chrono::Utc::now().timestamp()).execute(conn)?;
            #[derive(QueryableByName)] struct Id {#[diesel(sql_type=Text)] id:String}
            let id=diesel::sql_query("SELECT id FROM vod_upload_sessions WHERE identity_hash=?").bind::<Text,_>(key).get_result::<Id>(conn)?.id;
            let mut s=session(conn,&id,&owner)?;
            let path=if final_path(&root,&s).is_file() {final_path(&root,&s)} else {part(&root,&s)};
            let available=match fs::metadata(&path) {Ok(m)=>m.len() as i64,Err(e) if e.kind()==std::io::ErrorKind::NotFound=>0,Err(e)=>return Err(io(e).into())};
            if available<s.received {s.received=0;diesel::sql_query("UPDATE vod_upload_sessions SET received=0 WHERE id=?").bind::<Text,_>(&id).execute(conn)?;}
            Ok(json!({"code":0,"data":{"uploadId":id,"offset":s.received,"chunkSize":CHUNK,"skipped":false}}))
        })
    }).await
}

pub async fn chunk(
    req: HttpRequest,
    pool: web::Data<DbPool>,
    id: web::Path<String>,
    query: web::Query<Offset>,
    body: web::Bytes,
) -> Result<HttpResponse> {
    let owner = match admin(&req, &pool) {
        Ok(o) => o,
        Err(r) => return Ok(r),
    };
    if body.is_empty() || body.len() > CHUNK || query.offset < 0 {
        return Err(actix_web::error::ErrorBadRequest("分块大小或偏移无效"));
    }
    let offset = query.offset;
    let id = id.into_inner();
    let root = root(&req);
    run(move || {
        let mut conn = pool
            .get()
            .map_err(|_| actix_web::error::ErrorServiceUnavailable("数据库暂时不可用"))?;
        conn.transaction::<_, PackageEditError, _>(|conn| {
            let s = session(conn, &id, &owner)?;
            let end = offset
                .checked_add(body.len() as i64)
                .ok_or_else(|| conflict("偏移超出文件长度"))?;
            if end > s.file_size {
                return Err(conflict("分块超出文件长度").into());
            }
            // A lost response may resend the same chunk. Verify bytes rather than append twice.
            if offset < s.received && end <= s.received {
                let path = if final_path(&root, &s).is_file() {
                    final_path(&root, &s)
                } else {
                    part(&root, &s)
                };
                let mut file = fs::File::open(path).map_err(io)?;
                file.seek(SeekFrom::Start(offset as u64)).map_err(io)?;
                let mut previous = vec![0; body.len()];
                file.read_exact(&mut previous).map_err(io)?;
                if previous != body.as_ref() {
                    return Err(conflict("重复分块内容不一致，请重新选择文件").into());
                }
                return Ok(json!({"code":0,"data":{"offset":s.received}}));
            }
            if offset != s.received {
                return Err(conflict("上传偏移已改变，请重试获取服务器进度").into());
            }
            fs::create_dir_all(root.join(".incomplete")).map_err(io)?;
            let mut file = OpenOptions::new()
                .create(true)
                .truncate(false)
                .read(true)
                .write(true)
                .open(part(&root, &s))
                .map_err(io)?;
            if file.metadata().map_err(io)?.len() < s.received as u64 {
                return Err(conflict("临时文件缺失，请重新开始上传").into());
            }
            file.set_len(s.received as u64).map_err(io)?;
            file.seek(SeekFrom::Start(s.received as u64)).map_err(io)?;
            file.write_all(&body).map_err(io)?;
            file.sync_all().map_err(io)?;
            diesel::sql_query("UPDATE vod_upload_sessions SET received=?,updated_at=? WHERE id=?")
                .bind::<BigInt, _>(end)
                .bind::<BigInt, _>(chrono::Utc::now().timestamp())
                .bind::<Text, _>(&id)
                .execute(conn)?;
            Ok(json!({"code":0,"data":{"offset":end}}))
        })
    })
    .await
}

pub async fn complete(
    req: HttpRequest,
    pool: web::Data<DbPool>,
    id: web::Path<String>,
) -> Result<HttpResponse> {
    let owner = match admin(&req, &pool) {
        Ok(o) => o,
        Err(r) => return Ok(r),
    };
    let root = root(&req);
    let base = server_base_url(&req);
    let id = id.into_inner();
    run(move || {
        let mut conn = pool
            .get()
            .map_err(|_| actix_web::error::ErrorServiceUnavailable("数据库暂时不可用"))?;
        // Resolve the immutable parent before starting the transaction. The
        // package lock must precede any consistent read in the transaction;
        // otherwise package statistics can use a snapshot from before the wait.
        #[derive(QueryableByName)]
        struct Package {
            #[diesel(sql_type=Text)]
            package_id: String,
        }
        uuid::Uuid::parse_str(&id)
            .map_err(|_| actix_web::error::ErrorBadRequest("上传编号无效"))?;
        let package = diesel::sql_query("SELECT package_id FROM vod_upload_sessions WHERE id=?")
            .bind::<Text, _>(&id)
            .get_result::<Package>(&mut conn)
            .optional()?
            .ok_or_else(|| actix_web::error::ErrorNotFound("上传会话不存在，请重新选择文件"))?;
        conn.transaction::<_, PackageEditError, _>(|conn| {
            // Same lock order as start: package then upload session.
            vod_update_packages::table
                .find(&package.package_id)
                .for_update()
                .first::<crate::models::vod_update::VodUpdatePackage>(conn)?;
            let s = session(conn, &id, &owner)?;
            if let Some(file_id) =
                existing(conn, &s.package_id, &s.file_name, s.file_size, &s.sha256)?
            {
                // Another upload of the same content may have won registration.
                let _ = fs::remove_file(part(&root, &s));
                return Ok(json!({"code":0,"data":{"fileId":file_id,"skipped":true}}));
            }
            editable(conn, &s.package_id, &s.file_name)?;
            if s.received != s.file_size {
                return Err(conflict("文件尚未传完，请继续上传").into());
            }
            let target = final_path(&root, &s);
            let source = if target.is_file() {
                target.clone()
            } else {
                part(&root, &s)
            };
            if fs::metadata(&source).map_err(io)?.len() != s.file_size as u64 {
                return Err(conflict("上传文件长度校验失败").into());
            }
            let (sha, md5) = digest(&source)?;
            if sha != s.sha256 {
                fs::OpenOptions::new()
                    .write(true)
                    .open(&source)
                    .map_err(io)?
                    .set_len(0)
                    .map_err(io)?;
                if source == target {
                    fs::remove_file(&target).map_err(io)?;
                }
                diesel::sql_query("UPDATE vod_upload_sessions SET received=0 WHERE id=?")
                    .bind::<Text, _>(&id)
                    .execute(conn)?;
                return Ok(
                    json!({"code":409,"message":"文件 SHA256 校验失败，进度已重置，请重试该文件"}),
                );
            }
            if source != target {
                fs::create_dir_all(target.parent().unwrap()).map_err(io)?;
                fs::rename(source, &target).map_err(io)?;
            }
            let now = chrono::Utc::now().timestamp_millis();
            let file_id = uuid::Uuid::new_v4().to_string();
            let mut url =
                reqwest::Url::parse(&format!("{}/vod-updates/", base.trim_end_matches('/')))
                    .map_err(|_| actix_web::error::ErrorInternalServerError("下载地址配置错误"))?;
            url.path_segments_mut()
                .map_err(|_| actix_web::error::ErrorInternalServerError("下载地址配置错误"))?
                .pop_if_empty()
                .extend([s.id.as_str(), s.file_name.as_str()]);
            let record = NewVodUpdateFile {
                id: file_id.clone(),
                package_id: Some(s.package_id.clone()),
                file_name: s.file_name.clone(),
                file_role: detect_file_role(&s.file_name),
                storage_path: target.to_string_lossy().into_owned(),
                download_url: url.into(),
                file_size: s.file_size,
                md5,
                sha256: Some(sha),
                import_status: "uploaded".into(),
                imported_at: None,
                created_at: now,
                updated_at: now,
            };
            diesel::insert_into(vod_update_files::table)
                .values(&record)
                .execute(conn)?;
            recalculate_package_stats(conn, &s.package_id, now)?;
            Ok(json!({"code":0,"data":{"fileId":file_id,"skipped":false}}))
        })
    })
    .await
}

pub fn configure(cfg: &mut web::ServiceConfig) {
    cfg.service(
        web::scope("/api/admin/vod-upload-sessions")
            .app_data(web::PayloadConfig::new(CHUNK))
            .route("", web::post().to(start))
            .route("/{id}/chunk", web::put().to(chunk))
            .route("/{id}/complete", web::post().to(complete)),
    );
}

#[cfg(test)]
#[path = "vod_uploads_tests.rs"]
mod tests;
