//! Shared service runtime bootstrap: tracing, readiness checks, JetStream setup, and feature-gated dev clock.
//! @implements FR-GEN-005, FR-GEN-007, ADR-0006, ADR-0008

use std::sync::Arc;

use async_nats::jetstream;
use clock::DynClock;
use httpkit::ReadinessCheck;
use sqlx::PgPool;
use tracing_subscriber::EnvFilter;

/// Initializes structured logging honoring `RUST_LOG` (defaulting to `info`).
pub fn init_tracing(service_name: &str) {
    let filter = EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info"));
    let _ = tracing_subscriber::fmt()
        .with_env_filter(filter)
        .with_target(true)
        .compact()
        .try_init();
    tracing::info!(service = service_name, "starting service");
}

/// Builds the runtime clock.
/// Production builds (without `dev-clock`) unconditionally return `DynClock::system()`.
#[cfg(not(feature = "dev-clock"))]
pub async fn build_clock(_js: Option<&jetstream::Context>) -> Result<DynClock, String> {
    Ok(DynClock::system())
}

/// Builds the runtime clock with optional NATS KV adjustable clock when `dev-clock` is compiled in.
#[cfg(feature = "dev-clock")]
pub async fn build_clock(js: Option<&jetstream::Context>) -> Result<DynClock, String> {
    let enabled = envcfg::bool_or("DEV_CLOCK_ENABLED", true).map_err(|e| e.to_string())?;
    if !enabled {
        return Ok(DynClock::system());
    }
    let bucket = envcfg::string_or("DEV_CLOCK_BUCKET", clock::adjustable::DEFAULT_BUCKET);
    if let Some(js_ctx) = js {
        let kv = clock::adjustable::NatsKvClock::connect(js_ctx, &bucket)
            .await
            .map_err(|e| format!("failed to connect dev clock KV bucket '{bucket}': {e}"))?;
        tracing::warn!(bucket = %bucket, "dev-clock enabled (NATS KV adjustable clock)");
        return Ok(DynClock::new(kv));
    }
    if let Some(nats_url) = envcfg::optional("NATS_URL") {
        let (_client, js_ctx) = natskit::connect(&nats_url)
            .await
            .map_err(|e| format!("failed to connect NATS for dev-clock: {e}"))?;
        let kv = clock::adjustable::NatsKvClock::connect(&js_ctx, &bucket)
            .await
            .map_err(|e| format!("failed to connect dev clock KV bucket '{bucket}': {e}"))?;
        tracing::warn!(bucket = %bucket, "dev-clock enabled (NATS KV adjustable clock)");
        return Ok(DynClock::new(kv));
    }
    Ok(DynClock::system())
}

/// Ensures both `SHOP_EVENTS` and `SHOP_REJECTED` JetStream streams exist.
pub async fn ensure_shop_streams(js: &jetstream::Context) -> Result<(), String> {
    natskit::ensure_stream(
        js,
        shop_envelope::EVENTS_STREAM,
        shop_envelope::stream_subjects(),
    )
    .await
    .map_err(|e| format!("ensure events stream: {e}"))?;
    natskit::ensure_stream(
        js,
        shop_envelope::REJECTED_STREAM,
        shop_envelope::rejected_subjects(),
    )
    .await
    .map_err(|e| format!("ensure rejected stream: {e}"))?;
    Ok(())
}

/// Readiness probe verifying PostgreSQL connectivity.
pub fn pg_readiness(pool: PgPool) -> ReadinessCheck {
    Arc::new(move || {
        let pool = pool.clone();
        Box::pin(async move {
            pgkit::ping(&pool)
                .await
                .map_err(|e| format!("postgres unreachable: {e}"))
        })
    })
}

/// Readiness probe verifying both PostgreSQL and NATS connectivity.
pub fn pg_and_nats_readiness(pool: PgPool, nats: async_nats::Client) -> ReadinessCheck {
    Arc::new(move || {
        let pool = pool.clone();
        let nats = nats.clone();
        Box::pin(async move {
            pgkit::ping(&pool)
                .await
                .map_err(|e| format!("postgres unreachable: {e}"))?;
            if nats.connection_state() != async_nats::connection::State::Connected {
                return Err("nats not connected".to_owned());
            }
            Ok(())
        })
    })
}
