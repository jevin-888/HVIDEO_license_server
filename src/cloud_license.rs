//! Validate signed server cloud-update grants before delivering catalog or media.
use base64::{engine::general_purpose::STANDARD, Engine};
use ed25519_dalek::{Signature, Verifier, VerifyingKey};
use serde_json::Value;
use std::collections::BTreeMap;

const PUBLIC_KEY: &str = "OW/EBFolccAAyW09ajnzqqZPc450/2a6n/N26UoyiZk=";

pub fn protected_path(path: &str) -> bool {
    path == "/vod-updates"
        || path.starts_with("/vod-updates/")
        || path == "/api/vod-updates"
        || path.starts_with("/api/vod-updates/")
}

fn canonical(value: &Value) -> String {
    match value {
        Value::Object(map) => {
            let sorted: BTreeMap<_, _> = map.iter().collect();
            format!(
                "{{{}}}",
                sorted
                    .iter()
                    .map(|(key, value)| format!(
                        "{}:{}",
                        serde_json::to_string(key).unwrap(),
                        canonical(value)
                    ))
                    .collect::<Vec<_>>()
                    .join(",")
            )
        }
        Value::Array(values) => format!(
            "[{}]",
            values.iter().map(canonical).collect::<Vec<_>>().join(",")
        ),
        _ => value.to_string(),
    }
}

fn signed_payload(proof: &str, now: i64) -> anyhow::Result<Value> {
    anyhow::ensure!(
        !proof.is_empty() && proof.len() <= 16 * 1024,
        "invalid proof length"
    );
    let mut payload: Value = serde_json::from_slice(&STANDARD.decode(proof)?)?;
    let signature = payload
        .as_object_mut()
        .and_then(|p| p.remove("signature"))
        .ok_or_else(|| anyhow::anyhow!("missing signature"))?;
    let signature = Signature::from_slice(&STANDARD.decode(signature.as_str().unwrap_or(""))?)?;
    let public_bytes: [u8; 32] = STANDARD
        .decode(PUBLIC_KEY)?
        .try_into()
        .map_err(|_| anyhow::anyhow!("public key"))?;
    VerifyingKey::from_bytes(&public_bytes)?.verify(canonical(&payload).as_bytes(), &signature)?;
    anyhow::ensure!(
        payload["product"] == "hvideo-server" && matches!(payload["version"].as_u64(), Some(1 | 2)),
        "wrong product"
    );
    anyhow::ensure!(
        payload["machineCode"]
            .as_str()
            .is_some_and(|m| m.len() == 39)
            && payload["terminalLimit"].as_u64().unwrap_or(0) > 0,
        "invalid server grant"
    );
    let issued = payload["issuedAt"]
        .as_i64()
        .ok_or_else(|| anyhow::anyhow!("missing issuedAt"))?;
    let expiry = payload["expiresAt"]
        .as_i64()
        .ok_or_else(|| anyhow::anyhow!("missing expiresAt"))?;
    anyhow::ensure!(
        issued <= now.saturating_add(300) && expiry > issued,
        "invalid server period"
    );
    Ok(payload)
}

/// Expired grants may identify delayed reports; they never authorize delivery.
pub fn reporting_identity(proof: &str, now: i64) -> anyhow::Result<String> {
    let payload = signed_payload(proof, now)?;
    Ok(payload["machineCode"].as_str().unwrap().to_string())
}

pub fn verify(proof: &str, now: i64) -> anyhow::Result<String> {
    let payload = signed_payload(proof, now)?;
    let issued = payload["issuedAt"].as_i64().unwrap();
    let expiry = payload["expiresAt"].as_i64().unwrap();
    anyhow::ensure!(
        expiry.saturating_sub(issued) >= 10 * 365 * 86400 || expiry >= now,
        "expired server"
    );
    anyhow::ensure!(payload["cloudUpdate"]["enabled"] == true, "cloud disabled");
    let cloud_expiry = payload["cloudUpdate"]["expiresAt"]
        .as_i64()
        .ok_or_else(|| anyhow::anyhow!("missing cloud expiry"))?;
    anyhow::ensure!(
        cloud_expiry > issued && cloud_expiry >= now,
        "cloud expired"
    );
    Ok(payload["machineCode"].as_str().unwrap().to_ascii_uppercase())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn every_public_update_delivery_path_is_protected() {
        for path in [
            "/vod-updates",
            "/vod-updates/a.mp4",
            "/api/vod-updates/catalog",
            "/api/vod-updates/x/manifest",
            "/api/vod-updates/base",
            "/api/vod-updates/check",
        ] {
            assert!(protected_path(path), "{path}");
        }
        assert!(!protected_path("/health"));
        assert!(!protected_path("/api/admin/vod-updates"));
        assert!(verify("", 1).is_err());
        assert!(verify("not-a-license", 1).is_err());
    }
    #[test]
    fn signed_issuer_fixture_expiry_and_tampering() {
        let proof = include_str!("../tests/fixtures/cloud-update-expired.lic").trim();
        assert!(verify(proof, 1_700_000_000).is_ok());
        assert!(verify(proof, 1_710_000_000).is_ok());
        assert!(verify(proof, 1_710_000_001).is_err());
        assert!(verify(proof, 1_699_999_000).is_err());
        for key in ["expiresAt", "enabled"] {
            let mut value: Value =
                serde_json::from_slice(&STANDARD.decode(proof).unwrap()).unwrap();
            value["cloudUpdate"][key] = if key == "enabled" {
                Value::Bool(false)
            } else {
                Value::from(1_990_000_000)
            };
            assert!(verify(
                &STANDARD.encode(serde_json::to_vec(&value).unwrap()),
                1_700_000_000
            )
            .is_err());
        }
    }
}
