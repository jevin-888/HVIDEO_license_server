//! Independent server authorization registry. Every renewal is an immutable record.
use crate::{db::DbPool, server_license_issuer as issuer};
use actix_web::{web, HttpMessage, HttpRequest, HttpResponse};
use diesel::{
    prelude::*,
    sql_types::{BigInt, Text},
};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

pub fn migrate(conn: &mut diesel::MysqlConnection) -> QueryResult<usize> {
    diesel::sql_query("CREATE TABLE IF NOT EXISTS server_registrations (machine_code VARCHAR(39) NOT NULL PRIMARY KEY, first_seen BIGINT NOT NULL, last_seen BIGINT NOT NULL) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4").execute(conn)?;
    diesel::sql_query("CREATE TABLE IF NOT EXISTS server_storage_reports (machine_code VARCHAR(39) NOT NULL PRIMARY KEY, payload TEXT NOT NULL, received_at BIGINT NOT NULL) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4").execute(conn)?;
    diesel::sql_query("CREATE TABLE IF NOT EXISTS server_license_records (seq BIGINT NOT NULL AUTO_INCREMENT PRIMARY KEY, license_id VARCHAR(64) NOT NULL UNIQUE, request_id VARCHAR(64) NOT NULL UNIQUE, machine_code VARCHAR(39) NOT NULL, input_json TEXT NOT NULL, content MEDIUMTEXT NOT NULL, created_by VARCHAR(64) NOT NULL, created_at BIGINT NOT NULL, KEY idx_server_license_machine (machine_code,seq)) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4").execute(conn)
}
#[derive(QueryableByName)]
struct Record {
    #[diesel(sql_type=BigInt)]
    seq: i64,
    #[diesel(sql_type=Text)]
    license_id: String,
    #[diesel(sql_type=Text)]
    machine_code: String,
    #[diesel(sql_type=Text)]
    input_json: String,
    #[diesel(sql_type=Text)]
    content: String,
    #[diesel(sql_type=Text)]
    created_by: String,
    #[diesel(sql_type=BigInt)]
    created_at: i64,
}
const SELECT: &str = "SELECT seq,license_id,machine_code,input_json,content,created_by,created_at FROM server_license_records";
fn error(status: actix_web::http::StatusCode, message: &str) -> HttpResponse {
    HttpResponse::build(status).json(json!({"code":status.as_u16(),"message":message}))
}
fn database_error() -> HttpResponse {
    error(
        actix_web::http::StatusCode::INTERNAL_SERVER_ERROR,
        "服务器授权档案读取或保存失败",
    )
}
fn ok(data: Value) -> HttpResponse {
    HttpResponse::Ok()
        .insert_header(("Cache-Control", "no-store"))
        .json(json!({"code":0,"data":data}))
}
fn file(record: &Record) -> Value {
    json!({"content":record.content,"licenseId":record.license_id,"fileName":"server.lic"})
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct IssueRequest {
    request_id: String,
    input: issuer::GenerateServerLicenseInput,
}

pub async fn issue(
    req: HttpRequest,
    pool: web::Data<DbPool>,
    body: web::Json<IssueRequest>,
) -> HttpResponse {
    let actor = match req.extensions().get::<crate::auth::Claims>() {
        Some(c) if c.role == "admin" => c.sub.clone(),
        _ => {
            return error(
                actix_web::http::StatusCode::FORBIDDEN,
                "仅管理员可签发服务器授权",
            )
        }
    };
    if uuid::Uuid::parse_str(&body.request_id).is_err() {
        return error(
            actix_web::http::StatusCode::BAD_REQUEST,
            "无效的签发请求编号",
        );
    }
    let mut input = match serde_json::to_value(&body.input) {
        Ok(v) => v,
        Err(_) => return error(actix_web::http::StatusCode::BAD_REQUEST, "授权参数无效"),
    };
    input["machineCode"] = Value::String(body.input.machine_code.trim().to_ascii_uppercase());
    let input_json = input.to_string();
    let mut conn = match pool.get() {
        Ok(c) => c,
        Err(_) => return database_error(),
    };
    let existing = diesel::sql_query(format!("{SELECT} WHERE request_id=?"))
        .bind::<Text, _>(&body.request_id)
        .get_result::<Record>(&mut conn)
        .optional();
    match existing {
        Ok(Some(r)) => {
            return if r.created_by == actor && r.input_json == input_json {
                ok(file(&r))
            } else {
                error(
                    actix_web::http::StatusCode::CONFLICT,
                    "签发请求编号已被使用，请重新提交",
                )
            }
        }
        Err(_) => return database_error(),
        _ => {}
    }
    let now = chrono::Utc::now().timestamp();
    if body.input.issued_at.abs_diff(now) > 300 || body.input.expires_at <= now {
        return error(
            actix_web::http::StatusCode::BAD_REQUEST,
            "请校准电脑时间并选择未来到期日期",
        );
    }
    if !issuer::ready() {
        return error(
            actix_web::http::StatusCode::SERVICE_UNAVAILABLE,
            "云端签发密钥未配置或不匹配",
        );
    }
    let normalized: issuer::GenerateServerLicenseInput = serde_json::from_value(input).unwrap();
    let result = match issuer::generate_server_license(normalized) {
        Ok(r) => r,
        Err(e) => return error(actix_web::http::StatusCode::BAD_REQUEST, &e),
    };
    let saved=diesel::sql_query("INSERT INTO server_license_records (license_id,request_id,machine_code,input_json,content,created_by,created_at) VALUES (?,?,?,?,?,?,?)")
        .bind::<Text,_>(&result.license_id).bind::<Text,_>(&body.request_id).bind::<Text,_>(body.input.machine_code.trim().to_ascii_uppercase())
        .bind::<Text,_>(&input_json).bind::<Text,_>(&result.content).bind::<Text,_>(&actor).bind::<BigInt,_>(now).execute(&mut conn);
    if saved.is_err() {
        // Concurrent retry of the same request returns the one committed result.
        if let Ok(r) = diesel::sql_query(format!("{SELECT} WHERE request_id=?"))
            .bind::<Text, _>(&body.request_id)
            .get_result::<Record>(&mut conn)
        {
            if r.created_by == actor && r.input_json == input_json {
                return ok(file(&r));
            }
        }
        return database_error();
    }
    ok(serde_json::to_value(result).unwrap())
}
pub async fn list(pool: web::Data<DbPool>) -> HttpResponse {
    let mut conn = match pool.get() {
        Ok(c) => c,
        Err(_) => return database_error(),
    };
    let rows =
        match diesel::sql_query(format!("{SELECT} ORDER BY seq DESC")).load::<Record>(&mut conn) {
            Ok(r) => r,
            Err(_) => return database_error(),
        };
    let mut records = Vec::new();
    for row in rows {
        let mut data: Value = match serde_json::from_str(&row.input_json) {
            Ok(v) => v,
            Err(_) => return database_error(),
        };
        data["sequence"] = json!(row.seq);
        data["licenseId"] = json!(row.license_id);
        data["machineCode"] = json!(row.machine_code);
        data["archivedAt"] = json!(row.created_at);
        data["filePath"] = json!("云端档案 / server.lic");
        records.push(data);
    }
    ok(json!(records))
}
pub async fn download(pool: web::Data<DbPool>, id: web::Path<String>) -> HttpResponse {
    let mut conn = match pool.get() {
        Ok(c) => c,
        Err(_) => return database_error(),
    };
    match diesel::sql_query(format!("{SELECT} WHERE license_id=?"))
        .bind::<Text, _>(id.into_inner())
        .get_result::<Record>(&mut conn)
        .optional()
    {
        Ok(Some(row)) => ok(file(&row)),
        Ok(None) => error(actix_web::http::StatusCode::NOT_FOUND, "授权档案不存在"),
        Err(_) => database_error(),
    }
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ResolveRequest {
    machine_code: String,
    nonce: String,
    storage: Option<StorageReport>,
}
#[derive(Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct StorageReport {
    disks: Vec<DiskReport>,
    update_directory: String,
    update_available_bytes: Option<u64>,
}
#[derive(Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct DiskReport {
    mount_point: String,
    total_bytes: u64,
    available_bytes: u64,
}
impl StorageReport {
    fn valid(&self) -> bool {
        self.disks.len() <= 64
            && self.update_directory.len() <= 2048
            && self
                .update_available_bytes
                .is_none_or(|v| v <= 9_007_199_254_740_991)
            && self.disks.iter().all(|d| {
                !d.mount_point.is_empty()
                    && d.mount_point.len() <= 512
                    && d.available_bytes <= d.total_bytes
                    && d.total_bytes <= 9_007_199_254_740_991
            })
            && self
                .disks
                .iter()
                .map(|d| &d.mount_point)
                .collect::<std::collections::HashSet<_>>()
                .len()
                == self.disks.len()
    }
}
#[derive(QueryableByName)]
struct StoredStorage {
    #[diesel(sql_type=Text)]
    machine_code: String,
    #[diesel(sql_type=Text)]
    payload: String,
    #[diesel(sql_type=BigInt)]
    received_at: i64,
}
#[derive(QueryableByName)]
struct Registration {
    #[diesel(sql_type=Text)]
    machine_code: String,
    #[diesel(sql_type=BigInt)]
    first_seen: i64,
    #[diesel(sql_type=BigInt)]
    last_seen: i64,
}

