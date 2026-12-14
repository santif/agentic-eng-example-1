//! Shipping edge gateway binary.
//! @implements UC-005, UC-006, UC-007, UC-008, UC-017, ADR-0005

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    gateways::run_gateway("shipping").await
}
