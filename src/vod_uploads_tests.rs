use super::*;
use actix_web::{
    http::{Method, StatusCode},
    test, App,
};

#[actix_web::test]
#[ignore = "Requires disposable local MySQL on 127.0.0.1:13316/vod_resume_test"]
async fn mysql_http_resume_lifecycle() {
    let url = std::env::var("VOD_RESUME_TEST_DATABASE_URL").unwrap();
    assert_eq!(url, "mysql://root@127.0.0.1:13316/vod_resume_test");
    let manager = diesel::r2d2::ConnectionManager::<diesel::mysql::MysqlConnection>::new(url);
    let pool = diesel::r2d2::Pool::builder()
        .max_size(5)
        .build(manager)
        .unwrap();
    let dir = tempfile::tempdir().unwrap();
    {
        let mut conn = pool.get().unwrap();
        for sql in [
            "CREATE TABLE users(id VARCHAR(64) PRIMARY KEY,username VARCHAR(255),password_hash VARCHAR(255),name VARCHAR(255),contact VARCHAR(255),monthly_quota BIGINT,used_quota BIGINT,allow_remote_access TINYINT NOT NULL DEFAULT 0,parent_agent_id VARCHAR(64),role VARCHAR(32),status VARCHAR(32),created_at BIGINT,updated_at BIGINT)",
            "CREATE TABLE materials(id VARCHAR(64) PRIMARY KEY,qiniu_key VARCHAR(255))",
            "CREATE TABLE token_blacklist(jti VARCHAR(64) PRIMARY KEY,expires_at BIGINT)",
        ]{diesel::sql_query(sql).execute(&mut conn).unwrap();}
        crate::sessions::migrate(&mut conn).unwrap();
        migrate(&mut conn).unwrap();
    }
    crate::db::ensure_vod_update_tables(&pool);
    crate::vod_audience::migrate(&mut pool.get().unwrap()).unwrap();
    std::env::set_var(
        "JWT_SECRET",
        format!("{}{}", uuid::Uuid::new_v4(), uuid::Uuid::new_v4()),
    );
    let user = |role: &str| {
        let u = crate::db::User {
            id: uuid::Uuid::new_v4().to_string(),
            username: uuid::Uuid::new_v4().to_string(),
            password_hash: "test".into(),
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
            .values(&u)
            .execute(&mut pool.get().unwrap())
            .unwrap();
        crate::sessions::create(&mut pool.get().unwrap(), &u)
            .unwrap()
            .0
    };
    let token = user("admin");
    let other = user("admin");
    let agent = user("agent");
    let app = test::init_service(
        App::new()
            .app_data(web::Data::new(pool.clone()))
            .app_data(web::Data::new(UploadRoot(dir.path().to_owned())))
            .wrap(actix_web::middleware::from_fn(crate::security::guard))
            .configure(configure)
            .route(
                "/packages",
                web::post().to(crate::handlers::create_vod_update_package),
            ),
    )
    .await;
    macro_rules! json_req {
        ($method:expr,$uri:expr,$body:expr) => {
            test::TestRequest::default()
                .method($method)
                .uri($uri)
                .insert_header(("Authorization", format!("Bearer {token}")))
                .set_json($body)
                .to_request()
        };
    }
    let package: Value = test::call_and_read_body_json(
        &app,
        json_req!(
            Method::POST,
            "/packages",
            &json!({"package_name":"resume","package_type":"video","version_code":20261012})
        ),
    )
    .await;
    let package_id = package["data"].as_str().unwrap();
    let bytes = b"abcdefghij";
    let sha = format!("{:x}", Sha256::digest(bytes));
    let body = json!({"packageId":package_id,"fileName":"song.hvideo","fileSize":10,"sha256":sha});
    let start = "/api/admin/vod-upload-sessions";
    for (method, path) in [
        (Method::POST, start.to_owned()),
        (Method::PUT, format!("{start}/fake/chunk?offset=0")),
        (Method::POST, format!("{start}/fake/complete")),
    ] {
        for auth in [None, Some(&agent)] {
            let mut req = test::TestRequest::default()
                .method(method.clone())
                .uri(&path)
                .set_json(&body);
            if let Some(t) = auth {
                req = req.insert_header(("Authorization", format!("Bearer {t}")));
            }
            assert_eq!(
                test::call_service(&app, req.to_request()).await.status(),
                if auth.is_none() {
                    StatusCode::UNAUTHORIZED
                } else {
                    StatusCode::FORBIDDEN
                }
            );
        }
    }
    for bad in [
        json!({"fileName":"../bad.mp4"}),
        json!({"sha256":"bad"}),
        json!({"fileSize":0}),
        json!({"fileSize":LIMIT+1}),
    ] {
        let mut input = body.clone();
        for (k, v) in bad.as_object().unwrap() {
            input[k] = v.clone();
        }
        assert_eq!(
            test::call_service(&app, json_req!(Method::POST, start, &input))
                .await
                .status(),
            StatusCode::BAD_REQUEST
        );
    }
    let state: Value =
        test::call_and_read_body_json(&app, json_req!(Method::POST, start, &body)).await;
    let id = state["data"]["uploadId"].as_str().unwrap();
    let end = format!("{start}/{id}/complete");
    assert_eq!(state["data"]["offset"], 0);
    macro_rules! chunk_req {
        ($offset:expr,$bytes:expr,$auth:expr) => {
            test::TestRequest::put()
                .uri(&format!("{start}/{id}/chunk?offset={}", $offset))
                .insert_header(("Authorization", format!("Bearer {}", $auth)))
                .set_payload($bytes)
                .to_request()
        };
    }
    assert_eq!(
        test::call_service(&app, chunk_req!(0, "abcde", other))
            .await
            .status(),
        StatusCode::FORBIDDEN
    );
    assert_eq!(
        test::call_service(&app, chunk_req!(1, "abcde", token))
            .await
            .status(),
        StatusCode::CONFLICT
    );
    assert_eq!(
        test::call_service(&app, chunk_req!(0, "abcde", token))
            .await
            .status(),
        StatusCode::OK
    );
    assert_eq!(
        test::call_service(&app, chunk_req!(0, "abcde", token))
            .await
            .status(),
        StatusCode::OK
    );
    assert_eq!(
        test::call_service(&app, chunk_req!(0, "xxxxx", token))
            .await
            .status(),
        StatusCode::CONFLICT
    );
    assert_eq!(
        test::call_service(&app, json_req!(Method::POST, &end, &json!({})))
            .await
            .status(),
        StatusCode::CONFLICT
    );
    let fresh = test::init_service(
        App::new()
            .app_data(web::Data::new(pool.clone()))
            .app_data(web::Data::new(UploadRoot(dir.path().to_owned())))
            .configure(configure),
    )
    .await;
    let resumed: Value =
        test::call_and_read_body_json(&fresh, json_req!(Method::POST, start, &body)).await;
    assert_eq!(resumed["data"]["uploadId"], id);
    assert_eq!(resumed["data"]["offset"], 5);
    // Simulate process interruption after writing, before database acknowledgement.
    let partial = dir.path().join(".incomplete").join(format!("{id}.part"));
    OpenOptions::new()
        .append(true)
        .open(&partial)
        .unwrap()
        .write_all(b"garbage")
        .unwrap();
    assert_eq!(
        test::call_service(&app, chunk_req!(5, "fghijk", token))
            .await
            .status(),
        StatusCode::CONFLICT
    );
    assert_eq!(
        test::call_service(&app, chunk_req!(5, "fghij", token))
            .await
            .status(),
        StatusCode::OK
    );
    let done: Value =
        test::call_and_read_body_json(&app, json_req!(Method::POST, &end, &json!({}))).await;
    assert_eq!(done["code"], 0, "{done}");
    assert_eq!(done["data"]["skipped"], false);
    let again: Value =
        test::call_and_read_body_json(&app, json_req!(Method::POST, &end, &json!({}))).await;
    assert_eq!(again["data"]["fileId"], done["data"]["fileId"]);
    assert_eq!(again["data"]["skipped"], true);
    let existing: Value =
        test::call_and_read_body_json(&app, json_req!(Method::POST, start, &body)).await;
    assert_eq!(existing["data"]["skipped"], true);
    let record = vod_update_files::table
        .first::<VodUpdateFile>(&mut pool.get().unwrap())
        .unwrap();
    assert_eq!(fs::read(&record.storage_path).unwrap(), bytes);
    assert_eq!(record.sha256.as_deref(), Some(sha.as_str()));
    assert_eq!(record.md5, format!("{:x}", md5::compute(bytes)));
    let stats = vod_update_packages::table
        .find(package_id)
        .select((
            vod_update_packages::video_file_count,
            vod_update_packages::total_size,
        ))
        .first::<(i32, i64)>(&mut pool.get().unwrap())
        .unwrap();
    assert_eq!(stats, (1, 10));
    let mut changed = body.clone();
    changed["sha256"] = json!("f".repeat(64));
    assert_eq!(
        test::call_service(&app, json_req!(Method::POST, start, &changed))
            .await
            .status(),
        StatusCode::CONFLICT
    );
    changed = body.clone();
    changed["fileName"] = json!("SONG.HVIDEO");
    let case: Value =
        test::call_and_read_body_json(&app, json_req!(Method::POST, start, &changed)).await;
    assert_eq!(case["data"]["skipped"], true);
    diesel::update(vod_update_files::table)
        .set(vod_update_files::sha256.eq(None::<String>))
        .execute(&mut pool.get().unwrap())
        .unwrap();
    let legacy: Value =
        test::call_and_read_body_json(&app, json_req!(Method::POST, start, &body)).await;
    assert_eq!(legacy["data"]["skipped"], true);
    let mut bad = body.clone();
    bad["fileName"] = json!("bad.mp4");
    bad["sha256"] = json!("f".repeat(64));
    let state: Value =
        test::call_and_read_body_json(&app, json_req!(Method::POST, start, &bad)).await;
    let bad_id = state["data"]["uploadId"].as_str().unwrap();
    let req = test::TestRequest::put()
        .uri(&format!("{start}/{bad_id}/chunk?offset=0"))
        .insert_header(("Authorization", format!("Bearer {token}")))
        .set_payload("abcdefghij")
        .to_request();
    assert_eq!(test::call_service(&app, req).await.status(), StatusCode::OK);
    assert_eq!(
        test::call_service(
            &app,
            json_req!(
                Method::POST,
                &format!("{start}/{bad_id}/complete"),
                &json!({})
            )
        )
        .await
        .status(),
        StatusCode::CONFLICT
    );
    let reset: Value =
        test::call_and_read_body_json(&app, json_req!(Method::POST, start, &bad)).await;
    assert_eq!(reset["data"]["offset"], 0);
    assert_eq!(
        vod_update_files::table
            .count()
            .get_result::<i64>(&mut pool.get().unwrap())
            .unwrap(),
        1
    );
    fs::remove_file(&record.storage_path).unwrap();
    assert_eq!(
        test::call_service(&app, json_req!(Method::POST, start, &body))
            .await
            .status(),
        StatusCode::CONFLICT
    );
}
