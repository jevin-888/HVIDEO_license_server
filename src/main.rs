mod account_security;
mod admin_ui;
mod agent_player_permissions;
mod apk_manifest;
mod cloud_license;
mod download_statistics;
mod h265_software;
mod player_licenses;
mod matrix_node_licenses;
mod server_license_issuer;
mod server_licenses;
mod server_player_license;
mod server_updates;
use actix_web::{middleware::Logger, web, App, HttpServer};
use std::env;
mod auth;
mod backups;
mod browser_assets;
mod db;
mod downloads;
mod handlers; // 包含素材管理系统和旧授权系统handlers
mod maintenance;
mod models;
mod restore;
mod retirement_numbers;
pub mod schema;
mod security;
mod services;
mod sessions;
mod uploads;
mod vod_uploads;
mod vod_audience;

#[actix_web::main]
async fn main() -> std::io::Result<()> {
    dotenv::dotenv().ok();
    env_logger::init();
    crate::auth::secret().map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidInput, e))?;

    // 从环境变量获取配置
    let _database_url = env::var("DATABASE_URL").expect("DATABASE_URL must be set");
    let server_port = env::var("SERVER_PORT")
        .unwrap_or_else(|_| "8080".to_string())
        .parse::<u16>()
        .expect("SERVER_PORT must be a valid number");

    let pool = db::establish_connection();
    account_security::migrate(&mut pool.get().expect("database connection"))
        .map_err(|e| std::io::Error::other(e.to_string()))?;
    agent_player_permissions::migrate(&mut pool.get().expect("database connection"))
        .map_err(|e| std::io::Error::other(e.to_string()))?;
    vod_uploads::migrate(&mut pool.get().expect("database connection"))
        .map_err(|e| std::io::Error::other(e.to_string()))?;
    backups::migrate(&mut pool.get().expect("database connection"))
        .map_err(|e| std::io::Error::other(e.to_string()))?;
    sessions::migrate(&mut pool.get().expect("database connection"))
        .map_err(|e| std::io::Error::other(e.to_string()))?;
    server_licenses::migrate(&mut pool.get().expect("database connection"))
        .map_err(|e| std::io::Error::other(e.to_string()))?;
    player_licenses::migrate(&mut pool.get().expect("database connection"))
        .map_err(|e| std::io::Error::other(e.to_string()))?;
    matrix_node_licenses::migrate(&mut pool.get().expect("database connection"))
        .map_err(|e| std::io::Error::other(e.to_string()))?;
    server_updates::migrate(&mut pool.get().expect("database connection"))
        .map_err(|e| std::io::Error::other(e.to_string()))?;
    h265_software::migrate(&mut pool.get().expect("database connection"))
        .map_err(|e| std::io::Error::other(e.to_string()))?;
    db::ensure_device_report_columns(&pool);
    db::ensure_user_remote_access_column(&pool);
    db::ensure_remote_account_columns(&pool);
    db::ensure_license_issue_record_columns(&pool);
    db::ensure_vod_update_tables(&pool);
    vod_audience::migrate(&mut pool.get().expect("database connection"))
        .map_err(|e| std::io::Error::other(e.to_string()))?;
    db::ensure_app_version_target_columns(&pool);

    let storage = services::LocalStorage::load().map_err(std::io::Error::other)?;
    maintenance::migrate(&mut pool.get().expect("database connection"))
        .map_err(|e| std::io::Error::other(e.to_string()))?;
    maintenance::spawn(pool.clone());
    let isolate_browser = browser_assets::supports_isolation(&storage.base_url);
    println!("Starting server at http://0.0.0.0:{}", server_port);

    HttpServer::new(move || {
        let json_cfg = web::JsonConfig::default().error_handler(|err, _req| {
            let msg = format!("JSON解析错误: {}", err);
            actix_web::error::InternalError::from_response(
                err,
                actix_web::HttpResponse::BadRequest().json(serde_json::json!({
                    "code": 400,
                    "message": msg
                })),
            )
            .into()
        });
        App::new()
            .configure(vod_uploads::configure)
            .configure(backups::configure)
            .configure(browser_assets::configure)
            .app_data(web::Data::new(pool.clone()))
            .app_data(web::Data::new(storage.clone()))
            .app_data(json_cfg)
            .app_data(web::PayloadConfig::new(10 * 1024 * 1024))
            .wrap(actix_web::middleware::from_fn(security::guard))
            .wrap(Logger::default())
            .wrap(actix_web::middleware::Condition::new(
                isolate_browser,
                actix_web::middleware::DefaultHeaders::new()
                    .add(("Cross-Origin-Opener-Policy", "same-origin"))
                    .add(("Cross-Origin-Embedder-Policy", "require-corp")),
            ))
            .route("/h265", web::get().to(h265_software::page))
            .route("/api/h265/resolve", web::post().to(h265_software::resolve))
            .route("/api/h265/releases", web::get().to(h265_software::releases))
            .route(
                "/api/h265/releases/{id}/download",
                web::get().to(h265_software::download),
            )
            .route(
                "/api/admin/h265/clients",
                web::get().to(h265_software::clients),
            )
            .route(
                "/api/admin/h265/clients/{machine}",
                web::put().to(h265_software::grant),
            )
            .route(
                "/api/admin/h265/releases",
                web::get().to(h265_software::admin_releases),
            )
            .route(
                "/api/admin/h265/releases",
                web::post().to(h265_software::upload),
            )
            .route(
                "/api/admin/h265/releases/{id}",
                web::put().to(h265_software::publish),
            )
            .route("/server-updates", web::get().to(server_updates::page))
            .route(
                "/api/server-update-records/report",
                web::post().to(server_updates::report),
            )
            .route(
                "/api/server-update-records/sync-deletions",
                web::post().to(server_updates::sync_deletions),
            )
            .route(
                "/api/admin/server-update-records",
                web::get().to(server_updates::list),
            )
            .route(
                "/api/admin/server-update-records/delete-failed",
                web::post().to(server_updates::delete_failed),
            )
            .route(
                "/api/admin/server-update-records/{machine}/{id}",
                web::delete().to(server_updates::delete),
            )
            .route("/server-licenses", web::get().to(server_licenses::page))
            .route(
                "/api/admin/server-licenses",
                web::get().to(server_licenses::list),
            )
            .route(
                "/api/admin/server-registrations",
                web::get().to(server_licenses::registrations),
            )
            .route(
                "/api/admin/server-licenses",
                web::post().to(server_licenses::issue),
            )
            .route(
                "/api/admin/server-licenses/{id}/file",
                web::get().to(server_licenses::download),
            )
            .route(
                "/api/server-license/resolve",
                web::post().to(server_licenses::resolve),
            )
            .route("/player-licenses", web::get().to(player_licenses::page))
            .route(
                "/api/admin/player-licenses",
                web::get().to(player_licenses::list),
            )
            .route(
                "/api/admin/player-licenses",
                web::post().to(player_licenses::issue),
            )
            .route(
                "/api/admin/player-licenses/{id}/file",
                web::get().to(player_licenses::download),
            )
            .route(
                "/api/player-license/resolve",
                web::get().to(player_licenses::resolve),
            )
            .route("/api/matrix-node-license/resolve", web::post().to(matrix_node_licenses::resolve))
            .route("/api/admin/matrix-node-licenses", web::get().to(matrix_node_licenses::list))
            .route("/api/admin/matrix-node-licenses", web::post().to(matrix_node_licenses::issue))
            // 旧路由(授权系统) - 已从handlers/legacy_handlers.rs恢复
            .route(
                "/health",
                web::get().to(handlers::legacy_handlers::health_check),
            )
            .route(
                "/favicon.ico",
                web::get().to(handlers::legacy_handlers::favicon),
            )
            .route(
                "/admin",
                web::get().to(handlers::legacy_handlers::admin_page),
            )
            .route(
                "/admin/",
                web::get().to(handlers::legacy_handlers::admin_page),
            )
            .route(
                "/auth/login",
                web::get().to(handlers::legacy_handlers::login_page),
            )
            .route(
                "/auth/login",
                web::post().to(handlers::legacy_handlers::login),
            )
            .route(
                "/auth/change-password",
                web::post().to(account_security::change_password),
            )
            .route(
                "/api/admin/login-records",
                web::get().to(account_security::login_records),
            )
            .route(
                "/auth/logout",
                web::post().to(handlers::legacy_handlers::logout),
            )
            .route(
                "/auth/refresh",
                web::post().to(handlers::legacy_handlers::refresh),
            )
            .route(
                "/api/device/register",
                web::post().to(handlers::legacy_handlers::register_device),
            )
            .route(
                "/api/device/license-status",
                web::get().to(handlers::legacy_handlers::get_device_license_status),
            )
            .route(
                "/api/agent/devices",
                web::get().to(handlers::legacy_handlers::get_agent_devices),
            )
            .route(
                "/api/agent/info",
                web::get().to(handlers::legacy_handlers::get_my_info),
            )
            .route(
                "/api/traffic/download-records",
                web::get().to(download_statistics::get_download_statistics),
            )
            .route(
                "/api/agent/remote-users",
                web::post().to(handlers::legacy_handlers::create_remote_user),
            )
            .route(
                "/api/agent/device/check",
                web::get().to(handlers::legacy_handlers::check_device_ownership_get),
            )
            .route(
                "/api/agent/device/check",
                web::post().to(handlers::legacy_handlers::check_device_ownership),
            )
            .route(
                "/api/agent/license/issue-record",
                web::post().to(handlers::legacy_handlers::license_issue_record),
            )
            .route(
                "/api/agent/license/issue-record/latest/{fingerprint}",
                web::get().to(handlers::legacy_handlers::license_issue_latest),
            )
            .route(
                "/api/admin/agent",
                web::post().to(handlers::legacy_handlers::create_agent),
            )
            .route(
                "/api/admin/agents",
                web::get().to(handlers::legacy_handlers::list_agents),
            )
            .route(
                "/api/admin/agent/{id}",
                web::patch().to(handlers::legacy_handlers::update_agent),
            )
            .route(
                "/api/admin/agent/{id}",
                web::delete().to(handlers::legacy_handlers::delete_agent),
            )
            .route(
                "/api/admin/agent/{id}/reset-password",
                web::post().to(handlers::legacy_handlers::reset_agent_password),
            )
            .route(
                "/api/admin/device",
                web::post().to(handlers::legacy_handlers::create_device),
            )
            .route(
                "/api/admin/device/{id}",
                web::delete().to(handlers::legacy_handlers::delete_device),
            )
            .route(
                "/api/admin/device/{id}",
                web::patch().to(handlers::legacy_handlers::update_device),
            )
            .route(
                "/api/admin/device/import",
                web::post().to(handlers::legacy_handlers::import_devices),
            )
            .route(
                "/api/admin/devices",
                web::get().to(handlers::legacy_handlers::list_devices),
            )
            .route(
                "/api/admin/device/assign",
                web::post().to(handlers::legacy_handlers::assign_devices),
            )
            .route(
                "/api/admin/device/unassign",
                web::post().to(handlers::legacy_handlers::unassign_devices),
            )
            .route(
                "/api/admin/backup",
                web::get().to(handlers::legacy_handlers::backup_db),
            )
            .route(
                "/api/admin/restore",
                web::post().to(handlers::legacy_handlers::restore_db),
            )
            // 字典配置API（设备型号 / 行业分类 / 图层类型）
            .route("/api/config/all", web::get().to(handlers::get_all_configs))
            .service(
                web::scope("/api/config/device-models")
                    .route("", web::get().to(handlers::list_device_models))
                    .route("", web::post().to(handlers::create_device_model))
                    .route("/{id}", web::patch().to(handlers::update_device_model))
                    .route("/{id}", web::delete().to(handlers::delete_device_model)),
            )
            .service(
                web::scope("/api/config/industries")
                    .route("", web::get().to(handlers::list_industry_categories))
                    .route("", web::post().to(handlers::create_industry_category))
                    .route("/{id}", web::patch().to(handlers::update_industry_category))
                    .route(
                        "/{id}",
                        web::delete().to(handlers::delete_industry_category),
                    ),
            )
            .service(
                web::scope("/api/config/layer-types")
                    .route("", web::get().to(handlers::list_layer_types))
                    .route("", web::post().to(handlers::create_layer_type))
                    .route("/{id}", web::patch().to(handlers::update_layer_type))
                    .route("/{id}", web::delete().to(handlers::delete_layer_type)),
            )
            .service(
                web::scope("/api/config/material-categories")
                    .route("", web::get().to(handlers::list_material_categories))
                    .route("", web::post().to(handlers::create_material_category))
                    .route("/{id}", web::patch().to(handlers::update_material_category))
                    .route(
                        "/{id}",
                        web::delete().to(handlers::delete_material_category),
                    ),
            )
            .route(
                "/api/material-files/{key:.*}",
                web::get().to(services::local_storage::download),
            )
            // 素材管理API
            .service(
                web::scope("/api/materials")
                    .route("", web::get().to(handlers::list_materials))
                    .route("", web::post().to(handlers::create_material))
                    .route("/upload", web::post().to(handlers::upload_material_file))
                    .route(
                        "/statistics",
                        web::get().to(handlers::get_material_statistics),
                    )
                    .route("/{id}", web::get().to(handlers::get_material))
                    .route("/{id}", web::delete().to(handlers::delete_material))
                    .route(
                        "/{id}/download-url",
                        web::get().to(handlers::get_material_download_url),
                    ),
            )
            .service(
                web::scope("/api/admin/materials")
                    .route("/{id}/review", web::post().to(handlers::review_material)),
            )
            .service(
                web::scope("/api/merchant-groups")
                    .route("", web::post().to(handlers::create_group))
                    .route("/unbound", web::get().to(handlers::get_unbound_devices))
                    .route("", web::get().to(handlers::list_groups))
                    .route("/{id}", web::put().to(handlers::update_group))
                    .route("/{id}", web::delete().to(handlers::delete_group))
                    .route(
                        "/{id}/devices",
                        web::post().to(handlers::add_devices_to_group),
                    )
                    .route("/{id}/devices", web::get().to(handlers::get_group_devices))
                    .route(
                        "/{id}/devices/{device_id}",
                        web::delete().to(handlers::unbind_device_from_group),
                    )
                    .route(
                        "/{id}/devices/{device_id}/download",
                        web::put().to(handlers::update_device_download),
                    )
                    .route(
                        "/{id}/devices/{device_id}/traffic",
                        web::put().to(handlers::update_device_traffic),
                    )
                    .route(
                        "/{id}/playlists",
                        web::post().to(handlers::bind_playlist_to_group),
                    ),
            )
            .service(
                web::scope("/api/playlists")
                    .route("", web::get().to(handlers::list_playlists))
                    .route("", web::post().to(handlers::create_playlist))
                    .route("/{id}", web::get().to(handlers::get_playlist))
                    .route("/{id}", web::delete().to(handlers::delete_playlist))
                    .route(
                        "/{id}/materials",
                        web::post().to(handlers::add_materials_to_playlist),
                    ),
            )
            .service(web::scope("/api/devices").route(
                "/{id}/playlists",
                web::post().to(handlers::bind_playlist_to_device),
            ))
            .service(
                web::scope("/api/device")
                    .route("/sync", web::post().to(handlers::device_sync))
                    .route(
                        "/report-download",
                        web::post().to(handlers::report_download),
                    ),
            )
            .route(
                "/api/vod-updates/check",
                web::post().to(handlers::check_vod_update),
            )
            .route(
                "/api/vod-updates/base",
                web::get().to(handlers::get_vod_update_base_package),
            )
            .route(
                "/api/vod-updates/catalog",
                web::get().to(handlers::get_vod_update_catalog),
            )
            .route(
                "/api/vod-updates/{id}/manifest",
                web::get().to(handlers::get_vod_update_manifest),
            )
            .route(
                "/api/admin/vod-update-upload",
                web::post().to(handlers::upload_vod_update_file),
            )
            .service(
                web::scope("/api/admin/vod-updates")
                    .route("", web::get().to(handlers::list_vod_update_packages))
                    .route("", web::post().to(handlers::create_vod_update_package))
                    .route("/files", web::post().to(handlers::register_vod_update_file))
                    .route(
                        "/{id}/files",
                        web::get().to(handlers::list_vod_update_files),
                    )
                    .route(
                        "/{id}/files",
                        web::post().to(handlers::bind_vod_update_files),
                    )
                    .route(
                        "/{id}/files/{file_id}",
                        web::delete().to(handlers::delete_vod_update_file),
                    )
                    .route(
                        "/{id}/import",
                        web::post().to(handlers::import_vod_update_sources),
                    )
                    .route(
                        "/{id}/publish",
                        web::post().to(handlers::publish_vod_update_package),
                    )
                    .route(
                        "/{id}/status",
                        web::post().to(handlers::update_vod_update_package_status),
                    )
                    .route(
                        "/{id}",
                        web::patch().to(handlers::update_vod_update_package),
                    )
                    .route(
                        "/{id}",
                        web::delete().to(handlers::delete_vod_update_package),
                    ),
            )
            // App版本控制API
            .route(
                "/api/version/check",
                web::post().to(handlers::check_version),
            )
            .route(
                "/api/admin/apk-upload",
                web::post().to(handlers::upload_apk),
            )
            // 静态文件服务：提供APK下载
            .service(
                actix_files::Files::new("/downloads", "/var/www/downloads").use_last_modified(true),
            )
            .service(web::resource("/vod-updates/{path:.*}")
                .route(web::get().to(vod_audience::download))
                .route(web::head().to(vod_audience::download)))
            .service(
                web::scope("/api/admin/versions")
                    .route("", web::get().to(handlers::list_versions))
                    .route(
                        "/statistics",
                        web::get().to(handlers::get_version_statistics),
                    )
                    .route("", web::post().to(handlers::create_version))
                    .route("/{id}", web::patch().to(handlers::update_version))
                    .route("/{id}", web::delete().to(handlers::delete_version))
                    .route("/{id}/publish", web::post().to(handlers::publish_version))
                    .route("/{id}/archive", web::post().to(handlers::archive_version)),
            )
    })
    .bind(("0.0.0.0", server_port))?
    .run()
    .await
}
