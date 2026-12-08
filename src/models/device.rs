use diesel::prelude::*;
use serde::{Deserialize, Serialize};

#[derive(Debug, Serialize, Deserialize, Queryable, Identifiable, Selectable)]
#[diesel(table_name = crate::schema::devices)]
pub struct Device {
    pub id: String,
    pub serial: String,
    pub fingerprint: String,
    pub model: Option<String>,
    pub source: String, // terminal, manual, import
    pub agent_id: Option<String>,
    pub bound_at: Option<i64>,
    pub remark: Option<String>,
    pub created_at: i64,
    pub updated_at: i64,
    pub mac: Option<String>,
    pub last_seen_at: Option<i64>,
    pub license_start: Option<i64>,
    pub license_expiry: Option<i64>,
    pub status: String,
    pub is_online: i8,
    pub lan_ip: Option<String>,
    pub web_port: Option<i32>,
    pub device_name: Option<String>,
    pub remote_port: Option<i32>,
    pub remote_url: Option<String>,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct CreateDeviceRequest {
    pub serial: String,
    pub fingerprint: String,
    pub model: Option<String>,
    pub remark: Option<String>,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct RegisterDeviceRequest {
    pub version: i32,
    pub export_time: i64,
    pub device: DeviceInfo,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct DeviceInfo {
    pub model: String,
    pub serial: String,
    pub cpu_serial: String,
    pub storage_serial: String,
    pub mac: String,
    pub fingerprint: String,
    /// 授权开始时间(unix ts)，终端可选上报
    #[serde(default)]
    pub license_start: Option<i64>,
    /// 授权到期时间(unix ts)，终端可选上报
    #[serde(default)]
    pub license_expiry: Option<i64>,
    /// 本机持有的签名授权文件，用于把本地授权同步到云端
    #[serde(default)]
    pub license_content: Option<String>,
    #[serde(default)]
    pub license_modules: Option<Vec<String>>,
    #[serde(default)]
    pub license_enabled_layers: Option<Vec<i32>>,
    #[serde(default)]
    pub license_input_channel_count: Option<i32>,
    #[serde(default)]
    pub license_usage_mode: Option<String>,
    #[serde(default)]
    pub license_source: Option<String>,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct DeviceInfoForAgent {
    pub device_id: String,
    pub serial: String,
    pub fingerprint: String,
    pub model: Option<String>,
    pub mac: Option<String>,
    pub bound_at: Option<String>,
    pub license_start: Option<String>,
    pub license_expiry: Option<String>,
    pub last_seen_at: Option<String>,
    pub status: String,
    pub is_online: i8,
    pub lan_ip: Option<String>,
    pub web_port: Option<i32>,
    pub device_name: Option<String>,
    pub remote_port: Option<i32>,
    pub remote_url: Option<String>,
    /// 远程访问是否在线：优先跟随云端设备在线状态
    pub remote_online: bool,
    pub remote_connected: bool,
    pub remark: Option<String>,
    pub group_id: Option<String>,
    pub group_name: Option<String>,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct CheckDeviceOwnershipRequest {
    pub serial: Option<String>,
    pub fingerprint: Option<String>,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct CheckDeviceOwnershipResponse {
    pub belongs: bool,
    pub device: Option<DeviceInfoForAgent>,
}

/// 管理员设备列表单项（含 agent_name、在线状态、MAC、授权日期）
#[derive(Debug, Serialize, Deserialize)]
pub struct DeviceItemForAdmin {
    pub id: String,
    pub serial: String,
    pub fingerprint: String,
    pub model: Option<String>,
    pub source: String,
    pub agent_id: Option<String>,
    pub agent_name: Option<String>,
    pub bound_at: Option<i64>,
    pub remark: Option<String>,
    pub created_at: i64,
    pub updated_at: i64,
    pub mac: Option<String>,
    pub last_seen_at: Option<i64>,
    pub license_start: Option<i64>,
    pub license_expiry: Option<i64>,
    pub lan_ip: Option<String>,
    pub web_port: Option<i32>,
    pub device_name: Option<String>,
    pub remote_port: Option<i32>,
    pub remote_url: Option<String>,
    pub remote_connected: bool,
    /// 是否在线：last_seen_at 在 35 分钟内（终端 30 分钟上报一次）
    pub online: bool,
    /// 设备状态：active=启用, inactive=禁用
    pub device_status: String,
    pub group_id: Option<String>,
    pub group_name: Option<String>,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct DeviceListAdminResponse {
    pub list: Vec<DeviceItemForAdmin>,
    pub total: i64,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct UnassignRequest {
    pub device_ids: Option<Vec<String>>,
    pub serials: Option<Vec<String>>,
}

/// 批量导入单条
#[derive(Debug, Serialize, Deserialize)]
pub struct ImportDeviceItem {
    pub serial: String,
    pub fingerprint: String,
    pub model: Option<String>,
    pub remark: Option<String>,
}

/// 签发记录上报（可选）
#[derive(Debug, Serialize, Deserialize)]
pub struct LicenseIssueRecordRequest {
    pub device_fingerprint: String,
    pub device_serial: Option<String>,
    pub customer_name: Option<String>,
    pub customer_address: Option<String>,
    pub customer_contact: Option<String>,
    pub expiry_time: Option<i64>,
    pub input_channel_count: Option<i32>,
    pub modules: Option<Vec<String>>,
    pub enabled_layers: Option<Vec<i32>>,
    pub usage_mode: Option<String>,
    pub arrears_amount: Option<f64>,
    pub payment_qr_url: Option<String>,
    pub issue_time: Option<i64>,
}
