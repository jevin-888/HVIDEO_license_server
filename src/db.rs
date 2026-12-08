use diesel::mysql::MysqlConnection;
use diesel::prelude::*;
use diesel::r2d2::{self, ConnectionManager};
use diesel::sql_query;
use std::env;

pub type DbPool = r2d2::Pool<ConnectionManager<MysqlConnection>>;
pub type DbConnection = r2d2::PooledConnection<ConnectionManager<MysqlConnection>>;

/// 连接取出时强制设置会话字符集为 utf8mb4，避免中文乱码（部分环境仅 URL 参数不生效）
#[derive(Debug)]
struct Utf8mb4Customizer;

impl r2d2::CustomizeConnection<MysqlConnection, diesel::r2d2::Error> for Utf8mb4Customizer {
    fn on_acquire(&self, conn: &mut MysqlConnection) -> Result<(), diesel::r2d2::Error> {
        diesel::sql_query("SET NAMES 'utf8mb4'")
            .execute(conn)
            .map_err(diesel::r2d2::Error::from)?;
        Ok(())
    }
}

pub fn establish_connection() -> DbPool {
    let mut database_url = env::var("DATABASE_URL").expect("DATABASE_URL must be set");
    if !database_url.contains("charset=") {
        let sep = if database_url.contains('?') { "&" } else { "?" };
        database_url.push_str(sep);
        database_url.push_str("charset=utf8mb4");
    }
    let manager = ConnectionManager::<MysqlConnection>::new(database_url);
    r2d2::Pool::builder()
        .connection_customizer(Box::new(Utf8mb4Customizer))
        .build(manager)
        .expect("Failed to create pool")
}

pub fn ensure_device_report_columns(pool: &DbPool) {
    let mut conn = pool.get().expect("Failed to get database connection");
    let statements = [
        "ALTER TABLE devices ADD COLUMN lan_ip VARCHAR(64) NULL COMMENT '终端上报局域网IP'",
        "ALTER TABLE devices ADD COLUMN web_port INT NULL COMMENT '终端上报Web端口'",
        "ALTER TABLE devices ADD COLUMN device_name VARCHAR(255) NULL COMMENT '终端上报设备名称'",
        "ALTER TABLE devices ADD COLUMN remote_port INT NULL COMMENT 'FRP远程访问端口'",
        "ALTER TABLE devices ADD COLUMN remote_url VARCHAR(255) NULL COMMENT 'FRP远程访问地址'",
    ];
    for sql in statements {
        if let Err(e) = sql_query(sql).execute(&mut conn) {
            let msg = e.to_string();
            if !msg.contains("Duplicate column name") {
                eprintln!("[db] ensure_device_report_columns failed: {}: {}", sql, msg);
            }
        }
    }
}

pub fn ensure_user_remote_access_column(pool: &DbPool) {
    let mut conn = pool.get().expect("Failed to get database connection");
    let sql = "ALTER TABLE users ADD COLUMN allow_remote_access TINYINT NOT NULL DEFAULT 0 COMMENT '是否允许远程访问'";
    if let Err(e) = sql_query(sql).execute(&mut conn) {
        let msg = e.to_string();
        if !msg.contains("Duplicate column name") {
            eprintln!(
                "[db] ensure_user_remote_access_column failed: {}: {}",
                sql, msg
            );
        }
    }
}

pub fn ensure_remote_account_columns(pool: &DbPool) {
    let mut conn = pool.get().expect("Failed to get database connection");
    let statements = [
        "ALTER TABLE users ADD COLUMN parent_agent_id VARCHAR(64) NULL COMMENT '远程子账号所属代理商'",
        "CREATE TABLE IF NOT EXISTS remote_account_devices (id VARCHAR(64) PRIMARY KEY, remote_user_id VARCHAR(64) NOT NULL, device_id VARCHAR(64) NOT NULL, created_at BIGINT NOT NULL, UNIQUE KEY uk_remote_device (remote_user_id, device_id)) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4",
    ];
    for sql in statements {
        if let Err(e) = sql_query(sql).execute(&mut conn) {
            let msg = e.to_string();
            if !msg.contains("Duplicate column name") {
                eprintln!(
                    "[db] ensure_remote_account_columns failed: {}: {}",
                    sql, msg
                );
            }
        }
    }
}

pub fn ensure_license_issue_record_columns(pool: &DbPool) {
    let mut conn = pool.get().expect("Failed to get database connection");
    let statements = [
        "ALTER TABLE license_issue_records ADD COLUMN customer_address VARCHAR(255) NULL COMMENT '客户地址'",
        "ALTER TABLE license_issue_records ADD COLUMN customer_contact VARCHAR(255) NULL COMMENT '客户联系方式'",
        "ALTER TABLE license_issue_records ADD COLUMN input_channel_count INT NULL COMMENT '输入通道数量授权'",
        "ALTER TABLE license_issue_records ADD COLUMN enabled_layers_json TEXT NULL COMMENT '授权启用图层JSON'",
        "ALTER TABLE license_issue_records ADD COLUMN usage_mode VARCHAR(32) NULL COMMENT '商业模式'",
        "ALTER TABLE license_issue_records ADD COLUMN arrears_amount DOUBLE NULL COMMENT '欠费金额'",
        "ALTER TABLE license_issue_records ADD COLUMN payment_qr_url VARCHAR(1024) NULL COMMENT '付款二维码URL'",
        "ALTER TABLE license_issue_records ADD COLUMN issue_time BIGINT NULL COMMENT '授权签发时间'",
    ];
    for sql in statements {
        if let Err(e) = sql_query(sql).execute(&mut conn) {
            let msg = e.to_string();
            if !msg.contains("Duplicate column name") {
                eprintln!(
                    "[db] ensure_license_issue_record_columns failed: {}: {}",
                    sql, msg
                );
            }
        }
    }
}

