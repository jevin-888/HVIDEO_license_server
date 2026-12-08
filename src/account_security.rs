use crate::{
    db::{DbConnection, DbPool, User},
    handlers::legacy_handlers::{require_admin, require_auth},
};
use actix_web::{web, HttpRequest, HttpResponse, Result};
use diesel::{
    prelude::*,
    sql_types::{BigInt, Nullable, Text},
};
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::{net::IpAddr, time::Duration};

pub const LOGIN_SCHEMA: &str = "CREATE TABLE IF NOT EXISTS login_records (id VARCHAR(36) PRIMARY KEY, user_id VARCHAR(64) NULL, username VARCHAR(255) NOT NULL, role VARCHAR(32) NULL, ip VARCHAR(64) NOT NULL, region VARCHAR(255) NOT NULL, outcome VARCHAR(32) NOT NULL, user_agent VARCHAR(512) NOT NULL, created_at BIGINT NOT NULL, INDEX idx_login_created (created_at, id), INDEX idx_login_user (username, created_at)) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4";

pub fn migrate(conn: &mut DbConnection) -> QueryResult<()> {
    diesel::sql_query(LOGIN_SCHEMA).execute(conn)?;
    Ok(())
}

fn normalize(ip: IpAddr) -> IpAddr {
    match ip {
        IpAddr::V6(v) => v.to_ipv4_mapped().map(IpAddr::V4).unwrap_or(ip),
        _ => ip,
    }
}

fn forwarded_ip(peer: IpAddr, header: Option<&str>, trusted: &[IpAddr]) -> IpAddr {
    let peer = normalize(peer);
    if !trusted.contains(&peer) {
        return peer;
    }
    let Some(header) = header else {
        return peer;
    };
    let hops: Option<Vec<IpAddr>> = header
        .split(',')
        .map(|s| s.trim().parse().ok().map(normalize))
        .collect();
    let Some(hops) = hops else {
        return peer;
    };
    if hops.is_empty() || hops.len() > 32 {
        return peer;
    }
    let mut current = peer;
    for hop in hops.into_iter().rev() {
        if !trusted.contains(&current) {
            break;
        }
        current = hop;
    }
    current
}

fn client_ip(req: &HttpRequest) -> Option<IpAddr> {
    let peer = req.peer_addr()?.ip();
    let trusted: Vec<IpAddr> = std::env::var("LOGIN_TRUSTED_PROXIES")
        .unwrap_or_default()
        .split(',')
        .filter_map(|v| v.trim().parse().ok().map(normalize))
        .collect();
    Some(forwarded_ip(
        peer,
        req.headers()
            .get("x-forwarded-for")
            .and_then(|h| h.to_str().ok()),
        &trusted,
    ))
}

fn local_ip(ip: IpAddr) -> bool {
    match normalize(ip) {
        IpAddr::V4(v) => {
            v.is_private()
                || v.is_loopback()
                || v.is_link_local()
                || v.is_unspecified()
                || v.is_multicast()
                || v.is_broadcast()
                || v.is_documentation()
                || v.octets()[0] == 0
                || v.octets()[0] >= 240
                || (v.octets()[0] == 100 && (64..=127).contains(&v.octets()[1]))
                || (v.octets()[0] == 198 && v.octets()[1] == 18)
                || (v.octets()[0] == 198 && v.octets()[1] == 19)
        }
        IpAddr::V6(v) => {
            v.is_loopback()
                || v.is_unspecified()
                || v.is_multicast()
                || (v.segments()[0] & 0xfe00) == 0xfc00
                || (v.segments()[0] & 0xffc0) == 0xfe80
                || (v.segments()[0] == 0x2001 && v.segments()[1] == 0xdb8)
        }
    }
}

async fn lookup_region(ip: Option<IpAddr>) -> String {
    let Some(ip) = ip else {
        return "未知IP".into();
    };
    if local_ip(ip) {
        return "内网/保留地址".into();
    }
    if std::env::var("LOGIN_GEO_LOOKUP").as_deref() == Ok("false") {
        return "未启用地区查询".into();
    }
    let Ok(client) = reqwest::Client::builder()
        .timeout(Duration::from_secs(2))
        .redirect(reqwest::redirect::Policy::none())
        .build()
    else {
        return "地区查询失败".into();
    };
    let result = async {
        let data: serde_json::Value = client
            .get(format!("https://ipwho.is/{ip}?lang=zh-CN"))
            .send()
            .await?
            .error_for_status()?
            .json()
            .await?;
        Ok::<_, reqwest::Error>(geo_label(&data))
    }
    .await;
    result
        .ok()
        .flatten()
        .unwrap_or_else(|| "地区查询失败".into())
}

fn geo_label(data: &serde_json::Value) -> Option<String> {
    if data["success"].as_bool() != Some(true) {
        return None;
    }
    let parts: Vec<&str> = ["country", "region", "city"]
        .iter()
        .filter_map(|key| data[key].as_str())
        .filter(|v| !v.trim().is_empty())
        .collect();
    if parts.is_empty() {
        None
    } else {
        Some(parts.join(" / ").chars().take(255).collect())
    }
}

