use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Component, Path, PathBuf};
use std::process::Command;

use anyhow::{Context, Result, bail};
use chrono::Utc;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::config::WorkspacePaths;
use crate::frontmatter::FieldValue;
use crate::markdown;
use crate::okf::{self, KnowledgeDoc};

pub const RECEIPT_SCHEMA_VERSION: &str = "okf-attestation-receipt/0.3";
pub const DEFAULT_RECEIPTS_DIR: &str = "target/receipts";
pub const ATTESTER_ACTOR: &str = "process:specctl-attester";

#[derive(Debug, Clone)]
pub struct ComputationSpec {
    pub id: String,
    pub kind: String,
    pub rel_path: String,
    pub abs_path: PathBuf,
    pub subject_paths: Vec<String>,
    pub runtime_command: String,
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
    pub runtime_command: String,
    pub git_commit: String,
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

/// Discovers all `Attested Computation` documents in `kb/` matching `filter`.
pub fn load_computations(
    ws: &WorkspacePaths,
    filter: &AttestFilter,
) -> Result<Vec<ComputationSpec>> {
    let scan = okf::check_bundle(ws, &[])?;
    let mut specs = Vec::new();
    for kd in &scan.knowledge_docs {
        if kd.doc.get_scalar("type").map(|s| s.value.as_str()) != Some("Attested Computation") {
            continue;
        }
        let spec = parse_computation_doc(ws, kd)?;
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
    let mut errors = Vec::new();

    for spec in &specs {
        let doc_sha256 = sha256_file(&spec.abs_path)?;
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
        if exit_code != 0 {
            pred_errors.push(format!(
                "computation '{}' exited with status {exit_code}: {}",
                spec.id,
                stderr.trim()
            ));
        } else {
            evaluate_verification_predicates(spec, &stdout, &mut pred_errors);
        }

        let verification_passed = pred_errors.is_empty();
        let receipt = AttestationReceipt {
            schema_version: RECEIPT_SCHEMA_VERSION.to_owned(),
            computation_id: spec.id.clone(),
            computation_kind: spec.kind.clone(),
            computation_doc: spec.rel_path.clone(),
            computation_doc_sha256: doc_sha256,
            subject_hashes,
            runtime_command: spec.runtime_command.clone(),
            git_commit: git_commit.clone(),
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

/// Deterministic, non-LLM attester: validates receipt schema, computation & subject KB file
/// SHA-256 bindings, command equality, output integrity, and verification predicates.
/// When `stamp == true` and all receipts verify, stamps `verified: { by: "process:specctl-attester", at: ... }`.
pub fn verify_receipts(
    ws: &WorkspacePaths,
    filter: &AttestFilter,
    receipts_dir: &Path,
    strict_commit: bool,
    stamp: bool,
) -> Result<Vec<String>> {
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

        // Verify computation doc SHA-256 binding
        let current_doc_hash = sha256_file(&spec.abs_path)?;
        if receipt.computation_doc_sha256 != current_doc_hash {
            comp_errors.push(format!(
                "attest verify: '{}' computation document {} was modified since receipt (stale hash)",
                spec.id, spec.rel_path
            ));
        }

        // Verify all subject KB document SHA-256 bindings
        let current_subjects = hash_subjects(&ws.root, &spec.subject_paths)?;
        if receipt.subject_hashes != current_subjects {
            for (path, cur_hash) in &current_subjects {
                match receipt.subject_hashes.get(path) {
                    None => comp_errors.push(format!(
                        "attest verify: '{}' subject {} missing from receipt bindings",
                        spec.id, path
                    )),
                    Some(rec_hash) if rec_hash != cur_hash => comp_errors.push(format!(
                        "attest verify: '{}' subject {} was modified since receipt (stale hash)",
                        spec.id, path
                    )),
                    _ => {}
                }
            }
            for rec_path in receipt.subject_hashes.keys() {
                if !current_subjects.contains_key(rec_path) {
                    comp_errors.push(format!(
                        "attest verify: '{}' receipt contains obsolete subject {}",
                        spec.id, rec_path
                    ));
                }
            }
        }

        // Verify stdout integrity and re-evaluate deterministic verification predicates
        let computed_stdout_hash = sha256_bytes(receipt.stdout.as_bytes());
        if receipt.stdout_sha256 != computed_stdout_hash {
            comp_errors.push(format!(
                "attest verify: '{}' receipt stdout_sha256 tampered or corrupted",
                spec.id
            ));
        } else {
            evaluate_verification_predicates(spec, &receipt.stdout, &mut comp_errors);
        }

        if strict_commit && receipt.git_commit != head_commit {
            comp_errors.push(format!(
                "attest verify: '{}' receipt git_commit '{}' != HEAD '{}'",
                spec.id, receipt.git_commit, head_commit
            ));
        }

        if comp_errors.is_empty() {
            verified_paths.insert(PathBuf::from(&spec.rel_path));
            for subj in &spec.subject_paths {
                verified_paths.insert(PathBuf::from(subj));
            }
        } else {
            errors.extend(comp_errors);
        }
    }

    if errors.is_empty() && stamp && !verified_paths.is_empty() {
        let targets: Vec<PathBuf> = verified_paths.into_iter().collect();
        okf::stamp_targets(ws, ATTESTER_ACTOR, None, None, false, &targets)?;
    }

    Ok(errors)
}

fn parse_computation_doc(ws: &WorkspacePaths, kd: &KnowledgeDoc) -> Result<ComputationSpec> {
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

    // 2. Extract sanctioned command under `# Runtime`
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
        runtime_command,
        expect_stdout_contains,
        expect_json_fields,
    })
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
        map.insert(rel.clone(), sha256_file(&abs)?);
    }
    Ok(map)
}

fn sha256_file(path: &Path) -> Result<String> {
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
