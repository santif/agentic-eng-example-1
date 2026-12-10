use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Component, Path, PathBuf};
use std::process::Command;

use anyhow::{Context, Result, bail};
use chrono::Utc;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use walkdir::WalkDir;

use crate::config::WorkspacePaths;
use crate::frontmatter::FieldValue;
use crate::markdown;
use crate::okf::{self, KnowledgeDoc};

pub const RECEIPT_SCHEMA_VERSION: &str = "okf-attestation-receipt/0.3";
pub const DEFAULT_RECEIPTS_DIR: &str = "target/receipts";
pub const ATTESTER_ACTOR: &str = "process:specctl-attester";

#[derive(Debug, Clone)]
pub struct ExpectedRuleCase {
    pub case_id: String,
    pub canonical_row: String,
    pub row_sha256: String,
}

#[derive(Debug, Clone)]
pub struct ExpectedRuleCases {
    pub rule_id: String,
    pub rel_path: String,
    pub expected_cases: Vec<ExpectedRuleCase>,
}

#[derive(Debug, Clone)]
pub struct ComputationSpec {
    pub id: String,
    pub kind: String,
    pub rel_path: String,
    pub abs_path: PathBuf,
    pub subject_paths: Vec<String>,
    pub expected_rules: Vec<ExpectedRuleCases>,
    pub runtime_command: String,
    pub runtime_artifacts: Vec<String>,
    pub runtime_images_compose: bool,
    pub runtime_images: Vec<String>,
    pub expect_stdout_contains: Vec<String>,
    pub expect_json_fields: Vec<(String, String)>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AttestationReceipt {
    pub schema_version: String,
    pub computation_id: String,
    pub computation_kind: String,
    pub computation_doc: String,
    pub computation_doc_sha256: String,
    pub subject_hashes: BTreeMap<String, String>,
    pub runtime_artifacts: BTreeMap<String, String>,
    pub container_images: BTreeMap<String, String>,
    pub runtime_command: String,
    pub git_commit: String,
    pub git_dirty: bool,
    pub executed_at: String,
    pub exit_code: i32,
    pub stdout_sha256: String,
    pub stdout: String,
    pub verification_passed: bool,
}

#[derive(Debug, Clone, Default)]
pub struct AttestFilter {
    pub kind: Option<String>,
    pub id: Option<String>,
}

#[derive(Debug, Clone, Copy, Default)]
pub struct VerifyOptions {
    pub strict_commit: bool,
    pub stamp: bool,
    pub allow_dirty: bool,
}

#[derive(Debug, Deserialize)]
struct RuleExecutionReport {
    #[allow(dead_code)]
    context: Option<String>,
    passed: usize,
    failed: usize,
    cases_executed: usize,
    cases_passed: usize,
    cases_failed: usize,
    status: String,
    rules: Vec<RuleExecutionOutcome>,
}

#[derive(Debug, Deserialize)]
struct RuleExecutionOutcome {
    id: String,
    cases_executed: usize,
    cases_passed: usize,
    cases_failed: usize,
    status: String,
    cases: Vec<RuleCaseOutcome>,
}

#[derive(Debug, Deserialize)]
struct RuleCaseOutcome {
    id: String,
    example_row: Option<String>,
    example_row_sha256: Option<String>,
    status: String,
    error: Option<String>,
}

/// Discovers all `Attested Computation` documents in `kb/` matching `filter`.
pub fn load_computations(
    ws: &WorkspacePaths,
    filter: &AttestFilter,
) -> Result<Vec<ComputationSpec>> {
    let scan = okf::check_bundle(ws, &[])?;
    let mut doc_by_rel: BTreeMap<String, &KnowledgeDoc> = BTreeMap::new();
    for kd in &scan.knowledge_docs {
        let rel = kd
            .abs_path
            .strip_prefix(&ws.root)
            .unwrap_or(&kd.abs_path)
            .to_string_lossy()
            .replace('\\', "/");
        doc_by_rel.insert(rel, kd);
    }

    let mut specs = Vec::new();
    for kd in &scan.knowledge_docs {
        if kd.doc.get_scalar("type").map(|s| s.value.as_str()) != Some("Attested Computation") {
            continue;
        }
        let spec = parse_computation_doc(ws, kd, &doc_by_rel)?;
        if let Some(ref k) = filter.kind
            && &spec.kind != k
        {
            continue;
        }
        if let Some(ref want_id) = filter.id
            && &spec.id != want_id
        {
            continue;
        }
        specs.push(spec);
    }
    specs.sort_by(|a, b| a.id.cmp(&b.id));
    Ok(specs)
}

/// Returns `true` when `root` is inside a git repository with uncommitted tracked or untracked changes.
pub fn is_git_dirty(root: &Path) -> bool {
    let Ok(output) = Command::new("git")
        .args(["status", "--porcelain"])
        .current_dir(root)
        .output()
    else {
        return false;
    };
    if !output.status.success() {
        return false;
    }
    !String::from_utf8_lossy(&output.stdout).trim().is_empty()
}

/// Executes selected `Attested Computation` runtimes and emits deterministic OKF §10 receipts
/// outside `kb/` (under `receipts_dir`). Returns error messages for any failing computation.
pub fn run_computations(
    ws: &WorkspacePaths,
    filter: &AttestFilter,
    receipts_dir: &Path,
) -> Result<Vec<String>> {
    let specs = load_computations(ws, filter)?;
    if specs.is_empty() {
        bail!("no matching Attested Computation documents found in kb/");
    }
    fs::create_dir_all(receipts_dir).with_context(|| {
        format!(
            "failed to create receipts directory {}",
            receipts_dir.display()
        )
    })?;

    let git_commit = current_git_commit(&ws.root);
    let git_dirty = is_git_dirty(&ws.root);
    let mut errors = Vec::new();

    for spec in &specs {
        let doc_sha256 = sha256_kb_file(&spec.abs_path)?;
        let subject_hashes = hash_subjects(&ws.root, &spec.subject_paths)?;

        let output = Command::new("sh")
            .args(["-eu", "-c", &spec.runtime_command])
            .current_dir(&ws.root)
            .output()
            .with_context(|| {
                format!(
                    "failed to execute computation '{}' command: {}",
                    spec.id, spec.runtime_command
                )
            })?;

        let exit_code = output.status.code().unwrap_or(-1);
        let stdout = String::from_utf8_lossy(&output.stdout).into_owned();
        let stderr = String::from_utf8_lossy(&output.stderr).into_owned();
        let stdout_sha256 = sha256_bytes(stdout.as_bytes());

        let mut pred_errors = Vec::new();
        let runtime_artifacts = match hash_runtime_artifacts(&ws.root, &spec.runtime_artifacts) {
            Ok(map) => map,
            Err(err) => {
                pred_errors.push(format!("attest run '{}': {err:#}", spec.id));
                BTreeMap::new()
            }
        };
        let container_images = match resolve_container_images(
            &ws.root,
            spec.runtime_images_compose,
            &spec.runtime_images,
        ) {
            Ok(map) => map,
            Err(err) => {
                pred_errors.push(format!("attest run '{}': {err:#}", spec.id));
                BTreeMap::new()
            }
        };

        if exit_code != 0 {
            let mut detail_errors = Vec::new();
            if spec.kind == "rule" && serde_json::from_str::<RuleExecutionReport>(&stdout).is_ok() {
                let _ = evaluate_rule_example_cases(spec, &stdout, &mut detail_errors);
            }
            let err_text = stderr.trim();
            if !err_text.is_empty() {
                pred_errors.push(format!(
                    "computation '{}' exited with status {exit_code}: {err_text}",
                    spec.id
                ));
            } else if !detail_errors.is_empty() {
                pred_errors.push(format!(
                    "computation '{}' exited with status {exit_code}",
                    spec.id
                ));
            } else {
                let out_preview = stdout.trim();
                if out_preview.is_empty() {
                    pred_errors.push(format!(
                        "computation '{}' exited with status {exit_code} (no stderr/stdout output)",
                        spec.id
                    ));
                } else {
                    let truncated: String = out_preview.chars().take(400).collect();
                    pred_errors.push(format!(
                        "computation '{}' exited with status {exit_code}: {truncated}",
                        spec.id
                    ));
                }
            }
            pred_errors.extend(detail_errors);
        } else {
            evaluate_verification_predicates(spec, &stdout, &mut pred_errors);
            if spec.kind == "rule" {
                let _ = evaluate_rule_example_cases(spec, &stdout, &mut pred_errors);
            }
        }

        let verification_passed = pred_errors.is_empty();
        let receipt = AttestationReceipt {
            schema_version: RECEIPT_SCHEMA_VERSION.to_owned(),
            computation_id: spec.id.clone(),
            computation_kind: spec.kind.clone(),
            computation_doc: spec.rel_path.clone(),
            computation_doc_sha256: doc_sha256,
            subject_hashes,
            runtime_artifacts,
            container_images,
            runtime_command: spec.runtime_command.clone(),
            git_commit: git_commit.clone(),
            git_dirty,
            executed_at: Utc::now().format("%Y-%m-%dT%H:%M:%SZ").to_string(),
            exit_code,
            stdout_sha256,
            stdout,
            verification_passed,
        };

        let receipt_path = receipt_file_path(receipts_dir, &spec.id);
        fs::write(&receipt_path, serde_json::to_string_pretty(&receipt)?)
            .with_context(|| format!("failed to write receipt {}", receipt_path.display()))?;

        if verification_passed {
            println!(
                "  [ATTEST RUN OK] {} ({}) -> {}",
                spec.id,
                spec.kind,
                receipt_path.display()
            );
        } else {
            errors.extend(pred_errors);
        }
    }

    Ok(errors)
}

/// Deterministic, non-LLM attester: validates receipt schema, clean git tree, computation & subject
/// KB document SHA-256 bindings, runtime artifact & container image SHA-256 bindings, command
/// equality, output integrity, verification predicates, and (for `rule` computations) 1-to-1
/// coverage of every `# Examples` row currently in `kb/rules/*.md`.
///
/// When `opts.stamp == true` and all receipts verify:
/// - For `kind == "rule"`: stamps the computation doc AND each referenced Business Rule doc only if
///   100% of its `# Examples` rows executed and passed.
/// - For `kind != "rule"` (`scenario`, `race`, ...): stamps ONLY the computation document itself.
pub fn verify_receipts(
    ws: &WorkspacePaths,
    filter: &AttestFilter,
    receipts_dir: &Path,
    opts: VerifyOptions,
) -> Result<Vec<String>> {
    if opts.stamp && opts.allow_dirty {
        bail!("attest verify: --stamp cannot be combined with allow_dirty");
    }
    let specs = load_computations(ws, filter)?;
    if specs.is_empty() {
        bail!("no matching Attested Computation documents found in kb/");
    }

    let head_commit = current_git_commit(&ws.root);
    let mut errors = Vec::new();
    let mut verified_paths = BTreeSet::new();

    for spec in &specs {
        let receipt_path = receipt_file_path(receipts_dir, &spec.id);
        if !receipt_path.is_file() {
            errors.push(format!(
                "attest verify: missing receipt for '{}' at {}",
                spec.id,
                receipt_path.display()
            ));
            continue;
        }
        let raw = fs::read_to_string(&receipt_path)
            .with_context(|| format!("failed to read receipt {}", receipt_path.display()))?;
        let receipt: AttestationReceipt = match serde_json::from_str(&raw) {
            Ok(r) => r,
            Err(err) => {
                errors.push(format!(
                    "attest verify: invalid receipt JSON for '{}': {err}",
                    spec.id
                ));
                continue;
            }
        };

        let mut comp_errors = Vec::new();
        if receipt.schema_version != RECEIPT_SCHEMA_VERSION {
            comp_errors.push(format!(
                "attest verify: '{}' unexpected schema_version '{}'",
                spec.id, receipt.schema_version
            ));
        }
        if receipt.computation_id != spec.id {
            comp_errors.push(format!(
                "attest verify: receipt id '{}' does not match computation '{}'",
                receipt.computation_id, spec.id
            ));
        }
        if receipt.computation_kind != spec.kind {
            comp_errors.push(format!(
                "attest verify: '{}' kind mismatch (receipt='{}', doc='{}')",
                spec.id, receipt.computation_kind, spec.kind
            ));
        }
        if receipt.computation_doc != spec.rel_path {
            comp_errors.push(format!(
                "attest verify: '{}' doc path mismatch (receipt='{}', doc='{}')",
                spec.id, receipt.computation_doc, spec.rel_path
            ));
        }
        if receipt.runtime_command != spec.runtime_command {
            comp_errors.push(format!(
                "attest verify: '{}' runtime command changed since receipt was issued",
                spec.id
            ));
        }
        if receipt.exit_code != 0 || !receipt.verification_passed {
            comp_errors.push(format!(
                "attest verify: '{}' receipt recorded failed execution (exit_code={}, passed={})",
                spec.id, receipt.exit_code, receipt.verification_passed
            ));
        }
        if !opts.allow_dirty && receipt.git_dirty {
            comp_errors.push(format!(
                "attest verify: '{}' receipt was generated from a dirty working tree (git_dirty=true); commit changes and re-run attest run",
                spec.id
            ));
        }

        // Verify computation doc SHA-256 binding
        let current_doc_hash = sha256_kb_file(&spec.abs_path)?;
        if receipt.computation_doc_sha256 != current_doc_hash {
            comp_errors.push(format!(
                "attest verify: '{}' computation document {} was modified since receipt (stale hash)",
                spec.id, spec.rel_path
            ));
        }

        // Verify all subject KB document SHA-256 bindings
        let current_subjects = hash_subjects(&ws.root, &spec.subject_paths)?;
        compare_hash_maps(
            &spec.id,
            "subject",
            &receipt.subject_hashes,
            &current_subjects,
            &mut comp_errors,
        );

        // Verify runtime artifact SHA-256 bindings (executor binary/source, scripts, etc.)
        match hash_runtime_artifacts(&ws.root, &spec.runtime_artifacts) {
            Ok(current_artifacts) => {
                if current_artifacts.is_empty() {
                    comp_errors.push(format!(
                        "attest verify: '{}' declares no runtime artifacts to bind",
                        spec.id
                    ));
                } else {
                    compare_hash_maps(
                        &spec.id,
                        "runtime artifact",
                        &receipt.runtime_artifacts,
                        &current_artifacts,
                        &mut comp_errors,
                    );
                }
            }
            Err(err) => {
                comp_errors.push(format!(
                    "attest verify: '{}' runtime artifact check failed: {err:#}",
                    spec.id
                ));
            }
        }

        // Verify container image digest bindings (e2e scenarios & container-control races)
        if spec.runtime_images_compose || !spec.runtime_images.is_empty() {
            match resolve_container_images(
                &ws.root,
                spec.runtime_images_compose,
                &spec.runtime_images,
            ) {
                Ok(current_images) => {
                    if current_images.is_empty() {
                        comp_errors.push(format!(
                            "attest verify: '{}' resolved zero container images",
                            spec.id
                        ));
                    } else {
                        compare_hash_maps(
                            &spec.id,
                            "container image",
                            &receipt.container_images,
                            &current_images,
                            &mut comp_errors,
                        );
                    }
                }
                Err(err) => {
                    comp_errors.push(format!(
                        "attest verify: '{}' container image check failed: {err:#}",
                        spec.id
                    ));
                }
            }
        } else if !receipt.container_images.is_empty() {
            comp_errors.push(format!(
                "attest verify: '{}' receipt contains unexpected container image bindings",
                spec.id
            ));
        }

        // Verify stdout integrity, deterministic predicates, and per-row KB rule coverage
        let mut fully_verified_rule_paths = Vec::new();
        let computed_stdout_hash = sha256_bytes(receipt.stdout.as_bytes());
        if receipt.stdout_sha256 != computed_stdout_hash {
            comp_errors.push(format!(
                "attest verify: '{}' receipt stdout_sha256 tampered or corrupted",
                spec.id
            ));
        } else {
            evaluate_verification_predicates(spec, &receipt.stdout, &mut comp_errors);
            if spec.kind == "rule" {
                fully_verified_rule_paths =
                    evaluate_rule_example_cases(spec, &receipt.stdout, &mut comp_errors);
            }
        }

        if opts.strict_commit && receipt.git_commit != head_commit {
            comp_errors.push(format!(
                "attest verify: '{}' receipt git_commit '{}' != HEAD '{}'",
                spec.id, receipt.git_commit, head_commit
            ));
        }

        if comp_errors.is_empty() {
            verified_paths.insert(PathBuf::from(&spec.rel_path));
            if spec.kind == "rule" {
                for rule_rel in fully_verified_rule_paths {
                    verified_paths.insert(PathBuf::from(rule_rel));
                }
            }
        } else {
            errors.extend(comp_errors);
        }
    }

    if errors.is_empty() && opts.stamp && !verified_paths.is_empty() {
        let targets: Vec<PathBuf> = verified_paths.into_iter().collect();
        okf::stamp_targets_with_options(ws, ATTESTER_ACTOR, None, None, false, true, &targets)?;
    }

    Ok(errors)
}

fn compare_hash_maps(
    comp_id: &str,
    label: &str,
    recorded: &BTreeMap<String, String>,
    current: &BTreeMap<String, String>,
    errors: &mut Vec<String>,
) {
    if recorded == current {
        return;
    }
    for (key, cur_hash) in current {
        match recorded.get(key) {
            None => errors.push(format!(
                "attest verify: '{comp_id}' {label} '{key}' missing from receipt bindings"
            )),
            Some(rec_hash) if rec_hash != cur_hash => errors.push(format!(
                "attest verify: '{comp_id}' {label} '{key}' changed since receipt (recorded={rec_hash}, current={cur_hash})"
            )),
            _ => {}
        }
    }
    for rec_key in recorded.keys() {
        if !current.contains_key(rec_key) {
            errors.push(format!(
                "attest verify: '{comp_id}' receipt contains obsolete {label} '{rec_key}'"
            ));
        }
    }
}

/// Validates that a `rule` computation's JSON stdout executed and passed EVERY `# Examples` row
/// currently present in every Business Rule document referenced by `# Specification`.
/// Returns the relative paths of rules whose full row set executed and passed.
fn evaluate_rule_example_cases(
    spec: &ComputationSpec,
    stdout: &str,
    errors: &mut Vec<String>,
) -> Vec<String> {
    if spec.expected_rules.is_empty() {
        errors.push(format!(
            "attest: '{}' (kind=rule) references zero Business Rule documents in '# Specification'",
            spec.id
        ));
        return Vec::new();
    }

    let report: RuleExecutionReport = match serde_json::from_str(stdout) {
        Ok(r) => r,
        Err(err) => {
            errors.push(format!(
                "attest: '{}' rule executor stdout does not match structured per-case report schema: {err}",
                spec.id
            ));
            return Vec::new();
        }
    };

    if report.status != "passed" || report.failed != 0 || report.cases_failed != 0 {
        errors.push(format!(
            "attest: '{}' rule execution report indicates failure (status={}, failed={}, cases_failed={})",
            spec.id, report.status, report.failed, report.cases_failed
        ));
    }

    let mut actual_by_id: BTreeMap<&str, &RuleExecutionOutcome> = BTreeMap::new();
    let mut sum_cases_executed = 0usize;
    let mut sum_cases_passed = 0usize;
    let mut sum_cases_failed = 0usize;
    for r in &report.rules {
        if actual_by_id.insert(r.id.as_str(), r).is_some() {
            errors.push(format!(
                "attest: '{}' duplicate rule entry '{}' in execution report",
                spec.id, r.id
            ));
        }
        sum_cases_executed += r.cases_executed;
        sum_cases_passed += r.cases_passed;
        sum_cases_failed += r.cases_failed;
    }

    if report.passed + report.failed != report.rules.len() {
        errors.push(format!(
            "attest: '{}' rule count mismatch (passed={} + failed={} != rules.len()={})",
            spec.id,
            report.passed,
            report.failed,
            report.rules.len()
        ));
    }
    if report.cases_executed != sum_cases_executed
        || report.cases_passed != sum_cases_passed
        || report.cases_failed != sum_cases_failed
    {
        errors.push(format!(
            "attest: '{}' top-level case totals do not equal sum of executed rule cases",
            spec.id
        ));
    }

    let expected_rule_ids: BTreeSet<&str> = spec
        .expected_rules
        .iter()
        .map(|er| er.rule_id.as_str())
        .collect();
    for actual_id in actual_by_id.keys() {
        if !expected_rule_ids.contains(actual_id) {
            errors.push(format!(
                "attest: '{}' executed unexpected rule '{actual_id}' not listed in '# Specification'",
                spec.id
            ));
        }
    }

    let mut fully_verified_paths = Vec::new();
    for expected in &spec.expected_rules {
        if expected.expected_cases.is_empty() {
            errors.push(format!(
                "attest: '{}' Business Rule '{}' ({}) has zero '# Examples' rows in KB",
                spec.id, expected.rule_id, expected.rel_path
            ));
            continue;
        }
        let Some(actual) = actual_by_id.get(expected.rule_id.as_str()) else {
            errors.push(format!(
                "attest: '{}' missing rule '{}' in execution report",
                spec.id, expected.rule_id
            ));
            continue;
        };

        let mut rule_ok = true;
        if actual.status != "passed" || actual.cases_failed != 0 {
            errors.push(format!(
                "attest: '{}' rule '{}' did not pass (status={}, cases_failed={})",
                spec.id, expected.rule_id, actual.status, actual.cases_failed
            ));
            rule_ok = false;
        }
        if actual.cases.len() != actual.cases_executed {
            errors.push(format!(
                "attest: '{}' rule '{}' cases_executed ({}) != cases.len() ({})",
                spec.id,
                expected.rule_id,
                actual.cases_executed,
                actual.cases.len()
            ));
            rule_ok = false;
        }
        let counted_passed = actual.cases.iter().filter(|c| c.status == "passed").count();
        if counted_passed != actual.cases_passed || counted_passed != actual.cases.len() {
            errors.push(format!(
                "attest: '{}' rule '{}' cases_passed ({}) does not match all passed cases ({}/{})",
                spec.id,
                expected.rule_id,
                actual.cases_passed,
                counted_passed,
                actual.cases.len()
            ));
            rule_ok = false;
        }

        let mut actual_by_case_id: BTreeMap<String, &RuleCaseOutcome> = BTreeMap::new();
        for c in &actual.cases {
            if actual_by_case_id.insert(c.id.clone(), c).is_some() {
                errors.push(format!(
                    "attest: '{}' rule '{}' duplicate case ID '{}'",
                    spec.id, expected.rule_id, c.id
                ));
                rule_ok = false;
            }
            if c.status != "passed" {
                let reason = c
                    .error
                    .as_deref()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .unwrap_or("no failure reason reported");
                errors.push(format!(
                    "attest: '{}' case '{}' failed (status={}): {}",
                    spec.id, c.id, c.status, reason
                ));
                rule_ok = false;
            }
        }

        let actual_ids: BTreeSet<String> = actual_by_case_id.keys().cloned().collect();
        let expected_ids: BTreeSet<String> = expected
            .expected_cases
            .iter()
            .map(|ec| ec.case_id.clone())
            .collect();
        let missing: Vec<&String> = expected_ids.difference(&actual_ids).collect();
        let extra: Vec<&String> = actual_ids.difference(&expected_ids).collect();
        if !missing.is_empty() {
            errors.push(format!(
                "attest: '{}' rule '{}' missing KB # Examples case(s): {:?}",
                spec.id, expected.rule_id, missing
            ));
            rule_ok = false;
        }
        if !extra.is_empty() {
            errors.push(format!(
                "attest: '{}' rule '{}' contains extra case(s) not matching KB # Examples rows: {:?}",
                spec.id, expected.rule_id, extra
            ));
            rule_ok = false;
        }

        // Verify each case binds to the exact canonical KB # Examples row (and/or its SHA-256).
        for exp_case in &expected.expected_cases {
            let Some(act_case) = actual_by_case_id.get(&exp_case.case_id) else {
                continue;
            };
            if act_case.example_row.is_none() && act_case.example_row_sha256.is_none() {
                errors.push(format!(
                    "attest: '{}' case '{}' missing example_row / example_row_sha256 binding",
                    spec.id, exp_case.case_id
                ));
                rule_ok = false;
                continue;
            }
            let mut canonical_actual: Option<String> = None;
            if let Some(ref raw_row) = act_case.example_row {
                let canon = canonicalize_example_row(raw_row);
                if canon != exp_case.canonical_row {
                    errors.push(format!(
                        "attest: '{}' case '{}' example row mismatch (kb='{}', executor='{}')",
                        spec.id, exp_case.case_id, exp_case.canonical_row, canon
                    ));
                    rule_ok = false;
                }
                canonical_actual = Some(canon);
            }
            if let Some(ref reported_hash) = act_case.example_row_sha256 {
                if let Some(ref canon) = canonical_actual {
                    let computed = sha256_bytes(canon.as_bytes());
                    if &computed != reported_hash {
                        errors.push(format!(
                            "attest: '{}' case '{}' example_row_sha256 does not match its own example_row (computed={}, reported={})",
                            spec.id, exp_case.case_id, computed, reported_hash
                        ));
                        rule_ok = false;
                    }
                }
                if reported_hash != &exp_case.row_sha256 {
                    errors.push(format!(
                        "attest: '{}' case '{}' example_row_sha256 mismatch (kb={}, executor={})",
                        spec.id, exp_case.case_id, exp_case.row_sha256, reported_hash
                    ));
                    rule_ok = false;
                }
            }
        }

        if rule_ok {
            fully_verified_paths.push(expected.rel_path.clone());
        }
    }

    fully_verified_paths
}

/// Canonicalizes a Markdown `# Examples` table data row by trimming cell padding around `|`
/// while preserving inner cell contents verbatim.
pub fn canonicalize_example_row(row: &str) -> String {
    let trimmed = row.trim();
    let inner = trimmed
        .strip_prefix('|')
        .unwrap_or(trimmed)
        .strip_suffix('|')
        .unwrap_or(trimmed);
    let cells: Vec<&str> = inner.split('|').map(str::trim).collect();
    format!("| {} |", cells.join(" | "))
}

/// Extracts canonicalized Markdown table data rows in the `# Examples` section of a Business Rule document.
pub fn extract_example_table_rows(body: &str, body_start_line: usize) -> Vec<String> {
    let sections = markdown::extract_sections(body, body_start_line);
    let Some(ex_sec) = sections
        .iter()
        .find(|s| s.level == 1 && s.title == "Examples")
    else {
        return Vec::new();
    };

    let table_lines: Vec<&str> = ex_sec
        .content
        .lines()
        .map(str::trim)
        .filter(|l| l.starts_with('|') && l.ends_with('|'))
        .collect();

    let mut rows = Vec::new();
    let mut i = 0usize;
    while i < table_lines.len() {
        if i + 1 < table_lines.len() && is_markdown_table_separator(table_lines[i + 1]) {
            i += 2;
            while i < table_lines.len() {
                if i + 1 < table_lines.len() && is_markdown_table_separator(table_lines[i + 1]) {
                    break;
                }
                rows.push(canonicalize_example_row(table_lines[i]));
                i += 1;
            }
        } else {
            i += 1;
        }
    }
    rows
}

/// Counts Markdown table data rows in the `# Examples` section of a Business Rule document.
pub fn count_example_table_rows(body: &str, body_start_line: usize) -> usize {
    extract_example_table_rows(body, body_start_line).len()
}

fn is_markdown_table_separator(line: &str) -> bool {
    let trimmed = line.trim();
    if !(trimmed.starts_with('|') && trimmed.ends_with('|')) {
        return false;
    }
    let inner = &trimmed[1..trimmed.len() - 1];
    let mut has_dash = false;
    for ch in inner.chars() {
        match ch {
            '-' => has_dash = true,
            ':' | '|' | ' ' | '\t' => {}
            _ => return false,
        }
    }
    has_dash
}

fn parse_computation_doc(
    ws: &WorkspacePaths,
    kd: &KnowledgeDoc,
    doc_by_rel: &BTreeMap<String, &KnowledgeDoc>,
) -> Result<ComputationSpec> {
    let ext_prefix = &ws.profile.profile.extension_prefix;
    let id_key = format!("{ext_prefix}id");
    let kind_key = format!("{ext_prefix}computation-kind");

    let id = kd
        .doc
        .fields
        .iter()
        .find_map(|f| {
            if f.key == id_key
                && let FieldValue::Scalar(ref s) = f.value
            {
                return Some(s.value.clone());
            }
            None
        })
        .with_context(|| format!("{}: missing {id_key}", kd.rel_path))?;

    let kind = kd
        .doc
        .fields
        .iter()
        .find_map(|f| {
            if f.key == kind_key
                && let FieldValue::Scalar(ref s) = f.value
            {
                return Some(s.value.clone());
            }
            None
        })
        .with_context(|| format!("{}: missing {kind_key}", kd.rel_path))?;

    let sections = markdown::extract_sections(&kd.doc.body, kd.doc.body_start_line);

    // 1. Collect referenced KB documents under `# Specification`
    let spec_sec = sections
        .iter()
        .find(|s| s.level == 1 && s.title == "Specification")
        .with_context(|| format!("{}: missing '# Specification' section", kd.rel_path))?;
    let mut subject_set = BTreeSet::new();
    let doc_dir = kd.abs_path.parent().unwrap_or(&ws.root);
    for link in markdown::extract_links(&spec_sec.content, spec_sec.line) {
        let target_no_anchor = link.target.split('#').next().unwrap_or("");
        if target_no_anchor.is_empty()
            || target_no_anchor.starts_with("http://")
            || target_no_anchor.starts_with("https://")
            || !target_no_anchor.ends_with(".md")
        {
            continue;
        }
        let resolved = normalize_path(&doc_dir.join(target_no_anchor));
        if resolved.is_file() {
            let rel = resolved
                .strip_prefix(&ws.root)
                .unwrap_or(&resolved)
                .to_string_lossy()
                .replace('\\', "/");
            subject_set.insert(rel);
        }
    }

    // For `kind == "rule"`, derive expected `<RULE_ID>#<row>` case IDs directly from KB `# Examples`
    let mut expected_rules = Vec::new();
    if kind == "rule" {
        for subj_rel in &subject_set {
            if let Some(subj_kd) = doc_by_rel.get(subj_rel)
                && subj_kd.doc.get_scalar("type").map(|s| s.value.as_str()) == Some("Business Rule")
                && let Some(rule_id) = subj_kd.doc.fields.iter().find_map(|f| {
                    if f.key == id_key
                        && let FieldValue::Scalar(ref s) = f.value
                    {
                        return Some(s.value.clone());
                    }
                    None
                })
            {
                let rows =
                    extract_example_table_rows(&subj_kd.doc.body, subj_kd.doc.body_start_line);
                let expected_cases = rows
                    .into_iter()
                    .enumerate()
                    .map(|(idx, canonical_row)| {
                        let row_sha256 = sha256_bytes(canonical_row.as_bytes());
                        ExpectedRuleCase {
                            case_id: format!("{rule_id}#{}", idx + 1),
                            canonical_row,
                            row_sha256,
                        }
                    })
                    .collect();
                expected_rules.push(ExpectedRuleCases {
                    rule_id,
                    rel_path: subj_rel.clone(),
                    expected_cases,
                });
            }
        }
        expected_rules.sort_by(|a, b| a.rule_id.cmp(&b.rule_id));
    }

    // 2. Extract sanctioned command and runtime artifact / container image declarations under `# Runtime`
    let runtime_sec = sections
        .iter()
        .find(|s| s.level == 1 && s.title == "Runtime")
        .with_context(|| format!("{}: missing '# Runtime' section", kd.rel_path))?;
    let runtime_command = extract_runtime_command(&runtime_sec.content).with_context(|| {
        format!(
            "{}: '# Runtime' must contain a fenced command block or 'Command: `...`'",
            kd.rel_path
        )
    })?;
    let (runtime_artifacts, runtime_images_compose, runtime_images) =
        extract_runtime_bindings(&runtime_sec.content);

    // 3. Extract verification expectations under `# Verification`
    let verify_sec = sections
        .iter()
        .find(|s| s.level == 1 && s.title == "Verification")
        .with_context(|| format!("{}: missing '# Verification' section", kd.rel_path))?;
    let mut expect_stdout_contains = Vec::new();
    let mut expect_json_fields = Vec::new();
    for line in verify_sec.content.lines() {
        let trimmed = line.trim().trim_start_matches('-').trim();
        if let Some(rest) = trimmed.strip_prefix("Expect stdout contains:")
            && let Some(val) = extract_backticked(rest)
        {
            expect_stdout_contains.push(val);
        } else if let Some(rest) = trimmed.strip_prefix("Expect json field:")
            && let Some(pair) = extract_backticked(rest)
            && let Some((k, v)) = pair.split_once('=')
        {
            expect_json_fields.push((k.trim().to_owned(), v.trim().to_owned()));
        }
    }

    let kb_rel = kd
        .abs_path
        .strip_prefix(&ws.root)
        .unwrap_or(&kd.abs_path)
        .to_string_lossy()
        .replace('\\', "/");

    Ok(ComputationSpec {
        id,
        kind,
        rel_path: kb_rel,
        abs_path: kd.abs_path.clone(),
        subject_paths: subject_set.into_iter().collect(),
        expected_rules,
        runtime_command,
        runtime_artifacts,
        runtime_images_compose,
        runtime_images,
        expect_stdout_contains,
        expect_json_fields,
    })
}

fn extract_runtime_bindings(content: &str) -> (Vec<String>, bool, Vec<String>) {
    let mut artifacts = Vec::new();
    let mut images_compose = false;
    let mut images = Vec::new();
    let mut in_fence = false;
    for line in content.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with("```") {
            in_fence = !in_fence;
            continue;
        }
        if in_fence {
            continue;
        }
        let clean = trimmed.trim_start_matches('-').trim();
        if let Some(rest) = clean.strip_prefix("Runtime artifact:")
            && let Some(path) = extract_backticked(rest)
        {
            artifacts.push(path);
        } else if let Some(rest) = clean.strip_prefix("Runtime images:")
            && let Some(mode) = extract_backticked(rest)
        {
            if mode == "compose" {
                images_compose = true;
            } else {
                images.push(mode);
            }
        } else if let Some(rest) = clean.strip_prefix("Runtime image:")
            && let Some(img) = extract_backticked(rest)
        {
            images.push(img);
        }
    }
    artifacts.sort();
    artifacts.dedup();
    images.sort();
    images.dedup();
    (artifacts, images_compose, images)
}

