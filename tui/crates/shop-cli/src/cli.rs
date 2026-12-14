//! Complete `clap` CLI command tree with deterministic `--json` output, `--dry-run`, and semantic exit codes.
//! @implements ADR-0016, ADR-0017, UC-001, UC-002, UC-003, UC-005, UC-006, UC-007, UC-008, UC-009, UC-010, UC-011, UC-012, UC-013, UC-014, UC-015, UC-016, UC-017

use std::fs;
use std::io::{self, Read};
use std::path::PathBuf;
use std::time::Duration;

use clap::{CommandFactory, Parser, Subcommand, ValueEnum};
use clap_complete::Shell;
use oidckit::{FileTokenStore, TokenStore, fetch_discovery};
use serde::Serialize;
use serde_json::{Value, json};
use shop_api_client::{
    AddProductRequest, Address, ApiError, CarrierShipmentsQuery, CatalogueProductsQuery,
    CollectionQueryOutcome, CustomerOrdersQuery, DeliveryOutcomeRequest, DispatchRequest,
    GatewayEndpoints, LineRefundRequest, OfferStatusRequest, OfferedCatalogueQuery,
    PaymentAttemptRequest, PickingResultLineRequest, PickingResultRequest, PlaceOrderLineRequest,
    PlaceOrderRequest, ProductPriceRequest, Quantity, ShopApiClient, format_cents,
    format_wire_utc_in_shop_time, new_idempotency_key, now_utc_wire,
};

use crate::auth::{
    AuthError, build_session_info, login_device_flow, login_password_grant, login_pkce_loopback,
    prefer_device_flow, resolve_access_token,
};
use crate::config::{AppConfig, ProfileConfig};
use crate::describe::{build_catalog, format_catalog_human, format_command_human};
use crate::tui_entry;

/// Semantic process exit codes for shell scripts and AI agents.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CliExit {
    Ok = 0,
    Usage = 2,
    Unauthenticated = 3,
    Unauthorised = 4,
    Refusal = 5,
    Transport = 6,
}

impl From<CliExit> for std::process::ExitCode {
    fn from(code: CliExit) -> Self {
        std::process::ExitCode::from(code as u8)
    }
}

#[derive(Debug, Parser)]
#[command(
    name = "the-shop",
    version,
    about = "The Shop terminal UI and self-explaining --json CLI over context edge gateways.",
    long_about = "The Shop terminal UI and scriptable CLI.\n\nRun without a subcommand in a terminal to open the interactive multi-role TUI, or pass a subcommand with `--json` for deterministic automation and AI-agent usage.\nRun `the-shop describe --json` to inspect every command, required role, input/output schema, refusal code, and exit code."
)]
pub struct Cli {
    /// Emit deterministic JSON on stdout (diagnostics and errors go to stderr).
    #[arg(long, global = true)]
    pub json: bool,

    /// Named profile from config.toml (overrides active_profile).
    #[arg(long, global = true, env = "THE_SHOP_PROFILE")]
    pub profile: Option<String>,

    /// Pre-select a role workspace when launching the TUI with a multi-role account.
    #[arg(long, global = true)]
    pub role: Option<String>,

    /// Explicit bearer JWT override (bypasses stored profile session).
    #[arg(long, global = true, env = "THE_SHOP_TOKEN")]
    pub token: Option<String>,

    /// Custom configuration file path.
    #[arg(long, global = true, env = "THE_SHOP_CONFIG")]
    pub config: Option<PathBuf>,

    #[command(subcommand)]
    pub command: Option<Commands>,
}

#[derive(Debug, Subcommand)]
pub enum Commands {
    /// Authenticate against Keycloak OIDC (PKCE loopback default, or RFC 8628 Device Flow).
    Login {
        /// Use RFC 8628 Device Authorization Grant (auto-enabled over SSH).
        #[arg(long)]
        device_flow: bool,
        /// Local dev/CI username for password grant (requires --password).
        #[arg(long)]
        username: Option<String>,
        /// Local dev/CI password for password grant (requires --username).
        #[arg(long)]
        password: Option<String>,
    },
    /// Clear the stored OIDC session for the active profile.
    Logout,
    /// Show authenticated subject, email, roles, authorized command groups, and gateway endpoints.
    Whoami,
    /// Manage named connection profiles in config.toml.
    Config {
        #[command(subcommand)]
        action: ConfigAction,
    },
    /// Check OIDC discovery, gateway /healthz reachability, and current token state.
    Doctor,
    /// Emit machine-readable (or human-readable) self-description of all CLI commands and schemas.
    Describe {
        /// Optional command name filter (e.g. "orders place" or "picking submit").
        command: Option<String>,
    },
    /// Generate shell completions (bash, zsh, fish, powershell).
    Completions {
        #[arg(value_enum)]
        shell: CompletionShell,
    },
    /// Customer order operations (UC-001, UC-002, UC-003, UC-009, UC-010).
    Orders {
        #[command(subcommand)]
        action: OrdersAction,
    },
    /// Customer product catalogue queries.
    Catalogue {
        #[command(subcommand)]
        action: CatalogueAction,
    },
    /// Merchandiser catalogue administration (UC-011, UC-012, UC-013).
    Products {
        #[command(subcommand)]
        action: ProductsAction,
    },
    /// Warehouse picker operations (UC-005, UC-006).
    Picking {
        #[command(subcommand)]
        action: PickingAction,
    },
    /// Carrier dispatch and delivery operations (UC-007, UC-008).
    Shipments {
        #[command(subcommand)]
        action: ShipmentsAction,
    },
}

#[derive(Debug, Clone, Copy, ValueEnum)]
pub enum CompletionShell {
    Bash,
    Zsh,
    Fish,
    Powershell,
}

#[derive(Debug, Subcommand)]
pub enum ConfigAction {
    /// Print active configuration and profile table.
    Show,
    /// Switch the default active profile.
    Use { name: String },
    /// Create or update a named profile.
    SetProfile {
        name: String,
        #[arg(long)]
        issuer_url: Option<String>,
        #[arg(long)]
        client_id: Option<String>,
        #[arg(long)]
        role_claim: Option<String>,
        #[arg(long)]
        ordering_url: Option<String>,
        #[arg(long)]
        billing_url: Option<String>,
        #[arg(long)]
        shipping_url: Option<String>,
    },
}

