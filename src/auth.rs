use chrono::Utc;
use jsonwebtoken::{decode, encode, DecodingKey, EncodingKey, Header, Validation};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Claims {
    pub sub: String,
    pub username: String,
    pub role: String,
    pub exp: usize,
    pub iat: usize,
    #[serde(default)]
    pub jti: Option<String>,
    #[serde(default)]
    pub typ: Option<String>,
    #[serde(default)]
    pub sid: Option<String>,
}

pub fn validate_secret(secret: &str) -> Result<(), String> {
    if secret.trim().len() < 32
        || ["change_me", "your-secret", "my_secret"]
            .iter()
            .any(|s| secret.contains(s))
    {
        return Err("JWT_SECRET must be a non-placeholder secret of at least 32 characters".into());
    }
    Ok(())
}

pub fn secret() -> Result<String, String> {
    let value = std::env::var("JWT_SECRET").map_err(|_| "JWT_SECRET must be set")?;
    validate_secret(&value)?;
    Ok(value)
}

pub fn access_expiration() -> i64 {
    std::env::var("JWT_EXPIRATION")
        .ok()
        .and_then(|v| v.parse().ok())
        .filter(|v| (60..=86400).contains(v))
        .unwrap_or(7200)
}

pub struct JwtUtils;
impl JwtUtils {
    pub fn generate(
        user: &crate::db::User,
        sid: &str,
        typ: &str,
    ) -> Result<(String, String), String> {
        let now = Utc::now().timestamp();
        let jti = Uuid::new_v4().to_string();
        let claims = Claims {
            sub: user.id.clone(),
            username: user.username.clone(),
            role: user.role.clone(),
            exp: (now
                + if typ == "refresh" {
                    7 * 86400
                } else {
                    access_expiration()
                }) as usize,
            iat: now as usize,
            jti: Some(jti.clone()),
            typ: Some(typ.into()),
            sid: Some(sid.into()),
        };
        let token = encode(
            &Header::default(),
            &claims,
            &EncodingKey::from_secret(secret()?.as_bytes()),
        )
        .map_err(|e| e.to_string())?;
        Ok((token, jti))
    }

    fn validate_kind(token: &str, key: &str, kind: &str) -> Result<Claims, String> {
        let claims = decode::<Claims>(
            token,
            &DecodingKey::from_secret(key.as_bytes()),
            &Validation::default(),
        )
        .map_err(|e| e.to_string())?
        .claims;
        if claims.typ.as_deref() != Some(kind)
            || claims.jti.as_deref().unwrap_or("").is_empty()
            || claims.sid.as_deref().unwrap_or("").is_empty()
        {
            return Err("Token type or session is invalid".into());
        }
        Ok(claims)
    }
    pub fn validate_token(token: &str) -> Result<Claims, String> {
        Self::validate_kind(token, &secret()?, "access")
    }
    pub fn validate_refresh(token: &str) -> Result<Claims, String> {
        Self::validate_kind(token, &secret()?, "refresh")
    }
}

pub fn extract_token_from_header(header: Option<&str>) -> Option<String> {
    header
        .and_then(|v| v.strip_prefix("Bearer "))
        .filter(|v| !v.is_empty())
        .map(str::to_owned)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn verifies_existing_bcrypt_format() {
        assert!(bcrypt::verify(
            "regression-known-password",
            "$2b$04$i5kH16tKxUy2DMQLtwUGP.DeGVjtl5swzyavQO3MHy0y2a0aZ7ItG"
        )
        .unwrap());
    }
    const KEY: &str = "isolated-unit-test-signing-key-1234567890";
    #[test]
    fn access_rejects_refresh_and_legacy_tokens() {
        for (kind, sid) in [("refresh", Some("session".to_string())), ("access", None)] {
            let claims = Claims {
                sub: "u".into(),
                username: "u".into(),
                role: "admin".into(),
                exp: (Utc::now().timestamp() + 3600) as usize,
                iat: Utc::now().timestamp() as usize,
                jti: Some("j".into()),
                typ: Some(kind.into()),
                sid,
            };
            let token = encode(
                &Header::default(),
                &claims,
                &EncodingKey::from_secret(KEY.as_bytes()),
            )
            .unwrap();
            assert!(JwtUtils::validate_kind(&token, KEY, "access").is_err());
        }
    }
    #[test]
    fn rejects_placeholder_secrets() {
        for value in [
            "",
            "my_secret_key",
            "change_me_in_production",
            "your-secret-key-change-this",
        ] {
            assert!(validate_secret(value).is_err());
        }
        assert!(validate_secret(KEY).is_ok());
    }
}
