use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Component, Path, PathBuf};

use anyhow::Result;
use regex::Regex;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};
use walkdir::WalkDir;

use crate::config::WorkspacePaths;
use crate::gherkin;
use crate::trace;
use crate::web_common::normalize_lexical_path;

const PNG_MAGIC: &[u8; 8] = b"\x89PNG\r\n\x1a\n";

#[derive(Debug, Clone, Copy, Default)]
pub struct VerifyEvidenceOptions {
    pub check_tree: bool,
    pub allow_non_pass: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EvidenceDocument {
    pub schema_version: String,
    pub mode: String,
    #[serde(default)]
    pub portal: Option<String>,
    pub base_url: String,
    pub feature_file: String,
    pub feature_sha256: String,
    pub tree_sha256: String,
    pub started_at: String,
    pub finished_at: String,
    pub status: String,
    pub scenarios: Vec<EvidenceScenario>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EvidenceScenario {
    pub title: String,
    pub line: usize,
    #[serde(default)]
    pub rule: Option<String>,
    pub status: String,
    pub steps: Vec<EvidenceStep>,
    pub axe: EvidenceAxeSummary,
    #[serde(default)]
    pub console_errors: Vec<String>,
    #[serde(default)]
    pub page_errors: Vec<String>,
    #[serde(default)]
    pub unexpected_http_statuses: Vec<EvidenceUnexpectedHttp>,
    #[serde(default)]
    pub failed_requests: Vec<String>,
    #[serde(default)]
    pub dangling_requests: Vec<String>,
    #[serde(default)]
    pub network_trace: Vec<EvidenceNetworkEntry>,
    #[serde(default)]
    pub diagnostic: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EvidenceAxeSummary {
    pub ran: bool,
    pub serious_or_critical_violations: usize,
    pub total_violations: usize,
    #[serde(default)]
    pub violations: Vec<Value>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EvidenceUnexpectedHttp {
    pub method: String,
    pub url: String,
    pub status: u16,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EvidenceNetworkEntry {
    pub method: String,
    pub url: String,
    pub status: u16,
    #[serde(default)]
    pub request_headers: BTreeMap<String, String>,
    #[serde(default)]
    pub response_headers: BTreeMap<String, String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EvidenceStep {
    pub scope: String,
    pub keyword: String,
    pub phase: String,
    pub text: String,
    pub line: usize,
    pub status: String,
    #[serde(default)]
    pub actions: Vec<String>,
    #[serde(default)]
    pub assertions: Vec<EvidenceAssertion>,
    #[serde(default)]
    pub screenshots: Vec<String>,
    #[serde(default)]
    pub aria_snapshot: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EvidenceAssertion {
    pub kind: String,
    pub expected: Value,
    pub observed: Value,
    pub passed: bool,
}

pub fn sha256_hex(bytes: &[u8]) -> String {
    let digest = Sha256::digest(bytes);
    let mut out = String::with_capacity(64);
    for b in digest {
        out.push_str(&format!("{b:02x}"));
    }
    out
}

fn is_valid_sha256_hex(s: &str) -> bool {
    s.len() == 64
        && s.bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

fn is_valid_verdict_status(s: &str) -> bool {
    matches!(s, "PASS" | "FAIL" | "BLOCKED" | "INCONCLUSIVE")
}

fn is_valid_step_status(s: &str) -> bool {
    is_valid_verdict_status(s) || s == "SKIPPED"
}

fn is_sensitive_header_or_cookie_name(name: &str) -> bool {
    let lower = name.trim().to_ascii_lowercase();
    matches!(
        lower.as_str(),
        "cookie" | "set-cookie" | "authorization" | "proxy-authorization" | "x-csrf-token"
    ) || lower.ends_with("csrf-token")
}

fn is_sensitive_json_field_name(name: &str) -> bool {
    let lower = name.trim().to_ascii_lowercase();
    is_sensitive_header_or_cookie_name(&lower) || matches!(lower.as_str(), "csrf_token" | "csrf")
}

fn is_redacted_value(val: &str) -> bool {
    let trimmed = val.trim();
    trimmed.is_empty() || trimmed == "[REDACTED]" || trimmed.eq_ignore_ascii_case("%5BREDACTED%5D")
}

fn is_redacted_line_tail(val: &str) -> bool {
    let cleaned = val
        .trim()
        .trim_end_matches([',', '"', '\'', '`', ')'])
        .trim();
    is_redacted_value(cleaned)
}

fn is_valid_assertion_kind(kind: &str) -> bool {
    matches!(
        kind,
        "expectVisibleByRole"
            | "expectFocusedByRole"
            | "expectTextVisible"
            | "expectHidden"
            | "expectElementCount"
            | "expectOrderedTexts"
            | "expectPathname"
            | "expectInputValueByLabel"
            | "expectAxeClean"
    )
}

fn is_sensitive_query_param_name(name: &str) -> bool {
    let lower = name.trim().to_ascii_lowercase();
    matches!(
        lower.as_str(),
        "token"
            | "access_token"
            | "id_token"
            | "refresh_token"
            | "code"
            | "state"
            | "session_state"
            | "csrf"
            | "csrf_token"
            | "secret"
            | "password"
            | "session"
            | "session_id"
            | "api_key"
            | "apikey"
            | "sig"
            | "signature"
    )
}

fn should_skip_tree_hash_dir(path: &Path) -> bool {
    path.file_name()
        .and_then(|n| n.to_str())
        .is_some_and(|name| {
            matches!(
                name,
                ".git"
                    | "node_modules"
                    | "dist"
                    | "coverage"
                    | ".turbo"
                    | ".vite"
                    | "build"
                    | "target"
            )
        })
}

fn has_parent_traversal(rel: &str) -> bool {
    Path::new(rel).components().any(|c| {
        matches!(
            c,
            Component::ParentDir | Component::RootDir | Component::Prefix(_)
        )
    })
}

/// Computes a deterministic SHA-256 digest over `<contracts_root>` and `<web_root>` regular files
/// sorted by relative POSIX path (`<rel_posix>\0<raw_bytes>\0`).
pub fn compute_workspace_tree_sha256(ws: &WorkspacePaths) -> Result<String> {
    let mut candidate_roots = Vec::new();
    if let Some(c_dir) = ws.contracts_dir()
        && c_dir.is_dir()
    {
        candidate_roots.push(c_dir);
    }
    if let Some(w_dir) = ws.web_dir()
        && w_dir.is_dir()
    {
        candidate_roots.push(w_dir);
    }

    let mut files: Vec<(String, PathBuf)> = Vec::new();
    for dir in candidate_roots {
        for entry in WalkDir::new(&dir)
            .into_iter()
            .filter_entry(|e| !should_skip_tree_hash_dir(e.path()))
        {
            let entry = entry?;
            if !entry.file_type().is_file() {
                continue;
            }
            if entry.file_name().to_string_lossy() == ".DS_Store" {
                continue;
            }
            let full = entry.into_path();
            if let Ok(rel) = full.strip_prefix(&ws.root) {
                let rel_posix = rel.to_string_lossy().replace('\\', "/");
                files.push((rel_posix, full));
            }
        }
    }
    files.sort_by(|a, b| a.0.cmp(&b.0));
    files.dedup_by(|a, b| a.0 == b.0);

    let mut hasher = Sha256::new();
    for (rel_posix, full_path) in files {
        let bytes = fs::read(&full_path)?;
        hasher.update(rel_posix.as_bytes());
        hasher.update(b"\0");
        hasher.update(&bytes);
        hasher.update(b"\0");
    }
    let digest = hasher.finalize();
    let mut out = String::with_capacity(64);
    for b in digest {
        out.push_str(&format!("{b:02x}"));
    }
    Ok(out)
}

pub fn verify_evidence(
    ws: &WorkspacePaths,
    target_path: &Path,
    options: VerifyEvidenceOptions,
) -> Result<Vec<String>> {
    if !target_path.exists() {
        return Ok(vec![format!(
            "evidence verify: target path '{}' does not exist",
            target_path.display()
        )]);
    }

    let mut evidence_files = Vec::new();
    let mut scan_dirs = BTreeSet::new();

    if target_path.is_file() {
        evidence_files.push(target_path.to_path_buf());
        if let Some(p) = target_path.parent() {
            scan_dirs.insert(p.to_path_buf());
        }
    } else {
        scan_dirs.insert(target_path.to_path_buf());
        for entry in WalkDir::new(target_path).into_iter().filter_map(|e| e.ok()) {
            if entry.file_type().is_file() && entry.file_name() == "evidence.json" {
                let p = entry.into_path();
                if let Some(parent) = p.parent() {
                    scan_dirs.insert(parent.to_path_buf());
                }
                evidence_files.push(p);
            }
        }
        evidence_files.sort();
    }

    if evidence_files.is_empty() {
        return Ok(vec![format!(
            "evidence verify: no 'evidence.json' files found under '{}'",
            target_path.display()
        )]);
    }

    let expected_tree_sha = if options.check_tree {
        Some(compute_workspace_tree_sha256(ws)?)
    } else {
        None
    };

    let wire_snake_fields = trace::collect_contract_wire_snake_fields(ws)?;
    let gherkin_linter = gherkin::GherkinPurityLinter::new();

    let mut errors = Vec::new();
    for ev_file in &evidence_files {
        verify_single_evidence_file(
            ws,
            ev_file,
            expected_tree_sha.as_deref(),
            &gherkin_linter,
            &wire_snake_fields,
            options.allow_non_pass,
            &mut errors,
        )?;
    }

    // Secret-leak scan across all discovered evidence directories (`evidence.json`, `report.md`, `.har`, `.log`, `.txt`)
    scan_evidence_dirs_for_secrets(ws, &scan_dirs, &mut errors)?;

    Ok(errors)
}

fn rel_or_display(root: &Path, path: &Path) -> String {
    path.strip_prefix(root)
        .unwrap_or(path)
        .to_string_lossy()
        .replace('\\', "/")
}

#[allow(clippy::too_many_arguments)]
fn verify_single_evidence_file(
    ws: &WorkspacePaths,
    ev_file: &Path,
    expected_tree_sha: Option<&str>,
    gherkin_linter: &gherkin::GherkinPurityLinter,
    wire_snake_fields: &BTreeSet<String>,
    allow_non_pass: bool,
    errors: &mut Vec<String>,
) -> Result<()> {
    let ev_label = rel_or_display(&ws.root, ev_file);
    let ev_dir = ev_file.parent().unwrap_or(&ws.root);
    let raw = match fs::read_to_string(ev_file) {
        Ok(s) => s,
        Err(e) => {
            errors.push(format!("{ev_label}: failed to read evidence JSON: {e}"));
            return Ok(());
        }
    };

    let doc: EvidenceDocument = match serde_json::from_str(&raw) {
        Ok(d) => d,
        Err(e) => {
            errors.push(format!("{ev_label}: invalid evidence JSON schema: {e}"));
            return Ok(());
        }
    };

    if doc.schema_version != "1.0" {
        errors.push(format!(
            "{ev_label}: unsupported schema_version '{}' (expected '1.0')",
            doc.schema_version
        ));
    }

    if !matches!(doc.mode.as_str(), "portal-browser" | "cross-actor-journey") {
        errors.push(format!(
            "{ev_label}: invalid mode '{}' (expected 'portal-browser' or 'cross-actor-journey')",
            doc.mode
        ));
    }

    if doc.mode == "portal-browser" && doc.portal.as_deref().is_none_or(|p| p.trim().is_empty()) {
        errors.push(format!(
            "{ev_label}: mode 'portal-browser' requires a non-empty 'portal' slug"
        ));
    }

    if !(doc.base_url.starts_with("http://") || doc.base_url.starts_with("https://")) {
        errors.push(format!(
            "{ev_label}: 'base_url' ('{}') must be an http:// or https:// URL",
            doc.base_url
        ));
    }

    match (
        chrono::DateTime::parse_from_rfc3339(&doc.started_at),
        chrono::DateTime::parse_from_rfc3339(&doc.finished_at),
    ) {
        (Ok(started), Ok(finished))
            if doc.started_at.ends_with('Z') && doc.finished_at.ends_with('Z') =>
        {
            if finished < started {
                errors.push(format!(
                    "{ev_label}: 'finished_at' ('{}') must not precede 'started_at' ('{}')",
                    doc.finished_at, doc.started_at
                ));
            }
        }
        _ => {
            errors.push(format!(
                "{ev_label}: 'started_at' ('{}') and 'finished_at' ('{}') must be valid UTC RFC 3339 timestamps ending with 'Z'",
                doc.started_at, doc.finished_at
            ));
        }
    }

    if !is_valid_sha256_hex(&doc.feature_sha256) {
        errors.push(format!(
            "{ev_label}: 'feature_sha256' ('{}') must be a 64-character lowercase hex SHA-256 digest",
            doc.feature_sha256
        ));
    }

    if !is_valid_sha256_hex(&doc.tree_sha256) {
        errors.push(format!(
            "{ev_label}: 'tree_sha256' ('{}') must be a 64-character lowercase hex SHA-256 digest",
            doc.tree_sha256
        ));
    } else if let Some(exp_tree) = expected_tree_sha
        && doc.tree_sha256 != exp_tree
    {
        errors.push(format!(
            "{ev_label}: tree_sha256 mismatch: evidence records '{}', current workspace tree is '{exp_tree}'",
            doc.tree_sha256
        ));
    }

    if !is_valid_verdict_status(&doc.status) {
        errors.push(format!(
            "{ev_label}: invalid top-level status '{}' (expected PASS, FAIL, BLOCKED, or INCONCLUSIVE)",
            doc.status
        ));
    }

    if doc.scenarios.is_empty() {
        errors.push(format!(
            "{ev_label}: evidence must contain at least one scenario record"
        ));
    }

    // Resolve and hash `feature_file` against workspace root
    let clean_feature_rel = doc.feature_file.trim().replace('\\', "/");
    if clean_feature_rel.is_empty()
        || !clean_feature_rel.ends_with(".feature")
        || has_parent_traversal(&clean_feature_rel)
    {
        errors.push(format!(
            "{ev_label}: 'feature_file' ('{}') must be a safe relative '.feature' path inside workspace root",
            doc.feature_file
        ));
        return Ok(());
    }

    let web_rel_prefix = ws
        .web_dir()
        .and_then(|d| {
            d.strip_prefix(&ws.root)
                .ok()
                .map(|p| p.to_string_lossy().replace('\\', "/"))
        })
        .unwrap_or_else(|| "web".to_owned());
    let tests_rel_prefix = ws
        .tests_dir()
        .and_then(|d| {
            d.strip_prefix(&ws.root)
                .ok()
                .map(|p| p.to_string_lossy().replace('\\', "/"))
        })
        .unwrap_or_else(|| "tests".to_owned());

    if doc.mode == "portal-browser" {
        if let Some(portal_slug) = doc
            .portal
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            let expected_prefix = format!("{web_rel_prefix}/apps/{portal_slug}/src/features/");
            if !clean_feature_rel.starts_with(&expected_prefix) {
                errors.push(format!(
                    "{ev_label}: mode 'portal-browser' feature_file '{clean_feature_rel}' must reside under '{expected_prefix}'"
                ));
            }
        }
    } else if doc.mode == "cross-actor-journey" {
        let acc_prefix = format!("{tests_rel_prefix}/acceptance/features/");
        let web_apps_prefix = format!("{web_rel_prefix}/apps/");
        if !clean_feature_rel.starts_with(&acc_prefix)
            && !clean_feature_rel.starts_with(&web_apps_prefix)
        {
            errors.push(format!(
                "{ev_label}: mode 'cross-actor-journey' feature_file '{clean_feature_rel}' must reside under '{acc_prefix}' or '{web_apps_prefix}<portal>/src/features/'"
            ));
        }
    }

    let feature_disk_path = ws.root.join(&clean_feature_rel);
    let norm_root = normalize_lexical_path(&ws.root);
    let norm_feat = normalize_lexical_path(&feature_disk_path);
    if !norm_feat.starts_with(&norm_root) || !feature_disk_path.is_file() {
        errors.push(format!(
            "{ev_label}: referenced feature_file '{clean_feature_rel}' does not exist on disk"
        ));
        return Ok(());
    }

    let feature_bytes = fs::read(&feature_disk_path)?;
    let actual_feature_sha = sha256_hex(&feature_bytes);
    if doc.feature_sha256 != actual_feature_sha {
        errors.push(format!(
            "{ev_label}: feature_sha256 mismatch for '{clean_feature_rel}': evidence records '{}', disk has '{actual_feature_sha}'",
            doc.feature_sha256
        ));
    }

    let feature_text = String::from_utf8_lossy(&feature_bytes);
    let mut lint_errs = Vec::new();
    let _ = gherkin_linter.lint_feature(
        &feature_text,
        &clean_feature_rel,
        wire_snake_fields,
        &mut lint_errs,
    );
    for le in lint_errs {
        errors.push(format!("{ev_label}: {le}"));
    }
    let parsed_feature = match gherkin::parse_feature_source(&feature_text, &clean_feature_rel) {
        Ok(pf) => pf,
        Err(parse_errs) => {
            for pe in parse_errs {
                errors.push(format!(
                    "{ev_label}: referenced feature '{clean_feature_rel}' failed Gherkin parsing: {pe}"
                ));
            }
            return Ok(());
        }
    };

    // 1:1 Scenario & Expanded Step Coverage check
    if doc.scenarios.len() != parsed_feature.scenarios.len() {
        errors.push(format!(
            "{ev_label}: scenario count mismatch against '{clean_feature_rel}': evidence has {}, feature defines {}",
            doc.scenarios.len(),
            parsed_feature.scenarios.len()
        ));
    }

    for (idx, exp_scen) in parsed_feature.scenarios.iter().enumerate() {
        let Some(ev_scen) = doc.scenarios.get(idx) else {
            errors.push(format!(
                "{ev_label}: missing scenario #{} ('{}' at line {})",
                idx + 1,
                exp_scen.title,
                exp_scen.line
            ));
            continue;
        };

        if ev_scen.title != exp_scen.title
            || ev_scen.line != exp_scen.line
            || ev_scen.rule != exp_scen.rule
        {
            errors.push(format!(
                "{ev_label}: scenario #{} header mismatch: evidence has ('{}', line {}, rule {:?}), feature defines ('{}', line {}, rule {:?})",
                idx + 1,
                ev_scen.title,
                ev_scen.line,
                ev_scen.rule,
                exp_scen.title,
                exp_scen.line,
                exp_scen.rule
            ));
        }

        let mut expected_steps: Vec<(&str, &gherkin::ParsedStep)> = Vec::new();
        for st in &exp_scen.feature_background_steps {
            expected_steps.push(("feature-background", st));
        }
        for st in &exp_scen.rule_background_steps {
            expected_steps.push(("rule-background", st));
        }
        for st in &exp_scen.steps {
            expected_steps.push(("scenario", st));
        }

        if ev_scen.steps.len() != expected_steps.len() {
            errors.push(format!(
                "{ev_label}: scenario '{}' step count mismatch: evidence has {}, feature expands to {}",
                exp_scen.title,
                ev_scen.steps.len(),
                expected_steps.len()
            ));
        }

        for (s_idx, (exp_scope, exp_step)) in expected_steps.iter().enumerate() {
            let Some(ev_step) = ev_scen.steps.get(s_idx) else {
                errors.push(format!(
                    "{ev_label}: scenario '{}' missing step #{} ('{} {}' at line {})",
                    exp_scen.title,
                    s_idx + 1,
                    exp_step.keyword.as_str(),
                    exp_step.text,
                    exp_step.line
                ));
                continue;
            };
            if ev_step.scope != *exp_scope
                || ev_step.keyword != exp_step.keyword.as_str()
                || ev_step.phase != exp_step.phase.as_str()
                || ev_step.text != exp_step.text
                || ev_step.line != exp_step.line
            {
                errors.push(format!(
                    "{ev_label}: scenario '{}' step #{} mismatch: evidence has (scope='{}', '{} {}', phase='{}', line {}), feature defines (scope='{}', '{} {}', phase='{}', line {})",
                    exp_scen.title,
                    s_idx + 1,
                    ev_step.scope,
                    ev_step.keyword,
                    ev_step.text,
                    ev_step.phase,
                    ev_step.line,
                    exp_scope,
                    exp_step.keyword.as_str(),
                    exp_step.text,
                    exp_step.phase.as_str(),
                    exp_step.line
                ));
            }
        }
    }

    // Per-scenario status, anti-complacency, screenshot, axe, error, and network-header checks
    let mut all_scenarios_pass = !doc.scenarios.is_empty();
    for ev_scen in &doc.scenarios {
        if !is_valid_verdict_status(&ev_scen.status) {
            errors.push(format!(
                "{ev_label}: scenario '{}' has invalid status '{}'",
                ev_scen.title, ev_scen.status
            ));
        }
        if ev_scen.status != "PASS" {
            all_scenarios_pass = false;
            if !allow_non_pass {
                errors.push(format!(
                    "{ev_label}: scenario '{}' did not pass (status '{}')",
                    ev_scen.title, ev_scen.status
                ));
            }
        }

        let mut seen_non_pass_step = false;
        for (s_idx, step) in ev_scen.steps.iter().enumerate() {
            if !is_valid_step_status(&step.status) {
                errors.push(format!(
                    "{ev_label}: scenario '{}' step #{} has invalid status '{}'",
                    ev_scen.title,
                    s_idx + 1,
                    step.status
                ));
            }
            if step.status == "SKIPPED" && !seen_non_pass_step {
                errors.push(format!(
                    "{ev_label}: scenario '{}' step #{} ('{} {}') is marked SKIPPED without a preceding FAIL/BLOCKED/INCONCLUSIVE step",
                    ev_scen.title,
                    s_idx + 1,
                    step.keyword,
                    step.text
                ));
            }
            if matches!(step.status.as_str(), "FAIL" | "BLOCKED" | "INCONCLUSIVE") {
                seen_non_pass_step = true;
            }

            for (a_idx, assertion) in step.assertions.iter().enumerate() {
                if !is_valid_assertion_kind(assertion.kind.trim()) {
                    errors.push(format!(
                        "{ev_label}: scenario '{}' step #{} assertion #{} has unsupported kind '{}'",
                        ev_scen.title,
                        s_idx + 1,
                        a_idx + 1,
                        assertion.kind
                    ));
                }
            }

            if step.phase == "Then" && !step.actions.is_empty() {
                errors.push(format!(
                    "{ev_label}: scenario '{}' Then-phase step #{} ('{} {}') records forbidden browser/setup action(s) {:?} (Then steps must be strictly observational with empty 'actions')",
                    ev_scen.title,
                    s_idx + 1,
                    step.keyword,
                    step.text,
                    step.actions
                ));
            }

            let has_browser_ui_action = step.actions.iter().any(|a| {
                let t = a.trim();
                !t.is_empty()
                    && !t.starts_with("allowHttpStatus(")
                    && !t.starts_with("allowRequestFailure(")
            });
            if doc.mode == "portal-browser"
                && step.status == "PASS"
                && step.phase == "When"
                && !has_browser_ui_action
            {
                errors.push(format!(
                    "{ev_label}: scenario '{}' When-phase step #{} ('{} {}') is marked PASS without recording any browser UI action",
                    ev_scen.title,
                    s_idx + 1,
                    step.keyword,
                    step.text
                ));
            }

            // Anti-complacency rules whenever a step claims `status == "PASS"`
            if step.status == "PASS" && step.phase == "Then" {
                if step.assertions.is_empty() {
                    errors.push(format!(
                        "{ev_label}: scenario '{}' Then-phase step #{} ('{} {}') is marked PASS without any mechanical assertion (must be INCONCLUSIVE or record a passing assertion)",
                        ev_scen.title,
                        s_idx + 1,
                        step.keyword,
                        step.text
                    ));
                }
                for assertion in &step.assertions {
                    if !assertion.passed {
                        errors.push(format!(
                            "{ev_label}: scenario '{}' Then-phase step #{} ('{} {}') is marked PASS despite failed assertion '{}'",
                            ev_scen.title,
                            s_idx + 1,
                            step.keyword,
                            step.text,
                            assertion.kind
                        ));
                    }
                }

                if step.screenshots.is_empty() {
                    errors.push(format!(
                        "{ev_label}: scenario '{}' Then-phase step #{} ('{} {}') is marked PASS without a PNG screenshot",
                        ev_scen.title,
                        s_idx + 1,
                        step.keyword,
                        step.text
                    ));
                }
                for shot_rel in &step.screenshots {
                    let clean_shot = shot_rel.trim().replace('\\', "/");
                    if clean_shot.is_empty()
                        || !clean_shot.ends_with(".png")
                        || has_parent_traversal(&clean_shot)
                    {
                        errors.push(format!(
                            "{ev_label}: scenario '{}' step #{} screenshot '{}' must be a relative '.png' path inside the evidence directory",
                            ev_scen.title,
                            s_idx + 1,
                            shot_rel
                        ));
                        continue;
                    }
                    let shot_disk = ev_dir.join(&clean_shot);
                    match fs::read(&shot_disk) {
                        Err(_) => {
                            errors.push(format!(
                                "{ev_label}: scenario '{}' step #{} screenshot '{clean_shot}' does not exist on disk",
                                ev_scen.title,
                                s_idx + 1
                            ));
                        }
                        Ok(bytes) => {
                            if bytes.len() < PNG_MAGIC.len() || &bytes[..8] != PNG_MAGIC {
                                errors.push(format!(
                                    "{ev_label}: scenario '{}' step #{} screenshot '{clean_shot}' is not a valid PNG file",
                                    ev_scen.title,
                                    s_idx + 1
                                ));
                            }
                        }
                    }
                }

                if step
                    .aria_snapshot
                    .as_deref()
                    .is_none_or(|snap| snap.trim().is_empty())
                {
                    errors.push(format!(
                        "{ev_label}: scenario '{}' Then-phase step #{} ('{} {}') is marked PASS without a non-empty 'aria_snapshot'",
                        ev_scen.title,
                        s_idx + 1,
                        step.keyword,
                        step.text
                    ));
                }
            }

            if ev_scen.status == "PASS" && step.status != "PASS" {
                errors.push(format!(
                    "{ev_label}: scenario '{}' is marked PASS while step #{} has status '{}'",
                    ev_scen.title,
                    s_idx + 1,
                    step.status
                ));
            }
        }

        let computed_serious_or_critical = ev_scen
            .axe
            .violations
            .iter()
            .filter(|v| {
                matches!(
                    v.get("impact").and_then(Value::as_str),
                    Some("serious" | "critical")
                )
            })
            .count();
        if ev_scen.axe.total_violations != ev_scen.axe.violations.len() {
            errors.push(format!(
                "{ev_label}: scenario '{}' axe.total_violations ({}) does not match axe.violations length ({})",
                ev_scen.title,
                ev_scen.axe.total_violations,
                ev_scen.axe.violations.len()
            ));
        }
        if ev_scen.axe.serious_or_critical_violations != computed_serious_or_critical {
            errors.push(format!(
                "{ev_label}: scenario '{}' axe.serious_or_critical_violations ({}) does not match serious/critical entries in axe.violations ({})",
                ev_scen.title,
                ev_scen.axe.serious_or_critical_violations,
                computed_serious_or_critical
            ));
        }

        if ev_scen.status == "PASS" {
            if !ev_scen.axe.ran {
                errors.push(format!(
                    "{ev_label}: scenario '{}' is marked PASS without running real-browser axe accessibility checks",
                    ev_scen.title
                ));
            }
            if ev_scen.axe.serious_or_critical_violations > 0 || computed_serious_or_critical > 0 {
                errors.push(format!(
                    "{ev_label}: scenario '{}' is marked PASS despite {} serious/critical axe accessibility violation(s)",
                    ev_scen.title,
                    ev_scen
                        .axe
                        .serious_or_critical_violations
                        .max(computed_serious_or_critical)
                ));
            }
            if !ev_scen.console_errors.is_empty() {
                errors.push(format!(
                    "{ev_label}: scenario '{}' is marked PASS despite {} console.error message(s)",
                    ev_scen.title,
                    ev_scen.console_errors.len()
                ));
            }
            if !ev_scen.page_errors.is_empty() {
                errors.push(format!(
                    "{ev_label}: scenario '{}' is marked PASS despite {} uncaught pageerror exception(s)",
                    ev_scen.title,
                    ev_scen.page_errors.len()
                ));
            }
            if !ev_scen.unexpected_http_statuses.is_empty() {
                errors.push(format!(
                    "{ev_label}: scenario '{}' is marked PASS despite {} unexpected HTTP error response(s)",
                    ev_scen.title,
                    ev_scen.unexpected_http_statuses.len()
                ));
            }
            if !ev_scen.failed_requests.is_empty() {
                errors.push(format!(
                    "{ev_label}: scenario '{}' is marked PASS despite {} failed network request(s)",
                    ev_scen.title,
                    ev_scen.failed_requests.len()
                ));
            }
            if !ev_scen.dangling_requests.is_empty() {
                errors.push(format!(
                    "{ev_label}: scenario '{}' is marked PASS despite {} dangling in-flight network request(s)",
                    ev_scen.title,
                    ev_scen.dangling_requests.len()
                ));
            }
            if let Some(err_net) = ev_scen.network_trace.iter().find(|n| n.status >= 500) {
                errors.push(format!(
                    "{ev_label}: scenario '{}' is marked PASS despite HTTP {} on '{} {}' in network_trace",
                    ev_scen.title, err_net.status, err_net.method, err_net.url
                ));
            }

            let mut allowed_4xx_rules: Vec<(u16, Option<String>)> = Vec::new();
            for step in &ev_scen.steps {
                for act in &step.actions {
                    if let Some((allowed_code, url_pat)) = parse_allow_http_status_action(act) {
                        if !(100..500).contains(&allowed_code) {
                            errors.push(format!(
                                "{ev_label}: scenario '{}' records forbidden allowHttpStatus({}) action (HTTP >= 500 can never be allowlisted)",
                                ev_scen.title, allowed_code
                            ));
                        } else if matches!(step.phase.as_str(), "Given" | "When") {
                            allowed_4xx_rules.push((allowed_code, url_pat));
                        } else {
                            errors.push(format!(
                                "{ev_label}: scenario '{}' records allowHttpStatus({}) in {}-phase step (only Given or When may authorize expected 4xx responses)",
                                ev_scen.title, allowed_code, step.phase
                            ));
                        }
                    }
                }
            }

            for net in &ev_scen.network_trace {
                if (400..500).contains(&net.status) {
                    let is_backed = allowed_4xx_rules.iter().any(|(code, pat)| {
                        *code == net.status
                            && pat.as_deref().is_none_or(|sub| net.url.contains(sub))
                    });
                    if !is_backed {
                        errors.push(format!(
                            "{ev_label}: scenario '{}' is marked PASS despite unallowlisted HTTP {} on '{} {}' in network_trace (expected 4xx responses must be authorized via allowHttpStatus in Given or When)",
                            ev_scen.title, net.status, net.method, net.url
                        ));
                    }
                }
            }
        }

        for net in &ev_scen.network_trace {
            for (h_name, h_val) in net
                .request_headers
                .iter()
                .chain(net.response_headers.iter())
            {
                if is_sensitive_header_or_cookie_name(h_name) && !is_redacted_value(h_val) {
                    errors.push(format!(
                        "{ev_label}: scenario '{}' network_trace contains unredacted '{}' header",
                        ev_scen.title, h_name
                    ));
                }
            }
        }
    }

    if doc.status == "PASS" && !all_scenarios_pass {
        errors.push(format!(
            "{ev_label}: top-level status is PASS while one or more scenarios did not PASS"
        ));
    } else if doc.status != "PASS" && all_scenarios_pass {
        errors.push(format!(
            "{ev_label}: top-level status is '{}' even though every scenario is PASS",
            doc.status
        ));
    } else if doc.status != "PASS" && !allow_non_pass {
        errors.push(format!(
            "{ev_label}: top-level evidence status is '{}' (PASS required)",
            doc.status
        ));
    }

    Ok(())
}

fn strip_auth_scheme_prefix(val: &str) -> &str {
    val.strip_prefix("Bearer ")
        .or_else(|| val.strip_prefix("bearer "))
        .or_else(|| val.strip_prefix("Basic "))
        .or_else(|| val.strip_prefix("basic "))
        .unwrap_or(val)
}

fn record_secret_finding(
    seen_keys: &mut BTreeSet<String>,
    errors: &mut Vec<String>,
    key: String,
    message: String,
) {
    if seen_keys.insert(key) {
        errors.push(message);
    }
}

struct SecretScanner {
    jwt_re: Regex,
    plain_header_line_re: Regex,
    plain_auth_line_re: Regex,
    plain_url_query_secret_re: Regex,
    plain_form_leading_secret_re: Regex,
    raw_header_line_re: Regex,
    raw_auth_line_re: Regex,
    raw_url_query_secret_re: Regex,
    raw_form_leading_secret_re: Regex,
    json_kv_secret_re: Regex,
    plain_multipart_header_re: Regex,
    escaped_multipart_header_re: Regex,
}

impl SecretScanner {
    fn new() -> Self {
        Self {
            jwt_re: Regex::new(
                r"(?:e|\\u0065|%65)(?:y|\\u0079|%79)(?:J|\\u004[aA]|%4[aA])[A-Za-z0-9_-]{8,}(?:\.|%2[eE])[A-Za-z0-9_-]{8,}(?:\.|%2[eE])[A-Za-z0-9_-]{8,}",
            )
            .expect("valid jwt regex"),
            plain_header_line_re: Regex::new(
                r#"(?im)(?:^|[^A-Za-z0-9_-])(cookie|set-cookie|x-csrf-token)\s*:\s*([^\r\n]+)"#,
            )
            .expect("valid plain header line regex"),
            plain_auth_line_re: Regex::new(
                r#"(?im)(?:^|[^A-Za-z0-9_-])(authorization|proxy-authorization)\s*:\s*(?:bearer|basic)\s+([^\s"',;}\r\n]+)"#,
            )
            .expect("valid plain auth line regex"),
            plain_url_query_secret_re: Regex::new(
                r#"(?i)[?&](token|access_token|id_token|refresh_token|code|state|session_state|csrf|csrf_token|secret|password|session|session_id|api_key|apikey|sig|signature)=([^&#\s"',;})\r\n]+)"#,
            )
            .expect("valid plain url query secret regex"),
            plain_form_leading_secret_re: Regex::new(
                r#"(?im)(?:^|[\r\n])(?:(token|access_token|id_token|refresh_token|session_state|csrf|csrf_token|secret|password|session|session_id|api_key|apikey|sig|signature)=([^&#\s"',;})\r\n]+)|(code|state)=([^&#\s"',;})\r\n]+)&)"#,
            )
            .expect("valid plain form leading secret regex"),
            raw_header_line_re: Regex::new(
                r#"(?im)(?:^|[^A-Za-z0-9_-]|\\[rnt])(cookie|set-cookie|x-csrf-token)\s*:\s*((?:[^\\\r\n"]|\\[^rnt"])+)"#,
            )
            .expect("valid raw header line regex"),
            raw_auth_line_re: Regex::new(
                r#"(?im)(?:^|[^A-Za-z0-9_-]|\\[rnt])(authorization|proxy-authorization)\s*:\s*(?:bearer|basic)\s+((?:[^\\\s"',;}\r\n]|\\[^rnt"\\])+)"#,
            )
            .expect("valid raw auth line regex"),
            raw_url_query_secret_re: Regex::new(
                r#"(?i)[?&](token|access_token|id_token|refresh_token|code|state|session_state|csrf|csrf_token|secret|password|session|session_id|api_key|apikey|sig|signature)=((?:[^&#\\\s"',;})\r\n]|\\[^rnt"\\])+)"#,
            )
            .expect("valid raw url query secret regex"),
            raw_form_leading_secret_re: Regex::new(
                r#"(?im)(?:^|[\r\n"]|\\[rnt"])(?:(token|access_token|id_token|refresh_token|session_state|csrf|csrf_token|secret|password|session|session_id|api_key|apikey|sig|signature)=((?:[^&#\\\s"',;})\r\n]|\\[^rnt"\\])+)|(code|state)=((?:[^&#\\\s"',;})\r\n]|\\[^rnt"\\])+)&)"#,
            )
            .expect("valid raw form leading secret regex"),
            json_kv_secret_re: Regex::new(
                r#"(?i)\\?"(cookie|set-cookie|authorization|proxy-authorization|x-csrf-token|csrf_token|csrf)\\?"\s*:\s*\\?"((?:[^\\"]|\\[^"\\])+)\\?""#,
            )
            .expect("valid json kv secret regex"),
            plain_multipart_header_re: Regex::new(
                r#"(?im)content-disposition\s*:\s*form-data\s*;[^\r\n]*?\bname\s*=\s*\\?["']?(access_token|id_token|refresh_token|token|session_state|session_id|session|x-csrf-token|csrf_token|csrf|proxy-authorization|authorization|api_key|apikey|signature|sig|password|secret|cookie|code|state)(?:\\?["']|[;\s\r\n])[^\r\n]*\r?\n(?:[A-Za-z0-9_-]+\s*:[^\r\n]*\r?\n)*\r?\n"#,
            )
            .expect("valid plain multipart header regex"),
            escaped_multipart_header_re: Regex::new(
                r#"(?i)content-disposition\s*:\s*form-data\s*;(?:[^\\\r\n]|\\["'])*?\bname\s*=\s*(?:\\"|["'])?(access_token|id_token|refresh_token|token|session_state|session_id|session|x-csrf-token|csrf_token|csrf|proxy-authorization|authorization|api_key|apikey|signature|sig|password|secret|cookie|code|state)(?:\\"|["';\s]|\\r|\\n)(?:[^\\\r\n]|\\["'])*(?:\\r\\n|\\n)(?:[A-Za-z0-9_-]+\s*:(?:[^\\\r\n]|\\["'])*(?:\\r\\n|\\n))*(?:\\r\\n|\\n)"#,
            )
            .expect("valid escaped multipart header regex"),
        }
    }

    fn scan_multipart_parts(
        &self,
        text: &str,
        label: &str,
        seen_keys: &mut BTreeSet<String>,
        errors: &mut Vec<String>,
    ) {
        for cap in self.plain_multipart_header_re.captures_iter(text) {
            let Some(whole) = cap.get(0) else {
                continue;
            };
            let field_name = &cap[1];
            let tail = &text[whole.end()..];
            let mut has_unredacted_line = false;
            for line in tail.lines() {
                let trimmed = line.trim();
                if trimmed.starts_with("--") {
                    break;
                }
                if trimmed.is_empty() {
                    continue;
                }
                let cleaned = strip_auth_scheme_prefix(trimmed);
                if !is_redacted_value(cleaned) {
                    has_unredacted_line = true;
                    break;
                }
            }
            if has_unredacted_line {
                record_secret_finding(
                    seen_keys,
                    errors,
                    format!("multipart:{}", field_name.to_ascii_lowercase()),
                    format!(
                        "{label}: unredacted '{field_name}' multipart form-data field detected in evidence artifact"
                    ),
                );
            }
        }

        for cap in self.escaped_multipart_header_re.captures_iter(text) {
            let Some(whole) = cap.get(0) else {
                continue;
            };
            let field_name = &cap[1];
            let tail = &text[whole.end()..];
            let end_quote = tail.find('"').unwrap_or(tail.len());
            let bounded = &tail[..end_quote];
            let normalized = bounded.replace("\\r\\n", "\n").replace("\\n", "\n");
            let mut has_unredacted_line = false;
            for line in normalized.lines() {
                let trimmed = line.trim().trim_end_matches('\\').trim();
                if trimmed.starts_with("--") {
                    break;
                }
                if trimmed.is_empty() {
                    continue;
                }
                let cleaned = strip_auth_scheme_prefix(trimmed);
                if !is_redacted_value(cleaned) {
                    has_unredacted_line = true;
                    break;
                }
            }
            if has_unredacted_line {
                record_secret_finding(
                    seen_keys,
                    errors,
                    format!("multipart:{}", field_name.to_ascii_lowercase()),
                    format!(
                        "{label}: unredacted '{field_name}' multipart form-data field detected in evidence artifact"
                    ),
                );
            }
        }
    }

    fn scan_decoded_text(
        &self,
        decoded: &str,
        label: &str,
        seen_keys: &mut BTreeSet<String>,
        errors: &mut Vec<String>,
    ) {
        if self.jwt_re.is_match(decoded) {
            record_secret_finding(
                seen_keys,
                errors,
                "jwt".to_owned(),
                format!("{label}: unredacted JWT token ('eyJ...') detected in evidence artifact"),
            );
        }

        for cap in self.plain_header_line_re.captures_iter(decoded) {
            if !is_redacted_line_tail(&cap[2]) {
                record_secret_finding(
                    seen_keys,
                    errors,
                    format!("header:{}", cap[1].to_ascii_lowercase()),
                    format!(
                        "{label}: unredacted '{}' header value detected in evidence artifact",
                        &cap[1]
                    ),
                );
            }
        }

        for cap in self.plain_url_query_secret_re.captures_iter(decoded) {
            if !is_redacted_value(&cap[2]) {
                record_secret_finding(
                    seen_keys,
                    errors,
                    format!("query:{}", cap[1].to_ascii_lowercase()),
                    format!(
                        "{label}: unredacted '{}' URL query parameter detected in evidence artifact",
                        &cap[1]
                    ),
                );
            }
        }

        for cap in self.plain_form_leading_secret_re.captures_iter(decoded) {
            let (k, v) = if let (Some(k1), Some(v1)) = (cap.get(1), cap.get(2)) {
                (k1.as_str(), v1.as_str())
            } else if let (Some(k2), Some(v2)) = (cap.get(3), cap.get(4)) {
                (k2.as_str(), v2.as_str())
            } else {
                continue;
            };
            if !is_redacted_value(v) {
                record_secret_finding(
                    seen_keys,
                    errors,
                    format!("query:{}", k.to_ascii_lowercase()),
                    format!(
                        "{label}: unredacted '{k}' URL/form parameter detected in evidence artifact"
                    ),
                );
            }
        }

        for cap in self.plain_auth_line_re.captures_iter(decoded) {
            if !is_redacted_value(&cap[2]) {
                record_secret_finding(
                    seen_keys,
                    errors,
                    format!("auth:{}", cap[1].to_ascii_lowercase()),
                    format!(
                        "{label}: unredacted '{}' credential detected in evidence artifact",
                        &cap[1]
                    ),
                );
            }
        }

        for cap in self.json_kv_secret_re.captures_iter(decoded) {
            let cleaned = strip_auth_scheme_prefix(&cap[2]);
            if !is_redacted_value(cleaned) {
                record_secret_finding(
                    seen_keys,
                    errors,
                    format!("field:{}", cap[1].to_ascii_lowercase()),
                    format!(
                        "{label}: unredacted '{}' field detected in JSON/HAR evidence artifact",
                        &cap[1]
                    ),
                );
            }
        }

        self.scan_multipart_parts(decoded, label, seen_keys, errors);
    }

    fn scan_json_value(
        &self,
        val: &Value,
        label: &str,
        seen_keys: &mut BTreeSet<String>,
        errors: &mut Vec<String>,
    ) {
        match val {
            Value::Object(map) => {
                for (k, v) in map {
                    if is_sensitive_json_field_name(k) {
                        match v {
                            Value::String(s) => {
                                let cleaned = strip_auth_scheme_prefix(s);
                                if !is_redacted_value(cleaned) {
                                    record_secret_finding(
                                        seen_keys,
                                        errors,
                                        format!("field:{}", k.to_ascii_lowercase()),
                                        format!(
                                            "{label}: unredacted '{k}' field detected in JSON/HAR evidence artifact"
                                        ),
                                    );
                                }
                            }
                            Value::Array(items) => {
                                for item in items {
                                    if let Some(s) = item.as_str() {
                                        let cleaned = strip_auth_scheme_prefix(s);
                                        if !is_redacted_value(cleaned) {
                                            record_secret_finding(
                                                seen_keys,
                                                errors,
                                                format!("field:{}", k.to_ascii_lowercase()),
                                                format!(
                                                    "{label}: unredacted '{k}' field detected in JSON/HAR evidence artifact"
                                                ),
                                            );
                                        }
                                    }
                                }
                            }
                            _ => {}
                        }
                    }
                    self.scan_json_value(v, label, seen_keys, errors);
                }
            }
            Value::Array(items) => {
                for item in items {
                    self.scan_json_value(item, label, seen_keys, errors);
                }
            }
            Value::String(decoded) => {
                self.scan_decoded_text(decoded, label, seen_keys, errors);
            }
            _ => {}
        }
    }

    fn scan_raw_text(
        &self,
        text: &str,
        label: &str,
        seen_keys: &mut BTreeSet<String>,
        errors: &mut Vec<String>,
    ) {
        if self.jwt_re.is_match(text) {
            record_secret_finding(
                seen_keys,
                errors,
                "jwt".to_owned(),
                format!("{label}: unredacted JWT token ('eyJ...') detected in evidence artifact"),
            );
        }

        for cap in self.raw_header_line_re.captures_iter(text) {
            if !is_redacted_line_tail(&cap[2]) {
                record_secret_finding(
                    seen_keys,
                    errors,
                    format!("header:{}", cap[1].to_ascii_lowercase()),
                    format!(
                        "{label}: unredacted '{}' header value detected in evidence artifact",
                        &cap[1]
                    ),
                );
            }
        }

        for cap in self.raw_url_query_secret_re.captures_iter(text) {
            if !is_redacted_value(&cap[2]) {
                record_secret_finding(
                    seen_keys,
                    errors,
                    format!("query:{}", cap[1].to_ascii_lowercase()),
                    format!(
                        "{label}: unredacted '{}' URL query parameter detected in evidence artifact",
                        &cap[1]
                    ),
                );
            }
        }

        for cap in self.raw_form_leading_secret_re.captures_iter(text) {
            let (k, v) = if let (Some(k1), Some(v1)) = (cap.get(1), cap.get(2)) {
                (k1.as_str(), v1.as_str())
            } else if let (Some(k2), Some(v2)) = (cap.get(3), cap.get(4)) {
                (k2.as_str(), v2.as_str())
            } else {
                continue;
            };
            if !is_redacted_value(v) {
                record_secret_finding(
                    seen_keys,
                    errors,
                    format!("query:{}", k.to_ascii_lowercase()),
                    format!(
                        "{label}: unredacted '{k}' URL/form parameter detected in evidence artifact"
                    ),
                );
            }
        }

        for cap in self.raw_auth_line_re.captures_iter(text) {
            if !is_redacted_value(&cap[2]) {
                record_secret_finding(
                    seen_keys,
                    errors,
                    format!("auth:{}", cap[1].to_ascii_lowercase()),
                    format!(
                        "{label}: unredacted '{}' credential detected in evidence artifact",
                        &cap[1]
                    ),
                );
            }
        }

        for cap in self.json_kv_secret_re.captures_iter(text) {
            let cleaned = strip_auth_scheme_prefix(&cap[2]);
            if !is_redacted_value(cleaned) {
                record_secret_finding(
                    seen_keys,
                    errors,
                    format!("field:{}", cap[1].to_ascii_lowercase()),
                    format!(
                        "{label}: unredacted '{}' field detected in JSON/HAR evidence artifact",
                        &cap[1]
                    ),
                );
            }
        }

        self.scan_multipart_parts(text, label, seen_keys, errors);
    }
}

fn scan_evidence_dirs_for_secrets(
    ws: &WorkspacePaths,
    scan_dirs: &BTreeSet<PathBuf>,
    errors: &mut Vec<String>,
) -> Result<()> {
    let scanner = SecretScanner::new();

    let mut visited_files = BTreeSet::new();
    for dir in scan_dirs {
        for entry in WalkDir::new(dir) {
            let entry = match entry {
                Ok(e) => e,
                Err(err) => {
                    errors.push(format!(
                        "evidence verify: failed to traverse entry under '{}': {err}",
                        rel_or_display(&ws.root, dir)
                    ));
                    continue;
                }
            };
            let ft = entry.file_type();
            if entry.path_is_symlink() || ft.is_symlink() {
                let label = rel_or_display(&ws.root, entry.path());
                if visited_files.insert(entry.path().to_path_buf()) {
                    errors.push(format!(
                        "{label}: symbolic links are forbidden inside evidence directories"
                    ));
                }
                continue;
            }
            if !ft.is_file() {
                continue;
            }
            let path = entry.into_path();
            if !visited_files.insert(path.clone()) {
                continue;
            }
            let label = rel_or_display(&ws.root, &path);
            let bytes = match fs::read(&path) {
                Ok(b) => b,
                Err(e) => {
                    let read_prefix = format!("{label}: failed to read evidence JSON:");
                    if !errors
                        .iter()
                        .any(|existing| existing.starts_with(&read_prefix))
                    {
                        errors.push(format!(
                            "{label}: failed to read evidence artifact bytes: {e}"
                        ));
                    }
                    continue;
                }
            };

            let ext = path
                .extension()
                .and_then(|e| e.to_str())
                .unwrap_or("")
                .to_ascii_lowercase();
            let mut seen_keys = BTreeSet::new();

            if ext == "png" {
                if !bytes.starts_with(PNG_MAGIC) {
                    let file_name = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
                    let already_flagged_png = !file_name.is_empty()
                        && errors.iter().any(|existing| {
                            existing.contains(file_name)
                                && existing.contains("is not a valid PNG file")
                        });
                    if !already_flagged_png {
                        errors.push(format!(
                            "{label}: '.png' file in evidence directory is not a valid PNG file"
                        ));
                    }
                    let lossy = String::from_utf8_lossy(&bytes);
                    scanner.scan_raw_text(&lossy, &label, &mut seen_keys, errors);
                }
                continue;
            }

            if matches!(ext.as_str(), "json" | "har") {
                match std::str::from_utf8(&bytes) {
                    Ok(text) => {
                        match serde_json::from_str::<Value>(text) {
                            Ok(json_val) => {
                                if ext == "har" {
                                    scan_har_entries(&json_val, &label, &mut seen_keys, errors);
                                }
                                scanner.scan_json_value(&json_val, &label, &mut seen_keys, errors);
                            }
                            Err(e) => {
                                let invalid_prefix =
                                    format!("{label}: invalid evidence JSON schema:");
                                if !errors
                                    .iter()
                                    .any(|existing| existing.starts_with(&invalid_prefix))
                                {
                                    errors.push(format!(
                                        "{label}: malformed JSON in evidence artifact: {e}"
                                    ));
                                }
                            }
                        }
                        scanner.scan_raw_text(text, &label, &mut seen_keys, errors);
                    }
                    Err(utf8_err) => {
                        let read_prefix = format!("{label}: failed to read evidence JSON:");
                        if !errors
                            .iter()
                            .any(|existing| existing.starts_with(&read_prefix))
                        {
                            errors.push(format!(
                                "{label}: invalid UTF-8 in JSON/HAR evidence artifact: {utf8_err}"
                            ));
                        }
                        let lossy = String::from_utf8_lossy(&bytes);
                        scanner.scan_raw_text(&lossy, &label, &mut seen_keys, errors);
                    }
                }
                continue;
            }

            let lossy = String::from_utf8_lossy(&bytes);
            scanner.scan_raw_text(&lossy, &label, &mut seen_keys, errors);
        }
    }

    Ok(())
}

fn scan_har_entries(
    har_val: &Value,
    label: &str,
    seen_keys: &mut BTreeSet<String>,
    errors: &mut Vec<String>,
) {
    let Some(entries) = har_val
        .get("log")
        .and_then(|l| l.get("entries"))
        .and_then(Value::as_array)
    else {
        return;
    };

    for entry in entries {
        for side in ["request", "response"] {
            let Some(msg) = entry.get(side) else {
                continue;
            };
            if let Some(headers) = msg.get("headers").and_then(Value::as_array) {
                for h in headers {
                    let name = h.get("name").and_then(Value::as_str).unwrap_or("");
                    let val = h.get("value").and_then(Value::as_str).unwrap_or("");
                    let cleaned = strip_auth_scheme_prefix(val);
                    if is_sensitive_header_or_cookie_name(name) && !is_redacted_value(cleaned) {
                        record_secret_finding(
                            seen_keys,
                            errors,
                            format!("har:{side}:header:{}", name.to_ascii_lowercase()),
                            format!("{label}: unredacted HAR {side} header '{name}' detected"),
                        );
                    }
                }
            }
            if let Some(cookies) = msg.get("cookies").and_then(Value::as_array) {
                for c in cookies {
                    let cname = c.get("name").and_then(Value::as_str).unwrap_or("cookie");
                    let cval = c.get("value").and_then(Value::as_str).unwrap_or("");
                    if !is_redacted_value(cval) {
                        record_secret_finding(
                            seen_keys,
                            errors,
                            format!("har:{side}:cookie:{}", cname.to_ascii_lowercase()),
                            format!("{label}: unredacted HAR {side} cookie '{cname}' detected"),
                        );
                    }
                }
            }
            if let Some(query_items) = msg.get("queryString").and_then(Value::as_array) {
                for q in query_items {
                    let qname = q.get("name").and_then(Value::as_str).unwrap_or("");
                    let qval = q.get("value").and_then(Value::as_str).unwrap_or("");
                    if is_sensitive_query_param_name(qname) && !is_redacted_value(qval) {
                        record_secret_finding(
                            seen_keys,
                            errors,
                            format!("har:{side}:query:{}", qname.to_ascii_lowercase()),
                            format!(
                                "{label}: unredacted HAR {side} queryString parameter '{qname}' detected"
                            ),
                        );
                    }
                }
            }
            if let Some(post_data) = msg.get("postData") {
                if let Some(post_params) = post_data.get("params").and_then(Value::as_array) {
                    for p in post_params {
                        let pname = p.get("name").and_then(Value::as_str).unwrap_or("");
                        let pval = p.get("value").and_then(Value::as_str).unwrap_or("");
                        let cleaned = strip_auth_scheme_prefix(pval);
                        if (is_sensitive_query_param_name(pname)
                            || is_sensitive_json_field_name(pname))
                            && !is_redacted_value(cleaned)
                        {
                            record_secret_finding(
                                seen_keys,
                                errors,
                                format!("har:{side}:post_param:{}", pname.to_ascii_lowercase()),
                                format!(
                                    "{label}: unredacted HAR {side} postData parameter '{pname}' detected"
                                ),
                            );
                        }
                    }
                }
                if let Some(post_text) = post_data.get("text").and_then(Value::as_str) {
                    let mime = post_data
                        .get("mimeType")
                        .and_then(Value::as_str)
                        .unwrap_or("")
                        .to_ascii_lowercase();
                    let looks_form_encoded = mime.contains("application/x-www-form-urlencoded")
                        || (!post_text.trim_start().starts_with('{')
                            && !post_text.trim_start().starts_with('[')
                            && post_text.contains('=')
                            && !post_text.contains(' '));
                    if looks_form_encoded {
                        for pair in post_text.split('&') {
                            if let Some((raw_k, raw_v)) = pair.split_once('=') {
                                let k = raw_k.trim();
                                let cleaned = strip_auth_scheme_prefix(raw_v);
                                if (is_sensitive_query_param_name(k)
                                    || is_sensitive_json_field_name(k))
                                    && !is_redacted_value(cleaned)
                                {
                                    record_secret_finding(
                                        seen_keys,
                                        errors,
                                        format!("query:{}", k.to_ascii_lowercase()),
                                        format!(
                                            "{label}: unredacted HAR {side} postData.text parameter '{k}' detected"
                                        ),
                                    );
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}

fn parse_allow_http_status_action(action: &str) -> Option<(u16, Option<String>)> {
    let trimmed = action.trim();
    let inner = trimmed
        .strip_prefix("allowHttpStatus(")?
        .strip_suffix(')')?
        .trim();
    if let Some((code_part, rest)) = inner.split_once(',') {
        let code: u16 = code_part.trim().parse().ok()?;
        let pat_raw = rest.trim();
        let unquoted = pat_raw
            .strip_prefix('\'')
            .and_then(|s| s.strip_suffix('\''))
            .or_else(|| pat_raw.strip_prefix('"').and_then(|s| s.strip_suffix('"')))
            .unwrap_or(pat_raw)
            .to_owned();
        Some((code, Some(unquoted)))
    } else {
        let code: u16 = inner.parse().ok()?;
        Some((code, None))
    }
}
