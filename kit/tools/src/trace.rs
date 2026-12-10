use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};

use anyhow::Result;
use regex::Regex;
use serde::Serialize;
use serde_yaml_ng::Value as YamlValue;
use walkdir::WalkDir;

use crate::config::WorkspacePaths;
use crate::frontmatter::FieldValue;
use crate::markdown;
use crate::okf;

#[derive(Debug, Clone, Serialize)]
pub struct ContextTestParity {
    pub gleam_domain_tests: usize,
    pub rust_domain_tests: usize,
    pub missing_in_rust: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct SpecCoverage {
    pub contracts: Vec<String>,
    pub gleam_modules: Vec<String>,
    pub rust_modules: Vec<String>,
    pub e2e_tests: Vec<String>,
    pub race_tests: Vec<String>,
    pub acceptance_tests: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct TraceReport {
    pub defined_ids: usize,
    pub contract_files_scanned: usize,
    pub gleam_modules_scanned: usize,
    pub rust_modules_scanned: usize,
    pub e2e_files_scanned: usize,
    pub race_files_scanned: usize,
    pub acceptance_files_scanned: usize,
    pub domain_test_parity: BTreeMap<String, ContextTestParity>,
    pub coverage: BTreeMap<String, SpecCoverage>,
    #[serde(skip)]
    pub errors: Vec<String>,
}

struct DefinedIds {
    all: BTreeSet<String>,
    rules_and_ops: BTreeSet<String>,
}

/// Validates traceability across `contracts/`, `design/` (Gleam `@implements`), `services/` (Rust `@implements`),
/// `tests/` (`# Design:` in Hurl/features and `@race:` in race scripts), checks by-name Gleam/Rust domain
/// test parity, and writes `target/traceability.json`.
pub fn check_traceability(ws: &WorkspacePaths) -> Result<TraceReport> {
    let defined = collect_defined_kb_ids(ws)?;
    let mut errors = Vec::new();
    let mut coverage: BTreeMap<String, SpecCoverage> = defined
        .all
        .iter()
        .map(|id| {
            (
                id.clone(),
                SpecCoverage {
                    contracts: Vec::new(),
                    gleam_modules: Vec::new(),
                    rust_modules: Vec::new(),
                    e2e_tests: Vec::new(),
                    race_tests: Vec::new(),
                    acceptance_tests: Vec::new(),
                },
            )
        })
        .collect();

    let mut contract_files_scanned = 0usize;
    let mut gleam_modules_scanned = 0usize;
    let mut rust_modules_scanned = 0usize;
    let mut e2e_files_scanned = 0usize;
    let mut race_files_scanned = 0usize;
    let mut acceptance_files_scanned = 0usize;

    // 1. Scan contracts/ YAML specs for x-spec-use-case / use_case / x-spec-rules / x-spec-id
    if let Some(contracts_dir) = ws.contracts_dir()
        && contracts_dir.is_dir()
    {
        for path in collect_files_with_ext(&contracts_dir, "yaml") {
            contract_files_scanned += 1;
            let rel = rel_display(&ws.root, &path);
            let ids = scan_contract_yaml_ids(&path, &rel, &defined.all, &mut errors)?;
            for id in ids {
                if let Some(entry) = coverage.get_mut(&id) {
                    push_unique(&mut entry.contracts, &rel);
                }
            }
        }
    }

    // 2. Scan Gleam design source modules (design/src/**/*.gleam)
    let gleam_src_dir = ws.design_dir().map(|d| d.join("src"));
    let has_gleam_src = gleam_src_dir.as_ref().is_some_and(|d| d.is_dir());
    if let Some(dir) = &gleam_src_dir
        && dir.is_dir()
    {
        for path in collect_files_with_ext(dir, "gleam") {
            gleam_modules_scanned += 1;
            let rel = rel_display(&ws.root, &path);
            let declared =
                scan_tag_header(&path, &rel, "@implements", true, &defined.all, &mut errors)?;
            for id in declared {
                if let Some(entry) = coverage.get_mut(&id) {
                    push_unique(&mut entry.gleam_modules, &rel);
                }
            }
        }
    }

    // 3. Scan Rust service source & test modules (services/**/*.rs)
    let services_dir = ws.services_dir();
    let has_rust_services = services_dir.as_ref().is_some_and(|d| d.is_dir());
    if let Some(dir) = &services_dir
        && dir.is_dir()
    {
        for path in collect_files_with_ext(dir, "rs") {
            rust_modules_scanned += 1;
            let rel = rel_display(&ws.root, &path);
            let declared =
                scan_tag_header(&path, &rel, "@implements", true, &defined.all, &mut errors)?;
            for id in declared {
                if let Some(entry) = coverage.get_mut(&id) {
                    push_unique(&mut entry.rust_modules, &rel);
                }
            }
        }
    }

    // 4. Scan tests/ (Hurl `# Design:`, races `@race:`, acceptance `.feature` `# Design:`)
    if let Some(tests_dir) = ws.tests_dir()
        && tests_dir.is_dir()
    {
        let e2e_dir = tests_dir.join("e2e");
        if e2e_dir.is_dir() {
            for path in collect_files_with_ext(&e2e_dir, "hurl") {
                e2e_files_scanned += 1;
                let rel = rel_display(&ws.root, &path);
                let declared =
                    scan_tag_header(&path, &rel, "# Design:", true, &defined.all, &mut errors)?;
                for id in declared {
                    if let Some(entry) = coverage.get_mut(&id) {
                        push_unique(&mut entry.e2e_tests, &rel);
                    }
                }
            }
        }

        let races_dir = tests_dir.join("races");
        if races_dir.is_dir() {
            for path in collect_files_with_ext(&races_dir, "sh") {
                if path.file_name().and_then(|n| n.to_str()) == Some("run.sh") {
                    continue;
                }
                race_files_scanned += 1;
                let rel = rel_display(&ws.root, &path);
                let declared =
                    scan_tag_header(&path, &rel, "@race:", true, &defined.all, &mut errors)?;
                for id in declared {
                    if let Some(entry) = coverage.get_mut(&id) {
                        push_unique(&mut entry.race_tests, &rel);
                    }
                }
            }
        }

        let acc_dir = tests_dir.join("acceptance");
        if acc_dir.is_dir() {
            for path in collect_files_with_ext(&acc_dir, "feature") {
                acceptance_files_scanned += 1;
                let rel = rel_display(&ws.root, &path);
                let declared =
                    scan_tag_header(&path, &rel, "# Design:", false, &defined.all, &mut errors)?;
                for id in declared {
                    if let Some(entry) = coverage.get_mut(&id) {
                        push_unique(&mut entry.acceptance_tests, &rel);
                    }
                }
            }
        }
    }

    // 5. Ensure every Business Rule, Use Case, and Reaction defined in kb/ is implemented
    if has_gleam_src && gleam_modules_scanned > 0 {
        for id in &defined.rules_and_ops {
            let covered = coverage
                .get(id)
                .is_some_and(|c| !c.gleam_modules.is_empty());
            if !covered {
                errors.push(format!(
                    "trace: spec ID '{id}' is not referenced in @implements of any Gleam design module"
                ));
            }
        }
    }
    if has_rust_services && rust_modules_scanned > 0 {
        for id in &defined.rules_and_ops {
            let covered = coverage.get(id).is_some_and(|c| !c.rust_modules.is_empty());
            if !covered {
                errors.push(format!(
                    "trace: spec ID '{id}' is not referenced in @implements of any Rust service module"
                ));
            }
        }
    }

    // 6. Per-context by-name domain test parity (every Gleam `pub fn <name>_test(` has Rust `fn <name>(`)
    let mut domain_test_parity = BTreeMap::new();
    let gleam_test_dir = ws.design_dir().map(|d| d.join("test"));
    let rust_crates_dir = services_dir.as_ref().map(|d| d.join("crates"));

    if let (Some(g_test), Some(r_crates)) = (&gleam_test_dir, &rust_crates_dir)
        && g_test.is_dir()
        && r_crates.is_dir()
    {
        let gleam_test_re =
            Regex::new(r"(?m)^\s*pub\s+fn\s+([A-Za-z0-9_]+)_test\s*\(").expect("valid regex");
        let rust_test_re = Regex::new(
            r"(?s)#\[(?:tokio::)?test(?:\([^)]*\))?\]\s*(?:#\[[^\]]+\]\s*)*(?:async\s+)?fn\s+([A-Za-z0-9_]+)\s*\(",
        )
        .expect("valid regex");

        for ctx in ws.context_names() {
            let g_domain_dir = g_test.join(&ctx).join("domain");
            let r_domain_dir = r_crates.join(format!("{ctx}-domain"));

            let gleam_names = if g_domain_dir.is_dir() {
                collect_captured_names(&g_domain_dir, "gleam", &gleam_test_re)?
            } else {
                BTreeSet::new()
            };
            let rust_names = if r_domain_dir.is_dir() {
                collect_captured_names(&r_domain_dir, "rs", &rust_test_re)?
            } else {
                BTreeSet::new()
            };

            let missing_in_rust: Vec<String> =
                gleam_names.difference(&rust_names).cloned().collect();

            for missing in &missing_in_rust {
                errors.push(format!(
                    "trace: domain test parity gap for context '{ctx}': Gleam test '{missing}_test' has no matching Rust test 'fn {missing}' in services/crates/{ctx}-domain"
                ));
            }

            domain_test_parity.insert(
                ctx.clone(),
                ContextTestParity {
                    gleam_domain_tests: gleam_names.len(),
                    rust_domain_tests: rust_names.len(),
                    missing_in_rust,
                },
            );
        }
    }

    let report = TraceReport {
        defined_ids: defined.all.len(),
        contract_files_scanned,
        gleam_modules_scanned,
        rust_modules_scanned,
        e2e_files_scanned,
        race_files_scanned,
        acceptance_files_scanned,
        domain_test_parity,
        coverage,
        errors,
    };

    // Write deterministic traceability artifact under target/traceability.json
    let target_dir = ws.root.join("target");
    if fs::create_dir_all(&target_dir).is_ok()
        && let Ok(json) = serde_json::to_string_pretty(&report)
    {
        let _ = fs::write(target_dir.join("traceability.json"), json);
    }

    Ok(report)
}

fn push_unique(list: &mut Vec<String>, item: &str) {
    if !list.iter().any(|existing| existing == item) {
        list.push(item.to_owned());
    }
}

fn collect_defined_kb_ids(ws: &WorkspacePaths) -> Result<DefinedIds> {
    let scan = okf::check_bundle(ws, &[])?;
    let mut valid_codes = ws.context_codes();
    valid_codes.insert(ws.project.taxonomy.general_code.clone());

    let reaction_re = Regex::new(r"\b([A-Z]{2,5})-R[0-9]{3,}\b").expect("valid regex");
    let fr_re = Regex::new(r"\bFR-[A-Z]{2,5}-[0-9]{3,}\b").expect("valid regex");

    let mut all = BTreeSet::new();
    let mut rules_and_ops = BTreeSet::new();

    for kd in &scan.knowledge_docs {
        let Some(doc_type) = kd.doc.get_scalar("type").map(|s| s.value.as_str()) else {
            continue;
        };
        let spec_id = kd.doc.fields.iter().find_map(|f| {
            if f.key.ends_with("-id")
                && let FieldValue::Scalar(ref s) = f.value
            {
                return Some(s.value.clone());
            }
            None
        });
        if let Some(id) = spec_id {
            all.insert(id.clone());
            if matches!(doc_type, "Business Rule" | "Use Case") {
                rules_and_ops.insert(id);
            }
        }

        match doc_type {
            "Reaction Catalog" => {
                let sections = markdown::extract_sections(&kd.doc.body, kd.doc.body_start_line);
                for sec in sections.iter().filter(|s| s.level == 2) {
                    if let Some(cap) = reaction_re.captures(&sec.title)
                        && valid_codes.contains(&cap[1])
                    {
                        let rid = cap[0].to_owned();
                        all.insert(rid.clone());
                        rules_and_ops.insert(rid);
                    }
                }
            }
            "Requirement Set" => {
                for line in kd.doc.body.lines() {
                    let trimmed = line.trim();
                    if (trimmed.starts_with('|') || trimmed.starts_with("- "))
                        && let Some(m) = fr_re.find(trimmed)
                    {
                        all.insert(m.as_str().to_owned());
                    }
                }
            }
            _ => {}
        }
    }

    Ok(DefinedIds { all, rules_and_ops })
}

fn scan_contract_yaml_ids(
    path: &Path,
    rel: &str,
    known_ids: &BTreeSet<String>,
    errors: &mut Vec<String>,
) -> Result<Vec<String>> {
    let content = fs::read_to_string(path)?;
    let Ok(doc) = serde_yaml_ng::from_str::<YamlValue>(&content) else {
        return Ok(Vec::new());
    };
    let mut found = Vec::new();
    walk_yaml_for_spec_ids(&doc, rel, known_ids, &mut found, errors);
    Ok(found)
}

fn walk_yaml_for_spec_ids(
    val: &YamlValue,
    rel: &str,
    known_ids: &BTreeSet<String>,
    found: &mut Vec<String>,
    errors: &mut Vec<String>,
) {
    match val {
        YamlValue::Mapping(map) => {
            for (k, v) in map {
                let key = k.as_str().unwrap_or("");
                if matches!(key, "x-spec-use-case" | "use_case" | "x-spec-id") {
                    if let Some(id) = v.as_str() {
                        if known_ids.contains(id) {
                            found.push(id.to_owned());
                        } else {
                            errors.push(format!(
                                "trace: unknown spec ID '{id}' in contract {rel} ({key})"
                            ));
                        }
                    }
                } else if key == "x-spec-rules"
                    && let Some(seq) = v.as_sequence()
                {
                    for item in seq {
                        if let Some(id) = item.as_str() {
                            if known_ids.contains(id) {
                                found.push(id.to_owned());
                            } else {
                                errors.push(format!(
                                    "trace: unknown spec ID '{id}' in contract {rel} ({key})"
                                ));
                            }
                        }
                    }
                } else {
                    walk_yaml_for_spec_ids(v, rel, known_ids, found, errors);
                }
            }
        }
        YamlValue::Sequence(seq) => {
            for item in seq {
                walk_yaml_for_spec_ids(item, rel, known_ids, found, errors);
            }
        }
        _ => {}
    }
}

fn scan_tag_header(
    path: &Path,
    rel: &str,
    marker: &str,
    required: bool,
    known_ids: &BTreeSet<String>,
    errors: &mut Vec<String>,
) -> Result<Vec<String>> {
    let content = fs::read_to_string(path)?;
    let mut matching_lines = Vec::new();
    for line in content.lines().take(20) {
        if let Some((_, rest)) = line.split_once(marker) {
            matching_lines.push(rest);
        }
    }
    if matching_lines.is_empty() {
        if required {
            errors.push(format!("trace: missing {marker} header in {rel}"));
        }
        return Ok(Vec::new());
    }
    let declared: Vec<String> = matching_lines
        .into_iter()
        .flat_map(|rest| rest.split([',', ' ']))
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToOwned::to_owned)
        .collect();
    if declared.is_empty() {
        errors.push(format!("trace: empty {marker} header in {rel}"));
        return Ok(Vec::new());
    }
    let mut valid = Vec::new();
    for id in declared {
        if known_ids.contains(&id) {
            valid.push(id);
        } else {
            errors.push(format!(
                "trace: unknown spec ID '{id}' in {marker} header of {rel}"
            ));
        }
    }
    Ok(valid)
}

fn collect_files_with_ext(root: &Path, ext: &str) -> Vec<PathBuf> {
    let mut out: Vec<PathBuf> = WalkDir::new(root)
        .into_iter()
        .filter_map(|e| e.ok())
        .filter(|e| e.file_type().is_file())
        .map(|e| e.into_path())
        .filter(|p| p.extension().and_then(|e| e.to_str()) == Some(ext))
        .collect();
    out.sort();
    out
}

fn collect_captured_names(dir: &Path, ext: &str, re: &Regex) -> Result<BTreeSet<String>> {
    let mut names = BTreeSet::new();
    for path in collect_files_with_ext(dir, ext) {
        let content = fs::read_to_string(&path)?;
        for cap in re.captures_iter(&content) {
            names.insert(cap[1].to_owned());
        }
    }
    Ok(names)
}

fn rel_display(root: &Path, path: &Path) -> String {
    path.strip_prefix(root)
        .unwrap_or(path)
        .to_string_lossy()
        .replace('\\', "/")
}
