//! Persistent application backups. Kept outside the tables replaced by a restore.
use crate::db::{DbConnection, DbPool};
use actix_web::{web, HttpRequest, HttpResponse, Result};
use diesel::{
    prelude::*,
    sql_types::{BigInt, Text},
};
use serde::Serialize;
use serde_json::json;
use sha2::{Digest, Sha256};

pub const MAX_BYTES: usize = 10 * 1024 * 1024;

pub fn migrate(conn: &mut DbConnection) -> QueryResult<()> {
    diesel::sql_query("CREATE TABLE IF NOT EXISTS database_backups (id VARCHAR(36) PRIMARY KEY, created_at BIGINT NOT NULL, source VARCHAR(32) NOT NULL, size_bytes BIGINT NOT NULL, sha256 VARCHAR(64) NOT NULL, sql_text LONGTEXT NOT NULL, INDEX(created_at)) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4").execute(conn)?;
    Ok(())
}

#[derive(QueryableByName, Serialize)]
pub struct Record {
    #[diesel(sql_type = Text)]
    pub id: String,
    #[diesel(sql_type = BigInt)]
    created_at: i64,
    #[diesel(sql_type = Text)]
    source: String,
    #[diesel(sql_type = BigInt)]
    size_bytes: i64,
    #[diesel(sql_type = Text)]
    sha256: String,
}

fn save(conn: &mut DbConnection, sql: &str, source: &str) -> std::result::Result<Record, String> {
    if sql.len() > MAX_BYTES {
        return Err("备份文件过大（最大 10MB）".into());
    }
    crate::restore::plan(sql)?;
    let record = Record {
        id: uuid::Uuid::new_v4().to_string(),
        created_at: chrono::Utc::now().timestamp(),
        source: source.into(),
        size_bytes: sql.len() as i64,
        sha256: format!("{:x}", Sha256::digest(sql.as_bytes())),
    };
    diesel::sql_query("INSERT INTO database_backups (id,created_at,source,size_bytes,sha256,sql_text) VALUES (?,?,?,?,?,?)")
        .bind::<Text,_>(&record.id).bind::<BigInt,_>(record.created_at).bind::<Text,_>(&record.source)
        .bind::<BigInt,_>(record.size_bytes).bind::<Text,_>(&record.sha256).bind::<Text,_>(sql)
        .execute(conn).map_err(|_| "保存云端备份失败".to_string())?;
    Ok(record)
}

// A consistent snapshot across every exported table; failure never yields a download.
pub fn snapshot(
    conn: &mut DbConnection,
    source: &str,
) -> std::result::Result<(Record, String), String> {
    conn.transaction::<_, anyhow::Error, _>(|conn| {
        let sql = crate::db::export_license_sql(conn)?;
        let record = save(conn, &sql, source).map_err(anyhow::Error::msg)?;
        Ok((record, sql))
    })
    .map_err(|_| "创建云端备份失败，请检查数据库和备份大小（最大 10MB）".into())
}

#[derive(QueryableByName)]
struct Content {
    #[diesel(sql_type = Text)]
    sql_text: String,
    #[diesel(sql_type = Text)]
    sha256: String,
    #[diesel(sql_type = BigInt)]
    size_bytes: i64,
}

fn read(conn: &mut DbConnection, id: &str) -> std::result::Result<String, HttpResponse> {
    if uuid::Uuid::parse_str(id).is_err() {
        return Err(error(400, "备份编号无效"));
    }
    let row =
        diesel::sql_query("SELECT sql_text,sha256,size_bytes FROM database_backups WHERE id=?")
            .bind::<Text, _>(id)
            .get_result::<Content>(conn)
            .optional()
            .map_err(|_| error(500, "读取备份失败"))?
            .ok_or_else(|| error(404, "备份记录不存在"))?;
    if row.sql_text.len() > MAX_BYTES
        || row.sql_text.len() as i64 != row.size_bytes
        || format!("{:x}", Sha256::digest(row.sql_text.as_bytes())) != row.sha256
    {
        return Err(error(409, "备份完整性校验失败，已禁止下载和还原"));
    }
    Ok(row.sql_text)
}

fn error(code: u16, message: &str) -> HttpResponse {
    HttpResponse::build(actix_web::http::StatusCode::from_u16(code).unwrap())
        .json(json!({"code":code,"message":message}))
}

