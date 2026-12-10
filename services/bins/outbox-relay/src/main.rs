//! Transactional outbox relay binary (`ordering-outbox-relay`, `billing-outbox-relay`, `shipping-outbox-relay`).
//! @implements FR-GEN-007, ADR-0006

use std::net::SocketAddr;
use std::time::Duration;

use axum::Router;
use chrono::Utc;

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    if let Some(code) = httpkit::maybe_run_healthcheck(8080).await {
        std::process::exit(code);
    }

    let schema = envcfg::required("OUTBOX_SCHEMA")?;
    pgkit::validate_schema(&schema)?;
    shop_runtime::init_tracing(&format!("{schema}-outbox-relay"));

    let database_url = envcfg::required("DATABASE_URL")?;
    let nats_url = envcfg::required("NATS_URL")?;
    let bind_addr: SocketAddr = envcfg::string_or("BIND_ADDR", "0.0.0.0:8080").parse()?;
    let poll_ms: u64 = envcfg::parsed_or("OUTBOX_POLL_MS", 100)?;
    let batch_size: i64 = envcfg::parsed_or("OUTBOX_BATCH_SIZE", 50)?;

    let pool = pgkit::connect(&database_url, 5).await?;
    let (nats_client, js) = natskit::connect(&nats_url).await?;
    shop_runtime::ensure_shop_streams(&js).await?;

    let shutdown_rx = httpkit::install_shutdown_channel();
    let relay_pool = pool.clone();
    let relay_schema = schema.clone();
    let relay_js = js.clone();
    let mut relay_shutdown = shutdown_rx.clone();

    let relay_task = tokio::spawn(async move {
        let lock_name = format!("outbox-relay:{relay_schema}");
        loop {
            if *relay_shutdown.borrow() {
                break;
            }
            let mut conn = match relay_pool.acquire().await {
                Ok(c) => c,
                Err(err) => {
                    tracing::warn!(schema = %relay_schema, error = %err, "failed to acquire lock connection");
                    tokio::time::sleep(Duration::from_millis(500)).await;
                    continue;
                }
            };
            match pgkit::try_advisory_lock(&mut *conn, &lock_name).await {
                Ok(true) => {
                    tracing::info!(schema = %relay_schema, lock = %lock_name, "acquired outbox relay leadership");
                    loop {
                        if *relay_shutdown.borrow() {
                            break;
                        }
                        match relay_once(&relay_pool, &relay_js, &relay_schema, batch_size).await {
                            Ok(count) if count > 0 => continue,
                            Ok(_) => {}
                            Err(err) => {
                                tracing::warn!(schema = %relay_schema, error = %err, "outbox relay cycle failed");
                            }
                        }
                        tokio::select! {
                            _ = relay_shutdown.changed() => break,
                            _ = tokio::time::sleep(Duration::from_millis(poll_ms)) => {}
                        }
                    }
                    let _ = pgkit::advisory_unlock(&mut *conn, &lock_name).await;
                }
                Ok(false) => {
                    tokio::select! {
                        _ = relay_shutdown.changed() => break,
                        _ = tokio::time::sleep(Duration::from_millis(500)) => {}
                    }
                }
                Err(err) => {
                    tracing::warn!(schema = %relay_schema, error = %err, "advisory lock query failed");
                    tokio::time::sleep(Duration::from_millis(500)).await;
                }
            }
        }
    });

    let app = httpkit::with_health_routes(
        Router::new(),
        shop_runtime::pg_and_nats_readiness(pool, nats_client),
    );
    httpkit::serve_with_shutdown(bind_addr, app, Some(shutdown_rx)).await?;

    let _ = relay_task.await;
    Ok(())
}

async fn relay_once(
    pool: &sqlx::PgPool,
    js: &async_nats::jetstream::Context,
    schema: &str,
    batch_size: i64,
) -> Result<usize, String> {
    let rows = pgkit::fetch_unpublished_outbox(pool, schema, batch_size)
        .await
        .map_err(|e| e.to_string())?;
    let count = rows.len();
    for row in rows {
        natskit::publish_with_msg_id(js, &row.topic, &row.id, row.payload.as_bytes())
            .await
            .map_err(|e| format!("publish {} ({}): {e}", row.id, row.topic))?;
        pgkit::mark_outbox_published(pool, schema, row.position, Utc::now())
            .await
            .map_err(|e| e.to_string())?;
    }
    Ok(count)
}
