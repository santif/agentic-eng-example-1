//! Shipping internal HTTP API binary (`shipping-api`).
//! @implements UC-005, UC-006, UC-007, UC-008, ADR-0005, ADR-0008

use std::net::SocketAddr;
use std::sync::Arc;

use shipping_application::use_cases::ShippingService;
use shipping_infra::persistence::store::PgShippingStore;

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    if let Some(code) = httpkit::maybe_run_healthcheck(8080).await {
        std::process::exit(code);
    }

    shop_runtime::init_tracing("shipping-api");
    let database_url = envcfg::required("DATABASE_URL")?;
    let max_conns: u32 = envcfg::parsed_or("DB_MAX_CONNECTIONS", 10)?;
    let bind_addr: SocketAddr = envcfg::string_or("BIND_ADDR", "0.0.0.0:8080").parse()?;

    let pool = pgkit::connect(&database_url, max_conns).await?;
    let clock = shop_runtime::build_clock(None).await?;
    let service = Arc::new(ShippingService::new(
        PgShippingStore::new(pool.clone()),
        clock,
    ));

    let app = httpkit::with_health_routes(
        shipping_presentation::router::router(service),
        shop_runtime::pg_readiness(pool),
    );
    httpkit::serve_with_shutdown(bind_addr, app, None).await?;
    Ok(())
}
