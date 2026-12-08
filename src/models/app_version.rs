use crate::schema::app_versions;
use diesel::{Insertable, Queryable};
use serde::{Deserialize, Serialize};

/// App版本信息
#[derive(Queryable, Serialize, Deserialize, Debug, Clone)]
#[diesel(table_name = app_versions)]
pub struct AppVersion {
    pub id: String,
    pub version_name: String,
    pub version_code: i32,
    pub hardware: String,
    pub signing_sha256: Option<String>,
    pub target_scope: String,
    pub target_id: Option<String>,
    pub target_ids: Option<serde_json::Value>,
    pub device_model: Option<String>,
    pub download_url: String,
    pub file_size: i64,
    pub md5: String,
    pub sha256: Option<String>,
    pub release_notes: Option<String>,
    pub force_update: i8,
    pub min_supported_version: Option<i32>,
    pub status: String,
    pub published_at: Option<i64>,
    pub created_by: Option<String>,
    pub created_at: i64,
    pub updated_at: i64,
}

/// 新建版本
#[derive(Insertable, Deserialize, Debug)]
#[diesel(table_name = app_versions)]
pub struct NewAppVersion {
    pub id: String,
    pub version_name: String,
    pub version_code: i32,
    pub hardware: String,
    pub signing_sha256: Option<String>,
    pub target_scope: String,
    pub target_id: Option<String>,
    pub target_ids: Option<serde_json::Value>,
    pub device_model: Option<String>,
    pub download_url: String,
    pub file_size: i64,
    pub md5: String,
    pub sha256: Option<String>,
    pub release_notes: Option<String>,
    pub force_update: i8,
    pub min_supported_version: Option<i32>,
    pub status: String,
    pub published_at: Option<i64>,
    pub created_by: Option<String>,
    pub created_at: i64,
    pub updated_at: i64,
}

/// 版本检查响应（App端使用）
#[derive(Serialize, Debug)]
pub struct VersionCheckResponse {
    pub version_name: String,
    pub version_code: i32,
    pub hardware: String,
    pub signing_sha256: Option<String>,
    pub target_scope: String,
    pub target_id: Option<String>,
    pub target_ids: Option<serde_json::Value>,
    pub device_model: Option<String>,
    pub download_url: String,
    pub file_size: i64,
    pub md5: String,
    pub sha256: Option<String>,
    pub release_notes: String,
    pub force_update: bool,
    pub min_supported_version: Option<i32>,
    pub has_update: bool,
}

/// 版本列表响应
#[derive(Serialize, Debug)]
pub struct VersionListResponse {
    pub versions: Vec<AppVersion>,
    pub total: i64,
    pub page: i64,
    pub page_size: i64,
}
