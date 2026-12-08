use chrono::NaiveTime;
use diesel::prelude::*;
use serde::{Deserialize, Serialize};

use crate::schema::{
    agent_traffic_quotas, device_group_relations, device_playlist_bindings, download_records,
    group_playlist_bindings, materials, merchant_groups, playlist_materials, playlists,
};

// ==========================================
// 素材模型
// ==========================================

#[derive(
    Queryable, QueryableByName, Identifiable, Selectable, Serialize, Deserialize, Debug, Clone,
)]
#[diesel(table_name = materials)]
#[diesel(check_for_backend(diesel::mysql::Mysql))]
pub struct Material {
    pub id: String,
    pub material_code: String,
    pub name: String,
    pub description: Option<String>,
    pub file_type: String,
    pub file_size: i64,
    pub duration: i32,
    pub resolution: Option<String>,
    pub storage_key: String,
    pub storage_sha256: Option<String>,
    pub storage_backend: String,
    pub cdn_url: String,
    pub md5: String,
    pub category_id: Option<String>,
    pub industry_tags: Option<serde_json::Value>,
    pub device_models: Option<serde_json::Value>,
    pub layer_types: Option<serde_json::Value>,
    pub download_count: i32,
    pub total_traffic: i64,
    pub status: String,
    pub reviewed_by: Option<String>,
    pub reviewed_at: Option<i64>,
    pub review_comment: Option<String>,
    pub created_by: String,
    pub created_at: i64,
    pub updated_at: i64,
}

#[derive(Insertable, Debug)]
#[diesel(table_name = materials)]
pub struct NewMaterial {
    pub id: String,
    pub material_code: String,
    pub name: String,
    pub description: Option<String>,
    pub file_type: String,
    pub file_size: i64,
    pub duration: i32,
    pub resolution: Option<String>,
    pub storage_key: String,
    pub storage_sha256: Option<String>,
    pub storage_backend: String,
    pub cdn_url: String,
    pub md5: String,
    pub category_id: Option<String>,
    pub industry_tags: Option<serde_json::Value>,
    pub device_models: Option<serde_json::Value>,
    pub layer_types: Option<serde_json::Value>,
    pub download_count: i32,
    pub total_traffic: i64,
    pub status: String,
    pub reviewed_by: Option<String>,
    pub reviewed_at: Option<i64>,
    pub review_comment: Option<String>,
    pub created_by: String,
    pub created_at: i64,
    pub updated_at: i64,
}

// ==========================================
// 商家组模型
// ==========================================

#[derive(
    Queryable, QueryableByName, Identifiable, Selectable, Serialize, Deserialize, Debug, Clone,
)]
#[diesel(table_name = merchant_groups)]
#[diesel(check_for_backend(diesel::mysql::Mysql))]
pub struct MerchantGroup {
    pub id: String,
    pub agent_id: String,
    pub group_name: String,
    pub description: Option<String>,
    pub device_models: Option<serde_json::Value>,
    pub download_enabled: i8,
    pub traffic_quota: Option<i64>,
    pub traffic_used: i64,
    pub status: String,
    pub created_at: i64,
    pub updated_at: i64,
}

#[derive(Insertable, Debug)]
#[diesel(table_name = merchant_groups)]
pub struct NewMerchantGroup {
    pub id: String,
    pub agent_id: String,
    pub group_name: String,
    pub description: Option<String>,
    pub device_models: Option<serde_json::Value>,
    pub download_enabled: i8,
    pub traffic_quota: Option<i64>,
    pub traffic_used: i64,
    pub status: String,
    pub created_at: i64,
    pub updated_at: i64,
}

// ==========================================
// 设备-商家组关联模型
// ==========================================

#[derive(
    Queryable, QueryableByName, Identifiable, Selectable, Serialize, Deserialize, Debug, Clone,
)]
#[diesel(table_name = device_group_relations)]
#[diesel(check_for_backend(diesel::mysql::Mysql))]
pub struct DeviceGroupRelation {
    pub id: String,
    pub device_id: String,
    pub group_id: String,
    pub download_enabled: i8,
    pub traffic_quota: Option<i64>,
    pub traffic_used: i64,
    pub bound_at: i64,
    pub bound_by: Option<String>,
}

#[derive(Insertable)]
#[diesel(table_name = device_group_relations)]
pub struct NewDeviceGroupRelation {
    pub id: String,
    pub device_id: String,
    pub group_id: String,
    pub download_enabled: i8,
    pub traffic_quota: Option<i64>,
    pub traffic_used: i64,
    pub bound_at: i64,
    pub bound_by: Option<String>,
}

// ==========================================
// 播放列表模型
// ==========================================

#[derive(
    Queryable, QueryableByName, Identifiable, Selectable, Serialize, Deserialize, Debug, Clone,
)]
#[diesel(table_name = playlists)]
#[diesel(check_for_backend(diesel::mysql::Mysql))]
pub struct Playlist {
    pub id: String,
    pub group_id: String,
    pub playlist_name: String,
    pub layer_type: String,
    pub description: Option<String>,
    pub created_by: Option<String>,
    pub sort_order: i32,
    pub status: String,
    pub created_at: i64,
    pub updated_at: i64,
}