#[derive(Debug, Subcommand)]
pub enum OrdersAction {
    /// UC-001: Place a new customer order.
    Place {
        /// JSON payload (`@file.json`, `-` for stdin, or inline JSON) instead of individual flags.
        #[arg(long)]
        input: Option<String>,
        #[arg(long)]
        delivery_date: Option<String>,
        #[arg(long)]
        recipient: Option<String>,
        #[arg(long)]
        street: Option<String>,
        #[arg(long)]
        city: Option<String>,
        #[arg(long)]
        postcode: Option<String>,
        #[arg(long)]
        delivery_note: Option<String>,
        /// Repeatable product line in `CODE:<grams>g` or `CODE:<pieces>p` syntax.
        #[arg(long = "line")]
        lines: Vec<String>,
        #[arg(long)]
        idempotency_key: Option<String>,
        #[arg(long)]
        dry_run: bool,
    },
    /// UC-016: List own customer orders with optional search, stage filter, sort, and cursor pagination.
    List {
        #[arg(long)]
        q: Option<String>,
        #[arg(long)]
        stage: Option<String>,
        #[arg(long)]
        sort: Option<String>,
        #[arg(long)]
        limit: Option<u32>,
        #[arg(long)]
        cursor: Option<String>,
    },
    /// UC-010: Track consolidated order view.
    Track { order_number: String },
    /// UC-002: Pay for an order (authorize payment attempt).
    Pay {
        order_number: String,
        #[arg(long)]
        payment_method: String,
        #[arg(long)]
        idempotency_key: Option<String>,
        /// Retry 404 payment-pending and 202 processing automatically reusing the exact Idempotency-Key.
        #[arg(long)]
        wait: bool,
        #[arg(long)]
        dry_run: bool,
    },
    /// UC-003: Cancel an order before cut-off at 0.00 charge.
    Cancel {
        order_number: String,
        #[arg(long)]
        idempotency_key: Option<String>,
        #[arg(long)]
        dry_run: bool,
    },
    /// UC-009: Request an automated line refund on a delivered order.
    RefundLine {
        order_number: String,
        #[arg(long)]
        product_code: String,
        /// Reason: damaged | poor-quality | wrong-product
        #[arg(long)]
        reason: String,
        #[arg(long)]
        idempotency_key: Option<String>,
        #[arg(long)]
        dry_run: bool,
    },
}

#[derive(Debug, Subcommand)]
pub enum CatalogueAction {
    /// UC-014: Browse the offered catalogue (`on-offer` products only).
    List {
        #[arg(long)]
        q: Option<String>,
        #[arg(long)]
        selling_method: Option<String>,
        #[arg(long)]
        sort: Option<String>,
        #[arg(long)]
        limit: Option<u32>,
        #[arg(long)]
        cursor: Option<String>,
    },
}

#[derive(Debug, Subcommand)]
pub enum ProductsAction {
    /// UC-015: List all catalogue products for merchandising.
    List {
        #[arg(long)]
        q: Option<String>,
        #[arg(long)]
        offer_status: Option<String>,
        #[arg(long)]
        selling_method: Option<String>,
        #[arg(long)]
        sort: Option<String>,
        #[arg(long)]
        limit: Option<u32>,
        #[arg(long)]
        cursor: Option<String>,
    },
    /// UC-011: Add a new product to the catalogue.
    Add {
        #[arg(long)]
        code: String,
        #[arg(long)]
        name: String,
        /// Selling method: weighed | unit
        #[arg(long)]
        selling_method: String,
        /// Initial price in integer cents (>= 1).
        #[arg(long)]
        price_cents: i64,
        #[arg(long)]
        idempotency_key: Option<String>,
        #[arg(long)]
        dry_run: bool,
    },
    /// UC-012: Update the current price of an existing product.
    SetPrice {
        code: String,
        #[arg(long)]
        price_cents: i64,
        #[arg(long)]
        idempotency_key: Option<String>,
        #[arg(long)]
        dry_run: bool,
    },
    /// UC-013: Change offer status (`on-offer` or `withdrawn`).
    SetStatus {
        code: String,
        #[arg(long)]
        status: String,
        #[arg(long)]
        idempotency_key: Option<String>,
        #[arg(long)]
        dry_run: bool,
    },
}

#[derive(Debug, Subcommand)]
pub enum PickingAction {
    /// UC-005: View eligible shipments awaiting picking past cut-off.
    List,
    /// UC-006: Submit complete picking result for a shipment.
    Submit {
        order_number: String,
        /// JSON payload (`@file.json`, `-` for stdin, or inline JSON) instead of `--line` flags.
        #[arg(long)]
        input: Option<String>,
        /// Repeatable picked line in `CODE:<grams>g` or `CODE:<pieces>p` syntax (0 allowed for unavailable).
        #[arg(long = "line")]
        lines: Vec<String>,
        #[arg(long)]
        idempotency_key: Option<String>,
        #[arg(long)]
        dry_run: bool,
    },
}

#[derive(Debug, Subcommand)]
pub enum ShipmentsAction {
    /// UC-017: List carrier-eligible shipments (`picked` and own post-dispatch stages).
    List {
        #[arg(long)]
        q: Option<String>,
        #[arg(long)]
        stage: Option<String>,
        #[arg(long)]
        delivery_date: Option<String>,
        #[arg(long)]
        sort: Option<String>,
        #[arg(long)]
        limit: Option<u32>,
        #[arg(long)]
        cursor: Option<String>,
    },
    /// UC-007: Confirm carrier collection / dispatch of a picked shipment.
    Dispatch {
        order_number: String,
        #[arg(long)]
        tracking_number: String,
        /// Handover timestamp in whole-second RFC 3339 UTC (defaults to current UTC instant).
        #[arg(long)]
        handed_over_at: Option<String>,
        #[arg(long)]
        dry_run: bool,
    },
    /// UC-008: Record delivery or permanent delivery failure.
    Deliver {
        order_number: String,
        /// Outcome: delivered | failed
        #[arg(long)]
        outcome: String,
        /// Delivery timestamp in whole-second RFC 3339 UTC (defaults to now when outcome=delivered).
        #[arg(long)]
        delivered_at: Option<String>,
        /// Failure reason when outcome=failed: recipient-absent | parcel-damaged | parcel-lost
        #[arg(long)]
        failure_reason: Option<String>,
        #[arg(long)]
        dry_run: bool,
    },
}

#[derive(Debug, Serialize)]
struct DryRunPreview<T: Serialize> {
    dry_run: bool,
    method: &'static str,
    url: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    idempotency_key: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    body: Option<T>,
}

