//! Server update attempts survive package deletion; sequence makes offline retries idempotent.
use crate::db::DbPool;
use actix_web::{web, HttpRequest, HttpResponse};
use diesel::{
    prelude::*,
    sql_types::{BigInt, Integer, Text},
};
use serde::{Deserialize, Serialize};
use serde_json::json;

pub fn migrate(conn: &mut MysqlConnection) -> QueryResult<usize> {
    diesel::sql_query("CREATE TABLE IF NOT EXISTS server_update_sync_locks (machine_code VARCHAR(39) PRIMARY KEY) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4").execute(conn)?;
    diesel::sql_query("CREATE TABLE IF NOT EXISTS server_update_deletions (machine_code VARCHAR(39) NOT NULL, attempt_id VARCHAR(64) NOT NULL, acknowledged INT NOT NULL DEFAULT 0, PRIMARY KEY(machine_code,attempt_id)) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4").execute(conn)?;
    diesel::sql_query("CREATE TABLE IF NOT EXISTS server_update_records (machine_code VARCHAR(39) NOT NULL, attempt_id VARCHAR(64) NOT NULL, sequence BIGINT NOT NULL, status INT NOT NULL, package_name VARCHAR(512) NOT NULL, payload MEDIUMTEXT NOT NULL, received_at BIGINT NOT NULL, PRIMARY KEY(machine_code,attempt_id), KEY idx_update_received(received_at), KEY idx_update_status(status)) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4").execute(conn)
}
#[derive(Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Record {
    id: String,
    task_id: String,
    package_id: String,
    package_name: String,
    package_type: String,
    version_code: i64,
    package_revision: String,
    video_count: Option<i64>,
    imported_count: Option<i64>,
    file_size: i64,
    downloaded_size: i64,
    status: i32,
    local_path: String,
    message: String,
    started_at: String,
    updated_at: String,
    finished_at: Option<String>,
    sequence: i64,
}
impl Record {
    fn valid(&self) -> bool {
        [&self.id, &self.task_id, &self.package_id]
            .iter()
            .all(|v| uuid::Uuid::parse_str(v).is_ok())
            && self.sequence > 0
            && (0..=3).contains(&self.status)
            && self.version_code >= 0
            && !self.package_name.is_empty()
            && self.package_name.chars().count() <= 512
            && self.package_revision.len() <= 128
            && matches!(
                self.package_type.as_str(),
                "base" | "incremental" | "video" | "retirement" | "legacy"
            )
            && self.file_size >= 0
            && self.downloaded_size >= 0
            && self.video_count.is_none_or(|v| v >= 0)
            && self.imported_count.is_none_or(|v| v >= 0)
            && self.local_path.len() <= 4096
            && self.message.chars().count() <= 4000
            && [&self.started_at, &self.updated_at]
                .iter()
                .all(|v| !v.is_empty() && v.len() <= 40)
            && self
                .finished_at
                .as_ref()
                .is_none_or(|v| !v.is_empty() && v.len() <= 40)
            && (matches!(self.status, 2 | 3) == self.finished_at.is_some())
    }
}
fn ok(data: serde_json::Value) -> HttpResponse {
    HttpResponse::Ok()
        .insert_header(("Cache-Control", "no-store"))
        .json(json!({"code":0,"data":data}))
}
fn db_error() -> HttpResponse {
    HttpResponse::InternalServerError().json(json!({"code":500,"message":"更新记录读取或保存失败"}))
}
// Serialize reports/deletions per machine so an in-flight report cannot resurrect history.
fn lock_machine(conn: &mut MysqlConnection, machine: &str) -> QueryResult<()> {
    // Acquire an exclusive lock directly. INSERT IGNORE takes a shared duplicate
    // key lock and concurrent upgrades to FOR UPDATE can deadlock.
    diesel::sql_query("INSERT INTO server_update_sync_locks(machine_code) VALUES(?) ON DUPLICATE KEY UPDATE machine_code=VALUES(machine_code)").bind::<Text,_>(machine).execute(conn)?;
    #[derive(QueryableByName)]
    struct LockRow {
        #[diesel(sql_type=Text)]
        #[allow(dead_code)]
        machine_code: String,
    }
    diesel::sql_query(
        "SELECT machine_code FROM server_update_sync_locks WHERE machine_code=? FOR UPDATE",
    )
    .bind::<Text, _>(machine)
    .get_result::<LockRow>(conn)?;
    Ok(())
}
fn mark_deleted(conn: &mut MysqlConnection, machine: &str, id: &str) -> QueryResult<()> {
    diesel::sql_query("INSERT INTO server_update_deletions(machine_code,attempt_id) VALUES(?,?) ON DUPLICATE KEY UPDATE acknowledged=0")
        .bind::<Text,_>(machine).bind::<Text,_>(id).execute(conn)?;
    diesel::sql_query("DELETE FROM server_update_records WHERE machine_code=? AND attempt_id=?")
        .bind::<Text, _>(machine)
        .bind::<Text, _>(id)
        .execute(conn)?;
    Ok(())
}
pub async fn delete(
    req: HttpRequest,
    pool: web::Data<DbPool>,
    path: web::Path<(String, String)>,
) -> HttpResponse {
    let mut conn = match pool.get() {
        Ok(c) => c,
        Err(_) => return db_error(),
    };
    if let Err(response) = crate::handlers::legacy_handlers::require_admin(&req, &mut conn) {
        return response;
    }
    let (machine, id) = path.into_inner();
    if machine.len() != 39 || uuid::Uuid::parse_str(&id).is_err() {
        return HttpResponse::BadRequest().json(json!({"code":400,"message":"记录编号无效"}));
    }
    let result = conn.transaction::<_, diesel::result::Error, _>(|conn| {
        lock_machine(conn, &machine)?;
        #[derive(QueryableByName)]
        struct Status {
            #[diesel(sql_type=Integer)]
            status: i32,
        }
        let record = diesel::sql_query(
            "SELECT status FROM server_update_records WHERE machine_code=? AND attempt_id=?",
        )
        .bind::<Text, _>(&machine)
        .bind::<Text, _>(&id)
        .get_result::<Status>(conn)
        .optional()?;
        if record.is_some_and(|r| r.status < 2) {
            return Ok(false);
        }
        mark_deleted(conn, &machine, &id)?;
        Ok(true)
    });
    match result {
        Ok(true) => ok(json!({"id":id,"deleted":true})),
        Ok(false) => HttpResponse::Conflict()
            .json(json!({"code":409,"message":"等待或进行中的更新不能删除记录，请等待任务结束"})),
        Err(_) => db_error(),
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct FailedFilter {
    machine_code: String,
    package: String,
}
pub async fn delete_failed(
    req: HttpRequest,
    pool: web::Data<DbPool>,
    body: web::Json<FailedFilter>,
) -> HttpResponse {
    let mut conn = match pool.get() {
        Ok(c) => c,
        Err(_) => return db_error(),
    };
    if let Err(response) = crate::handlers::legacy_handlers::require_admin(&req, &mut conn) {
        return response;
    }
    if body.machine_code.len() > 39 || body.package.len() > 2048 {
        return HttpResponse::BadRequest().json(json!({"code":400,"message":"筛选条件无效"}));
    }
    #[derive(QueryableByName)]
    struct Candidate {
        #[diesel(sql_type=Text)]
        machine_code: String,
        #[diesel(sql_type=Text)]
        attempt_id: String,
    }
    let result=conn.transaction::<_,diesel::result::Error,_>(|conn| {
        let candidates=diesel::sql_query("SELECT machine_code,attempt_id FROM server_update_records WHERE status=3 AND (?='' OR machine_code=?) AND LOCATE(?,package_name)>0 ORDER BY machine_code,attempt_id")
            .bind::<Text,_>(&body.machine_code).bind::<Text,_>(&body.machine_code).bind::<Text,_>(&body.package).load::<Candidate>(conn)?;
        // Same lock order for all batches and the same per-machine lock as reports.
        // Re-read with FOR UPDATE: a newer successful report must never be deleted.
        let mut previous=String::new();let mut deleted=0;
        for record in candidates {
            if record.machine_code!=previous {lock_machine(conn,&record.machine_code)?;previous=record.machine_code.clone();}
            let current=diesel::sql_query("SELECT machine_code,attempt_id FROM server_update_records WHERE machine_code=? AND attempt_id=? AND status=3 AND LOCATE(?,package_name)>0 FOR UPDATE")
                .bind::<Text,_>(&record.machine_code).bind::<Text,_>(&record.attempt_id).bind::<Text,_>(&body.package).get_result::<Candidate>(conn).optional()?;
            if current.is_some() {mark_deleted(conn,&record.machine_code,&record.attempt_id)?;deleted+=1;}
        }
        Ok(deleted)
    });
    match result {
        Ok(count) => ok(json!({"deletedCount":count})),
        Err(_) => db_error(),
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct DeleteSync {
    record_ids: Option<Vec<String>>,
    #[serde(default)]
    delete_ids: Vec<String>,
    #[serde(default)]
    ack_ids: Vec<String>,
}
pub async fn sync_deletions(
    req: HttpRequest,
    pool: web::Data<DbPool>,
    body: web::Json<DeleteSync>,
) -> HttpResponse {
    let proof = req
        .headers()
        .get("X-HVideo-Server-License")
        .and_then(|h| h.to_str().ok())
        .unwrap_or("");
    let machine =
        match crate::cloud_license::reporting_identity(proof, chrono::Utc::now().timestamp()) {
            Ok(m) => m,
            Err(_) => {
                return HttpResponse::Forbidden()
                    .json(json!({"code":403,"message":"服务器签名身份无效"}))
            }
        };
    if body.delete_ids.len() > 100
        || body.ack_ids.len() > 100
        || body
            .delete_ids
            .iter()
            .chain(&body.ack_ids)
            .any(|id| uuid::Uuid::parse_str(id).is_err())
    {
        return HttpResponse::BadRequest().json(json!({"code":400,"message":"删除记录列表无效"}));
    }
    // Clients can only read cloud deletion decisions, never initiate deletions.
    if !body.delete_ids.is_empty() {
        return HttpResponse::Forbidden()
            .json(json!({"code":403,"message":"请在云端后台删除更新记录"}));
    }
    if body.record_ids.as_ref().is_some_and(|ids| {
        ids.len() > 100
            || !body.ack_ids.is_empty()
            || ids.iter().any(|id| uuid::Uuid::parse_str(id).is_err())
    }) {
        return HttpResponse::BadRequest().json(json!({"code":400,"message":"记录列表无效"}));
    }
    let mut conn = match pool.get() {
        Ok(c) => c,
        Err(_) => return db_error(),
    };
    if let Some(ids) = &body.record_ids {
        let mut deleted = Vec::new();
        for id in ids {
            let result=diesel::sql_query("SELECT COUNT(*) AS total FROM server_update_deletions WHERE machine_code=? AND attempt_id=?")
                .bind::<Text,_>(&machine).bind::<Text,_>(id).get_result::<Count>(&mut conn);
            match result {
                Ok(row) if row.total > 0 => deleted.push(id.clone()),
                Ok(_) => {}
                Err(_) => return db_error(),
            }
        }
        return ok(json!({"recordIds":ids,"deletedIds":deleted}));
    }
    // Compatibility for already-installed clients. These delivery acknowledgements
    // never gate cloud deletion and are not exposed as pending work in the UI.
    #[derive(QueryableByName)]
    struct Deleted {
        #[diesel(sql_type=Text)]
        attempt_id: String,
    }
    let result=conn.transaction::<_,diesel::result::Error,_>(|conn| {
        lock_machine(conn,&machine)?;
        for id in &body.ack_ids {
            diesel::sql_query("UPDATE server_update_deletions SET acknowledged=1 WHERE machine_code=? AND attempt_id=?")
                .bind::<Text,_>(&machine).bind::<Text,_>(id).execute(conn)?;
        }
        let rows=diesel::sql_query("SELECT attempt_id FROM server_update_deletions WHERE machine_code=? AND acknowledged=0 ORDER BY attempt_id LIMIT 100")
            .bind::<Text,_>(&machine).load::<Deleted>(conn)?;
        Ok(rows.into_iter().map(|r|r.attempt_id).collect::<Vec<_>>())
    });
    match result {
        Ok(ids) => {
            ok(json!({"deletedIds":ids,"acceptedIds":body.delete_ids,"ackIds":body.ack_ids}))
        }
        Err(_) => db_error(),
    }
}
pub async fn report(
    req: HttpRequest,
    pool: web::Data<DbPool>,
    body: web::Json<Record>,
) -> HttpResponse {
    let now = chrono::Utc::now().timestamp();
    let proof = req
        .headers()
        .get("X-HVideo-Server-License")
        .and_then(|h| h.to_str().ok())
        .unwrap_or("");
    let machine = match crate::cloud_license::reporting_identity(proof, now) {
        Ok(m) => m,
        Err(_) => {
            return HttpResponse::Forbidden()
                .json(json!({"code":403,"message":"服务器签名身份无效"}))
        }
    };
    if !body.valid() {
        return HttpResponse::BadRequest().json(json!({"code":400,"message":"更新记录格式无效"}));
    }
    let mut conn = match pool.get() {
        Ok(c) => c,
        Err(_) => return db_error(),
    };
    let saved=conn.transaction::<_,diesel::result::Error,_>(|conn| {
    lock_machine(conn,&machine)?;
    let removed=diesel::sql_query("SELECT COUNT(*) AS total FROM server_update_deletions WHERE machine_code=? AND attempt_id=?")
        .bind::<Text,_>(&machine).bind::<Text,_>(&body.id).get_result::<Count>(conn)?;
    if removed.total>0 {
        diesel::sql_query("UPDATE server_update_deletions SET acknowledged=0 WHERE machine_code=? AND attempt_id=?")
            .bind::<Text,_>(&machine).bind::<Text,_>(&body.id).execute(conn)?;
        return Ok(true);
    }
    // Assign sequence last: MySQL evaluates assignments left-to-right.
    let saved=diesel::sql_query("INSERT INTO server_update_records(machine_code,attempt_id,sequence,status,package_name,payload,received_at) VALUES(?,?,?,?,?,?,?) ON DUPLICATE KEY UPDATE status=IF(VALUES(sequence)>sequence,VALUES(status),status),package_name=IF(VALUES(sequence)>sequence,VALUES(package_name),package_name),payload=IF(VALUES(sequence)>sequence,VALUES(payload),payload),received_at=IF(VALUES(sequence)>sequence,VALUES(received_at),received_at),sequence=GREATEST(sequence,VALUES(sequence))")
        .bind::<Text,_>(&machine).bind::<Text,_>(&body.id).bind::<BigInt,_>(body.sequence).bind::<Integer,_>(body.status)
        .bind::<Text,_>(&body.package_name).bind::<Text,_>(serde_json::to_string(&*body).unwrap()).bind::<BigInt,_>(now).execute(conn);
    saved?;Ok(false)
    });
    match saved {
        Ok(deleted) => ok(json!({"id":body.id,"sequence":body.sequence,"deleted":deleted})),
        Err(_) => db_error(),
    }
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Query {
    page: Option<u32>,
    machine_code: Option<String>,
    status: Option<i32>,
    package: Option<String>,
}
#[derive(QueryableByName)]
struct Row {
    #[diesel(sql_type=Text)]
    machine_code: String,
    #[diesel(sql_type=Text)]
    payload: String,
    #[diesel(sql_type=BigInt)]
    received_at: i64,
}
#[derive(QueryableByName)]
struct Count {
    #[diesel(sql_type=BigInt)]
    total: i64,
}
pub async fn list(pool: web::Data<DbPool>, q: web::Query<Query>) -> HttpResponse {
    let page = q.page.unwrap_or(1).clamp(1, 1_000_000);
    let status = q.status.unwrap_or(-1);
    let machine = q.machine_code.as_deref().unwrap_or("");
    let package = q.package.as_deref().unwrap_or("");
    if !(-1..=3).contains(&status) || machine.len() > 39 || package.len() > 2048 {
        return HttpResponse::BadRequest().json(json!({"code":400,"message":"筛选条件无效"}));
    }
    let mut conn = match pool.get() {
        Ok(c) => c,
        Err(_) => return db_error(),
    };
    let filter =
        "WHERE (?='' OR machine_code=?) AND (?=-1 OR status=?) AND LOCATE(?,package_name)>0";
    let total = diesel::sql_query(format!(
        "SELECT COUNT(*) AS total FROM server_update_records {filter}"
    ))
    .bind::<Text, _>(machine)
    .bind::<Text, _>(machine)
    .bind::<Integer, _>(status)
    .bind::<Integer, _>(status)
    .bind::<Text, _>(package)
    .get_result::<Count>(&mut conn);
    let rows=diesel::sql_query(format!("SELECT machine_code,payload,received_at FROM server_update_records {filter} ORDER BY received_at DESC,machine_code,attempt_id DESC LIMIT 20 OFFSET ?"))
        .bind::<Text,_>(machine).bind::<Text,_>(machine).bind::<Integer,_>(status).bind::<Integer,_>(status).bind::<Text,_>(package).bind::<BigInt,_>((page as i64-1)*20).load::<Row>(&mut conn);
    match (total, rows) {
        (Ok(total), Ok(rows)) => {
            let items: Vec<_> = rows
                .into_iter()
                .map(|r| {
                    let mut v: serde_json::Value =
                        serde_json::from_str(&r.payload).unwrap_or(json!({}));
                    v["machineCode"] = json!(r.machine_code);
                    v["receivedAt"] = json!(r.received_at);
                    v
                })
                .collect();
            ok(json!({"items":items,"total":total.total,"page":page,"pageSize":20}))
        }
        _ => db_error(),
    }
}
pub async fn page(req: HttpRequest) -> HttpResponse {
    let location = if req.query_string().is_empty() {
        "/admin#server-updates".to_string()
    } else {
        format!("/admin?{}#server-updates", req.query_string())
    };
    HttpResponse::TemporaryRedirect()
        .insert_header(("Location", location))
        .finish()
}