pub fn ensure_vod_update_tables(pool: &DbPool) {
    let mut conn = pool.get().expect("Failed to get database connection");
    let statements = [
        "CREATE TABLE IF NOT EXISTS vod_update_packages (id VARCHAR(64) PRIMARY KEY, package_name VARCHAR(255) NOT NULL, package_type VARCHAR(32) NOT NULL DEFAULT 'incremental', version_code BIGINT NOT NULL, status VARCHAR(32) NOT NULL, description TEXT NULL, source_file_count INT NOT NULL DEFAULT 0, video_file_count INT NOT NULL DEFAULT 0, song_count INT NOT NULL DEFAULT 0, total_size BIGINT NOT NULL DEFAULT 0, published_at BIGINT NULL, created_by VARCHAR(64) NULL, created_at BIGINT NOT NULL, updated_at BIGINT NOT NULL, UNIQUE KEY uk_vod_update_version_code (version_code), KEY idx_vod_update_status_version (status, version_code), KEY idx_vod_update_type_status (package_type, status)) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4",
        "CREATE TABLE IF NOT EXISTS vod_update_files (id VARCHAR(64) PRIMARY KEY, package_id VARCHAR(64) NULL, file_role VARCHAR(32) NOT NULL, file_name VARCHAR(255) NOT NULL, storage_path VARCHAR(1024) NOT NULL, download_url VARCHAR(1024) NOT NULL, file_size BIGINT NOT NULL, md5 VARCHAR(64) NOT NULL, sha256 VARCHAR(128) NULL, import_status VARCHAR(32) NOT NULL, imported_at BIGINT NULL, created_at BIGINT NOT NULL, updated_at BIGINT NOT NULL, KEY idx_vod_update_files_package (package_id), KEY idx_vod_update_files_role_status (file_role, import_status)) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4",
        "CREATE TABLE IF NOT EXISTS cloud_vod_songs (id VARCHAR(64) PRIMARY KEY, package_id VARCHAR(64) NOT NULL, source_file_id VARCHAR(64) NOT NULL, song_no VARCHAR(64) NOT NULL, song_name VARCHAR(255) NOT NULL, singer_name VARCHAR(255) NULL, song_path VARCHAR(1024) NULL, video_file_name VARCHAR(255) NULL, raw_line TEXT NULL, created_at BIGINT NOT NULL, updated_at BIGINT NOT NULL, UNIQUE KEY uk_cloud_vod_song_package_no (package_id, song_no), KEY idx_cloud_vod_song_source (source_file_id), KEY idx_cloud_vod_song_video_file (video_file_name)) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4",
    ];
    for sql in statements {
        if let Err(e) = sql_query(sql).execute(&mut conn) {
            eprintln!("[db] ensure_vod_update_tables failed: {}", e);
        }
    }
    let alters = [
        "ALTER TABLE vod_update_packages ADD COLUMN package_type VARCHAR(32) NOT NULL DEFAULT 'incremental' AFTER package_name",
        "ALTER TABLE vod_update_packages ADD KEY idx_vod_update_type_status (package_type, status)",
    ];
    for sql in alters {
        if let Err(e) = sql_query(sql).execute(&mut conn) {
            let msg = e.to_string();
            if !msg.contains("Duplicate column name") && !msg.contains("Duplicate key name") {
                eprintln!(
                    "[db] ensure_vod_update_tables alter failed: {}: {}",
                    sql, msg
                );
            }
        }
    }
}

pub fn ensure_app_version_target_columns(pool: &DbPool) {
    let mut conn = pool.get().expect("Failed to get database connection");
    let statements = [
        "ALTER TABLE app_versions ADD COLUMN hardware VARCHAR(32) NOT NULL DEFAULT 'universal' COMMENT '目标硬件签名：universal/hw81/hw82' AFTER version_code",
        "ALTER TABLE app_versions ADD COLUMN signing_sha256 VARCHAR(128) NULL COMMENT '目标APK签名证书SHA256指纹' AFTER hardware",
        "ALTER TABLE app_versions ADD COLUMN target_scope VARCHAR(16) NOT NULL DEFAULT 'all' COMMENT '更新范围：all/agent/group/device' AFTER signing_sha256",
        "ALTER TABLE app_versions ADD COLUMN target_id VARCHAR(64) NULL COMMENT '更新范围目标ID，设备范围也兼容序列号' AFTER target_scope",
        "ALTER TABLE app_versions ADD COLUMN target_ids JSON NULL COMMENT '指定设备ID或序列号列表，兼容旧target_id' AFTER target_id",
        "ALTER TABLE app_versions ADD COLUMN device_model VARCHAR(128) NULL COMMENT '设备型号过滤，空值表示全部型号' AFTER target_id",
        "ALTER TABLE app_versions DROP INDEX version_code",
        "ALTER TABLE app_versions DROP INDEX idx_version_code",
        "ALTER TABLE app_versions ADD KEY idx_version_code (version_code)",
        "ALTER TABLE app_versions ADD UNIQUE KEY uk_app_versions_target_version (hardware, version_code)",
        "ALTER TABLE app_versions ADD KEY idx_app_versions_target_status (status, hardware, version_code)",
        "ALTER TABLE app_versions ADD KEY idx_app_versions_signing (status, signing_sha256, version_code)",
        "ALTER TABLE app_versions ADD KEY idx_app_versions_target (target_scope, target_id, status, version_code)",
        "ALTER TABLE app_versions ADD KEY idx_app_versions_model (device_model, status, version_code)",
    ];
    for sql in statements {
        if let Err(e) = sql_query(sql).execute(&mut conn) {
            let msg = e.to_string();
            if !msg.contains("Duplicate column name")
                && !msg.contains("Duplicate key name")
                && !msg.contains("check that column/key exists")
                && !msg.contains("Can't DROP")
            {
                eprintln!(
                    "[db] ensure_app_version_target_columns failed: {}: {}",
                    sql, msg
                );
            }
        }
    }
}
// token_blacklist、license_issue_records、assign_records 在本模块内定义
// users 和 devices 使用 schema.rs 中的定义（通过各函数内 use crate::schema::... 引入）

table! {
    token_blacklist (jti) {
        jti -> Varchar,
        expires_at -> BigInt,
    }
}

table! {
    license_issue_records (id) {
        id -> Varchar,
        agent_id -> Varchar,
        device_fingerprint -> Varchar,
        device_serial -> Nullable<Varchar>,
        customer_name -> Nullable<Varchar>,
        customer_address -> Nullable<Varchar>,
        customer_contact -> Nullable<Varchar>,
        expiry_time -> Nullable<BigInt>,
        input_channel_count -> Nullable<Integer>,
        modules_json -> Nullable<Varchar>,
        enabled_layers_json -> Nullable<Text>,
        usage_mode -> Nullable<Varchar>,
        arrears_amount -> Nullable<Double>,
        payment_qr_url -> Nullable<Varchar>,
        issue_time -> Nullable<BigInt>,
        created_at -> BigInt,
    }
}

table! {
    assign_records (id) {
        id -> Varchar,
        device_id -> Varchar,
        agent_id -> Varchar,
        assigned_at -> BigInt,
        assigned_by -> Nullable<Varchar>,
    }
}

#[derive(Insertable)]
#[diesel(table_name = crate::db::license_issue_records)]
pub struct NewLicenseIssueRecord<'a> {
    pub id: &'a str,
    pub agent_id: &'a str,
    pub device_fingerprint: &'a str,
    pub device_serial: Option<&'a str>,
    pub customer_name: Option<&'a str>,
    pub customer_address: Option<&'a str>,
    pub customer_contact: Option<&'a str>,
    pub expiry_time: Option<i64>,
    pub input_channel_count: Option<i32>,
    pub modules_json: Option<&'a str>,
    pub enabled_layers_json: Option<&'a str>,
    pub usage_mode: Option<&'a str>,
    pub arrears_amount: Option<f64>,
    pub payment_qr_url: Option<&'a str>,
    pub issue_time: Option<i64>,
    pub created_at: i64,
}

