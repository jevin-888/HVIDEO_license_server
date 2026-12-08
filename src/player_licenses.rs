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
// The digest identifies the exact uploaded bytes, so an obsolete page can never
// silently download a different license after the device imports another file.
const SYNC_SELECT: &str = "SELECT CAST(0 AS SIGNED) AS seq,CONCAT('sync-',SHA2(content,256)) AS license_id,device_fingerprint,'' AS input_json,content,'' AS created_by,updated_at AS created_at FROM player_license_sync_records";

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
    diesel::sql_query("CREATE TABLE IF NOT EXISTS player_license_records (seq BIGINT NOT NULL AUTO_INCREMENT PRIMARY KEY, license_id VARCHAR(64) NOT NULL UNIQUE, request_id VARCHAR(64) NOT NULL UNIQUE, device_fingerprint VARCHAR(255) NOT NULL, input_json TEXT NOT NULL, content MEDIUMTEXT NOT NULL, created_by VARCHAR(64) NOT NULL, created_at BIGINT NOT NULL, KEY idx_player_license_device (device_fingerprint,seq)) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4").execute(conn)?;
    diesel::sql_query("CREATE TABLE IF NOT EXISTS player_license_sync_records (device_fingerprint VARCHAR(255) PRIMARY KEY, content MEDIUMTEXT NOT NULL, updated_at BIGINT NOT NULL) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4").execute(conn)?;
    prune_old_records(conn)
}

pub fn prune_old_records(conn: &mut diesel::MysqlConnection) -> QueryResult<usize> {
    diesel::sql_query("DELETE r FROM player_license_records r LEFT JOIN (SELECT device_fingerprint,MAX(seq) AS seq FROM player_license_records GROUP BY device_fingerprint) latest ON latest.device_fingerprint=r.device_fingerprint LEFT JOIN player_license_sync_records s ON s.device_fingerprint=r.device_fingerprint WHERE r.seq<>latest.seq OR (s.device_fingerprint IS NOT NULL AND s.updated_at>=r.created_at)").execute(conn)?;
    diesel::sql_query("DELETE s FROM player_license_sync_records s JOIN player_license_records r ON r.device_fingerprint=s.device_fingerprint WHERE r.created_at>s.updated_at").execute(conn)
}

fn decode_reported_content(content: &str) -> Result<Value, String> {
    let trimmed = content.trim();
    if trimmed.len() > 1024 * 1024 {
        return Err("local license is too large".into());
    }
    let bytes = if trimmed.starts_with('{') {
        trimmed.as_bytes().to_vec()
    } else {
        base64::Engine::decode(&base64::engine::general_purpose::STANDARD, trimmed)
            .map_err(|_| "invalid local license encoding".to_string())?
    };
    serde_json::from_slice(&bytes).map_err(|_| "invalid local license JSON".to_string())
}

pub fn validate_reported_content(content: &str, fingerprint: &str) -> Result<(), String> {
    let mut payload = decode_reported_content(content)?;
    if payload.get("version").and_then(Value::as_i64) != Some(2)
        || payload
            .get("device")
            .and_then(|v| v.get("fingerprint"))
            .and_then(Value::as_str)
            != Some(fingerprint)
    {
        return Err("local license does not match this device".into());
    }
    let signature = payload
        .get("signature")
        .and_then(Value::as_str)
        .ok_or_else(|| "local license signature missing".to_string())?;
    let signature =
        hex::decode(signature).map_err(|_| "invalid local license signature".to_string())?;
    payload.as_object_mut().unwrap().remove("signature");
    let mut mac = HmacSha256::new_from_slice(hmac_key()?.as_bytes()).map_err(|e| e.to_string())?;
    mac.update(canonical(&payload).as_bytes());
    mac.verify_slice(&signature)
        .map_err(|_| "local license signature verification failed".to_string())
}

