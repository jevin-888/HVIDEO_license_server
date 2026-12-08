use crate::models::material_system::Material;
use jsonwebtoken::{decode, encode, DecodingKey, EncodingKey, Header, Validation};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

#[derive(Serialize, Deserialize)]
pub struct Receipt {
    pub typ: String,
    pub id: String,
    pub fingerprint: String,
    pub device_id: String,
    pub group_id: String,
    pub material_id: String,
    pub file_size: i64,
    pub md5: String,
    pub exp: usize,
}

pub fn issue(
    fingerprint: &str,
    device_id: &str,
    group_id: &str,
    mat: &Material,
) -> Result<String, String> {
    // The same device/content revision has one accounting identity across syncs and retries.
    let identity = serde_json::to_vec(&(device_id, &mat.id, &mat.md5, mat.file_size))
        .map_err(|e| e.to_string())?;
    let claims = Receipt {
        typ: "download".into(),
        id: format!("{:x}", Sha256::digest(identity)),
        fingerprint: fingerprint.into(),
        device_id: device_id.into(),
        group_id: group_id.into(),
        material_id: mat.id.clone(),
        file_size: mat.file_size,
        md5: mat.md5.clone(),
        exp: (chrono::Utc::now().timestamp() + 86400) as usize,
    };
    encode(
        &Header::default(),
        &claims,
        &EncodingKey::from_secret(crate::auth::secret()?.as_bytes()),
    )
    .map_err(|e| e.to_string())
}

pub fn validate(token: &str) -> Result<Receipt, String> {
    let claims = decode::<Receipt>(
        token,
        &DecodingKey::from_secret(crate::auth::secret()?.as_bytes()),
        &Validation::default(),
    )
    .map_err(|_| "下载凭证无效或过期")?
    .claims;
    if claims.typ != "download" || claims.file_size <= 0 {
        return Err("下载凭证无效".into());
    }
    Ok(claims)
}

// Zero/null inherit the enclosing quota; negative limits are never unlimited.
pub fn quota_allows(limit: Option<i64>, used: i64, bytes: i64) -> bool {
    if bytes < 0 || used < 0 {
        return false;
    }
    match limit {
        None | Some(0) => true,
        Some(n) => n > 0 && used < n && used.checked_add(bytes).is_some_and(|v| v <= n),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn quota_boundaries() {
        assert!(!quota_allows(Some(100), 100, 0));
        assert!(!quota_allows(Some(100), 99, 2));
        assert!(quota_allows(Some(100), 99, 1));
        assert!(quota_allows(Some(0), 100, 1));
        assert!(quota_allows(None, 100, 1));
        assert!(!quota_allows(Some(-1), 0, 0));
        assert!(!quota_allows(Some(i64::MAX), i64::MAX - 1, 2));
    }
}
