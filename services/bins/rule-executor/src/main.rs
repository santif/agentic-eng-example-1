//! Deterministic OKF v0.3 rule computation executor linked directly to production Rust domain crates.
//! @implements ADR-0010

mod billing;
mod notifications;
mod ordering;
mod shipping;

use std::process::ExitCode;

use chrono::{DateTime, NaiveDate, Utc};
use serde::Serialize;

#[derive(Debug, Serialize)]
pub(crate) struct CaseOutcome {
    pub id: String,
    pub example_row: String,
    pub example_row_sha256: String,
    pub status: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

#[derive(Debug, Serialize)]
pub(crate) struct RuleOutcome {
    pub id: &'static str,
    pub cases_executed: usize,
    pub cases_passed: usize,
    pub cases_failed: usize,
    pub status: &'static str,
    pub cases: Vec<CaseOutcome>,
}

#[derive(Debug, Serialize)]
struct ExecutionReport {
    context: String,
    passed: usize,
    failed: usize,
    cases_executed: usize,
    cases_passed: usize,
    cases_failed: usize,
    status: &'static str,
    rules: Vec<RuleOutcome>,
}

pub(crate) struct RuleBuilder {
    id: &'static str,
    cases: Vec<CaseOutcome>,
}

impl RuleBuilder {
    pub fn new(id: &'static str) -> Self {
        Self {
            id,
            cases: Vec::new(),
        }
    }

    pub fn row<F: FnOnce() -> Result<(), String>>(
        &mut self,
        row_num: usize,
        example_row: &'static str,
        f: F,
    ) {
        let case_id = format!("{}#{row_num}", self.id);
        let canonical = canonicalize_example_row(example_row);
        let example_row_sha256 = workflow::fingerprint::sha256_hex(&canonical);
        let outcome = match f() {
            Ok(()) => CaseOutcome {
                id: case_id,
                example_row: canonical,
                example_row_sha256,
                status: "passed",
                error: None,
            },
            Err(msg) => CaseOutcome {
                id: case_id,
                example_row: canonical,
                example_row_sha256,
                status: "failed",
                error: Some(msg),
            },
        };
        self.cases.push(outcome);
    }

    pub fn finish(self) -> RuleOutcome {
        let cases_executed = self.cases.len();
        let cases_passed = self.cases.iter().filter(|c| c.status == "passed").count();
        let cases_failed = cases_executed - cases_passed;
        let status = if cases_executed > 0 && cases_failed == 0 {
            "passed"
        } else {
            "failed"
        };
        RuleOutcome {
            id: self.id,
            cases_executed,
            cases_passed,
            cases_failed,
            status,
            cases: self.cases,
        }
    }
}

pub(crate) fn canonicalize_example_row(row: &str) -> String {
    let trimmed = row.trim();
    let inner = trimmed
        .strip_prefix('|')
        .unwrap_or(trimmed)
        .strip_suffix('|')
        .unwrap_or(trimmed);
    let cells: Vec<&str> = inner.split('|').map(str::trim).collect();
    format!("| {} |", cells.join(" | "))
}

pub(crate) fn rule<F: FnOnce(&mut RuleBuilder)>(id: &'static str, f: F) -> RuleOutcome {
    let mut b = RuleBuilder::new(id);
    f(&mut b);
    b.finish()
}

pub(crate) fn ts(s: &str) -> DateTime<Utc> {
    clock::parse_rfc3339_utc(s).expect("valid static timestamp")
}

pub(crate) fn d(s: &str) -> NaiveDate {
    NaiveDate::parse_from_str(s, "%Y-%m-%d").expect("valid static date")
}

#[macro_export]
macro_rules! ensure {
    ($cond:expr, $msg:expr) => {
        if !$cond {
            return Err($msg.to_owned());
        }
    };
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().collect();
    let context = if args.len() >= 3 && args[1] == "--context" {
        args[2].as_str()
    } else if args.len() == 2 && !args[1].starts_with('-') {
        args[1].as_str()
    } else {
        "all"
    };

    let rules = match context {
        "ordering" => ordering::run_rules(),
        "billing" => billing::run_rules(),
        "shipping" => shipping::run_rules(),
        "notifications" => notifications::run_rules(),
        "all" => {
            let mut all = Vec::new();
            all.extend(ordering::run_rules());
            all.extend(billing::run_rules());
            all.extend(shipping::run_rules());
            all.extend(notifications::run_rules());
            all
        }
        other => {
            eprintln!(
                "unknown context '{other}' (expected ordering|billing|shipping|notifications|all)"
            );
            return ExitCode::FAILURE;
        }
    };

    let passed = rules.iter().filter(|r| r.status == "passed").count();
    let failed = rules.len() - passed;
    let cases_executed: usize = rules.iter().map(|r| r.cases_executed).sum();
    let cases_passed: usize = rules.iter().map(|r| r.cases_passed).sum();
    let cases_failed: usize = rules.iter().map(|r| r.cases_failed).sum();
    let report = ExecutionReport {
        context: context.to_owned(),
        passed,
        failed,
        cases_executed,
        cases_passed,
        cases_failed,
        status: if failed == 0 && cases_failed == 0 && cases_executed > 0 {
            "passed"
        } else {
            "failed"
        },
        rules,
    };

    println!(
        "{}",
        serde_json::to_string_pretty(&report).expect("serialize execution report")
    );
    if report.status == "passed" {
        ExitCode::SUCCESS
    } else {
        for r in &report.rules {
            for c in &r.cases {
                if c.status != "passed" {
                    let reason = c.error.as_deref().unwrap_or("unknown failure");
                    eprintln!("{} failed: {}", c.id, reason);
                }
            }
        }
        ExitCode::FAILURE
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn br_ord_016_case_row_hash_rejects_23_79_mutated_to_99_99() {
        let rules = ordering::run_rules();
        let rule16 = rules
            .iter()
            .find(|r| r.id == "BR-ORD-016")
            .expect("BR-ORD-016 present");
        let case1 = rule16
            .cases
            .iter()
            .find(|c| c.id == "BR-ORD-016#1")
            .expect("BR-ORD-016#1 present");
        assert_eq!(case1.status, "passed");
        assert!(case1.example_row.contains("`23.79`"));
        assert_eq!(
            case1.example_row_sha256,
            workflow::fingerprint::sha256_hex(&case1.example_row)
        );

        let mutated_kb_row = case1.example_row.replace("23.79", "99.99");
        let mutated_hash = workflow::fingerprint::sha256_hex(&mutated_kb_row);
        assert_ne!(case1.example_row, mutated_kb_row);
        assert_ne!(case1.example_row_sha256, mutated_hash);
    }
}
