//! Cloud issued player `license.dat` records.  The payload is the same v2
//! contract produced by license-tool; only the signature is produced here.
use crate::{db::DbPool, server_player_license::PlayerLicense};
use actix_web::{web, HttpMessage, HttpRequest, HttpResponse};
use diesel::{
    prelude::*,
    sql_types::{BigInt, Text},
};
use hmac::{Hmac, Mac};
use serde::Deserialize;
use serde_json::{json, Value};
use sha2::Sha256;
use std::collections::BTreeMap;
use uuid::Uuid;

type HmacSha256 = Hmac<Sha256>;
const SELECT: &str = "SELECT seq,license_id,device_fingerprint,input_json,content,created_by,created_at FROM player_license_records";

#[derive(QueryableByName)]
struct Record {
    #[diesel(sql_type=BigInt)]
    seq: i64,
    #[diesel(sql_type=Text)]
    license_id: String,
    #[diesel(sql_type=Text)]
    device_fingerprint: String,
    #[diesel(sql_type=Text)]
    input_json: String,
    #[diesel(sql_type=Text)]
    content: String,
    #[diesel(sql_type=Text)]
    created_by: String,
    #[diesel(sql_type=BigInt)]
    created_at: i64,
}

pub fn migrate(conn: &mut diesel::MysqlConnection) -> QueryResult<usize> {
    diesel::sql_query("CREATE TABLE IF NOT EXISTS player_license_records (seq BIGINT NOT NULL AUTO_INCREMENT PRIMARY KEY, license_id VARCHAR(64) NOT NULL UNIQUE, request_id VARCHAR(64) NOT NULL UNIQUE, device_fingerprint VARCHAR(255) NOT NULL, input_json TEXT NOT NULL, content MEDIUMTEXT NOT NULL, created_by VARCHAR(64) NOT NULL, created_at BIGINT NOT NULL, KEY idx_player_license_device (device_fingerprint,seq)) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4").execute(conn)
}

fn error(status: actix_web::http::StatusCode, message: &str) -> HttpResponse {
    HttpResponse::build(status).json(json!({"code":status.as_u16(),"message":message}))
}
fn ok(data: Value) -> HttpResponse {
    HttpResponse::Ok()
        .insert_header(("Cache-Control", "no-store"))
        .json(json!({"code":0,"data":data}))
}
fn canonical(value: &Value) -> String {
    match value {
        Value::Object(map) => {
            let sorted: BTreeMap<_, _> = map.iter().collect();
            format!(
                "{{{}}}",
                sorted
                    .iter()
                    .map(|(k, v)| format!("\"{}\":{}", escape_json_string(k), canonical(v)))
                    .collect::<Vec<_>>()
                    .join(",")
            )
        }
        Value::Array(values) => format!(
            "[{}]",
            values.iter().map(canonical).collect::<Vec<_>>().join(",")
        ),
        Value::Number(number) => {
            if let Some(value) = number.as_i64() {
                value.to_string()
            } else if let Some(value) = number.as_u64() {
                value.to_string()
            } else if let Some(value) = number.as_f64() {
                if value.fract() == 0.0 && value >= i64::MIN as f64 && value <= i64::MAX as f64 {
                    (value as i64).to_string()
                } else {
                    number.to_string()
                }
            } else {
                number.to_string()
            }
        }
        Value::String(value) => format!("\"{}\"", escape_json_string(value)),
        _ => serde_json::to_string(value).unwrap(),
    }
}