#[derive(Insertable)]
#[diesel(table_name = crate::db::assign_records)]
pub struct NewAssignRecord<'a> {
    pub id: &'a str,
    pub device_id: &'a str,
    pub agent_id: &'a str,
    pub assigned_at: i64,
    pub assigned_by: Option<&'a str>,
}

#[derive(
    Queryable,
    Selectable,
    Insertable,
    AsChangeset,
    QueryableByName,
    Identifiable,
    Clone,
    serde::Serialize,
    serde::Deserialize,
)]
#[diesel(table_name = crate::schema::users)]
pub struct User {
    pub id: String,
    pub username: String,
    pub password_hash: String,
    pub name: Option<String>,
    pub contact: Option<String>,
    pub monthly_quota: Option<i64>,
    pub used_quota: Option<i64>,
    pub allow_remote_access: i8,
    pub parent_agent_id: Option<String>,
    pub role: String,
    pub status: String,
    pub created_at: i64,
    pub updated_at: i64,
}

#[derive(
    Queryable,
    Selectable,
    Insertable,
    AsChangeset,
    QueryableByName,
    Identifiable,
    Clone,
    serde::Serialize,
    serde::Deserialize,
)]
#[diesel(table_name = crate::schema::devices)]
#[diesel(check_for_backend(diesel::mysql::Mysql))]
pub struct Device {
    pub id: String,
    pub serial: String,
    pub fingerprint: String,
    pub model: Option<String>,
    pub source: String,
    pub agent_id: Option<String>,
    pub bound_at: Option<i64>,
    pub remark: Option<String>,
    pub created_at: i64,
    pub updated_at: i64,
    pub mac: Option<String>,
    pub last_seen_at: Option<i64>,
    pub license_start: Option<i64>,
    pub license_expiry: Option<i64>,
    /// active=启用, inactive=禁用（终端首次上报入库为 inactive）
    pub status: String,
    /// 0=离线, 1=在线（心跳时置1，超时未上报置0）
    pub is_online: i8,
    pub lan_ip: Option<String>,
    pub web_port: Option<i32>,
    pub device_name: Option<String>,
    pub remote_port: Option<i32>,
    pub remote_url: Option<String>,
}

impl User {
    pub fn find_by_username(
        conn: &mut DbConnection,
        uname: &str,
    ) -> Result<Option<User>, diesel::result::Error> {
        use crate::schema::users::dsl::*;
        match users.filter(username.eq(uname)).first::<User>(conn) {
            Ok(user) => Ok(Some(user)),
            Err(diesel::result::Error::NotFound) => Ok(None),
            Err(e) => Err(e),
        }
    }

    pub fn find_by_id(
        conn: &mut DbConnection,
        user_id: &str,
    ) -> Result<Option<User>, diesel::result::Error> {
        use crate::schema::users::dsl::*;
        match users.filter(id.eq(user_id)).first::<User>(conn) {
            Ok(user) => Ok(Some(user)),
            Err(diesel::result::Error::NotFound) => Ok(None),
            Err(e) => Err(e),
        }
    }

    /// 返回第一个 role=admin 的用户 id，用于终端新设备入库到管理员名下
    pub fn get_first_admin_id(
        conn: &mut DbConnection,
    ) -> Result<Option<String>, diesel::result::Error> {
        use crate::schema::users::dsl::*;
        use diesel::dsl::sql;
        use diesel::sql_types::Bool;
        let role_cond = sql::<Bool>("LOWER(TRIM(role)) = 'admin'");
        match users.filter(role_cond).select(id).first::<String>(conn) {
            Ok(uid) => Ok(Some(uid)),
            Err(diesel::result::Error::NotFound) => Ok(None),
            Err(e) => Err(e),
        }
    }

    pub fn create(conn: &mut DbConnection, user: &NewUser) -> Result<User, diesel::result::Error> {
        use crate::schema::users::dsl::*;
        diesel::insert_into(users).values(user).execute(conn)?;
        // 返回刚创建的用户
        let new_user = users.order(created_at.desc()).first::<User>(conn)?;
        Ok(new_user)
    }

    pub fn update_status(
        conn: &mut DbConnection,
        uid: &str,
        new_status: &str,
        new_updated_at: i64,
    ) -> Result<User, diesel::result::Error> {
        crate::sessions::revoke_user(conn, uid)?;
        use crate::schema::users::dsl::*;
        diesel::update(users.filter(id.eq(uid)))
            .set((status.eq(new_status), updated_at.eq(new_updated_at)))
            .execute(conn)?;
        users.filter(id.eq(uid)).first(conn)
    }

    pub fn update_password(
        conn: &mut DbConnection,
        uid: &str,
        new_password_hash: &str,
        new_updated_at: i64,
    ) -> Result<User, diesel::result::Error> {
        crate::sessions::revoke_user(conn, uid)?;
        use crate::schema::users::dsl::*;
        diesel::update(users.filter(id.eq(uid)))
            .set((
                password_hash.eq(new_password_hash),
                updated_at.eq(new_updated_at),
            ))
            .execute(conn)?;
        users.filter(id.eq(uid)).first(conn)
    }

    pub fn update_info(
        conn: &mut DbConnection,
        uid: &str,
        new_name: Option<&str>,
        new_contact: Option<&str>,
        new_monthly_quota: Option<i64>,
        new_allow_remote_access: i8,
        new_updated_at: i64,
    ) -> Result<User, diesel::result::Error> {
        use crate::schema::users::dsl::*;
        diesel::update(users.filter(id.eq(uid)))
            .set((
                name.eq(new_name),
                contact.eq(new_contact),
                monthly_quota.eq(new_monthly_quota),
                allow_remote_access.eq(new_allow_remote_access),
                updated_at.eq(new_updated_at),
            ))
            .execute(conn)?;
        users.filter(id.eq(uid)).first(conn)
    }

