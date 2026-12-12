use base64::Engine as _;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use thiserror::Error;

#[derive(Debug, Error)]
pub enum ClaimsError {
    #[error("JWT does not contain three dot-separated segments")]
    MalformedJwt,
    #[error("failed to decode JWT payload base64url: {0}")]
    InvalidBase64(String),
    #[error("JWT payload is not a JSON object: {0}")]
    InvalidJson(String),
}

/// Decoded identity summary extracted from a JWT payload for client-side UI rendering.
///
/// Note: Signature and audience verification is performed authoritatively by edge gateways;
/// client-side decoding is strictly used to display user identity, expiry, and authorized workspaces.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct IdentityClaims {
    pub subject: String,
    pub email: Option<String>,
    pub preferred_username: Option<String>,
    pub issuer: Option<String>,
    pub expires_at: Option<u64>,
    pub roles: Vec<String>,
}

/// Decodes the JSON payload object of a JWT without verifying its cryptographic signature.
pub fn decode_unverified_jwt_claims(token: &str) -> Result<Map<String, Value>, ClaimsError> {
    let mut parts = token.split('.');
    let _header = parts.next().ok_or(ClaimsError::MalformedJwt)?;
    let payload_b64 = parts.next().ok_or(ClaimsError::MalformedJwt)?;
    let _sig = parts.next().ok_or(ClaimsError::MalformedJwt)?;
    if parts.next().is_some() || payload_b64.is_empty() {
        return Err(ClaimsError::MalformedJwt);
    }

    let payload_bytes = URL_SAFE_NO_PAD
        .decode(payload_b64)
        .map_err(|e| ClaimsError::InvalidBase64(e.to_string()))?;
    let value: Value = serde_json::from_slice(&payload_bytes)
        .map_err(|e| ClaimsError::InvalidJson(e.to_string()))?;
    value
        .as_object()
        .cloned()
        .ok_or_else(|| ClaimsError::InvalidJson("expected JSON object".to_owned()))
}

/// Resolves a claim by exact top-level key or dot-delimited nested object path.
pub fn extract_claim_value<'a>(
    claims: &'a Map<String, Value>,
    claim_path: &str,
) -> Option<&'a Value> {
    if claim_path.trim().is_empty() {
        return None;
    }
    if let Some(direct) = claims.get(claim_path) {
        return Some(direct);
    }
    if !claim_path.contains('.') {
        return None;
    }
    let mut segments = claim_path.split('.');
    let first = segments.next()?;
    if first.is_empty() {
        return None;
    }
    let mut current = claims.get(first)?;
    for segment in segments {
        if segment.is_empty() {
            return None;
        }
        current = current.as_object()?.get(segment)?;
    }
    Some(current)
}

/// Extracts all unique, non-empty string roles from the configured claim (string or array of strings).
pub fn extract_roles_from_claims(claims: &Map<String, Value>, role_claim: &str) -> Vec<String> {
    match extract_claim_value(claims, role_claim) {
        Some(Value::String(role)) if !role.trim().is_empty() => vec![role.clone()],
        Some(Value::Array(items)) => {
            let mut roles = Vec::new();
            for item in items {
                if let Some(role) = item.as_str()
                    && !role.trim().is_empty()
                    && !roles.iter().any(|existing| existing == role)
                {
                    roles.push(role.to_owned());
                }
            }
            roles
        }
        _ => Vec::new(),
    }
}

/// Parses `IdentityClaims` from a raw JWT using one or more candidate role claim paths in priority order.
pub fn parse_identity_claims(
    token: &str,
    role_claim_paths: &[&str],
) -> Result<IdentityClaims, ClaimsError> {
    let claims = decode_unverified_jwt_claims(token)?;
    let subject = claims
        .get("sub")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_owned();
    let email = claims
        .get("email")
        .and_then(Value::as_str)
        .map(ToOwned::to_owned);
    let preferred_username = claims
        .get("preferred_username")
        .and_then(Value::as_str)
        .map(ToOwned::to_owned);
    let issuer = claims
        .get("iss")
        .and_then(Value::as_str)
        .map(ToOwned::to_owned);
    let expires_at = claims.get("exp").and_then(Value::as_u64);

    let mut roles = Vec::new();
    for path in role_claim_paths {
        let extracted = extract_roles_from_claims(&claims, path);
        if !extracted.is_empty() {
            roles = extracted;
            break;
        }
    }

    Ok(IdentityClaims {
        subject,
        email,
        preferred_username,
        issuer,
        expires_at,
        roles,
    })
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn fake_jwt(payload: Value) -> String {
        let header = URL_SAFE_NO_PAD.encode(br#"{"alg":"RS256","typ":"JWT"}"#);
        let body = URL_SAFE_NO_PAD.encode(serde_json::to_vec(&payload).unwrap());
        format!("{header}.{body}.signature")
    }

    #[test]
    fn parses_single_array_and_nested_roles() {
        let tok_single = fake_jwt(json!({
            "sub": "user-1",
            "email": "user1@example.test",
            "role": "buyer",
            "exp": 1_900_000_000
        }));
        let id = parse_identity_claims(&tok_single, &["roles", "role"]).unwrap();
        assert_eq!(id.subject, "user-1");
        assert_eq!(id.email.as_deref(), Some("user1@example.test"));
        assert_eq!(id.roles, vec!["buyer"]);

        let tok_nested = fake_jwt(json!({
            "sub": "user-2",
            "realm_access": { "roles": ["buyer", "reviewer", "buyer"] },
            "exp": 1_900_000_000
        }));
        let id2 = parse_identity_claims(&tok_nested, &["roles", "realm_access.roles"]).unwrap();
        assert_eq!(id2.roles, vec!["buyer", "reviewer"]);
    }

    #[test]
    fn rejects_malformed_jwt() {
        assert!(decode_unverified_jwt_claims("not-a-jwt").is_err());
        assert!(decode_unverified_jwt_claims("a.b.c.d").is_err());
    }
}
