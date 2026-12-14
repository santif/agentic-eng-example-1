//! Declarative JWT + Redis rate-limiting reverse-proxy edge gateway library.

use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use axum::Router;
use axum::body::{Body, to_bytes};
use axum::extract::{Request, State};
use axum::http::{HeaderMap, HeaderName, HeaderValue, Method, StatusCode, header};
use axum::response::{IntoResponse, Response};
use jsonwebtoken::jwk::JwkSet;
use jsonwebtoken::{Algorithm, DecodingKey, Validation, decode, decode_header};
use rediskit::{RateDecision, RateLimitError, RateLimiter};
use serde::Deserialize;
use serde_json::Value;
use thiserror::Error;
use tokio::sync::{Mutex, RwLock};

pub mod bff;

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
    #[serde(default)]
    pub use_case: Option<String>,
}

#[derive(Debug, Error)]
#[error("JWKS endpoint unavailable")]
pub struct JwksUnavailable;

/// Default minimum delay between consecutive live JWKS fetches (success or failure).
pub const DEFAULT_JWKS_MIN_REFRESH_INTERVAL: Duration = Duration::from_secs(10);

/// Cached JWKS resolver supporting TTL caching, `kid` lookup, single-flight refresh,
/// and minimum inter-fetch backoff (including after failures).
#[derive(Clone)]
pub struct JwksCache {
    url: String,
    ttl: Duration,
    min_refresh_interval: Duration,
    client: reqwest::Client,
    state: Arc<RwLock<JwksState>>,
    refresh_lock: Arc<Mutex<()>>,
}

#[derive(Default)]
struct JwksState {
    cached: Option<CachedJwks>,
    last_attempt_at: Option<Instant>,
}

struct CachedJwks {
    fetched_at: Instant,
    keys: JwkSet,
}

impl JwksCache {
    pub fn new(
        url: impl Into<String>,
        ttl: Duration,
        fetch_timeout: Duration,
    ) -> Result<Self, EdgeConfigError> {
        Self::with_min_refresh_interval(url, ttl, fetch_timeout, DEFAULT_JWKS_MIN_REFRESH_INTERVAL)
    }

    pub fn with_min_refresh_interval(
        url: impl Into<String>,
        ttl: Duration,
        fetch_timeout: Duration,
        min_refresh_interval: Duration,
    ) -> Result<Self, EdgeConfigError> {
        let url = url.into();
        if url.trim().is_empty() {
            return Err(EdgeConfigError::InvalidKey(
                "JWKS URL must not be blank".to_owned(),
            ));
        }
        let client = reqwest::Client::builder()
            .timeout(fetch_timeout)
            .redirect(reqwest::redirect::Policy::none())
            .build()
            .map_err(|e| EdgeConfigError::InvalidKey(e.to_string()))?;
        Ok(Self {
            url,
            ttl,
            min_refresh_interval,
            client,
            state: Arc::new(RwLock::new(JwksState::default())),
            refresh_lock: Arc::new(Mutex::new(())),
        })
    }

    fn select_key(jwks: &JwkSet, kid: Option<&str>) -> Option<DecodingKey> {
        match kid {
            Some(k) => jwks.find(k).and_then(|jwk| DecodingKey::from_jwk(jwk).ok()),
            None if jwks.keys.len() == 1 => DecodingKey::from_jwk(&jwks.keys[0]).ok(),
            None => None,
        }
    }

    fn within_min_refresh_interval(&self, last_attempt: Option<Instant>) -> bool {
        !self.min_refresh_interval.is_zero()
            && last_attempt.is_some_and(|t| t.elapsed() < self.min_refresh_interval)
    }

