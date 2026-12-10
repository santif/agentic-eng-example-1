//! Declarative JWT + Redis rate-limiting reverse-proxy edge gateway library.

use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use axum::Router;
use axum::body::{Body, to_bytes};
use axum::extract::{Request, State};
use axum::http::{HeaderMap, HeaderName, HeaderValue, Method, StatusCode, header};
use axum::response::{IntoResponse, Response};
use jsonwebtoken::{Algorithm, DecodingKey, Validation, decode};
use rediskit::{RateDecision, RateLimitError, RateLimiter};
use serde::Deserialize;
use serde_json::Value;
use thiserror::Error;

/// Declarative edge security policy parsed from YAML.
#[derive(Debug, Clone, Deserialize)]
pub struct EdgePolicy {
    pub jwt: JwtPolicy,
    pub roles: HashMap<String, RoleHeaderMap>,
    #[serde(default)]
    pub strip_incoming_headers: Vec<String>,
    #[serde(default)]
    pub forwarded_headers: Vec<String>,
    pub routes: Vec<RouteRule>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct JwtPolicy {
    #[serde(default = "default_role_claim")]
    pub default_role_claim: String,
}

fn default_role_claim() -> String {
    "role".to_owned()
}

#[derive(Debug, Clone, Deserialize)]
pub struct RoleHeaderMap {
    pub headers: BTreeMap<String, String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct RouteRule {
    pub context: String,
    pub method: String,
    pub path: String,
    pub role: String,
    #[serde(default)]
    pub required_claims: Vec<String>,
}

/// JWT verifier configuration (single configured algorithm, real system time expiry).
#[derive(Clone)]
pub struct JwtVerifierConfig {
    pub algorithm: Algorithm,
    pub decoding_key: DecodingKey,
    pub issuer: Option<String>,
    pub audience: Option<String>,
    pub role_claim: String,
}

impl JwtVerifierConfig {
    pub fn parse_algorithm(raw: &str) -> Result<Algorithm, EdgeConfigError> {
        match raw.trim().to_ascii_uppercase().as_str() {
            "HS256" => Ok(Algorithm::HS256),
            "RS256" => Ok(Algorithm::RS256),
            "ES256" => Ok(Algorithm::ES256),
            other => Err(EdgeConfigError::UnsupportedAlgorithm(other.to_owned())),
        }
    }

    pub fn build_key(alg: Algorithm, key_material: &str) -> Result<DecodingKey, EdgeConfigError> {
        match alg {
            Algorithm::HS256 => Ok(DecodingKey::from_secret(key_material.as_bytes())),
            Algorithm::RS256 => DecodingKey::from_rsa_pem(key_material.as_bytes())
                .map_err(|e| EdgeConfigError::InvalidKey(e.to_string())),
            Algorithm::ES256 => DecodingKey::from_ec_pem(key_material.as_bytes())
                .map_err(|e| EdgeConfigError::InvalidKey(e.to_string())),
            other => Err(EdgeConfigError::UnsupportedAlgorithm(format!("{other:?}"))),
        }
    }
}

#[derive(Debug, Error)]
pub enum EdgeConfigError {
    #[error("failed to parse edge policy YAML: {0}")]
    PolicyParse(#[from] serde_yaml_ng::Error),
    #[error("unsupported JWT algorithm: {0}")]
    UnsupportedAlgorithm(String),
    #[error("invalid JWT verification key: {0}")]
    InvalidKey(String),
}

impl EdgePolicy {
    pub fn from_yaml(yaml: &str) -> Result<Self, EdgeConfigError> {
        Ok(serde_yaml_ng::from_str(yaml)?)
    }

