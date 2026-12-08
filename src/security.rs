use crate::{
    auth::Claims,
    db::{DbConnection, DbPool},
    schema::{devices, materials, merchant_groups},
};
use actix_web::{
    body::{EitherBody, MessageBody},
    dev::{ServiceRequest, ServiceResponse},
    middleware::Next,
    web, Error, HttpMessage, HttpResponse,
};
use diesel::prelude::*;

fn denied() -> HttpResponse {
    HttpResponse::Forbidden().json(serde_json::json!({"code":403,"message":"无权操作该资源"}))
}

pub fn is_public(method: &str, path: &str) -> bool {
    match method {
        "GET" | "HEAD" => {
            matches!(
                path,
                "/health"
                    | "/favicon.ico"
                    | "/admin"
                    | "/admin/"
                    | "/server-updates"
                    | "/server-licenses"
                    | "/player-licenses"
                    | "/h265"
                    | "/api/h265/releases"
                    | "/auth/login"
                    | "/api/device/license-status"
                    | "/api/player-license/resolve"
            ) || (path.starts_with("/api/h265/releases/")
                && path.ends_with("/download")
                && path.split('/').count() == 6)
                || path.starts_with("/api/material-files/")
                || path.starts_with("/downloads/")
                || path.starts_with("/api/config/")
                || path
                    .strip_prefix("/admin-assets/")
                    .is_some_and(|key| crate::browser_assets::asset(key).is_some())
        }
        "POST" => matches!(
            path,
            "/auth/login"
                | "/auth/refresh"
                | "/api/device/register"
                | "/api/device/sync"
                | "/api/device/report-download"
                | "/api/version/check"
                | "/api/server-license/resolve"
                | "/api/matrix-node-license/resolve"
                | "/api/h265/resolve"
                | "/api/server-update-records/report"
                | "/api/server-update-records/sync-deletions"
        ),
        _ => false,
    }
}

pub fn require_group(
    claims: &Claims,
    conn: &mut DbConnection,
    id: &str,
) -> Result<(), HttpResponse> {
    let owner = merchant_groups::table
        .find(id)
        .select(merchant_groups::agent_id)
        .first::<String>(conn)
        .optional()
        .map_err(|_| HttpResponse::InternalServerError().finish())?;
    if owner.is_none() {
        return Err(HttpResponse::NotFound().finish());
    }
    if claims.role == "admin" || (claims.role == "agent" && owner.as_deref() == Some(&claims.sub)) {
        Ok(())
    } else {
        Err(denied())
    }
}

pub fn require_device(
    claims: &Claims,
    conn: &mut DbConnection,
    id: &str,
) -> Result<(), HttpResponse> {
    let owner = devices::table
        .find(id)
        .select(devices::agent_id)
        .first::<Option<String>>(conn)
        .optional()
        .map_err(|_| HttpResponse::InternalServerError().finish())?;
    if owner.is_none() {
        return Err(HttpResponse::NotFound().finish());
    }
    if claims.role == "admin"
        || (claims.role == "agent" && owner.flatten().as_deref() == Some(&claims.sub))
    {
        Ok(())
    } else {
        Err(denied())
    }
}

