//! Picking BFF gateway binary (`picker` portal over Shipping).
//! @implements UC-005, UC-006, ADR-0005, ADR-0013

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    bffs::run_bff("picking-bff").await
}
