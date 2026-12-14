//! Merchandising BFF gateway binary (`merchandiser` portal over Ordering).
//! @implements UC-011, UC-012, UC-013, UC-015, ADR-0005, ADR-0013

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    bffs::run_bff("merchandising-bff").await
}
