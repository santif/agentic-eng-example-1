//! Declarative Backend-for-Frontend (BFF) session, CSRF, OIDC PKCE, multi-upstream proxy,
//! and static SPA asset router built on shared `EdgePolicy` rules.

use std::collections::{BTreeMap, HashMap};
use std::path::{Component, Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use async_trait::async_trait;
use axum::Router;
use axum::body::{Body, to_bytes};
use axum::extract::{Request, State};
use axum::http::{HeaderMap, HeaderName, HeaderValue, Method, StatusCode, header};
use axum::response::{IntoResponse, Response};
use base64::Engine as _;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use chrono::{SecondsFormat, TimeZone, Utc};
use rediskit::{KvStoreError, RateDecision, RateLimitError, RateLimiter, RedisKvStore};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use subtle::ConstantTimeEq;
use thiserror::Error;
use tokio::sync::RwLock;

use crate::{
    EdgePolicy, JwtVerifierConfig, RoleHeaderMap, RouteRule, path_matches, unauthenticated,
    verify_bearer_jwt, verify_jwt_token_str,
};

const PKCE_TTL_SECS: u64 = 300;
const MAX_AUTH_BODY_BYTES: usize = 64 * 1024;
const MAX_PROXY_BODY_BYTES: usize = 4 * 1024 * 1024;

fn default_api_prefix() -> String {
    "/api".to_owned()
}

/// Declarative multi-portal BFF configuration parsed from YAML.
#[derive(Debug, Clone, Deserialize)]
pub struct BffPolicy {
    pub version: String,
    pub edge_contract: String,
    #[serde(default = "default_api_prefix")]
    pub api_prefix: String,
    pub session: BffSessionPolicy,
    #[serde(default)]
    pub bff_refusals: Vec<BffRefusalSpec>,
    pub portals: BTreeMap<String, BffPortalSpec>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct BffSessionPolicy {
    pub secure_cookie_name: String,
    pub insecure_cookie_name: String,
    pub pkce_cookie_name: String,
    #[serde(default)]
    pub secure_pkce_cookie_name: Option<String>,
    #[serde(default)]
    pub insecure_pkce_cookie_name: Option<String>,
    pub csrf_header: String,
    pub redis_key_prefix: String,
    pub rate_limit_key_prefix: String,
    pub endpoints: BffSessionEndpoints,
}

#[derive(Debug, Clone, Deserialize)]
pub struct BffSessionEndpoints {
    pub login: String,
    pub callback: String,
    pub session: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct BffRefusalSpec {
    pub code: String,
    pub status: u16,
    #[serde(default)]
    pub headers: Vec<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct BffPortalSpec {
    pub portal: String,
    pub role: String,
    pub upstreams: BTreeMap<String, BffUpstreamSpec>,
    pub routes: Vec<BffRouteRef>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct BffUpstreamSpec {
    pub url_env: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct BffRouteRef {
    pub context: String,
    pub method: String,
    pub path: String,
    #[serde(default)]
    pub use_case: Option<String>,
}

/// Resolved portal routing & role policy validated against the authoritative `EdgePolicy`.
#[derive(Debug, Clone)]
pub struct ResolvedPortalPolicy {
    pub bff_name: String,
    pub portal: String,
    pub role: String,
    pub api_prefix: String,
    pub session: BffSessionPolicy,
    pub upstreams: BTreeMap<String, BffUpstreamSpec>,
    pub routes: Vec<RouteRule>,
}

#[derive(Debug, Error)]
pub enum BffConfigError {
    #[error("failed to parse BFF policy YAML: {0}")]
    PolicyParse(#[from] serde_yaml_ng::Error),
    #[error("unknown BFF portal '{0}'")]
    UnknownPortal(String),
    #[error("invalid BFF configuration: {0}")]
    InvalidPolicy(String),
}

impl BffPolicy {
    pub fn from_yaml(yaml: &str) -> Result<Self, BffConfigError> {
        Ok(serde_yaml_ng::from_str(yaml)?)
    }

    /// Validates a named portal entry against `EdgePolicy` so role mappings, required claims,
    /// and allowed routes cannot drift from the edge contract.
    pub fn resolve_portal(
        &self,
        bff_name: &str,
        edge: &EdgePolicy,
    ) -> Result<ResolvedPortalPolicy, BffConfigError> {
        let api_prefix = self.api_prefix.trim_end_matches('/').to_owned();
        if !api_prefix.starts_with('/') || api_prefix.len() < 2 {
            return Err(BffConfigError::InvalidPolicy(format!(
                "api_prefix '{}' must start with '/' and have at least one segment",
                self.api_prefix
            )));
        }

        let Some(spec) = self.portals.get(bff_name) else {
            return Err(BffConfigError::UnknownPortal(bff_name.to_owned()));
        };

        if !edge.roles.contains_key(&spec.role) {
            return Err(BffConfigError::InvalidPolicy(format!(
                "portal '{bff_name}' references unknown edge role '{}'",
                spec.role
            )));
        }

        let mut resolved_routes = Vec::with_capacity(spec.routes.len());
        for r in &spec.routes {
            if !spec.upstreams.contains_key(&r.context) {
                return Err(BffConfigError::InvalidPolicy(format!(
                    "portal '{bff_name}' route {} {} references undeclared upstream context '{}'",
                    r.method, r.path, r.context
                )));
            }
            let Some(edge_rule) = edge.routes.iter().find(|er| {
                er.context == r.context
                    && er.method.eq_ignore_ascii_case(&r.method)
                    && er.path == r.path
            }) else {
                return Err(BffConfigError::InvalidPolicy(format!(
                    "portal '{bff_name}' route {} {} (context '{}') does not exist in edge policy",
                    r.method, r.path, r.context
                )));
            };
            if edge_rule.role != spec.role {
                return Err(BffConfigError::InvalidPolicy(format!(
                    "portal '{bff_name}' has role '{}' but route {} {} requires edge role '{}'",
                    spec.role, r.method, r.path, edge_rule.role
                )));
            }
            if let (Some(bff_uc), Some(edge_uc)) = (&r.use_case, &edge_rule.use_case)
                && bff_uc != edge_uc
            {
                return Err(BffConfigError::InvalidPolicy(format!(
                    "portal '{bff_name}' route {} {} use_case '{}' mismatches edge use_case '{}'",
                    r.method, r.path, bff_uc, edge_uc
                )));
            }
            resolved_routes.push(edge_rule.clone());
        }

        Ok(ResolvedPortalPolicy {
            bff_name: bff_name.to_owned(),
            portal: spec.portal.clone(),
            role: spec.role.clone(),
            api_prefix,
            session: self.session.clone(),
            upstreams: spec.upstreams.clone(),
            routes: resolved_routes,
        })
    }
}

/// Server-side session payload stored in Redis (never holds the raw bearer JWT).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct SessionRecord {
    pub sub: String,
    pub role: String,
    #[serde(default)]
    pub email: Option<String>,
    #[serde(default)]
    pub claims: BTreeMap<String, String>,
    pub csrf_token: String,
    pub expires_at_epoch_secs: u64,
}

/// Short-lived server-side OIDC PKCE state bound to an `HttpOnly` handshake cookie.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct PkceHandshake {
    pub state: String,
    pub nonce: String,
    pub code_verifier: String,
    pub return_to: String,
}

#[derive(Debug, Error)]
pub enum SessionStoreError {
    #[error("session backend unavailable: {0}")]
    Unavailable(String),
}

impl From<KvStoreError> for SessionStoreError {
    fn from(err: KvStoreError) -> Self {
        Self::Unavailable(err.to_string())
    }
}

/// Pluggable server-side session & PKCE handshake store.
#[async_trait]
pub trait SessionBackend: Send + Sync {
    async fn ping(&self) -> Result<(), SessionStoreError>;
    async fn store_session(
        &self,
        key: &str,
        record: &SessionRecord,
        ttl_secs: u64,
    ) -> Result<(), SessionStoreError>;
    async fn load_session(&self, key: &str) -> Result<Option<SessionRecord>, SessionStoreError>;
    async fn delete_session(&self, key: &str) -> Result<(), SessionStoreError>;
    async fn store_pkce(
        &self,
        key: &str,
        handshake: &PkceHandshake,
        ttl_secs: u64,
    ) -> Result<(), SessionStoreError>;
    async fn consume_pkce(&self, key: &str) -> Result<Option<PkceHandshake>, SessionStoreError>;
}

/// Production Redis-backed session store built on `rediskit::RedisKvStore`.
#[derive(Clone)]
pub struct RedisSessionBackend {
    kv: RedisKvStore,
}

impl RedisSessionBackend {
    pub fn new(kv: RedisKvStore) -> Self {
        Self { kv }
    }

    pub async fn connect(redis_url: &str) -> Result<Self, SessionStoreError> {
        Ok(Self {
            kv: RedisKvStore::connect(redis_url).await?,
        })
    }
}

#[async_trait]
impl SessionBackend for RedisSessionBackend {
    async fn ping(&self) -> Result<(), SessionStoreError> {
        self.kv.ping().await?;
        Ok(())
    }

    async fn store_session(
        &self,
        key: &str,
        record: &SessionRecord,
        ttl_secs: u64,
    ) -> Result<(), SessionStoreError> {
        let json = serde_json::to_string(record)
            .map_err(|e| SessionStoreError::Unavailable(e.to_string()))?;
        self.kv.set_ex(key, &json, ttl_secs).await?;
        Ok(())
    }

    async fn load_session(&self, key: &str) -> Result<Option<SessionRecord>, SessionStoreError> {
        let Some(raw) = self.kv.get(key).await? else {
            return Ok(None);
        };
        let Ok(record) = serde_json::from_str::<SessionRecord>(&raw) else {
            let _ = self.kv.del(key).await;
            return Ok(None);
        };
        if now_epoch_secs() >= record.expires_at_epoch_secs {
            let _ = self.kv.del(key).await;
            return Ok(None);
        }
        Ok(Some(record))
    }

    async fn delete_session(&self, key: &str) -> Result<(), SessionStoreError> {
        let _ = self.kv.del(key).await?;
        Ok(())
    }

    async fn store_pkce(
        &self,
        key: &str,
        handshake: &PkceHandshake,
        ttl_secs: u64,
    ) -> Result<(), SessionStoreError> {
        let json = serde_json::to_string(handshake)
            .map_err(|e| SessionStoreError::Unavailable(e.to_string()))?;
        self.kv.set_ex(key, &json, ttl_secs).await?;
        Ok(())
    }

    async fn consume_pkce(&self, key: &str) -> Result<Option<PkceHandshake>, SessionStoreError> {
        let raw = self.kv.get_del(key).await?;
        Ok(raw.and_then(|s| serde_json::from_str::<PkceHandshake>(&s).ok()))
    }
}

/// Zero-container in-memory session store for fast deterministic tests.
#[derive(Clone, Default)]
pub struct InMemorySessionBackend {
    entries: Arc<RwLock<HashMap<String, (String, Instant)>>>,
}

impl InMemorySessionBackend {
    pub fn new() -> Self {
        Self::default()
    }
}

#[async_trait]
impl SessionBackend for InMemorySessionBackend {
    async fn ping(&self) -> Result<(), SessionStoreError> {
        Ok(())
    }

    async fn store_session(
        &self,
        key: &str,
        record: &SessionRecord,
        ttl_secs: u64,
    ) -> Result<(), SessionStoreError> {
        let json = serde_json::to_string(record)
            .map_err(|e| SessionStoreError::Unavailable(e.to_string()))?;
        let expires = Instant::now() + Duration::from_secs(ttl_secs.max(1));
        self.entries
            .write()
            .await
            .insert(key.to_owned(), (json, expires));
        Ok(())
    }

    async fn load_session(&self, key: &str) -> Result<Option<SessionRecord>, SessionStoreError> {
        let mut guard = self.entries.write().await;
        let Some((raw, exp_instant)) = guard.get(key) else {
            return Ok(None);
        };
        if Instant::now() >= *exp_instant {
            guard.remove(key);
            return Ok(None);
        }
        let Ok(record) = serde_json::from_str::<SessionRecord>(raw) else {
            guard.remove(key);
            return Ok(None);
        };
        if now_epoch_secs() >= record.expires_at_epoch_secs {
            guard.remove(key);
            return Ok(None);
        }
        Ok(Some(record))
    }

    async fn delete_session(&self, key: &str) -> Result<(), SessionStoreError> {
        self.entries.write().await.remove(key);
        Ok(())
    }

    async fn store_pkce(
        &self,
        key: &str,
        handshake: &PkceHandshake,
        ttl_secs: u64,
    ) -> Result<(), SessionStoreError> {
        let json = serde_json::to_string(handshake)
            .map_err(|e| SessionStoreError::Unavailable(e.to_string()))?;
        let expires = Instant::now() + Duration::from_secs(ttl_secs.max(1));
        self.entries
            .write()
            .await
            .insert(key.to_owned(), (json, expires));
        Ok(())
    }

    async fn consume_pkce(&self, key: &str) -> Result<Option<PkceHandshake>, SessionStoreError> {
        let removed = self.entries.write().await.remove(key);
        let Some((raw, exp_instant)) = removed else {
            return Ok(None);
        };
        if Instant::now() >= exp_instant {
            return Ok(None);
        }
        Ok(serde_json::from_str::<PkceHandshake>(&raw).ok())
    }
}

/// Confidential OIDC relying-party configuration for PKCE authorization-code flow.
#[derive(Debug, Clone)]
pub struct OidcClientConfig {
    pub authorization_endpoint: String,
    pub token_endpoint: String,
    pub client_id: String,
    pub client_secret: String,
    pub redirect_uri: String,
    pub scopes: String,
}

/// Runtime options controlling cookies, CSRF origins, dev token exchange, and static SPA files.
#[derive(Debug, Clone)]
pub struct BffRuntimeOptions {
    pub cookie_secure: bool,
    pub session_max_ttl_secs: u64,
    pub dev_auth_token_exchange: bool,
    pub allowed_origins: Vec<String>,
    pub oidc: Option<OidcClientConfig>,
    pub static_dir: Option<PathBuf>,
}

impl Default for BffRuntimeOptions {
    fn default() -> Self {
        Self {
            cookie_secure: true,
            session_max_ttl_secs: 28_800,
            dev_auth_token_exchange: false,
            allowed_origins: Vec::new(),
            oidc: None,
            static_dir: None,
        }
    }
}

/// Shared BFF gateway runtime state.
#[derive(Clone)]
pub struct BffState {
    pub portal: ResolvedPortalPolicy,
    pub upstreams: BTreeMap<String, String>,
    pub upstream_timeout: Duration,
    pub roles: HashMap<String, RoleHeaderMap>,
    pub strip_incoming_headers: Vec<String>,
    pub forwarded_headers: Vec<String>,
    pub jwt: JwtVerifierConfig,
    pub sessions: Arc<dyn SessionBackend>,
    pub rate_limiter: Option<RateLimiter>,
    pub options: BffRuntimeOptions,
    pub canonical_static_dir: Option<PathBuf>,
    pub client: reqwest::Client,
}

impl BffState {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        portal: ResolvedPortalPolicy,
        upstreams: BTreeMap<String, String>,
        upstream_timeout: Duration,
        edge: &EdgePolicy,
        jwt: JwtVerifierConfig,
        sessions: Arc<dyn SessionBackend>,
        rate_limiter: Option<RateLimiter>,
        mut options: BffRuntimeOptions,
    ) -> Result<Self, String> {
        for ctx in portal.upstreams.keys() {
            let Some(url) = upstreams.get(ctx) else {
                return Err(format!(
                    "missing upstream URL for context '{ctx}' on portal '{}'",
                    portal.bff_name
                ));
            };
            if url.trim().is_empty() {
                return Err(format!(
                    "blank upstream URL for context '{ctx}' on portal '{}'",
                    portal.bff_name
                ));
            }
        }

        let normalized_upstreams = upstreams
            .into_iter()
            .map(|(k, v)| (k, v.trim_end_matches('/').to_owned()))
            .collect();

        options.allowed_origins = options
            .allowed_origins
            .into_iter()
            .map(|o| o.trim().trim_end_matches('/').to_ascii_lowercase())
            .filter(|o| !o.is_empty())
            .collect();

        let canonical_static_dir =
            match &options.static_dir {
                Some(dir) => Some(std::fs::canonicalize(dir).map_err(|e| {
                    format!("failed to resolve STATIC_DIR '{}': {e}", dir.display())
                })?),
                None => None,
            };

        let client = reqwest::Client::builder()
            .timeout(upstream_timeout)
            .redirect(reqwest::redirect::Policy::none())
            .build()
            .map_err(|e| e.to_string())?;

        Ok(Self {
            portal,
            upstreams: normalized_upstreams,
            upstream_timeout,
            roles: edge.roles.clone(),
            strip_incoming_headers: edge
                .strip_incoming_headers
                .iter()
                .map(|h| h.to_ascii_lowercase())
                .collect(),
            forwarded_headers: edge
                .forwarded_headers
                .iter()
                .map(|h| h.to_ascii_lowercase())
                .collect(),
            jwt,
            sessions,
            rate_limiter,
            options,
            canonical_static_dir,
            client,
        })
    }

    fn session_cookie_name(&self) -> &str {
        if self.options.cookie_secure {
            &self.portal.session.secure_cookie_name
        } else {
            &self.portal.session.insecure_cookie_name
        }
    }

    fn pkce_cookie_name(&self) -> String {
        if self.options.cookie_secure
            && let Some(explicit) = &self.portal.session.secure_pkce_cookie_name
        {
            return explicit.clone();
        }
        if !self.options.cookie_secure
            && let Some(explicit) = &self.portal.session.insecure_pkce_cookie_name
        {
            return explicit.clone();
        }
        let base = self
            .portal
            .session
            .pkce_cookie_name
            .strip_prefix("__Host-")
            .unwrap_or(&self.portal.session.pkce_cookie_name);
        if self.options.cookie_secure {
            format!("__Host-{base}")
        } else {
            base.to_owned()
        }
    }

    fn session_redis_key(&self, session_id: &str) -> String {
        format!(
            "{}:{}:{session_id}",
            self.portal.session.redis_key_prefix, self.portal.portal
        )
    }

    fn pkce_redis_key(&self, handshake_id: &str) -> String {
        format!(
            "{}:pkce:{}:{handshake_id}",
            self.portal.session.redis_key_prefix, self.portal.portal
        )
    }
}

/// Builds an Axum BFF router handling `/auth/*`, `/api/*`, optional static SPA assets, and health checks.
pub fn bff_router(state: BffState, ready_check: httpkit::ReadinessCheck) -> Router {
    let app = Router::new()
        .fallback(handle_bff_request)
        .with_state(Arc::new(state));
    httpkit::with_health_routes(app, ready_check)
}

async fn handle_bff_request(State(state): State<Arc<BffState>>, req: Request) -> Response {
    let path = req.uri().path().to_owned();
    let endpoints = &state.portal.session.endpoints;

    if path == endpoints.login {
        return handle_auth_login(&state, req).await;
    }
    if path == endpoints.callback {
        return handle_auth_callback(&state, req).await;
    }
    if path == endpoints.session {
        return handle_auth_session(&state, req).await;
    }
    if path.starts_with("/auth/") || path == "/auth" {
        return httpkit::refusal(StatusCode::NOT_FOUND, "route-not-found");
    }

    let api_prefix = &state.portal.api_prefix;
    if path == *api_prefix || path.starts_with(&format!("{api_prefix}/")) {
        let stripped = &path[api_prefix.len()..];
        let upstream_path = if stripped.is_empty() { "/" } else { stripped };
        return handle_api_proxy(&state, req, upstream_path).await;
    }

    if let Some(root_dir) = &state.canonical_static_dir {
        return handle_static_spa(root_dir, req).await;
    }

    httpkit::refusal(StatusCode::NOT_FOUND, "route-not-found")
}

async fn handle_auth_login(state: &BffState, req: Request) -> Response {
    if *req.method() != Method::GET {
        return method_not_allowed("GET");
    }
    let Some(oidc) = &state.options.oidc else {
        return httpkit::refusal(
            StatusCode::SERVICE_UNAVAILABLE,
            "authentication-unavailable",
        );
    };

    let return_to = req
        .uri()
        .query()
        .and_then(|q| query_param(q, "return_to"))
        .filter(|target| is_safe_relative_return_to(target))
        .unwrap_or_else(|| "/".to_owned());

    let Ok(handshake_id) = random_token_256() else {
        return httpkit::refusal(
            StatusCode::SERVICE_UNAVAILABLE,
            "authentication-unavailable",
        );
    };
    let Ok(oidc_state) = random_token_256() else {
        return httpkit::refusal(
            StatusCode::SERVICE_UNAVAILABLE,
            "authentication-unavailable",
        );
    };
    let Ok(nonce) = random_token_256() else {
        return httpkit::refusal(
            StatusCode::SERVICE_UNAVAILABLE,
            "authentication-unavailable",
        );
    };
    let Ok(code_verifier) = random_token_256() else {
        return httpkit::refusal(
            StatusCode::SERVICE_UNAVAILABLE,
            "authentication-unavailable",
        );
    };
    let code_challenge = pkce_s256_challenge(&code_verifier);

    let handshake = PkceHandshake {
        state: oidc_state.clone(),
        nonce: nonce.clone(),
        code_verifier,
        return_to,
    };
    if state
        .sessions
        .store_pkce(
            &state.pkce_redis_key(&handshake_id),
            &handshake,
            PKCE_TTL_SECS,
        )
        .await
        .is_err()
    {
        return httpkit::refusal(StatusCode::SERVICE_UNAVAILABLE, "session-unavailable");
    }

    let sep = if oidc.authorization_endpoint.contains('?') {
        '&'
    } else {
        '?'
    };
    let redirect_target = format!(
        "{}{sep}response_type=code&client_id={}&redirect_uri={}&scope={}&state={}&nonce={}&code_challenge={}&code_challenge_method=S256",
        oidc.authorization_endpoint,
        percent_encode(&oidc.client_id),
        percent_encode(&oidc.redirect_uri),
        percent_encode(&oidc.scopes),
        percent_encode(&oidc_state),
        percent_encode(&nonce),
        percent_encode(&code_challenge),
    );

    let pkce_cookie_name = state.pkce_cookie_name();
    let pkce_cookie = build_cookie(
        &pkce_cookie_name,
        &handshake_id,
        PKCE_TTL_SECS,
        state.options.cookie_secure,
    );

    let mut resp = StatusCode::FOUND.into_response();
    if let Ok(loc) = HeaderValue::from_str(&redirect_target) {
        resp.headers_mut().insert(header::LOCATION, loc);
    }
    if let Ok(cookie_hv) = HeaderValue::from_str(&pkce_cookie) {
        resp.headers_mut().append(header::SET_COOKIE, cookie_hv);
    }
    resp.headers_mut()
        .insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    resp
}

#[derive(Deserialize)]
struct OidcTokenResponse {
    #[serde(default)]
    id_token: Option<String>,
    #[serde(default)]
    access_token: Option<String>,
}

async fn handle_auth_callback(state: &BffState, req: Request) -> Response {
    if *req.method() != Method::GET {
        return method_not_allowed("GET");
    }
    let Some(oidc) = &state.options.oidc else {
        return httpkit::refusal(
            StatusCode::SERVICE_UNAVAILABLE,
            "authentication-unavailable",
        );
    };

    let pkce_cookie_name = state.pkce_cookie_name();
    let Some(handshake_id) = extract_cookie(req.headers(), &pkce_cookie_name) else {
        return httpkit::refusal(StatusCode::FORBIDDEN, "csrf-rejected");
    };

    let handshake = match state
        .sessions
        .consume_pkce(&state.pkce_redis_key(&handshake_id))
        .await
    {
        Ok(Some(h)) => h,
        Ok(None) => return httpkit::refusal(StatusCode::FORBIDDEN, "csrf-rejected"),
        Err(_) => return httpkit::refusal(StatusCode::SERVICE_UNAVAILABLE, "session-unavailable"),
    };

    let query = req.uri().query().unwrap_or("");
    let Some(returned_state) = query_param(query, "state") else {
        return httpkit::refusal(StatusCode::FORBIDDEN, "csrf-rejected");
    };
    if !constant_time_eq_str(&returned_state, &handshake.state) {
        return httpkit::refusal(StatusCode::FORBIDDEN, "csrf-rejected");
    }

    if query_param(query, "error").is_some() {
        return unauthenticated();
    }
    let Some(code) = query_param(query, "code").filter(|c| !c.trim().is_empty()) else {
        return unauthenticated();
    };

    let form_body = format!(
        "grant_type=authorization_code&code={}&redirect_uri={}&client_id={}&client_secret={}&code_verifier={}",
        percent_encode(&code),
        percent_encode(&oidc.redirect_uri),
        percent_encode(&oidc.client_id),
        percent_encode(&oidc.client_secret),
        percent_encode(&handshake.code_verifier),
    );

    let token_http_resp = match state
        .client
        .post(&oidc.token_endpoint)
        .header(header::CONTENT_TYPE, "application/x-www-form-urlencoded")
        .header(header::ACCEPT, "application/json")
        .body(form_body)
        .send()
        .await
    {
        Ok(r) => r,
        Err(_) => {
            return httpkit::refusal(
                StatusCode::SERVICE_UNAVAILABLE,
                "authentication-unavailable",
            );
        }
    };

    if token_http_resp.status().is_server_error() {
        return httpkit::refusal(
            StatusCode::SERVICE_UNAVAILABLE,
            "authentication-unavailable",
        );
    }
    if !token_http_resp.status().is_success() {
        return unauthenticated();
    }

    let Ok(token_payload) = token_http_resp.json::<OidcTokenResponse>().await else {
        return httpkit::refusal(
            StatusCode::SERVICE_UNAVAILABLE,
            "authentication-unavailable",
        );
    };

    let Some(raw_jwt) = token_payload
        .id_token
        .as_deref()
        .or(token_payload.access_token.as_deref())
    else {
        return unauthenticated();
    };

    let claims = match verify_jwt_token_str(raw_jwt, &state.jwt).await {
        Ok(c) => c,
        Err(resp) => return resp,
    };

    // Enforce OIDC nonce binding against the server-side PKCE record.
    let Some(token_nonce) = claims.get("nonce").and_then(Value::as_str) else {
        return unauthenticated();
    };
    if !constant_time_eq_str(token_nonce, &handshake.nonce) {
        return unauthenticated();
    }

    let (session_id, _record, ttl_secs) = match establish_session_from_claims(state, &claims).await
    {
        Ok(created) => created,
        Err(resp) => return resp,
    };

    let session_cookie = build_cookie(
        state.session_cookie_name(),
        &session_id,
        ttl_secs,
        state.options.cookie_secure,
    );
    let clear_pkce_cookie = build_clear_cookie(&pkce_cookie_name, state.options.cookie_secure);

    let mut resp = StatusCode::FOUND.into_response();
    let loc = HeaderValue::from_str(&handshake.return_to)
        .unwrap_or_else(|_| HeaderValue::from_static("/"));
    resp.headers_mut().insert(header::LOCATION, loc);
    if let Ok(c1) = HeaderValue::from_str(&session_cookie) {
        resp.headers_mut().append(header::SET_COOKIE, c1);
    }
    if let Ok(c2) = HeaderValue::from_str(&clear_pkce_cookie) {
        resp.headers_mut().append(header::SET_COOKIE, c2);
    }
    resp.headers_mut()
        .insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    resp
}

#[derive(Deserialize)]
struct DevSessionExchangeRequest {
    token: String,
}

async fn handle_auth_session(state: &BffState, req: Request) -> Response {
    match *req.method() {
        Method::GET => handle_get_session(state, req.headers()).await,
        Method::DELETE => handle_delete_session(state, req.headers()).await,
        Method::POST if state.options.dev_auth_token_exchange => {
            handle_post_dev_session(state, req).await
        }
        _ => {
            let allow = if state.options.dev_auth_token_exchange {
                "DELETE, GET, POST"
            } else {
                "DELETE, GET"
            };
            method_not_allowed(allow)
        }
    }
}

async fn handle_get_session(state: &BffState, headers: &HeaderMap) -> Response {
    let Some(session_id) = extract_cookie(headers, state.session_cookie_name()) else {
        return unauthenticated();
    };
    let record = match state
        .sessions
        .load_session(&state.session_redis_key(&session_id))
        .await
    {
        Ok(Some(r)) => r,
        Ok(None) => return unauthenticated(),
        Err(_) => return httpkit::refusal(StatusCode::SERVICE_UNAVAILABLE, "session-unavailable"),
    };
    if record.role != state.portal.role {
        return httpkit::refusal(StatusCode::FORBIDDEN, "not-authorised");
    }

    let mut resp = httpkit::json_value(StatusCode::OK, &session_info_json(&record));
    resp.headers_mut()
        .insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    resp
}

async fn handle_post_dev_session(state: &BffState, req: Request) -> Response {
    // 1. Strict JSON Content-Type check (`415 unsupported-media-type` blocks HTML form Login CSRF).
    if !has_json_content_type(req.headers()) {
        return httpkit::refusal(StatusCode::UNSUPPORTED_MEDIA_TYPE, "unsupported-media-type");
    }

    // 2. Fetch-Metadata (`Sec-Fetch-Site`) + `Origin` verification (`403 csrf-rejected`).
    if let Err(resp) = verify_same_origin_intent(
        req.headers(),
        &state.options.allowed_origins,
        state.options.cookie_secure,
    ) {
        return resp;
    }

    // 3. Parse JSON `{"token":"<jwt>"}` (`400 request-unreadable`).
    let Ok(body_bytes) = to_bytes(req.into_body(), MAX_AUTH_BODY_BYTES).await else {
        return httpkit::refusal(StatusCode::BAD_REQUEST, "request-unreadable");
    };
    let Ok(payload) = serde_json::from_slice::<DevSessionExchangeRequest>(&body_bytes) else {
        return httpkit::refusal(StatusCode::BAD_REQUEST, "request-unreadable");
    };

    // 4. Verify JWT signature, claims, expiry, and portal role.
    let claims = match verify_jwt_token_str(payload.token.trim(), &state.jwt).await {
        Ok(c) => c,
        Err(resp) => return resp,
    };

    let (session_id, record, ttl_secs) = match establish_session_from_claims(state, &claims).await {
        Ok(created) => created,
        Err(resp) => return resp,
    };

    let cookie_header = build_cookie(
        state.session_cookie_name(),
        &session_id,
        ttl_secs,
        state.options.cookie_secure,
    );
    let mut resp = httpkit::json_value(StatusCode::OK, &session_info_json(&record));
    if let Ok(hv) = HeaderValue::from_str(&cookie_header) {
        resp.headers_mut().append(header::SET_COOKIE, hv);
    }
    resp.headers_mut()
        .insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    resp
}

async fn handle_delete_session(state: &BffState, headers: &HeaderMap) -> Response {
    let Some(session_id) = extract_cookie(headers, state.session_cookie_name()) else {
        return unauthenticated();
    };
    let key = state.session_redis_key(&session_id);
    let record = match state.sessions.load_session(&key).await {
        Ok(Some(r)) => r,
        Ok(None) => return unauthenticated(),
        Err(_) => return httpkit::refusal(StatusCode::SERVICE_UNAVAILABLE, "session-unavailable"),
    };

    if let Err(resp) = verify_same_origin_intent(
        headers,
        &state.options.allowed_origins,
        state.options.cookie_secure,
    ) {
        return resp;
    }
    if !verify_csrf_header(
        headers,
        &state.portal.session.csrf_header,
        &record.csrf_token,
    ) {
        return httpkit::refusal(StatusCode::FORBIDDEN, "csrf-rejected");
    }

    if state.sessions.delete_session(&key).await.is_err() {
        return httpkit::refusal(StatusCode::SERVICE_UNAVAILABLE, "session-unavailable");
    }

    let clear_cookie = build_clear_cookie(state.session_cookie_name(), state.options.cookie_secure);
    let mut resp = StatusCode::NO_CONTENT.into_response();
    if let Ok(hv) = HeaderValue::from_str(&clear_cookie) {
        resp.headers_mut().append(header::SET_COOKIE, hv);
    }
    resp.headers_mut()
        .insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    resp
}

#[allow(clippy::result_large_err)]
async fn establish_session_from_claims(
    state: &BffState,
    claims: &serde_json::Map<String, Value>,
) -> Result<(String, SessionRecord, u64), Response> {
    let token_role = claims
        .get(&state.jwt.role_claim)
        .and_then(Value::as_str)
        .unwrap_or("");
    if token_role != state.portal.role {
        return Err(httpkit::refusal(StatusCode::FORBIDDEN, "not-authorised"));
    }

    let Some(sub) = claims
        .get("sub")
        .and_then(Value::as_str)
        .filter(|s| !s.trim().is_empty())
    else {
        return Err(unauthenticated());
    };

    let Some(exp) = claims.get("exp").and_then(Value::as_u64) else {
        return Err(unauthenticated());
    };
    let now = now_epoch_secs();
    if now >= exp {
        return Err(unauthenticated());
    }

    let remaining = exp.saturating_sub(now);
    let ttl_secs = remaining.min(state.options.session_max_ttl_secs.max(1));
    if ttl_secs == 0 {
        return Err(unauthenticated());
    }
    let expires_at_epoch_secs = now.saturating_add(ttl_secs);

    let Ok(session_id) = random_token_256() else {
        return Err(httpkit::refusal(
            StatusCode::SERVICE_UNAVAILABLE,
            "session-unavailable",
        ));
    };
    let Ok(csrf_token) = random_token_256() else {
        return Err(httpkit::refusal(
            StatusCode::SERVICE_UNAVAILABLE,
            "session-unavailable",
        ));
    };

    let mut string_claims = BTreeMap::new();
    for (k, v) in claims {
        if let Some(s) = v.as_str()
            && !s.trim().is_empty()
        {
            string_claims.insert(k.clone(), s.to_owned());
        }
    }

    let email = string_claims.get("email").cloned();
    let record = SessionRecord {
        sub: sub.to_owned(),
        role: token_role.to_owned(),
        email,
        claims: string_claims,
        csrf_token,
        expires_at_epoch_secs,
    };

    state
        .sessions
        .store_session(&state.session_redis_key(&session_id), &record, ttl_secs)
        .await
        .map_err(|_| httpkit::refusal(StatusCode::SERVICE_UNAVAILABLE, "session-unavailable"))?;

    Ok((session_id, record, ttl_secs))
}

fn session_info_json(record: &SessionRecord) -> Value {
    let expires_at = Utc
        .timestamp_opt(record.expires_at_epoch_secs as i64, 0)
        .single()
        .map(|dt| dt.to_rfc3339_opts(SecondsFormat::Secs, true))
        .unwrap_or_else(|| "1970-01-01T00:00:00Z".to_owned());

    json!({
        "authenticated": true,
        "sub": record.sub,
        "role": record.role,
        "email": record.email,
        "csrf_token": record.csrf_token,
        "expires_at": expires_at,
    })
}

async fn handle_api_proxy(state: &BffState, req: Request, upstream_path: &str) -> Response {
    let method = req.method().clone();
    let query = req.uri().query().map(ToOwned::to_owned);

    // 1. Match allowed route template & HTTP method for this portal.
    let matching_path: Vec<&RouteRule> = state
        .portal
        .routes
        .iter()
        .filter(|r| path_matches(&r.path, upstream_path))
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
        return method_not_allowed(&allowed.join(", "));
    };

    // 2. Authenticate caller:
    //    - Bearer token callers (CLI/Hurl) bypass cookie & CSRF checks.
    //    - Browser callers authenticate via Redis session cookie and enforce CSRF on mutations.
    let verified_claims: BTreeMap<String, String> = if req
        .headers()
        .contains_key(header::AUTHORIZATION)
    {
        let raw_claims = match verify_bearer_jwt(req.headers(), &state.jwt).await {
            Ok(c) => c,
            Err(resp) => return resp,
        };
        let token_role = raw_claims
            .get(&state.jwt.role_claim)
            .and_then(Value::as_str)
            .unwrap_or("");
        if token_role != rule.role {
            return httpkit::refusal(StatusCode::FORBIDDEN, "not-authorised");
        }
        let mut map = BTreeMap::new();
        for (k, v) in &raw_claims {
            if let Some(s) = v.as_str()
                && !s.trim().is_empty()
            {
                map.insert(k.clone(), s.to_owned());
            }
        }
        map
    } else {
        let Some(session_id) = extract_cookie(req.headers(), state.session_cookie_name()) else {
            return unauthenticated();
        };
        let record = match state
            .sessions
            .load_session(&state.session_redis_key(&session_id))
            .await
        {
            Ok(Some(r)) => r,
            Ok(None) => return unauthenticated(),
            Err(_) => {
                return httpkit::refusal(StatusCode::SERVICE_UNAVAILABLE, "session-unavailable");
            }
        };
        if record.role != rule.role {
            return httpkit::refusal(StatusCode::FORBIDDEN, "not-authorised");
        }
        if is_mutating_method(&method) {
            if let Err(resp) = verify_same_origin_intent(
                req.headers(),
                &state.options.allowed_origins,
                state.options.cookie_secure,
            ) {
                return resp;
            }
            if !verify_csrf_header(
                req.headers(),
                &state.portal.session.csrf_header,
                &record.csrf_token,
            ) {
                return httpkit::refusal(StatusCode::FORBIDDEN, "csrf-rejected");
            }
        }
        record.claims
    };

    for claim_name in &rule.required_claims {
        let present = verified_claims
            .get(claim_name)
            .is_some_and(|v| !v.trim().is_empty());
        if !present {
            return httpkit::refusal(StatusCode::FORBIDDEN, "not-authorised");
        }
    }
    let Some(sub) = verified_claims
        .get("sub")
        .map(String::as_str)
        .filter(|s| !s.trim().is_empty())
    else {
        return unauthenticated();
    };

    // 3. Sliding-window rate limit per caller `sub`.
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

    // 4. Forward pass-through request to the context's upstream URL.
    let Some(upstream_base_url) = state.upstreams.get(&rule.context) else {
        return httpkit::refusal(StatusCode::BAD_GATEWAY, "upstream-unavailable");
    };
    let target_url = match query {
        Some(q) => format!("{upstream_base_url}{upstream_path}?{q}"),
        None => format!("{upstream_base_url}{upstream_path}"),
    };

    let Ok(req_method) = reqwest::Method::from_bytes(method.as_str().as_bytes()) else {
        return method_not_allowed("GET");
    };

    let incoming_headers = req.headers().clone();
    let Ok(body_bytes) = to_bytes(req.into_body(), MAX_PROXY_BODY_BYTES).await else {
        return httpkit::refusal(StatusCode::BAD_REQUEST, "request-unreadable");
    };

    let csrf_header_lower = state.portal.session.csrf_header.to_ascii_lowercase();
    let mut upstream_req = state.client.request(req_method, &target_url);

    for (name, val) in &incoming_headers {
        let lower = name.as_str().to_ascii_lowercase();
        if state.strip_incoming_headers.contains(&lower)
            || lower.starts_with("x-forwarded-")
            || lower == "forwarded"
            || lower == "authorization"
            || lower == "cookie"
            || lower == csrf_header_lower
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

    if let Some(role_map) = state.roles.get(&rule.role) {
        for (header_name, claim_name) in &role_map.headers {
            if let Some(claim_val) = verified_claims
                .get(claim_name)
                .filter(|s| !s.trim().is_empty())
            {
                upstream_req = upstream_req.header(header_name.as_str(), claim_val.as_str());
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
            let Ok(up_body) = up_resp.bytes().await else {
                return httpkit::refusal(StatusCode::BAD_GATEWAY, "upstream-unavailable");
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

async fn handle_static_spa(canonical_root: &Path, req: Request) -> Response {
    let method = req.method().clone();
    if method != Method::GET && method != Method::HEAD {
        return method_not_allowed("GET, HEAD");
    }

    let raw_path = req.uri().path();
    let Some(rel_path) = sanitize_static_rel_path(raw_path) else {
        return httpkit::refusal(StatusCode::NOT_FOUND, "route-not-found");
    };

    let candidate = if rel_path.as_os_str().is_empty() {
        canonical_root.join("index.html")
    } else {
        canonical_root.join(&rel_path)
    };

    if let Some((bytes, mime, is_index_html)) =
        read_confined_regular_file(canonical_root, &candidate).await
    {
        return static_bytes_response(&method, bytes, mime, is_index_html);
    }

    // Extensionless client routes fall back to SPA `index.html`; missing asset files return 404.
    let has_extension = rel_path
        .file_name()
        .and_then(|n| n.to_str())
        .is_some_and(|name| name.contains('.'));
    if !has_extension {
        let index_file = canonical_root.join("index.html");
        if let Some((bytes, mime, _)) =
            read_confined_regular_file(canonical_root, &index_file).await
        {
            return static_bytes_response(&method, bytes, mime, true);
        }
    }

    httpkit::refusal(StatusCode::NOT_FOUND, "route-not-found")
}

fn sanitize_static_rel_path(uri_path: &str) -> Option<PathBuf> {
    if uri_path.contains('\0') || uri_path.contains('\\') {
        return None;
    }
    let trimmed = uri_path.trim_start_matches('/');
    let mut out = PathBuf::new();
    for comp in Path::new(trimmed).components() {
        match comp {
            Component::Normal(seg) => out.push(seg),
            Component::CurDir => {}
            Component::ParentDir | Component::RootDir | Component::Prefix(_) => return None,
        }
    }
    Some(out)
}

async fn read_confined_regular_file(
    canonical_root: &Path,
    candidate: &Path,
) -> Option<(Vec<u8>, &'static str, bool)> {
    let resolved = tokio::fs::canonicalize(candidate).await.ok()?;
    if !resolved.starts_with(canonical_root) {
        return None;
    }
    let meta = tokio::fs::metadata(&resolved).await.ok()?;
    if !meta.is_file() {
        return None;
    }
    let bytes = tokio::fs::read(&resolved).await.ok()?;
    let mime = guess_mime(&resolved);
    let is_index_html = resolved
        .file_name()
        .and_then(|n| n.to_str())
        .is_some_and(|name| name.eq_ignore_ascii_case("index.html"));
    Some((bytes, mime, is_index_html))
}

fn static_bytes_response(
    method: &Method,
    bytes: Vec<u8>,
    mime: &'static str,
    no_cache: bool,
) -> Response {
    let body = if *method == Method::HEAD {
        Body::empty()
    } else {
        Body::from(bytes)
    };
    let mut resp = (StatusCode::OK, body).into_response();
    resp.headers_mut()
        .insert(header::CONTENT_TYPE, HeaderValue::from_static(mime));
    resp.headers_mut().insert(
        HeaderName::from_static("x-content-type-options"),
        HeaderValue::from_static("nosniff"),
    );
    if no_cache {
        resp.headers_mut()
            .insert(header::CACHE_CONTROL, HeaderValue::from_static("no-cache"));
    }
    resp
}

fn guess_mime(path: &Path) -> &'static str {
    match path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase()
        .as_str()
    {
        "html" => "text/html; charset=utf-8",
        "js" | "mjs" => "text/javascript; charset=utf-8",
        "css" => "text/css; charset=utf-8",
        "json" | "map" => "application/json",
        "svg" => "image/svg+xml",
        "png" => "image/png",
        "webp" => "image/webp",
        "ico" => "image/x-icon",
        "woff2" => "font/woff2",
        "txt" => "text/plain; charset=utf-8",
        _ => "application/octet-stream",
    }
}

fn method_not_allowed(allow: &str) -> Response {
    let hv = HeaderValue::from_str(allow).unwrap_or_else(|_| HeaderValue::from_static("GET"));
    httpkit::refusal_with_headers(
        StatusCode::METHOD_NOT_ALLOWED,
        "method-not-allowed",
        &[(header::ALLOW, hv)],
    )
}

fn is_mutating_method(method: &Method) -> bool {
    !matches!(*method, Method::GET | Method::HEAD | Method::OPTIONS)
}

fn has_json_content_type(headers: &HeaderMap) -> bool {
    let Some(raw) = headers
        .get(header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
    else {
        return false;
    };
    let media_type = raw.split(';').next().unwrap_or("").trim();
    media_type.eq_ignore_ascii_case("application/json")
}

#[allow(clippy::result_large_err)]
fn verify_same_origin_intent(
    headers: &HeaderMap,
    allowed_origins: &[String],
    cookie_secure: bool,
) -> Result<(), Response> {
    if let Some(sfs_val) = headers.get("sec-fetch-site") {
        let Ok(sfs) = sfs_val.to_str() else {
            return Err(httpkit::refusal(StatusCode::FORBIDDEN, "csrf-rejected"));
        };
        let normalized = sfs.trim().to_ascii_lowercase();
        if normalized != "same-origin" && normalized != "none" {
            return Err(httpkit::refusal(StatusCode::FORBIDDEN, "csrf-rejected"));
        }
    }

    if let Some(origin_val) = headers.get(header::ORIGIN) {
        let Ok(origin_raw) = origin_val.to_str() else {
            return Err(httpkit::refusal(StatusCode::FORBIDDEN, "csrf-rejected"));
        };
        let origin = origin_raw.trim().trim_end_matches('/').to_ascii_lowercase();
        if origin.is_empty() || origin == "null" {
            return Err(httpkit::refusal(StatusCode::FORBIDDEN, "csrf-rejected"));
        }

        if !allowed_origins.is_empty() {
            if !allowed_origins.iter().any(|allowed| allowed == &origin) {
                return Err(httpkit::refusal(StatusCode::FORBIDDEN, "csrf-rejected"));
            }
        } else {
            let Some(host_raw) = headers.get(header::HOST).and_then(|h| h.to_str().ok()) else {
                return Err(httpkit::refusal(StatusCode::FORBIDDEN, "csrf-rejected"));
            };
            let host = host_raw.trim().to_ascii_lowercase();
            if host.is_empty() {
                return Err(httpkit::refusal(StatusCode::FORBIDDEN, "csrf-rejected"));
            }
            let matches_https = origin == format!("https://{host}");
            let matches_http = !cookie_secure && origin == format!("http://{host}");
            if !matches_https && !matches_http {
                return Err(httpkit::refusal(StatusCode::FORBIDDEN, "csrf-rejected"));
            }
        }
    }

    Ok(())
}

fn verify_csrf_header(headers: &HeaderMap, header_name: &str, expected_token: &str) -> bool {
    let Some(provided) = headers
        .get(header_name)
        .and_then(|v| v.to_str().ok())
        .map(str::trim)
    else {
        return false;
    };
    constant_time_eq_str(provided, expected_token)
}

pub fn constant_time_eq_str(left: &str, right: &str) -> bool {
    !left.is_empty() && bool::from(left.as_bytes().ct_eq(right.as_bytes()))
}

pub fn random_token_256() -> Result<String, getrandom::Error> {
    let mut bytes = [0u8; 32];
    getrandom::fill(&mut bytes)?;
    Ok(URL_SAFE_NO_PAD.encode(bytes))
}

pub fn pkce_s256_challenge(code_verifier: &str) -> String {
    let digest = Sha256::digest(code_verifier.as_bytes());
    URL_SAFE_NO_PAD.encode(digest)
}

fn build_cookie(name: &str, value: &str, max_age_secs: u64, secure: bool) -> String {
    if secure {
        format!("{name}={value}; Path=/; Max-Age={max_age_secs}; HttpOnly; Secure; SameSite=Lax")
    } else {
        format!("{name}={value}; Path=/; Max-Age={max_age_secs}; HttpOnly; SameSite=Lax")
    }
}

fn build_clear_cookie(name: &str, secure: bool) -> String {
    if secure {
        format!("{name}=; Path=/; Max-Age=0; HttpOnly; Secure; SameSite=Lax")
    } else {
        format!("{name}=; Path=/; Max-Age=0; HttpOnly; SameSite=Lax")
    }
}

fn extract_cookie(headers: &HeaderMap, target_name: &str) -> Option<String> {
    for val in headers.get_all(header::COOKIE) {
        let Ok(raw) = val.to_str() else {
            continue;
        };
        for pair in raw.split(';') {
            let Some((k, v)) = pair.trim().split_once('=') else {
                continue;
            };
            if k.trim() == target_name {
                let trimmed = v.trim();
                if !trimmed.is_empty() {
                    return Some(trimmed.to_owned());
                }
            }
        }
    }
    None
}

fn is_safe_relative_return_to(target: &str) -> bool {
    let bytes = target.as_bytes();
    if bytes.first() != Some(&b'/') {
        return false;
    }
    if matches!(bytes.get(1), Some(b'/' | b'\\' | b' ')) {
        return false;
    }
    if bytes
        .iter()
        .any(|&b| !(0x20..=0x7E).contains(&b) || b == b'\\')
    {
        return false;
    }
    HeaderValue::from_str(target).is_ok()
}

fn query_param(query: &str, key: &str) -> Option<String> {
    for pair in query.split('&') {
        if pair.is_empty() {
            continue;
        }
        let (raw_k, raw_v) = pair.split_once('=').unwrap_or((pair, ""));
        if percent_decode(raw_k).as_deref() == Some(key) {
            return percent_decode(raw_v);
        }
    }
    None
}

fn percent_encode(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for b in input.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

fn percent_decode(input: &str) -> Option<String> {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut idx = 0;
    while idx < bytes.len() {
        match bytes[idx] {
            b'+' => {
                out.push(b' ');
                idx += 1;
            }
            b'%' => {
                if idx + 2 >= bytes.len() {
                    return None;
                }
                let hi = (bytes[idx + 1] as char).to_digit(16)?;
                let lo = (bytes[idx + 2] as char).to_digit(16)?;
                out.push(((hi << 4) | lo) as u8);
                idx += 3;
            }
            other => {
                out.push(other);
                idx += 1;
            }
        }
    }
    String::from_utf8(out).ok()
}

fn now_epoch_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use axum::extract::Form;
    use axum::routing::{get, post};
    use jsonwebtoken::{Algorithm, DecodingKey, EncodingKey, Header, encode};
    use tokio::net::TcpListener;
    use tower::ServiceExt;

    use super::*;
    use crate::JwtKeySource;

    const SAMPLE_EDGE_YAML: &str = r#"
jwt:
  default_role_claim: "role"
roles:
  buyer:
    headers:
      x-buyer-id: "sub"
      x-buyer-email: "email"
  operator:
    headers:
      x-operator-id: "sub"
strip_incoming_headers:
  - "x-buyer-id"
  - "x-buyer-email"
  - "x-operator-id"
forwarded_headers:
  - "x-request-id"
  - "x-forwarded-for"
routes:
  - context: "alpha"
    method: "GET"
    path: "/alpha/catalog"
    role: "buyer"
    required_claims: ["sub"]
    use_case: "UC-101"
  - context: "alpha"
    method: "POST"
    path: "/alpha/entries"
    role: "buyer"
    required_claims: ["sub", "email"]
    use_case: "UC-102"
  - context: "beta"
    method: "POST"
    path: "/beta/charges/{entry_id}"
    role: "buyer"
    required_claims: ["sub"]
    use_case: "UC-103"
  - context: "alpha"
    method: "GET"
    path: "/alpha/admin"
    role: "operator"
    required_claims: ["sub"]
    use_case: "UC-104"
"#;

    const SAMPLE_BFF_YAML: &str = r#"
version: "1.0"
edge_contract: "contracts/edge.yaml"
api_prefix: "/api"
session:
  secure_cookie_name: "__Host-bff_session"
  insecure_cookie_name: "bff_session"
  pkce_cookie_name: "bff_oidc_pkce"
  csrf_header: "x-csrf-token"
  redis_key_prefix: "bff:sess"
  rate_limit_key_prefix: "rl:bff"
  endpoints:
    login: "/auth/login"
    callback: "/auth/callback"
    session: "/auth/session"
portals:
  buyer-bff:
    portal: "buyer-portal"
    role: "buyer"
    upstreams:
      alpha:
        url_env: "ALPHA_UPSTREAM_URL"
      beta:
        url_env: "BETA_UPSTREAM_URL"
    routes:
      - context: "alpha"
        method: "GET"
        path: "/alpha/catalog"
        use_case: "UC-101"
      - context: "alpha"
        method: "POST"
        path: "/alpha/entries"
        use_case: "UC-102"
      - context: "beta"
        method: "POST"
        path: "/beta/charges/{entry_id}"
        use_case: "UC-103"
"#;

    fn sign_token(secret: &str, claims: Value) -> String {
        encode(
            &Header::new(Algorithm::HS256),
            &claims,
            &EncodingKey::from_secret(secret.as_bytes()),
        )
        .unwrap()
    }

    fn parse_set_cookie_pair(resp: &Response, expected_name: &str) -> Option<(String, String)> {
        for hv in resp.headers().get_all(header::SET_COOKIE) {
            let raw = hv.to_str().ok()?;
            let first = raw.split(';').next()?;
            let (name, val) = first.split_once('=')?;
            if name == expected_name {
                return Some((val.to_owned(), raw.to_owned()));
            }
        }
        None
    }

    #[test]
    fn rejects_portal_route_with_mismatched_edge_role() {
        let edge = EdgePolicy::from_yaml(SAMPLE_EDGE_YAML).unwrap();
        let bad_bff_yaml = format!(
            "{SAMPLE_BFF_YAML}      - context: \"alpha\"\n        method: \"GET\"\n        path: \"/alpha/admin\"\n"
        );
        let bff = BffPolicy::from_yaml(&bad_bff_yaml).unwrap();
        let err = bff.resolve_portal("buyer-bff", &edge).unwrap_err();
        assert!(err.to_string().contains("requires edge role 'operator'"));
    }

    #[tokio::test]
    async fn bff_enforces_login_csrf_session_cookies_synchronizer_csrf_multi_upstream_and_logout() {
        // Spin up two distinct upstream servers (`alpha` and `beta`).
        let alpha_listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let alpha_addr = alpha_listener.local_addr().unwrap();
        let alpha_app = Router::new()
            .route(
                "/alpha/catalog",
                get(|headers: HeaderMap, req: Request| async move {
                    let buyer = headers
                        .get("x-buyer-id")
                        .and_then(|v| v.to_str().ok())
                        .unwrap_or("");
                    let req_id = headers
                        .get("x-request-id")
                        .and_then(|v| v.to_str().ok())
                        .unwrap_or("");
                    let leaked_cookie = headers.contains_key(header::COOKIE);
                    let leaked_xff = headers.contains_key("x-forwarded-for")
                        || headers.contains_key("x-forwarded-proto")
                        || headers.contains_key("x-forwarded-host")
                        || headers.contains_key("forwarded");
                    let q = req.uri().query().unwrap_or("");
                    httpkit::json_value(
                        StatusCode::OK,
                        &json!({
                            "upstream": "alpha",
                            "buyer": buyer,
                            "request_id": req_id,
                            "query": q,
                            "leaked_cookie": leaked_cookie,
                            "leaked_xff": leaked_xff
                        }),
                    )
                }),
            )
            .route(
                "/alpha/entries",
                post(|headers: HeaderMap| async move {
                    let buyer = headers
                        .get("x-buyer-id")
                        .and_then(|v| v.to_str().ok())
                        .unwrap_or("");
                    let email = headers
                        .get("x-buyer-email")
                        .and_then(|v| v.to_str().ok())
                        .unwrap_or("");
                    let leaked_csrf = headers.contains_key("x-csrf-token");
                    httpkit::json_value(
                        StatusCode::CREATED,
                        &json!({"buyer": buyer, "email": email, "leaked_csrf": leaked_csrf}),
                    )
                }),
            );
        tokio::spawn(async move {
            let _ = axum::serve(alpha_listener, alpha_app).await;
        });

        let beta_listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let beta_addr = beta_listener.local_addr().unwrap();
        let beta_app = Router::new().route(
            "/beta/charges/{entry_id}",
            post(|headers: HeaderMap, req: Request| async move {
                let buyer = headers
                    .get("x-buyer-id")
                    .and_then(|v| v.to_str().ok())
                    .unwrap_or("");
                httpkit::json_value(
                    StatusCode::OK,
                    &json!({"upstream": "beta", "path": req.uri().path(), "buyer": buyer}),
                )
            }),
        );
        tokio::spawn(async move {
            let _ = axum::serve(beta_listener, beta_app).await;
        });

        let edge = EdgePolicy::from_yaml(SAMPLE_EDGE_YAML).unwrap();
        let bff = BffPolicy::from_yaml(SAMPLE_BFF_YAML).unwrap();
        let resolved = bff.resolve_portal("buyer-bff", &edge).unwrap();

        let mut upstreams = BTreeMap::new();
        upstreams.insert("alpha".to_owned(), format!("http://{alpha_addr}"));
        upstreams.insert("beta".to_owned(), format!("http://{beta_addr}"));

        let secret = "bff-test-secret";
        let state = BffState::new(
            resolved,
            upstreams,
            Duration::from_secs(2),
            &edge,
            JwtVerifierConfig {
                algorithm: Algorithm::HS256,
                key_source: JwtKeySource::Static(DecodingKey::from_secret(secret.as_bytes())),
                issuer: None,
                audience: None,
                role_claim: "role".to_owned(),
            },
            Arc::new(InMemorySessionBackend::new()),
            None,
            BffRuntimeOptions {
                cookie_secure: true,
                session_max_ttl_secs: 3600,
                dev_auth_token_exchange: true,
                allowed_origins: vec!["https://portal.example.test".to_owned()],
                oidc: None,
                static_dir: None,
            },
        )
        .unwrap();
        let app = bff_router(state, httpkit::always_ready());

        let exp = now_epoch_secs() + 7200;
        let buyer_jwt = sign_token(
            secret,
            json!({"sub": "B-42", "role": "buyer", "email": "b42@example.test", "exp": exp}),
        );

        // 1. Form-encoded POST /auth/session -> 415 unsupported-media-type
        let r415 = app
            .clone()
            .oneshot(
                Request::post("/auth/session")
                    .header(header::CONTENT_TYPE, "application/x-www-form-urlencoded")
                    .body(Body::from(format!("token={buyer_jwt}")))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(r415.status(), StatusCode::UNSUPPORTED_MEDIA_TYPE);

        // 2. Cross-site POST /auth/session -> 403 csrf-rejected
        let r_login_csrf = app
            .clone()
            .oneshot(
                Request::post("/auth/session")
                    .header(header::CONTENT_TYPE, "application/json")
                    .header("sec-fetch-site", "cross-site")
                    .body(Body::from(json!({"token": buyer_jwt}).to_string()))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(r_login_csrf.status(), StatusCode::FORBIDDEN);
        let err_json: Value =
            serde_json::from_slice(&to_bytes(r_login_csrf.into_body(), 1024).await.unwrap())
                .unwrap();
        assert_eq!(err_json["refusal"], "csrf-rejected");

        // 3. Disallowed Origin on POST /auth/session -> 403 csrf-rejected
        let r_bad_origin = app
            .clone()
            .oneshot(
                Request::post("/auth/session")
                    .header(header::CONTENT_TYPE, "application/json")
                    .header(header::ORIGIN, "https://evil.example.test")
                    .body(Body::from(json!({"token": buyer_jwt}).to_string()))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(r_bad_origin.status(), StatusCode::FORBIDDEN);

        // 3b. `Origin: null` on POST /auth/session -> 403 csrf-rejected (E11)
        let r_null_login_origin = app
            .clone()
            .oneshot(
                Request::post("/auth/session")
                    .header(header::CONTENT_TYPE, "application/json")
                    .header(header::ORIGIN, "null")
                    .body(Body::from(json!({"token": buyer_jwt}).to_string()))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(r_null_login_origin.status(), StatusCode::FORBIDDEN);
        let null_login_err: Value = serde_json::from_slice(
            &to_bytes(r_null_login_origin.into_body(), 1024)
                .await
                .unwrap(),
        )
        .unwrap();
        assert_eq!(null_login_err["refusal"], "csrf-rejected");

        // 4. Wrong-role JWT on POST /auth/session -> 403 not-authorised
        let operator_jwt = sign_token(
            secret,
            json!({"sub": "OP-1", "role": "operator", "exp": exp}),
        );
        let r_wrong_role = app
            .clone()
            .oneshot(
                Request::post("/auth/session")
                    .header(header::CONTENT_TYPE, "application/json")
                    .header(header::ORIGIN, "https://portal.example.test")
                    .header("sec-fetch-site", "same-origin")
                    .body(Body::from(json!({"token": operator_jwt}).to_string()))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(r_wrong_role.status(), StatusCode::FORBIDDEN);
        let role_err: Value =
            serde_json::from_slice(&to_bytes(r_wrong_role.into_body(), 1024).await.unwrap())
                .unwrap();
        assert_eq!(role_err["refusal"], "not-authorised");

        // 5. Valid POST /auth/session establishes `__Host-bff_session` cookie & returns csrf_token (no raw JWT)
        let r_login = app
            .clone()
            .oneshot(
                Request::post("/auth/session")
                    .header(header::CONTENT_TYPE, "application/json")
                    .header(header::ORIGIN, "https://portal.example.test")
                    .header("sec-fetch-site", "same-origin")
                    .body(Body::from(json!({"token": buyer_jwt}).to_string()))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(r_login.status(), StatusCode::OK);
        let (sess_id, raw_set_cookie) =
            parse_set_cookie_pair(&r_login, "__Host-bff_session").expect("missing __Host- cookie");
        assert!(raw_set_cookie.contains("HttpOnly"));
        assert!(raw_set_cookie.contains("Secure"));
        assert!(raw_set_cookie.contains("SameSite=Lax"));
        assert!(raw_set_cookie.contains("Path=/"));
        assert!(!raw_set_cookie.to_ascii_lowercase().contains("domain="));

        let login_body: Value =
            serde_json::from_slice(&to_bytes(r_login.into_body(), 4096).await.unwrap()).unwrap();
        assert_eq!(login_body["authenticated"], true);
        assert_eq!(login_body["sub"], "B-42");
        assert_eq!(login_body["role"], "buyer");
        assert_eq!(login_body["email"], "b42@example.test");
        assert!(login_body.get("token").is_none());
        let csrf_token = login_body["csrf_token"].as_str().unwrap().to_owned();
        assert!(csrf_token.len() >= 43);

        let cookie_header = format!("__Host-bff_session={sess_id}");

        // 6. GET /api/alpha/catalog proxies query string, strips cookie, spoofed role & X-Forwarded-* headers, injects x-buyer-id
        let r_get = app
            .clone()
            .oneshot(
                Request::get("/api/alpha/catalog?limit=20&q=fresh")
                    .header(header::COOKIE, &cookie_header)
                    .header("x-buyer-id", "SPOOFED")
                    .header("x-request-id", "req-77")
                    .header("x-forwarded-for", "198.51.100.9")
                    .header("x-forwarded-proto", "http")
                    .header("x-forwarded-host", "evil.example.test")
                    .header("forwarded", "for=198.51.100.9")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(r_get.status(), StatusCode::OK);
        let get_body: Value =
            serde_json::from_slice(&to_bytes(r_get.into_body(), 4096).await.unwrap()).unwrap();
        assert_eq!(
            get_body,
            json!({
                "upstream": "alpha",
                "buyer": "B-42",
                "request_id": "req-77",
                "query": "limit=20&q=fresh",
                "leaked_cookie": false,
                "leaked_xff": false
            })
        );

        // 7. POST /api/alpha/entries WITHOUT x-csrf-token -> 403 csrf-rejected
        let r_no_csrf = app
            .clone()
            .oneshot(
                Request::post("/api/alpha/entries")
                    .header(header::COOKIE, &cookie_header)
                    .header(header::ORIGIN, "https://portal.example.test")
                    .header(header::CONTENT_TYPE, "application/json")
                    .body(Body::from("{}"))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(r_no_csrf.status(), StatusCode::FORBIDDEN);
        let no_csrf_json: Value =
            serde_json::from_slice(&to_bytes(r_no_csrf.into_body(), 1024).await.unwrap()).unwrap();
        assert_eq!(no_csrf_json["refusal"], "csrf-rejected");

        // 7b. POST /api/alpha/entries WITH present but WRONG x-csrf-token -> 403 csrf-rejected (E1)
        let r_bad_csrf = app
            .clone()
            .oneshot(
                Request::post("/api/alpha/entries")
                    .header(header::COOKIE, &cookie_header)
                    .header(header::ORIGIN, "https://portal.example.test")
                    .header("sec-fetch-site", "same-origin")
                    .header("x-csrf-token", "wrong-csrf-token-value")
                    .header(header::CONTENT_TYPE, "application/json")
                    .body(Body::from("{}"))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(r_bad_csrf.status(), StatusCode::FORBIDDEN);
        let bad_csrf_json: Value =
            serde_json::from_slice(&to_bytes(r_bad_csrf.into_body(), 1024).await.unwrap()).unwrap();
        assert_eq!(bad_csrf_json["refusal"], "csrf-rejected");

        // 7c. POST /api/alpha/entries WITH valid cookie & valid x-csrf-token, but disallowed Origin,
        //     `Origin: null`, or `Sec-Fetch-Site: cross-site` -> 403 csrf-rejected (E4, E11)
        for bad_api_req in [
            Request::post("/api/alpha/entries")
                .header(header::COOKIE, &cookie_header)
                .header(header::ORIGIN, "https://evil.example.test")
                .header("x-csrf-token", &csrf_token)
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from("{}"))
                .unwrap(),
            Request::post("/api/alpha/entries")
                .header(header::COOKIE, &cookie_header)
                .header(header::ORIGIN, "https://portal.example.test")
                .header("sec-fetch-site", "cross-site")
                .header("x-csrf-token", &csrf_token)
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from("{}"))
                .unwrap(),
            Request::post("/api/alpha/entries")
                .header(header::COOKIE, &cookie_header)
                .header(header::ORIGIN, "null")
                .header("x-csrf-token", &csrf_token)
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from("{}"))
                .unwrap(),
        ] {
            let r_api_csrf = app.clone().oneshot(bad_api_req).await.unwrap();
            assert_eq!(r_api_csrf.status(), StatusCode::FORBIDDEN);
            let body_json: Value =
                serde_json::from_slice(&to_bytes(r_api_csrf.into_body(), 1024).await.unwrap())
                    .unwrap();
            assert_eq!(body_json["refusal"], "csrf-rejected");
        }

        // 8. POST /api/alpha/entries WITH valid x-csrf-token -> 201 Created (csrf header stripped upstream)
        let r_mut_alpha = app
            .clone()
            .oneshot(
                Request::post("/api/alpha/entries")
                    .header(header::COOKIE, &cookie_header)
                    .header(header::ORIGIN, "https://portal.example.test")
                    .header("sec-fetch-site", "same-origin")
                    .header("x-csrf-token", &csrf_token)
                    .header(header::CONTENT_TYPE, "application/json")
                    .body(Body::from("{}"))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(r_mut_alpha.status(), StatusCode::CREATED);
        let mut_alpha_body: Value =
            serde_json::from_slice(&to_bytes(r_mut_alpha.into_body(), 1024).await.unwrap())
                .unwrap();
        assert_eq!(
            mut_alpha_body,
            json!({"buyer": "B-42", "email": "b42@example.test", "leaked_csrf": false})
        );

        // 9. Multi-upstream routing: POST /api/beta/charges/E-99 routes to `beta` upstream!
        let r_mut_beta = app
            .clone()
            .oneshot(
                Request::post("/api/beta/charges/E-99")
                    .header(header::COOKIE, &cookie_header)
                    .header(header::ORIGIN, "https://portal.example.test")
                    .header("x-csrf-token", &csrf_token)
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(r_mut_beta.status(), StatusCode::OK);
        let mut_beta_body: Value =
            serde_json::from_slice(&to_bytes(r_mut_beta.into_body(), 1024).await.unwrap()).unwrap();
        assert_eq!(
            mut_beta_body,
            json!({"upstream": "beta", "path": "/beta/charges/E-99", "buyer": "B-42"})
        );

        // 10. Non-cookie Bearer caller bypasses CSRF lookup cleanly, while wrong-role Bearer JWT
        //     is rejected with 403 not-authorised (E6)
        let r_bearer_wrong_role = app
            .clone()
            .oneshot(
                Request::get("/api/alpha/catalog")
                    .header(header::AUTHORIZATION, format!("Bearer {operator_jwt}"))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(r_bearer_wrong_role.status(), StatusCode::FORBIDDEN);
        let bearer_role_err: Value = serde_json::from_slice(
            &to_bytes(r_bearer_wrong_role.into_body(), 1024)
                .await
                .unwrap(),
        )
        .unwrap();
        assert_eq!(bearer_role_err["refusal"], "not-authorised");

        let r_bearer = app
            .clone()
            .oneshot(
                Request::post("/api/beta/charges/E-100")
                    .header(header::AUTHORIZATION, format!("Bearer {buyer_jwt}"))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(r_bearer.status(), StatusCode::OK);

        // 11. DELETE /auth/session rejects missing/wrong CSRF token, disallowed/null Origin, and
        //     cross-site Sec-Fetch-Site without revoking the active session (E1, E5, E11)
        for bad_logout_req in [
            Request::delete("/auth/session")
                .header(header::COOKIE, &cookie_header)
                .header(header::ORIGIN, "https://portal.example.test")
                .body(Body::empty())
                .unwrap(),
            Request::delete("/auth/session")
                .header(header::COOKIE, &cookie_header)
                .header(header::ORIGIN, "https://portal.example.test")
                .header("sec-fetch-site", "same-origin")
                .header("x-csrf-token", "wrong-csrf-token-value")
                .body(Body::empty())
                .unwrap(),
            Request::delete("/auth/session")
                .header(header::COOKIE, &cookie_header)
                .header(header::ORIGIN, "https://evil.example.test")
                .header("x-csrf-token", &csrf_token)
                .body(Body::empty())
                .unwrap(),
            Request::delete("/auth/session")
                .header(header::COOKIE, &cookie_header)
                .header(header::ORIGIN, "https://portal.example.test")
                .header("sec-fetch-site", "cross-site")
                .header("x-csrf-token", &csrf_token)
                .body(Body::empty())
                .unwrap(),
            Request::delete("/auth/session")
                .header(header::COOKIE, &cookie_header)
                .header(header::ORIGIN, "null")
                .header("x-csrf-token", &csrf_token)
                .body(Body::empty())
                .unwrap(),
        ] {
            let r_bad_logout = app.clone().oneshot(bad_logout_req).await.unwrap();
            assert_eq!(r_bad_logout.status(), StatusCode::FORBIDDEN);
            let err_body: Value =
                serde_json::from_slice(&to_bytes(r_bad_logout.into_body(), 1024).await.unwrap())
                    .unwrap();
            assert_eq!(err_body["refusal"], "csrf-rejected");
        }

        // Session remains active after all rejected logout CSRF attempts
        let r_still_active = app
            .clone()
            .oneshot(
                Request::get("/auth/session")
                    .header(header::COOKIE, &cookie_header)
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(r_still_active.status(), StatusCode::OK);

        let r_logout = app
            .clone()
            .oneshot(
                Request::delete("/auth/session")
                    .header(header::COOKIE, &cookie_header)
                    .header(header::ORIGIN, "https://portal.example.test")
                    .header("x-csrf-token", &csrf_token)
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(r_logout.status(), StatusCode::NO_CONTENT);

        // Replaying the revoked session cookie now returns 401 not-authenticated!
        let r_revoked = app
            .oneshot(
                Request::get("/auth/session")
                    .header(header::COOKIE, &cookie_header)
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(r_revoked.status(), StatusCode::UNAUTHORIZED);
    }

    #[tokio::test]
    async fn bff_confidential_oidc_pkce_flow_verifies_state_nonce_and_single_use_handshake() {
        let secret = "oidc-hs256-secret";
        let secret_for_idp = secret.to_owned();

        // Simulated OIDC token endpoint verifying PKCE code_verifier & issuing signed ID token.
        let idp_listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let idp_addr = idp_listener.local_addr().unwrap();
        let idp_app = Router::new().route(
            "/oauth/token",
            post(move |Form(form): Form<HashMap<String, String>>| {
                let secret_copy = secret_for_idp.clone();
                async move {
                    assert_eq!(
                        form.get("grant_type").map(String::as_str),
                        Some("authorization_code")
                    );
                    assert_eq!(
                        form.get("client_secret").map(String::as_str),
                        Some("top-secret")
                    );
                    assert!(form.get("code_verifier").is_some_and(|v| v.len() >= 43));
                    // Code encodes expected nonce in this test harness (`code:<nonce>` or `omit-nonce`).
                    let code = form.get("code").cloned().unwrap_or_default();
                    let payload = if code == "omit-nonce" {
                        json!({
                            "sub": "OIDC-7",
                            "role": "buyer",
                            "email": "oidc7@example.test",
                            "exp": now_epoch_secs() + 1800,
                        })
                    } else {
                        let nonce = code.strip_prefix("code:").unwrap_or("bad");
                        json!({
                            "sub": "OIDC-7",
                            "role": "buyer",
                            "email": "oidc7@example.test",
                            "nonce": nonce,
                            "exp": now_epoch_secs() + 1800,
                        })
                    };
                    let id_token = sign_token(&secret_copy, payload);
                    httpkit::json_value(StatusCode::OK, &json!({"id_token": id_token}))
                }
            }),
        );
        tokio::spawn(async move {
            let _ = axum::serve(idp_listener, idp_app).await;
        });

        let edge = EdgePolicy::from_yaml(SAMPLE_EDGE_YAML).unwrap();
        let bff = BffPolicy::from_yaml(SAMPLE_BFF_YAML).unwrap();
        let resolved = bff.resolve_portal("buyer-bff", &edge).unwrap();
        let mut upstreams = BTreeMap::new();
        upstreams.insert("alpha".to_owned(), "http://127.0.0.1:9".to_owned());
        upstreams.insert("beta".to_owned(), "http://127.0.0.1:9".to_owned());

        let state = BffState::new(
            resolved,
            upstreams,
            Duration::from_secs(2),
            &edge,
            JwtVerifierConfig {
                algorithm: Algorithm::HS256,
                key_source: JwtKeySource::Static(DecodingKey::from_secret(secret.as_bytes())),
                issuer: None,
                audience: None,
                role_claim: "role".to_owned(),
            },
            Arc::new(InMemorySessionBackend::new()),
            None,
            BffRuntimeOptions {
                cookie_secure: false,
                session_max_ttl_secs: 1800,
                dev_auth_token_exchange: false,
                allowed_origins: Vec::new(),
                oidc: Some(OidcClientConfig {
                    authorization_endpoint: format!("http://{idp_addr}/oauth/authorize"),
                    token_endpoint: format!("http://{idp_addr}/oauth/token"),
                    client_id: "portal-client".to_owned(),
                    client_secret: "top-secret".to_owned(),
                    redirect_uri: "http://127.0.0.1:4180/auth/callback".to_owned(),
                    scopes: "openid email".to_owned(),
                }),
                static_dir: None,
            },
        )
        .unwrap();
        let app = bff_router(state, httpkit::always_ready());

        // GET /auth/login?return_to=//evil.example -> sanitizes open-redirect to `/`
        let r_start = app
            .clone()
            .oneshot(
                Request::get("/auth/login?return_to=//evil.example")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(r_start.status(), StatusCode::FOUND);
        let (pkce_cookie_val, _) =
            parse_set_cookie_pair(&r_start, "bff_oidc_pkce").expect("missing pkce cookie");
        let loc = r_start
            .headers()
            .get(header::LOCATION)
            .unwrap()
            .to_str()
            .unwrap();
        let qs = loc.split_once('?').unwrap().1;
        let oidc_state = query_param(qs, "state").unwrap();
        let oidc_nonce = query_param(qs, "nonce").unwrap();
        assert_eq!(
            query_param(qs, "code_challenge_method").as_deref(),
            Some("S256")
        );

        // Callback succeeds with matching state + cookie and redirects to sanitized `/`
        let cb_uri = format!(
            "/auth/callback?code={}&state={}",
            percent_encode(&format!("code:{oidc_nonce}")),
            percent_encode(&oidc_state),
        );
        let r_cb = app
            .clone()
            .oneshot(
                Request::get(&cb_uri)
                    .header(header::COOKIE, format!("bff_oidc_pkce={pkce_cookie_val}"))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(r_cb.status(), StatusCode::FOUND);
        assert_eq!(r_cb.headers().get(header::LOCATION).unwrap(), "/");
        let (sess_id, _) =
            parse_set_cookie_pair(&r_cb, "bff_session").expect("missing bff_session cookie");
        assert!(!sess_id.is_empty());

        // Replaying the consumed PKCE cookie fails with 403 csrf-rejected!
        let r_replay = app
            .clone()
            .oneshot(
                Request::get(&cb_uri)
                    .header(header::COOKIE, format!("bff_oidc_pkce={pkce_cookie_val}"))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(r_replay.status(), StatusCode::FORBIDDEN);

        // E2 + E14: Callback with mismatched `state` returns 403 csrf-rejected AND atomically
        // consumes the PKCE handle so a follow-up request with the original `state` also fails.
        let r_start_e2 = app
            .clone()
            .oneshot(Request::get("/auth/login").body(Body::empty()).unwrap())
            .await
            .unwrap();
        let (pkce_e2, _) =
            parse_set_cookie_pair(&r_start_e2, "bff_oidc_pkce").expect("missing pkce cookie");
        let qs_e2 = r_start_e2
            .headers()
            .get(header::LOCATION)
            .unwrap()
            .to_str()
            .unwrap()
            .split_once('?')
            .unwrap()
            .1;
        let state_e2 = query_param(qs_e2, "state").unwrap();
        let nonce_e2 = query_param(qs_e2, "nonce").unwrap();

        let bad_state_uri = format!(
            "/auth/callback?code={}&state=tampered-state",
            percent_encode(&format!("code:{nonce_e2}"))
        );
        let r_bad_state = app
            .clone()
            .oneshot(
                Request::get(&bad_state_uri)
                    .header(header::COOKIE, format!("bff_oidc_pkce={pkce_e2}"))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(r_bad_state.status(), StatusCode::FORBIDDEN);
        let bad_state_json: Value =
            serde_json::from_slice(&to_bytes(r_bad_state.into_body(), 1024).await.unwrap())
                .unwrap();
        assert_eq!(bad_state_json["refusal"], "csrf-rejected");

        let valid_after_failed_uri = format!(
            "/auth/callback?code={}&state={}",
            percent_encode(&format!("code:{nonce_e2}")),
            percent_encode(&state_e2),
        );
        let r_second_try = app
            .clone()
            .oneshot(
                Request::get(&valid_after_failed_uri)
                    .header(header::COOKIE, format!("bff_oidc_pkce={pkce_e2}"))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(r_second_try.status(), StatusCode::FORBIDDEN);

        // E3: Callback where ID token has a mismatched `nonce` (or omits `nonce`) -> 401 not-authenticated
        for bad_code in ["code:wrong-nonce", "omit-nonce"] {
            let r_start_e3 = app
                .clone()
                .oneshot(Request::get("/auth/login").body(Body::empty()).unwrap())
                .await
                .unwrap();
            let (pkce_e3, _) =
                parse_set_cookie_pair(&r_start_e3, "bff_oidc_pkce").expect("missing pkce cookie");
            let qs_e3 = r_start_e3
                .headers()
                .get(header::LOCATION)
                .unwrap()
                .to_str()
                .unwrap()
                .split_once('?')
                .unwrap()
                .1;
            let state_e3 = query_param(qs_e3, "state").unwrap();

            let bad_nonce_uri = format!(
                "/auth/callback?code={}&state={}",
                percent_encode(bad_code),
                percent_encode(&state_e3),
            );
            let r_bad_nonce = app
                .clone()
                .oneshot(
                    Request::get(&bad_nonce_uri)
                        .header(header::COOKIE, format!("bff_oidc_pkce={pkce_e3}"))
                        .body(Body::empty())
                        .unwrap(),
                )
                .await
                .unwrap();
            assert_eq!(r_bad_nonce.status(), StatusCode::UNAUTHORIZED);
            let bad_nonce_json: Value =
                serde_json::from_slice(&to_bytes(r_bad_nonce.into_body(), 1024).await.unwrap())
                    .unwrap();
            assert_eq!(bad_nonce_json["refusal"], "not-authenticated");
        }

        // M1 + L5: Secure OIDC flow uses `__Host-bff_oidc_pkce` cookie and sanitizes control-char
        // open-redirect payloads (`/%09/evil.example`, `/%00/...`, `/%7F/...`, `/\...`) to `/`.
        let resolved_secure = bff.resolve_portal("buyer-bff", &edge).unwrap();
        let mut upstreams_secure = BTreeMap::new();
        upstreams_secure.insert("alpha".to_owned(), "http://127.0.0.1:9".to_owned());
        upstreams_secure.insert("beta".to_owned(), "http://127.0.0.1:9".to_owned());
        let secure_app = bff_router(
            BffState::new(
                resolved_secure,
                upstreams_secure,
                Duration::from_secs(2),
                &edge,
                JwtVerifierConfig {
                    algorithm: Algorithm::HS256,
                    key_source: JwtKeySource::Static(DecodingKey::from_secret(secret.as_bytes())),
                    issuer: None,
                    audience: None,
                    role_claim: "role".to_owned(),
                },
                Arc::new(InMemorySessionBackend::new()),
                None,
                BffRuntimeOptions {
                    cookie_secure: true,
                    session_max_ttl_secs: 1800,
                    dev_auth_token_exchange: false,
                    allowed_origins: Vec::new(),
                    oidc: Some(OidcClientConfig {
                        authorization_endpoint: format!("http://{idp_addr}/oauth/authorize"),
                        token_endpoint: format!("http://{idp_addr}/oauth/token"),
                        client_id: "portal-client".to_owned(),
                        client_secret: "top-secret".to_owned(),
                        redirect_uri: "https://portal.example.test/auth/callback".to_owned(),
                        scopes: "openid email".to_owned(),
                    }),
                    static_dir: None,
                },
            )
            .unwrap(),
            httpkit::always_ready(),
        );

        for unsafe_return_to in [
            "/%09/evil.example",
            "/%00/evil.example",
            "/%1F/evil.example",
            "/%7F/evil.example",
            "/%0D%0A/evil.example",
            "/%5Cevil.example",
            "/%20/evil.example",
            "/caf%C3%A9",
            "//evil.example",
            "https%3A%2F%2Fevil.example",
        ] {
            let r_login_m1 = secure_app
                .clone()
                .oneshot(
                    Request::get(format!("/auth/login?return_to={unsafe_return_to}"))
                        .body(Body::empty())
                        .unwrap(),
                )
                .await
                .unwrap();
            assert_eq!(r_login_m1.status(), StatusCode::FOUND);
            let (host_pkce_val, raw_pkce_cookie) =
                parse_set_cookie_pair(&r_login_m1, "__Host-bff_oidc_pkce")
                    .expect("missing __Host-bff_oidc_pkce cookie");
            assert!(raw_pkce_cookie.contains("Secure"));
            assert!(raw_pkce_cookie.contains("HttpOnly"));
            assert!(raw_pkce_cookie.contains("Path=/"));

            let qs_m1 = r_login_m1
                .headers()
                .get(header::LOCATION)
                .unwrap()
                .to_str()
                .unwrap()
                .split_once('?')
                .unwrap()
                .1;
            let state_m1 = query_param(qs_m1, "state").unwrap();
            let nonce_m1 = query_param(qs_m1, "nonce").unwrap();

            let cb_m1 = format!(
                "/auth/callback?code={}&state={}",
                percent_encode(&format!("code:{nonce_m1}")),
                percent_encode(&state_m1),
            );
            let r_cb_m1 = secure_app
                .clone()
                .oneshot(
                    Request::get(&cb_m1)
                        .header(
                            header::COOKIE,
                            format!("__Host-bff_oidc_pkce={host_pkce_val}"),
                        )
                        .body(Body::empty())
                        .unwrap(),
                )
                .await
                .unwrap();
            assert_eq!(
                r_cb_m1.status(),
                StatusCode::FOUND,
                "payload: {unsafe_return_to}"
            );
            assert_eq!(
                r_cb_m1.headers().get(header::LOCATION).unwrap(),
                "/",
                "unsafe return_to must fall back to '/': {unsafe_return_to}"
            );
        }

        // Valid relative path with query string is preserved cleanly across OIDC login -> callback
        let r_login_valid = secure_app
            .clone()
            .oneshot(
                Request::get("/auth/login?return_to=%2Fentries%2F42%3Ftab%3Dsummary")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        let (valid_pkce, _) =
            parse_set_cookie_pair(&r_login_valid, "__Host-bff_oidc_pkce").unwrap();
        let qs_valid = r_login_valid
            .headers()
            .get(header::LOCATION)
            .unwrap()
            .to_str()
            .unwrap()
            .split_once('?')
            .unwrap()
            .1;
        let cb_valid = format!(
            "/auth/callback?code={}&state={}",
            percent_encode(&format!("code:{}", query_param(qs_valid, "nonce").unwrap())),
            percent_encode(&query_param(qs_valid, "state").unwrap()),
        );
        let r_cb_valid = secure_app
            .oneshot(
                Request::get(&cb_valid)
                    .header(header::COOKIE, format!("__Host-bff_oidc_pkce={valid_pkce}"))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(r_cb_valid.status(), StatusCode::FOUND);
        assert_eq!(
            r_cb_valid.headers().get(header::LOCATION).unwrap(),
            "/entries/42?tab=summary"
        );
    }

    #[tokio::test]
    async fn bff_serves_static_spa_bundle_with_index_fallback_and_blocks_traversal() {
        let tmp_dir =
            std::env::temp_dir().join(format!("edgekit-spa-test-{}", random_token_256().unwrap()));
        std::fs::create_dir_all(tmp_dir.join("assets")).unwrap();
        std::fs::write(
            tmp_dir.join("index.html"),
            "<!doctype html><div id=app></div>",
        )
        .unwrap();
        std::fs::write(tmp_dir.join("assets/main.js"), "console.log('ready');").unwrap();

        let edge = EdgePolicy::from_yaml(SAMPLE_EDGE_YAML).unwrap();
        let bff = BffPolicy::from_yaml(SAMPLE_BFF_YAML).unwrap();
        let resolved = bff.resolve_portal("buyer-bff", &edge).unwrap();
        let mut upstreams = BTreeMap::new();
        upstreams.insert("alpha".to_owned(), "http://127.0.0.1:9".to_owned());
        upstreams.insert("beta".to_owned(), "http://127.0.0.1:9".to_owned());

        let state = BffState::new(
            resolved,
            upstreams,
            Duration::from_secs(2),
            &edge,
            JwtVerifierConfig {
                algorithm: Algorithm::HS256,
                key_source: JwtKeySource::Static(DecodingKey::from_secret(b"s")),
                issuer: None,
                audience: None,
                role_claim: "role".to_owned(),
            },
            Arc::new(InMemorySessionBackend::new()),
            None,
            BffRuntimeOptions {
                cookie_secure: false,
                static_dir: Some(tmp_dir.clone()),
                ..BffRuntimeOptions::default()
            },
        )
        .unwrap();
        let app = bff_router(state, httpkit::always_ready());

        // Exact JS asset -> nosniff, no forced no-cache
        let r_js = app
            .clone()
            .oneshot(Request::get("/assets/main.js").body(Body::empty()).unwrap())
            .await
            .unwrap();
        assert_eq!(r_js.status(), StatusCode::OK);
        assert_eq!(
            r_js.headers().get(header::CONTENT_TYPE).unwrap(),
            "text/javascript; charset=utf-8"
        );
        assert_eq!(
            r_js.headers().get("x-content-type-options").unwrap(),
            "nosniff"
        );
        assert!(r_js.headers().get(header::CACHE_CONTROL).is_none());

        // Direct `/` and extensionless client route -> index.html with nosniff + Cache-Control: no-cache
        for spa_route in ["/", "/entries/42"] {
            let r_spa = app
                .clone()
                .oneshot(Request::get(spa_route).body(Body::empty()).unwrap())
                .await
                .unwrap();
            assert_eq!(r_spa.status(), StatusCode::OK);
            assert_eq!(
                r_spa.headers().get(header::CONTENT_TYPE).unwrap(),
                "text/html; charset=utf-8"
            );
            assert_eq!(
                r_spa.headers().get("x-content-type-options").unwrap(),
                "nosniff"
            );
            assert_eq!(
                r_spa.headers().get(header::CACHE_CONTROL).unwrap(),
                "no-cache"
            );
        }

        // E9: Symlink inside STATIC_DIR pointing to an external file -> 404 without leaking secret
        #[cfg(unix)]
        {
            let outside_file = std::env::temp_dir().join(format!(
                "edgekit-outside-secret-{}",
                random_token_256().unwrap()
            ));
            std::fs::write(&outside_file, "EXTERNAL_SECRET_PAYLOAD").unwrap();
            std::os::unix::fs::symlink(&outside_file, tmp_dir.join("assets/leak.txt")).unwrap();
            std::os::unix::fs::symlink(&outside_file, tmp_dir.join("escape_link")).unwrap();

            let r_symlink = app
                .clone()
                .oneshot(
                    Request::get("/assets/leak.txt")
                        .body(Body::empty())
                        .unwrap(),
                )
                .await
                .unwrap();
            assert_eq!(r_symlink.status(), StatusCode::NOT_FOUND);
            let symlink_body = to_bytes(r_symlink.into_body(), 4096).await.unwrap();
            assert!(
                !String::from_utf8_lossy(&symlink_body).contains("EXTERNAL_SECRET_PAYLOAD"),
                "symlink target outside STATIC_DIR must never be exposed"
            );

            let r_extless_symlink = app
                .clone()
                .oneshot(Request::get("/escape_link").body(Body::empty()).unwrap())
                .await
                .unwrap();
            let extless_body = to_bytes(r_extless_symlink.into_body(), 4096).await.unwrap();
            assert!(
                !String::from_utf8_lossy(&extless_body).contains("EXTERNAL_SECRET_PAYLOAD"),
                "extensionless symlink target outside STATIC_DIR must never be exposed"
            );

            let _ = std::fs::remove_file(&outside_file);
        }

        // Missing asset with extension -> 404 (no HTML MIME confusion)
        let r_missing_js = app
            .clone()
            .oneshot(
                Request::get("/assets/missing.js")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(r_missing_js.status(), StatusCode::NOT_FOUND);

        // Traversal attempt -> 404
        let r_traversal = app
            .oneshot(
                Request::get("/../../etc/passwd")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(r_traversal.status(), StatusCode::NOT_FOUND);

        let _ = std::fs::remove_dir_all(&tmp_dir);
    }
}
