//! Ordering edge gateway binary.
//! @implements UC-001, UC-003, UC-009, UC-010, UC-011, UC-012, UC-013, ADR-0005

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    gateways::run_gateway("ordering").await
}
