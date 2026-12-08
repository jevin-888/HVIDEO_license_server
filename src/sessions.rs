use crate::{
    auth::{Claims, JwtUtils},
    db::{DbConnection, User},
};
use chrono::Utc;
use diesel::{
    prelude::*,
    sql_types::{BigInt, Text},
};
use sha2::{Digest, Sha256};

pub fn migrate(conn: &mut DbConnection) -> QueryResult<()> {
    diesel::sql_query("CREATE TABLE IF NOT EXISTS auth_sessions (id VARCHAR(64) PRIMARY KEY, user_id VARCHAR(64) NOT NULL, refresh_jti VARCHAR(64) NOT NULL, credential_hash VARCHAR(64) NOT NULL, expires_at BIGINT NOT NULL, INDEX(user_id)) ENGINE=InnoDB").execute(conn)?;
    match diesel::sql_query(
        "ALTER TABLE materials ADD UNIQUE KEY uk_material_storage_key (qiniu_key)",
    )
    .execute(conn)
    {
        Ok(_) => (),
        Err(e) if e.to_string().contains("Duplicate key name") => (),
        Err(e) => return Err(e),
    }
    Ok(())
}

#[derive(QueryableByName)]
struct Session {
    #[diesel(sql_type = Text)]
    user_id: String,
    #[diesel(sql_type = Text)]
    credential_hash: String,
    #[diesel(sql_type = BigInt)]
    expires_at: i64,
}

fn credential_hash(user: &User) -> String {
    format!("{:x}", Sha256::digest(user.password_hash.as_bytes()))
}

pub fn validate(conn: &mut DbConnection, claims: &Claims) -> Result<User, String> {
    let session = diesel::sql_query(
        "SELECT user_id, credential_hash, expires_at FROM auth_sessions WHERE id = ?",
    )
    .bind::<Text, _>(claims.sid.as_deref().unwrap_or(""))
    .get_result::<Session>(conn)
    .map_err(|_| "会话无效，请重新登录")?;
    let user = User::find_by_id(conn, &claims.sub)
        .map_err(|_| "账号验证失败")?
        .ok_or("账号不存在")?;
    if session.user_id != user.id
        || session.expires_at <= Utc::now().timestamp()
        || user.status != "active"
        || user.role != claims.role
        || session.credential_hash != credential_hash(&user)
    {
        return Err("账号或会话已失效，请重新登录".into());
    }
    Ok(user)
}

pub fn create(conn: &mut DbConnection, user: &User) -> Result<(String, String), String> {
    let sid = uuid::Uuid::new_v4().to_string();
    let (access, _) = JwtUtils::generate(user, &sid, "access")?;
    let (refresh, jti) = JwtUtils::generate(user, &sid, "refresh")?;
    diesel::sql_query("INSERT INTO auth_sessions (id,user_id,refresh_jti,credential_hash,expires_at) VALUES (?,?,?,?,?)")
        .bind::<Text,_>(&sid).bind::<Text,_>(&user.id).bind::<Text,_>(&jti)
        .bind::<Text,_>(credential_hash(user)).bind::<BigInt,_>(Utc::now().timestamp()+7*86400)
        .execute(conn).map_err(|_| "创建会话失败")?;
    Ok((access, refresh))
}

pub fn rotate(conn: &mut DbConnection, claims: &Claims) -> Result<(String, String), String> {
    let user = validate(conn, claims)?;
    let sid = claims.sid.as_deref().ok_or("会话缺失")?;
    let (access, _) = JwtUtils::generate(&user, sid, "access")?;
    let (refresh, jti) = JwtUtils::generate(&user, sid, "refresh")?;
    let changed = diesel::sql_query(
        "UPDATE auth_sessions SET refresh_jti=?, expires_at=? WHERE id=? AND refresh_jti=?",
    )
    .bind::<Text, _>(&jti)
    .bind::<BigInt, _>(Utc::now().timestamp() + 7 * 86400)
    .bind::<Text, _>(sid)
    .bind::<Text, _>(claims.jti.as_deref().unwrap_or(""))
    .execute(conn)
    .map_err(|_| "更新会话失败")?;
    if changed != 1 {
        return Err("刷新令牌已使用或会话已撤销".into());
    }
    Ok((access, refresh))
}

pub fn revoke(conn: &mut DbConnection, sid: &str) -> QueryResult<usize> {
    diesel::sql_query("DELETE FROM auth_sessions WHERE id=?")
        .bind::<Text, _>(sid)
        .execute(conn)
}

pub fn revoke_user(conn: &mut DbConnection, uid: &str) -> QueryResult<usize> {
    diesel::sql_query("DELETE FROM auth_sessions WHERE user_id=?")
        .bind::<Text, _>(uid)
        .execute(conn)
}