fn extract_runtime_command(content: &str) -> Option<String> {
    let mut in_fence = false;
    let mut fenced_lines = Vec::new();
    for line in content.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with("```") {
            if !in_fence {
                in_fence = true;
                continue;
            } else {
                let cmd = fenced_lines.join("\n").trim().to_owned();
                if !cmd.is_empty() {
                    return Some(cmd);
                }
                in_fence = false;
                fenced_lines.clear();
                continue;
            }
        }
        if in_fence {
            fenced_lines.push(line);
        } else {
            let clean = trimmed.trim_start_matches('-').trim();
            if let Some(rest) = clean.strip_prefix("Command:")
                && let Some(cmd) = extract_backticked(rest)
            {
                return Some(cmd);
            }
        }
    }
    None
}

fn extract_backticked(s: &str) -> Option<String> {
    let (_, after_open) = s.split_once('`')?;
    let (inner, _) = after_open.split_once('`')?;
    let trimmed = inner.trim();
    if trimmed.is_empty() {
        None
    } else {
        Some(trimmed.to_owned())
    }
}

fn evaluate_verification_predicates(
    spec: &ComputationSpec,
    stdout: &str,
    errors: &mut Vec<String>,
) {
    for needle in &spec.expect_stdout_contains {
        if !stdout.contains(needle.as_str()) {
            errors.push(format!(
                "attest: '{}' stdout did not contain expected substring '{needle}'",
                spec.id
            ));
        }
    }
    if !spec.expect_json_fields.is_empty() {
        match serde_json::from_str::<serde_json::Value>(stdout) {
            Ok(json) => {
                for (key, expected) in &spec.expect_json_fields {
                    let actual = json.get(key).map(|v| match v {
                        serde_json::Value::String(s) => s.clone(),
                        other => other.to_string(),
                    });
                    if actual.as_deref() != Some(expected.as_str()) {
                        errors.push(format!(
                            "attest: '{}' JSON field '{key}' expected '{expected}', got {:?}",
                            spec.id, actual
                        ));
                    }
                }
            }
            Err(err) => {
                errors.push(format!(
                    "attest: '{}' stdout is not valid JSON for expected field assertions: {err}",
                    spec.id
                ));
            }
        }
    }
}

