//! Billing edge gateway binary.
//! @implements UC-002, ADR-0005

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    gateways::run_gateway("billing").await
}
