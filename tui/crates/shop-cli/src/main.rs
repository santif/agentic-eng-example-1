//! Entrypoint for the unified `the-shop` TUI and self-explaining `--json` CLI binary.
//! @implements ADR-0016

mod auth;
mod cli;
mod config;
mod describe;
mod tui_entry;

use std::process::ExitCode;

use clap::Parser;

#[tokio::main]
async fn main() -> ExitCode {
    let parsed = cli::Cli::parse();
    cli::execute(parsed).await.into()
}