pub struct LoginAttempt {
    ip: Option<IpAddr>,
    user_agent: String,
    created_at: i64,
}

impl LoginAttempt {
    pub fn new(req: &HttpRequest) -> Self {
        Self {
            ip: client_ip(req),
            user_agent: req
                .headers()
                .get("user-agent")
                .and_then(|v| v.to_str().ok())
                .unwrap_or("")
                .chars()
                .take(512)
                .collect(),
            created_at: chrono::Utc::now().timestamp(),
        }
    }

    pub async fn record(
        self,
        pool: &DbPool,
        username: &str,
        user: Option<&User>,
        outcome: &str,
    ) -> Result<Option<(String, String)>> {
        let region = lookup_region(self.ip).await;
        let mut conn = pool
            .get()
            .map_err(actix_web::error::ErrorInternalServerError)?;
        conn.transaction::<_, anyhow::Error, _>(|conn| {
            // Lock the account so a password reset/disable cannot race session creation.
            let tokens = if outcome == "success" {
                let expected = user.ok_or_else(|| anyhow::anyhow!("登录账号缺失"))?;
                let current = crate::schema::users::table.find(&expected.id).for_update().first::<User>(conn)?;
                if current.password_hash != expected.password_hash || current.status != "active" || current.role != expected.role {
                    anyhow::bail!("账号已变更，请重试登录");
                }
                Some(crate::sessions::create(conn, &current).map_err(anyhow::Error::msg)?)
            } else { None };
        diesel::sql_query("INSERT INTO login_records (id,user_id,username,role,ip,region,outcome,user_agent,created_at) VALUES (?,?,?,?,?,?,?,?,?)")
            .bind::<Text,_>(uuid::Uuid::new_v4().to_string())
            .bind::<Nullable<Text>,_>(user.map(|u| &u.id))
            .bind::<Text,_>(username.chars().take(255).collect::<String>())
            .bind::<Nullable<Text>,_>(user.map(|u| &u.role))
            .bind::<Text,_>(self.ip.map(|v|v.to_string()).unwrap_or_else(||"unknown".into()))
            .bind::<Text,_>(region).bind::<Text,_>(outcome).bind::<Text,_>(self.user_agent)
            .bind::<BigInt,_>(self.created_at).execute(conn)?;
            Ok(tokens)
        }).map_err(|e| {
            log::error!("Login audit/session transaction failed: {e}");
            actix_web::error::ErrorInternalServerError("登录记录保存失败，请重试")
        })
    }
}

#[derive(Deserialize)]
pub struct ChangePassword {
    current_password: String,
    new_password: String,
}

pub async fn change_password(
    req: HttpRequest,
    pool: web::Data<DbPool>,
    body: web::Json<ChangePassword>,
) -> Result<HttpResponse> {
    let mut conn = pool
        .get()
        .map_err(actix_web::error::ErrorInternalServerError)?;
    let claims = match require_auth(&req, &mut conn) {
        Ok(c) => c,
        Err(r) => return Ok(r),
    };
    if !(8..=72).contains(&body.new_password.len()) || body.new_password.trim().is_empty() {
        return Ok(HttpResponse::BadRequest()
            .json(json!({"code":400,"message":"新密码须为8至72字节，不能全为空格"})));
    }
    let user = User::find_by_id(&mut conn, &claims.sub)
        .map_err(actix_web::error::ErrorInternalServerError)?
        .ok_or_else(|| actix_web::error::ErrorUnauthorized("账号不存在"))?;
    if !bcrypt::verify(&body.current_password, &user.password_hash).unwrap_or(false) {
        return Ok(HttpResponse::BadRequest().json(json!({"code":400,"message":"原密码错误"})));
    }
    if bcrypt::verify(&body.new_password, &user.password_hash).unwrap_or(false) {
        return Ok(
            HttpResponse::BadRequest().json(json!({"code":400,"message":"新密码不能与原密码相同"}))
        );
    }
    let hashed = bcrypt::hash(&body.new_password, bcrypt::DEFAULT_COST)
        .map_err(actix_web::error::ErrorInternalServerError)?;
    let changed = conn
        .transaction::<_, diesel::result::Error, _>(|conn| {
            use crate::schema::users::dsl::*;
            let changed = diesel::update(
                users
                    .filter(id.eq(&claims.sub))
                    .filter(password_hash.eq(&user.password_hash)),
            )
            .set((
                password_hash.eq(&hashed),
                updated_at.eq(chrono::Utc::now().timestamp()),
            ))
            .execute(conn)?;
            if changed == 1 {
                crate::sessions::revoke_user(conn, &claims.sub)?;
            }
            Ok(changed)
        })
        .map_err(actix_web::error::ErrorInternalServerError)?;
    if changed != 1 {
        return Ok(
            HttpResponse::Conflict().json(json!({"code":409,"message":"密码已变更，请重新登录"}))
        );
    }
    Ok(HttpResponse::Ok().json(json!({"code":0,"message":"密码修改成功，请重新登录"})))
}