#[derive(Debug, Serialize)]
struct DoctorCheck {
    name: String,
    ok: bool,
    detail: String,
}

#[derive(Debug, Serialize)]
struct DoctorReport {
    profile: String,
    healthy: bool,
    checks: Vec<DoctorCheck>,
}

fn json_enabled(cli: &Cli) -> bool {
    cli.json
        || std::env::var("THE_SHOP_OUTPUT")
            .map(|v| v.eq_ignore_ascii_case("json"))
            .unwrap_or(false)
}

fn print_json<T: Serialize>(value: &T) {
    println!(
        "{}",
        serde_json::to_string_pretty(value).expect("serialize JSON output")
    );
}

fn emit_api_error(err: ApiError, json_mode: bool) -> CliExit {
    match err {
        ApiError::Unauthenticated(refusal) => {
            if json_mode {
                print_json(&refusal.payload);
            } else {
                eprintln!(
                    "Error (HTTP {} {}): {}",
                    refusal.status,
                    refusal.code(),
                    refusal.human_summary()
                );
            }
            CliExit::Unauthenticated
        }
        ApiError::Unauthorised(refusal) => {
            if json_mode {
                print_json(&refusal.payload);
            } else {
                eprintln!(
                    "Error (HTTP {} {}): {}",
                    refusal.status,
                    refusal.code(),
                    refusal.human_summary()
                );
            }
            CliExit::Unauthorised
        }
        ApiError::Refusal(refusal) => {
            if json_mode {
                print_json(&refusal.payload);
            } else {
                eprintln!(
                    "Refused (HTTP {} {}): {}",
                    refusal.status,
                    refusal.code(),
                    refusal.human_summary()
                );
                for (k, v) in refusal.detail_pairs() {
                    eprintln!("  - {k}: {v}");
                }
            }
            CliExit::Refusal
        }
        ApiError::ServerError { status, body } => {
            if json_mode {
                print_json(&json!({"error": "upstream-error", "status": status, "body": body}));
            } else {
                eprintln!("Upstream error (HTTP {status}): {body}");
            }
            CliExit::Transport
        }
        ApiError::Transport(msg) | ApiError::Decode(msg) => {
            if json_mode {
                print_json(&json!({"error": "transport-error", "message": msg}));
            } else {
                eprintln!("Error: {msg}");
            }
            CliExit::Transport
        }
    }
}

fn emit_auth_error(err: AuthError, json_mode: bool) -> CliExit {
    let code = match err {
        AuthError::NotAuthenticated(_) => CliExit::Unauthenticated,
        _ => CliExit::Transport,
    };
    if json_mode {
        print_json(&json!({"error": err.to_string()}));
    } else {
        eprintln!("Error: {err}");
    }
    code
}

fn load_json_input<T: serde::de::DeserializeOwned>(spec: &str) -> Result<T, String> {
    let raw = if spec == "-" {
        let mut buf = String::new();
        io::stdin()
            .read_to_string(&mut buf)
            .map_err(|e| format!("failed to read stdin: {e}"))?;
        buf
    } else if let Some(path) = spec.strip_prefix('@') {
        fs::read_to_string(path).map_err(|e| format!("failed to read '{path}': {e}"))?
    } else {
        spec.to_owned()
    };
    serde_json::from_str(&raw).map_err(|e| format!("invalid JSON payload: {e}"))
}

/// Parses `CODE:<grams>g` or `CODE:<pieces>p` / `CODE:<pieces>pcs`.
pub fn parse_line_spec(spec: &str) -> Result<(String, Quantity), String> {
    let Some((code, qty_raw)) = spec.split_once(':') else {
        return Err(format!(
            "invalid --line '{spec}': expected CODE:<grams>g or CODE:<pieces>p"
        ));
    };
    let code = code.trim();
    if code.is_empty() {
        return Err(format!("invalid --line '{spec}': blank product code"));
    }
    let qty_lower = qty_raw.trim().to_ascii_lowercase();
    if let Some(g_str) = qty_lower.strip_suffix('g') {
        let grams = g_str
            .parse::<i64>()
            .map_err(|_| format!("invalid grams in --line '{spec}'"))?;
        Ok((code.to_owned(), Quantity::Grams { grams }))
    } else if let Some(p_str) = qty_lower
        .strip_suffix("pcs")
        .or_else(|| qty_lower.strip_suffix('p'))
    {
        let pieces = p_str
            .parse::<i64>()
            .map_err(|_| format!("invalid pieces in --line '{spec}'"))?;
        Ok((code.to_owned(), Quantity::Pieces { pieces }))
    } else {
        Err(format!(
            "invalid quantity in --line '{spec}': suffix must be 'g' (grams) or 'p'/'pcs' (pieces)"
        ))
    }
}

fn emit_collection(outcome: CollectionQueryOutcome, json_mode: bool) -> CliExit {
    if json_mode {
        print_json(&outcome);
    } else {
        match outcome {
            CollectionQueryOutcome::Available { data } => print_json(&data),
            CollectionQueryOutcome::NotYetSupported { endpoint, message } => {
                println!("[unavailable] {endpoint}: {message}");
            }
        }
    }
    CliExit::Ok
}

