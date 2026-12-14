//! Carrier BFF gateway binary (`carrier` portal over Shipping).
//! @implements UC-007, UC-008, UC-017, ADR-0005, ADR-0013

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    bffs::run_bff("carrier-bff").await
}
