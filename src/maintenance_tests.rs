use super::*;
use diesel::{r2d2::ConnectionManager, sql_types::Text};

#[test]
#[ignore = "Run scripts/verify-retention.py against its disposable schema"]
fn mysql_retention_boundaries_batches_and_repeat_runs() {
    let url = std::env::var("RETENTION_TEST_DATABASE_URL").unwrap();
    let parsed = reqwest::Url::parse(&url).unwrap();
    assert_eq!(parsed.host_str(), Some("127.0.0.1"));
    assert_eq!(parsed.port(), Some(3306));
    assert_eq!(parsed.path(), "/license_retention_test_20261120");
    assert_eq!(parsed.username(), "license_retention_test_20261120");
    let pool = diesel::r2d2::Pool::builder()
        .max_size(2)
        .build(ConnectionManager::<diesel::MysqlConnection>::new(url))
        .unwrap();
    let mut conn = pool.get().unwrap();
    for sql in [
        crate::account_security::LOGIN_SCHEMA,
        "CREATE TABLE auth_sessions (id VARCHAR(64) PRIMARY KEY, expires_at BIGINT NOT NULL)",
        "CREATE TABLE token_blacklist (jti VARCHAR(64) PRIMARY KEY, expires_at BIGINT NOT NULL)",
        "CREATE TABLE protected_business_data (id VARCHAR(64) PRIMARY KEY, created_at BIGINT NOT NULL)",
        "INSERT INTO protected_business_data VALUES ('old-license',1)",
    ] {
        diesel::sql_query(sql).execute(&mut conn).unwrap();
    }
    migrate(&mut conn).unwrap();
    migrate(&mut conn).unwrap();
    let now = 2_000_000_000_i64;
    let cutoff = now - 30 * 86400;
    for (id, timestamp, outcome) in [
        ("old-success", cutoff - 1, "success"),
        ("old-failed", cutoff - 1, "invalid_credentials"),
        ("boundary", cutoff, "disabled"),
        ("recent", cutoff + 1, "success"),
        ("future", now + 1, "success"),
    ] {
        diesel::sql_query("INSERT INTO login_records (id,username,ip,region,outcome,user_agent,created_at) VALUES (?,'test','127.0.0.1','local',?,'test',?)")
            .bind::<Text, _>(id).bind::<Text, _>(outcome).bind::<BigInt, _>(timestamp)
            .execute(&mut conn).unwrap();
    }
    for table in ["auth_sessions", "token_blacklist"] {
        diesel::sql_query(format!(
            "INSERT INTO {table} VALUES ('expired',{}),('boundary',{now}),('active',{})",
            now - 1,
            now + 1
        ))
        .execute(&mut conn)
        .unwrap();
    }
    assert_eq!(cleanup(&mut conn, now).unwrap(), [2, 2, 2]);
    assert_eq!(
        ids(&mut conn, "SELECT id FROM login_records ORDER BY id"),
        ["boundary", "future", "recent"]
    );
    assert_eq!(ids(&mut conn, "SELECT id FROM auth_sessions"), ["active"]);
    assert_eq!(
        ids(&mut conn, "SELECT jti AS id FROM token_blacklist"),
        ["active"]
    );
    assert_eq!(
        ids(&mut conn, "SELECT id FROM protected_business_data"),
        ["old-license"]
    );
    assert_eq!(cleanup(&mut conn, now).unwrap(), [0, 0, 0]);

    // More than one run's budget: leave the remaining backlog for the next run.
    let values = (0..10_005)
        .map(|i| format!("('old-{i}',1)"))
        .collect::<Vec<_>>()
        .join(",");
    diesel::sql_query(format!("INSERT INTO auth_sessions VALUES {values}"))
        .execute(&mut conn)
        .unwrap();
    assert_eq!(cleanup(&mut conn, now).unwrap(), [0, 10_000, 0]);
    assert_eq!(cleanup(&mut conn, now).unwrap(), [0, 5, 0]);
    assert_eq!(ids(&mut conn, "SELECT id FROM auth_sessions"), ["active"]);
    assert_eq!(cleanup(&mut conn, now + 1).unwrap(), [1, 1, 1]);
}

fn ids(conn: &mut DbConnection, sql: &str) -> Vec<String> {
    #[derive(QueryableByName)]
    struct Id {
        #[diesel(sql_type = Text)]
        id: String,
    }
    diesel::sql_query(sql)
        .load::<Id>(conn)
        .unwrap()
        .into_iter()
        .map(|row| row.id)
        .collect()
}