pub async fn execute(cli: Cli) -> CliExit {
    let json_mode = json_enabled(&cli);

    // Handle zero-config commands immediately
    match &cli.command {
        Some(Commands::Describe { command }) => {
            let catalog = build_catalog();
            if let Some(filter) = command {
                let needle = filter.trim().to_ascii_lowercase();
                if let Some(found) = catalog
                    .commands
                    .iter()
                    .find(|c| c.command.eq_ignore_ascii_case(&needle))
                {
                    if json_mode {
                        print_json(found);
                    } else {
                        print!("{}", format_command_human(found));
                    }
                    return CliExit::Ok;
                }
                if json_mode {
                    print_json(&json!({"error": "command-not-found", "command": filter}));
                } else {
                    eprintln!(
                        "Unknown command '{filter}'. Run `the-shop describe` to list all commands."
                    );
                }
                return CliExit::Usage;
            }
            if json_mode {
                print_json(&catalog);
            } else {
                print!("{}", format_catalog_human(&catalog));
            }
            return CliExit::Ok;
        }
        Some(Commands::Completions { shell }) => {
            let mut cmd = Cli::command();
            let target = match shell {
                CompletionShell::Bash => Shell::Bash,
                CompletionShell::Zsh => Shell::Zsh,
                CompletionShell::Fish => Shell::Fish,
                CompletionShell::Powershell => Shell::PowerShell,
            };
            clap_complete::generate(target, &mut cmd, "the-shop", &mut io::stdout());
            return CliExit::Ok;
        }
        _ => {}
    }

    let config_path = cli
        .config
        .clone()
        .unwrap_or_else(AppConfig::default_config_path);
    let mut app_cfg = match AppConfig::load(&config_path) {
        Ok(c) => c,
        Err(err) => {
            if json_mode {
                print_json(&json!({"error": err.to_string()}));
            } else {
                eprintln!("Configuration error: {err}");
            }
            return CliExit::Usage;
        }
    };

    // Handle config subcommands before resolving active profile
    if let Some(Commands::Config { action }) = cli.command {
        return handle_config(action, &mut app_cfg, &config_path, json_mode);
    }

    let (profile_name, profile) = match app_cfg.resolve_profile(cli.profile.as_deref()) {
        Ok(pair) => pair,
        Err(err) => {
            if json_mode {
                print_json(&json!({"error": err.to_string()}));
            } else {
                eprintln!("Error: {err}");
            }
            return CliExit::Usage;
        }
    };
    let store = FileTokenStore::new(AppConfig::token_store_dir(&config_path));

    let Some(command) = cli.command else {
        return tui_entry::run_interactive_tui(
            &profile_name,
            &profile,
            std::sync::Arc::new(store),
            cli.token.as_deref(),
            cli.role.as_deref(),
            json_mode,
        )
        .await;
    };

    match command {
        Commands::Login {
            device_flow,
            username,
            password,
        } => {
            let tokens = match (username, password) {
                (Some(u), Some(p)) => {
                    login_password_grant(&profile_name, &profile, &store, &u, &p).await
                }
                (Some(_), None) | (None, Some(_)) => {
                    if json_mode {
                        print_json(
                            &json!({"error": "--username and --password must be provided together"}),
                        );
                    } else {
                        eprintln!("Error: --username and --password must be provided together.");
                    }
                    return CliExit::Usage;
                }
                (None, None) => {
                    if prefer_device_flow(device_flow) {
                        login_device_flow(&profile_name, &profile, &store, |prompt| {
                            eprintln!("Open in a browser: {}", prompt.verification_uri);
                            if let Some(full) = &prompt.verification_uri_complete {
                                eprintln!("Direct link:       {full}");
                            }
                            eprintln!("Enter code:        {}", prompt.user_code);
                            eprintln!("Waiting for approval...");
                        })
                        .await
                    } else {
                        login_pkce_loopback(&profile_name, &profile, &store, |url, opened| {
                            if opened {
                                eprintln!(
                                    "Opened browser for authentication. Waiting for callback..."
                                );
                            } else {
                                eprintln!(
                                    "Open this URL in your browser to authenticate:\n  {url}"
                                );
                            }
                        })
                        .await
                    }
                }
            };
            match tokens {
                Ok(ts) => match build_session_info(&profile_name, &profile, &ts.access_token) {
                    Ok(info) => {
                        if json_mode {
                            print_json(&info);
                        } else {
                            println!(
                                "Logged in as {} (profile: {}, roles: {})",
                                info.email.as_deref().unwrap_or(&info.subject),
                                info.profile,
                                info.authorized_roles.join(", ")
                            );
                        }
                        CliExit::Ok
                    }
                    Err(err) => emit_auth_error(err, json_mode),
                },
                Err(err) => emit_auth_error(err, json_mode),
            }
        }
        Commands::Logout => match store.delete(&profile_name) {
            Ok(()) => {
                if json_mode {
                    print_json(&json!({"logged_out": true, "profile": profile_name}));
                } else {
                    println!("Logged out from profile '{profile_name}'.");
                }
                CliExit::Ok
            }
            Err(err) => emit_auth_error(AuthError::Store(err), json_mode),
        },
        Commands::Whoami => {
            let tok =
                match resolve_access_token(cli.token.as_deref(), &profile_name, &profile, &store)
                    .await
                {
                    Ok(t) => t,
                    Err(err) => return emit_auth_error(err, json_mode),
                };
            match build_session_info(&profile_name, &profile, &tok) {
                Ok(info) => {
                    if json_mode {
                        print_json(&info);
                    } else {
                        println!("Profile:   {}", info.profile);
                        println!("Subject:   {}", info.subject);
                        if let Some(email) = &info.email {
                            println!("Email:     {email}");
                        }
                        println!(
                            "Roles:     {}",
                            if info.authorized_roles.is_empty() {
                                "(none)".to_owned()
                            } else {
                                info.authorized_roles.join(", ")
                            }
                        );
                        println!(
                            "Commands:  {}",
                            if info.available_command_groups.is_empty() {
                                "(none)".to_owned()
                            } else {
                                info.available_command_groups.join(", ")
                            }
                        );
                    }
                    CliExit::Ok
                }
                Err(err) => emit_auth_error(err, json_mode),
            }
        }
        Commands::Doctor => {
            run_doctor(
                &profile_name,
                &profile,
                &store,
                cli.token.as_deref(),
                json_mode,
            )
            .await
        }
        Commands::Orders { action } => {
            handle_orders(
                action,
                &profile_name,
                &profile,
                &store,
                cli.token.as_deref(),
                json_mode,
            )
            .await
        }
        Commands::Catalogue { action } => {
            let client = match authenticated_client(
                cli.token.as_deref(),
                &profile_name,
                &profile,
                &store,
                json_mode,
            )
            .await
            {
                Ok(c) => c,
                Err(exit) => return exit,
            };
            match action {
                CatalogueAction::List {
                    q,
                    selling_method,
                    sort,
                    limit,
                    cursor,
                } => {
                    let query = OfferedCatalogueQuery {
                        q,
                        selling_method,
                        sort,
                        limit,
                        cursor,
                    };
                    match client.list_offered_catalogue(&query).await {
                        Ok(out) => emit_collection(out, json_mode),
                        Err(err) => emit_api_error(err, json_mode),
                    }
                }
            }
        }
        Commands::Products { action } => {
            handle_products(
                action,
                &profile_name,
                &profile,
                &store,
                cli.token.as_deref(),
                json_mode,
            )
            .await
        }
        Commands::Picking { action } => {
            handle_picking(
                action,
                &profile_name,
                &profile,
                &store,
                cli.token.as_deref(),
                json_mode,
            )
            .await
        }
        Commands::Shipments { action } => {
            handle_shipments(
                action,
                &profile_name,
                &profile,
                &store,
                cli.token.as_deref(),
                json_mode,
            )
            .await
        }
        Commands::Config { .. } | Commands::Describe { .. } | Commands::Completions { .. } => {
            unreachable!("handled before profile resolution")
        }
    }
}

