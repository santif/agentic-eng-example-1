//! Ordering internal HTTP API binary (`ordering-api`).
//! @implements UC-001, UC-003, UC-009, UC-010, UC-011, UC-012, UC-013, ADR-0005, ADR-0008

use std::net::SocketAddr;
use std::sync::Arc;

use ordering_application::use_cases::OrderingService;
use ordering_infra::persistence::store::PgOrderingStore;

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    if let Some(code) = httpkit::maybe_run_healthcheck(8080).await {
        std::process::exit(code);
    }

    shop_runtime::init_tracing("ordering-api");
    let database_url = envcfg::required("DATABASE_URL")?;
    let max_conns: u32 = envcfg::parsed_or("DB_MAX_CONNECTIONS", 10)?;
    let bind_addr: SocketAddr = envcfg::string_or("BIND_ADDR", "0.0.0.0:8080").parse()?;

    let pool = pgkit::connect(&database_url, max_conns).await?;
    let clock = shop_runtime::build_clock(None).await?;
    let store = PgOrderingStore::new(pool.clone());
    let service = Arc::new(OrderingService::new(store, clock));

    let app = httpkit::with_health_routes(
        ordering_presentation::router::router(service),
        shop_runtime::pg_readiness(pool),
    );
    httpkit::serve_with_shutdown(bind_addr, app, None).await?;
    Ok(())
}
