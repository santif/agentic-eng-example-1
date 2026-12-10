//! Billing internal HTTP API binary (`billing-api`).
//! @implements UC-002, ADR-0005, ADR-0007, ADR-0008

use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Duration;

use billing_application::use_cases::BillingService;
use billing_infra::persistence::store::PgBillingStore;
use billing_infra::provider::http_client::HttpPaymentProvider;

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    if let Some(code) = httpkit::maybe_run_healthcheck(8080).await {
        std::process::exit(code);
    }

    shop_runtime::init_tracing("billing-api");
    let database_url = envcfg::required("DATABASE_URL")?;
    let max_conns: u32 = envcfg::parsed_or("DB_MAX_CONNECTIONS", 10)?;
    let bind_addr: SocketAddr = envcfg::string_or("BIND_ADDR", "0.0.0.0:8080").parse()?;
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

    let app = httpkit::with_health_routes(
        billing_presentation::router::router(service),
        shop_runtime::pg_readiness(pool),
    );
    httpkit::serve_with_shutdown(bind_addr, app, None).await?;
    Ok(())
}
