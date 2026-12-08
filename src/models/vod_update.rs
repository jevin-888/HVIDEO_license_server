use diesel::prelude::*;
use serde::{Deserialize, Serialize};

use crate::schema::{cloud_vod_songs, vod_update_files, vod_update_packages};

#[derive(
    Queryable, QueryableByName, Identifiable, Selectable, Serialize, Deserialize, Debug, Clone,
)]
#[diesel(table_name = vod_update_packages)]
#[diesel(check_for_backend(diesel::mysql::Mysql))]
pub struct VodUpdatePackage {
    pub id: String,
    pub package_name: String,
    pub package_type: String,
    pub version_code: i64,
    pub status: String,
    pub description: Option<String>,
    pub source_file_count: i32,
    pub video_file_count: i32,
    pub song_count: i32,
    pub total_size: i64,
    pub published_at: Option<i64>,
    pub created_by: Option<String>,
    pub created_at: i64,
    pub updated_at: i64,
    pub target_scope: String,
    pub target_machines: Option<serde_json::Value>,
}

#[derive(Insertable, Debug)]
#[diesel(table_name = vod_update_packages)]
pub struct NewVodUpdatePackage {
    pub id: String,
    pub package_name: String,
    pub package_type: String,
    pub version_code: i64,
    pub status: String,
    pub description: Option<String>,
    pub source_file_count: i32,
    pub video_file_count: i32,
    pub song_count: i32,
    pub total_size: i64,
    pub published_at: Option<i64>,
    pub created_by: Option<String>,
    pub created_at: i64,
    pub updated_at: i64,
    pub target_scope: String,
    pub target_machines: Option<serde_json::Value>,
}

#[derive(
    Queryable, QueryableByName, Identifiable, Selectable, Serialize, Deserialize, Debug, Clone,
)]
#[diesel(table_name = vod_update_files)]
#[diesel(check_for_backend(diesel::mysql::Mysql))]
pub struct VodUpdateFile {
    pub id: String,
    pub package_id: Option<String>,
    pub file_role: String,
    pub file_name: String,
    pub storage_path: String,
    pub download_url: String,
    pub file_size: i64,
    pub md5: String,
    pub sha256: Option<String>,
    pub import_status: String,
    pub imported_at: Option<i64>,
    pub created_at: i64,
    pub updated_at: i64,
}

#[derive(Insertable, Debug)]
#[diesel(table_name = vod_update_files)]
pub struct NewVodUpdateFile {
    pub id: String,
    pub package_id: Option<String>,
    pub file_role: String,
    pub file_name: String,
    pub storage_path: String,
    pub download_url: String,
    pub file_size: i64,
    pub md5: String,
    pub sha256: Option<String>,
    pub import_status: String,
    pub imported_at: Option<i64>,
    pub created_at: i64,
    pub updated_at: i64,
}

#[derive(
    Queryable, QueryableByName, Identifiable, Selectable, Serialize, Deserialize, Debug, Clone,
)]
#[diesel(table_name = cloud_vod_songs)]
#[diesel(check_for_backend(diesel::mysql::Mysql))]
pub struct CloudVodSong {
    pub id: String,
    pub package_id: String,
    pub source_file_id: String,
    pub song_no: String,
    pub song_name: String,
    pub singer_name: Option<String>,
    pub song_path: Option<String>,
    pub video_file_name: Option<String>,
    pub raw_line: Option<String>,
    pub created_at: i64,
    pub updated_at: i64,
}

#[derive(Insertable, Debug)]
#[diesel(table_name = cloud_vod_songs)]
pub struct NewCloudVodSong {
    pub id: String,
    pub package_id: String,
    pub source_file_id: String,
    pub song_no: String,
    pub song_name: String,
    pub singer_name: Option<String>,
    pub song_path: Option<String>,
    pub video_file_name: Option<String>,
    pub raw_line: Option<String>,
    pub created_at: i64,
    pub updated_at: i64,
}
