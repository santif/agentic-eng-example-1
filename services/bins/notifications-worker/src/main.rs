//! Notifications NATS JetStream event worker binary (`notifications-worker`).
//! Composes and persists notification letters atomically; transport delivery runs in `notifications-mailer`.
//! @implements NTF-R001, NTF-R002, NTF-R003, NTF-R004, NTF-R005, NTF-R006, NTF-R007, NTF-R008, NTF-R009, ADR-0006, ADR-0007

use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Duration;

use axum::Router;
use mailkit::LogMailSender;
use notifications_application::use_cases::{MailerConfig, NotificationsService};
use notifications_infra::messaging::events_dto::SUBSCRIBED_TOPICS;
use notifications_infra::messaging::subscription::{CONSUMER_NAME, handle_raw_message};
use notifications_infra::persistence::store::PgNotificationsStore;

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    if let Some(code) = httpkit::maybe_run_healthcheck(8080).await {
        std::process::exit(code);
    }

    shop_runtime::init_tracing("notifications-worker");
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

    let service = Arc::new(NotificationsService::new(
        PgNotificationsStore::new(pool.clone()),
        LogMailSender {
            message_id_domain: "theshop.example".to_owned(),
        },
        clock,
        MailerConfig::default(),
    ));

    let app = httpkit::with_health_routes(
        Router::new(),
        shop_runtime::pg_and_nats_readiness(pool, nats_client),
    );
    shop_runtime::run_worker_with_health(bind_addr, app, CONSUMER_NAME, move |shutdown_rx| {
        natskit::run_pull_worker(
            js,
            consumer,
            CONSUMER_NAME.to_owned(),
            shutdown_rx,
            move |topic, payload| {
                let svc = Arc::clone(&service);
                async move { handle_raw_message(&svc, &topic, &payload).await }
            },
        )
    })
    .await
}
