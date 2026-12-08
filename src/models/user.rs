use serde::{Deserialize, Serialize};

#[derive(Debug, Serialize, Deserialize)]
pub struct CreateUserRequest {
    pub username: String,
    pub password: String,
    pub name: Option<String>,
    pub contact: Option<String>,
    pub monthly_quota: Option<i64>,
    #[serde(default)]
    pub allow_remote_access: bool,
    #[serde(default = "default_role_agent")]
    pub role: String,
}
fn default_role_agent() -> String {
    "agent".to_string()
}

#[derive(Debug, Serialize, Deserialize)]
pub struct LoginRequest {
    pub username: String,
    pub password: String,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct RefreshTokenRequest {
    pub refresh_token: String,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct LoginResponse {
    pub access_token: String,
    pub refresh_token: Option<String>,
    pub expires_in: i64,
    pub agent_id: String,
    pub agent_name: Option<String>,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct AssignDeviceRequest {
    pub device_ids: Option<Vec<String>>,
    pub serials: Option<Vec<String>>,
    pub agent_id: String,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct UpdateAgentRequest {
    pub player_license_permission: Option<crate::agent_player_permissions::Permission>,
    pub status: Option<String>, // active, inactive
    pub name: Option<String>,
    pub contact: Option<String>,
    pub monthly_quota: Option<i64>,
    pub allow_remote_access: Option<bool>,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct ResetPasswordRequest {
    pub password: String,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct CreateRemoteUserRequest {
    pub username: String,
    pub password: String,
    pub name: Option<String>,
    pub contact: Option<String>,
    #[serde(default)]
    pub device_ids: Vec<String>,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct AgentInfo {
    pub player_license_permission: crate::agent_player_permissions::Permission,
    pub id: String,
    pub username: String,
    pub name: Option<String>,
    pub contact: Option<String>,
    pub monthly_quota: Option<i64>,
    pub used_quota: Option<i64>,
    pub allow_remote_access: i8,
    pub parent_agent_id: Option<String>,
    pub role: String,
    pub status: String,
    pub created_at: i64,
    pub updated_at: i64,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct AgentListResponse {
    pub list: Vec<AgentInfo>,
    pub total: i64,
}