    /// 分页列出代理商与管理员（role 为 agent 或 admin，不区分大小写、忽略首尾空格），支持按名称或用户名模糊筛选
    pub fn list_agents(
        conn: &mut DbConnection,
        page: i64,
        page_size: i64,
        search: Option<&str>,
    ) -> Result<(Vec<User>, i64), diesel::result::Error> {
        use crate::schema::users::dsl::*;
        use diesel::dsl::{count, sql};
        use diesel::sql_types::Bool;

        let role_cond = sql::<Bool>("LOWER(TRIM(role)) IN ('admin', 'agent')");
        let offset = (page - 1).max(0) * page_size;
        let mut base = users.filter(role_cond).into_boxed();
        if let Some(s) = search {
            if !s.is_empty() {
                let pattern = format!("%{}%", s);
                base = base.filter(username.like(pattern.clone()).or(name.like(pattern)));
            }
        }
        let total: i64 = {
            let mut q = users
                .filter(sql::<Bool>("LOWER(TRIM(role)) IN ('admin', 'agent')"))
                .into_boxed();
            if let Some(s) = search {
                if !s.is_empty() {
                    let pattern = format!("%{}%", s);
                    q = q.filter(username.like(pattern.clone()).or(name.like(pattern)));
                }
            }
            q.select(count(id)).get_result(conn)?
        };
        let list = base
            .order(created_at.desc())
            .limit(page_size)
            .offset(offset)
            .load::<User>(conn)?;
        Ok((list, total))
    }

    /// 删除用户（仅允许删除代理商；删除前会将该代理商名下设备先取消分配）
    pub fn delete_by_id(
        conn: &mut DbConnection,
        user_id: &str,
    ) -> Result<usize, diesel::result::Error> {
        use crate::schema::users::dsl::*;
        conn.transaction(|conn| {
            users
                .find(user_id)
                .select(id)
                .for_update()
                .first::<String>(conn)?;
            diesel::sql_query("DELETE FROM agent_player_license_permissions WHERE agent_id=?")
                .bind::<diesel::sql_types::Text, _>(user_id)
                .execute(conn)?;
            diesel::delete(users.filter(id.eq(user_id))).execute(conn)
        })
    }
}

#[derive(Insertable)]
#[diesel(table_name = crate::schema::users)]
pub struct NewUser {
    pub id: String,
    pub username: String,
    pub password_hash: String,
    pub name: Option<String>,
    pub contact: Option<String>,
    pub monthly_quota: Option<i64>,
    pub allow_remote_access: i8,
    pub parent_agent_id: Option<String>,
    pub role: String,
    pub status: String,
    pub created_at: i64,
    pub updated_at: i64,
}

impl Device {
    pub fn list_by_remote_user_id(
        conn: &mut DbConnection,
        remote_uid: &str,
        page: i64,
        page_size: i64,
        serial_like: Option<&str>,
        fingerprint_exact: Option<&str>,
    ) -> Result<(Vec<Device>, i64), diesel::result::Error> {
        use crate::schema::{devices, remote_account_devices};
        let offset = (page - 1).max(0) * page_size;
        let allowed_device_ids = remote_account_devices::table
            .filter(remote_account_devices::remote_user_id.eq(remote_uid))
            .select(remote_account_devices::device_id)
            .load::<String>(conn)?;
        if allowed_device_ids.is_empty() {
            return Ok((Vec::new(), 0));
        }
        let mut base = devices::table
            .filter(devices::id.eq_any(&allowed_device_ids))
            .into_boxed();
        if let Some(s) = serial_like {
            if !s.is_empty() {
                base = base.filter(devices::serial.like(format!("%{}%", s)));
            }
        }
        if let Some(f) = fingerprint_exact {
            if !f.is_empty() {
                base = base.filter(devices::fingerprint.eq(f));
            }
        }
        let mut list = base
            .order(devices::created_at.desc())
            .load::<Device>(conn)?;
        let total = list.len() as i64;
        list = list
            .into_iter()
            .skip(offset as usize)
            .take(page_size as usize)
            .collect();
        Ok((list, total))
    }

    pub fn find_by_serial(
        conn: &mut DbConnection,
        serial_val: &str,
    ) -> Result<Option<Device>, diesel::result::Error> {
        use crate::schema::devices::dsl::*;
        match devices.filter(serial.eq(serial_val)).first::<Device>(conn) {
            Ok(device) => Ok(Some(device)),
            Err(diesel::result::Error::NotFound) => Ok(None),
            Err(e) => Err(e),
        }
    }

    pub fn find_by_fingerprint(
        conn: &mut DbConnection,
        fp: &str,
    ) -> Result<Option<Device>, diesel::result::Error> {
        use crate::schema::devices::dsl::*;
        match devices.filter(fingerprint.eq(fp)).first::<Device>(conn) {
            Ok(device) => Ok(Some(device)),
            Err(diesel::result::Error::NotFound) => Ok(None),
            Err(e) => Err(e),
        }
    }

    pub fn find_by_agent_id(
        conn: &mut DbConnection,
        aid: &str,
    ) -> Result<Vec<Device>, diesel::result::Error> {
        use crate::schema::devices::dsl::*;
        devices.filter(agent_id.eq(aid)).load::<Device>(conn)
    }

    /// 代理商名下设备列表：分页，可选 serial 模糊、fingerprint 精确
    pub fn list_by_agent_id(
        conn: &mut DbConnection,
        aid: &str,
        page: i64,
        page_size: i64,
        serial_like: Option<&str>,
        fingerprint_exact: Option<&str>,
    ) -> Result<(Vec<Device>, i64), diesel::result::Error> {
        use crate::schema::devices::dsl::*;
        use diesel::dsl::count;
        let offset = (page - 1).max(0) * page_size;
        let mut base = devices.filter(agent_id.eq(aid)).into_boxed();
        if let Some(s) = serial_like {
            if !s.is_empty() {
                base = base.filter(serial.like(format!("%{}%", s)));
            }
        }
        if let Some(f) = fingerprint_exact {
            if !f.is_empty() {
                base = base.filter(fingerprint.eq(f));
            }
        }
        let total: i64 = {
            let mut q = devices.filter(agent_id.eq(aid)).into_boxed();
            if let Some(s) = serial_like {
                if !s.is_empty() {
                    q = q.filter(serial.like(format!("%{}%", s)));
                }
            }
            if let Some(f) = fingerprint_exact {
                if !f.is_empty() {
                    q = q.filter(fingerprint.eq(f));
                }
            }
            q.select(count(id)).get_result(conn)?
        };
        let list = base
            .order(created_at.desc())
            .limit(page_size)
            .offset(offset)
            .load::<Device>(conn)?;
        Ok((list, total))
    }

    pub fn find_unassigned(conn: &mut DbConnection) -> Result<Vec<Device>, diesel::result::Error> {
        use crate::schema::devices::dsl::*;
        devices.filter(agent_id.is_null()).load::<Device>(conn)
    }

    pub fn create(
        conn: &mut DbConnection,
        device: &NewDevice,
    ) -> Result<Device, diesel::result::Error> {
        use crate::schema::devices::dsl::*;
        diesel::insert_into(devices).values(device).execute(conn)?;
        // 返回刚创建的设备
        let new_device = devices.order(created_at.desc()).first::<Device>(conn)?;
        Ok(new_device)
    }

