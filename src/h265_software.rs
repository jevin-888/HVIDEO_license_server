//! H.265 desktop registration, short signed online leases, and public releases.
use crate::{db::DbPool, server_license_issuer as issuer, services::LocalStorage};
use actix_files::NamedFile;
use actix_web::{http::StatusCode, web, HttpMessage, HttpRequest, HttpResponse};
use diesel::{
    prelude::*,
    sql_types::{BigInt, Integer, Text},
};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

pub fn migrate(conn: &mut diesel::MysqlConnection) -> QueryResult<usize> {
    diesel::sql_query("CREATE TABLE IF NOT EXISTS h265_clients (machine_code VARCHAR(39) PRIMARY KEY, device_name VARCHAR(128) NOT NULL, app_version VARCHAR(32) NOT NULL, first_seen BIGINT NOT NULL, last_seen BIGINT NOT NULL, customer VARCHAR(128) NOT NULL DEFAULT '', note VARCHAR(512) NOT NULL DEFAULT '', enabled INT NOT NULL DEFAULT 0, expires_at BIGINT NOT NULL DEFAULT 0, updated_at BIGINT NOT NULL DEFAULT 0) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4").execute(conn)?;
    diesel::sql_query("CREATE TABLE IF NOT EXISTS h265_license_events (id BIGINT AUTO_INCREMENT PRIMARY KEY, machine_code VARCHAR(39) NOT NULL, actor VARCHAR(64) NOT NULL, payload TEXT NOT NULL, created_at BIGINT NOT NULL, KEY idx_h265_events (machine_code,id)) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4").execute(conn)?;
    diesel::sql_query("CREATE TABLE IF NOT EXISTS h265_releases (id VARCHAR(36) PRIMARY KEY, version VARCHAR(32) NOT NULL UNIQUE, filename VARCHAR(100) NOT NULL, storage_key VARCHAR(200) NOT NULL, file_size BIGINT NOT NULL, sha256 VARCHAR(64) NOT NULL, notes TEXT NOT NULL, published INT NOT NULL DEFAULT 1, created_at BIGINT NOT NULL) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4").execute(conn)
}
fn error(status: StatusCode, message: &str) -> HttpResponse {
    HttpResponse::build(status).json(json!({"code":status.as_u16(),"message":message}))
}
fn db_error() -> HttpResponse {
    error(
        StatusCode::INTERNAL_SERVER_ERROR,
        "软件管理数据读取或保存失败",
    )
}
fn ok(data: Value) -> HttpResponse {
    HttpResponse::Ok()
        .insert_header(("Cache-Control", "no-store"))
        .json(json!({"code":0,"data":data}))
}
#[derive(QueryableByName, Serialize)]
#[serde(rename_all = "camelCase")]
struct Client {
    #[diesel(sql_type=Text)]
    machine_code: String,
    #[diesel(sql_type=Text)]
    device_name: String,
    #[diesel(sql_type=Text)]
    app_version: String,
    #[diesel(sql_type=BigInt)]
    first_seen: i64,
    #[diesel(sql_type=BigInt)]
    last_seen: i64,
    #[diesel(sql_type=Text)]
    customer: String,
    #[diesel(sql_type=Text)]
    note: String,
    #[diesel(sql_type=Integer)]
    enabled: i32,
    #[diesel(sql_type=BigInt)]
    expires_at: i64,
    #[diesel(sql_type=BigInt)]
    updated_at: i64,
}
const CLIENTS: &str = "SELECT machine_code,device_name,app_version,first_seen,last_seen,customer,note,enabled,expires_at,updated_at FROM h265_clients";
pub fn valid_version(value: &str) -> bool {
    value.len() <= 32
        && value.split('.').count() == 3
        && value.split('.').all(|part| {
            !part.is_empty() && part.len() <= 5 && part.bytes().all(|b| b.is_ascii_digit())
        })
}
fn lease_status(enabled: i32, expires: i64, now: i64) -> &'static str {
    if enabled != 1 {
        "pending"
    } else if expires != 0 && expires <= now {
        "expired"
    } else {
        "active"
    }
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ResolveRequest {
    machine_code: String,
    device_name: String,
    app_version: String,
    nonce: String,
}
pub async fn resolve(pool: web::Data<DbPool>, body: web::Json<ResolveRequest>) -> HttpResponse {
    let machine = body.machine_code.trim().to_ascii_uppercase();
    if !issuer::valid_machine_code(&machine)
        || uuid::Uuid::parse_str(&body.nonce).is_err()
        || !valid_version(&body.app_version)
        || body.device_name.trim().is_empty()
        || body.device_name.chars().count() > 128
    {
        return error(StatusCode::BAD_REQUEST, "机器码、软件版本或电脑名称无效");
    }
    if !issuer::ready() {
        return error(StatusCode::SERVICE_UNAVAILABLE, "软件授权签名服务未配置");
    }
    let mut conn = match pool.get() {
        Ok(c) => c,
        Err(_) => return db_error(),
    };
    let now = chrono::Utc::now().timestamp();
    if diesel::sql_query("INSERT INTO h265_clients (machine_code,device_name,app_version,first_seen,last_seen) VALUES (?,?,?,?,?) ON DUPLICATE KEY UPDATE device_name=VALUES(device_name),app_version=VALUES(app_version),last_seen=GREATEST(last_seen,VALUES(last_seen))")
        .bind::<Text,_>(&machine).bind::<Text,_>(body.device_name.trim()).bind::<Text,_>(&body.app_version).bind::<BigInt,_>(now).bind::<BigInt,_>(now).execute(&mut conn).is_err() { return db_error(); }
    let row = match diesel::sql_query(format!("{CLIENTS} WHERE machine_code=?"))
        .bind::<Text, _>(&machine)
        .get_result::<Client>(&mut conn)
    {
        Ok(r) => r,
        Err(_) => return db_error(),
    };
    let status = lease_status(row.enabled, row.expires_at, now);
    let lease_until = if status == "active" {
        if row.expires_at == 0 {
            now + 300
        } else {
            (now + 300).min(row.expires_at)
        }
    } else {
        now
    };
    match issuer::sign_h265_response(
        json!({"product":"hvideo-h265","machineCode":machine,"nonce":body.nonce,"serverTime":now,"status":status,"expiresAt":row.expires_at,"leaseUntil":lease_until,"customer":row.customer}),
    ) {
        Ok(response) => ok(response),
        Err(_) => error(StatusCode::SERVICE_UNAVAILABLE, "软件授权签名失败"),
    }
}
pub async fn clients(pool: web::Data<DbPool>) -> HttpResponse {
    let mut conn = match pool.get() {
        Ok(c) => c,
        Err(_) => return db_error(),
    };
    match diesel::sql_query(format!("{CLIENTS} ORDER BY last_seen DESC LIMIT 5000"))
        .load::<Client>(&mut conn)
    {
        Ok(rows) => ok(json!(rows)),
        Err(_) => db_error(),
    }
}
#[derive(Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct GrantRequest {
    customer: String,
    note: String,
    enabled: bool,
    expires_at: i64,
}
pub async fn grant(
    req: HttpRequest,
    pool: web::Data<DbPool>,
    machine: web::Path<String>,
    body: web::Json<GrantRequest>,
) -> HttpResponse {
    let actor = match req.extensions().get::<crate::auth::Claims>() {
        Some(c) if c.role == "admin" => c.sub.clone(),
        _ => return error(StatusCode::FORBIDDEN, "仅管理员可授权"),
    };
    let machine = machine.trim().to_ascii_uppercase();
    let now = chrono::Utc::now().timestamp();
    if !issuer::valid_machine_code(&machine)
        || body.customer.chars().count() > 128
        || body.note.chars().count() > 512
        || body.expires_at < 0
        || (body.enabled && body.expires_at != 0 && body.expires_at <= now)
    {
        return error(
            StatusCode::BAD_REQUEST,
            "请填写有效客户资料和未来的到期时间，永久授权使用 0",
        );
    }
    let mut conn = match pool.get() {
        Ok(c) => c,
        Err(_) => return db_error(),
    };
    let result=conn.transaction::<_,diesel::result::Error,_>(|conn| {
        diesel::sql_query(format!("{CLIENTS} WHERE machine_code=? FOR UPDATE")).bind::<Text,_>(&machine).get_result::<Client>(conn)?;
        diesel::sql_query("UPDATE h265_clients SET customer=?,note=?,enabled=?,expires_at=?,updated_at=? WHERE machine_code=?")
            .bind::<Text,_>(body.customer.trim()).bind::<Text,_>(body.note.trim()).bind::<Integer,_>(if body.enabled {1} else {0}).bind::<BigInt,_>(body.expires_at).bind::<BigInt,_>(now).bind::<Text,_>(&machine).execute(conn)?;
        diesel::sql_query("INSERT INTO h265_license_events (machine_code,actor,payload,created_at) VALUES (?,?,?,?)")
            .bind::<Text,_>(&machine).bind::<Text,_>(&actor).bind::<Text,_>(serde_json::to_string(&*body).unwrap()).bind::<BigInt,_>(now).execute(conn)
    });
    match result {
        Ok(_) => ok(json!({"machineCode":machine})),
        Err(diesel::result::Error::NotFound) => {
            error(StatusCode::NOT_FOUND, "该电脑尚未登记，请先启动软件")
        }
        Err(_) => db_error(),
    }
}
#[derive(QueryableByName)]
struct Release {
    #[diesel(sql_type=Text)]
    id: String,
    #[diesel(sql_type=Text)]
    version: String,
    #[diesel(sql_type=Text)]
    filename: String,
    #[diesel(sql_type=Text)]
    storage_key: String,
    #[diesel(sql_type=BigInt)]
    file_size: i64,
    #[diesel(sql_type=Text)]
    sha256: String,
    #[diesel(sql_type=Text)]
    notes: String,
    #[diesel(sql_type=Integer)]
    published: i32,
    #[diesel(sql_type=BigInt)]
    created_at: i64,
}
const RELEASES:&str="SELECT id,version,filename,storage_key,file_size,sha256,notes,published,created_at FROM h265_releases";
fn release_json(r: Release) -> Value {
    json!({"id":r.id,"version":r.version,"fileName":r.filename,"fileSize":r.file_size,"sha256":r.sha256,"notes":r.notes,"published":r.published==1,"createdAt":r.created_at,"downloadUrl":format!("/api/h265/releases/{}/download",r.id)})
}
async fn list_releases(pool: web::Data<DbPool>, admin: bool) -> HttpResponse {
    let mut conn = match pool.get() {
        Ok(c) => c,
        Err(_) => return db_error(),
    };
    let filter = if admin { "" } else { " WHERE published=1" };
    match diesel::sql_query(format!(
        "{RELEASES}{filter} ORDER BY created_at DESC,version DESC LIMIT 200"
    ))
    .load::<Release>(&mut conn)
    {
        Ok(rows) => ok(json!(rows
            .into_iter()
            .map(release_json)
            .collect::<Vec<_>>())),
        Err(_) => db_error(),
    }
}
pub async fn releases(pool: web::Data<DbPool>) -> HttpResponse {
    list_releases(pool, false).await
}
pub async fn admin_releases(pool: web::Data<DbPool>) -> HttpResponse {
    list_releases(pool, true).await
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ReleaseQuery {
    version: String,
    notes: String,
}
pub async fn upload(
    req: HttpRequest,
    payload: web::Payload,
    pool: web::Data<DbPool>,
    storage: web::Data<LocalStorage>,
    query: web::Query<ReleaseQuery>,
) -> actix_web::Result<HttpResponse> {
    if !valid_version(&query.version) || query.notes.chars().count() > 2000 {
        return Ok(error(
            StatusCode::BAD_REQUEST,
            "版本须为三段数字，说明不得超过 2000 字",
        ));
    }
    let file = crate::uploads::receive(
        &req,
        payload,
        &storage.root.join("h265-software"),
        512 * 1024 * 1024,
    )
    .await?;
    let expected = format!("hvideo-h265-{}.exe", query.version);
    // Reject renamed non-PE content. No uploaded executable is run on the server.
    let valid = std::fs::File::open(&file.path)
        .and_then(|mut f| {
            use std::io::{Read, Seek, SeekFrom};
            let mut header = [0u8; 64];
            f.read_exact(&mut header)?;
            if &header[..2] != b"MZ" {
                return Ok(false);
            };
            let offset = u32::from_le_bytes(header[60..64].try_into().unwrap()) as u64;
            if offset > file.size.saturating_sub(4) {
                return Ok(false);
            };
            f.seek(SeekFrom::Start(offset))?;
            let mut magic = [0; 4];
            f.read_exact(&mut magic)?;
            Ok(&magic == b"PE\0\0")
        })
        .unwrap_or(false);
    let save = if file.filename != expected || !valid {
        Err(error(
            StatusCode::BAD_REQUEST,
            &format!("请上传有效 Windows EXE，文件名应为 {expected}"),
        ))
    } else {
        match pool.get() {
            Err(_) => Err(db_error()),
            Ok(mut conn) => {
                let id = uuid::Uuid::new_v4().to_string();
                let saved=diesel::sql_query("INSERT INTO h265_releases (id,version,filename,storage_key,file_size,sha256,notes,created_at) VALUES (?,?,?,?,?,?,?,?)")
                    .bind::<Text,_>(&id).bind::<Text,_>(&query.version).bind::<Text,_>(&file.filename).bind::<Text,_>(format!("h265-software/{}",file.relative_path)).bind::<BigInt,_>(file.size as i64).bind::<Text,_>(&file.sha256).bind::<Text,_>(&query.notes).bind::<BigInt,_>(chrono::Utc::now().timestamp()).execute(&mut conn);
                match saved {
                    Ok(_) => Ok(ok(
                        json!({"id":id,"version":query.version,"sha256":file.sha256}),
                    )),
                    Err(diesel::result::Error::DatabaseError(
                        diesel::result::DatabaseErrorKind::UniqueViolation,
                        _,
                    )) => Err(error(StatusCode::CONFLICT, "此版本已存在，请升级版本号")),
                    Err(_) => Err(db_error()),
                }
            }
        }
    };
    Ok(match save {
        Ok(response) => response,
        Err(response) => {
            let _ = std::fs::remove_file(&file.path);
            if let Some(parent) = file.path.parent() {
                let _ = std::fs::remove_dir(parent);
            }
            response
        }
    })
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PublishRequest {
    published: bool,
}
pub async fn publish(
    pool: web::Data<DbPool>,
    id: web::Path<String>,
    body: web::Json<PublishRequest>,
) -> HttpResponse {
    let mut conn = match pool.get() {
        Ok(c) => c,
        Err(_) => return db_error(),
    };
    if uuid::Uuid::parse_str(&id).is_err() {
        return error(StatusCode::BAD_REQUEST, "版本编号无效");
    }
    match diesel::sql_query(format!("{RELEASES} WHERE id=?"))
        .bind::<Text, _>(id.as_str())
        .get_result::<Release>(&mut conn)
        .optional()
    {
        Ok(None) => return error(StatusCode::NOT_FOUND, "版本不存在"),
        Err(_) => return db_error(),
        _ => {}
    }
    match diesel::sql_query("UPDATE h265_releases SET published=? WHERE id=?")
        .bind::<Integer, _>(if body.published { 1 } else { 0 })
        .bind::<Text, _>(id.as_str())
        .execute(&mut conn)
    {
        Ok(_) => ok(json!({"id":id.as_str(),"published":body.published})),
        Err(_) => db_error(),
    }
}
pub async fn download(
    req: HttpRequest,
    pool: web::Data<DbPool>,
    storage: web::Data<LocalStorage>,
    id: web::Path<String>,
) -> actix_web::Result<HttpResponse> {
    let mut conn = pool
        .get()
        .map_err(actix_web::error::ErrorServiceUnavailable)?;
    let row = diesel::sql_query(format!("{RELEASES} WHERE id=? AND published=1"))
        .bind::<Text, _>(id.as_str())
        .get_result::<Release>(&mut conn)
        .optional()
        .map_err(actix_web::error::ErrorInternalServerError)?
        .ok_or_else(|| actix_web::error::ErrorNotFound("版本不存在或已下架"))?;
    let path = storage
        .path(&row.storage_key)
        .map_err(actix_web::error::ErrorNotFound)?;
    Ok(NamedFile::open_async(path)
        .await?
        .set_content_disposition(actix_web::http::header::ContentDisposition {
            disposition: actix_web::http::header::DispositionType::Attachment,
            parameters: vec![actix_web::http::header::DispositionParam::Filename(
                row.filename,
            )],
        })
        .into_response(&req))
}
pub async fn page() -> HttpResponse {
    HttpResponse::Ok()
        .content_type("text/html; charset=utf-8")
        .body(include_str!("h265-ui/download.html"))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn versions_and_grants() {
        for v in ["1.1.0", "12.34.56"] {
            assert!(valid_version(v));
        }
        for v in ["1", "1.2", "../1.2.3", "1.2.3.exe", "1.2.3.4", ""] {
            assert!(!valid_version(v));
        }
        assert_eq!(lease_status(0, 0, 100), "pending");
        assert_eq!(lease_status(1, 100, 100), "expired");
        assert_eq!(lease_status(1, 0, 100), "active");
        assert_eq!(lease_status(1, 101, 100), "active");
    }
}
