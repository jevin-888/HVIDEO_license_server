//! Restore only application-generated data statements, atomically on InnoDB.
use crate::db::DbConnection;
use diesel::prelude::*;

const TABLES: &[&str] = &[
    "users",
    "devices",
    "assign_records",
    "license_issue_records",
    "token_blacklist",
    "remote_account_devices",
    "player_license_records",
    "player_license_sync_records",
    "agent_player_license_permissions",
];

pub fn statements(sql: &str) -> Result<Vec<String>, String> {
    let mut chars = sql.chars().peekable();
    let mut result = Vec::new();
    let mut current = String::new();
    let mut quote = None;
    while let Some(c) = chars.next() {
        if let Some(q) = quote {
            current.push(c);
            if c == '\\' {
                current.push(chars.next().ok_or("字符串转义不完整")?);
            } else if c == q {
                if chars.peek() == Some(&q) {
                    current.push(chars.next().unwrap());
                } else {
                    quote = None;
                }
            }
        } else if c == '\'' || c == '"' || c == '`' {
            quote = Some(c);
            current.push(c);
        } else if c == '-' && chars.peek() == Some(&'-') {
            chars.next();
            for ch in chars.by_ref() {
                if ch == '\n' {
                    break;
                }
            }
            current.push(' ');
        } else if c == '#' {
            for ch in chars.by_ref() {
                if ch == '\n' {
                    break;
                }
            }
            current.push(' ');
        } else if c == '/' && chars.peek() == Some(&'*') {
            return Err("不接受块注释或可执行注释".into());
        } else if c == ';' {
            if !current.trim().is_empty() {
                result.push(current.trim().to_owned());
            }
            current.clear();
        } else {
            current.push(c);
        }
    }
    if quote.is_some() {
        return Err("SQL 字符串未闭合".into());
    }
    if !current.trim().is_empty() {
        return Err("SQL 必须以分号结束".into());
    }
    Ok(result)
}

pub fn plan(sql: &str) -> Result<Vec<String>, String> {
    let mut result = Vec::new();
    for stmt in statements(sql)? {
        let upper = stmt.to_ascii_uppercase();
        if upper == "USE LICENSE"
            || upper == "SET FOREIGN_KEY_CHECKS=0"
            || upper == "SET FOREIGN_KEY_CHECKS=1"
        {
            continue;
        }
        let mut accepted = false;
        for table in TABLES {
            if upper == format!("TRUNCATE TABLE {}", table.to_ascii_uppercase())
                || upper == format!("DELETE FROM {}", table.to_ascii_uppercase())
            {
                result.push(format!("DELETE FROM `{table}`"));
                // Old backups predate delegated permissions; restoring users must revoke them.
                if *table == "users" {
                    result.push("DELETE FROM `agent_player_license_permissions`".into());
                }
                // Legacy backups lack snapshots; do not retain licenses for
                // devices from the database being replaced.
                if *table == "devices" {
                    result.push("DELETE FROM `player_license_sync_records`".into());
                }
                accepted = true;
                break;
            }
            let prefix = format!("INSERT INTO {} ", table.to_ascii_uppercase());
            if upper.starts_with(&prefix) {
                result.push(stmt.clone());
                accepted = true;
                break;
            }
        }
        if !accepted {
            return Err("备份含不支持的语句；仅接受授权系统导出的数据备份".into());
        }
    }
    if result.is_empty() {
        return Err("备份不含数据语句".into());
    }
    Ok(result)
}

pub fn execute(conn: &mut DbConnection, sql: &str) -> Result<(), String> {
    let statements = plan(sql)?; // Validate the entire file before modifying anything.
    #[derive(QueryableByName)]
    struct Engine {
        #[diesel(sql_type=diesel::sql_types::Text)]
        engine: String,
    }
    for table in TABLES.iter().chain(std::iter::once(&"auth_sessions")) {
        let row = diesel::sql_query("SELECT ENGINE AS engine FROM information_schema.TABLES WHERE TABLE_SCHEMA=DATABASE() AND TABLE_NAME=?")
            .bind::<diesel::sql_types::Text,_>(*table).get_result::<Engine>(conn).map_err(|e| e.to_string())?;
        if !row.engine.eq_ignore_ascii_case("innodb") {
            return Err("仅支持事务型 InnoDB 表还原".into());
        }
    }
    conn.transaction::<(), diesel::result::Error, _>(|conn| {
        for statement in &statements {
            diesel::sql_query(statement).execute(conn)?;
        }
        crate::player_licenses::prune_old_records(conn)?;
        diesel::sql_query("DELETE FROM auth_sessions").execute(conn)?;
        Ok(())
    })
    .map_err(|e| format!("还原失败，所有修改已回滚：{e}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn synchronized_licenses_restore_and_legacy_device_restore_clears_stale_snapshots() {
        let plan = plan("TRUNCATE TABLE devices;INSERT INTO player_license_sync_records (device_fingerprint,content,updated_at) VALUES ('fp','signed',123);").unwrap();
        assert_eq!(plan[1], "DELETE FROM `player_license_sync_records`");
        assert!(plan[2].starts_with("INSERT INTO player_license_sync_records "));
    }
    #[test]
    fn semicolons_quotes_and_comments_are_not_statement_boundaries() {
        let sql = "-- header\nUSE license;TRUNCATE TABLE users;INSERT INTO users (name) VALUES ('大厅;一楼''s\\\\path');";
        let parsed = plan(sql).unwrap();
        assert_eq!(parsed.len(), 3);
        assert_eq!(parsed[0], "DELETE FROM `users`");
        assert_eq!(parsed[1], "DELETE FROM `agent_player_license_permissions`");
        assert!(parsed[2].contains("大厅;一楼"));
    }
    #[test]
    fn rejects_ddl_and_malformed_files_before_execution() {
        for sql in [
            "TRUNCATE TABLE users; DROP TABLE users;",
            "INSERT INTO users (name) VALUES ('x;",
            "DELETE FROM materials;",
            "/*! DROP DATABASE license */;",
            "TRUNCATE TABLE users",
        ] {
            assert!(plan(sql).is_err(), "{sql}");
        }
    }
}
