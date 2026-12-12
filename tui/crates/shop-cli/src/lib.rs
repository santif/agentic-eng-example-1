//! Library surface for `shop-cli` exposing config, auth, CLI, describe catalog, and headless-testable TUI.
//! @implements ADR-0015, ADR-0016

pub mod auth;
pub mod cli;
pub mod config;
pub mod describe;
pub mod tui;
pub mod tui_entry;