#[derive(Deserialize)]
pub struct LoginQuery {
    page: Option<i64>,
    page_size: Option<i64>,
    username: Option<String>,
    ip: Option<String>,
    outcome: Option<String>,
}

#[derive(QueryableByName, Serialize)]
struct Record {
    #[diesel(sql_type = Text)]
    id: String,
    #[diesel(sql_type = Nullable<Text>)]
    user_id: Option<String>,
    #[diesel(sql_type = Text)]
    username: String,
    #[diesel(sql_type = Nullable<Text>)]
    role: Option<String>,
    #[diesel(sql_type = Text)]
    ip: String,
    #[diesel(sql_type = Text)]
    region: String,
    #[diesel(sql_type = Text)]
    outcome: String,
    #[diesel(sql_type = Text)]
    user_agent: String,
    #[diesel(sql_type = BigInt)]
    created_at: i64,
}

pub async fn login_records(
    req: HttpRequest,
    pool: web::Data<DbPool>,
    query: web::Query<LoginQuery>,
) -> Result<HttpResponse> {
    let mut conn = pool
        .get()
        .map_err(actix_web::error::ErrorInternalServerError)?;
    if let Err(r) = require_admin(&req, &mut conn) {
        return Ok(r);
    }
    let page = query.page.unwrap_or(1).clamp(1, 1_000_000);
    let page_size = query.page_size.unwrap_or(20).clamp(1, 100);
    let username = query.username.as_deref().unwrap_or("").trim();
    let ip = query.ip.as_deref().unwrap_or("").trim();
    let outcome = query.outcome.as_deref().unwrap_or("");
    if !["", "success", "invalid_credentials", "disabled"].contains(&outcome) {
        return Ok(
            HttpResponse::BadRequest().json(json!({"code":400,"message":"登录结果筛选无效"}))
        );
    }
    const FILTER: &str =
        " FROM login_records WHERE (?='' OR username=?) AND (?='' OR ip=?) AND (?='' OR outcome=?)";
    #[derive(QueryableByName)]
    struct Count {
        #[diesel(sql_type = BigInt)]
        total: i64,
    }
    let (total, list) = conn
        .transaction::<_, diesel::result::Error, _>(|conn| {
            let total = diesel::sql_query(format!("SELECT COUNT(*) AS total{FILTER}"))
                .bind::<Text, _>(username)
                .bind::<Text, _>(username)
                .bind::<Text, _>(ip)
                .bind::<Text, _>(ip)
                .bind::<Text, _>(outcome)
                .bind::<Text, _>(outcome)
                .get_result::<Count>(conn)?
                .total;
            let list = diesel::sql_query(format!(
                "SELECT *{FILTER} ORDER BY created_at DESC, id DESC LIMIT ? OFFSET ?"
            ))
            .bind::<Text, _>(username)
            .bind::<Text, _>(username)
            .bind::<Text, _>(ip)
            .bind::<Text, _>(ip)
            .bind::<Text, _>(outcome)
            .bind::<Text, _>(outcome)
            .bind::<BigInt, _>(page_size)
            .bind::<BigInt, _>((page - 1) * page_size)
            .load::<Record>(conn)?;
            Ok((total, list))
        })
        .map_err(actix_web::error::ErrorInternalServerError)?;
    Ok(HttpResponse::Ok().json(
        json!({"code":0,"data":{"list":list,"total":total,"page":page,"page_size":page_size}}),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn trusted_proxy_chain_does_not_accept_spoofed_leftmost_ip() {
        let peer = "127.0.0.1".parse().unwrap();
        assert_eq!(forwarded_ip(peer, Some("8.8.8.8"), &[]), peer);
        assert_eq!(
            forwarded_ip(peer, Some("1.1.1.1, 8.8.8.8"), &[peer]).to_string(),
            "8.8.8.8"
        );
        assert_eq!(forwarded_ip(peer, Some("invalid, 8.8.8.8"), &[peer]), peer);
        assert_eq!(
            forwarded_ip(
                "::ffff:127.0.0.1".parse().unwrap(),
                Some("8.8.8.8"),
                &[peer]
            )
            .to_string(),
            "8.8.8.8"
        );
    }
    #[test]
    fn private_addresses_and_geo_failures_are_explicit() {
        for ip in [
            "127.0.0.1",
            "10.1.2.3",
            "100.64.0.1",
            "::1",
            "fc00::1",
            "fe80::1",
            "::ffff:192.168.1.2",
        ] {
            assert!(local_ip(ip.parse().unwrap()), "{ip}");
        }
        assert!(!local_ip("8.8.8.8".parse().unwrap()));
        assert_eq!(geo_label(&json!({"success":false})), None);
        assert_eq!(
            geo_label(&json!({"success":true,"country":"中国","region":"浙江","city":"杭州"}))
                .unwrap(),
            "中国 / 浙江 / 杭州"
        );
    }
}