    pub fn routes_for_context(&self, context: &str) -> Vec<RouteRule> {
        self.routes
            .iter()
            .filter(|r| r.context == context)
            .cloned()
            .collect()
    }
}

/// Shared gateway runtime state.
#[derive(Clone)]
pub struct GatewayState {
    pub context: String,
    pub upstream_base_url: String,
    pub upstream_timeout: Duration,
    pub routes: Vec<RouteRule>,
    pub roles: HashMap<String, RoleHeaderMap>,
    pub strip_incoming_headers: Vec<String>,
    pub forwarded_headers: Vec<String>,
    pub jwt: JwtVerifierConfig,
    pub rate_limiter: Option<RateLimiter>,
    pub client: reqwest::Client,
}

impl GatewayState {
    pub fn new(
        context: impl Into<String>,
        upstream_base_url: impl Into<String>,
        upstream_timeout: Duration,
        policy: &EdgePolicy,
        jwt: JwtVerifierConfig,
        rate_limiter: Option<RateLimiter>,
    ) -> Result<Self, String> {
        let context = context.into();
        let client = reqwest::Client::builder()
            .timeout(upstream_timeout)
            .redirect(reqwest::redirect::Policy::none())
            .build()
            .map_err(|e| e.to_string())?;
        Ok(Self {
            routes: policy.routes_for_context(&context),
            context,
            upstream_base_url: upstream_base_url.into().trim_end_matches('/').to_owned(),
            upstream_timeout,
            roles: policy.roles.clone(),
            strip_incoming_headers: policy
                .strip_incoming_headers
                .iter()
                .map(|h| h.to_ascii_lowercase())
                .collect(),
            forwarded_headers: policy
                .forwarded_headers
                .iter()
                .map(|h| h.to_ascii_lowercase())
                .collect(),
            jwt,
            rate_limiter,
            client,
        })
    }
}

/// Builds an Axum gateway router proxying all matched routes for the configured context.
pub fn router(state: GatewayState, ready_check: httpkit::ReadinessCheck) -> Router {
    let proxy = Router::new()
        .fallback(handle_gateway_request)
        .with_state(Arc::new(state));
    httpkit::with_health_routes(proxy, ready_check)
}

async fn handle_gateway_request(State(state): State<Arc<GatewayState>>, req: Request) -> Response {
    let method = req.method().clone();
    let path = req.uri().path().to_owned();
    let query = req.uri().query().map(ToOwned::to_owned);

    // 1. Match route path & method
    let matching_path: Vec<&RouteRule> = state
        .routes
        .iter()
        .filter(|r| path_matches(&r.path, &path))
        .collect();
    if matching_path.is_empty() {
        return httpkit::refusal(StatusCode::NOT_FOUND, "route-not-found");
    }

    let method_str = method.as_str();
    let Some(rule) = matching_path
        .iter()
        .copied()
        .find(|r| r.method.eq_ignore_ascii_case(method_str))
    else {
        let mut allowed: Vec<&str> = matching_path.iter().map(|r| r.method.as_str()).collect();
        allowed.sort_unstable();
        allowed.dedup();
        let allow_val = HeaderValue::from_str(&allowed.join(", "))
            .unwrap_or_else(|_| HeaderValue::from_static("GET"));
        return httpkit::refusal_with_headers(
            StatusCode::METHOD_NOT_ALLOWED,
            "method-not-allowed",
            &[(header::ALLOW, allow_val)],
        );
    };

    // 2. Verify JWT bearer token against real system time
    let claims = match verify_bearer_jwt(req.headers(), &state.jwt) {
        Ok(claims) => claims,
        Err(resp) => return resp,
    };

    // 3. Enforce route role & required claims
    let token_role = claims
        .get(&state.jwt.role_claim)
        .and_then(Value::as_str)
        .unwrap_or("");
    if token_role != rule.role {
        return httpkit::refusal(StatusCode::FORBIDDEN, "not-authorised");
    }
    for claim_name in &rule.required_claims {
        let present = claims
            .get(claim_name)
            .and_then(Value::as_str)
            .is_some_and(|v| !v.trim().is_empty());
        if !present {
            return httpkit::refusal(StatusCode::FORBIDDEN, "not-authorised");
        }
    }
    let Some(sub) = claims
        .get("sub")
        .and_then(Value::as_str)
        .filter(|s| !s.trim().is_empty())
    else {
        return unauthenticated();
    };

    // 4. Sliding-window rate limit per caller `sub`
    if let Some(limiter) = &state.rate_limiter {
        match limiter.check(sub).await {
            Ok(RateDecision::Allowed { .. }) => {}
            Ok(RateDecision::Limited { retry_after_secs }) => {
                let retry_val = HeaderValue::from_str(&retry_after_secs.to_string())
                    .unwrap_or_else(|_| HeaderValue::from_static("1"));
                return httpkit::refusal_with_headers(
                    StatusCode::TOO_MANY_REQUESTS,
                    "rate-limited",
                    &[(header::RETRY_AFTER, retry_val)],
                );
            }
            Err(RateLimitError::Unavailable(_)) => {
                return httpkit::refusal(StatusCode::SERVICE_UNAVAILABLE, "rate-limit-unavailable");
            }
        }
    }

    // 5. Build upstream request: strip caller identity headers, inject verified headers
    let target_url = match query {
        Some(q) => format!("{}{}?{}", state.upstream_base_url, path, q),
        None => format!("{}{}", state.upstream_base_url, path),
    };

    let req_method = match reqwest::Method::from_bytes(method.as_str().as_bytes()) {
        Ok(m) => m,
        Err(_) => return httpkit::refusal(StatusCode::METHOD_NOT_ALLOWED, "method-not-allowed"),
    };

    let incoming_headers = req.headers().clone();
    let body_bytes = match to_bytes(req.into_body(), 4 * 1024 * 1024).await {
        Ok(b) => b,
        Err(_) => return httpkit::refusal(StatusCode::BAD_REQUEST, "request-unreadable"),
    };

    let mut upstream_req = state.client.request(req_method, &target_url);

    // Forward safe headers while stripping all configured incoming identity headers & authorization
    for (name, val) in &incoming_headers {
        let lower = name.as_str().to_ascii_lowercase();
        if state.strip_incoming_headers.contains(&lower)
            || lower == "authorization"
            || lower == "host"
            || lower == "content-length"
            || lower == "connection"
            || lower == "transfer-encoding"
        {
            continue;
        }
        if (lower == "content-type"
            || lower == "accept"
            || lower == "idempotency-key"
            || state.forwarded_headers.contains(&lower))
            && let Ok(v) = val.to_str()
        {
            upstream_req = upstream_req.header(name.as_str(), v);
        }
    }

    // Inject verified identity headers mapped for the route's role
    if let Some(role_map) = state.roles.get(&rule.role) {
        for (header_name, claim_name) in &role_map.headers {
            if let Some(claim_val) = claims
                .get(claim_name)
                .and_then(Value::as_str)
                .filter(|s| !s.trim().is_empty())
            {
                upstream_req = upstream_req.header(header_name.as_str(), claim_val);
            }
        }
    }

    if !body_bytes.is_empty() {
        upstream_req = upstream_req.body(body_bytes);
    }

    match upstream_req.send().await {
        Ok(up_resp) => {
            let status =
                StatusCode::from_u16(up_resp.status().as_u16()).unwrap_or(StatusCode::BAD_GATEWAY);
            let up_headers = up_resp.headers().clone();
            let up_body = match up_resp.bytes().await {
                Ok(b) => b,
                Err(_) => {
                    return httpkit::refusal(StatusCode::BAD_GATEWAY, "upstream-unavailable");
                }
            };
            let mut out = (status, Body::from(up_body)).into_response();
            for (k, v) in &up_headers {
                let lower = k.as_str().to_ascii_lowercase();
                if matches!(
                    lower.as_str(),
                    "content-type" | "location" | "allow" | "retry-after" | "www-authenticate"
                ) && let (Ok(hn), Ok(hv)) = (
                    HeaderName::from_bytes(k.as_str().as_bytes()),
                    HeaderValue::from_bytes(v.as_bytes()),
                ) {
                    out.headers_mut().insert(hn, hv);
                }
            }
            out
        }
        Err(err) if err.is_timeout() => {
            httpkit::refusal(StatusCode::GATEWAY_TIMEOUT, "upstream-timeout")
        }
        Err(_) => httpkit::refusal(StatusCode::BAD_GATEWAY, "upstream-unavailable"),
    }
}

#[allow(clippy::result_large_err)]
fn verify_bearer_jwt(
    headers: &HeaderMap,
    cfg: &JwtVerifierConfig,
) -> Result<serde_json::Map<String, Value>, Response> {
    let Some(auth) = headers
        .get(header::AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
    else {
        return Err(unauthenticated());
    };
    let Some(token) = auth.strip_prefix("Bearer ").map(str::trim) else {
        return Err(unauthenticated());
    };
    if token.is_empty() {
        return Err(unauthenticated());
    }

    let mut validation = Validation::new(cfg.algorithm);
    validation.validate_exp = true;
    validation.validate_nbf = true;
    validation.leeway = 0;
    validation.required_spec_claims.insert("exp".to_owned());
    validation.required_spec_claims.insert("sub".to_owned());
    if let Some(iss) = &cfg.issuer {
        validation.set_issuer(&[iss]);
    }
    if let Some(aud) = &cfg.audience {
        validation.set_audience(&[aud]);
    } else {
        validation.validate_aud = false;
    }

    let data = decode::<serde_json::Map<String, Value>>(token, &cfg.decoding_key, &validation)
        .map_err(|_| unauthenticated())?;

    // Explicitly verify `exp` against real system time (never adjustable dev clock).
    let now_secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let Some(exp) = data.claims.get("exp").and_then(Value::as_u64) else {
        return Err(unauthenticated());
    };
    if now_secs >= exp {
        return Err(unauthenticated());
    }

    Ok(data.claims)
}

fn unauthenticated() -> Response {
    httpkit::refusal_with_headers(
        StatusCode::UNAUTHORIZED,
        "not-authenticated",
        &[(header::WWW_AUTHENTICATE, HeaderValue::from_static("Bearer"))],
    )
}

/// Matches a parameterized OpenAPI-style path template (`/items/{id}/status`) against a concrete path.
pub fn path_matches(template: &str, actual: &str) -> bool {
    let t_segs: Vec<&str> = template.trim_matches('/').split('/').collect();
    let a_segs: Vec<&str> = actual.trim_matches('/').split('/').collect();
    if t_segs.len() != a_segs.len() {
        return false;
    }
    t_segs.iter().zip(a_segs.iter()).all(|(t, a)| {
        if t.starts_with('{') && t.ends_with('}') {
            !a.is_empty()
        } else {
            t == a
        }
    })
}

/// Helper to check whether an HTTP method string parses cleanly.
pub fn parse_method(raw: &str) -> Option<Method> {
    Method::from_bytes(raw.as_bytes()).ok()
}

#[cfg(test)]
mod tests {
    use axum::routing::post;
    use jsonwebtoken::{EncodingKey, Header, encode};
    use serde_json::json;
    use tokio::net::TcpListener;
    use tower::ServiceExt;

    use super::*;

    const SAMPLE_POLICY: &str = r#"
jwt:
  default_role_claim: "role"
roles:
  buyer:
    headers:
      x-buyer-id: "sub"
      x-buyer-email: "email"
strip_incoming_headers:
  - "x-buyer-id"
  - "x-buyer-email"
forwarded_headers:
  - "x-request-id"
routes:
  - context: "alpha"
    method: "POST"
    path: "/alpha/items"
    role: "buyer"
    required_claims: ["sub", "email"]
"#;

    fn sign_token(secret: &str, claims: Value) -> String {
        encode(
            &Header::new(Algorithm::HS256),
            &claims,
            &EncodingKey::from_secret(secret.as_bytes()),
        )
        .unwrap()
    }

    #[tokio::test]
    async fn gateway_enforces_routes_jwt_roles_and_strips_spoofed_headers() {
        // Spin up local echo upstream returning received identity headers
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let upstream = Router::new().route(
            "/alpha/items",
            post(|headers: HeaderMap| async move {
                let id = headers
                    .get("x-buyer-id")
                    .and_then(|v| v.to_str().ok())
                    .unwrap_or("");
                let email = headers
                    .get("x-buyer-email")
                    .and_then(|v| v.to_str().ok())
                    .unwrap_or("");
                httpkit::json_value(StatusCode::CREATED, &json!({"id": id, "email": email}))
            }),
        );
        tokio::spawn(async move {
            let _ = axum::serve(listener, upstream).await;
        });

        let policy = EdgePolicy::from_yaml(SAMPLE_POLICY).unwrap();
        let secret = "test-edge-secret";
        let state = GatewayState::new(
            "alpha",
            format!("http://{addr}"),
            Duration::from_secs(2),
            &policy,
            JwtVerifierConfig {
                algorithm: Algorithm::HS256,
                decoding_key: DecodingKey::from_secret(secret.as_bytes()),
                issuer: None,
                audience: None,
                role_claim: "role".to_owned(),
            },
            None,
        )
        .unwrap();
        let app = router(state, httpkit::always_ready());

        // 404 on unknown route
        let r404 = app
            .clone()
            .oneshot(Request::get("/alpha/missing").body(Body::empty()).unwrap())
            .await
            .unwrap();
        assert_eq!(r404.status(), StatusCode::NOT_FOUND);

        // 405 + Allow on wrong method
        let r405 = app
            .clone()
            .oneshot(Request::get("/alpha/items").body(Body::empty()).unwrap())
            .await
            .unwrap();
        assert_eq!(r405.status(), StatusCode::METHOD_NOT_ALLOWED);
        assert_eq!(r405.headers().get(header::ALLOW).unwrap(), "POST");

        // 401 + WWW-Authenticate without token
        let r401 = app
            .clone()
            .oneshot(Request::post("/alpha/items").body(Body::empty()).unwrap())
            .await
            .unwrap();
        assert_eq!(r401.status(), StatusCode::UNAUTHORIZED);
        assert_eq!(
            r401.headers().get(header::WWW_AUTHENTICATE).unwrap(),
            "Bearer"
        );

        let future_exp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_secs()
            + 3600;

        // 403 when email claim missing
        let no_email_tok = sign_token(
            secret,
            json!({"sub": "U-1", "role": "buyer", "exp": future_exp}),
        );
        let r403 = app
            .clone()
            .oneshot(
                Request::post("/alpha/items")
                    .header(header::AUTHORIZATION, format!("Bearer {no_email_tok}"))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(r403.status(), StatusCode::FORBIDDEN);

        // 201 with valid token AND spoofed x-buyer-id header stripped & overwritten!
        let valid_tok = sign_token(
            secret,
            json!({"sub": "U-1", "role": "buyer", "email": "u1@example.test", "exp": future_exp}),
        );
        let r201 = app
            .oneshot(
                Request::post("/alpha/items")
                    .header(header::AUTHORIZATION, format!("Bearer {valid_tok}"))
                    .header("x-buyer-id", "SPOOFED")
                    .header(header::CONTENT_TYPE, "application/json")
                    .body(Body::from("{}"))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(r201.status(), StatusCode::CREATED);
        let bytes = to_bytes(r201.into_body(), 1024).await.unwrap();
        let parsed: Value = serde_json::from_slice(&bytes).unwrap();
        assert_eq!(parsed, json!({"id": "U-1", "email": "u1@example.test"}));
    }
}