fn receipt_file_path(dir: &Path, id: &str) -> PathBuf {
    dir.join(format!("{}.receipt.json", id.to_ascii_lowercase()))
}

fn hash_subjects(root: &Path, subjects: &[String]) -> Result<BTreeMap<String, String>> {
    let mut map = BTreeMap::new();
    for rel in subjects {
        let abs = root.join(rel);
        map.insert(rel.clone(), sha256_kb_file(&abs)?);
    }
    Ok(map)
}

fn hash_runtime_artifacts(root: &Path, artifacts: &[String]) -> Result<BTreeMap<String, String>> {
    let mut map = BTreeMap::new();
    for rel in artifacts {
        let abs = root.join(rel);
        if abs.is_file() {
            let bytes = fs::read(&abs)
                .with_context(|| format!("failed to read runtime artifact {}", abs.display()))?;
            map.insert(rel.clone(), sha256_bytes(&bytes));
        } else if abs.is_dir() {
            map.insert(rel.clone(), sha256_directory(&abs)?);
        } else {
            bail!(
                "declared runtime artifact '{}' does not exist at {}",
                rel,
                abs.display()
            );
        }
    }
    Ok(map)
}

fn sha256_directory(dir: &Path) -> Result<String> {
    let mut files: Vec<PathBuf> = WalkDir::new(dir)
        .into_iter()
        .filter_map(|e| e.ok())
        .filter(|e| e.file_type().is_file())
        .map(|e| e.into_path())
        .collect();
    files.sort();
    let mut hasher = Sha256::new();
    for file in files {
        let rel = file
            .strip_prefix(dir)
            .unwrap_or(&file)
            .to_string_lossy()
            .replace('\\', "/");
        hasher.update(rel.as_bytes());
        hasher.update(b"\0");
        let bytes = fs::read(&file)
            .with_context(|| format!("failed to read directory entry {}", file.display()))?;
        hasher.update((bytes.len() as u64).to_be_bytes());
        hasher.update(&bytes);
        hasher.update(b"\n");
    }
    let digest = hasher.finalize();
    let mut out = String::with_capacity(digest.len() * 2);
    for b in digest {
        use std::fmt::Write;
        let _ = write!(&mut out, "{b:02x}");
    }
    Ok(out)
}

