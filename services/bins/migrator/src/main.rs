//! One-shot PostgreSQL schema migrator applying embedded migrations across all four bounded contexts.
//! @implements ADR-0005

use pgkit::Migration;

const ALL_MIGRATIONS: &[Migration] = &[
    Migration {
        version: "ordering/0001_init",
        sql: include_str!("../../../migrations/ordering/0001_init.sql"),
    },
    Migration {
        version: "billing/0001_init",
        sql: include_str!("../../../migrations/billing/0001_init.sql"),
    },
    Migration {
        version: "shipping/0001_init",
        sql: include_str!("../../../migrations/shipping/0001_init.sql"),
    },
    Migration {
        version: "notifications/0001_init",
        sql: include_str!("../../../migrations/notifications/0001_init.sql"),
    },
    Migration {
        version: "ordering/0002_add_delivery_note",
        sql: include_str!("../../../migrations/ordering/0002_add_delivery_note.sql"),
    },
    Migration {
        version: "shipping/0002_add_delivery_note",
        sql: include_str!("../../../migrations/shipping/0002_add_delivery_note.sql"),
    },
];

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    shop_runtime::init_tracing("migrator");
    let database_url = envcfg::required("DATABASE_URL")?;
    let pool = pgkit::connect(&database_url, 5).await?;
    let applied = pgkit::apply_migrations(&pool, ALL_MIGRATIONS).await?;
    tracing::info!(
        applied,
        total = ALL_MIGRATIONS.len(),
        "migrations up to date"
    );
    Ok(())
}
