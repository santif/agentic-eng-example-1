//! Billing NATS JetStream event worker binary (`billing-worker`).
//! @implements BIL-R001, BIL-R002, BIL-R003, BIL-R004, ADR-0006, ADR-0007

use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Duration;

use axum::Router;
use billing_application::use_cases::BillingService;
use billing_infra::messaging::events_dto::SUBSCRIBED_TOPICS;
use billing_infra::messaging::subscription::{CONSUMER_NAME, handle_raw_message};
use billing_infra::persistence::store::PgBillingStore;
use billing_infra::provider::http_client::HttpPaymentProvider;

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    if let Some(code) = httpkit::maybe_run_healthcheck(8080).await {
        std::process::exit(code);
    }

    shop_runtime::init_tracing("billing-worker");
    let database_url = envcfg::required("DATABASE_URL")?;
    let nats_url = envcfg::required("NATS_URL")?;
    let max_conns: u32 = envcfg::parsed_or("DB_MAX_CONNECTIONS", 5)?;
    let ack_wait_ms: u64 = envcfg::parsed_or("BUS_ACK_WAIT_MS", 30_000)?;
    let bind_addr: SocketAddr = envcfg::string_or("BIND_ADDR", "0.0.0.0:8080").parse()?;
    let provider_url = envcfg::required("PAYMENT_PROVIDER_BASE_URL")?;
    let provider_key =
        envcfg::optional_secret("PAYMENT_PROVIDER_API_KEY").map(|s| s.expose().to_owned());
    let provider_timeout_ms: u64 = envcfg::parsed_or("PAYMENT_PROVIDER_TIMEOUT_MS", 10_000)?;
    let ttl_secs: i64 = envcfg::parsed_or("PAYMENT_PROVIDER_REQUEST_TTL_SECONDS", 60)?;
    let skew_secs: i64 = envcfg::parsed_or("PAYMENT_PROVIDER_CLOCK_SKEW_SECONDS", 10)?;

    let pool = pgkit::connect(&database_url, max_conns).await?;
    let (nats_client, js) = natskit::connect(&nats_url).await?;
    shop_runtime::ensure_shop_streams(&js).await?;
    let clock = shop_runtime::build_clock(Some(&js)).await?;
    let provider = HttpPaymentProvider::new(
        provider_url,
        provider_key,
        Duration::from_millis(provider_timeout_ms),
    )?;

    let consumer = natskit::ensure_ordered_consumer(
        &js,
        shop_envelope::EVENTS_STREAM,
        CONSUMER_NAME,
        SUBSCRIBED_TOPICS.iter().map(|s| (*s).to_owned()).collect(),
        Duration::from_millis(ack_wait_ms),
    )
    .await?;

    let service = Arc::new(BillingService::new(
        PgBillingStore::new(pool.clone()),
        provider,
        clock,
        ttl_secs,
        skew_secs,
    ));

    let shutdown_rx = httpkit::install_shutdown_channel();
    let worker_service = Arc::clone(&service);
    let worker_js = js.clone();
    let worker_shutdown = shutdown_rx.clone();
    let worker_task = tokio::spawn(async move {
        if let Err(err) = natskit::run_pull_worker(
            worker_js,
            consumer,
            CONSUMER_NAME.to_owned(),
            worker_shutdown,
            move |topic, payload| {
                let svc = Arc::clone(&worker_service);
                async move { handle_raw_message(&svc, &topic, &payload).await }
            },
        )
        .await
        {
            tracing::error!(error = %err, "billing-worker loop terminated with error");
        }
    });

    let app = httpkit::with_health_routes(
        Router::new(),
        shop_runtime::pg_and_nats_readiness(pool, nats_client),
    );
    httpkit::serve_with_shutdown(bind_addr, app, Some(shutdown_rx)).await?;

    let _ = worker_task.await;
    Ok(())
}