fn resolve_container_images(
    root: &Path,
    include_compose: bool,
    explicit_images: &[String],
) -> Result<BTreeMap<String, String>> {
    if !include_compose && explicit_images.is_empty() {
        return Ok(BTreeMap::new());
    }
    let mut image_names: BTreeSet<String> = explicit_images.iter().cloned().collect();
    if include_compose {
        let out = Command::new("docker")
            .args(["compose", "config", "--images"])
            .current_dir(root)
            .output()
            .context("failed to run 'docker compose config --images'")?;
        if !out.status.success() {
            bail!(
                "docker compose config --images failed: {}",
                String::from_utf8_lossy(&out.stderr).trim()
            );
        }
        for line in String::from_utf8_lossy(&out.stdout).lines() {
            let name = line.trim();
            if !name.is_empty() {
                image_names.insert(name.to_owned());
            }
        }
    }

    let mut digests = BTreeMap::new();
    for img in image_names {
        let out = Command::new("docker")
            .args(["image", "inspect", "--format", "{{.Id}}", &img])
            .current_dir(root)
            .output()
            .with_context(|| format!("failed to run 'docker image inspect {img}'"))?;
        if !out.status.success() {
            bail!(
                "container image '{img}' not found locally: {}",
                String::from_utf8_lossy(&out.stderr).trim()
            );
        }
        let id = String::from_utf8_lossy(&out.stdout).trim().to_owned();
        if id.is_empty() {
            bail!("container image '{img}' returned empty digest");
        }
        digests.insert(img, id);
    }
    Ok(digests)
}