fn authorize(req: &ServiceRequest) -> Result<Claims, HttpResponse> {
    let pool = req
        .app_data::<web::Data<DbPool>>()
        .ok_or_else(|| HttpResponse::ServiceUnavailable().finish())?;
    // Reject missing/wrong-type tokens before acquiring a database connection.
    let token = crate::auth::extract_token_from_header(
        req.headers()
            .get("Authorization")
            .and_then(|v| v.to_str().ok()),
    )
    .ok_or_else(|| HttpResponse::Unauthorized().finish())?;
    crate::auth::JwtUtils::validate_token(&token)
        .map_err(|_| HttpResponse::Unauthorized().finish())?;
    let mut conn = pool
        .get()
        .map_err(|_| HttpResponse::ServiceUnavailable().finish())?;
    let claims = crate::handlers::legacy_handlers::require_auth(req.request(), &mut conn)?;
    let path = req.path();
    // Only the existing player-grant endpoints accept explicitly delegated agents.
    // Each handler rechecks the live display switch and device ownership.
    let player_grant = (path == "/api/admin/player-licenses"
        && matches!(req.method().as_str(), "GET" | "POST"))
        || (path.starts_with("/api/admin/player-licenses/")
            && path.ends_with("/file")
            && path.split('/').count() == 6
            && req.method() == "GET");
    if player_grant && claims.role != "admin" {
        let permission =
            crate::agent_player_permissions::get_in_transaction(&mut conn, &claims.sub)
                .map_err(|_| HttpResponse::InternalServerError().finish())?;
        if claims.role != "agent" || !permission.enabled {
            return Err(denied());
        }
    }
    let admin = (path.starts_with("/api/admin/") && !player_grant)
        || (path.starts_with("/api/config/") && req.method() != "GET");
    if admin && claims.role != "admin" {
        return Err(denied());
    }
    let parts: Vec<_> = path.trim_matches('/').split('/').collect();
    if parts.get(1).is_some_and(|v| {
        matches!(
            *v,
            "merchant-groups" | "playlists" | "materials" | "devices"
        )
    }) && claims.role != "admin"
        && claims.role != "agent"
    {
        return Err(denied());
    }
    if parts.get(1) == Some(&"merchant-groups") && parts.len() >= 3 && parts[2] != "unbound" {
        require_group(&claims, &mut conn, parts[2])?;
        if parts.get(3) == Some(&"devices") && parts.len() >= 5 {
            require_device(&claims, &mut conn, parts[4])?;
        }
    }
    if parts.get(1) == Some(&"devices") && parts.len() >= 3 {
        require_device(&claims, &mut conn, parts[2])?;
    }
    if parts.get(1) == Some(&"materials")
        && parts.len() >= 3
        && !matches!(parts[2], "upload" | "statistics")
    {
        let (owner, status) = materials::table
            .find(parts[2])
            .select((materials::created_by, materials::status))
            .first::<(String, String)>(&mut conn)
            .optional()
            .map_err(|_| HttpResponse::InternalServerError().finish())?
            .ok_or_else(|| HttpResponse::NotFound().finish())?;
        if claims.role != "admin"
            && owner != claims.sub
            && (req.method() == "DELETE" || status != "approved")
        {
            return Err(denied());
        }
    }
    Ok(claims)
}

pub async fn guard<B: MessageBody + 'static>(
    req: ServiceRequest,
    next: Next<B>,
) -> Result<ServiceResponse<EitherBody<B>>, Error> {
    if crate::cloud_license::protected_path(req.path()) {
        let proof = req
            .headers()
            .get("X-HVideo-Server-License")
            .and_then(|h| h.to_str().ok())
            .unwrap_or("");
        let grant = crate::cloud_license::verify(proof, chrono::Utc::now().timestamp());
        if let Ok(machine) = grant {
            req.extensions_mut().insert(crate::vod_audience::ServerIdentity(machine));
        } else {
            // Management users retain preview/download access with their normal admin token.
            match authorize(&req) {
                Ok(claims) if claims.role == "admin" => {
                    req.extensions_mut().insert(claims);
                }
                _ => {
                    return Ok(req
                        .into_response(HttpResponse::Forbidden().json(serde_json::json!({
                            "code":403,"message":"云端更新未授权或已到期，请导入有效的服务器授权"
                        })))
                        .map_into_right_body())
                }
            }
        }
    } else if !is_public(req.method().as_str(), req.path()) {
        match authorize(&req) {
            Ok(claims) => {
                req.extensions_mut().insert(claims);
            }
            Err(response) => return Ok(req.into_response(response).map_into_right_body()),
        }
    }
    let cloud_delivery = crate::cloud_license::protected_path(req.path());
    let mut response = next.call(req).await?.map_into_left_body();
    if cloud_delivery {
        response.headers_mut().insert(actix_web::http::header::CACHE_CONTROL,
            actix_web::http::header::HeaderValue::from_static("private, no-store"));
    }
    Ok(response)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn management_writes_are_never_public() {
        for path in [
            "/api/admin/versions",
            "/api/admin/apk-upload",
            "/api/materials/upload",
            "/api/materials/x",
            "/api/config/device-models",
            "/api/merchant-groups/x",
            "/api/devices/x/playlists",
        ] {
            for method in ["POST", "PUT", "PATCH", "DELETE"] {
                assert!(!is_public(method, path), "{method} {path}");
            }
        }
        assert!(is_public("POST", "/api/version/check"));
        assert!(is_public("GET", "/api/config/all"));
        assert!(!is_public("GET", "/api/vod-updates/catalog"));
        assert!(!is_public("POST", "/api/vod-updates/catalog"));
        let asset = "/admin-assets/ffmpeg-0.12.10/814.ffmpeg.js";
        assert!(is_public("GET", asset));
        assert!(is_public("HEAD", asset));
        for method in ["POST", "PUT", "PATCH", "DELETE"] {
            assert!(!is_public(method, asset));
        }
        assert!(!is_public("GET", "/admin-assets/missing.js"));
        assert!(!is_public(
            "GET",
            "/admin-assets/../secrets/server-license.key"
        ));
    }
}
