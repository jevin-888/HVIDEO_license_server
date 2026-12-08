//! Package audience checks use the identity from the verified server grant.
use crate::{db::DbConnection, db::DbPool};
use actix_files::NamedFile;
use actix_web::{web, HttpMessage, HttpRequest, Result};
use diesel::{prelude::*, sql_types::Text};
use serde_json::Value;
use std::{collections::BTreeSet, path::Path};

pub struct ServerIdentity(pub String);

pub fn migrate(conn: &mut DbConnection) -> QueryResult<()> {
    for sql in [
        "ALTER TABLE vod_update_packages ADD COLUMN target_scope VARCHAR(16) NOT NULL DEFAULT 'all'",
        "ALTER TABLE vod_update_packages ADD COLUMN target_machines JSON NULL",
        "ALTER TABLE vod_update_files ADD INDEX idx_vod_storage_path (storage_path(191))",
    ] {
        match diesel::sql_query(sql).execute(conn) {
            Ok(_) => (),
            Err(e) if e.to_string().contains("Duplicate column name") || e.to_string().contains("Duplicate key name") => (),
            Err(e) => return Err(e),
        }
    }
    Ok(())
}

fn valid_machine(machine: &str) -> bool {
    machine.len() == 39
        && machine.split('-').count() == 8
        && machine
            .split('-')
            .all(|part| part.len() == 4 && part.bytes().all(|b| b.is_ascii_hexdigit()))
}

pub fn validate(
    conn: &mut DbConnection,
    scope: &str,
    machines: Option<&Value>,
) -> Result<Option<Value>> {
    if !matches!(scope, "all" | "servers") {
        return Err(actix_web::error::ErrorBadRequest("发布范围无效"));
    }
    let values = match machines {
        Some(Value::Array(values)) => values.as_slice(),
        None | Some(Value::Null) => &[],
        _ => {
            return Err(actix_web::error::ErrorBadRequest(
                "服务器列表必须为机器码数组",
            ))
        }
    };
    if values.len() > 500 {
        return Err(actix_web::error::ErrorBadRequest("最多指定 500 台服务器"));
    }
    let mut selected = BTreeSet::new();
    for value in values {
        let machine = value.as_str().unwrap_or("").trim().to_ascii_uppercase();
        if !valid_machine(&machine) {
            return Err(actix_web::error::ErrorBadRequest("服务器机器码格式无效"));
        }
        selected.insert(machine);
    }
    if scope == "all" {
        if !selected.is_empty() {
            return Err(actix_web::error::ErrorBadRequest(
                "全部服务器范围不能同时指定机器码",
            ));
        }
        return Ok(None);
    }
    if selected.is_empty() {
        return Err(actix_web::error::ErrorBadRequest("请至少选择一台服务器"));
    }
    #[derive(QueryableByName)]
    struct Known {
        #[diesel(sql_type = Text)]
        machine_code: String,
    }
    let known: BTreeSet<_> = diesel::sql_query("SELECT machine_code FROM server_registrations UNION SELECT machine_code FROM server_license_records")
        .load::<Known>(conn).map_err(actix_web::error::ErrorInternalServerError)?
        .into_iter().map(|row|row.machine_code.to_ascii_uppercase()).collect();
    if !selected.is_subset(&known) {
        return Err(actix_web::error::ErrorBadRequest(
            "指定服务器尚未注册或授权，请刷新服务器列表",
        ));
    }
    Ok(Some(serde_json::json!(selected)))
}

pub fn visibility(req: &HttpRequest) -> Result<String> {
    let extensions = req.extensions();
    if extensions
        .get::<crate::auth::Claims>()
        .is_some_and(|c| c.role == "admin")
    {
        return Ok("1=1".into());
    }
    let machine = &extensions
        .get::<ServerIdentity>()
        .ok_or_else(|| actix_web::error::ErrorForbidden("服务器身份无效"))?
        .0;
    if !valid_machine(machine) {
        return Err(actix_web::error::ErrorForbidden("服务器身份无效"));
    }
    // Only validated hex machine codes enter this SQL expression.
    Ok(format!("(vod_update_packages.target_scope='all' OR (vod_update_packages.target_scope='servers' AND JSON_CONTAINS(vod_update_packages.target_machines, '\"{machine}\"')))"))
}

pub async fn download(
    req: HttpRequest,
    pool: web::Data<DbPool>,
    tail: web::Path<String>,
) -> Result<actix_web::HttpResponse> {
    let root = Path::new("/var/www/vod-updates");
    let relative = tail.into_inner();
    if relative.is_empty()
        || relative.contains('\\')
        || relative
            .split('/')
            .any(|p| p.starts_with('.') || p.is_empty())
    {
        return Err(actix_web::error::ErrorNotFound("文件不存在"));
    }
    let root = root
        .canonicalize()
        .map_err(actix_web::error::ErrorNotFound)?;
    let path = root
        .join(relative)
        .canonicalize()
        .map_err(actix_web::error::ErrorNotFound)?;
    if !path.starts_with(&root) || !path.is_file() {
        return Err(actix_web::error::ErrorNotFound("文件不存在"));
    }
    let filter = visibility(&req)?;
    if !req
        .extensions()
        .get::<crate::auth::Claims>()
        .is_some_and(|c| c.role == "admin")
    {
        let pool = pool.get_ref().clone();
        let stored_path = path.to_string_lossy().into_owned();
        let visible = web::block(move || -> std::result::Result<bool, String> {
            let mut conn = pool.get().map_err(|e|e.to_string())?;
            #[derive(QueryableByName)]
            struct Row { #[diesel(sql_type = Text)] id: String }
            diesel::sql_query(format!("SELECT vod_update_files.id FROM vod_update_files JOIN vod_update_packages ON vod_update_packages.id=vod_update_files.package_id WHERE vod_update_files.storage_path=? AND vod_update_packages.status='published' AND {filter} LIMIT 1"))
                .bind::<Text,_>(stored_path).get_result::<Row>(&mut conn).optional()
                .map(|row|row.is_some_and(|r| !r.id.is_empty())).map_err(|e|e.to_string())
        }).await.map_err(actix_web::error::ErrorInternalServerError)?
          .map_err(actix_web::error::ErrorInternalServerError)?;
        if !visible {
            return Err(actix_web::error::ErrorNotFound(
                "文件不存在或不在发布范围内",
            ));
        }
    }
    let file = NamedFile::open_async(path)
        .await
        .map_err(actix_web::error::ErrorNotFound)?;
    Ok(file.into_response(&req))
}