pub async fn registrations(pool: web::Data<DbPool>) -> HttpResponse {
    let mut conn = match pool.get() {
        Ok(c) => c,
        Err(_) => return database_error(),
    };
    let rows = match diesel::sql_query("SELECT machine_code,first_seen,last_seen FROM server_registrations ORDER BY first_seen DESC,machine_code")
        .load::<Registration>(&mut conn) {
        Ok(rows) => rows,
        Err(_) => return database_error(),
    };
    let storage = match diesel::sql_query(
        "SELECT machine_code,payload,received_at FROM server_storage_reports",
    )
    .load::<StoredStorage>(&mut conn)
    {
        Ok(rows) => rows
            .into_iter()
            .map(|r| (r.machine_code, (r.payload, r.received_at)))
            .collect::<std::collections::HashMap<_, _>>(),
        Err(_) => return database_error(),
    };
    let now = chrono::Utc::now().timestamp();
    ok(json!(rows
        .into_iter()
        .map(|row| json!({
            "machineCode": row.machine_code,
            "firstSeen": row.first_seen,
            "lastSeen": row.last_seen,
            "online": now.saturating_sub(row.last_seen) <= 180,
            "storage": storage.get(&row.machine_code).and_then(|(p,_)|serde_json::from_str::<Value>(p).ok()),
            "storageReportedAt":storage.get(&row.machine_code).map(|(_,at)|at)
        }))
        .collect::<Vec<_>>()))
}

