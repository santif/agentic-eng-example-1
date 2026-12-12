//! Interactive TUI launch hook (expanded into full multi-role ratatui workspaces in Hitos 4-5).
//! @implements ADR-0016

use std::io::IsTerminal;

use oidckit::TokenStore;
use tuikit::ThemeId;

use crate::auth::{build_session_info, resolve_access_token};
use crate::cli::CliExit;
use crate::config::ProfileConfig;

pub fn theme_for_role(role: Option<&str>) -> ThemeId {
    match role {
        Some("customer") => ThemeId::Atelier,
        Some("merchandiser") => ThemeId::Ledger,
        Some("picker") | Some("carrier") => ThemeId::Tactile,
        _ => ThemeId::Atelier,
    }
}

pub async fn run_interactive_tui(
    profile_name: &str,
    profile: &ProfileConfig,
    store: &dyn TokenStore,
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

    match resolve_access_token(explicit_token, profile_name, profile, store).await {
        Ok(tok) => match build_session_info(profile_name, profile, &tok) {
            Ok(info) => {
                let target_role = requested_role.map(ToOwned::to_owned).or_else(|| {
                    if info.authorized_roles.len() == 1 {
                        info.authorized_roles.first().cloned()
                    } else {
                        None
                    }
                });
                let theme = theme_for_role(target_role.as_deref());
                println!(
                    "Authenticated as {} (profile: {}, roles: {:?}, selected: {:?}, theme: {}).",
                    info.subject,
                    info.profile,
                    info.authorized_roles,
                    target_role,
                    theme.as_str()
                );
                println!(
                    "Run `the-shop --help` or `the-shop describe --json` for full CLI operations."
                );
                CliExit::Ok
            }
            Err(err) => {
                eprintln!("Session error: {err}");
                CliExit::Unauthenticated
            }
        },
        Err(err) => {
            eprintln!("{err}");
            CliExit::Unauthenticated
        }
    }
}