    /// Evaluates whether the current in-memory state can answer immediately without hitting JWKS.
    fn try_resolve_from_state(
        &self,
        st: &JwksState,
        kid: Option<&str>,
    ) -> Option<Result<Option<DecodingKey>, JwksUnavailable>> {
        if let Some(cached) = st.cached.as_ref()
            && cached.fetched_at.elapsed() < self.ttl
        {
            if let Some(key) = Self::select_key(&cached.keys, kid) {
                return Some(Ok(Some(key)));
            }
            if kid.is_none() || self.within_min_refresh_interval(st.last_attempt_at) {
                // Valid cache & unknown kid inside cooldown -> 401 without querying JWKS.
                return Some(Ok(None));
            }
            return None;
        }

        if self.within_min_refresh_interval(st.last_attempt_at) {
            if let Some(stale) = st.cached.as_ref()
                && let Some(key) = Self::select_key(&stale.keys, kid)
            {
                return Some(Ok(Some(key)));
            }
            return Some(Err(JwksUnavailable));
        }

        None
    }

    async fn fetch(&self) -> Result<JwkSet, JwksUnavailable> {
        let resp = self
            .client
            .get(&self.url)
            .send()
            .await
            .map_err(|_| JwksUnavailable)?;
        if !resp.status().is_success() {
            return Err(JwksUnavailable);
        }
        let bytes = resp.bytes().await.map_err(|_| JwksUnavailable)?;
        serde_json::from_slice::<JwkSet>(&bytes).map_err(|_| JwksUnavailable)
    }

    /// Resolves a verification key for `kid`:
    /// - `Ok(Some(key))` when matched in cache or refreshed JWKS,
    /// - `Ok(None)` when key is unknown (including unknown `kid` with valid cache inside min refresh interval -> `401`),
    /// - `Err(JwksUnavailable)` when JWKS cannot be fetched (or is in post-failure cooldown) and no cached key exists (`503`).
    pub async fn resolve_key(
        &self,
        kid: Option<&str>,
    ) -> Result<Option<DecodingKey>, JwksUnavailable> {
        {
            let guard = self.state.read().await;
            if let Some(decision) = self.try_resolve_from_state(&guard, kid) {
                return decision;
            }
        }

        // Single-flight lock: at most one live JWKS fetch at a time.
        let _refresh_guard = self.refresh_lock.lock().await;

        // Re-check after acquiring lock in case a concurrent caller just refreshed.
        {
            let guard = self.state.read().await;
            if let Some(decision) = self.try_resolve_from_state(&guard, kid) {
                return decision;
            }
        }

        let fetch_result = self.fetch().await;
        let attempt_at = Instant::now();

        let mut guard = self.state.write().await;
        guard.last_attempt_at = Some(attempt_at);
        match fetch_result {
            Ok(fresh) => {
                let matched = Self::select_key(&fresh, kid);
                guard.cached = Some(CachedJwks {
                    fetched_at: attempt_at,
                    keys: fresh,
                });
                Ok(matched)
            }
            Err(JwksUnavailable) => {
                if let Some(stale) = guard.cached.as_ref()
                    && let Some(key) = Self::select_key(&stale.keys, kid)
                {
                    return Ok(Some(key));
                }
                Err(JwksUnavailable)
            }
        }
    }
}

/// Verification key source: static configured key or remote JWKS endpoint.
#[derive(Clone)]
pub enum JwtKeySource {
    Static(DecodingKey),
    Jwks(JwksCache),
}

/// JWT verifier configuration (single configured algorithm, real system time expiry).
#[derive(Clone)]
pub struct JwtVerifierConfig {
    pub algorithm: Algorithm,
    pub key_source: JwtKeySource,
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
    let claims = match verify_bearer_jwt(req.headers(), &state.jwt).await {
        Ok(claims) => claims,
        Err(resp) => return resp,
    };