    pub fn assign_to_agent(
        conn: &mut DbConnection,
        device_id: &str,
        aid: &str,
        bound_at_ts: i64,
    ) -> Result<Device, diesel::result::Error> {
        use crate::schema::devices::dsl::*;
        diesel::update(devices.filter(id.eq(device_id)))
            .set((
                agent_id.eq(aid),
                bound_at.eq(bound_at_ts),
                updated_at.eq(bound_at_ts),
                status.eq("active"),
            ))
            .execute(conn)?;
        devices.filter(id.eq(device_id)).first(conn)
    }

    pub fn unassign(
        conn: &mut DbConnection,
        device_id: &str,
        new_updated_at: i64,
    ) -> Result<Device, diesel::result::Error> {
        use crate::schema::devices::dsl::*;
        diesel::update(devices.filter(id.eq(device_id)))
            .set((
                agent_id.eq::<Option<String>>(None),
                bound_at.eq::<Option<i64>>(None),
                updated_at.eq(new_updated_at),
                status.eq("inactive"),
            ))
            .execute(conn)?;
        devices.filter(id.eq(device_id)).first(conn)
    }

    pub fn find_by_id(
        conn: &mut DbConnection,
        device_id: &str,
    ) -> Result<Option<Device>, diesel::result::Error> {
        use crate::schema::devices::dsl::*;
        match devices.filter(id.eq(device_id)).first::<Device>(conn) {
            Ok(d) => Ok(Some(d)),
            Err(diesel::result::Error::NotFound) => Ok(None),
            Err(e) => Err(e),
        }
    }

    /// 更新设备备注、状态及授权日期
    pub fn update_device_info(
        conn: &mut DbConnection,
        device_id: &str,
        new_remark: Option<&str>,
        new_status: Option<&str>,
        new_license_start: Option<i64>,
        new_license_expiry: Option<i64>,
        new_updated_at: i64,
    ) -> Result<(), diesel::result::Error> {
        use crate::schema::devices::dsl::*;

        if let Some(r) = new_remark {
            diesel::update(devices.filter(id.eq(device_id)))
                .set((remark.eq(r), updated_at.eq(new_updated_at)))
                .execute(conn)?;
        }
        if let Some(s) = new_status {
            diesel::update(devices.filter(id.eq(device_id)))
                .set((status.eq(s), updated_at.eq(new_updated_at)))
                .execute(conn)?;
        }
        if let Some(ls) = new_license_start {
            diesel::update(devices.filter(id.eq(device_id)))
                .set((license_start.eq(ls), updated_at.eq(new_updated_at)))
                .execute(conn)?;
        }
        if let Some(le) = new_license_expiry {
            diesel::update(devices.filter(id.eq(device_id)))
                .set((license_expiry.eq(le), updated_at.eq(new_updated_at)))
                .execute(conn)?;
        }
        Ok(())
    }

    /// 删除设备
    pub fn delete_by_id(
        conn: &mut DbConnection,
        device_id: &str,
    ) -> Result<usize, diesel::result::Error> {
        use crate::schema::devices::dsl::*;
        diesel::delete(devices.filter(id.eq(device_id))).execute(conn)
    }

    /// 将指定代理商名下所有设备取消分配
    pub fn unassign_all_by_agent_id(
        conn: &mut DbConnection,
        aid: &str,
        new_updated_at: i64,
    ) -> Result<usize, diesel::result::Error> {
        use crate::schema::devices::dsl::*;
        diesel::update(devices.filter(agent_id.eq(aid)))
            .set((
                agent_id.eq::<Option<String>>(None),
                bound_at.eq::<Option<i64>>(None),
                updated_at.eq(new_updated_at),
                status.eq("inactive"),
            ))
            .execute(conn)
    }

    /// 更新设备信息（终端上报去重时用）
    pub fn update_info(
        conn: &mut DbConnection,
        device_id: &str,
        new_serial: &str,
        new_model: Option<&str>,
        new_updated_at: i64,
    ) -> Result<Device, diesel::result::Error> {
        use crate::schema::devices::dsl::*;
        diesel::update(devices.filter(id.eq(device_id)))
            .set((
                serial.eq(new_serial),
                model.eq(new_model),
                updated_at.eq(new_updated_at),
            ))
            .execute(conn)?;
        devices.filter(id.eq(device_id)).first(conn)
    }

    /// 终端心跳/状态上报：更新设备身份和在线状态。授权字段由本地授权同步表维护，避免覆盖云端签发值。
    pub fn update_heartbeat(
        conn: &mut DbConnection,
        device_id: &str,
        new_serial: &str,
        new_model: Option<&str>,
        new_mac: Option<&str>,
        seen_at: i64,
    ) -> Result<Device, diesel::result::Error> {
        use crate::schema::devices::dsl::*;
        diesel::update(devices.filter(id.eq(device_id)))
            .set((
                serial.eq(new_serial),
                model.eq(new_model),
                mac.eq(new_mac),
                last_seen_at.eq(seen_at),
                updated_at.eq(seen_at),
                is_online.eq(1i8),
            ))
            .execute(conn)?;
        devices.filter(id.eq(device_id)).first(conn)
    }

    pub fn update_report_address(
        conn: &mut DbConnection,
        device_id: &str,
        reported_lan_ip: Option<&str>,
        reported_web_port: Option<i32>,
        reported_device_name: Option<&str>,
        seen_at: i64,
    ) -> Result<Device, diesel::result::Error> {
        use crate::schema::devices::dsl::*;
        diesel::update(devices.filter(id.eq(device_id)))
            .set((
                lan_ip.eq(reported_lan_ip),
                web_port.eq(reported_web_port),
                device_name.eq(reported_device_name),
                last_seen_at.eq(seen_at),
                updated_at.eq(seen_at),
                is_online.eq(1i8),
            ))
            .execute(conn)?;
        devices.filter(id.eq(device_id)).first(conn)
    }

    pub fn ensure_remote_access(
        conn: &mut DbConnection,
        device: &Device,
        seen_at: i64,
    ) -> Result<Device, diesel::result::Error> {
        use crate::schema::devices::dsl::*;
        if device.remote_port.is_some()
            && device
                .remote_url
                .as_ref()
                .map(|s| !s.trim().is_empty())
                .unwrap_or(false)
        {
            return Ok(device.clone());
        }
        let start_port = env::var("FRP_REMOTE_PORT_START")
            .ok()
            .and_then(|s| s.parse::<i32>().ok())
            .unwrap_or(18080);
        let end_port = env::var("FRP_REMOTE_PORT_END")
            .ok()
            .and_then(|s| s.parse::<i32>().ok())
            .unwrap_or(18199);
        if start_port > end_port {
            eprintln!(
                "[db] invalid FRP remote port range: {}-{}",
                start_port, end_port
            );
            return Ok(device.clone());
        }
        let used_ports = devices
            .filter(remote_port.is_not_null())
            .select(remote_port)
            .load::<Option<i32>>(conn)?;
        let selected_port = match (start_port..=end_port)
            .find(|p| !used_ports.iter().any(|used| used == &Some(*p)))
        {
            Some(p) => p,
            None => {
                eprintln!(
                    "[db] no free FRP remote port in range {}-{}",
                    start_port, end_port
                );
                return Ok(device.clone());
            }
        };
        let base_url = env::var("FRP_PUBLIC_BASE_URL")
            .unwrap_or_else(|_| "http://60.205.127.117".to_string())
            .trim_end_matches('/')
            .to_string();
        let url = format!("{}:{}", base_url, selected_port);
        diesel::update(devices.filter(id.eq(&device.id)))
            .set((
                remote_port.eq(selected_port),
                remote_url.eq(url),
                updated_at.eq(seen_at),
            ))
            .execute(conn)?;
        devices.filter(id.eq(&device.id)).first(conn)
    }

