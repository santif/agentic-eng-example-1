//! Shared declarative BFF launcher for `storefront-bff`, `merchandising-bff`,
//! `picking-bff`, and `carrier-bff`.
//! @implements ADR-0005, ADR-0008, ADR-0013, ADR-0016

use std::collections::BTreeMap;
use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use edgekit::bff::{
    BffPolicy, BffRuntimeOptions, BffState, OidcClientConfig, RedisSessionBackend, SessionBackend,
    bff_router,
};
use edgekit::{EdgePolicy, JwksCache, JwtKeySource, JwtVerifierConfig};
use rediskit::{FailMode, RateLimitConfig, RateLimiter};

const EMBEDDED_EDGE_POLICY: &str = include_str!("../../../../contracts/edge.yaml");
const EMBEDDED_BFF_POLICY: &str = include_str!("../../../../contracts/bff.yaml");

pub async fn run_bff(bff_name: &'static str) -> Result<(), Box<dyn std::error::Error>> {
    if let Some(code) = httpkit::maybe_run_healthcheck(8080).await {
        std::process::exit(code);
    }

    shop_runtime::init_tracing(bff_name);

    let bind_addr: SocketAddr = envcfg::string_or("BIND_ADDR", "0.0.0.0:8080").parse()?;
    let upstream_timeout_ms: u64 = envcfg::parsed_or("UPSTREAM_TIMEOUT_MS", 15_000)?;

    let edge_yaml = match envcfg::optional("EDGE_POLICY_PATH") {
        Some(path) => std::fs::read_to_string(&path)?,
        None => EMBEDDED_EDGE_POLICY.to_owned(),
    };
    let edge_policy = EdgePolicy::from_yaml(&edge_yaml)?;

    let bff_yaml = match envcfg::optional("BFF_POLICY_PATH") {
        Some(path) => std::fs::read_to_string(&path)?,
        None => EMBEDDED_BFF_POLICY.to_owned(),
    };
    let bff_policy = BffPolicy::from_yaml(&bff_yaml)?;
    let resolved = bff_policy.resolve_portal(bff_name, &edge_policy)?;

    let mut upstreams = BTreeMap::new();
    for (ctx, spec) in &resolved.upstreams {
        let url = read_upstream_url(ctx, &spec.url_env)?;
        upstreams.insert(ctx.clone(), url);
    }

    let alg_raw = envcfg::string_or("JWT_ALG", "HS256");
    let algorithm = JwtVerifierConfig::parse_algorithm(&alg_raw)?;
    let key_source = match envcfg::optional("JWKS_URL") {
        Some(jwks_url) => {
            let ttl_secs: u64 = envcfg::parsed_or("JWKS_CACHE_TTL_SECONDS", 300)?;
            let timeout_ms: u64 = envcfg::parsed_or("JWKS_TIMEOUT_MS", 5_000)?;
            let min_refresh_secs: u64 = envcfg::parsed_or("JWKS_MIN_REFRESH_INTERVAL_SECONDS", 10)?;
            JwtKeySource::Jwks(JwksCache::with_min_refresh_interval(
                jwks_url,
                Duration::from_secs(ttl_secs),
                Duration::from_millis(timeout_ms),
                Duration::from_secs(min_refresh_secs),
            )?)
        }
        None => {
            let key_material = envcfg::required_secret("JWT_KEY")?;
            JwtKeySource::Static(JwtVerifierConfig::build_key(
                algorithm,
                key_material.expose(),
            )?)
        }
    };
    let issuer = envcfg::optional("JWT_ISSUER");
    let audience = envcfg::optional("JWT_AUDIENCE");
    let role_claim = envcfg::string_or("JWT_ROLE_CLAIM", &edge_policy.jwt.default_role_claim);

    let jwt = JwtVerifierConfig {
        algorithm,
        key_source,
        issuer,
        audience,
        role_claim,
    };

    let redis_url = envcfg::required("REDIS_URL")?;
    let session_backend = Arc::new(RedisSessionBackend::connect(&redis_url).await?);

    let max_requests: u64 = envcfg::parsed_or("RATE_LIMIT_MAX_REQUESTS", 120)?;
    let window_seconds: u64 = envcfg::parsed_or("RATE_LIMIT_WINDOW_SECONDS", 60)?;
    let fail_closed = envcfg::bool_or("RATE_LIMIT_FAIL_CLOSED", false)?;
    let fail_mode = if fail_closed {
        FailMode::FailClosed
    } else {
        FailMode::FailOpen
    };
    let rate_limiter = RateLimiter::connect(
        &redis_url,
        format!(
            "{}:{}",
            resolved.session.rate_limit_key_prefix, resolved.portal
        ),
        RateLimitConfig {
            max_requests,
            window_seconds,
            fail_mode,
        },
    )
    .await?;

    let cookie_secure = envcfg::bool_or("COOKIE_SECURE", true)?;
    let session_max_ttl_secs: u64 = envcfg::parsed_or("SESSION_MAX_TTL_SECONDS", 28_800)?;
    let dev_auth_token_exchange = envcfg::bool_or("DEV_AUTH_TOKEN_EXCHANGE", false)?;
    let allowed_origins = envcfg::optional("BFF_ALLOWED_ORIGINS")
        .map(|raw| {
            raw.split(',')
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(ToOwned::to_owned)
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();

    let oidc = match envcfg::optional("OIDC_AUTH_URL") {
        Some(authorization_endpoint) => {
            let token_endpoint = envcfg::required("OIDC_TOKEN_URL")?;
            let client_id = envcfg::required("OIDC_CLIENT_ID")?;
            let client_secret = envcfg::required_secret("OIDC_CLIENT_SECRET")?
                .expose()
                .to_owned();
            let redirect_uri = envcfg::required("OIDC_REDIRECT_URI")?;
            let scopes = envcfg::string_or("OIDC_SCOPES", "openid profile email");
            Some(OidcClientConfig {
                authorization_endpoint,
                token_endpoint,
                client_id,
                client_secret,
                redirect_uri,
                scopes,
            })
        }
        None => None,
    };

    let static_dir = envcfg::optional("STATIC_DIR").map(PathBuf::from);

    let options = BffRuntimeOptions {
        cookie_secure,
        session_max_ttl_secs,
        dev_auth_token_exchange,
        allowed_origins,
        oidc,
        static_dir,
    };

    let ready_sessions: Arc<dyn SessionBackend> = session_backend.clone();
    let ready_check: httpkit::ReadinessCheck = Arc::new(move || {
        let sessions = ready_sessions.clone();
        Box::pin(async move {
            sessions
                .ping()
                .await
                .map_err(|e| format!("redis session store unreachable: {e}"))
        })
    });

    let state = BffState::new(
        resolved,
        upstreams,
        Duration::from_millis(upstream_timeout_ms),
        &edge_policy,
        jwt,
        session_backend,
        Some(rate_limiter),
        options,
    )?;

    let app = bff_router(state, ready_check);
    httpkit::serve_with_shutdown(bind_addr, app, None).await?;
    Ok(())
}

fn read_upstream_url(
    context: &str,
    expected_env: &str,
) -> Result<String, Box<dyn std::error::Error>> {
    match (context, expected_env) {
        ("ordering", "ORDERING_UPSTREAM_URL") => Ok(envcfg::required("ORDERING_UPSTREAM_URL")?),
        ("billing", "BILLING_UPSTREAM_URL") => Ok(envcfg::required("BILLING_UPSTREAM_URL")?),
        ("shipping", "SHIPPING_UPSTREAM_URL") => Ok(envcfg::required("SHIPPING_UPSTREAM_URL")?),
        _ => Err(format!(
            "unsupported BFF upstream mapping: context='{context}', url_env='{expected_env}'"
        )
        .into()),
    }
}