#[derive(Insertable)]
#[diesel(table_name = playlists)]
pub struct NewPlaylist {
    pub id: String,
    pub group_id: String,
    pub playlist_name: String,
    pub layer_type: String,
    pub description: Option<String>,
    pub created_by: Option<String>,
    pub sort_order: i32,
    pub status: String,
    pub created_at: i64,
    pub updated_at: i64,
}

// ==========================================
// 播放列表-素材关联模型
// ==========================================

#[derive(
    Queryable, QueryableByName, Identifiable, Selectable, Serialize, Deserialize, Debug, Clone,
)]
#[diesel(table_name = playlist_materials)]
#[diesel(check_for_backend(diesel::mysql::Mysql))]
pub struct PlaylistMaterial {
    pub id: String,
    pub playlist_id: String,
    pub material_id: String,
    pub sort_index: i32,
    pub play_mode: Option<String>,
    pub start_time: Option<NaiveTime>,
    pub end_time: Option<NaiveTime>,
    pub created_at: i64,
}

#[derive(Insertable)]
#[diesel(table_name = playlist_materials)]
pub struct NewPlaylistMaterial {
    pub id: String,
    pub playlist_id: String,
    pub material_id: String,
    pub sort_index: i32,
    pub play_mode: Option<String>,
    #[diesel(skip_insertion)]
    pub start_time: Option<NaiveTime>,
    #[diesel(skip_insertion)]
    pub end_time: Option<NaiveTime>,
    pub created_at: i64,
}

// ==========================================
// 设备-播放列表绑定模型
// ==========================================

#[derive(
    Queryable, QueryableByName, Identifiable, Selectable, Serialize, Deserialize, Debug, Clone,
)]
#[diesel(table_name = device_playlist_bindings)]
#[diesel(check_for_backend(diesel::mysql::Mysql))]
pub struct DevicePlaylistBinding {
    pub id: String,
    pub device_id: String,
    pub playlist_id: String,
    pub layer_type: String,
    pub bound_at: i64,
    pub bound_by: Option<String>,
}

#[derive(Insertable)]
#[diesel(table_name = device_playlist_bindings)]
pub struct NewDevicePlaylistBinding {
    pub id: String,
    pub device_id: String,
    pub playlist_id: String,
    pub layer_type: String,
    pub bound_at: i64,
    pub bound_by: Option<String>,
}

// ==========================================
// 下载记录模型
// ==========================================

#[derive(
    Queryable, QueryableByName, Identifiable, Selectable, Serialize, Deserialize, Debug, Clone,
)]
#[diesel(table_name = download_records)]
#[diesel(check_for_backend(diesel::mysql::Mysql))]
pub struct DownloadRecord {
    pub id: String,
    pub device_id: String,
    pub material_id: String,
    pub file_size: i64,
    pub download_status: String,
    pub download_ip: Option<String>,
    pub completed_at: i64,
    pub created_at: i64,
}

#[derive(Insertable)]
#[diesel(table_name = download_records)]
pub struct NewDownloadRecord {
    pub id: String,
    pub device_id: String,
    pub material_id: String,
    pub file_size: i64,
    pub download_status: String,
    pub download_ip: Option<String>,
    pub completed_at: i64,
    pub created_at: i64,
}

// ==========================================
// 代理商流量配额模型
// ==========================================

#[derive(
    Queryable, QueryableByName, Identifiable, Selectable, Serialize, Deserialize, Debug, Clone,
)]
#[diesel(table_name = agent_traffic_quotas)]
#[diesel(check_for_backend(diesel::mysql::Mysql))]
pub struct AgentTrafficQuota {
    pub id: String,
    pub agent_id: String,
    pub total_quota: i64,
    pub used_quota: i64,
    pub quota_period: Option<String>,
    pub period_start: Option<i64>,
    pub period_end: Option<i64>,
    pub download_enabled: i8,
    pub created_at: i64,
    pub updated_at: i64,
}

#[derive(Insertable)]
#[diesel(table_name = agent_traffic_quotas)]
pub struct NewAgentTrafficQuota {
    pub id: String,
    pub agent_id: String,
    pub total_quota: i64,
    pub used_quota: i64,
    pub quota_period: Option<String>,
    pub period_start: Option<i64>,
    pub period_end: Option<i64>,
    pub download_enabled: i8,
    pub created_at: i64,
    pub updated_at: i64,
}

#[derive(
    Queryable, QueryableByName, Identifiable, Selectable, Serialize, Deserialize, Debug, Clone,
)]
#[diesel(table_name = group_playlist_bindings)]
#[diesel(check_for_backend(diesel::mysql::Mysql))]
pub struct GroupPlaylistBinding {
    pub id: String,
    pub group_id: String,
    pub playlist_id: String,
    pub layer_type: String,
    pub device_model: Option<String>,
    pub bound_at: i64,
}

#[derive(Insertable)]
#[diesel(table_name = group_playlist_bindings)]
pub struct NewGroupPlaylistBinding {
    pub id: String,
    pub group_id: String,
    pub playlist_id: String,
    pub layer_type: String,
    pub device_model: Option<String>,
    pub bound_at: i64,
}
