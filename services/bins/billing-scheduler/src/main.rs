//! Billing scheduled task runner binary (`billing-scheduler`).
//! @implements UC-004, ADR-0007

use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Duration;

use axum::Router;
use billing_application::use_cases::BillingService;
use billing_infra::persistence::store::PgBillingStore;
use billing_infra::provider::http_client::HttpPaymentProvider;

const LOCK_NAME: &str = "billing-scheduler";

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    if let Some(code) = httpkit::maybe_run_healthcheck(8080).await {
        std::process::exit(code);
    }

    shop_runtime::init_tracing("billing-scheduler");
    let database_url = envcfg::required("DATABASE_URL")?;
    let max_conns: u32 = envcfg::parsed_or("DB_MAX_CONNECTIONS", 5)?;
    let bind_addr: SocketAddr = envcfg::string_or("BIND_ADDR", "0.0.0.0:8080").parse()?;
    let interval_ms: u64 = envcfg::parsed_or("SCHEDULER_INTERVAL_MS", 500)?;
    let provider_url = envcfg::required("PAYMENT_PROVIDER_BASE_URL")?;
    let provider_key =
        envcfg::optional_secret("PAYMENT_PROVIDER_API_KEY").map(|s| s.expose().to_owned());
    let provider_timeout_ms: u64 = envcfg::parsed_or("PAYMENT_PROVIDER_TIMEOUT_MS", 10_000)?;
    let ttl_secs: i64 = envcfg::parsed_or("PAYMENT_PROVIDER_REQUEST_TTL_SECONDS", 60)?;
    let skew_secs: i64 = envcfg::parsed_or("PAYMENT_PROVIDER_CLOCK_SKEW_SECONDS", 10)?;

    let pool = pgkit::connect(&database_url, max_conns).await?;
    let clock = shop_runtime::build_clock(None).await?;
    let provider = HttpPaymentProvider::new(
        provider_url,
        provider_key,
        Duration::from_millis(provider_timeout_ms),
    )?;
    let service = Arc::new(BillingService::new(
        PgBillingStore::new(pool.clone()),
        provider,
        clock,
        ttl_secs,
        skew_secs,
    ));

    let shutdown_rx = httpkit::install_shutdown_channel();
    let sched_pool = pool.clone();
    let sched_service = Arc::clone(&service);
    let mut sched_shutdown = shutdown_rx.clone();
    let sched_task = tokio::spawn(async move {
        loop {
            if *sched_shutdown.borrow() {
                break;
            }
            let mut conn = match sched_pool.acquire().await {
                Ok(c) => c,
                Err(err) => {
                    tracing::warn!(error = %err, "billing-scheduler failed to acquire lock connection");
                    tokio::time::sleep(Duration::from_millis(500)).await;
                    continue;
                }
            };
            match pgkit::try_advisory_lock(&mut *conn, LOCK_NAME).await {
                Ok(true) => {
                    tracing::info!(lock = LOCK_NAME, "acquired billing-scheduler leadership");
                    loop {
                        if *sched_shutdown.borrow() {
                            break;
                        }
                        if let Err(err) = sched_service.run_scheduled_tasks().await {
                            tracing::warn!(error = %err, "billing-scheduler pass failed");
                        }
                        tokio::select! {
                            _ = sched_shutdown.changed() => break,
                            _ = tokio::time::sleep(Duration::from_millis(interval_ms)) => {}
                        }
                    }
                    let _ = pgkit::advisory_unlock(&mut *conn, LOCK_NAME).await;
                }
                Ok(false) => {
                    tokio::select! {
                        _ = sched_shutdown.changed() => break,
                        _ = tokio::time::sleep(Duration::from_millis(500)) => {}
                    }
                }
                Err(err) => {
                    tracing::warn!(error = %err, "billing-scheduler advisory lock failed");
                    tokio::time::sleep(Duration::from_millis(500)).await;
                }
            }
        }
    });

    let app = httpkit::with_health_routes(Router::new(), shop_runtime::pg_readiness(pool));
    httpkit::serve_with_shutdown(bind_addr, app, Some(shutdown_rx)).await?;

    let _ = sched_task.await;
    Ok(())
}
