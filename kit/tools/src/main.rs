use std::path::PathBuf;
use std::process::ExitCode;

use anyhow::Result;
use clap::{Parser, Subcommand};

use specctl::attest::{AttestFilter, DEFAULT_RECEIPTS_DIR, VerifyOptions};
use specctl::config::WorkspacePaths;
use specctl::{attest, contracts, extract, invariants, okf, profile, trace};

#[derive(Parser)]
#[command(
    name = "specctl",
    about = "Project-agnostic CLI for OKF v0.3, domain profiles, extraction checks, and verification."
)]
struct Cli {
    /// Repository root directory (defaults to searching upward for project.toml).
    #[arg(long, global = true)]
    root: Option<PathBuf>,

    #[command(subcommand)]
    command: Commands,
}

#[derive(Subcommand)]
enum Commands {
    /// OKF v0.3 structural validation, status, and verification stamping.
    Okf {
        #[command(subcommand)]
        action: OkfAction,
    },
    /// Domain specification profile validation against kit/kb-profile and project.toml.
    Profile {
        #[command(subcommand)]
        action: ProfileAction,
    },
    /// Machine-readable interface, edge, refusal, event, data, and sample contract validation.
    Contracts {
        #[command(subcommand)]
        action: ContractsAction,
    },
    /// Verify @implements traceability and Gleam/Rust domain test parity.
    Trace,
    /// Verify crate layer boundaries, SQL migration purity, Dockerfile, and compose invariants.
    Invariants,
    /// Execute and deterministically verify OKF v0.3 Attested Computations (non-LLM attester).
    Attest {
        #[command(subcommand)]
        action: AttestAction,
    },
    /// Verify kit/ purity, self-contained manifests, and standalone compilation.
    ExtractCheck,
    /// Run all active verification gates (Definition of Done).
    Check,
}

#[derive(Subcommand)]
enum OkfAction {
    /// Check OKF v0.3 conformity of the bundle or specific paths.
    Check { paths: Vec<PathBuf> },
    /// Report verification status counts grouped by directory or document type.
    Status {
        #[arg(long, default_value = "dir")]
        group_by: String,
        #[arg(short, long)]
        verbose: bool,
        paths: Vec<PathBuf>,
    },
    /// Record a verified timestamp entry (human:<id> or process:<attester>).
    Stamp {
        #[arg(long)]
        by: String,
        #[arg(long)]
        at: Option<String>,
        #[arg(long)]
        status: Option<String>,
        #[arg(long)]
        dry_run: bool,
        paths: Vec<PathBuf>,
    },
}

#[derive(Subcommand)]
enum ProfileAction {
    /// Check bundle documents against the domain profile and bidirectional traceability.
    Check,
}

#[derive(Subcommand)]
enum ContractsAction {
    /// Validate OpenAPI, edge, refusal, event JSON Schema, relational data, and golden sample contracts.
    Check,
}

#[derive(Subcommand)]
enum AttestAction {
    /// Execute sanctioned Attested Computations and write receipts outside kb/.
    Run {
        #[arg(long)]
        kind: Option<String>,
        #[arg(long)]
        id: Option<String>,
        #[arg(long, default_value = DEFAULT_RECEIPTS_DIR)]
        receipts_dir: PathBuf,
    },
    /// Deterministically verify receipts against kb/ hashes and optionally record process: stamps.
    Verify {
        #[arg(long)]
        kind: Option<String>,
        #[arg(long)]
        id: Option<String>,
        #[arg(long, default_value = DEFAULT_RECEIPTS_DIR)]
        receipts_dir: PathBuf,
        #[arg(long)]
        strict_commit: bool,
        #[arg(long)]
        stamp: bool,
    },
}

fn main() -> ExitCode {
    match run() {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::FAILURE,
        Err(err) => {
            eprintln!("error: {err:#}");
            ExitCode::FAILURE
        }
    }
}

