use actix_web::{web, HttpRequest, HttpResponse, Result};
use diesel::{
    sql_query,
    sql_types::{BigInt, Nullable, Text},
    QueryableByName, RunQueryDsl,
};
use serde::{Deserialize, Serialize};

use crate::{auth::Claims, db::DbPool, handlers::legacy_handlers::require_auth};

const DEVICE_SCOPE: &str = "(d.agent_id = ? OR EXISTS (SELECT 1 FROM device_group_relations r INNER JOIN merchant_groups g ON g.id = r.group_id WHERE r.device_id = d.id AND g.agent_id = ?))";

#[derive(Deserialize)]
pub struct DownloadStatisticsQuery {
    agent_id: Option<String>,
    device_id: Option<String>,
    page: Option<i64>,
    page_size: Option<i64>,
}

#[derive(QueryableByName, Serialize)]
struct DeviceSummary {
    #[diesel(sql_type = Text)]
    device_id: String,
    #[diesel(sql_type = Text)]
    serial: String,
    #[diesel(sql_type = Nullable<Text>)]
    device_name: Option<String>,
    #[diesel(sql_type = Nullable<Text>)]
    model: Option<String>,
    #[diesel(sql_type = BigInt)]
    download_count: i64,
    #[diesel(sql_type = BigInt)]
    downloaded_bytes: i64,
    #[diesel(sql_type = Nullable<BigInt>)]
    last_download_at: Option<i64>,
}

#[derive(QueryableByName, Serialize)]
struct DownloadDetail {
    #[diesel(sql_type = Text)]
    id: String,
    #[diesel(sql_type = Nullable<Text>)]
    material_name: Option<String>,
    #[diesel(sql_type = BigInt)]
    file_size: i64,
    #[diesel(sql_type = Text)]
    download_status: String,
    #[diesel(sql_type = Nullable<Text>)]
    download_ip: Option<String>,
    #[diesel(sql_type = BigInt)]
    completed_at: i64,
}

#[derive(QueryableByName)]
struct CountRow {
    #[diesel(sql_type = BigInt)]
    total: i64,
}

#[derive(Serialize)]
struct DownloadStatisticsResponse {
    devices: Vec<DeviceSummary>,
    records: Vec<DownloadDetail>,
    total: i64,
    page: i64,
    page_size: i64,
}

fn scope_agent(claims: &Claims, requested: Option<&str>) -> Option<String> {
    if claims.role.eq_ignore_ascii_case("agent") {
        Some(claims.sub.clone())
    } else if claims.role.eq_ignore_ascii_case("admin") {
        requested
            .filter(|id| !id.trim().is_empty())
            .map(str::to_owned)
    } else {
        None
    }
}

pub async fn get_download_statistics(
    req: HttpRequest,
    pool: web::Data<DbPool>,
    query: web::Query<DownloadStatisticsQuery>,
) -> Result<HttpResponse> {
    let mut conn = pool
        .get()
        .map_err(actix_web::error::ErrorInternalServerError)?;
    let claims = match require_auth(&req, &mut conn) {
        Ok(claims) => claims,
        Err(response) => return Ok(response),
    };
    if !claims.role.eq_ignore_ascii_case("admin") && !claims.role.eq_ignore_ascii_case("agent") {
        return Ok(HttpResponse::Forbidden().json(serde_json::json!({
            "code": 403,
            "message": "需要管理员或代理商权限"
        })));
    }

    let agent_id = scope_agent(&claims, query.agent_id.as_deref());
    let mut devices_sql = String::from(
        "SELECT d.id AS device_id, d.serial, d.device_name, d.model, COUNT(dr.id) AS download_count, COALESCE(SUM(dr.file_size), 0) AS downloaded_bytes, MAX(dr.completed_at) AS last_download_at FROM devices d LEFT JOIN download_records dr ON dr.device_id = d.id",
    );
    if agent_id.is_some() {
        devices_sql.push_str(" WHERE ");
        devices_sql.push_str(DEVICE_SCOPE);
    }
    devices_sql.push_str(" GROUP BY d.id, d.serial, d.device_name, d.model ORDER BY downloaded_bytes DESC, d.serial ASC");
    let mut devices_query = sql_query(devices_sql).into_boxed();
    if let Some(agent_id) = agent_id.as_deref() {
        devices_query = devices_query.bind::<Text, _>(agent_id);
        devices_query = devices_query.bind::<Text, _>(agent_id);
    }
    let devices = devices_query
        .load::<DeviceSummary>(&mut conn)
        .map_err(actix_web::error::ErrorInternalServerError)?;

    let page = query.page.unwrap_or(1).max(1);
    let page_size = query.page_size.unwrap_or(50).clamp(1, 100);
    let offset = (page - 1).saturating_mul(page_size);
    let mut records = Vec::new();
    let mut total = 0;

    if let Some(device_id) = query
        .device_id
        .as_deref()
        .filter(|id| !id.trim().is_empty())
    {
        let scope = if agent_id.is_some() {
            format!(" AND {DEVICE_SCOPE}")
        } else {
            String::new()
        };
        let count_sql = format!(
            "SELECT COUNT(*) AS total FROM download_records dr INNER JOIN devices d ON d.id = dr.device_id WHERE dr.device_id = ?{scope}"
        );
        let mut count_query = sql_query(count_sql).into_boxed().bind::<Text, _>(device_id);
        if let Some(agent_id) = agent_id.as_deref() {
            count_query = count_query.bind::<Text, _>(agent_id);
            count_query = count_query.bind::<Text, _>(agent_id);
        }
        total = count_query
            .get_result::<CountRow>(&mut conn)
            .map_err(actix_web::error::ErrorInternalServerError)?
            .total;

        let records_sql = format!(
            "SELECT dr.id, m.name AS material_name, dr.file_size, dr.download_status, dr.download_ip, dr.completed_at FROM download_records dr INNER JOIN devices d ON d.id = dr.device_id LEFT JOIN materials m ON m.id = dr.material_id WHERE dr.device_id = ?{scope} ORDER BY dr.completed_at DESC, dr.id DESC LIMIT ? OFFSET ?"
        );
        let mut records_query = sql_query(records_sql)
            .into_boxed()
            .bind::<Text, _>(device_id);
        if let Some(agent_id) = agent_id.as_deref() {
            records_query = records_query.bind::<Text, _>(agent_id);
            records_query = records_query.bind::<Text, _>(agent_id);
        }
        records = records_query
            .bind::<BigInt, _>(page_size)
            .bind::<BigInt, _>(offset)
            .load::<DownloadDetail>(&mut conn)
            .map_err(actix_web::error::ErrorInternalServerError)?;
    }

    Ok(HttpResponse::Ok().json(DownloadStatisticsResponse {
        devices,
        records,
        total,
        page,
        page_size,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn claims(role: &str, sub: &str) -> Claims {
        Claims {
            sub: sub.into(),
            username: "test".into(),
            role: role.into(),
            exp: 0,
            iat: 0,
            jti: None,
            typ: None,
            sid: None,
        }
    }

    #[test]
    fn agent_scope_cannot_be_overridden_by_query() {
        assert_eq!(
            scope_agent(&claims("agent", "agent-a"), Some("agent-b")),
            Some("agent-a".into())
        );
        assert_eq!(
            scope_agent(&claims("admin", "admin"), Some("agent-b")),
            Some("agent-b".into())
        );
        assert_eq!(scope_agent(&claims("admin", "admin"), None), None);
        assert_eq!(scope_agent(&claims("remote", "remote"), None), None);
    }
}
