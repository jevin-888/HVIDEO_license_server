//! Dedicated cloud registry and authorization records for physical matrix nodes.
use crate::{db::DbPool, server_license_issuer as issuer};
use actix_web::{web, HttpMessage, HttpRequest, HttpResponse};
use diesel::{prelude::*, sql_types::{BigInt, Text}};
use serde::Deserialize;
use serde_json::{json, Value};
use uuid::Uuid;

const PRODUCT: &str = "distributed-matrix-node";

pub fn migrate(conn: &mut diesel::MysqlConnection) -> QueryResult<usize> {
    diesel::sql_query("CREATE TABLE IF NOT EXISTS matrix_node_registrations (serial_number VARCHAR(128) NOT NULL PRIMARY KEY, first_seen BIGINT NOT NULL, last_seen BIGINT NOT NULL) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4").execute(conn)?;
    diesel::sql_query("CREATE TABLE IF NOT EXISTS matrix_node_license_records (seq BIGINT NOT NULL AUTO_INCREMENT PRIMARY KEY, license_id VARCHAR(64) NOT NULL UNIQUE, request_id VARCHAR(64) NOT NULL UNIQUE, serial_number VARCHAR(128) NOT NULL, content MEDIUMTEXT NOT NULL, created_by VARCHAR(64) NOT NULL, created_at BIGINT NOT NULL, KEY idx_matrix_license_serial (serial_number,seq)) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4").execute(conn)
}

fn error(status: actix_web::http::StatusCode, message: &str) -> HttpResponse {
    HttpResponse::build(status).json(json!({"code":status.as_u16(),"message":message}))
}
fn ok(data: Value) -> HttpResponse {
    HttpResponse::Ok().insert_header(("Cache-Control", "no-store")).json(json!({"code":0,"data":data}))
}
fn valid_serial(value: &str) -> bool {
    !value.is_empty() && value.len() <= 128 && value.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}
fn signed_payload(id: &str, serial: &str, expiry: i64, now: i64) -> Result<String, String> {
    let mut payload = json!({"version":1,"product":PRODUCT,"licenseId":id,"serialNumber":serial,"issuedAt":now,"expiresAt":expiry});
    let signature = issuer::sign_matrix_payload(&payload)?;
    payload["signature"] = Value::String(signature);
    Ok(payload.to_string())
}

#[derive(QueryableByName)]
struct Registration {
    #[diesel(sql_type=Text)] serial_number: String,
    #[diesel(sql_type=BigInt)] first_seen: i64,
    #[diesel(sql_type=BigInt)] last_seen: i64,
}
#[derive(QueryableByName)]
struct License {
    #[diesel(sql_type=Text)] license_id: String,
    #[diesel(sql_type=Text)] content: String,
    #[diesel(sql_type=BigInt)] created_at: i64,
}

#[derive(Deserialize)]
#[serde(rename_all="camelCase", deny_unknown_fields)]
pub struct ResolveRequest { serial_number: String, nonce: String }

pub async fn resolve(pool: web::Data<DbPool>, body: web::Json<ResolveRequest>) -> HttpResponse {
    let serial = body.serial_number.trim().to_string();
    if !valid_serial(&serial) || Uuid::parse_str(&body.nonce).is_err() {
        return error(actix_web::http::StatusCode::BAD_REQUEST, "设备序列号或请求编号格式错误");
    }
    let mut conn = match pool.get() { Ok(c) => c, Err(_) => return error(actix_web::http::StatusCode::INTERNAL_SERVER_ERROR, "授权数据库不可用") };
    let now = chrono::Utc::now().timestamp();
    if diesel::sql_query("INSERT INTO matrix_node_registrations(serial_number,first_seen,last_seen) VALUES(?,?,?) ON DUPLICATE KEY UPDATE last_seen=GREATEST(last_seen,VALUES(last_seen))")
        .bind::<Text,_>(&serial).bind::<BigInt,_>(now).bind::<BigInt,_>(now).execute(&mut conn).is_err() {
        return error(actix_web::http::StatusCode::INTERNAL_SERVER_ERROR, "设备登记失败");
    }
    let license = diesel::sql_query("SELECT license_id,content,created_at FROM matrix_node_license_records WHERE serial_number=? ORDER BY seq DESC LIMIT 1")
        .bind::<Text,_>(&serial).get_result::<License>(&mut conn).optional();
    let content = match license { Ok(row) => row.map(|r| r.content), Err(_) => return error(actix_web::http::StatusCode::INTERNAL_SERVER_ERROR, "授权读取失败") };
    let response = json!({"product":"distributed-matrix-node-response","serialNumber":serial,"nonce":body.nonce,"serverTime":now,"content":content});
    match issuer::sign_matrix_payload(&response) {
        Ok(signature) => { let mut response=response; response["signature"]=Value::String(signature); ok(response) }
        Err(_) => error(actix_web::http::StatusCode::SERVICE_UNAVAILABLE, "云端矩阵授权签名服务未配置"),
    }
}

