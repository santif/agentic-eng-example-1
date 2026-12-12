//! Storefront BFF gateway binary (`customer` portal spanning Ordering and Billing).
//! @implements UC-001, UC-002, UC-003, UC-009, UC-010, UC-014, UC-016, ADR-0005, ADR-0013

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    bffs::run_bff("storefront-bff").await
}