    /// 将 last_seen_at 早于 threshold_ts 的设备置为离线（管理员列表查询前调用）
    pub fn set_offline_stale(
        conn: &mut DbConnection,
        threshold_ts: i64,
    ) -> Result<usize, diesel::result::Error> {
        use crate::schema::devices::dsl::*;
        diesel::update(
            devices
                .filter(last_seen_at.lt(threshold_ts))
                .filter(is_online.eq(1i8)),
        )
        .set(is_online.eq(0i8))
        .execute(conn)
    }

    /// 管理员设备列表：分页，可选 agent_id（空字符串=仅未下发）、serial 模糊、fingerprint 精确
    pub fn list_devices(
        conn: &mut DbConnection,
        page: i64,
        page_size: i64,
        agent_id_filter: Option<String>,
        serial_like: Option<&str>,
        fingerprint_exact: Option<&str>,
    ) -> Result<(Vec<Device>, i64), diesel::result::Error> {
        use crate::schema::devices::dsl::*;
        use diesel::dsl::count;

        let offset = (page - 1).max(0) * page_size;
        let mut base = devices.into_boxed();
        if let Some(ref af) = agent_id_filter {
            if af.is_empty() {
                base = base.filter(agent_id.is_null());
            } else {
                base = base.filter(agent_id.eq(af));
            }
        }
        if let Some(s) = serial_like {
            if !s.is_empty() {
                base = base.filter(serial.like(format!("%{}%", s)));
            }
        }
        if let Some(f) = fingerprint_exact {
            if !f.is_empty() {
                base = base.filter(fingerprint.eq(f));
            }
        }
        let total: i64 = {
            let mut q = devices.into_boxed();
            if let Some(ref af) = agent_id_filter {
                if af.is_empty() {
                    q = q.filter(agent_id.is_null());
                } else {
                    q = q.filter(agent_id.eq(af));
                }
            }
            if let Some(s) = serial_like {
                if !s.is_empty() {
                    q = q.filter(serial.like(format!("%{}%", s)));
                }
            }
            if let Some(f) = fingerprint_exact {
                if !f.is_empty() {
                    q = q.filter(fingerprint.eq(f));
                }
            }
            q.select(count(id)).get_result(conn)?
        };
        let list = base
            .order(created_at.desc())
            .limit(page_size)
            .offset(offset)
            .load::<Device>(conn)?;
        Ok((list, total))
    }
}

#[derive(Insertable)]
#[diesel(table_name = crate::schema::devices)]
pub struct NewDevice {
    pub id: String,
    pub serial: String,
    pub fingerprint: String,
    pub model: Option<String>,
    pub source: String,
    pub agent_id: Option<String>,
    pub bound_at: Option<i64>,
    pub remark: Option<String>,
    pub created_at: i64,
    pub updated_at: i64,
    pub mac: Option<String>,
    pub last_seen_at: Option<i64>,
    pub license_start: Option<i64>,
    pub license_expiry: Option<i64>,
    pub status: String,
    pub is_online: i8,
    pub lan_ip: Option<String>,
    pub web_port: Option<i32>,
    pub device_name: Option<String>,
    pub remote_port: Option<i32>,
    pub remote_url: Option<String>,
}

// ---------- Token 黑名单 ----------
#[derive(Queryable)]
pub struct TokenBlacklistRow {
    pub jti: String,
    pub expires_at: i64,
}

#[derive(Queryable)]
pub struct LicenseIssueRecordRow {
    pub id: String,
    pub agent_id: String,
    pub device_fingerprint: String,
    pub device_serial: Option<String>,
    pub customer_name: Option<String>,
    pub customer_address: Option<String>,
    pub customer_contact: Option<String>,
    pub expiry_time: Option<i64>,
    pub input_channel_count: Option<i32>,
    pub modules_json: Option<String>,
    pub enabled_layers_json: Option<String>,
    pub usage_mode: Option<String>,
    pub arrears_amount: Option<f64>,
    pub payment_qr_url: Option<String>,
    pub issue_time: Option<i64>,
    pub created_at: i64,
}

#[derive(Queryable)]
pub struct AssignRecordRow {
    pub id: String,
    pub device_id: String,
    pub agent_id: String,
    pub assigned_at: i64,
    pub assigned_by: Option<String>,
}

/// 转义 SQL 字符串中的单引号
pub fn escape_sql_string(s: &str) -> String {
    s.replace('\\', "\\\\").replace('\'', "''")
}

// ---------- Token 黑名单 ----------
pub fn token_blacklist_contains(
    conn: &mut DbConnection,
    jti_val: &str,
) -> Result<bool, diesel::result::Error> {
    use crate::db::token_blacklist::dsl::{jti, token_blacklist};
    use diesel::dsl::count;
    let n: i64 = token_blacklist
        .filter(jti.eq(jti_val))
        .select(count(jti))
        .first(conn)?;
    Ok(n > 0)
}

// ---------- 签发记录 ----------
pub fn license_issue_record_insert(
    conn: &mut DbConnection,
    id: &str,
    agent_id: &str,
    device_fingerprint: &str,
    device_serial: Option<&str>,
    customer_name: Option<&str>,
    customer_address: Option<&str>,
    customer_contact: Option<&str>,
    expiry_time: Option<i64>,
    input_channel_count: Option<i32>,
    modules_json: Option<&str>,
    enabled_layers_json: Option<&str>,
    usage_mode: Option<&str>,
    arrears_amount: Option<f64>,
    payment_qr_url: Option<&str>,
    issue_time: Option<i64>,
    created_at: i64,
) -> Result<(), diesel::result::Error> {
    use crate::db::license_issue_records::dsl::license_issue_records;
    diesel::insert_into(license_issue_records)
        .values(NewLicenseIssueRecord {
            id,
            agent_id,
            device_fingerprint,
            device_serial,
            customer_name,
            customer_address,
            customer_contact,
            expiry_time,
            input_channel_count,
            modules_json,
            enabled_layers_json,
            usage_mode,
            arrears_amount,
            payment_qr_url,
            issue_time,
            created_at,
        })
        .execute(conn)?;
    Ok(())
}

