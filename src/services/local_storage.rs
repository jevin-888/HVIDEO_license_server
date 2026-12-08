use actix_files::NamedFile;
use actix_web::{web, HttpRequest, Result};
use jsonwebtoken::{decode, encode, DecodingKey, EncodingKey, Header, Validation};
use serde::{Deserialize, Serialize};
use std::path::{Component, Path, PathBuf};

#[derive(Clone)]
pub struct LocalStorage {
    pub root: PathBuf,
    pub base_url: String,
}

#[derive(Serialize, Deserialize)]
pub struct FileTicket {
    pub typ: String,
    pub sub: String,
    pub key: String,
    pub size: u64,
    pub md5: String,
    pub sha256: String,
    pub exp: usize,
}

impl LocalStorage {
    pub fn load() -> anyhow::Result<Self> {
        let root = PathBuf::from(
            std::env::var("MATERIAL_STORAGE_DIR").unwrap_or_else(|_| "/var/www/materials".into()),
        );
        std::fs::create_dir_all(&root)?;
        let base_url = std::env::var("SERVER_BASE_URL")?
            .trim_end_matches('/')
            .to_string();
        let parsed = reqwest::Url::parse(&base_url)?;
        anyhow::ensure!(
            matches!(parsed.scheme(), "http" | "https") && parsed.host_str().is_some(),
            "Invalid SERVER_BASE_URL"
        );
        Ok(Self {
            root: root.canonicalize()?,
            base_url,
        })
    }
    pub fn path(&self, key: &str) -> anyhow::Result<PathBuf> {
        anyhow::ensure!(
            !key.is_empty()
                && !key.contains('\\')
                && !key.contains(':')
                && Path::new(key)
                    .components()
                    .all(|c| matches!(c, Component::Normal(_))),
            "Invalid storage key"
        );
        let path = self.root.join(key).canonicalize()?;
        anyhow::ensure!(
            path.starts_with(&self.root) && path.is_file(),
            "Invalid storage path"
        );
        Ok(path)
    }
    pub fn encode(ticket: &FileTicket) -> anyhow::Result<String> {
        let secret = crate::auth::secret().map_err(anyhow::Error::msg)?;
        Ok(encode(
            &Header::default(),
            ticket,
            &EncodingKey::from_secret(secret.as_bytes()),
        )?)
    }
    pub fn decode(token: &str, kind: &str) -> anyhow::Result<FileTicket> {
        let secret = crate::auth::secret().map_err(anyhow::Error::msg)?;
        let ticket = decode::<FileTicket>(
            token,
            &DecodingKey::from_secret(secret.as_bytes()),
            &Validation::default(),
        )?
        .claims;
        anyhow::ensure!(ticket.typ == kind, "Invalid file ticket type");
        Ok(ticket)
    }
    pub fn build_url(&self, key: &str) -> anyhow::Result<String> {
        let mut url = reqwest::Url::parse(&format!("{}/api/material-files/", self.base_url))?;
        url.path_segments_mut()
            .map_err(|_| anyhow::anyhow!("Invalid base URL"))?
            .pop_if_empty()
            .extend(key.split('/'));
        Ok(url.into())
    }
    pub fn signed_url(&self, key: &str, seconds: i64) -> anyhow::Result<String> {
        self.path(key)?;
        let token = Self::encode(&FileTicket {
            typ: "material-download".into(),
            sub: String::new(),
            key: key.into(),
            size: 0,
            md5: String::new(),
            sha256: String::new(),
            exp: (chrono::Utc::now().timestamp() + seconds) as usize,
        })?;
        Ok(format!("{}?token={token}", self.build_url(key)?))
    }
    pub async fn delete(&self, key: &str) -> anyhow::Result<()> {
        let path = self.path(key)?;
        tokio::fs::remove_file(&path).await?;
        if let Some(parent) = path.parent() {
            if parent != self.root {
                let _ = tokio::fs::remove_dir(parent).await;
            }
        }
        Ok(())
    }
}

#[derive(Deserialize)]
pub struct DownloadQuery {
    token: String,
}

pub async fn download(
    storage: web::Data<LocalStorage>,
    key: web::Path<String>,
    query: web::Query<DownloadQuery>,
    req: HttpRequest,
) -> Result<actix_web::HttpResponse> {
    let ticket = LocalStorage::decode(&query.token, "material-download")
        .map_err(actix_web::error::ErrorUnauthorized)?;
    if ticket.key != key.as_str() {
        return Err(actix_web::error::ErrorForbidden("下载凭证不匹配"));
    }
    let path = storage
        .path(&key)
        .map_err(actix_web::error::ErrorNotFound)?;
    let file = NamedFile::open_async(path).await?;
    let mut response = file.into_response(&req);
    response.headers_mut().insert(
        actix_web::http::header::X_CONTENT_TYPE_OPTIONS,
        actix_web::http::header::HeaderValue::from_static("nosniff"),
    );
    Ok(response)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rejects_traversal_and_encodes_file_urls() {
        let root = tempfile::tempdir().unwrap();
        let storage = LocalStorage {
            root: root.path().canonicalize().unwrap(),
            base_url: "http://localhost:8080".into(),
        };
        for key in ["../outside", "/etc/passwd", "C:\\test", "a/../../b"] {
            assert!(storage.path(key).is_err());
        }
        assert_eq!(
            storage.build_url("x/中文.mp4").unwrap(),
            "http://localhost:8080/api/material-files/x/%E4%B8%AD%E6%96%87.mp4"
        );
    }
}
