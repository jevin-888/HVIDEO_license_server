//! Same server.lic v2 contract as the offline issuer; private key stays on the host.
use crate::server_player_license::PlayerLicense;
use base64::{engine::general_purpose::STANDARD as BASE64, Engine as _};
use ed25519_dalek::{Signer, SigningKey};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;
use uuid::Uuid;
const PRODUCT: &str = "hvideo-server";
const PUBLIC_KEY: &str = "OW/EBFolccAAyW09ajnzqqZPc450/2a6n/N26UoyiZk=";
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VenueLicenseInfo {
    pub name: String,
    pub contact: String,
    pub phone: String,
    pub address: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct CloudUpdateLicense {
    pub enabled: bool,
    pub expires_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ServerLicensePayload {
    pub version: u32,
    pub product: String,
    pub license_id: String,
    pub machine_code: String,
    pub issued_at: i64,
    pub expires_at: i64,
    pub venue: VenueLicenseInfo,
    pub terminal_limit: u32,
    pub license: PlayerLicense,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cloud_update: Option<CloudUpdateLicense>,
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GenerateServerLicenseInput {
    pub machine_code: String,
    pub issued_at: i64,
    pub expires_at: i64,
    pub venue_name: String,
    pub contact: String,
    pub phone: String,
    pub address: String,
    pub terminal_limit: u32,
    pub license: PlayerLicense,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cloud_update: Option<CloudUpdateLicense>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GenerateServerLicenseResult {
    pub content: String,
    pub license_id: String,
    pub file_name: String,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct SignedServerLicense {
    #[serde(flatten)]
    payload: ServerLicensePayload,
    signature: String,
}

pub fn generate_server_license(
    input: GenerateServerLicenseInput,
) -> Result<GenerateServerLicenseResult, String> {
    validate_input(&input)?;
    let payload = ServerLicensePayload {
        version: 2,
        product: PRODUCT.to_string(),
        license_id: Uuid::new_v4().to_string(),
        machine_code: normalize_machine_code(&input.machine_code),
        issued_at: input.issued_at,
        expires_at: input.expires_at,
        venue: VenueLicenseInfo {
            name: input.venue_name.trim().to_string(),
            contact: input.contact.trim().to_string(),
            phone: input.phone.trim().to_string(),
            address: input.address.trim().to_string(),
        },
        terminal_limit: input.terminal_limit,
        license: input.license.clone(),
        cloud_update: input.cloud_update.clone(),
    };
    let canonical =
        canonical_json_string(&serde_json::to_value(&payload).map_err(|error| error.to_string())?);
    let signature = BASE64.encode(signing_key()?.sign(canonical.as_bytes()).to_bytes());
    let signed = SignedServerLicense {
        payload: payload.clone(),
        signature,
    };
    let content = BASE64.encode(serde_json::to_vec(&signed).map_err(|error| error.to_string())?);
    Ok(GenerateServerLicenseResult {
        content,
        license_id: payload.license_id,
        file_name: "server.lic".to_string(),
    })
}

fn validate_input(input: &GenerateServerLicenseInput) -> Result<(), String> {
    input.license.validate()?;
    if let Some(cloud) = &input.cloud_update {
        if !cloud.enabled || cloud.expires_at <= input.issued_at {
            return Err("云端更新到期日期必须晚于签发时间；未授权时请取消勾选".into());
        }
        if input.expires_at - input.issued_at < 10 * 365 * 24 * 60 * 60
            && cloud.expires_at > input.expires_at
        {
            return Err("云端更新到期日期不能超过服务器授权到期日期".into());
        }
    }
    if [
        &input.venue_name,
        &input.contact,
        &input.phone,
        &input.address,
    ]
    .iter()
    .any(|s| s.chars().count() > 512)
    {
        return Err("场所资料字段不能超过 512 字".into());
    }
    let machine_code = normalize_machine_code(&input.machine_code);
    if !valid_machine_code(&machine_code) {
        return Err("机器码格式不正确".into());
    }
    if machine_code.len() != 39
        || machine_code.split('-').count() != 8
        || !machine_code
            .chars()
            .all(|ch| ch == '-' || ch.is_ascii_hexdigit())
    {
        return Err("机器码格式不正确，请从服务器管理页面完整复制".to_string());
    }
    if input.venue_name.trim().is_empty() {
        return Err("请填写场所名称".to_string());
    }
    if input.contact.trim().is_empty() {
        return Err("请填写联系人".to_string());
    }
    if input.phone.trim().is_empty() {
        return Err("请填写联系电话".to_string());
    }
    if input.address.trim().is_empty() {
        return Err("请填写场所地址".to_string());
    }
    if input.terminal_limit == 0 || input.terminal_limit > 100_000 {
        return Err("终端点数必须在 1 到 100000 之间".to_string());
    }
    if input.expires_at <= input.issued_at {
        return Err("授权到期时间必须晚于开始时间".to_string());
    }
    Ok(())
}

fn normalize_machine_code(value: &str) -> String {
    value.trim().to_ascii_uppercase()
}

fn signing_key() -> Result<SigningKey, String> {
    let path = std::env::var("SERVER_LICENSE_SIGNING_KEY_FILE")
        .unwrap_or_else(|_| "/run/secrets/server-license.key".into());
    let secret = std::fs::read_to_string(path)
        .map_err(|_| "云端签发密钥未配置，请联系管理员".to_string())?;
    let bytes: [u8; 32] = BASE64
        .decode(secret.trim())
        .map_err(|_| "签发密钥格式错误")?
        .try_into()
        .map_err(|_| "签发密钥长度错误")?;
    let key = SigningKey::from_bytes(&bytes);
    if BASE64.encode(key.verifying_key().to_bytes()) != PUBLIC_KEY {
        return Err("签发密钥与服务器授权公钥不匹配".into());
    }
    Ok(key)
}
pub fn ready() -> bool {
    signing_key().is_ok()
}

pub fn sign_h265_response(mut response: Value) -> Result<Value, String> {
    if response["product"] != "hvideo-h265" || response.get("signature").is_some() {
        return Err("Invalid software response".into());
    }
    let signature = BASE64.encode(
        signing_key()?
            .sign(canonical_json_string(&response).as_bytes())
            .to_bytes(),
    );
    response["signature"] = Value::String(signature);
    Ok(response)
}

/// Sign a canonical JSON payload for the dedicated matrix-node contract.
pub fn sign_matrix_payload(response: &Value) -> Result<String, String> {
    Ok(BASE64.encode(
        signing_key()?.sign(canonical_json_string(response).as_bytes()).to_bytes(),
    ))
}
pub fn sign_response(
    machine_code: &str,
    nonce: &str,
    content: Option<String>,
) -> Result<Value, String> {
    let mut response = serde_json::json!({"product":"hvideo-server-cloud-response", "machineCode":machine_code,"nonce":nonce,"serverTime":chrono::Utc::now().timestamp(),"content":content});
    let signature = BASE64.encode(
        signing_key()?
            .sign(canonical_json_string(&response).as_bytes())
            .to_bytes(),
    );
    response["signature"] = Value::String(signature);
    Ok(response)
}
pub fn valid_machine_code(code: &str) -> bool {
    code.len() == 39
        && code.split('-').count() == 8
        && code
            .split('-')
            .all(|part| part.len() == 4 && part.bytes().all(|b| b.is_ascii_hexdigit()))
}
fn canonical_json_string(value: &Value) -> String {
    match value {
        Value::Object(map) => {
            let sorted: BTreeMap<_, _> = map.iter().collect();
            let parts = sorted
                .iter()
                .map(|(key, value)| {
                    format!(
                        "{}:{}",
                        serde_json::to_string(key).expect("serialize key"),
                        canonical_json_string(value)
                    )
                })
                .collect::<Vec<_>>();
            format!("{{{}}}", parts.join(","))
        }
        Value::Array(values) => format!(
            "[{}]",
            values
                .iter()
                .map(canonical_json_string)
                .collect::<Vec<_>>()
                .join(",")
        ),
        _ => serde_json::to_string(value).expect("serialize json value"),
    }
}