pub async fn resolve(pool: web::Data<DbPool>, body: web::Json<ResolveRequest>) -> HttpResponse {
    let machine = body.machine_code.trim().to_ascii_uppercase();
    if !issuer::valid_machine_code(&machine) || uuid::Uuid::parse_str(&body.nonce).is_err() {
        return error(
            actix_web::http::StatusCode::BAD_REQUEST,
            "机器码或请求编号格式错误",
        );
    }
    if body.storage.as_ref().is_some_and(|s| !s.valid()) {
        return error(actix_web::http::StatusCode::BAD_REQUEST, "磁盘信息格式无效");
    }
    let mut conn = match pool.get() {
        Ok(c) => c,
        Err(_) => return database_error(),
    };
    // Startup and subsequent polling report the stable server ID, even before a grant exists.
    // Registration never grants permissions; only an administrator can issue a signed license.
    let now = chrono::Utc::now().timestamp();
    if diesel::sql_query("INSERT INTO server_registrations (machine_code,first_seen,last_seen) VALUES (?,?,?) ON DUPLICATE KEY UPDATE last_seen=GREATEST(last_seen,VALUES(last_seen))")
        .bind::<Text,_>(&machine).bind::<BigInt,_>(now).bind::<BigInt,_>(now)
        .execute(&mut conn).is_err() {
        return database_error();
    }
    if let Some(storage) = &body.storage {
        if diesel::sql_query("INSERT INTO server_storage_reports(machine_code,payload,received_at) VALUES(?,?,?) ON DUPLICATE KEY UPDATE payload=VALUES(payload),received_at=VALUES(received_at)")
            .bind::<Text,_>(&machine).bind::<Text,_>(serde_json::to_string(storage).unwrap()).bind::<BigInt,_>(now).execute(&mut conn).is_err() {
            return database_error();
        }
    }
    let row = match diesel::sql_query(format!(
        "{SELECT} WHERE machine_code=? ORDER BY seq DESC LIMIT 1"
    ))
    .bind::<Text, _>(&machine)
    .get_result::<Record>(&mut conn)
    .optional()
    {
        Ok(r) => r,
        Err(_) => return database_error(),
    };
    match issuer::sign_response(&machine, &body.nonce, row.map(|r| r.content)) {
        Ok(response) => ok(response),
        Err(_) => error(
            actix_web::http::StatusCode::SERVICE_UNAVAILABLE,
            "云端服务器授权服务尚未配置",
        ),
    }
}

pub async fn page() -> HttpResponse {
    HttpResponse::TemporaryRedirect()
        .insert_header(("Location", "/admin#server-licenses"))
        .finish()
}