pub async fn list(pool: web::Data<DbPool>) -> HttpResponse {
    let mut conn=match pool.get(){Ok(c)=>c,Err(_)=>return error(actix_web::http::StatusCode::INTERNAL_SERVER_ERROR,"授权数据库不可用")};
    let rows=match diesel::sql_query("SELECT serial_number,first_seen,last_seen FROM matrix_node_registrations ORDER BY first_seen DESC")
        .load::<Registration>(&mut conn){Ok(rows)=>rows,Err(_)=>return error(actix_web::http::StatusCode::INTERNAL_SERVER_ERROR,"设备列表读取失败")};
    let mut data=Vec::new();
    for row in rows {
        let license=diesel::sql_query("SELECT license_id,content,created_at FROM matrix_node_license_records WHERE serial_number=? ORDER BY seq DESC LIMIT 1")
            .bind::<Text,_>(&row.serial_number).get_result::<License>(&mut conn).optional();
        let license=match license {Ok(v)=>v,Err(_)=>return error(actix_web::http::StatusCode::INTERNAL_SERVER_ERROR,"授权读取失败")};
        let parsed=license.as_ref().and_then(|v|serde_json::from_str::<Value>(&v.content).ok());
        let expires=parsed.as_ref().and_then(|v|v.get("expiresAt")).and_then(Value::as_i64);
        let now=chrono::Utc::now().timestamp();
        data.push(json!({"serialNumber":row.serial_number,"firstSeen":row.first_seen,"lastSeen":row.last_seen,"online":now.saturating_sub(row.last_seen)<=180,"licenseId":license.as_ref().map(|v|v.license_id.as_str()),"issuedAt":license.as_ref().map(|v|v.created_at),"expiresAt":expires,"licensed":expires.is_some_and(|v|v>now)}));
    }
    ok(Value::Array(data))
}

#[derive(Deserialize)]
#[serde(rename_all="camelCase", deny_unknown_fields)]
pub struct IssueRequest { request_id:String, serial_number:String, expires_at:i64 }
pub async fn issue(req:HttpRequest,pool:web::Data<DbPool>,body:web::Json<IssueRequest>)->HttpResponse{
    let actor=match req.extensions().get::<crate::auth::Claims>(){Some(c) if c.role=="admin"=>c.sub.clone(),_=>return error(actix_web::http::StatusCode::FORBIDDEN,"仅管理员可签发矩阵节点授权")};
    let serial=body.serial_number.trim().to_string(); let now=chrono::Utc::now().timestamp();
    if !valid_serial(&serial)||Uuid::parse_str(&body.request_id).is_err()||body.expires_at<=now{return error(actix_web::http::StatusCode::BAD_REQUEST,"序列号、请求编号或到期时间无效")}
    if !issuer::ready(){return error(actix_web::http::StatusCode::SERVICE_UNAVAILABLE,"云端签发密钥未配置或不匹配")}
    let license_id=Uuid::new_v4().to_string();
    let content=match signed_payload(&license_id,&serial,body.expires_at,now){Ok(v)=>v,Err(_)=>return error(actix_web::http::StatusCode::SERVICE_UNAVAILABLE,"授权签名失败")};
    let mut conn=match pool.get(){Ok(c)=>c,Err(_)=>return error(actix_web::http::StatusCode::INTERNAL_SERVER_ERROR,"授权数据库不可用")};
    if diesel::sql_query("INSERT INTO matrix_node_license_records(license_id,request_id,serial_number,content,created_by,created_at) VALUES(?,?,?,?,?,?)")
        .bind::<Text,_>(&license_id).bind::<Text,_>(&body.request_id).bind::<Text,_>(&serial).bind::<Text,_>(&content).bind::<Text,_>(&actor).bind::<BigInt,_>(now).execute(&mut conn).is_err(){return error(actix_web::http::StatusCode::CONFLICT,"签发保存失败，请重新提交")}
    ok(json!({"licenseId":license_id,"serialNumber":serial,"expiresAt":body.expires_at,"content":content}))
}