pub fn sync_reported_content(
    conn: &mut MysqlConnection,
    fingerprint: &str,
    content: &str,
    now: i64,
) -> QueryResult<usize> {
    conn.transaction(|conn| {
    use crate::schema::devices;
    devices::table.filter(devices::fingerprint.eq(fingerprint))
        .select(devices::id).for_update().first::<String>(conn)?;
    let issued = diesel::sql_query(format!(
        "{SELECT} WHERE device_fingerprint=? ORDER BY seq DESC LIMIT 1"
    ))
    .bind::<Text, _>(fingerprint)
    .get_result::<Record>(conn)
    .optional()?;
    // A device acknowledging our exact bytes must preserve the retry request ID.
    if issued.is_some_and(|record| record.created_at > now || record.content == content) {
        return Ok(0);
    }
    diesel::sql_query("INSERT INTO player_license_sync_records (device_fingerprint,content,updated_at) VALUES (?,?,?) ON DUPLICATE KEY UPDATE content=VALUES(content),updated_at=VALUES(updated_at)")
        .bind::<Text, _>(fingerprint)
        .bind::<Text, _>(content)
        .bind::<BigInt, _>(now)
        .execute(conn)?;
    diesel::sql_query("DELETE FROM player_license_records WHERE device_fingerprint=?")
        .bind::<Text, _>(fingerprint)
        .execute(conn)
    })
}

#[cfg(test)]
mod reported_license_tests {
    use super::validate_reported_content;