fn run() -> Result<bool> {
    let cli = Cli::parse();
    let start = match cli.root {
        Some(p) => p,
        None => std::env::current_dir()?,
    };
    let ws = WorkspacePaths::load(&start)?;

    match cli.command {
        Commands::Okf { action } => match action {
            OkfAction::Check { paths } => {
                let scan = okf::check_bundle(&ws, &paths)?;
                report_gate("okf check", &scan.errors)
            }
            OkfAction::Status {
                group_by,
                verbose,
                paths,
            } => {
                okf::print_status(&ws, &group_by, verbose, &paths)?;
                Ok(true)
            }
            OkfAction::Stamp {
                by,
                at,
                status,
                dry_run,
                paths,
            } => {
                okf::stamp_targets(&ws, &by, at.as_deref(), status.as_deref(), dry_run, &paths)?;
                Ok(true)
            }
        },
        Commands::Profile { action } => match action {
            ProfileAction::Check => {
                let errors = profile::check_profile(&ws)?;
                report_gate("profile check", &errors)
            }
        },
        Commands::Contracts { action } => match action {
            ContractsAction::Check => {
                let errors = contracts::check_contracts(&ws)?;
                report_gate("contracts check", &errors)
            }
        },
        Commands::Trace => {
            let report = trace::check_traceability(&ws)?;
            report_gate("trace", &report.errors)
        }
        Commands::Invariants => {
            let errors = invariants::check_invariants(&ws)?;
            report_gate("invariants", &errors)
        }
        Commands::Attest { action } => match action {
            AttestAction::Run {
                kind,
                id,
                receipts_dir,
            } => {
                let dir = if receipts_dir.is_absolute() {
                    receipts_dir
                } else {
                    ws.root.join(receipts_dir)
                };
                let errors = attest::run_computations(&ws, &AttestFilter { kind, id }, &dir)?;
                report_gate("attest run", &errors)
            }
            AttestAction::Verify {
                kind,
                id,
                receipts_dir,
                strict_commit,
                stamp,
            } => {
                let dir = if receipts_dir.is_absolute() {
                    receipts_dir
                } else {
                    ws.root.join(receipts_dir)
                };
                let errors = attest::verify_receipts(
                    &ws,
                    &AttestFilter { kind, id },
                    &dir,
                    VerifyOptions {
                        strict_commit,
                        stamp,
                        allow_dirty: false,
                    },
                )?;
                report_gate("attest verify", &errors)
            }
        },
        Commands::ExtractCheck => {
            let errors = extract::check_extraction(&ws)?;
            report_gate("extract-check", &errors)
        }
        Commands::Check => {
            let mut all_ok = true;
            let okf_scan = okf::check_bundle(&ws, &[])?;
            all_ok &= report_gate("okf check", &okf_scan.errors)?;

            let profile_errors = profile::check_profile(&ws)?;
            all_ok &= report_gate("profile check", &profile_errors)?;

            let contracts_errors = contracts::check_contracts(&ws)?;
            all_ok &= report_gate("contracts check", &contracts_errors)?;

            let trace_report = trace::check_traceability(&ws)?;
            all_ok &= report_gate("trace", &trace_report.errors)?;

            let invariant_errors = invariants::check_invariants(&ws)?;
            all_ok &= report_gate("invariants", &invariant_errors)?;

            let extract_errors = extract::check_extraction(&ws)?;
            all_ok &= report_gate("extract-check", &extract_errors)?;

            let rule_filter = AttestFilter {
                kind: Some("rule".to_owned()),
                id: None,
            };
            let rule_specs = attest::load_computations(&ws, &rule_filter)?;
            if !rule_specs.is_empty() {
                let dirty = attest::is_git_dirty(&ws.root);
                let (receipts_dir, cleanup_tmp) = if dirty {
                    let tmp = ws.root.join("target").join("tmp-check-receipts");
                    (tmp, true)
                } else {
                    (ws.root.join(DEFAULT_RECEIPTS_DIR), false)
                };
                let mut attest_errors = attest::run_computations(&ws, &rule_filter, &receipts_dir)?;
                if attest_errors.is_empty() {
                    attest_errors = attest::verify_receipts(
                        &ws,
                        &rule_filter,
                        &receipts_dir,
                        VerifyOptions {
                            strict_commit: !dirty,
                            stamp: false,
                            allow_dirty: dirty,
                        },
                    )?;
                }
                if cleanup_tmp {
                    let _ = std::fs::remove_dir_all(&receipts_dir);
                }
                all_ok &= report_gate("attest rules", &attest_errors)?;
            }

            Ok(all_ok)
        }
    }
}

fn report_gate(name: &str, errors: &[String]) -> Result<bool> {
    if errors.is_empty() {
        println!("[OK] {name}");
        Ok(true)
    } else {
        eprintln!("[FAIL] {name} ({} error(s)):", errors.len());
        for err in errors {
            eprintln!("  - {err}");
        }
        Ok(false)
    }
}