fn handle_config(
    action: ConfigAction,
    cfg: &mut AppConfig,
    path: &PathBuf,
    json_mode: bool,
) -> CliExit {
    match action {
        ConfigAction::Show => {
            if json_mode {
                print_json(&json!({"config_path": path, "config": cfg}));
            } else {
                println!("Config file: {}", path.display());
                println!("Active profile: {}", cfg.active_profile);
                for (name, p) in &cfg.profiles {
                    let marker = if name == &cfg.active_profile {
                        "*"
                    } else {
                        " "
                    };
                    println!(
                        "{marker} {name}: issuer={} ordering={} billing={} shipping={}",
                        p.issuer_url,
                        p.endpoints.ordering,
                        p.endpoints.billing,
                        p.endpoints.shipping
                    );
                }
            }
            CliExit::Ok
        }
        ConfigAction::Use { name } => {
            if !cfg.profiles.contains_key(&name) {
                if json_mode {
                    print_json(&json!({"error": format!("profile '{name}' does not exist")}));
                } else {
                    eprintln!("Error: profile '{name}' does not exist.");
                }
                return CliExit::Usage;
            }
            cfg.active_profile = name.clone();
            if let Err(err) = cfg.save(path) {
                eprintln!("Error: {err}");
                return CliExit::Transport;
            }
            if json_mode {
                print_json(&json!({"active_profile": name}));
            } else {
                println!("Switched active profile to '{name}'.");
            }
            CliExit::Ok
        }
        ConfigAction::SetProfile {
            name,
            issuer_url,
            client_id,
            role_claim,
            ordering_url,
            billing_url,
            shipping_url,
        } => {
            let entry = cfg.profiles.entry(name.clone()).or_default();
            if let Some(v) = issuer_url {
                entry.issuer_url = v;
            }
            if let Some(v) = client_id {
                entry.client_id = v;
            }
            if let Some(v) = role_claim {
                entry.role_claim = v;
            }
            if let Some(v) = ordering_url {
                entry.endpoints.ordering = v;
            }
            if let Some(v) = billing_url {
                entry.endpoints.billing = v;
            }
            if let Some(v) = shipping_url {
                entry.endpoints.shipping = v;
            }
            if let Err(err) = cfg.save(path) {
                eprintln!("Error: {err}");
                return CliExit::Transport;
            }
            if json_mode {
                print_json(&json!({"profile": name, "config": cfg.profiles[&name]}));
            } else {
                println!("Saved profile '{name}' to {}.", path.display());
            }
            CliExit::Ok
        }
    }
}

async fn run_doctor(
    profile_name: &str,
    profile: &ProfileConfig,
    store: &dyn TokenStore,
    explicit_token: Option<&str>,
    json_mode: bool,
) -> CliExit {
    let mut checks = Vec::new();
    let http = reqwest::Client::builder()
        .timeout(Duration::from_secs(5))
        .build()
        .expect("build reqwest client");

    // 1. OIDC Discovery
    match fetch_discovery(&http, &profile.issuer_url).await {
        Ok(disc) => checks.push(DoctorCheck {
            name: "oidc-discovery".to_owned(),
            ok: true,
            detail: format!(
                "issuer={} device_flow={}",
                disc.issuer,
                disc.device_authorization_endpoint.is_some()
            ),
        }),
        Err(err) => checks.push(DoctorCheck {
            name: "oidc-discovery".to_owned(),
            ok: false,
            detail: err.to_string(),
        }),
    }

    // 2. Context gateway healthz probes
    let api = ShopApiClient::new(profile.endpoints.clone(), None).expect("build api client");
    for ctx in ["ordering", "billing", "shipping"] {
        match api.check_health(ctx).await {
            Ok(status) if (200..300).contains(&status) => checks.push(DoctorCheck {
                name: format!("{ctx}-gateway"),
                ok: true,
                detail: format!("HTTP {status}"),
            }),
            Ok(status) => checks.push(DoctorCheck {
                name: format!("{ctx}-gateway"),
                ok: false,
                detail: format!("HTTP {status}"),
            }),
            Err(err) => checks.push(DoctorCheck {
                name: format!("{ctx}-gateway"),
                ok: false,
                detail: err.to_string(),
            }),
        }
    }

    // 3. Stored / override token check
    match resolve_access_token(explicit_token, profile_name, profile, store).await {
        Ok(tok) => match build_session_info(profile_name, profile, &tok) {
            Ok(info) => checks.push(DoctorCheck {
                name: "session".to_owned(),
                ok: !info.authorized_roles.is_empty(),
                detail: format!("subject={} roles={:?}", info.subject, info.authorized_roles),
            }),
            Err(err) => checks.push(DoctorCheck {
                name: "session".to_owned(),
                ok: false,
                detail: err.to_string(),
            }),
        },
        Err(err) => checks.push(DoctorCheck {
            name: "session".to_owned(),
            ok: false,
            detail: err.to_string(),
        }),
    }

    let healthy = checks.iter().all(|c| c.ok);
    let report = DoctorReport {
        profile: profile_name.to_owned(),
        healthy,
        checks,
    };

    if json_mode {
        print_json(&report);
    } else {
        println!("Doctor report (profile: {}):", report.profile);
        for c in &report.checks {
            let tag = if c.ok { "OK  " } else { "FAIL" };
            println!("  [{tag}] {:<18} {}", c.name, c.detail);
        }
    }
    if healthy {
        CliExit::Ok
    } else {
        CliExit::Transport
    }
}

async fn authenticated_client(
    explicit_token: Option<&str>,
    profile_name: &str,
    profile: &ProfileConfig,
    store: &dyn TokenStore,
    json_mode: bool,
) -> Result<ShopApiClient, CliExit> {
    let tok = resolve_access_token(explicit_token, profile_name, profile, store)
        .await
        .map_err(|e| emit_auth_error(e, json_mode))?;
    ShopApiClient::new(profile.endpoints.clone(), Some(tok))
        .map_err(|e| emit_api_error(e, json_mode))
}

fn endpoint_url(endpoints: &GatewayEndpoints, ctx: &str, path: &str) -> String {
    let base = match ctx {
        "ordering" => &endpoints.ordering,
        "billing" => &endpoints.billing,
        "shipping" => &endpoints.shipping,
        _ => &endpoints.ordering,
    };
    format!("{}{}", base.trim_end_matches('/'), path)
}

