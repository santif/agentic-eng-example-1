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

/// Runs a JetStream pull worker concurrently with the health HTTP server.
/// If the worker exits without OS shutdown having been requested, stops the HTTP server
/// and returns `Err` so the container exits non-zero and can be restarted by the supervisor.
pub async fn run_worker_with_health<F, Fut>(
    bind_addr: std::net::SocketAddr,
    app: axum::Router,
    worker_name: &'static str,
    worker_fn: F,
) -> Result<(), Box<dyn std::error::Error>>
where
    F: FnOnce(tokio::sync::watch::Receiver<bool>) -> Fut + Send + 'static,
    Fut: std::future::Future<Output = Result<(), natskit::BusError>> + Send + 'static,
{
    let mut os_shutdown = httpkit::install_shutdown_channel();
    let (stop_tx, stop_rx) = tokio::sync::watch::channel(false);

    let os_stop_tx = stop_tx.clone();
    let os_flag = os_shutdown.clone();
    tokio::spawn(async move {
        while !*os_shutdown.borrow() {
            if os_shutdown.changed().await.is_err() {
                break;
            }
        }
        let _ = os_stop_tx.send(true);
    });

    let worker_stop_rx = stop_rx.clone();
    let worker_stop_tx = stop_tx.clone();
    let worker_os_flag = os_flag.clone();
    let worker_task = tokio::spawn(async move {
        let res = worker_fn(worker_stop_rx).await;
        let requested_shutdown = *worker_os_flag.borrow();
        let outcome = match (res, requested_shutdown) {
            (Ok(()), true) => Ok(()),
            (Ok(()), false) => Err(format!(
                "{worker_name} exited without shutdown being requested"
            )),
            (Err(err), true) => {
                tracing::warn!(worker = worker_name, error = %err, "worker stopped during shutdown");
                Ok(())
            }
            (Err(err), false) => Err(format!("{worker_name} failed unexpectedly: {err}")),
        };
        if let Err(ref msg) = outcome {
            tracing::error!(worker = worker_name, error = %msg, "terminating process");
            let _ = worker_stop_tx.send(true);
        }
        outcome
    });

    let http_res = httpkit::serve_with_shutdown(bind_addr, app, Some(stop_rx)).await;
    let _ = stop_tx.send(true);
    let worker_res = worker_task
        .await
        .map_err(|e| format!("{worker_name} panicked: {e}"))?;

    worker_res?;
    http_res?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn worker_unexpected_exit_terminates_process_with_error() {
        let addr: std::net::SocketAddr = "127.0.0.1:0".parse().unwrap();
        let res = run_worker_with_health(addr, axum::Router::new(), "test-worker", |_| async {
            Err(natskit::BusError::JetStream("stream closed".to_owned()))
        })
        .await;
        assert!(res.is_err());
        assert!(res.unwrap_err().to_string().contains("failed unexpectedly"));

        let res_ok_early =
            run_worker_with_health(addr, axum::Router::new(), "test-worker", |_| async {
                Ok(())
            })
            .await;
        assert!(res_ok_early.is_err());
        assert!(
            res_ok_early
                .unwrap_err()
                .to_string()
                .contains("exited without shutdown")
        );
    }
}
