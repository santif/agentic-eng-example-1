//! Interactive TUI launcher wired from `the-shop` (no subcommand).
//! @implements ADR-0015, ADR-0016

use std::io::IsTerminal;
use std::sync::Arc;

use oidckit::TokenStore;

use crate::cli::CliExit;
use crate::config::ProfileConfig;
use crate::tui;

pub async fn run_interactive_tui(
    profile_name: &str,
    profile: &ProfileConfig,
    store: Arc<dyn TokenStore>,
    explicit_token: Option<&str>,
    requested_role: Option<&str>,
    json_mode: bool,
) -> CliExit {
    if !std::io::stdout().is_terminal() || json_mode {
        eprintln!(
            "Interactive TUI requires a terminal (TTY). For automation or agents, run `the-shop describe --json` or `the-shop --help`."
        );
        return CliExit::Usage;
    }

    match tui::run_terminal_app(profile_name, profile, store, explicit_token, requested_role).await
    {
        Ok(()) => CliExit::Ok,
        Err(err) => {
            eprintln!("TUI error: {err}");
            CliExit::Transport
        }
    }
}