async fn handle_orders(
    action: OrdersAction,
    profile_name: &str,
    profile: &ProfileConfig,
    store: &dyn TokenStore,
    explicit_token: Option<&str>,
    json_mode: bool,
) -> CliExit {
    match action {
        OrdersAction::Place {
            input,
            delivery_date,
            recipient,
            street,
            city,
            postcode,
            delivery_note,
            lines,
            idempotency_key,
            dry_run,
        } => {
            let req: PlaceOrderRequest = if let Some(spec) = input {
                match load_json_input(&spec) {
                    Ok(v) => v,
                    Err(msg) => {
                        if json_mode {
                            print_json(&json!({"error": msg}));
                        } else {
                            eprintln!("Error: {msg}");
                        }
                        return CliExit::Usage;
                    }
                }
            } else {
                let mut parsed_lines = Vec::new();
                for raw in &lines {
                    match parse_line_spec(raw) {
                        Ok((product_code, requested_quantity)) => {
                            parsed_lines.push(PlaceOrderLineRequest {
                                product_code,
                                requested_quantity,
                            });
                        }
                        Err(msg) => {
                            if json_mode {
                                print_json(&json!({"error": msg}));
                            } else {
                                eprintln!("Error: {msg}");
                            }
                            return CliExit::Usage;
                        }
                    }
                }
                let (
                    Some(delivery_date),
                    Some(recipient_name),
                    Some(street_and_number),
                    Some(city),
                    Some(postcode),
                ) = (delivery_date, recipient, street, city, postcode)
                else {
                    let msg = "provide --input or all of --delivery-date, --recipient, --street, --city, --postcode, and --line";
                    if json_mode {
                        print_json(&json!({"error": msg}));
                    } else {
                        eprintln!("Error: {msg}");
                    }
                    return CliExit::Usage;
                };
                PlaceOrderRequest {
                    delivery_date,
                    delivery_address: Address {
                        recipient_name,
                        street_and_number,
                        city,
                        postcode,
                    },
                    delivery_note,
                    lines: parsed_lines,
                }
            };

            let key = idempotency_key.unwrap_or_else(new_idempotency_key);
            if dry_run {
                print_json(&DryRunPreview {
                    dry_run: true,
                    method: "POST",
                    url: endpoint_url(&profile.endpoints, "ordering", "/ordering/orders"),
                    idempotency_key: Some(key),
                    body: Some(req),
                });
                return CliExit::Ok;
            }

            let client =
                match authenticated_client(explicit_token, profile_name, profile, store, json_mode)
                    .await
                {
                    Ok(c) => c,
                    Err(exit) => return exit,
                };
            match client.place_order(&req, Some(key)).await {
                Ok(out) => {
                    if json_mode {
                        print_json(&out);
                    } else {
                        println!(
                            "Order {} placed | est: {} | max: {} | cut-off: {}",
                            out.data.order_number,
                            format_cents(out.data.estimated_total_cents),
                            format_cents(out.data.maximum_total_cents),
                            format_wire_utc_in_shop_time(&out.data.order_cut_off)
                        );
                    }
                    CliExit::Ok
                }
                Err(err) => emit_api_error(err, json_mode),
            }
        }
        OrdersAction::List {
            q,
            stage,
            sort,
            limit,
            cursor,
        } => {
            let client =
                match authenticated_client(explicit_token, profile_name, profile, store, json_mode)
                    .await
                {
                    Ok(c) => c,
                    Err(exit) => return exit,
                };
            let query = CustomerOrdersQuery {
                q,
                stage,
                sort,
                limit,
                cursor,
            };
            match client.list_orders(&query).await {
                Ok(out) => emit_collection(out, json_mode),
                Err(err) => emit_api_error(err, json_mode),
            }
        }
        OrdersAction::Track { order_number } => {
            let client =
                match authenticated_client(explicit_token, profile_name, profile, store, json_mode)
                    .await
                {
                    Ok(c) => c,
                    Err(exit) => return exit,
                };
            match client.track_order(&order_number).await {
                Ok(out) => {
                    if json_mode {
                        print_json(&out.data);
                    } else {
                        let o = &out.data;
                        println!("Order {} [{}]", o.order_number, o.stage);
                        println!(
                            "Delivery: {} | Cut-off: {}",
                            o.delivery_date,
                            format_wire_utc_in_shop_time(&o.order_cut_off)
                        );
                        println!(
                            "Totals:   est={} max={} fee={}",
                            format_cents(o.totals.estimated_total_cents),
                            format_cents(o.totals.maximum_total_cents),
                            format_cents(o.totals.delivery_fee_cents)
                        );
                        println!(
                            "Payment:  status={} refunded={}",
                            o.payment.status,
                            format_cents(o.payment.refunded_cents)
                        );
                    }
                    CliExit::Ok
                }
                Err(err) => emit_api_error(err, json_mode),
            }
        }
        OrdersAction::Pay {
            order_number,
            payment_method,
            idempotency_key,
            wait,
            dry_run,
        } => {
            let req = PaymentAttemptRequest { payment_method };
            let key = idempotency_key.unwrap_or_else(new_idempotency_key);
            if dry_run {
                print_json(&DryRunPreview {
                    dry_run: true,
                    method: "POST",
                    url: endpoint_url(
                        &profile.endpoints,
                        "billing",
                        &format!("/billing/payments/{order_number}/attempts"),
                    ),
                    idempotency_key: Some(key),
                    body: Some(req),
                });
                return CliExit::Ok;
            }
            let client =
                match authenticated_client(explicit_token, profile_name, profile, store, json_mode)
                    .await
                {
                    Ok(c) => c,
                    Err(exit) => return exit,
                };
            match client
                .pay_for_order(
                    &order_number,
                    &req,
                    Some(key),
                    wait,
                    Duration::from_millis(300),
                    20,
                )
                .await
            {
                Ok(out) => {
                    if json_mode {
                        print_json(&out);
                    } else {
                        println!(
                            "Payment for {}: {} (HTTP {})",
                            out.data.order_number, out.data.attempt_status, out.status
                        );
                    }
                    CliExit::Ok
                }
                Err(err) => emit_api_error(err, json_mode),
            }
        }
        OrdersAction::Cancel {
            order_number,
            idempotency_key,
            dry_run,
        } => {
            let key = idempotency_key.unwrap_or_else(new_idempotency_key);
            if dry_run {
                print_json(&DryRunPreview::<Value> {
                    dry_run: true,
                    method: "PUT",
                    url: endpoint_url(
                        &profile.endpoints,
                        "ordering",
                        &format!("/ordering/orders/{order_number}/cancellation"),
                    ),
                    idempotency_key: Some(key),
                    body: None,
                });
                return CliExit::Ok;
            }
            let client =
                match authenticated_client(explicit_token, profile_name, profile, store, json_mode)
                    .await
                {
                    Ok(c) => c,
                    Err(exit) => return exit,
                };
            match client.cancel_order(&order_number, Some(key)).await {
                Ok(out) => {
                    if json_mode {
                        print_json(&out);
                    } else {
                        println!(
                            "Order {} cancelled (reason: {}, charged: {})",
                            out.data.order_number,
                            out.data.cancellation_reason,
                            format_cents(out.data.charged_cents)
                        );
                    }
                    CliExit::Ok
                }
                Err(err) => emit_api_error(err, json_mode),
            }
        }
        OrdersAction::RefundLine {
            order_number,
            product_code,
            reason,
            idempotency_key,
            dry_run,
        } => {
            let req = LineRefundRequest {
                product_code,
                reason,
            };
            let key = idempotency_key.unwrap_or_else(new_idempotency_key);
            if dry_run {
                print_json(&DryRunPreview {
                    dry_run: true,
                    method: "POST",
                    url: endpoint_url(
                        &profile.endpoints,
                        "ordering",
                        &format!("/ordering/orders/{order_number}/line-refunds"),
                    ),
                    idempotency_key: Some(key),
                    body: Some(req),
                });
                return CliExit::Ok;
            }
            let client =
                match authenticated_client(explicit_token, profile_name, profile, store, json_mode)
                    .await
                {
                    Ok(c) => c,
                    Err(exit) => return exit,
                };
            match client
                .request_line_refund(&order_number, &req, Some(key))
                .await
            {
                Ok(out) => {
                    if json_mode {
                        print_json(&out);
                    } else {
                        println!(
                            "Refund {} granted ({}, stage: {})",
                            out.data.reference,
                            format_cents(out.data.amount_cents),
                            out.data.stage
                        );
                    }
                    CliExit::Ok
                }
                Err(err) => emit_api_error(err, json_mode),
            }
        }
    }
}