pub fn license_issue_record_latest_by_device(
    conn: &mut DbConnection,
    agent_id_val: &str,
    device_fingerprint_val: &str,
) -> Result<Option<LicenseIssueRecordRow>, diesel::result::Error> {
    use crate::db::license_issue_records::dsl::{
        agent_id, created_at, device_fingerprint, license_issue_records,
    };
    license_issue_records
        .filter(agent_id.eq(agent_id_val))
        .filter(device_fingerprint.eq(device_fingerprint_val))
        .order(created_at.desc())
        .first::<LicenseIssueRecordRow>(conn)
        .optional()
}

// ---------- 下发记录 ----------
pub fn assign_record_insert(
    conn: &mut DbConnection,
    id: &str,
    device_id: &str,
    agent_id: &str,
    assigned_at: i64,
    assigned_by: Option<&str>,
) -> Result<(), diesel::result::Error> {
    use crate::db::assign_records::dsl::assign_records;
    diesel::insert_into(assign_records)
        .values(NewAssignRecord {
            id,
            device_id,
            agent_id,
            assigned_at,
            assigned_by,
        })
        .execute(conn)?;
    Ok(())
}

// ---------- 备份导出：生成完整 SQL 文本 ----------
pub fn export_license_sql(conn: &mut DbConnection) -> Result<String, diesel::result::Error> {
    use crate::db::assign_records::dsl::assign_records;
    use crate::db::license_issue_records::dsl::license_issue_records;
    use crate::db::token_blacklist::dsl::token_blacklist;
    use crate::schema::devices::dsl::devices;
    use crate::schema::users::dsl::users;

    let mut out = String::new();
    let player_permissions = crate::agent_player_permissions::export(conn)?;
    out.push_str("-- License 库备份\n");
    out.push_str("-- 生成时间: ");
    out.push_str(&chrono::Utc::now().format("%Y-%m-%d %H:%M:%S").to_string());
    out.push_str(" UTC\n\nUSE license;\n\n");
    out.push_str("SET FOREIGN_KEY_CHECKS=0;\n");
    out.push_str("TRUNCATE TABLE remote_account_devices;\n");
    out.push_str("TRUNCATE TABLE assign_records;\n");
    out.push_str("TRUNCATE TABLE license_issue_records;\n");
    out.push_str("TRUNCATE TABLE player_license_records;\n");
    out.push_str("TRUNCATE TABLE player_license_sync_records;\n");
    out.push_str("TRUNCATE TABLE token_blacklist;\n");
    out.push_str("TRUNCATE TABLE devices;\n");
    out.push_str("TRUNCATE TABLE users;\n");
    out.push_str("SET FOREIGN_KEY_CHECKS=1;\n\n");
    out.push_str(&player_permissions);

    let users_list: Vec<User> = users.load(conn)?;
    for u in &users_list {
        out.push_str(&format!(
            "INSERT INTO users (id,username,password_hash,name,contact,monthly_quota,used_quota,allow_remote_access,parent_agent_id,role,status,created_at,updated_at) VALUES ('{}','{}','{}','{}','{}',{},{},{},{},'{}','{}',{},{});\n",
            escape_sql_string(&u.id),
            escape_sql_string(&u.username),
            escape_sql_string(&u.password_hash),
            u.name.as_ref().map(|s| escape_sql_string(s)).unwrap_or_default(),
            u.contact.as_ref().map(|s| escape_sql_string(s)).unwrap_or_default(),
            u.monthly_quota.map(|n| n.to_string()).unwrap_or_else(|| "NULL".to_string()),
            u.used_quota.map(|n| n.to_string()).unwrap_or_else(|| "NULL".to_string()),
            u.allow_remote_access,
            u.parent_agent_id.as_ref().map(|s| format!("'{}'", escape_sql_string(s))).unwrap_or_else(|| "NULL".to_string()),
            escape_sql_string(&u.role),
            escape_sql_string(&u.status),
            u.created_at,
            u.updated_at,
        ));
    }

    let devices_list: Vec<Device> = devices.load(conn)?;
    for d in &devices_list {
        out.push_str(&format!(
            "INSERT INTO devices (id,serial,fingerprint,model,source,agent_id,bound_at,remark,created_at,updated_at,mac,last_seen_at,license_start,license_expiry,status,is_online,lan_ip,web_port,device_name,remote_port,remote_url) VALUES ('{}','{}','{}',{},'{}',{},{},{},{},{},{},{},{},{},'{}',{},{},{},{},{},{});\n",
            escape_sql_string(&d.id),
            escape_sql_string(&d.serial),
            escape_sql_string(&d.fingerprint),
            d.model.as_ref().map(|s| format!("'{}'", escape_sql_string(s))).unwrap_or_else(|| "NULL".to_string()),
            escape_sql_string(&d.source),
            d.agent_id.as_ref().map(|s| format!("'{}'", escape_sql_string(s))).unwrap_or_else(|| "NULL".to_string()),
            d.bound_at.map(|n| n.to_string()).unwrap_or_else(|| "NULL".to_string()),
            d.remark.as_ref().map(|s| format!("'{}'", escape_sql_string(s))).unwrap_or_else(|| "NULL".to_string()),
            d.created_at,
            d.updated_at,
            d.mac.as_ref().map(|s| format!("'{}'", escape_sql_string(s))).unwrap_or_else(|| "NULL".to_string()),
            d.last_seen_at.map(|n| n.to_string()).unwrap_or_else(|| "NULL".to_string()),
            d.license_start.map(|n| n.to_string()).unwrap_or_else(|| "NULL".to_string()),
            d.license_expiry.map(|n| n.to_string()).unwrap_or_else(|| "NULL".to_string()),
            escape_sql_string(&d.status),
            d.is_online,
            d.lan_ip.as_ref().map(|s| format!("'{}'", escape_sql_string(s))).unwrap_or_else(|| "NULL".to_string()),
            d.web_port.map(|n| n.to_string()).unwrap_or_else(|| "NULL".to_string()),
            d.device_name.as_ref().map(|s| format!("'{}'", escape_sql_string(s))).unwrap_or_else(|| "NULL".to_string()),
            d.remote_port.map(|n| n.to_string()).unwrap_or_else(|| "NULL".to_string()),
            d.remote_url.as_ref().map(|s| format!("'{}'", escape_sql_string(s))).unwrap_or_else(|| "NULL".to_string()),
        ));
    }

    #[derive(QueryableByName)]
    struct RemoteBinding {
        #[diesel(sql_type=diesel::sql_types::Text)]
        id: String,
        #[diesel(sql_type=diesel::sql_types::Text)]
        remote_user_id: String,
        #[diesel(sql_type=diesel::sql_types::Text)]
        device_id: String,
        #[diesel(sql_type=diesel::sql_types::BigInt)]
        created_at: i64,
    }
    for r in diesel::sql_query(
        "SELECT id,remote_user_id,device_id,created_at FROM remote_account_devices",
    )
    .load::<RemoteBinding>(conn)?
    {
        out.push_str(&format!("INSERT INTO remote_account_devices (id,remote_user_id,device_id,created_at) VALUES ('{}','{}','{}',{});\n",
            escape_sql_string(&r.id), escape_sql_string(&r.remote_user_id), escape_sql_string(&r.device_id), r.created_at));
    }
    let tbl_list: Vec<TokenBlacklistRow> = token_blacklist.load(conn)?;
    for r in &tbl_list {
        out.push_str(&format!(
            "INSERT INTO token_blacklist (jti,expires_at) VALUES ('{}',{});\n",
            escape_sql_string(&r.jti),
            r.expires_at,
        ));
    }

    let lir_list: Vec<LicenseIssueRecordRow> = license_issue_records.load(conn)?;
    for r in &lir_list {
        out.push_str(&format!(
            "INSERT INTO license_issue_records (id,agent_id,device_fingerprint,device_serial,customer_name,customer_address,customer_contact,expiry_time,input_channel_count,modules_json,enabled_layers_json,usage_mode,arrears_amount,payment_qr_url,issue_time,created_at) VALUES ('{}','{}','{}',{},{},{},{},{},{},{},{},{},{},{},{},{});\n",
            escape_sql_string(&r.id),
            escape_sql_string(&r.agent_id),
            escape_sql_string(&r.device_fingerprint),
            r.device_serial.as_ref().map(|s| format!("'{}'", escape_sql_string(s))).unwrap_or_else(|| "NULL".to_string()),
            r.customer_name.as_ref().map(|s| format!("'{}'", escape_sql_string(s))).unwrap_or_else(|| "NULL".to_string()),
            r.customer_address.as_ref().map(|s| format!("'{}'", escape_sql_string(s))).unwrap_or_else(|| "NULL".to_string()),
            r.customer_contact.as_ref().map(|s| format!("'{}'", escape_sql_string(s))).unwrap_or_else(|| "NULL".to_string()),
            r.expiry_time.map(|n| n.to_string()).unwrap_or_else(|| "NULL".to_string()),
            r.input_channel_count.map(|n| n.to_string()).unwrap_or_else(|| "NULL".to_string()),
            r.modules_json.as_ref().map(|s| format!("'{}'", escape_sql_string(s))).unwrap_or_else(|| "NULL".to_string()),
            r.enabled_layers_json.as_ref().map(|s| format!("'{}'", escape_sql_string(s))).unwrap_or_else(|| "NULL".to_string()),
            r.usage_mode.as_ref().map(|s| format!("'{}'", escape_sql_string(s))).unwrap_or_else(|| "NULL".to_string()),
            r.arrears_amount.map(|n| n.to_string()).unwrap_or_else(|| "NULL".to_string()),
            r.payment_qr_url.as_ref().map(|s| format!("'{}'", escape_sql_string(s))).unwrap_or_else(|| "NULL".to_string()),
            r.issue_time.map(|n| n.to_string()).unwrap_or_else(|| "NULL".to_string()),
            r.created_at,
        ));
    }

    #[derive(QueryableByName)]
    struct PlayerLicenseBackupRow {
        #[diesel(sql_type=diesel::sql_types::BigInt)]
        seq: i64,
        #[diesel(sql_type=diesel::sql_types::Text)]
        license_id: String,
        #[diesel(sql_type=diesel::sql_types::Text)]
        request_id: String,
        #[diesel(sql_type=diesel::sql_types::Text)]
        device_fingerprint: String,
        #[diesel(sql_type=diesel::sql_types::Text)]
        input_json: String,
        #[diesel(sql_type=diesel::sql_types::Text)]
        content: String,
        #[diesel(sql_type=diesel::sql_types::Text)]
        created_by: String,
        #[diesel(sql_type=diesel::sql_types::BigInt)]
        created_at: i64,
    }
    let player_list = diesel::sql_query(
        "SELECT seq,license_id,request_id,device_fingerprint,input_json,content,created_by,created_at FROM player_license_records ORDER BY seq",
    ).load::<PlayerLicenseBackupRow>(conn)?;
    for r in &player_list {
        out.push_str(&format!(
            "INSERT INTO player_license_records (seq,license_id,request_id,device_fingerprint,input_json,content,created_by,created_at) VALUES ({},'{}','{}','{}','{}','{}','{}',{});\n",
            r.seq,
            escape_sql_string(&r.license_id),
            escape_sql_string(&r.request_id),
            escape_sql_string(&r.device_fingerprint),
            escape_sql_string(&r.input_json),
            escape_sql_string(&r.content),
            escape_sql_string(&r.created_by),
            r.created_at,
        ));
    }

    #[derive(QueryableByName)]
    struct PlayerLicenseSyncBackupRow {
        #[diesel(sql_type=diesel::sql_types::Text)]
        device_fingerprint: String,
        #[diesel(sql_type=diesel::sql_types::Text)]
        content: String,
        #[diesel(sql_type=diesel::sql_types::BigInt)]
        updated_at: i64,
    }
    let snapshots = diesel::sql_query("SELECT device_fingerprint,content,updated_at FROM player_license_sync_records ORDER BY device_fingerprint")
        .load::<PlayerLicenseSyncBackupRow>(conn)?;
    for snapshot in snapshots {
        out.push_str(&format!(
            "INSERT INTO player_license_sync_records (device_fingerprint,content,updated_at) VALUES ('{}','{}',{});\n",
            escape_sql_string(&snapshot.device_fingerprint),
            escape_sql_string(&snapshot.content),
            snapshot.updated_at,
        ));
    }

    let ar_list: Vec<AssignRecordRow> = assign_records.load(conn)?;
    for r in &ar_list {
        out.push_str(&format!(
            "INSERT INTO assign_records (id,device_id,agent_id,assigned_at,assigned_by) VALUES ('{}','{}','{}',{},{});\n",
            escape_sql_string(&r.id),
            escape_sql_string(&r.device_id),
            escape_sql_string(&r.agent_id),
            r.assigned_at,
            r.assigned_by.as_ref().map(|s| format!("'{}'", escape_sql_string(s))).unwrap_or_else(|| "NULL".to_string()),
        ));
    }

    Ok(out)
}

/// Restore application data using a validated, transactional plan.
pub fn run_license_restore_sql(conn: &mut DbConnection, sql: &str) -> Result<(), String> {
    crate::restore::execute(conn, sql)
}