    #[test]
    fn rejects_unbound_and_malformed_local_license_payloads() {
        let unbound = r#"{"version":2,"device":{"fingerprint":"other"}}"#;
        assert!(validate_reported_content(unbound, "device-a").is_err());
        assert!(validate_reported_content("not-a-license", "device-a").is_err());
    }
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
                out.push_str(&format!(
                    "\\u{:04x}\\u{:04x}",
                    (v >> 10) + 0xd800,
                    (v & 0x3ff) + 0xdc00
                ));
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
    if channels < 0
        || input
            .arrears_amount
            .is_some_and(|v| !v.is_finite() || v < 0.0)
    {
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
    if channels > 0 {
        licensed["input_channel_count"] = json!(channels);
    }
    Ok(
        json!({"version":2,"customer":{"name":input.customer_name.trim(),"address":input.customer_address.clone().unwrap_or_default(),"contact":input.customer_contact.clone().unwrap_or_default()},"supplier":{"name":input.supplier_name.clone().unwrap_or_default()},"license":licensed,"device":{"fingerprint":input.device_fingerprint.trim(),"serial":input.device_serial.clone().unwrap_or_default()},"validity":{"issue_time":input.issue_time,"expiry_time":input.expiry_time}}),
    )
}

struct Scope {
    actor: String,
    admin: bool,
}
fn scope(req: &HttpRequest, conn: &mut MysqlConnection) -> Result<Scope, HttpResponse> {
    let actor = req
        .extensions()
        .get::<crate::auth::Claims>()
        .map(|c| c.sub.clone())
        .ok_or_else(|| error(actix_web::http::StatusCode::UNAUTHORIZED, "请先登录"))?;
    use crate::schema::users;
    // Serializes grants with permission edits. In read-only handlers this lock ends with the statement.
    let (role, status) = users::table
        .find(&actor)
        .select((users::role, users::status))
        .for_update()
        .first::<(String, String)>(conn)
        .map_err(|_| error(actix_web::http::StatusCode::FORBIDDEN, "账号不可用"))?;
    let permission = crate::agent_player_permissions::get(conn, &actor).map_err(|_| {
        error(
            actix_web::http::StatusCode::INTERNAL_SERVER_ERROR,
            "读取授权权限失败",
        )
    })?;
    if status != "active" || (role != "admin" && (role != "agent" || !permission.enabled)) {
        return Err(error(
            actix_web::http::StatusCode::FORBIDDEN,
            "管理员尚未开放播放器授权权限",
        ));
    }
    Ok(Scope {
        actor,
        admin: role == "admin",
    })
}
fn check_device(scope: &Scope, conn: &mut MysqlConnection, fp: &str) -> Result<(), HttpResponse> {
    use crate::schema::devices;
    let owner = devices::table
        .filter(devices::fingerprint.eq(fp))
        .select(devices::agent_id)
        .for_update()
        .first::<Option<String>>(conn)
        .optional()
        .map_err(|_| {
            error(
                actix_web::http::StatusCode::INTERNAL_SERVER_ERROR,
                "设备查询失败",
            )
        })?;
    match owner {
        None => Err(error(
            actix_web::http::StatusCode::BAD_REQUEST,
            "设备未注册",
        )),
        Some(owner) if scope.admin || owner.as_deref() == Some(scope.actor.as_str()) => Ok(()),
        _ => Err(error(
            actix_web::http::StatusCode::FORBIDDEN,
            "只能操作自己名下设备的授权",
        )),
    }
}
pub async fn issue(
    req: HttpRequest,
    pool: web::Data<DbPool>,
    body: web::Json<IssueRequest>,
) -> HttpResponse {
    let mut conn = match pool.get() {
        Ok(c) => c,
        Err(_) => {
            return error(
                actix_web::http::StatusCode::INTERNAL_SERVER_ERROR,
                "数据库不可用",
            )
        }
    };
    let mut rejected = None;
    conn.transaction::<HttpResponse, diesel::result::Error, _>(|conn| {
        let response = issue_in_transaction(&req, conn, &body);
        if response.status().is_success() {
            Ok(response)
        } else {
            rejected = Some(response);
            Err(diesel::result::Error::RollbackTransaction)
        }
    })
    .unwrap_or_else(|_| {
        rejected.unwrap_or_else(|| {
            error(
                actix_web::http::StatusCode::INTERNAL_SERVER_ERROR,
                "签发事务失败",
            )
        })
    })
}
fn issue_in_transaction(
    req: &HttpRequest,
    conn: &mut MysqlConnection,
    body: &IssueRequest,
) -> HttpResponse {
    let scope = match scope(req, conn) {
        Ok(s) => s,
        Err(r) => return r,
    };
    let actor = &scope.actor;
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
    if let Err(r) = check_device(&scope, conn, body.device_fingerprint.trim()) {
        return r;
    }
    let previous = match diesel::sql_query(format!("{SELECT} WHERE request_id=?"))
        .bind::<Text, _>(&body.request_id)
        .get_result::<Record>(conn)
        .optional()
    {
        Ok(record) => record,
        Err(_) => {
            return error(
                actix_web::http::StatusCode::INTERNAL_SERVER_ERROR,
                "播放器授权档案读取失败",
            )
        }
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
            .bind::<Text, _>(&body.request_id)
            .get_result::<Record>(conn)
        {
            return if r.created_by == *actor && r.input_json == input_json {
                ok(json!({"content":r.content,"licenseId":r.license_id,"fileName":"license.dat"}))
            } else {
                error(
                    actix_web::http::StatusCode::CONFLICT,
                    "签发请求编号已被使用",
                )
            };
        }
        return error(
            actix_web::http::StatusCode::INTERNAL_SERVER_ERROR,
            "播放器授权档案保存失败",
        );
    }
    if diesel::sql_query(
        "DELETE FROM player_license_records WHERE device_fingerprint=? AND license_id<>?",
    )
    .bind::<Text, _>(body.device_fingerprint.trim())
    .bind::<Text, _>(&license_id)
    .execute(conn)
    .is_err()
        || diesel::sql_query("DELETE FROM player_license_sync_records WHERE device_fingerprint=?")
            .bind::<Text, _>(body.device_fingerprint.trim())
            .execute(conn)
            .is_err()
    {
        return error(
            actix_web::http::StatusCode::INTERNAL_SERVER_ERROR,
            "旧播放器授权记录清理失败",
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
    let scoped = conn.transaction::<Option<Vec<Value>>, diesel::result::Error, _>(|conn| {
        let scope = match scope(&req, conn) {
            Ok(scope) => scope,
            Err(_) => return Ok(None),
        };
        use crate::schema::devices;
        let registered = if scope.admin {
            devices::table
                .select((devices::fingerprint, devices::serial))
                .load::<(String, String)>(conn)?
        } else {
            devices::table
                .filter(devices::agent_id.eq(&scope.actor))
                .select((devices::fingerprint, devices::serial))
                .load::<(String, String)>(conn)?
        };
        let serials: BTreeMap<_, _> = registered.into_iter().collect();
        let mut rows = Vec::new();
        for select in [SELECT, SYNC_SELECT] {
            let mut selected = if scope.admin {
                diesel::sql_query(select).load::<Record>(conn)?
            } else if serials.is_empty() {
                Vec::new()
            } else {
                // Bind values instead of joining legacy tables with differing collations.
                let placeholders = vec!["?"; serials.len()].join(",");
                let mut query = diesel::sql_query(format!(
                    "{select} WHERE device_fingerprint IN ({placeholders})"
                ))
                .into_boxed();
                for fp in serials.keys() {
                    query = query.bind::<Text, _>(fp);
                }
                query.load::<Record>(conn)?
            };
            rows.append(&mut selected);
        }
        Ok(Some(list_records(rows, &serials)))
    });
    match scoped {
        Ok(Some(rows)) => ok(json!(rows)),
        Ok(None) => error(
            actix_web::http::StatusCode::FORBIDDEN,
            "管理员尚未开放播放器授权权限",
        ),
        Err(_) => error(
            actix_web::http::StatusCode::INTERNAL_SERVER_ERROR,
            "读取授权时发生数据库错误",
        ),
    }
}

fn list_records(mut rows: Vec<Record>, serials: &BTreeMap<String, String>) -> Vec<Value> {
    // Match resolve(): latest issued sequence, unless a device snapshot was
    // received at or after that issuance. Expose one current record per device.
    let mut current: BTreeMap<String, (i64, i64, String)> = BTreeMap::new();
    for r in rows.iter().filter(|r| !r.license_id.starts_with("sync-")) {
        let entry = current.entry(r.device_fingerprint.clone()).or_insert((
            r.seq,
            r.created_at,
            r.license_id.clone(),
        ));
        if r.seq > entry.0 {
            *entry = (r.seq, r.created_at, r.license_id.clone());
        }
    }
    for r in rows.iter().filter(|r| r.license_id.starts_with("sync-")) {
        if current
            .get(&r.device_fingerprint)
            .map(|v| r.created_at >= v.1)
            .unwrap_or(true)
        {
            current.insert(
                r.device_fingerprint.clone(),
                (0, r.created_at, r.license_id.clone()),
            );
        }
    }
    rows.sort_by(|a, b| {
        b.created_at
            .cmp(&a.created_at)
            .then_with(|| {
                b.license_id
                    .starts_with("sync-")
                    .cmp(&a.license_id.starts_with("sync-"))
            })
            .then_with(|| b.seq.cmp(&a.seq))
    });
    let mut out = Vec::new();
    for r in rows {
        if !current
            .get(&r.device_fingerprint)
            .is_some_and(|entry| entry.2 == r.license_id)
        {
            continue;
        }
        let synced = r.license_id.starts_with("sync-");
        let value = if synced {
            decode_reported_content(&r.content)
        } else {
            serde_json::from_str::<Value>(&r.input_json).map_err(|e| e.to_string())
        };
        if let Ok(mut v) = value {
            if let Some(object) = v.as_object_mut() {
                object.remove("signature");
            }
            v["sequence"] = json!(r.seq);
            v["source"] = json!(if synced { "device" } else { "cloud" });
            v["isCurrent"] = json!(current
                .get(&r.device_fingerprint)
                .is_some_and(|entry| entry.2 == r.license_id));
            v["licenseId"] = json!(r.license_id);
            v["deviceFingerprint"] = json!(r.device_fingerprint);
            // Keep the fingerprint for diagnostics, but expose the serial as
            // the stable human-facing identifier in authorization history.
            let serial = v
                .get("device")
                .and_then(|device| device.get("serial"))
                .and_then(Value::as_str)
                .filter(|value| !value.trim().is_empty())
                .or_else(|| serials.get(&r.device_fingerprint).map(String::as_str))
                .unwrap_or("");
            v["deviceSerial"] = json!(serial);
            v["createdBy"] = json!(r.created_by);
            v["createdAt"] = json!(r.created_at);
            out.push(v);
        }
    }
    out
}

#[cfg(test)]
mod list_tests {
    use super::{list_records, Record};
    use serde_json::json;
    use std::collections::BTreeMap;

    fn cloud(seq: i64, id: &str, created_at: i64, name: &str) -> Record {
        Record {
            seq,
            license_id: id.into(),
            device_fingerprint: "device-a".into(),
            input_json: json!({
                "customer":{"name":name},
                "validity":{"issue_time":created_at,"expiry_time":created_at+100},
                "license":{"modules":["TV"],"enabled_layers":[1]}
            })
            .to_string(),
            content: String::new(),
            created_by: "admin".into(),
            created_at,
        }
    }

    fn device_snapshot(created_at: i64) -> Record {
        Record {
            seq: 0,
            license_id: format!("sync-{}", "a".repeat(64)),
            device_fingerprint: "device-a".into(),
            input_json: String::new(),
            content: json!({
                "version":2,
                "customer":{"name":"device"},
                "validity":{"issue_time":created_at,"expiry_time":created_at+100},
                "license":{"modules":["TV"],"enabled_layers":[1]}
            })
            .to_string(),
            created_by: String::new(),
            created_at,
        }
    }

    #[test]
    fn list_returns_only_latest_effective_record_per_device() {
        let serials = BTreeMap::from([("device-a".into(), "SN-A".into())]);
        let rows = list_records(
            vec![
                cloud(1, "old", 100, "old"),
                cloud(2, "latest", 200, "latest"),
            ],
            &serials,
        );
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0]["licenseId"], "latest");
        assert_eq!(rows[0]["deviceSerial"], "SN-A");

        let rows = list_records(
            vec![cloud(2, "latest", 200, "latest"), device_snapshot(200)],
            &serials,
        );
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0]["source"], "device");
        assert_eq!(rows[0]["isCurrent"], true);
    }
}