fn sha256_kb_file(path: &Path) -> Result<String> {
    let bytes = fs::read(path).with_context(|| format!("failed to read {}", path.display()))?;
    if path.extension().and_then(|e| e.to_str()) == Some("md")
        && let Ok(text) = std::str::from_utf8(&bytes)
    {
        let canonical = strip_verified_frontmatter_field(text);
        return Ok(sha256_bytes(canonical.as_bytes()));
    }
    Ok(sha256_bytes(&bytes))
}

/// Strips only the top-level `verified:` metadata block from YAML frontmatter before hashing
/// so stamping `verified: { by: "process:specctl-attester", at: ... }` does not self-invalidate
/// the attestation receipt, while any edit to content or other frontmatter fields does.
fn strip_verified_frontmatter_field(text: &str) -> String {
    let Some(after_open) = text
        .strip_prefix("---\n")
        .or_else(|| text.strip_prefix("---\r\n"))
    else {
        return text.to_owned();
    };
    let mut out = String::with_capacity(text.len());
    out.push_str("---\n");
    let mut lines = after_open.split_inclusive('\n');
    let mut in_verified_block = false;
    let mut closed = false;
    for line in &mut lines {
        let trimmed = line.trim_end_matches(&['\r', '\n'][..]);
        if trimmed == "---" {
            out.push_str(line);
            closed = true;
            break;
        }
        if in_verified_block {
            if trimmed.starts_with(' ') || trimmed.starts_with('\t') || trimmed.is_empty() {
                continue;
            }
            in_verified_block = false;
        }
        if trimmed == "verified:" || trimmed.starts_with("verified:") {
            in_verified_block = true;
            continue;
        }
        out.push_str(line);
    }
    if !closed {
        return text.to_owned();
    }
    for rest in lines {
        out.push_str(rest);
    }
    out
}

fn sha256_bytes(bytes: &[u8]) -> String {
    let digest = Sha256::digest(bytes);
    let mut out = String::with_capacity(digest.len() * 2);
    for b in digest {
        use std::fmt::Write;
        let _ = write!(&mut out, "{b:02x}");
    }
    out
}

fn current_git_commit(root: &Path) -> String {
    Command::new("git")
        .args(["rev-parse", "HEAD"])
        .current_dir(root)
        .output()
        .ok()
        .filter(|o| o.status.success())
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_owned())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "none".to_owned())
}

fn normalize_path(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for comp in path.components() {
        match comp {
            Component::CurDir => {}
            Component::ParentDir => {
                out.pop();
            }
            other => out.push(other),
        }
    }
    out
}
