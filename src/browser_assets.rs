//! Versioned, embedded browser dependencies. No CDN or filesystem paths are exposed.
use actix_web::{web, HttpResponse};

pub fn asset(key: &str) -> Option<(&'static str, &'static [u8])> {
    let javascript = "text/javascript; charset=utf-8";
    match key {
        "fflate-0.8.2/fflate.js" => Some((
            javascript,
            include_bytes!("vendor/fflate-0.8.2/fflate.js"),
        )),
        "crypto-js-4.1.1/crypto-js.js" => Some((
            javascript,
            include_bytes!("vendor/crypto-js-4.1.1/crypto-js.js"),
        )),
        "ffmpeg-0.12.10/ffmpeg.js" => Some((
            javascript,
            include_bytes!("vendor/ffmpeg-0.12.10/ffmpeg.js"),
        )),
        "ffmpeg-0.12.10/814.ffmpeg.js" => Some((
            javascript,
            include_bytes!("vendor/ffmpeg-0.12.10/814.ffmpeg.js"),
        )),
        "ffmpeg-util-0.12.1/index.js" => Some((
            javascript,
            include_bytes!("vendor/ffmpeg-util-0.12.1/index.js"),
        )),
        "ffmpeg-core-0.12.6/ffmpeg-core.js" => Some((
            javascript,
            include_bytes!("vendor/ffmpeg-core-0.12.6/ffmpeg-core.js"),
        )),
        "ffmpeg-core-0.12.6/ffmpeg-core.wasm" => Some((
            "application/wasm",
            include_bytes!("vendor/ffmpeg-core-0.12.6/ffmpeg-core.wasm"),
        )),
        _ => None,
    }
}

pub async fn serve(key: web::Path<String>) -> HttpResponse {
    match asset(&key) {
        Some((content_type, bytes)) => HttpResponse::Ok()
            .content_type(content_type)
            .insert_header(("Cache-Control", "public, max-age=31536000, immutable"))
            .insert_header(("X-Content-Type-Options", "nosniff"))
            .body(web::Bytes::from_static(bytes)),
        None => HttpResponse::NotFound().finish(),
    }
}

pub fn configure(cfg: &mut web::ServiceConfig) {
    cfg.service(
        web::resource("/admin-assets/{key:.*}")
            .route(web::get().to(serve))
            .route(web::head().to(serve)),
    );
}

// Use the configured public URL, rather than trusting client-supplied proxy headers.
pub fn supports_isolation(base_url: &str) -> bool {
    let Ok(url) = reqwest::Url::parse(base_url) else {
        return false;
    };
    if url.scheme() == "https" {
        return true;
    }
    if url.scheme() != "http" {
        return false;
    }
    let host = url.host_str().unwrap_or("");
    host == "localhost"
        || host.ends_with(".localhost")
        || host
            .trim_matches(['[', ']'])
            .parse::<std::net::IpAddr>()
            .is_ok_and(|ip| ip.is_loopback())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn isolation_requires_a_trustworthy_configured_origin() {
        for url in [
            "https://admin.example.com",
            "http://localhost:8080",
            "http://127.0.0.1:8080",
            "http://[::1]:8080",
            "http://a.localhost",
        ] {
            assert!(supports_isolation(url), "{url}");
        }
        for url in [
            "http://60.205.127.117:8080",
            "http://192.168.2.10",
            "http://localhost.example.com",
            "http://example.com",
            "ftp://localhost",
            "invalid",
        ] {
            assert!(!supports_isolation(url), "{url}");
        }
    }
    #[actix_web::test]
    async fn serves_only_packaged_assets_with_correct_types() {
        let app = actix_web::test::init_service(actix_web::App::new().configure(configure)).await;
        for (key, kind) in [
            ("crypto-js-4.1.1/crypto-js.js", "text/javascript"),
            ("ffmpeg-0.12.10/814.ffmpeg.js", "text/javascript"),
            ("ffmpeg-core-0.12.6/ffmpeg-core.wasm", "application/wasm"),
        ] {
            let request = actix_web::test::TestRequest::get()
                .uri(&format!("/admin-assets/{key}"))
                .to_request();
            let response = actix_web::test::call_service(&app, request).await;
            assert_eq!(response.status(), 200);
            assert!(response
                .headers()
                .get("Content-Type")
                .unwrap()
                .to_str()
                .unwrap()
                .starts_with(kind));
            assert_eq!(
                response.headers().get("X-Content-Type-Options").unwrap(),
                "nosniff"
            );
            let bytes = actix_web::test::read_body(response).await;
            assert_eq!(bytes.as_ref(), asset(key).unwrap().1);
            let request = actix_web::test::TestRequest::default()
                .method(actix_web::http::Method::HEAD)
                .uri(&format!("/admin-assets/{key}"))
                .to_request();
            let response = actix_web::test::call_service(&app, request).await;
            assert_eq!(response.status(), 200);
            assert!(response
                .headers()
                .get("Content-Type")
                .unwrap()
                .to_str()
                .unwrap()
                .starts_with(kind));
        }
        for key in [
            "../secrets/server-license.key",
            "ffmpeg-0.12.10/missing.js",
            "crypto-js-4.1.1/LICENSE",
        ] {
            assert!(asset(key).is_none());
        }
    }
}