fn escape_json_string(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for c in value.chars() {
        let u = c as u32;
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\u{0008}' => out.push_str("\\b"),
            '\u{000c}' => out.push_str("\\f"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            _ if u <= 0x1f => out.push_str(&format!("\\u{u:04x}")),
            _ if u > 0x7f && u <= 0xffff => out.push_str(&format!("\\u{u:04x}")),
            _ if u > 0x7f => {
                let v = u - 0x1_0000;
                out.push_str(&format!("\\u{:04x}\\u{:04x}", (v >> 10) + 0xd800, (v & 0x3ff) + 0xdc00));
            }
            _ => out.push(c),
        }
    }
    out
}
fn hmac_key() -> Result<String, String> {
    let key = match std::env::var("PLAYER_LICENSE_HMAC_KEY_FILE") {
        Ok(path) => std::fs::read_to_string(path)
            .map_err(|_| "云端播放器授权密钥文件不可读取".to_string())?,
        Err(_) => std::env::var("PLAYER_LICENSE_HMAC_KEY")
            .or_else(|_| std::env::var("LICENSE_HMAC_KEY"))
            .or_else(|_| std::fs::read_to_string("/run/secrets/player-license.key"))
            .map_err(|_| "云端播放器授权密钥未配置".to_string())?,
    };
    let key = key.trim().to_owned();
    if key.len() < 16 {
        return Err("云端播放器授权密钥长度不足".into());
    }
    Ok(key)
}
fn sign(mut payload: Value) -> Result<String, String> {
    let key = hmac_key()?;
    let mut mac = HmacSha256::new_from_slice(key.as_bytes()).map_err(|e| e.to_string())?;
    mac.update(canonical(&payload).as_bytes());
    payload["signature"] = Value::String(hex::encode(mac.finalize().into_bytes()));
    Ok(base64::Engine::encode(
        &base64::engine::general_purpose::STANDARD,
        serde_json::to_vec(&payload).map_err(|e| e.to_string())?,
    ))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct IssueRequest {
    request_id: String,
    device_fingerprint: String,
    device_serial: Option<String>,
    supplier_name: Option<String>,
    customer_name: String,
    customer_address: Option<String>,
    customer_contact: Option<String>,
    input_channel_count: Option<i32>,
    modules: Vec<String>,
    enabled_layers: Vec<i32>,
    usage_mode: String,
    arrears_amount: Option<f64>,
    payment_qr_url: Option<String>,
    issue_time: i64,
    expiry_time: i64,
}

fn payload(input: &IssueRequest) -> Result<Value, String> {
    let channels = input.input_channel_count.unwrap_or(0);
    if input.device_fingerprint.trim().is_empty()
        || input.device_fingerprint.trim().len() > 255
        || input.customer_name.trim().is_empty()
        || input.customer_name.trim().len() > 255
        || input.issue_time <= 0
        || input.issue_time > chrono::Utc::now().timestamp() + 300
        || input.expiry_time <= input.issue_time
        || input.expiry_time <= chrono::Utc::now().timestamp()
    {
        return Err("设备指纹、客户名称和有效期不能为空".into());
    }
    if channels < 0 || input.arrears_amount.is_some_and(|v| !v.is_finite() || v < 0.0) {
        return Err("输入通道数或欠费金额无效".into());
    }
    let license = PlayerLicense {
        modules: input.modules.clone(),
        enabled_layers: input.enabled_layers.clone(),
        input_channel_count: channels.max(0) as u32,
        usage_mode: input.usage_mode.clone(),
    };
    license.validate()?;
    let mut licensed = json!({"modules":license.modules,"enabled_layers":license.enabled_layers,"usage_mode":license.usage_mode,"arrears_amount":input.arrears_amount.unwrap_or(0.0),"payment_qr_url":input.payment_qr_url.clone().unwrap_or_default()});
    if channels > 0 { licensed["input_channel_count"] = json!(channels); }
    Ok(
        json!({"version":2,"customer":{"name":input.customer_name.trim(),"address":input.customer_address.clone().unwrap_or_default(),"contact":input.customer_contact.clone().unwrap_or_default()},"supplier":{"name":input.supplier_name.clone().unwrap_or_default()},"license":licensed,"device":{"fingerprint":input.device_fingerprint.trim(),"serial":input.device_serial.clone().unwrap_or_default()},"validity":{"issue_time":input.issue_time,"expiry_time":input.expiry_time}}),
    )
}

struct Scope {
    actor: String,
    admin: bool,
    permission: crate::agent_player_permissions::Permission,
}
fn scope(req: &HttpRequest, conn: &mut MysqlConnection) -> Result<Scope, HttpResponse> {
    let actor = req.extensions().get::<crate::auth::Claims>().map(|c| c.sub.clone())
        .ok_or_else(|| error(actix_web::http::StatusCode::UNAUTHORIZED,"请先登录"))?;
    use crate::schema::users;
    // Serializes grants with permission edits. In read-only handlers this lock ends with the statement.
    let (role,status)=users::table.find(&actor).select((users::role,users::status)).for_update()
        .first::<(String,String)>(conn).map_err(|_|error(actix_web::http::StatusCode::FORBIDDEN,"账号不可用"))?;
    let permission=crate::agent_player_permissions::get(conn,&actor)
        .map_err(|_|error(actix_web::http::StatusCode::INTERNAL_SERVER_ERROR,"读取授权权限失败"))?;
    if status != "active" || (role != "admin" && (role != "agent" || !permission.enabled)) {
        return Err(error(actix_web::http::StatusCode::FORBIDDEN,"管理员尚未开放播放器授权权限"));
    }
    Ok(Scope{actor,admin:role=="admin",permission})
}
fn check_device(scope: &Scope, conn: &mut MysqlConnection, fp: &str) -> Result<(),HttpResponse> {
    use crate::schema::devices;
    let owner=devices::table.filter(devices::fingerprint.eq(fp)).select(devices::agent_id).for_update()
        .first::<Option<String>>(conn).optional()
        .map_err(|_|error(actix_web::http::StatusCode::INTERNAL_SERVER_ERROR,"设备查询失败"))?;
    match owner {
        None=>Err(error(actix_web::http::StatusCode::BAD_REQUEST,"设备未注册")),
        Some(owner) if scope.admin || owner.as_deref()==Some(scope.actor.as_str())=>Ok(()),
        _=>Err(error(actix_web::http::StatusCode::FORBIDDEN,"只能操作自己名下设备的授权")),
    }
}
fn check_modules(scope: &Scope, input: &Value) -> Result<(),HttpResponse> {
    let modules:Vec<String>=serde_json::from_value(input["license"]["modules"].clone())
        .map_err(|_|error(actix_web::http::StatusCode::FORBIDDEN,"授权模块无法校验"))?;
    if !scope.admin && !scope.permission.allows(&modules) {
        return Err(error(actix_web::http::StatusCode::FORBIDDEN,"包含管理员未分配的授权模块"));
    }
    Ok(())
}

pub async fn issue(
    req: HttpRequest,
    pool: web::Data<DbPool>,
    body: web::Json<IssueRequest>,
) -> HttpResponse {
    let mut conn=match pool.get(){Ok(c)=>c,Err(_)=>return error(actix_web::http::StatusCode::INTERNAL_SERVER_ERROR,"数据库不可用")};
    conn.transaction::<HttpResponse,diesel::result::Error,_>(|conn| Ok(issue_in_transaction(&req,conn,&body)))
        .unwrap_or_else(|_|error(actix_web::http::StatusCode::INTERNAL_SERVER_ERROR,"签发事务失败"))
}
fn issue_in_transaction(req: &HttpRequest, conn: &mut MysqlConnection, body: &IssueRequest) -> HttpResponse {
    let scope=match scope(req,conn){Ok(s)=>s,Err(r)=>return r};
    let actor=&scope.actor;
    if Uuid::parse_str(&body.request_id).is_err() {
        return error(
            actix_web::http::StatusCode::BAD_REQUEST,
            "无效的签发请求编号",
        );
    }
    let input = match payload(&body) {
        Ok(v) => v,
        Err(e) => return error(actix_web::http::StatusCode::BAD_REQUEST, &e),
    };
    let input_json = input.to_string();
    if let Err(r)=check_device(&scope,conn,body.device_fingerprint.trim()){return r;}
    if let Err(r)=check_modules(&scope,&input){return r;}
    let previous = match diesel::sql_query(format!("{SELECT} WHERE request_id=?"))
        .bind::<Text, _>(&body.request_id)
        .get_result::<Record>(conn)
        .optional()
    {
        Ok(record) => record,
        Err(_) => return error(actix_web::http::StatusCode::INTERNAL_SERVER_ERROR, "播放器授权档案读取失败"),
    };
    if let Some(r) = previous {
        return if r.created_by == *actor && r.input_json == input_json {
            ok(json!({"content":r.content,"licenseId":r.license_id,"fileName":"license.dat"}))
        } else {
            error(
                actix_web::http::StatusCode::CONFLICT,
                "签发请求编号已被使用",
            )
        };
    }
    let content = match sign(input) {
        Ok(v) => v,
        Err(e) => return error(actix_web::http::StatusCode::SERVICE_UNAVAILABLE, &e),
    };
    let license_id = Uuid::new_v4().to_string();
    let now = chrono::Utc::now().timestamp();
    let saved = diesel::sql_query("INSERT INTO player_license_records (license_id,request_id,device_fingerprint,input_json,content,created_by,created_at) VALUES (?,?,?,?,?,?,?)").bind::<Text,_>(&license_id).bind::<Text,_>(&body.request_id).bind::<Text,_>(body.device_fingerprint.trim()).bind::<Text,_>(&input_json).bind::<Text,_>(&content).bind::<Text,_>(&actor).bind::<BigInt,_>(now).execute(conn);
    if saved.is_err() {
        // Resolve concurrent retries against the unique request ID, without issuing twice.
        if let Ok(r) = diesel::sql_query(format!("{SELECT} WHERE request_id=?"))
            .bind::<Text, _>(&body.request_id).get_result::<Record>(conn) {
            return if r.created_by == *actor && r.input_json == input_json {
                ok(json!({"content":r.content,"licenseId":r.license_id,"fileName":"license.dat"}))
            } else {
                error(actix_web::http::StatusCode::CONFLICT, "签发请求编号已被使用")
            };
        }
        return error(
            actix_web::http::StatusCode::INTERNAL_SERVER_ERROR,
            "播放器授权档案保存失败",
        );
    }
    ok(json!({"content":content,"licenseId":license_id,"fileName":"license.dat"}))
}

pub async fn list(req: HttpRequest, pool: web::Data<DbPool>) -> HttpResponse {
    let mut conn = match pool.get() {
        Ok(c) => c,
        Err(_) => {
            return error(
                actix_web::http::StatusCode::INTERNAL_SERVER_ERROR,
                "数据库不可用",
            )
        }
    };
    let scoped=conn.transaction::<Result<(Scope,Vec<Record>),HttpResponse>,diesel::result::Error,_>(|conn| {
        let scope=match scope(&req,conn){Ok(scope)=>scope,Err(response)=>return Ok(Err(response))};
        let rows=if scope.admin {
            match diesel::sql_query(format!("{SELECT} ORDER BY seq DESC")).load::<Record>(conn){Ok(rows)=>rows,Err(_)=>return Ok(Err(error(actix_web::http::StatusCode::INTERNAL_SERVER_ERROR,"播放器授权档案读取失败")))}
        } else {
            match diesel::sql_query("SELECT player_license_records.seq,player_license_records.license_id,player_license_records.device_fingerprint,player_license_records.input_json,player_license_records.content,player_license_records.created_by,player_license_records.created_at FROM player_license_records INNER JOIN devices ON devices.fingerprint=player_license_records.device_fingerprint WHERE devices.agent_id=? ORDER BY player_license_records.seq DESC")
                .bind::<Text,_>(&scope.actor).load::<Record>(conn){Ok(rows)=>rows,Err(_)=>return Ok(Err(error(actix_web::http::StatusCode::INTERNAL_SERVER_ERROR,"播放器授权档案读取失败")))}
        };
        Ok::<_,HttpResponse>((scope,rows))
    });
    let (scope,rows)=match scoped {Ok(Ok(v))=>v,Ok(Err(r))=>return r,Err(_)=>return error(actix_web::http::StatusCode::INTERNAL_SERVER_ERROR,"读取授权时发生数据库错误")};
    let mut out = Vec::new();
    for r in rows {
        if let Ok(mut v) = serde_json::from_str::<Value>(&r.input_json) {
            v["sequence"] = json!(r.seq);
            v["licenseId"] = json!(r.license_id);
            v["deviceFingerprint"] = json!(r.device_fingerprint);
            // Keep the fingerprint for diagnostics, but expose the serial as
            // the stable human-facing identifier in authorization history.
            let serial = v
                .get("device")
                .and_then(|device| device.get("serial"))
                .and_then(Value::as_str)
                .filter(|value| !value.trim().is_empty())
                .unwrap_or("");
            v["deviceSerial"] = json!(serial);
            v["createdBy"] = json!(r.created_by);
            v["createdAt"] = json!(r.created_at);
            out.push(v);
        }
    }
    ok(json!(out))
}
pub async fn download(req: HttpRequest, pool: web::Data<DbPool>, id: web::Path<String>) -> HttpResponse {
    let mut c = match pool.get() {
        Ok(v) => v,
        Err(_) => {
            return error(
                actix_web::http::StatusCode::INTERNAL_SERVER_ERROR,
                "数据库不可用",
            )
        }
    };
    let id=id.into_inner();
    c.transaction::<HttpResponse,diesel::result::Error,_>(|conn| Ok(download_in_transaction(&req,conn,&id)))
        .unwrap_or_else(|_|error(actix_web::http::StatusCode::INTERNAL_SERVER_ERROR,"下载事务失败"))
}
fn download_in_transaction(req: &HttpRequest, conn: &mut MysqlConnection, id: &str) -> HttpResponse {
    let scope=match scope(req,conn){Ok(s)=>s,Err(r)=>return r};
    match diesel::sql_query(format!("{SELECT} WHERE license_id=? FOR UPDATE"))
        .bind::<Text, _>(id)
        .get_result::<Record>(conn)
        .optional()
    {
        Ok(Some(r)) => {
            if let Err(response)=check_device(&scope,conn,&r.device_fingerprint){return response;}
            let input=match serde_json::from_str::<Value>(&r.input_json){Ok(v)=>v,Err(_)=>return error(actix_web::http::StatusCode::INTERNAL_SERVER_ERROR,"授权档案损坏")};
            if let Err(response)=check_modules(&scope,&input){return response;}
            ok(json!({"content":r.content,"licenseId":r.license_id,"fileName":"license.dat"}))
        }
        Ok(None) => error(actix_web::http::StatusCode::NOT_FOUND, "授权档案不存在"),
        Err(_) => error(
            actix_web::http::StatusCode::INTERNAL_SERVER_ERROR,
            "读取失败",
        ),
    }
}
pub async fn resolve(
    pool: web::Data<DbPool>,
    query: web::Query<std::collections::HashMap<String, String>>,
) -> HttpResponse {
    let fp = match query.get("fingerprint") {
        Some(v) if !v.trim().is_empty() => v.trim(),
        _ => {
            return error(
                actix_web::http::StatusCode::BAD_REQUEST,
                "缺少 fingerprint 参数",
            )
        }
    };
    let mut c = match pool.get() {
        Ok(v) => v,
        Err(_) => {
            return error(
                actix_web::http::StatusCode::INTERNAL_SERVER_ERROR,
                "数据库不可用",
            )
        }
    };
    let now = chrono::Utc::now().timestamp();
    let device = match crate::db::Device::find_by_fingerprint(&mut c, fp) {
        Ok(v) => v,
        Err(_) => {
            return error(
                actix_web::http::StatusCode::INTERNAL_SERVER_ERROR,
                "设备查询失败",
            )
        }
    };
    let device = match device {
        Some(d) => d,
        None => return error(actix_web::http::StatusCode::NOT_FOUND, "设备未注册"),
    };
    let lan_ip = query
        .get("lan_ip")
        .map(String::as_str)
        .filter(|s| !s.is_empty());
    let web_port = query.get("web_port").and_then(|s| s.parse::<i32>().ok());
    let name = query
        .get("device_name")
        .map(String::as_str)
        .filter(|s| !s.is_empty());
    let mut device = if lan_ip.is_some() || web_port.is_some() || name.is_some() {
        crate::db::Device::update_report_address(&mut c, &device.id, lan_ip, web_port, name, now)
            .unwrap_or(device)
    } else {
        device
    };
    if query.get("frp_dynamic").is_some_and(|v| v == "1") {
        device = crate::db::Device::ensure_remote_access(&mut c, &device, now).unwrap_or(device);
    }
    match diesel::sql_query(format!(
        "{SELECT} WHERE device_fingerprint=? ORDER BY seq DESC LIMIT 1"
    ))
    .bind::<Text, _>(fp)
    .get_result::<Record>(&mut c)
    .optional()
    {
        Ok(Some(r)) => ok(
            json!({"license_id":r.license_id,"server_time":now,"content":r.content,"remote_port":device.remote_port,"remote_url":device.remote_url}),
        ),
        Ok(None) => ok(
            json!({"license_id":null,"server_time":now,"content":null,"remote_port":device.remote_port,"remote_url":device.remote_url}),
        ),
        Err(_) => error(
            actix_web::http::StatusCode::INTERNAL_SERVER_ERROR,
            "查询失败",
        ),
    }
}
pub async fn page() -> HttpResponse {
    HttpResponse::TemporaryRedirect()
        .insert_header(("Location", "/admin#player-licenses"))
        .finish()
}