pub async fn download(
    req: HttpRequest,
    pool: web::Data<DbPool>,
    id: web::Path<String>,
) -> HttpResponse {
    let mut c = match pool.get() {
        Ok(v) => v,
        Err(_) => {
            return error(
                actix_web::http::StatusCode::INTERNAL_SERVER_ERROR,
                "数据库不可用",
            )
        }
    };
    let id = id.into_inner();
    c.transaction::<HttpResponse, diesel::result::Error, _>(|conn| {
        Ok(download_in_transaction(&req, conn, &id))
    })
    .unwrap_or_else(|_| {
        error(
            actix_web::http::StatusCode::INTERNAL_SERVER_ERROR,
            "下载事务失败",
        )
    })
}
fn download_in_transaction(
    req: &HttpRequest,
    conn: &mut MysqlConnection,
    id: &str,
) -> HttpResponse {
    let scope = match scope(req, conn) {
        Ok(s) => s,
        Err(r) => return r,
    };
    let (select, value) = match id.strip_prefix("sync-") {
        Some(hash) if hash.len() == 64 && hash.bytes().all(|b| b.is_ascii_hexdigit()) => (
            format!("{SYNC_SELECT} WHERE SHA2(content,256)=? FOR UPDATE"),
            hash,
        ),
        Some(_) => return error(actix_web::http::StatusCode::NOT_FOUND, "授权档案不存在"),
        None => (format!("{SELECT} WHERE license_id=? FOR UPDATE"), id),
    };
    match diesel::sql_query(select)
        .bind::<Text, _>(value)
        .get_result::<Record>(conn)
        .optional()
    {
        Ok(Some(r)) => {
            if let Err(response) = check_device(&scope, conn, &r.device_fingerprint) {
                return response;
            }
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
    let issued = diesel::sql_query(format!(
        "{SELECT} WHERE device_fingerprint=? ORDER BY seq DESC LIMIT 1"
    ))
    .bind::<Text, _>(fp)
    .get_result::<Record>(&mut c)
    .optional();
    let synced = diesel::sql_query(
        "SELECT content,updated_at FROM player_license_sync_records WHERE device_fingerprint=?",
    )
    .bind::<Text, _>(fp)
    .get_result::<SyncedRecord>(&mut c)
    .optional();
    match (issued, synced) {
        (Ok(issued), Ok(synced)) => {
            if let Some(sync) = synced.filter(|sync| {
                issued
                    .as_ref()
                    .map(|r| sync.updated_at >= r.created_at)
                    .unwrap_or(true)
            }) {
                return ok(
                    json!({"license_id":null,"server_time":now,"content":sync.content,"remote_port":device.remote_port,"remote_url":device.remote_url}),
                );
            }
            match issued {
                Some(r) => ok(
                    json!({"license_id":r.license_id,"server_time":now,"content":r.content,"remote_port":device.remote_port,"remote_url":device.remote_url}),
                ),
                None => ok(
                    json!({"license_id":null,"server_time":now,"content":null,"remote_port":device.remote_port,"remote_url":device.remote_url}),
                ),
            }
        }
        _ => error(
            actix_web::http::StatusCode::INTERNAL_SERVER_ERROR,
            "查询失败",
        ),
    }
}

#[derive(QueryableByName)]
struct SyncedRecord {
    #[diesel(sql_type=Text)]
    content: String,
    #[diesel(sql_type=BigInt)]
    updated_at: i64,
}
pub async fn page() -> HttpResponse {
    HttpResponse::TemporaryRedirect()
        .insert_header(("Location", "/admin#player-licenses"))
        .finish()
}
