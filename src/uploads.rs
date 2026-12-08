use actix_multipart::Multipart;
use actix_web::{web, Error, HttpRequest};
use futures::TryStreamExt;
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};
use tokio::io::AsyncWriteExt;

static UPLOADS: tokio::sync::Semaphore = tokio::sync::Semaphore::const_new(2);

pub struct Upload {
    pub filename: String,
    pub relative_path: String,
    pub path: PathBuf,
    pub size: u64,
    pub md5: String,
    pub sha256: String,
}

pub(crate) fn file_name(value: &str) -> Result<String, Error> {
    if value.is_empty()
        || value.len() > 180
        || value == "."
        || value == ".."
        || value.chars().any(|c| {
            c.is_control() || matches!(c, '/' | '\\' | ':' | '<' | '>' | '"' | '|' | '?' | '*')
        })
    {
        return Err(actix_web::error::ErrorBadRequest("非法文件名"));
    }
    Ok(value.replace(' ', "_"))
}

pub async fn receive(
    req: &HttpRequest,
    payload: web::Payload,
    root: &Path,
    limit: u64,
) -> Result<Upload, Error> {
    let _permit = UPLOADS
        .try_acquire()
        .map_err(|_| actix_web::error::ErrorTooManyRequests("上传任务繁忙"))?;
    let io_error = actix_web::error::ErrorInternalServerError;
    tokio::fs::create_dir_all(root).await.map_err(io_error)?;
    let temp = tempfile::NamedTempFile::new_in(root).map_err(io_error)?;
    let mut output = tokio::fs::File::from_std(temp.as_file().try_clone().map_err(io_error)?);
    let mut multipart = Multipart::new(req.headers(), payload);
    let mut name = None;
    let mut size = 0u64;
    let mut sha = Sha256::new();
    let mut md5 = md5::Context::new();
    while let Some(mut field) = multipart.try_next().await? {
        if field.content_disposition().get_name() != Some("file") || name.is_some() {
            return Err(actix_web::error::ErrorBadRequest(
                "只允许上传一个 file 字段",
            ));
        }
        name = Some(file_name(
            field
                .content_disposition()
                .get_filename()
                .ok_or_else(|| actix_web::error::ErrorBadRequest("缺少文件名"))?,
        )?);
        while let Some(chunk) = field.try_next().await? {
            size = size
                .checked_add(chunk.len() as u64)
                .ok_or_else(|| actix_web::error::ErrorPayloadTooLarge("文件过大"))?;
            if size > limit {
                return Err(actix_web::error::ErrorPayloadTooLarge("文件超过上传限制"));
            }
            sha.update(&chunk);
            md5.consume(&chunk);
            output.write_all(&chunk).await.map_err(io_error)?;
        }
    }
    if size == 0 {
        return Err(actix_web::error::ErrorBadRequest("没有接收到文件数据"));
    }
    output.flush().await.map_err(io_error)?;
    drop(output);
    let filename = name.ok_or_else(|| actix_web::error::ErrorBadRequest("缺少文件"))?;
    let directory = uuid::Uuid::new_v4().to_string();
    tokio::fs::create_dir(root.join(&directory))
        .await
        .map_err(io_error)?;
    let relative_path = format!("{directory}/{filename}");
    let path = root.join(&relative_path);
    if let Err(e) = temp.persist(&path) {
        let _ = tokio::fs::remove_dir(root.join(directory)).await;
        return Err(io_error(e.into()));
    }
    Ok(Upload {
        filename,
        relative_path,
        path,
        size,
        md5: format!("{:x}", md5.compute()),
        sha256: format!("{:x}", sha.finalize()),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rejects_paths_and_preserves_apk_names() {
        for name in ["../a.apk", "a/b.apk", "C:\\a.apk", "..", "", "a\nb"] {
            assert!(file_name(name).is_err());
        }
        assert_eq!(
            file_name("hsvj-engine-1.7.3-hw81.apk").unwrap(),
            "hsvj-engine-1.7.3-hw81.apk"
        );
    }
    #[actix_web::test]
    async fn oversized_upload_is_rejected_and_temp_file_removed() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().to_owned();
        let app = actix_web::test::init_service(actix_web::App::new().route(
            "/",
            web::post().to(move |req: HttpRequest, payload: web::Payload| {
                let root = root.clone();
                async move {
                    receive(&req, payload, &root, 3)
                        .await
                        .map(|_| actix_web::HttpResponse::Ok().finish())
                }
            }),
        ))
        .await;
        let req = actix_web::test::TestRequest::post().uri("/").insert_header(("Content-Type", "multipart/form-data; boundary=x"))
            .set_payload("--x\r\nContent-Disposition: form-data; name=\"file\"; filename=\"a.apk\"\r\n\r\n1234\r\n--x--\r\n").to_request();
        assert_eq!(actix_web::test::call_service(&app, req).await.status(), 413);
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 0);
    }
}
