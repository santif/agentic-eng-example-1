//! Ordering NATS JetStream event worker binary (`ordering-worker`).
//! @implements ORD-R001, ORD-R002, ORD-R003, ORD-R004, ORD-R005, ORD-R006, ORD-R007, ORD-R008, ORD-R009, ADR-0006

use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Duration;

use axum::Router;
use ordering_application::use_cases::OrderingService;
use ordering_infra::messaging::events_dto::SUBSCRIBED_TOPICS;
use ordering_infra::messaging::subscription::{CONSUMER_NAME, handle_raw_message};
use ordering_infra::persistence::store::PgOrderingStore;

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    if let Some(code) = httpkit::maybe_run_healthcheck(8080).await {
        std::process::exit(code);
    }

    shop_runtime::init_tracing("ordering-worker");
    let database_url = envcfg::required("DATABASE_URL")?;
    let nats_url = envcfg::required("NATS_URL")?;
    let max_conns: u32 = envcfg::parsed_or("DB_MAX_CONNECTIONS", 5)?;
    let ack_wait_ms: u64 = envcfg::parsed_or("BUS_ACK_WAIT_MS", 30_000)?;
    let bind_addr: SocketAddr = envcfg::string_or("BIND_ADDR", "0.0.0.0:8080").parse()?;

    let pool = pgkit::connect(&database_url, max_conns).await?;
    let (nats_client, js) = natskit::connect(&nats_url).await?;
    shop_runtime::ensure_shop_streams(&js).await?;
    let clock = shop_runtime::build_clock(Some(&js)).await?;

    let consumer = natskit::ensure_ordered_consumer(
        &js,
        shop_envelope::EVENTS_STREAM,
        CONSUMER_NAME,
        SUBSCRIBED_TOPICS.iter().map(|s| (*s).to_owned()).collect(),
        Duration::from_millis(ack_wait_ms),
    )
    .await?;

    let service = Arc::new(OrderingService::new(
        PgOrderingStore::new(pool.clone()),
        clock,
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
            tracing::error!(error = %err, "ordering-worker loop terminated with error");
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
