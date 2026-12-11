use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};

use anyhow::Result;
use regex::Regex;
use serde::Serialize;
use serde_yaml_ng::Value as YamlValue;
use walkdir::WalkDir;

use crate::attest;
use crate::config::WorkspacePaths;
use crate::frontmatter::FieldValue;
use crate::markdown;
use crate::okf;

#[derive(Debug, Clone, Serialize)]
pub struct ContextDomainCoverage {
    pub defined_rules: usize,
    pub covered_rules: usize,
    pub expected_example_rows: usize,
    pub rust_domain_tests: usize,
    pub uncovered_rules: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct SpecCoverage {
    pub contracts: Vec<String>,
    pub rust_modules: Vec<String>,
    pub rust_test_modules: Vec<String>,
    pub web_modules: Vec<String>,
    pub web_features: Vec<String>,
    pub e2e_tests: Vec<String>,
    pub race_tests: Vec<String>,
    pub acceptance_tests: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct TraceReport {
    pub defined_ids: usize,
    pub contract_files_scanned: usize,
    pub rust_modules_scanned: usize,
    pub web_modules_scanned: usize,
    pub web_feature_files_scanned: usize,
    pub e2e_files_scanned: usize,
    pub race_files_scanned: usize,
    pub acceptance_files_scanned: usize,
    pub domain_rule_coverage: BTreeMap<String, ContextDomainCoverage>,
    pub general_rule_coverage: ContextDomainCoverage,
    pub coverage: BTreeMap<String, SpecCoverage>,
    #[serde(skip)]
    pub errors: Vec<String>,
}

struct DefinedIds {
    all: BTreeSet<String>,
    rules_and_ops: BTreeSet<String>,
    rule_example_rows: BTreeMap<String, usize>,
}

/// Validates traceability across `contracts/`, `services/` (Rust `@implements`), and `tests/`
/// (`# Design:` in Hurl/features and `@race:` in race scripts), verifies per-context and general
/// Rust rule & `# Examples` unit-test coverage (ignoring comments and `#[ignore]`), and writes
/// `target/traceability.json`.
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
                    rust_modules: Vec::new(),
                    rust_test_modules: Vec::new(),
                    web_modules: Vec::new(),
                    web_features: Vec::new(),
                    e2e_tests: Vec::new(),
                    race_tests: Vec::new(),
                    acceptance_tests: Vec::new(),
                },
            )
        })
        .collect();

    let mut contract_files_scanned = 0usize;
    let mut rust_modules_scanned = 0usize;
    let mut web_modules_scanned = 0usize;
    let mut web_feature_files_scanned = 0usize;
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

    // 2. Scan Rust service source & test modules (services/**/*.rs)
    let services_dir = ws.services_dir();
    let mut declared_by_rel: BTreeMap<String, Vec<String>> = BTreeMap::new();
    let mut total_service_tests = 0usize;
    if let Some(dir) = &services_dir {
        if !dir.is_dir() {
            errors.push(format!(
                "trace: configured services_root '{}' does not exist",
                rel_display(&ws.root, dir)
            ));
        } else {
            for path in collect_files_with_ext(dir, "rs") {
                rust_modules_scanned += 1;
                let rel = rel_display(&ws.root, &path);
                let is_test_file = is_integration_test_rel(&rel);
                let declared =
                    scan_tag_header(&path, &rel, "@implements", true, &defined.all, &mut errors)?;
                for id in &declared {
                    if let Some(entry) = coverage.get_mut(id) {
                        if is_test_file {
                            push_unique(&mut entry.rust_test_modules, &rel);
                        } else {
                            push_unique(&mut entry.rust_modules, &rel);
                        }
                    }
                }
                total_service_tests += count_active_rust_tests_in_file(&path)?;
                declared_by_rel.insert(rel, declared);
            }
            if rust_modules_scanned == 0 {
                errors.push(format!(
                    "trace: configured services_root '{}' contains no Rust (.rs) modules",
                    rel_display(&ws.root, dir)
                ));
            }
        }
    }

    // 3. Scan tests/ (Hurl `# Design:`, races `@race:`, acceptance `.feature` `# Design:`)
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

    // 3b. Scan web/ (when web_root is configured: TypeScript `@implements` and Gherkin `# Design:`)
    if let Some(web_dir) = ws.web_dir() {
        if !web_dir.is_dir() {
            errors.push(format!(
                "trace: configured web_root '{}' does not exist",
                rel_display(&ws.root, &web_dir)
            ));
        } else {
            let mut web_ts_records: Vec<(PathBuf, bool, Vec<String>)> = Vec::new();
            for path in collect_web_files_with_exts(&web_dir, &["ts", "tsx"]) {
                let rel = rel_display(&ws.root, &path);
                if rel.ends_with(".d.ts") {
                    continue;
                }
                web_modules_scanned += 1;
                let is_test = is_web_test_file(&rel);
                let declared =
                    scan_tag_header(&path, &rel, "@implements", false, &defined.all, &mut errors)?;
                if !is_test {
                    for id in &declared {
                        if let Some(entry) = coverage.get_mut(id) {
                            push_unique(&mut entry.web_modules, &rel);
                        }
                    }
                }
                web_ts_records.push((path, is_test, declared));
            }

            let web_features = collect_web_files_with_exts(&web_dir, &["feature"]);
            for path in &web_features {
                web_feature_files_scanned += 1;
                let rel = rel_display(&ws.root, path);
                let declared =
                    scan_tag_header(path, &rel, "# Design:", true, &defined.all, &mut errors)?;
                for id in &declared {
                    if let Some(entry) = coverage.get_mut(id) {
                        push_unique(&mut entry.web_features, &rel);
                    }
                }

                let content = fs::read_to_string(path)?;
                let has_scenario = content.lines().any(|line| {
                    let trimmed = line.trim_start();
                    trimmed.starts_with("Scenario:")
                        || trimmed.starts_with("Scenario Outline:")
                        || trimmed.starts_with("Scenario Template:")
                });
                if !has_scenario {
                    errors.push(format!(
                        "trace: web feature {rel} defines no Scenario or Scenario Outline"
                    ));
                }

                let feature_dir = path.parent().unwrap_or(&web_dir);
                let dir_rel = rel_display(&ws.root, feature_dir);
                let has_test_in_slice = web_ts_records
                    .iter()
                    .any(|(p, is_test, _)| *is_test && p.starts_with(feature_dir));
                if !has_test_in_slice {
                    errors.push(format!(
                        "trace: web feature {rel} has no co-located test/steps file (*.steps.ts*, *.test.ts*, or *.spec.ts*) under {dir_rel}"
                    ));
                }

                let slice_impl_ids: BTreeSet<&str> = web_ts_records
                    .iter()
                    .filter(|(p, is_test, _)| !*is_test && p.starts_with(feature_dir))
                    .flat_map(|(_, _, ids)| ids.iter().map(String::as_str))
                    .collect();
                for id in &declared {
                    if !slice_impl_ids.contains(id.as_str()) {
                        errors.push(format!(
                            "trace: web feature {rel} declares '{id}' in # Design: without a matching @implements in any implementation module under {dir_rel}"
                        ));
                    }
                }
            }

            let apps_dir = web_dir.join("apps");
            if apps_dir.is_dir()
                && let Ok(entries) = fs::read_dir(&apps_dir)
            {
                let mut app_dirs: Vec<PathBuf> = entries
                    .filter_map(|e| e.ok())
                    .filter(|e| e.file_type().is_ok_and(|ft| ft.is_dir()))
                    .map(|e| e.path())
                    .collect();
                app_dirs.sort();
                for app_dir in app_dirs {
                    if app_dir.join("src").is_dir() {
                        let has_feature = web_features.iter().any(|f| f.starts_with(&app_dir));
                        if !has_feature {
                            errors.push(format!(
                                "trace: web portal '{}' defines src/ without any Gherkin .feature specifications",
                                rel_display(&ws.root, &app_dir)
                            ));
                        }
                    }
                }
            }
        }
    }

    // 4. Ensure every Business Rule, Use Case, and Reaction defined in kb/ is implemented in production src/
    if services_dir.is_some() {
        for id in &defined.rules_and_ops {
            let covered = coverage.get(id).is_some_and(|c| !c.rust_modules.is_empty());
            if !covered {
                errors.push(format!(
                    "trace: spec ID '{id}' is not referenced in @implements of any production Rust source module (src/)"
                ));
            }
        }
    }

    // 5. Per-context & general Rust domain rule coverage and # Examples unit-test floor
    let mut domain_rule_coverage = BTreeMap::new();
    let mut sum_context_example_rows = 0usize;

    if let Some(s_dir) = &services_dir {
        let r_crates = s_dir.join("crates");
        if s_dir.is_dir() && !r_crates.is_dir() {
            errors.push(format!(
                "trace: missing crates directory '{}'",
                rel_display(&ws.root, &r_crates)
            ));
        }

        for (ctx, ctx_spec) in &ws.project.contexts {
            let rule_prefix = format!("BR-{}-", ctx_spec.code);
            let ctx_rules: Vec<(&String, &usize)> = defined
                .rule_example_rows
                .iter()
                .filter(|(id, _)| id.starts_with(&rule_prefix))
                .collect();

            let r_domain_dir = r_crates.join(format!("{ctx}-domain"));
            let r_domain_src_prefix = format!("{}/src/", rel_display(&ws.root, &r_domain_dir));

            if s_dir.is_dir() && !r_domain_dir.is_dir() {
                errors.push(format!(
                    "trace: missing domain crate directory '{}'",
                    rel_display(&ws.root, &r_domain_dir)
                ));
            }

            let domain_src_declared_ids: BTreeSet<&str> = declared_by_rel
                .iter()
                .filter(|(rel, _)| rel.starts_with(&r_domain_src_prefix))
                .flat_map(|(_, ids)| ids.iter().map(String::as_str))
                .collect();

            let mut uncovered_rules = Vec::new();
            let mut expected_example_rows = 0usize;
            for (rule_id, rows) in &ctx_rules {
                expected_example_rows += **rows;
                if !domain_src_declared_ids.contains(rule_id.as_str()) {
                    uncovered_rules.push((*rule_id).clone());
                }
            }
            sum_context_example_rows += expected_example_rows;

            let rust_domain_tests = if r_domain_dir.is_dir() {
                count_active_rust_tests_in_dir(&r_domain_dir)?
            } else {
                0
            };

            for missing_rule in &uncovered_rules {
                errors.push(format!(
                    "trace: domain rule coverage gap for context '{ctx}': rule '{missing_rule}' is not referenced in @implements inside {}/src/",
                    rel_display(&ws.root, &r_domain_dir)
                ));
            }
            if rust_domain_tests < expected_example_rows {
                errors.push(format!(
                    "trace: domain test coverage gap for context '{ctx}': {} defines {rust_domain_tests} active unit test(s), fewer than the {expected_example_rows} # Examples row(s) across {rule_prefix}* rules",
                    rel_display(&ws.root, &r_domain_dir)
                ));
            }

            let defined_rules = ctx_rules.len();
            let covered_rules = defined_rules.saturating_sub(uncovered_rules.len());
            domain_rule_coverage.insert(
                ctx.clone(),
                ContextDomainCoverage {
                    defined_rules,
                    covered_rules,
                    expected_example_rows,
                    rust_domain_tests,
                    uncovered_rules,
                },
            );
        }
    }

    // 6. General rules (BR-<GEN>-*) production coverage & workspace test floor
    let gen_prefix = format!("BR-{}-", ws.project.taxonomy.general_code);
    let gen_rules: Vec<(&String, &usize)> = defined
        .rule_example_rows
        .iter()
        .filter(|(id, _)| id.starts_with(&gen_prefix))
        .collect();
    let mut gen_uncovered = Vec::new();
    let mut gen_expected_rows = 0usize;
    for (rule_id, rows) in &gen_rules {
        gen_expected_rows += **rows;
        if services_dir.is_some()
            && !coverage
                .get(*rule_id)
                .is_some_and(|c| !c.rust_modules.is_empty())
        {
            gen_uncovered.push((*rule_id).clone());
        }
    }
    let total_required_rows = sum_context_example_rows + gen_expected_rows;
    if services_dir.is_some() && gen_expected_rows > 0 && total_service_tests < total_required_rows
    {
        errors.push(format!(
            "trace: general rule test coverage gap: services/ defines {total_service_tests} active test(s), fewer than the {total_required_rows} total # Examples row(s) across context and {gen_prefix}* rules"
        ));
    }
    let general_rule_coverage = ContextDomainCoverage {
        defined_rules: gen_rules.len(),
        covered_rules: gen_rules.len().saturating_sub(gen_uncovered.len()),
        expected_example_rows: gen_expected_rows,
        rust_domain_tests: total_service_tests.saturating_sub(sum_context_example_rows),
        uncovered_rules: gen_uncovered,
    };

    let report = TraceReport {
        defined_ids: defined.all.len(),
        contract_files_scanned,
        rust_modules_scanned,
        web_modules_scanned,
        web_feature_files_scanned,
        e2e_files_scanned,
        race_files_scanned,
        acceptance_files_scanned,
        domain_rule_coverage,
        general_rule_coverage,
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

fn is_integration_test_rel(rel: &str) -> bool {
    rel.contains("/tests/") || rel.starts_with("tests/")
}

fn is_web_test_file(rel: &str) -> bool {
    rel.ends_with(".test.ts")
        || rel.ends_with(".test.tsx")
        || rel.ends_with(".spec.ts")
        || rel.ends_with(".spec.tsx")
        || rel.ends_with(".steps.ts")
        || rel.ends_with(".steps.tsx")
        || rel.contains("/__tests__/")
        || rel.contains("/e2e/")
}

fn should_skip_web_dir(path: &Path) -> bool {
    path.file_name().and_then(|n| n.to_str()).is_some_and(|n| {
        matches!(
            n,
            "node_modules" | "dist" | "build" | "coverage" | ".turbo" | ".vite" | "target" | ".git"
        )
    })
}

fn collect_web_files_with_exts(root: &Path, exts: &[&str]) -> Vec<PathBuf> {
    let mut out: Vec<PathBuf> = WalkDir::new(root)
        .into_iter()
        .filter_entry(|e| !should_skip_web_dir(e.path()))
        .filter_map(|e| e.ok())
        .filter(|e| e.file_type().is_file())
        .map(|e| e.into_path())
        .filter(|p| {
            p.extension()
                .and_then(|e| e.to_str())
                .is_some_and(|ext| exts.contains(&ext))
        })
        .collect();
    out.sort();
    out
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
    let mut rule_example_rows = BTreeMap::new();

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
            if doc_type == "Business Rule" {
                let rows = attest::count_example_table_rows(&kd.doc.body, kd.doc.body_start_line);
                rule_example_rows.insert(id.clone(), rows);
                rules_and_ops.insert(id);
            } else if doc_type == "Use Case" {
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

    Ok(DefinedIds {
        all,
        rules_and_ops,
        rule_example_rows,
    })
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
        .flat_map(|rest| {
            let without_close = rest.split("*/").next().unwrap_or(rest);
            without_close.split([',', ' '])
        })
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

/// Counts active (non-commented, non-`#[ignore]`) `#[test]` and `#[tokio::test]` functions across all `.rs` files in `dir`.
fn count_active_rust_tests_in_dir(dir: &Path) -> Result<usize> {
    let mut count = 0usize;
    for path in collect_files_with_ext(dir, "rs") {
        count += count_active_rust_tests_in_file(&path)?;
    }
    Ok(count)
}

fn count_active_rust_tests_in_file(path: &Path) -> Result<usize> {
    let raw = fs::read_to_string(path)?;
    let stripped = strip_rust_comments_and_strings(&raw);
    let attr_block_re = Regex::new(
        r"(?s)((?:#\s*\[[^\]]*\]\s*)+)(?:pub(?:\([^)]*\))?\s+)?(?:async\s+)?fn\s+([A-Za-z0-9_]+)\s*\(",
    )
    .expect("valid test block regex");
    let test_attr_re = Regex::new(r"#\s*\[\s*(?:[A-Za-z0-9_]+::)*test(?:\s*\([^)]*\))?\s*\]")
        .expect("valid regex");
    let ignore_attr_re =
        Regex::new(r"#\s*\[\s*ignore(?:\s*(?:=|\()[^\]]*)?\s*\]").expect("valid regex");

    let mut count = 0usize;
    for cap in attr_block_re.captures_iter(&stripped) {
        let attrs = &cap[1];
        if test_attr_re.is_match(attrs) && !ignore_attr_re.is_match(attrs) {
            count += 1;
        }
    }
    Ok(count)
}

/// Replaces Rust line comments (`//...`), nested block comments (`/*...*/`), and string literals
/// (`"..."`, `r#"..."#`) with spaces while preserving line structure so comment/string text never
/// spoofs `#[test]` attributes.
fn strip_rust_comments_and_strings(src: &str) -> String {
    let bytes = src.as_bytes();
    let mut out = String::with_capacity(src.len());
    let mut i = 0usize;

    while i < bytes.len() {
        // Line comment
        if i + 1 < bytes.len() && bytes[i] == b'/' && bytes[i + 1] == b'/' {
            i += 2;
            while i < bytes.len() && bytes[i] != b'\n' {
                i += 1;
            }
            out.push(' ');
            continue;
        }
        // Nested block comment
        if i + 1 < bytes.len() && bytes[i] == b'/' && bytes[i + 1] == b'*' {
            let mut depth = 1usize;
            i += 2;
            while i < bytes.len() && depth > 0 {
                if i + 1 < bytes.len() && bytes[i] == b'/' && bytes[i + 1] == b'*' {
                    depth += 1;
                    i += 2;
                } else if i + 1 < bytes.len() && bytes[i] == b'*' && bytes[i + 1] == b'/' {
                    depth -= 1;
                    i += 2;
                } else {
                    if bytes[i] == b'\n' {
                        out.push('\n');
                    }
                    i += 1;
                }
            }
            out.push(' ');
            continue;
        }
        // Raw string literal r#"..."# or br#"..."#
        let raw_start = if bytes[i] == b'r' {
            Some(i + 1)
        } else if i + 1 < bytes.len() && bytes[i] == b'b' && bytes[i + 1] == b'r' {
            Some(i + 2)
        } else {
            None
        };
        if let Some(mut j) = raw_start {
            let mut hashes = 0usize;
            while j < bytes.len() && bytes[j] == b'#' {
                hashes += 1;
                j += 1;
            }
            if j < bytes.len() && bytes[j] == b'"' {
                i = j + 1;
                while i < bytes.len() {
                    if bytes[i] == b'\n' {
                        out.push('\n');
                    }
                    if bytes[i] == b'"'
                        && i + hashes < bytes.len()
                        && bytes[i + 1..=i + hashes].iter().all(|b| *b == b'#')
                    {
                        i += hashes + 1;
                        break;
                    }
                    i += 1;
                }
                out.push_str("\"\"");
                continue;
            }
        }
        // Normal string literal
        if bytes[i] == b'"' {
            i += 1;
            while i < bytes.len() {
                if bytes[i] == b'\\' {
                    i = (i + 2).min(bytes.len());
                    continue;
                }
                if bytes[i] == b'\n' {
                    out.push('\n');
                }
                if bytes[i] == b'"' {
                    i += 1;
                    break;
                }
                i += 1;
            }
            out.push_str("\"\"");
            continue;
        }

        let ch = src[i..].chars().next().unwrap_or(' ');
        out.push(ch);
        i += ch.len_utf8();
    }

    out
}

fn rel_display(root: &Path, path: &Path) -> String {
    path.strip_prefix(root)
        .unwrap_or(path)
        .to_string_lossy()
        .replace('\\', "/")
}