    // 3. Enforce route role & required claims
    if !claim_matches_role(&claims, &state.jwt.role_claim, &rule.role) {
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
pub(crate) async fn verify_bearer_jwt(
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
    verify_jwt_token_str(token, cfg).await
}

#[allow(clippy::result_large_err)]
pub(crate) async fn verify_jwt_token_str(
    token: &str,
    cfg: &JwtVerifierConfig,
) -> Result<serde_json::Map<String, Value>, Response> {
    if token.is_empty() {
        return Err(unauthenticated());
    }

    let header = decode_header(token).map_err(|_| unauthenticated())?;
    if header.alg != cfg.algorithm {
        return Err(unauthenticated());
    }

    let decoding_key = match &cfg.key_source {
        JwtKeySource::Static(key) => key.clone(),
        JwtKeySource::Jwks(cache) => match cache.resolve_key(header.kid.as_deref()).await {
            Ok(Some(key)) => key,
            Ok(None) => return Err(unauthenticated()),
            Err(JwksUnavailable) => {
                return Err(httpkit::refusal(
                    StatusCode::SERVICE_UNAVAILABLE,
                    "authentication-unavailable",
                ));
            }
        },
    };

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

    let data = decode::<serde_json::Map<String, Value>>(token, &decoding_key, &validation)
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

pub(crate) fn unauthenticated() -> Response {
    httpkit::refusal_with_headers(
        StatusCode::UNAUTHORIZED,
        "not-authenticated",
        &[(header::WWW_AUTHENTICATE, HeaderValue::from_static("Bearer"))],
    )
}

/// Resolves a claim from a JWT payload by flat top-level key or dot-delimited object path.
///
/// Exact top-level keys take precedence over dot-splitting so namespaced claims such as
/// `https://idp.example/roles` work alongside nested paths such as `realm_access.roles`.
pub fn extract_claim_value<'a>(
    claims: &'a serde_json::Map<String, Value>,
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

/// Extracts all non-empty string roles from the configured claim (single string or string array).
pub fn extract_roles(claims: &serde_json::Map<String, Value>, role_claim: &str) -> Vec<String> {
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

/// Returns `true` when the configured role claim equals `required_role` or is a JSON array
/// containing `required_role`.
pub fn claim_matches_role(
    claims: &serde_json::Map<String, Value>,
    role_claim: &str,
    required_role: &str,
) -> bool {
    if required_role.trim().is_empty() {
        return false;
    }
    match extract_claim_value(claims, role_claim) {
        Some(Value::String(role)) => role == required_role,
        Some(Value::Array(items)) => items.iter().any(|v| v.as_str() == Some(required_role)),
        _ => false,
    }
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
                key_source: JwtKeySource::Static(DecodingKey::from_secret(secret.as_bytes())),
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

    const EC_K1_PEM: &str = "\
-----BEGIN PRIVATE KEY-----
MIGHAgEAMBMGByqGSM49AgEGCCqGSM49AwEHBG0wawIBAQQgH/MnYmtGWnc3Q5cK
7RMQgxAck0x64WjOcLPtX0WJIuWhRANCAARdnHVGUG/13nmF06mli+2/qkvAtM3G
1/8z7LfebGWs9zJjoeB+TBbZtJMP5UKzwmKXLvwuGqw6wlMvTnbOV+KY
-----END PRIVATE KEY-----";
    const EC_K1_X: &str = "XZx1RlBv9d55hdOppYvtv6pLwLTNxtf_M-y33mxlrPc";
    const EC_K1_Y: &str = "MmOh4H5MFtm0kw_lQrPCYpcu_C4arDrCUy9Ods5X4pg";

    const EC_K2_PEM: &str = "\
-----BEGIN PRIVATE KEY-----
MIGHAgEAMBMGByqGSM49AgEGCCqGSM49AwEHBG0wawIBAQQg04NOiYXDq9CLlyH1
nBpOWXNlXjVVKg7gVjyWMsKt45ehRANCAARzPv3oIAjkxGJmb6/IgBRY+2xePGQK
uLUfs4hr+2fg6Gc1XFRsX9aFg1imfe3WcHITuvw+T0kPR4rmuLmuFytG
-----END PRIVATE KEY-----";
    const EC_K2_X: &str = "cz796CAI5MRiZm-vyIAUWPtsXjxkCri1H7OIa_tn4Og";
    const EC_K2_Y: &str = "ZzVcVGxf1oWDWKZ97dZwchO6_D5PSQ9Hiua4ua4XK0Y";

    fn sign_es256(pem: &str, kid: &str, claims: Value) -> String {
        let mut header = Header::new(Algorithm::ES256);
        header.kid = Some(kid.to_owned());
        encode(
            &header,
            &claims,
            &EncodingKey::from_ec_pem(pem.as_bytes()).unwrap(),
        )
        .unwrap()
    }

    #[tokio::test]
    async fn gateway_jwks_verifies_caches_rotates_and_returns_503_when_unavailable() {
        use std::sync::atomic::{AtomicUsize, Ordering};

        use axum::routing::get;

        // Echo upstream
        let up_listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let up_addr = up_listener.local_addr().unwrap();
        let upstream = Router::new().route(
            "/alpha/items",
            post(|| async { httpkit::json_value(StatusCode::CREATED, &json!({"ok": true})) }),
        );
        tokio::spawn(async move {
            let _ = axum::serve(up_listener, upstream).await;
        });

        // Controllable JWKS endpoint: starts serving only k1, later rotates to k1+k2
        let jwks_body = Arc::new(RwLock::new(json!({
            "keys": [{
                "kty": "EC", "crv": "P-256", "kid": "k1", "alg": "ES256", "use": "sig",
                "x": EC_K1_X, "y": EC_K1_Y
            }]
        })));
        let fetch_count = Arc::new(AtomicUsize::new(0));
        let jwks_body_srv = jwks_body.clone();
        let fetch_count_srv = fetch_count.clone();
        let jwks_listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let jwks_addr = jwks_listener.local_addr().unwrap();
        let jwks_app = Router::new().route(
            "/jwks.json",
            get(move || {
                let body = jwks_body_srv.clone();
                let count = fetch_count_srv.clone();
                async move {
                    count.fetch_add(1, Ordering::SeqCst);
                    let v = body.read().await.clone();
                    httpkit::json_value(StatusCode::OK, &v)
                }
            }),
        );
        tokio::spawn(async move {
            let _ = axum::serve(jwks_listener, jwks_app).await;
        });

        let policy = EdgePolicy::from_yaml(SAMPLE_POLICY).unwrap();
        let jwks_cache = JwksCache::with_min_refresh_interval(
            format!("http://{jwks_addr}/jwks.json"),
            Duration::from_secs(300),
            Duration::from_secs(2),
            Duration::from_millis(80),
        )
        .unwrap();
        let state = GatewayState::new(
            "alpha",
            format!("http://{up_addr}"),
            Duration::from_secs(2),
            &policy,
            JwtVerifierConfig {
                algorithm: Algorithm::ES256,
                key_source: JwtKeySource::Jwks(jwks_cache),
                issuer: None,
                audience: None,
                role_claim: "role".to_owned(),
            },
            None,
        )
        .unwrap();
        let app = router(state, httpkit::always_ready());

        let exp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_secs()
            + 3600;
        let claims = json!({"sub": "U-1", "role": "buyer", "email": "u1@example.test", "exp": exp});

        // 1. First request with k1 fetches JWKS once and succeeds
        let tok_k1 = sign_es256(EC_K1_PEM, "k1", claims.clone());
        let r1 = app
            .clone()
            .oneshot(
                Request::post("/alpha/items")
                    .header(header::AUTHORIZATION, format!("Bearer {tok_k1}"))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(r1.status(), StatusCode::CREATED);
        assert_eq!(fetch_count.load(Ordering::SeqCst), 1);

        // 2. Second request with k1 hits the cache (no second fetch!)
        let r2 = app
            .clone()
            .oneshot(
                Request::post("/alpha/items")
                    .header(header::AUTHORIZATION, format!("Bearer {tok_k1}"))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(r2.status(), StatusCode::CREATED);
        assert_eq!(fetch_count.load(Ordering::SeqCst), 1);

        // 3. Unknown kid with valid cache INSIDE min_refresh_interval returns 401 WITHOUT fetching JWKS!
        let tok_unknown = sign_es256(EC_K2_PEM, "k-bogus", claims.clone());
        let r_unk_fast = app
            .clone()
            .oneshot(
                Request::post("/alpha/items")
                    .header(header::AUTHORIZATION, format!("Bearer {tok_unknown}"))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(r_unk_fast.status(), StatusCode::UNAUTHORIZED);
        assert_eq!(
            fetch_count.load(Ordering::SeqCst),
            1,
            "unknown kid inside min_refresh_interval must not hit JWKS"
        );

        // 4. After min_refresh_interval elapses, unknown kid triggers one refetch and still returns 401
        tokio::time::sleep(Duration::from_millis(100)).await;
        let r_unk = app
            .clone()
            .oneshot(
                Request::post("/alpha/items")
                    .header(header::AUTHORIZATION, format!("Bearer {tok_unknown}"))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(r_unk.status(), StatusCode::UNAUTHORIZED);
        assert_eq!(fetch_count.load(Ordering::SeqCst), 2);

        // 5. Key rotation: JWKS publishes k2 -> after min_refresh_interval, request with k2 refetches and succeeds!
        *jwks_body.write().await = json!({
            "keys": [{
                "kty": "EC", "crv": "P-256", "kid": "k2", "alg": "ES256", "use": "sig",
                "x": EC_K2_X, "y": EC_K2_Y
            }]
        });
        tokio::time::sleep(Duration::from_millis(100)).await;
        let tok_k2 = sign_es256(EC_K2_PEM, "k2", claims.clone());
        let r_rot = app
            .clone()
            .oneshot(
                Request::post("/alpha/items")
                    .header(header::AUTHORIZATION, format!("Bearer {tok_k2}"))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(r_rot.status(), StatusCode::CREATED);
        assert_eq!(fetch_count.load(Ordering::SeqCst), 3);

        // 6. Unreachable JWKS with empty cache returns 503 authentication-unavailable
        let dead_listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let dead_addr = dead_listener.local_addr().unwrap();
        drop(dead_listener);

        let down_cache = JwksCache::new(
            format!("http://{dead_addr}/jwks.json"),
            Duration::from_secs(300),
            Duration::from_millis(500),
        )
        .unwrap();
        let down_state = GatewayState::new(
            "alpha",
            format!("http://{up_addr}"),
            Duration::from_secs(2),
            &policy,
            JwtVerifierConfig {
                algorithm: Algorithm::ES256,
                key_source: JwtKeySource::Jwks(down_cache),
                issuer: None,
                audience: None,
                role_claim: "role".to_owned(),
            },
            None,
        )
        .unwrap();
        let down_app = router(down_state, httpkit::always_ready());
        let r503 = down_app
            .oneshot(
                Request::post("/alpha/items")
                    .header(header::AUTHORIZATION, format!("Bearer {tok_k1}"))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(r503.status(), StatusCode::SERVICE_UNAVAILABLE);
        let bytes = to_bytes(r503.into_body(), 1024).await.unwrap();
        let parsed: Value = serde_json::from_slice(&bytes).unwrap();
        assert_eq!(parsed, json!({"refusal": "authentication-unavailable"}));
    }

    #[tokio::test]
    async fn gateway_jwks_single_flight_and_post_failure_cooldown() {
        use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

        use axum::routing::get;

        let up_listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let up_addr = up_listener.local_addr().unwrap();
        let upstream = Router::new().route(
            "/alpha/items",
            post(|| async { httpkit::json_value(StatusCode::CREATED, &json!({"ok": true})) }),
        );
        tokio::spawn(async move {
            let _ = axum::serve(up_listener, upstream).await;
        });

        let fail_jwks = Arc::new(AtomicBool::new(true));
        let fetch_count = Arc::new(AtomicUsize::new(0));
        let fail_srv = fail_jwks.clone();
        let count_srv = fetch_count.clone();
        let jwks_listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let jwks_addr = jwks_listener.local_addr().unwrap();
        let jwks_app = Router::new().route(
            "/jwks.json",
            get(move || {
                let fail = fail_srv.clone();
                let count = count_srv.clone();
                async move {
                    count.fetch_add(1, Ordering::SeqCst);
                    tokio::time::sleep(Duration::from_millis(50)).await;
                    if fail.load(Ordering::SeqCst) {
                        return (StatusCode::INTERNAL_SERVER_ERROR, "down").into_response();
                    }
                    httpkit::json_value(
                        StatusCode::OK,
                        &json!({
                            "keys": [{
                                "kty": "EC", "crv": "P-256", "kid": "k1", "alg": "ES256", "use": "sig",
                                "x": EC_K1_X, "y": EC_K1_Y
                            }]
                        }),
                    )
                }
            }),
        );
        tokio::spawn(async move {
            let _ = axum::serve(jwks_listener, jwks_app).await;
        });

        let policy = EdgePolicy::from_yaml(SAMPLE_POLICY).unwrap();
        let cache = JwksCache::with_min_refresh_interval(
            format!("http://{jwks_addr}/jwks.json"),
            Duration::from_secs(300),
            Duration::from_secs(2),
            Duration::from_millis(120),
        )
        .unwrap();
        let state = GatewayState::new(
            "alpha",
            format!("http://{up_addr}"),
            Duration::from_secs(2),
            &policy,
            JwtVerifierConfig {
                algorithm: Algorithm::ES256,
                key_source: JwtKeySource::Jwks(cache),
                issuer: None,
                audience: None,
                role_claim: "role".to_owned(),
            },
            None,
        )
        .unwrap();
        let app = router(state, httpkit::always_ready());

        let exp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_secs()
            + 3600;
        let tok_k1 = sign_es256(
            EC_K1_PEM,
            "k1",
            json!({"sub": "U-1", "role": "buyer", "email": "u1@example.test", "exp": exp}),
        );

        // 1. Failing JWKS: 4 concurrent requests trigger ONLY 1 HTTP fetch and all return 503
        let mut futs = Vec::new();
        for _ in 0..4 {
            let app_c = app.clone();
            let tok_c = tok_k1.clone();
            futs.push(tokio::spawn(async move {
                app_c
                    .oneshot(
                        Request::post("/alpha/items")
                            .header(header::AUTHORIZATION, format!("Bearer {tok_c}"))
                            .body(Body::empty())
                            .unwrap(),
                    )
                    .await
                    .unwrap()
                    .status()
            }));
        }
        for f in futs {
            assert_eq!(f.await.unwrap(), StatusCode::SERVICE_UNAVAILABLE);
        }
        assert_eq!(
            fetch_count.load(Ordering::SeqCst),
            1,
            "single-flight must collapse concurrent failing fetches into one"
        );

        // 2. Immediate follow-up inside min_refresh_interval returns 503 without hitting JWKS again
        let r_cooldown = app
            .clone()
            .oneshot(
                Request::post("/alpha/items")
                    .header(header::AUTHORIZATION, format!("Bearer {tok_k1}"))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(r_cooldown.status(), StatusCode::SERVICE_UNAVAILABLE);
        assert_eq!(
            fetch_count.load(Ordering::SeqCst),
            1,
            "post-failure cooldown must avoid hammering failing JWKS"
        );

        // 3. JWKS recovers; after cooldown, 6 concurrent requests perform strictly 1 fetch and all return 201
        fail_jwks.store(false, Ordering::SeqCst);
        tokio::time::sleep(Duration::from_millis(140)).await;
        let mut ok_futs = Vec::new();
        for _ in 0..6 {
            let app_c = app.clone();
            let tok_c = tok_k1.clone();
            ok_futs.push(tokio::spawn(async move {
                app_c
                    .oneshot(
                        Request::post("/alpha/items")
                            .header(header::AUTHORIZATION, format!("Bearer {tok_c}"))
                            .body(Body::empty())
                            .unwrap(),
                    )
                    .await
                    .unwrap()
                    .status()
            }));
        }
        for f in ok_futs {
            assert_eq!(f.await.unwrap(), StatusCode::CREATED);
        }
        assert_eq!(
            fetch_count.load(Ordering::SeqCst),
            2,
            "single-flight must collapse concurrent recovery fetches into one"
        );
    }

    #[test]
    fn role_claim_matching_supports_single_array_nested_and_namespaced_claims() {
        let flat_single: serde_json::Map<String, Value> =
            serde_json::from_value(json!({"role": "buyer"})).unwrap();
        assert!(claim_matches_role(&flat_single, "role", "buyer"));
        assert!(!claim_matches_role(&flat_single, "role", "inspector"));
        assert_eq!(extract_roles(&flat_single, "role"), vec!["buyer"]);

        let flat_array: serde_json::Map<String, Value> =
            serde_json::from_value(json!({"roles": ["inspector", "buyer", "buyer", 42, null, ""]}))
                .unwrap();
        assert!(claim_matches_role(&flat_array, "roles", "buyer"));
        assert!(claim_matches_role(&flat_array, "roles", "inspector"));
        assert!(!claim_matches_role(&flat_array, "roles", "operator"));
        assert_eq!(
            extract_roles(&flat_array, "roles"),
            vec!["inspector", "buyer"]
        );

        let nested: serde_json::Map<String, Value> =
            serde_json::from_value(json!({"realm_access": {"roles": ["auditor", "buyer"]}}))
                .unwrap();
        assert!(claim_matches_role(&nested, "realm_access.roles", "buyer"));
        assert!(claim_matches_role(&nested, "realm_access.roles", "auditor"));
        assert!(!claim_matches_role(
            &nested,
            "realm_access.roles",
            "operator"
        ));
        assert!(!claim_matches_role(&nested, ".realm_access.roles", "buyer"));
        assert!(!claim_matches_role(&nested, "realm_access.", "buyer"));
        assert!(!claim_matches_role(&nested, "realm_access..roles", "buyer"));
        assert!(!claim_matches_role(&nested, "", "buyer"));
        assert!(!claim_matches_role(&nested, "realm_access.roles", ""));

        let namespaced: serde_json::Map<String, Value> =
            serde_json::from_value(json!({"https://idp.example/roles": ["buyer", "inspector"]}))
                .unwrap();
        assert!(claim_matches_role(
            &namespaced,
            "https://idp.example/roles",
            "buyer"
        ));
        assert!(!claim_matches_role(
            &namespaced,
            "https://idp.example/roles",
            "operator"
        ));

        let malformed: serde_json::Map<String, Value> = serde_json::from_value(json!({
            "realm_access": "not-an-object",
            "empty_roles": [],
            "num_role": 7
        }))
        .unwrap();
        assert!(!claim_matches_role(
            &malformed,
            "realm_access.roles",
            "buyer"
        ));
        assert!(!claim_matches_role(&malformed, "empty_roles", "buyer"));
        assert!(!claim_matches_role(&malformed, "num_role", "buyer"));
    }

    #[tokio::test]
    async fn gateway_authorizes_multi_role_array_and_dot_path_claims() {
        const MULTI_ROLE_POLICY: &str = r#"
jwt:
  default_role_claim: "role"
roles:
  buyer:
    headers:
      x-buyer-id: "sub"
      x-buyer-email: "email"
  inspector:
    headers:
      x-inspector-id: "sub"
  operator:
    headers:
      x-operator-id: "sub"
strip_incoming_headers:
  - "x-buyer-id"
  - "x-buyer-email"
  - "x-inspector-id"
  - "x-operator-id"
forwarded_headers:
  - "x-request-id"
routes:
  - context: "alpha"
    method: "POST"
    path: "/alpha/items"
    role: "buyer"
    required_claims: ["sub", "email"]
  - context: "alpha"
    method: "POST"
    path: "/alpha/reviews"
    role: "inspector"
    required_claims: ["sub"]
  - context: "alpha"
    method: "POST"
    path: "/alpha/dispatch"
    role: "operator"
    required_claims: ["sub"]
"#;

        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let upstream = Router::new()
            .route(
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
            )
            .route(
                "/alpha/reviews",
                post(|headers: HeaderMap| async move {
                    let id = headers
                        .get("x-inspector-id")
                        .and_then(|v| v.to_str().ok())
                        .unwrap_or("");
                    httpkit::json_value(StatusCode::OK, &json!({"inspector": id}))
                }),
            )
            .route(
                "/alpha/dispatch",
                post(|| async { httpkit::json_value(StatusCode::OK, &json!({"ok": true})) }),
            );
        tokio::spawn(async move {
            let _ = axum::serve(listener, upstream).await;
        });

        let policy = EdgePolicy::from_yaml(MULTI_ROLE_POLICY).unwrap();
        let secret = "multi-role-secret";
        let future_exp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_secs()
            + 3600;

        // 1. Flat `roles` array claim
        let flat_state = GatewayState::new(
            "alpha",
            format!("http://{addr}"),
            Duration::from_secs(2),
            &policy,
            JwtVerifierConfig {
                algorithm: Algorithm::HS256,
                key_source: JwtKeySource::Static(DecodingKey::from_secret(secret.as_bytes())),
                issuer: None,
                audience: None,
                role_claim: "roles".to_owned(),
            },
            None,
        )
        .unwrap();
        let flat_app = router(flat_state, httpkit::always_ready());
        let multi_tok = sign_token(
            secret,
            json!({
                "sub": "U-MULTI",
                "email": "multi@example.test",
                "roles": ["buyer", "inspector"],
                "exp": future_exp
            }),
        );

        let r_buyer = flat_app
            .clone()
            .oneshot(
                Request::post("/alpha/items")
                    .header(header::AUTHORIZATION, format!("Bearer {multi_tok}"))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(r_buyer.status(), StatusCode::CREATED);
        let buyer_body: Value =
            serde_json::from_slice(&to_bytes(r_buyer.into_body(), 1024).await.unwrap()).unwrap();
        assert_eq!(
            buyer_body,
            json!({"id": "U-MULTI", "email": "multi@example.test"})
        );

        let r_inspector = flat_app
            .clone()
            .oneshot(
                Request::post("/alpha/reviews")
                    .header(header::AUTHORIZATION, format!("Bearer {multi_tok}"))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(r_inspector.status(), StatusCode::OK);
        let insp_body: Value =
            serde_json::from_slice(&to_bytes(r_inspector.into_body(), 1024).await.unwrap())
                .unwrap();
        assert_eq!(insp_body, json!({"inspector": "U-MULTI"}));

        let r_forbidden = flat_app
            .oneshot(
                Request::post("/alpha/dispatch")
                    .header(header::AUTHORIZATION, format!("Bearer {multi_tok}"))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(r_forbidden.status(), StatusCode::FORBIDDEN);

        // 2. Nested dot-path `realm_access.roles` claim
        let nested_state = GatewayState::new(
            "alpha",
            format!("http://{addr}"),
            Duration::from_secs(2),
            &policy,
            JwtVerifierConfig {
                algorithm: Algorithm::HS256,
                key_source: JwtKeySource::Static(DecodingKey::from_secret(secret.as_bytes())),
                issuer: None,
                audience: None,
                role_claim: "realm_access.roles".to_owned(),
            },
            None,
        )
        .unwrap();
        let nested_app = router(nested_state, httpkit::always_ready());
        let nested_tok = sign_token(
            secret,
            json!({
                "sub": "U-NESTED",
                "email": "nested@example.test",
                "realm_access": { "roles": ["buyer"] },
                "exp": future_exp
            }),
        );

        let r_nested_ok = nested_app
            .clone()
            .oneshot(
                Request::post("/alpha/items")
                    .header(header::AUTHORIZATION, format!("Bearer {nested_tok}"))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(r_nested_ok.status(), StatusCode::CREATED);

        let r_nested_403 = nested_app
            .oneshot(
                Request::post("/alpha/reviews")
                    .header(header::AUTHORIZATION, format!("Bearer {nested_tok}"))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(r_nested_403.status(), StatusCode::FORBIDDEN);
    }
}
