//! Entrypoint for the unified `the-shop` TUI and self-explaining `--json` CLI binary.
//! @implements ADR-0016

use std::process::ExitCode;

use clap::Parser;
use shop_cli::cli;

#[tokio::main]
async fn main() -> ExitCode {
    let parsed = cli::Cli::parse();
    cli::execute(parsed).await.into()
}