pub fn download_response(sql: String, id: &str) -> HttpResponse {
    HttpResponse::Ok()
        .content_type("application/sql")
        .insert_header(("Cache-Control", "no-store"))
        .insert_header((
            "Content-Disposition",
            format!("attachment; filename=\"license-backup-{id}.sql\""),
        ))
        .body(sql)
}

// All operations, including list/download, require a current administrator session.
fn admin(req: &HttpRequest, pool: &DbPool) -> std::result::Result<DbConnection, HttpResponse> {
    let mut conn = pool.get().map_err(|_| error(503, "数据库暂时不可用"))?;
    crate::handlers::legacy_handlers::require_admin(req, &mut conn)?;
    Ok(conn)
}

#[derive(serde::Deserialize)]
pub struct Page {
    page: Option<i64>,
}

pub async fn list(
    req: HttpRequest,
    pool: web::Data<DbPool>,
    query: web::Query<Page>,
) -> Result<HttpResponse> {
    let mut conn = match admin(&req, &pool) {
        Ok(c) => c,
        Err(r) => return Ok(r),
    };
    let page = query.page.unwrap_or(1).clamp(1, 1_000_000);
    #[derive(QueryableByName)]
    struct Count {
        #[diesel(sql_type = BigInt)]
        total: i64,
    }
    let result = (|| -> QueryResult<_> {
        let total = diesel::sql_query("SELECT COUNT(*) AS total FROM database_backups")
            .get_result::<Count>(&mut conn)?
            .total;
        let list = diesel::sql_query("SELECT id,created_at,source,size_bytes,sha256 FROM database_backups ORDER BY created_at DESC,id DESC LIMIT 20 OFFSET ?")
            .bind::<BigInt,_>((page-1)*20).load::<Record>(&mut conn)?;
        Ok(json!({"code":0,"list":list,"total":total,"page":page,"pageSize":20}))
    })();
    Ok(match result {
        Ok(v) => HttpResponse::Ok()
            .insert_header(("Cache-Control", "no-store"))
            .json(v),
        Err(_) => error(500, "读取备份记录失败，请稍后重试"),
    })
}

pub async fn create(req: HttpRequest, pool: web::Data<DbPool>) -> Result<HttpResponse> {
    let mut conn = match admin(&req, &pool) {
        Ok(c) => c,
        Err(r) => return Ok(r),
    };
    Ok(match snapshot(&mut conn, "manual") {
        Ok((record, _)) => {
            HttpResponse::Ok().json(json!({"code":0,"data":record,"message":"云端备份已保存"}))
        }
        Err(e) => error(500, &e),
    })
}

pub async fn download(
    req: HttpRequest,
    pool: web::Data<DbPool>,
    id: web::Path<String>,
) -> Result<HttpResponse> {
    let mut conn = match admin(&req, &pool) {
        Ok(c) => c,
        Err(r) => return Ok(r),
    };
    Ok(match read(&mut conn, &id) {
        Ok(sql) => download_response(sql, &id),
        Err(r) => r,
    })
}

pub fn restore_saved_sql(
    conn: &mut DbConnection,
    sql: &str,
    uploaded: bool,
) -> std::result::Result<(), String> {
    if sql.len() > MAX_BYTES {
        return Err("备份文件过大（最大 10MB）".into());
    }
    crate::restore::plan(sql)?;
    // Commit this safety copy before attempting the restore, so it survives any failure.
    snapshot(conn, "before_restore")?;
    conn.transaction::<_, anyhow::Error, _>(|conn| {
        crate::db::run_license_restore_sql(conn, sql).map_err(anyhow::Error::msg)?;
        if uploaded {
            save(conn, sql, "upload").map_err(anyhow::Error::msg)?;
        }
        Ok(())
    })
    .map_err(|_| "还原失败，数据修改已回滚，还原前备份已保留".into())
}

