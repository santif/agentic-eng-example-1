//! Shared edge gateway launcher for Ordering, Billing, and Shipping gateways.
//! @implements ADR-0005, ADR-0008, ADR-0015

use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Duration;

use edgekit::{EdgePolicy, GatewayState, JwksCache, JwtKeySource, JwtVerifierConfig};
use rediskit::{FailMode, RateLimitConfig, RateLimiter};

const EMBEDDED_EDGE_POLICY: &str = include_str!("../../../../contracts/edge.yaml");

pub async fn run_gateway(context: &'static str) -> Result<(), Box<dyn std::error::Error>> {
    if let Some(code) = httpkit::maybe_run_healthcheck(8080).await {
        std::process::exit(code);
    }

    shop_runtime::init_tracing(&format!("{context}-gateway"));

    let bind_addr: SocketAddr = envcfg::string_or("BIND_ADDR", "0.0.0.0:8080").parse()?;
    let upstream_url = envcfg::required("UPSTREAM_BASE_URL")?;
    let upstream_timeout_ms: u64 = envcfg::parsed_or("UPSTREAM_TIMEOUT_MS", 15_000)?;
    let policy_yaml = match envcfg::optional("EDGE_POLICY_PATH") {
        Some(path) => std::fs::read_to_string(&path)?,
        None => EMBEDDED_EDGE_POLICY.to_owned(),
    };
    let policy = EdgePolicy::from_yaml(&policy_yaml)?;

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
    let role_claim = envcfg::string_or("JWT_ROLE_CLAIM", &policy.jwt.default_role_claim);

    let jwt = JwtVerifierConfig {
        algorithm,
        key_source,
        issuer,
        audience,
        role_claim,
    };

    let (rate_limiter, redis_for_ready) = match envcfg::optional("REDIS_URL") {
        Some(redis_url) => {
            let max_requests: u64 = envcfg::parsed_or("RATE_LIMIT_MAX_REQUESTS", 120)?;
            let window_seconds: u64 = envcfg::parsed_or("RATE_LIMIT_WINDOW_SECONDS", 60)?;
            let fail_closed = envcfg::bool_or("RATE_LIMIT_FAIL_CLOSED", false)?;
            let fail_mode = if fail_closed {
                FailMode::FailClosed
            } else {
                FailMode::FailOpen
            };
            let limiter = RateLimiter::connect(
                &redis_url,
                format!("rl:{context}"),
                RateLimitConfig {
                    max_requests,
                    window_seconds,
                    fail_mode,
                },
            )
            .await?;
            let ready_client = if fail_closed {
                Some(limiter.clone())
            } else {
                None
            };
            (Some(limiter), ready_client)
        }
        None => (None, None),
    };

    let state = GatewayState::new(
        context,
        upstream_url,
        Duration::from_millis(upstream_timeout_ms),
        &policy,
        jwt,
        rate_limiter,
    )?;

    let ready_check: httpkit::ReadinessCheck = match redis_for_ready {
        Some(limiter) => Arc::new(move || {
            let limiter = limiter.clone();
            Box::pin(async move {
                limiter
                    .ping()
                    .await
                    .map_err(|e| format!("redis unreachable: {e}"))
            })
        }),
        None => httpkit::always_ready(),
    };

    let app = edgekit::router(state, ready_check);
    httpkit::serve_with_shutdown(bind_addr, app, None).await?;
    Ok(())
}
