//! Delegated player signing permissions, disabled unless an administrator grants them.
use diesel::{prelude::*, sql_types::{BigInt, Text, TinyInt}};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Permission {
    pub enabled: bool,
}

#[derive(QueryableByName)]
pub struct Row {
    #[diesel(sql_type=Text)] pub agent_id: String,
    #[diesel(sql_type=TinyInt)] pub enabled: i8,
    #[diesel(sql_type=Text)] pub modules_json: String,
    #[diesel(sql_type=BigInt)] pub updated_at: i64,
}

pub fn migrate(conn: &mut MysqlConnection) -> QueryResult<usize> {
    diesel::sql_query("CREATE TABLE IF NOT EXISTS agent_player_license_permissions (agent_id VARCHAR(64) PRIMARY KEY, enabled TINYINT NOT NULL DEFAULT 0, modules_json TEXT NOT NULL, updated_at BIGINT NOT NULL) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4").execute(conn)
}
pub fn get(conn: &mut MysqlConnection, id: &str) -> QueryResult<Permission> {
    let row = diesel::sql_query("SELECT agent_id,enabled,modules_json,updated_at FROM agent_player_license_permissions WHERE agent_id=?")
        .bind::<Text,_>(id).get_result::<Row>(conn).optional()?;
    match row {
        None => Ok(Permission::default()),
        Some(r) => Ok(Permission { enabled: r.enabled == 1 }),
    }
}
pub fn get_in_transaction(conn: &mut MysqlConnection, id: &str) -> QueryResult<Permission> {
    crate::schema::users::table.find(id).select(crate::schema::users::id)
        .for_update().first::<String>(conn)?;
    get(conn,id)
}
pub fn save(conn: &mut MysqlConnection, id: &str, permission: &Permission, now: i64) -> QueryResult<usize> {
    conn.transaction(|conn| {
    let role=crate::schema::users::table.find(id).select(crate::schema::users::role)
        .for_update().first::<String>(conn)?;
    if role!="agent" {return Err(diesel::result::Error::RollbackTransaction);}
    diesel::sql_query("INSERT INTO agent_player_license_permissions (agent_id,enabled,modules_json,updated_at) VALUES (?,?,?,?) ON DUPLICATE KEY UPDATE enabled=VALUES(enabled),modules_json=VALUES(modules_json),updated_at=VALUES(updated_at)")
        .bind::<Text,_>(id).bind::<TinyInt,_>(i8::from(permission.enabled))
        .bind::<Text,_>("[]")
        .bind::<BigInt,_>(now).execute(conn)
    })
}

pub fn export(conn: &mut MysqlConnection) -> QueryResult<String> {
    let rows=diesel::sql_query("SELECT agent_id,enabled,modules_json,updated_at FROM agent_player_license_permissions ORDER BY agent_id").load::<Row>(conn)?;
    let mut sql=String::from("TRUNCATE TABLE agent_player_license_permissions;\n");
    for r in rows {
        sql.push_str(&format!("INSERT INTO agent_player_license_permissions (agent_id,enabled,modules_json,updated_at) VALUES ('{}',{},'{}',{});\n",
            crate::db::escape_sql_string(&r.agent_id),r.enabled,crate::db::escape_sql_string(&r.modules_json),r.updated_at));
    }
    Ok(sql)
}

#[cfg(test)]
mod tests {
    use super::Permission;
    #[test]
    fn display_contract_is_a_single_boolean() {
        let permission: Permission = serde_json::from_str(r#"{"enabled":true}"#).unwrap();
        assert!(permission.enabled);
        assert_eq!(serde_json::to_value(permission).unwrap(), serde_json::json!({"enabled":true}));
        assert!(serde_json::from_str::<Permission>(r#"{"enabled":true,"modules":["TV"]}"#).is_err());
        assert!(!Permission::default().enabled);
    }
}