pub async fn restore(
    req: HttpRequest,
    pool: web::Data<DbPool>,
    id: web::Path<String>,
) -> Result<HttpResponse> {
    let mut conn = match admin(&req, &pool) {
        Ok(c) => c,
        Err(r) => return Ok(r),
    };
    let sql = match read(&mut conn, &id) {
        Ok(s) => s,
        Err(r) => return Ok(r),
    };
    Ok(match restore_saved_sql(&mut conn, &sql, false) {
        Ok(()) => HttpResponse::Ok()
            .json(json!({"code":0,"message":"还原成功，还原前数据已自动备份，请重新登录"})),
        Err(e) => error(400, &e),
    })
}

pub fn configure(cfg: &mut web::ServiceConfig) {
    cfg.route("/api/admin/backups", web::get().to(list))
        .route("/api/admin/backups", web::post().to(create))
        .route("/api/admin/backups/{id}/download", web::get().to(download))
        .route("/api/admin/backups/{id}/restore", web::post().to(restore));
}

#[cfg(test)]
mod tests {
    use super::*;
    use actix_web::{
        http::{Method, StatusCode},
        test, App,
    };
    use diesel::connection::SimpleConnection;

    #[actix_web::test]
    #[ignore = "Requires disposable local MySQL on 127.0.0.1:13316/backup_test"]
    async fn backup_mysql_http_lifecycle() {
        let url = std::env::var("BACKUP_TEST_DATABASE_URL").unwrap();
        assert_eq!(url, "mysql://root@127.0.0.1:13316/backup_test");
        let manager = diesel::r2d2::ConnectionManager::<diesel::mysql::MysqlConnection>::new(&url);
        let pool = diesel::r2d2::Pool::builder()
            .max_size(4)
            .build(manager)
            .unwrap();
        {
            let mut conn = pool.get().unwrap();
            // Use production table definitions, without their database-selection statements.
            let schema = include_str!("../scripts/init-db.sql")
                .lines()
                .filter(|line| !line.starts_with("CREATE DATABASE") && !line.starts_with("USE "))
                .collect::<Vec<_>>()
                .join("\n");
            conn.batch_execute(&schema).unwrap();
            conn.batch_execute("ALTER TABLE users ADD monthly_quota BIGINT NULL, ADD used_quota BIGINT NULL; CREATE TABLE materials (id VARCHAR(64) PRIMARY KEY,qiniu_key VARCHAR(255)) ENGINE=InnoDB;").unwrap();
            crate::sessions::migrate(&mut conn).unwrap();
            crate::agent_player_permissions::migrate(&mut conn).unwrap();
            migrate(&mut conn).unwrap();
        }
        crate::db::ensure_device_report_columns(&pool);
        crate::db::ensure_user_remote_access_column(&pool);
        crate::db::ensure_remote_account_columns(&pool);
        crate::db::ensure_license_issue_record_columns(&pool);
        std::env::set_var(
            "JWT_SECRET",
            format!("{}{}", uuid::Uuid::new_v4(), uuid::Uuid::new_v4()),
        );
        let make_user = |role: &str| {
            let user = crate::db::User {
                id: uuid::Uuid::new_v4().to_string(),
                username: role.into(),
                password_hash: "test-hash".into(),
                name: None,
                contact: None,
                monthly_quota: None,
                used_quota: None,
                allow_remote_access: 0,
                parent_agent_id: None,
                role: role.into(),
                status: "active".into(),
                created_at: 0,
                updated_at: 0,
            };
            diesel::insert_into(crate::schema::users::table)
                .values(&user)
                .execute(&mut pool.get().unwrap())
                .unwrap();
            let token = crate::sessions::create(&mut pool.get().unwrap(), &user)
                .unwrap()
                .0;
            (user, token)
        };
        let (user, mut token) = make_user("admin");
        let (_, agent_token) = make_user("agent");
        diesel::sql_query("INSERT INTO devices (id,serial,fingerprint,source,created_at,updated_at,device_name) VALUES ('test-device','serial','fingerprint','test',0,0,'original')").execute(&mut pool.get().unwrap()).unwrap();
        let app = test::init_service(
            App::new()
                .app_data(web::Data::new(pool.clone()))
                .wrap(actix_web::middleware::from_fn(crate::security::guard))
                .configure(configure)
                .route(
                    "/api/admin/backup",
                    web::get().to(crate::handlers::legacy_handlers::backup_db),
                )
                .route(
                    "/api/admin/restore",
                    web::post().to(crate::handlers::legacy_handlers::restore_db),
                ),
        )
        .await;
        macro_rules! request {
            ($method:expr,$uri:expr) => {
                test::TestRequest::default()
                    .method($method)
                    .uri($uri)
                    .insert_header(("Authorization", format!("Bearer {}", token)))
                    .to_request()
            };
        }
        let id = "00000000-0000-0000-0000-000000000000";
        for (method, url) in [
            (Method::GET, "/api/admin/backups".into()),
            (Method::POST, "/api/admin/backups".into()),
            (Method::GET, format!("/api/admin/backups/{id}/download")),
            (Method::POST, format!("/api/admin/backups/{id}/restore")),
            (Method::GET, "/api/admin/backup".into()),
            (Method::POST, "/api/admin/restore".into()),
        ] {
            for (auth, status) in [
                (None, StatusCode::UNAUTHORIZED),
                (Some(&agent_token), StatusCode::FORBIDDEN),
            ] {
                let mut req = test::TestRequest::default()
                    .method(method.clone())
                    .uri(&url);
                if let Some(t) = auth {
                    req = req.insert_header(("Authorization", format!("Bearer {t}")));
                }
                assert_eq!(
                    test::call_service(&app, req.to_request()).await.status(),
                    status
                );
            }
        }
        let empty: serde_json::Value =
            test::call_and_read_body_json(&app, request!(Method::GET, "/api/admin/backups")).await;
        assert_eq!(empty["total"], 0);
        let created: serde_json::Value =
            test::call_and_read_body_json(&app, request!(Method::POST, "/api/admin/backups")).await;
        assert_eq!(created["code"], 0, "{created}");
        let id = created["data"]["id"].as_str().unwrap();
        let download_url = format!("/api/admin/backups/{id}/download");
        let restore_url = format!("/api/admin/backups/{id}/restore");
        let downloaded = test::call_service(&app, request!(Method::GET, &download_url)).await;
        assert_eq!(downloaded.status(), StatusCode::OK);
        let sql = String::from_utf8(test::read_body(downloaded).await.to_vec()).unwrap();
        assert!(sql.contains("original"));
        // A new service/pool sees retained records (no process-local state or temp files).
        let fresh_manager =
            diesel::r2d2::ConnectionManager::<diesel::mysql::MysqlConnection>::new(&url);
        let fresh_pool = diesel::r2d2::Pool::builder()
            .max_size(2)
            .build(fresh_manager)
            .unwrap();
        migrate(&mut fresh_pool.get().unwrap()).unwrap();
        let fresh_app = test::init_service(
            App::new()
                .app_data(web::Data::new(fresh_pool))
                .configure(configure),
        )
        .await;
        let persisted: serde_json::Value =
            test::call_and_read_body_json(&fresh_app, request!(Method::GET, "/api/admin/backups"))
                .await;
        assert_eq!(persisted["list"][0]["id"], id);
        assert!(persisted["list"][0].get("sql_text").is_none());
        assert_eq!(
            test::call_service(
                &app,
                request!(Method::GET, "/api/admin/backups/not-a-uuid/download")
            )
            .await
            .status(),
            StatusCode::BAD_REQUEST
        );
        assert_eq!(
            test::call_service(
                &app,
                request!(
                    Method::POST,
                    "/api/admin/backups/00000000-0000-0000-0000-000000000000/restore"
                )
            )
            .await
            .status(),
            StatusCode::NOT_FOUND
        );
        diesel::sql_query("UPDATE devices SET device_name='changed' WHERE id='test-device'")
            .execute(&mut pool.get().unwrap())
            .unwrap();
        let restored: serde_json::Value =
            test::call_and_read_body_json(&app, request!(Method::POST, &restore_url)).await;
        assert_eq!(restored["code"], 0, "{restored}");
        let device_name = || {
            crate::schema::devices::table
                .find("test-device")
                .select(crate::schema::devices::device_name)
                .first::<Option<String>>(&mut pool.get().unwrap())
                .unwrap()
                .unwrap()
        };
        assert_eq!(device_name(), "original");
        assert_eq!(
            test::call_service(&app, request!(Method::GET, "/api/admin/backups"))
                .await
                .status(),
            StatusCode::UNAUTHORIZED
        );
        token = crate::sessions::create(&mut pool.get().unwrap(), &user)
            .unwrap()
            .0;
        let records: serde_json::Value =
            test::call_and_read_body_json(&app, request!(Method::GET, "/api/admin/backups")).await;
        assert_eq!(records["total"], 2);
        let safety = records["list"]
            .as_array()
            .unwrap()
            .iter()
            .find(|r| r["source"] == "before_restore")
            .unwrap()["id"]
            .as_str()
            .unwrap();
        assert!(read(&mut pool.get().unwrap(), safety)
            .unwrap()
            .contains("changed"));
        // Checksum mismatch must never modify live data.
        diesel::sql_query("UPDATE database_backups SET sha256='corrupt' WHERE id=?")
            .bind::<Text, _>(id)
            .execute(&mut pool.get().unwrap())
            .unwrap();
        for (method, url) in [(Method::GET, &download_url), (Method::POST, &restore_url)] {
            assert_eq!(
                test::call_service(&app, request!(method, url))
                    .await
                    .status(),
                StatusCode::CONFLICT
            );
        }
        assert_eq!(device_name(), "original");
        // A later invalid INSERT rolls back the preceding deletes and keeps the login valid.
        let broken = format!("{sql}\nINSERT INTO devices (nonexistent_column) VALUES ('fail');");
        let response = test::call_service(
            &app,
            test::TestRequest::post()
                .uri("/api/admin/restore")
                .insert_header(("Authorization", format!("Bearer {token}")))
                .set_payload(broken)
                .to_request(),
        )
        .await;
        assert_eq!(response.status(), StatusCode::BAD_REQUEST);
        assert_eq!(device_name(), "original");
        assert_eq!(
            test::call_service(&app, request!(Method::GET, "/api/admin/backups"))
                .await
                .status(),
            StatusCode::OK
        );
        // Legacy download now retains a copy, and upload restores retain the supplied file.
        assert_eq!(
            test::call_service(&app, request!(Method::GET, "/api/admin/backup"))
                .await
                .status(),
            StatusCode::OK
        );
        let response = test::call_service(
            &app,
            test::TestRequest::post()
                .uri("/api/admin/restore")
                .insert_header(("Authorization", format!("Bearer {token}")))
                .set_payload(sql)
                .to_request(),
        )
        .await;
        assert_eq!(response.status(), StatusCode::OK);
        token = crate::sessions::create(&mut pool.get().unwrap(), &user)
            .unwrap()
            .0;
        let records: serde_json::Value =
            test::call_and_read_body_json(&app, request!(Method::GET, "/api/admin/backups")).await;
        assert!(records["list"]
            .as_array()
            .unwrap()
            .iter()
            .any(|r| r["source"] == "upload"));
        // Failed safety backup blocks restoration before any live table is changed.
        diesel::sql_query("RENAME TABLE database_backups TO unavailable_backups")
            .execute(&mut pool.get().unwrap())
            .unwrap();
        assert!(
            restore_saved_sql(&mut pool.get().unwrap(), "DELETE FROM devices;", false).is_err()
        );
        assert_eq!(device_name(), "original");
        assert_eq!(
            test::call_service(&app, request!(Method::GET, "/api/admin/backups"))
                .await
                .status(),
            StatusCode::INTERNAL_SERVER_ERROR
        );
        diesel::sql_query("RENAME TABLE unavailable_backups TO database_backups")
            .execute(&mut pool.get().unwrap())
            .unwrap();
        for _ in 0..20 {
            snapshot(&mut pool.get().unwrap(), "manual").unwrap();
        }
        let page1: serde_json::Value =
            test::call_and_read_body_json(&app, request!(Method::GET, "/api/admin/backups?page=1"))
                .await;
        let page2: serde_json::Value =
            test::call_and_read_body_json(&app, request!(Method::GET, "/api/admin/backups?page=2"))
                .await;
        assert_eq!(page1["list"].as_array().unwrap().len(), 20);
        assert!(!page2["list"].as_array().unwrap().is_empty());
        assert!(!page2["list"]
            .as_array()
            .unwrap()
            .iter()
            .any(|r| page1["list"]
                .as_array()
                .unwrap()
                .iter()
                .any(|p| p["id"] == r["id"])));
    }
}