async fn handle_products(
    action: ProductsAction,
    profile_name: &str,
    profile: &ProfileConfig,
    store: &dyn TokenStore,
    explicit_token: Option<&str>,
    json_mode: bool,
) -> CliExit {
    match action {
        ProductsAction::List {
            q,
            offer_status,
            selling_method,
            sort,
            limit,
            cursor,
        } => {
            let client =
                match authenticated_client(explicit_token, profile_name, profile, store, json_mode)
                    .await
                {
                    Ok(c) => c,
                    Err(exit) => return exit,
                };
            let query = CatalogueProductsQuery {
                q,
                offer_status,
                selling_method,
                sort,
                limit,
                cursor,
            };
            match client.list_products(&query).await {
                Ok(out) => emit_collection(out, json_mode),
                Err(err) => emit_api_error(err, json_mode),
            }
        }
        ProductsAction::Add {
            code,
            name,
            selling_method,
            price_cents,
            idempotency_key,
            dry_run,
        } => {
            let req = AddProductRequest {
                code,
                name,
                selling_method,
                price_cents,
            };
            let key = idempotency_key.unwrap_or_else(new_idempotency_key);
            if dry_run {
                print_json(&DryRunPreview {
                    dry_run: true,
                    method: "POST",
                    url: endpoint_url(&profile.endpoints, "ordering", "/ordering/products"),
                    idempotency_key: Some(key),
                    body: Some(req),
                });
                return CliExit::Ok;
            }
            let client =
                match authenticated_client(explicit_token, profile_name, profile, store, json_mode)
                    .await
                {
                    Ok(c) => c,
                    Err(exit) => return exit,
                };
            match client.add_product(&req, Some(key)).await {
                Ok(out) => {
                    if json_mode {
                        print_json(&out);
                    } else {
                        println!("Added product {}", out.data.product_code);
                    }
                    CliExit::Ok
                }
                Err(err) => emit_api_error(err, json_mode),
            }
        }
        ProductsAction::SetPrice {
            code,
            price_cents,
            idempotency_key,
            dry_run,
        } => {
            let req = ProductPriceRequest { price_cents };
            let key = idempotency_key.unwrap_or_else(new_idempotency_key);
            if dry_run {
                print_json(&DryRunPreview {
                    dry_run: true,
                    method: "PUT",
                    url: endpoint_url(
                        &profile.endpoints,
                        "ordering",
                        &format!("/ordering/products/{code}/price"),
                    ),
                    idempotency_key: Some(key),
                    body: Some(req),
                });
                return CliExit::Ok;
            }
            let client =
                match authenticated_client(explicit_token, profile_name, profile, store, json_mode)
                    .await
                {
                    Ok(c) => c,
                    Err(exit) => return exit,
                };
            match client.set_product_price(&code, &req, Some(key)).await {
                Ok(out) => {
                    if json_mode {
                        print_json(&out);
                    } else {
                        println!("Updated price for {}", out.data.product_code);
                    }
                    CliExit::Ok
                }
                Err(err) => emit_api_error(err, json_mode),
            }
        }
        ProductsAction::SetStatus {
            code,
            status,
            idempotency_key,
            dry_run,
        } => {
            let req = OfferStatusRequest {
                offer_status: status,
            };
            let key = idempotency_key.unwrap_or_else(new_idempotency_key);
            if dry_run {
                print_json(&DryRunPreview {
                    dry_run: true,
                    method: "PUT",
                    url: endpoint_url(
                        &profile.endpoints,
                        "ordering",
                        &format!("/ordering/products/{code}/offer-status"),
                    ),
                    idempotency_key: Some(key),
                    body: Some(req),
                });
                return CliExit::Ok;
            }
            let client =
                match authenticated_client(explicit_token, profile_name, profile, store, json_mode)
                    .await
                {
                    Ok(c) => c,
                    Err(exit) => return exit,
                };
            match client.change_offer_status(&code, &req, Some(key)).await {
                Ok(out) => {
                    if json_mode {
                        print_json(&out);
                    } else {
                        println!("Updated offer status for {}", out.data.product_code);
                    }
                    CliExit::Ok
                }
                Err(err) => emit_api_error(err, json_mode),
            }
        }
    }
}

async fn handle_picking(
    action: PickingAction,
    profile_name: &str,
    profile: &ProfileConfig,
    store: &dyn TokenStore,
    explicit_token: Option<&str>,
    json_mode: bool,
) -> CliExit {
    match action {
        PickingAction::List => {
            let client =
                match authenticated_client(explicit_token, profile_name, profile, store, json_mode)
                    .await
                {
                    Ok(c) => c,
                    Err(exit) => return exit,
                };
            match client.view_picking_list().await {
                Ok(out) => {
                    if json_mode {
                        print_json(&out.data);
                    } else if out.data.shipments.is_empty() {
                        println!("No shipments awaiting picking.");
                    } else {
                        for s in &out.data.shipments {
                            println!(
                                "{}  delivery={}  lines={}",
                                s.order_number,
                                s.delivery_date,
                                s.lines.len()
                            );
                        }
                    }
                    CliExit::Ok
                }
                Err(err) => emit_api_error(err, json_mode),
            }
        }
        PickingAction::Submit {
            order_number,
            input,
            lines,
            idempotency_key,
            dry_run,
        } => {
            let req: PickingResultRequest = if let Some(spec) = input {
                match load_json_input(&spec) {
                    Ok(v) => v,
                    Err(msg) => {
                        if json_mode {
                            print_json(&json!({"error": msg}));
                        } else {
                            eprintln!("Error: {msg}");
                        }
                        return CliExit::Usage;
                    }
                }
            } else {
                let mut parsed = Vec::new();
                for raw in &lines {
                    match parse_line_spec(raw) {
                        Ok((product_code, picked_quantity)) => {
                            parsed.push(PickingResultLineRequest {
                                product_code,
                                picked_quantity,
                            });
                        }
                        Err(msg) => {
                            if json_mode {
                                print_json(&json!({"error": msg}));
                            } else {
                                eprintln!("Error: {msg}");
                            }
                            return CliExit::Usage;
                        }
                    }
                }
                PickingResultRequest { lines: parsed }
            };

            let key = idempotency_key.unwrap_or_else(new_idempotency_key);
            if dry_run {
                print_json(&DryRunPreview {
                    dry_run: true,
                    method: "PUT",
                    url: endpoint_url(
                        &profile.endpoints,
                        "shipping",
                        &format!("/shipping/shipments/{order_number}/picking-result"),
                    ),
                    idempotency_key: Some(key),
                    body: Some(req),
                });
                return CliExit::Ok;
            }

            let client =
                match authenticated_client(explicit_token, profile_name, profile, store, json_mode)
                    .await
                {
                    Ok(c) => c,
                    Err(exit) => return exit,
                };
            match client.pick_shipment(&order_number, &req, Some(key)).await {
                Ok(out) => {
                    if json_mode {
                        print_json(&out);
                    } else {
                        println!(
                            "Shipment {} recorded as {}",
                            out.data.order_number, out.data.shipment_stage
                        );
                    }
                    CliExit::Ok
                }
                Err(err) => emit_api_error(err, json_mode),
            }
        }
    }
}

async fn handle_shipments(
    action: ShipmentsAction,
    profile_name: &str,
    profile: &ProfileConfig,
    store: &dyn TokenStore,
    explicit_token: Option<&str>,
    json_mode: bool,
) -> CliExit {
    match action {
        ShipmentsAction::List {
            q,
            stage,
            delivery_date,
            sort,
            limit,
            cursor,
        } => {
            let client =
                match authenticated_client(explicit_token, profile_name, profile, store, json_mode)
                    .await
                {
                    Ok(c) => c,
                    Err(exit) => return exit,
                };
            let query = CarrierShipmentsQuery {
                q,
                stage,
                delivery_date,
                sort,
                limit,
                cursor,
            };
            match client.list_shipments(&query).await {
                Ok(out) => emit_collection(out, json_mode),
                Err(err) => emit_api_error(err, json_mode),
            }
        }
        ShipmentsAction::Dispatch {
            order_number,
            tracking_number,
            handed_over_at,
            dry_run,
        } => {
            let req = DispatchRequest {
                tracking_number,
                handed_over_at: handed_over_at.unwrap_or_else(now_utc_wire),
            };
            if dry_run {
                print_json(&DryRunPreview {
                    dry_run: true,
                    method: "PUT",
                    url: endpoint_url(
                        &profile.endpoints,
                        "shipping",
                        &format!("/shipping/shipments/{order_number}/dispatch"),
                    ),
                    idempotency_key: None,
                    body: Some(req),
                });
                return CliExit::Ok;
            }
            let client =
                match authenticated_client(explicit_token, profile_name, profile, store, json_mode)
                    .await
                {
                    Ok(c) => c,
                    Err(exit) => return exit,
                };
            match client.dispatch_shipment(&order_number, &req).await {
                Ok(out) => {
                    if json_mode {
                        print_json(&out.data);
                    } else {
                        println!(
                            "Dispatched {} (tracking: {}, carrier: {})",
                            out.data.order_number, out.data.tracking_number, out.data.carrier_id
                        );
                    }
                    CliExit::Ok
                }
                Err(err) => emit_api_error(err, json_mode),
            }
        }
        ShipmentsAction::Deliver {
            order_number,
            outcome,
            delivered_at,
            failure_reason,
            dry_run,
        } => {
            let delivered_at = if outcome == "delivered" {
                Some(delivered_at.unwrap_or_else(now_utc_wire))
            } else {
                delivered_at
            };
            let req = DeliveryOutcomeRequest {
                outcome,
                delivered_at,
                failure_reason,
            };
            if dry_run {
                print_json(&DryRunPreview {
                    dry_run: true,
                    method: "PUT",
                    url: endpoint_url(
                        &profile.endpoints,
                        "shipping",
                        &format!("/shipping/shipments/{order_number}/delivery-outcome"),
                    ),
                    idempotency_key: None,
                    body: Some(req),
                });
                return CliExit::Ok;
            }
            let client =
                match authenticated_client(explicit_token, profile_name, profile, store, json_mode)
                    .await
                {
                    Ok(c) => c,
                    Err(exit) => return exit,
                };
            match client.report_delivery_outcome(&order_number, &req).await {
                Ok(out) => {
                    if json_mode {
                        print_json(&out.data);
                    } else {
                        println!(
                            "Shipment {} recorded as {}",
                            out.data.order_number, out.data.shipment_stage
                        );
                    }
                    CliExit::Ok
                }
                Err(err) => emit_api_error(err, json_mode),
            }
        }
    }
}
