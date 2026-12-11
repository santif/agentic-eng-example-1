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
use crate::web_common::{
    extract_module_specifiers, extract_runtime_value_bindings, find_balanced_paren_end,
    is_js_or_ts_ext, is_web_test_file, is_web_test_or_support_file, mask_js_string_literals,
    matches_clean_pkg_or_subpath, should_skip_artifact_dir, strip_js_comments_jsx_safe,
};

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
    pub web_no_http_scenarios: Vec<String>,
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
    let mut web_no_http_scenarios = Vec::new();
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

    // 3b. Scan web/ (when web_root is configured: bidirectional Gherkin `# Design:` <-> TS `@implements`)
    if let Some(web_dir) = ws.web_dir() {
        check_web_traceability(
            ws,
            &web_dir,
            &defined.all,
            &mut coverage,
            &mut web_modules_scanned,
            &mut web_feature_files_scanned,
            &mut web_no_http_scenarios,
            &mut errors,
        )?;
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
        web_no_http_scenarios,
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

fn collect_web_code_files(root: &Path) -> Vec<PathBuf> {
    let mut out: Vec<PathBuf> = WalkDir::new(root)
        .into_iter()
        .filter_entry(|e| !should_skip_artifact_dir(e.path()))
        .filter_map(|e| e.ok())
        .filter(|e| e.file_type().is_file())
        .map(|e| e.into_path())
        .filter(|p| {
            p.extension()
                .and_then(|e| e.to_str())
                .is_some_and(is_js_or_ts_ext)
        })
        .collect();
    out.sort();
    out
}

fn collect_web_feature_files(root: &Path) -> Vec<PathBuf> {
    let mut out: Vec<PathBuf> = WalkDir::new(root)
        .into_iter()
        .filter_entry(|e| !should_skip_artifact_dir(e.path()))
        .filter_map(|e| e.ok())
        .filter(|e| e.file_type().is_file())
        .map(|e| e.into_path())
        .filter(|p| p.extension().and_then(|e| e.to_str()) == Some("feature"))
        .collect();
    out.sort();
    out
}

#[allow(clippy::too_many_arguments)]
fn check_web_traceability(
    ws: &WorkspacePaths,
    web_dir: &Path,
    known_ids: &BTreeSet<String>,
    coverage: &mut BTreeMap<String, SpecCoverage>,
    web_modules_scanned: &mut usize,
    web_feature_files_scanned: &mut usize,
    web_no_http_scenarios: &mut Vec<String>,
    errors: &mut Vec<String>,
) -> Result<()> {
    let web_rel = rel_display(&ws.root, web_dir);
    if !web_dir.is_dir() {
        errors.push(format!(
            "trace: configured web_root '{web_rel}' does not exist"
        ));
        return Ok(());
    }

    let apps_dir = web_dir.join("apps");
    if !apps_dir.is_dir() {
        errors.push(format!(
            "trace: configured web_root '{web_rel}' must define an 'apps/' directory containing at least one portal"
        ));
        return Ok(());
    }

    let mut app_dirs: Vec<PathBuf> = fs::read_dir(&apps_dir)?
        .filter_map(|e| e.ok())
        .filter(|e| {
            e.file_type().is_ok_and(|ft| ft.is_dir())
                && !e.file_name().to_string_lossy().starts_with('.')
        })
        .map(|e| e.path())
        .collect();
    app_dirs.sort();
    if app_dirs.is_empty() {
        errors.push(format!(
            "trace: '{web_rel}/apps' defines no portal directories"
        ));
        return Ok(());
    }

    let testing_pkg = ws.project.web.testing_package.as_str();
    let raw_mock_response_re = Regex::new(
        r"(?s)(?:\bHttpResponse\s*\.|\bnew\s+HttpResponse\s*\(|\bResponse\s*\.\s*json\s*\(|\bnew\s+Response\s*\()",
    )
    .expect("valid raw mock response regex");
    let module_mock_re =
        Regex::new(r"(?s)\b(?:vi|jest)\s*\.\s*(?:mock|doMock)\s*\(").expect("valid module mock");
    let global_http_override_re = Regex::new(
        r#"(?s)(?:\b(?:vi|jest)\s*\.\s*stubGlobal\s*\(|\.\s*(?:fetch|XMLHttpRequest)\s*(?:(?:\?\?|\|\||&&)=|=(?:[^=>]|$))|\b(?:fetch|XMLHttpRequest)\s*(?:\?\?|\|\||&&)=|\[\s*['"`](?:fetch|XMLHttpRequest)['"`]\s*\]\s*(?:(?:\?\?|\|\||&&)=|=(?:[^=>]|$))|\b(?:globalThis|window|self|global)\b(?:\s+as\s+[^)\n;={]+)?\s*\)?\s*\[[^\]]+\]\s*(?:(?:\?\?|\|\||&&)=|=(?:[^=>]|$))|\b(?:Object\s*\.\s*defineProperty|Reflect\s*\.\s*set)\s*\([^,\n]+,\s*['"`](?:fetch|XMLHttpRequest)['"`])"#,
    )
    .expect("valid global http override regex");
    let object_assign_start_re = Regex::new(r"\bObject\s*\.\s*(?:assign|defineProperties)\s*\(")
        .expect("valid Object.assign start regex");
    let http_prop_key_re =
        Regex::new(r"(?s)\b(?:fetch|XMLHttpRequest)\s*:").expect("valid http prop key regex");
    let bare_test_fetch_assign_re =
        Regex::new(r"(?m)(?:^|[;])\s*(?:fetch|XMLHttpRequest)\s*=(?:[^=>]|$)")
            .expect("valid bare test fetch assign regex");
    let cache_or_fake_data_re = Regex::new(
        r"(?s)(?:\b(?:setQueryData|setQueriesData)\s*(?:<[^>]*>)?\s*\(|\b(?:mockResolvedValue(?:Once)?|mockRejectedValue(?:Once)?|mockImplementation(?:Once)?)\s*(?:<[^>]*>)?\s*\(|\b[A-Za-z0-9_$]+\s*:\s*async\s*(?:\([^)]*\)|[A-Za-z0-9_$]+)\s*=>\s*(?:\(\s*\{|\[|[A-Za-z0-9_$]+\b))",
    )
    .expect("valid cache/fake data bypass regex");
    let spy_call_start_re =
        Regex::new(r"\b(?:vi|jest)\s*\.\s*spyOn\s*\(").expect("valid spyOn start regex");
    let spy_two_arg_re = Regex::new(
        r#"^\b(?:vi|jest)\s*\.\s*spyOn\s*\(\s*([A-Za-z0-9_.$]+)\s*,\s*['"`]([A-Za-z0-9_$]+)['"`]"#,
    )
    .expect("valid spyOn 2-arg regex");
    let spy_var_assign_re = Regex::new(
        r#"^\s*(?:const|let|var)\s+([A-Za-z0-9_$]+)\s*=\s*(?:vi|jest)\s*\.\s*spyOn\s*\(\s*([A-Za-z0-9_.$]+)\s*,\s*['"`]([A-Za-z0-9_$]+)['"`]"#,
    )
    .expect("valid spy var assign regex");
    let mock_chain_re = Regex::new(r"^\s*\.\s*mock[A-Za-z0-9_]*(?:\s*<[^>]*>)?\s*\(")
        .expect("valid mock chain regex");
    let mock_ret_start_re = Regex::new(r"\bmockReturnValue(?:Once)?\s*(?:<[^>]*>)?\s*\(")
        .expect("valid mockReturnValue start regex");
    let primitive_arg_re = Regex::new(
        r#"^(?:undefined|null|true|false|-?\d+(?:\.\d+)?n?|'(?:\\.|[^'\\\n])*'|"(?:\\.|[^"\\\n])*"|`(?:\\.|[^`\\$])*`)$"#,
    )
    .expect("valid primitive arg regex");
    let mock_fn_start_re = Regex::new(r"\b(?:vi|jest)\s*\.\s*fn\s*(?:<[^>]*>)?\s*\(")
        .expect("valid vi.fn start regex");
    let noop_fn_arg_re =
        Regex::new(r"^(?:\([^)]*\)|[A-Za-z0-9_$]+)\s*=>\s*(?:\{\s*\}|undefined|void\s+0)$")
            .expect("valid noop fn arg regex");
    let skipped_test_re = Regex::new(
        r"(?:\b(?:test|it|describe|Scenario|Feature)\s*(?:\.\s*(?:concurrent|sequential|each)\b(?:\s*\([^)]*\))?)*\s*\.\s*(?:skip|skipIf|todo|only|fails)\b|\b(?:test|it|describe)\s*\.\s*runIf\s*\(\s*(?:false|0|!true)\s*\)|\.\s*skip\s*\(|\b(?:xit|xtest|xdescribe|fit|ftest|fdescribe)\s*\()",
    )
    .expect("valid skipped test regex");
    let local_feature_stub_re = Regex::new(
        r"\b(?:function\s+(?:loadFeature|defineFeature|describeFeature)\b|(?:const|let|var)\s+(?:loadFeature|defineFeature|describeFeature)\b)",
    )
    .expect("valid local feature stub regex");
    let masked_call_with_lit_re = Regex::new(r"\b([A-Za-z0-9_$.]+)\s*\(\s*__SPECLIT_(\d+)__")
        .expect("valid masked call with literal regex");
    let create_el_re = Regex::new(r"\b(?:(?:React\s*\.\s*)?createElement|jsx(?:s|DEV)?)\s*\(")
        .expect("valid createElement/jsx regex");
    let entrypoint_rules = EntrypointRegexes::new();

    // 1. Scan all JS/TS modules under web_dir
    let mut web_ts_records: Vec<(PathBuf, bool, Vec<String>)> = Vec::new();
    for path in collect_web_code_files(web_dir) {
        let rel = rel_display(&ws.root, &path);
        if rel.ends_with(".d.ts") {
            continue;
        }
        *web_modules_scanned += 1;
        let is_test = is_web_test_file(&rel);
        let is_test_or_support = is_web_test_or_support_file(&rel);
        let content = fs::read_to_string(&path)?;
        let code_only = strip_js_comments_jsx_safe(&content);
        let declared = scan_web_implements_header(&content, &rel, known_ids, errors);

        for (line_no, spec) in extract_module_specifiers(&code_only, false, false) {
            if spec == "msw" || spec.starts_with("msw/") {
                errors.push(format!(
                    "trace: {rel}:{line_no}: direct 'msw' import is forbidden under web_root; build mock HTTP handlers exclusively through '{testing_pkg}' contract-sample helpers"
                ));
            }
        }

        let has_disallowed_spy = spy_call_start_re.find_iter(&code_only).any(|m| {
            let tail = &code_only[m.start()..];
            match spy_two_arg_re.captures(tail) {
                Some(cap) => !is_allowlisted_ui_spy(&cap[1], &cap[2]),
                None => true,
            }
        });
        let has_global_http_override = global_http_override_re.is_match(&code_only)
            || has_object_assign_http_override(
                &code_only,
                &object_assign_start_re,
                &http_prop_key_re,
            )
            || (is_test_or_support && bare_test_fetch_assign_re.is_match(&code_only));

        let has_test_cache_or_fake_data = if is_test_or_support {
            let scrubbed = strip_allowlisted_ui_spy_chains(
                &code_only,
                &spy_call_start_re,
                &spy_two_arg_re,
                &spy_var_assign_re,
                &mock_chain_re,
            );
            cache_or_fake_data_re.is_match(&scrubbed)
                || has_non_primitive_mock_return(&scrubbed, &mock_ret_start_re, &primitive_arg_re)
                || has_data_returning_mock_fn(&scrubbed, &mock_fn_start_re, &noop_fn_arg_re)
        } else {
            false
        };

        if module_mock_re.is_match(&code_only)
            || has_global_http_override
            || has_test_cache_or_fake_data
            || has_disallowed_spy
        {
            errors.push(format!(
                "trace: {rel}: module mocking, non-UI `spyOn`, query-cache seeding, data-returning test fakes, and `fetch`/`XMLHttpRequest` overrides (`vi.mock`, `vi.spyOn` on clients, `setQueryData`, `mockResolvedValue`, `.fetch =`, `stubGlobal`, `defineProperty`, `Object.assign`) are forbidden under web_root; exercise real modules and intercept HTTP through '{testing_pkg}' contract-sample handlers"
            ));
        }

        if raw_mock_response_re.is_match(&code_only) {
            errors.push(format!(
                "trace: {rel}: raw `HttpResponse` / `Response` mock payload constructors are forbidden under web_root; bind MSW responses exclusively through '{testing_pkg}' contract-sample helpers"
            ));
        }

        if is_test {
            if skipped_test_re.is_match(&code_only) {
                errors.push(format!(
                    "trace: {rel}: skipped/todo/only test modifiers are forbidden in web verification suites"
                ));
            }
        } else {
            for id in &declared {
                if let Some(entry) = coverage.get_mut(id) {
                    push_unique(&mut entry.web_modules, &rel);
                }
            }
        }
        web_ts_records.push((path, is_test, declared));
    }

    if *web_modules_scanned == 0 {
        errors.push(format!(
            "trace: configured web_root '{web_rel}' contains no TypeScript/JavaScript modules"
        ));
    }

    // 2. Scan all .feature files under web_dir
    let web_features = collect_web_feature_files(web_dir);
    let mut design_ids_by_dir: BTreeMap<PathBuf, BTreeSet<String>> = BTreeMap::new();
    let mut valid_feature_dirs: BTreeSet<PathBuf> = BTreeSet::new();

    for path in &web_features {
        *web_feature_files_scanned += 1;
        let rel = rel_display(&ws.root, path);

        // Enforce location: apps/<portal>/src/features/<slice>/<stem>.feature
        let rel_to_web = path
            .strip_prefix(web_dir)
            .unwrap_or(path)
            .to_string_lossy()
            .replace('\\', "/");
        let parts: Vec<&str> = rel_to_web.split('/').collect();
        let valid_feature_location =
            parts.len() >= 6 && parts[0] == "apps" && parts[2] == "src" && parts[3] == "features";
        if !valid_feature_location {
            errors.push(format!(
                "trace: web feature {rel} must reside inside '{web_rel}/apps/<portal>/src/features/<slice>/'"
            ));
        }

        let content = fs::read_to_string(path)?;
        let declared = scan_web_feature_design_header(&content, &rel, known_ids, errors);
        for id in &declared {
            if let Some(entry) = coverage.get_mut(id) {
                push_unique(&mut entry.web_features, &rel);
            }
        }

        validate_web_gherkin_scenarios(&content, &rel, web_no_http_scenarios, errors);

        let feature_dir = path.parent().unwrap_or(web_dir).to_path_buf();
        let dir_rel = rel_display(&ws.root, &feature_dir);
        if valid_feature_location {
            valid_feature_dirs.insert(feature_dir.clone());
        }
        let dir_entry = design_ids_by_dir.entry(feature_dir.clone()).or_default();
        for id in &declared {
            dir_entry.insert(id.clone());
        }

        // Exact co-located sibling steps/test file `<stem>.steps.ts(x)` or `<stem>.test.ts(x)`
        let stem = path
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or_default();
        let feature_filename = path
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or_default();
        let candidate_step_names = [
            format!("{stem}.steps.ts"),
            format!("{stem}.steps.tsx"),
            format!("{stem}.test.ts"),
            format!("{stem}.test.tsx"),
        ];
        let matched_step_path = candidate_step_names
            .iter()
            .map(|n| feature_dir.join(n))
            .find(|p| p.is_file());

        match matched_step_path {
            None => {
                errors.push(format!(
                    "trace: web feature {rel} requires a co-located '{stem}.steps.ts(x)' or '{stem}.test.ts(x)' in {dir_rel}"
                ));
            }
            Some(step_path) => {
                let step_rel = rel_display(&ws.root, &step_path);
                let step_src = fs::read_to_string(&step_path)?;
                let step_code = strip_js_comments_jsx_safe(&step_src);
                let (masked_step, step_literals) = mask_js_string_literals(&step_code);
                let runtime_bindings = extract_runtime_value_bindings(&step_code);

                let is_feature_loader_export = |name: &str| {
                    matches!(name, "loadFeature" | "defineFeature" | "describeFeature")
                };

                let imports_loader_from_non_testing =
                    runtime_bindings.iter().any(|(spec, exp, loc)| {
                        let from_testing = matches_clean_pkg_or_subpath(spec, testing_pkg);
                        !from_testing
                            && (is_feature_loader_export(exp) || is_feature_loader_export(loc))
                    });
                if local_feature_stub_re.is_match(&masked_step) || imports_loader_from_non_testing {
                    errors.push(format!(
                        "trace: step/test file {step_rel} must import `loadFeature` from '{testing_pkg}' rather than defining or importing a local stub"
                    ));
                }

                let mut bound_loader_callees: BTreeSet<String> = BTreeSet::new();
                for (spec, exp, loc) in &runtime_bindings {
                    if matches_clean_pkg_or_subpath(spec, testing_pkg) {
                        if is_feature_loader_export(exp) {
                            bound_loader_callees.insert(loc.clone());
                        } else if exp == "*" {
                            for fn_name in ["loadFeature", "defineFeature", "describeFeature"] {
                                bound_loader_callees.insert(format!("{loc}.{fn_name}"));
                            }
                        }
                    }
                }

                if bound_loader_callees.is_empty() {
                    errors.push(format!(
                        "trace: step/test file {step_rel} must have a runtime value import of `loadFeature` (or `defineFeature`/`describeFeature`) from '{testing_pkg}' in executable code to bind contract golden samples"
                    ));
                }

                let has_exact_feature_call = masked_call_with_lit_re
                    .captures_iter(&masked_step)
                    .any(|cap| {
                        let callee = &cap[1];
                        let valid_callee = if bound_loader_callees.is_empty() {
                            is_feature_loader_export(callee)
                        } else {
                            bound_loader_callees.contains(callee)
                        };
                        valid_callee
                            && cap[2]
                                .parse::<usize>()
                                .ok()
                                .and_then(|idx| step_literals.get(idx))
                                .is_some_and(|lit| {
                                    let clean = lit.trim().replace('\\', "/");
                                    clean.rsplit('/').next() == Some(feature_filename)
                                })
                    });
                if !has_exact_feature_call {
                    errors.push(format!(
                        "trace: step/test file {step_rel} must call `loadFeature` (or `defineFeature`/`describeFeature`) on '{feature_filename}' in executable code"
                    ));
                }
            }
        }

        // Exact-directory forward check: `# Design:` IDs -> `@implements` on non-test modules in `feature_dir`
        let slice_impl_ids: BTreeSet<&str> = web_ts_records
            .iter()
            .filter(|(p, is_test, _)| !*is_test && p.parent() == Some(feature_dir.as_path()))
            .flat_map(|(_, _, ids)| ids.iter().map(String::as_str))
            .collect();
        for id in &declared {
            if !slice_impl_ids.contains(id.as_str()) {
                errors.push(format!(
                    "trace: web feature {rel} declares '{id}' in # Design: without a matching @implements in any implementation module directly inside {dir_rel}"
                ));
            }
        }
    }

    // 3. Reverse check: every non-test `@implements` module must sit in a `.feature` slice declaring those IDs
    for (path, is_test, declared) in &web_ts_records {
        if *is_test || declared.is_empty() {
            continue;
        }
        let rel = rel_display(&ws.root, path);
        let Some(parent_dir) = path.parent() else {
            continue;
        };
        match design_ids_by_dir.get(parent_dir) {
            None => {
                errors.push(format!(
                    "trace: implementation module {rel} declares @implements {:?} outside any .feature-governed slice directory",
                    declared
                ));
            }
            Some(feature_ids) => {
                for id in declared {
                    if !feature_ids.contains(id) {
                        errors.push(format!(
                            "trace: implementation module {rel} declares '{id}' in @implements, which is absent from # Design: of the co-located .feature file"
                        ));
                    }
                }
            }
        }
    }

    // 4. Portal structure, un-featured `src/features/<slice>` directories, and un-featured routes/screens
    for app_dir in &app_dirs {
        let app_rel = rel_display(&ws.root, app_dir);
        let src_dir = app_dir.join("src");
        if !src_dir.is_dir() {
            errors.push(format!(
                "trace: web portal '{app_rel}' is missing a 'src/' directory"
            ));
            continue;
        }
        let has_portal_feature = web_features
            .iter()
            .any(|f| f.starts_with(src_dir.join("features")));
        if !has_portal_feature {
            errors.push(format!(
                "trace: web portal '{app_rel}' defines no Gherkin .feature specifications under '{app_rel}/src/features/'"
            ));
        }

        let features_root = src_dir.join("features");
        if features_root.is_dir() {
            for entry in fs::read_dir(&features_root)? {
                let entry = entry?;
                if entry.file_type()?.is_dir()
                    && !entry.file_name().to_string_lossy().starts_with('.')
                {
                    let slice_dir = entry.path();
                    if !design_ids_by_dir.contains_key(&slice_dir) {
                        errors.push(format!(
                            "trace: web feature slice '{}' is missing a co-located .feature specification",
                            rel_display(&ws.root, &slice_dir)
                        ));
                    }
                }
            }
        }

        for guarded_subdir in ["routes", "pages", "screens", "views"] {
            let dir = src_dir.join(guarded_subdir);
            if dir.is_dir() {
                for (path, is_test, _) in &web_ts_records {
                    if !*is_test && path.starts_with(&dir) {
                        let parent = path.parent().unwrap_or(&dir);
                        if !design_ids_by_dir.contains_key(parent) {
                            errors.push(format!(
                                "trace: web route/screen module '{}' is not governed by a co-located .feature specification",
                                rel_display(&ws.root, path)
                            ));
                        }
                    }
                }
            }
        }

        // Any JSX/TSX UI module (or `.ts`/`.js` module invoking `createElement`/`jsx`) outside thin root
        // entrypoints (`src/main.tsx`, `src/App.tsx`, `src/router.tsx`, `src/index.tsx`) must reside inside
        // a `.feature`-governed `src/features/<slice>/**` subtree; and every root entrypoint must stay a
        // thin bootstrap/router shell delegating to `src/features/` without embedding extra screens.
        for (path, is_test, _) in &web_ts_records {
            if *is_test || !path.starts_with(&src_dir) {
                continue;
            }
            let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("");
            let parent = path.parent().unwrap_or(&src_dir);
            let fname = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
            let is_root_entry = parent == src_dir
                && matches!(
                    fname,
                    "main.tsx"
                        | "main.jsx"
                        | "main.ts"
                        | "App.tsx"
                        | "App.jsx"
                        | "router.tsx"
                        | "router.ts"
                        | "index.tsx"
                        | "index.jsx"
                );
            if is_root_entry {
                if has_portal_feature {
                    let entry_src = fs::read_to_string(path)?;
                    let entry_code = strip_js_comments_jsx_safe(&entry_src);
                    if !entrypoint_rules.is_valid_portal_entrypoint(fname, &entry_code) {
                        errors.push(format!(
                            "trace: portal entrypoint '{}' must delegate UI slices to 'src/features/<slice>/' rather than embedding ungoverned screens",
                            rel_display(&ws.root, path)
                        ));
                    }
                }
                continue;
            }

            let is_jsx_ext = matches!(ext, "tsx" | "jsx");
            let uses_create_element = if !is_jsx_ext {
                let raw_src = fs::read_to_string(path)?;
                let stripped = strip_js_comments_jsx_safe(&raw_src);
                let (masked, _) = mask_js_string_literals(&stripped);
                create_el_re.is_match(&masked)
            } else {
                false
            };
            if !is_jsx_ext && !uses_create_element {
                continue;
            }

            // Avoid duplicate error if already reported under `routes|pages|screens|views`
            let under_guarded_subdir = ["routes", "pages", "screens", "views"]
                .iter()
                .any(|sub| path.starts_with(src_dir.join(sub)));
            let under_governed_slice = has_governed_feature_ancestor(parent, &valid_feature_dirs);
            if !under_guarded_subdir && !under_governed_slice {
                errors.push(format!(
                    "trace: web UI component '{}' must reside inside a .feature-governed 'src/features/<slice>/' directory",
                    rel_display(&ws.root, path)
                ));
            }
        }
    }

    Ok(())
}

fn has_object_assign_http_override(
    code: &str,
    assign_start_re: &Regex,
    http_prop_re: &Regex,
) -> bool {
    assign_start_re.find_iter(code).any(|m| {
        let open_idx = m.end() - 1;
        match find_balanced_paren_end(code, open_idx) {
            Some(close_end) => http_prop_re.is_match(&code[open_idx + 1..close_end - 1]),
            None => http_prop_re.is_match(&code[open_idx + 1..]),
        }
    })
}

fn strip_allowlisted_ui_spy_chains(
    code: &str,
    spy_call_start_re: &Regex,
    spy_two_arg_re: &Regex,
    spy_var_assign_re: &Regex,
    mock_chain_re: &Regex,
) -> String {
    let mut ranges: Vec<(usize, usize)> = Vec::new();
    let mut allowlisted_vars: BTreeSet<String> = BTreeSet::new();

    for line in code.lines() {
        if let Some(cap) = spy_var_assign_re.captures(line)
            && is_allowlisted_ui_spy(&cap[2], &cap[3])
        {
            allowlisted_vars.insert(cap[1].to_owned());
        }
    }

    for m in spy_call_start_re.find_iter(code) {
        let tail = &code[m.start()..];
        let Some(cap) = spy_two_arg_re.captures(tail) else {
            continue;
        };
        if !is_allowlisted_ui_spy(&cap[1], &cap[2]) {
            continue;
        }
        let open_idx = m.end() - 1;
        let Some(mut cur_end) = find_balanced_paren_end(code, open_idx) else {
            continue;
        };
        while let Some(cm) = mock_chain_re.find(&code[cur_end..]) {
            let chain_open = cur_end + cm.end() - 1;
            let Some(chain_end) = find_balanced_paren_end(code, chain_open) else {
                break;
            };
            cur_end = chain_end;
        }
        ranges.push((m.start(), cur_end));
    }

    for var_name in &allowlisted_vars {
        let pat = format!(
            r"\b{}\s*\.\s*mock[A-Za-z0-9_]*(?:\s*<[^>]*>)?\s*\(",
            regex::escape(var_name)
        );
        if let Ok(re) = Regex::new(&pat) {
            for m in re.find_iter(code) {
                let open_idx = m.end() - 1;
                let Some(mut cur_end) = find_balanced_paren_end(code, open_idx) else {
                    continue;
                };
                while let Some(cm) = mock_chain_re.find(&code[cur_end..]) {
                    let chain_open = cur_end + cm.end() - 1;
                    let Some(chain_end) = find_balanced_paren_end(code, chain_open) else {
                        break;
                    };
                    cur_end = chain_end;
                }
                ranges.push((m.start(), cur_end));
            }
        }
    }

    if ranges.is_empty() {
        return code.to_owned();
    }

    let mut bytes = code.as_bytes().to_vec();
    let blen = bytes.len();
    for (start, end) in ranges {
        for b in &mut bytes[start..end.min(blen)] {
            if *b != b'\n' {
                *b = b' ';
            }
        }
    }
    String::from_utf8(bytes).unwrap_or_else(|_| code.to_owned())
}

fn has_non_primitive_mock_return(
    code: &str,
    mock_ret_start_re: &Regex,
    primitive_arg_re: &Regex,
) -> bool {
    mock_ret_start_re.find_iter(code).any(|m| {
        let open_idx = m.end() - 1;
        let Some(close_end) = find_balanced_paren_end(code, open_idx) else {
            return true;
        };
        let arg = code[open_idx + 1..close_end - 1].trim();
        !arg.is_empty() && !primitive_arg_re.is_match(arg)
    })
}

fn has_data_returning_mock_fn(
    code: &str,
    mock_fn_start_re: &Regex,
    noop_fn_arg_re: &Regex,
) -> bool {
    mock_fn_start_re.find_iter(code).any(|m| {
        let open_idx = m.end() - 1;
        let Some(close_end) = find_balanced_paren_end(code, open_idx) else {
            return true;
        };
        let arg = code[open_idx + 1..close_end - 1].trim();
        !arg.is_empty() && !noop_fn_arg_re.is_match(arg)
    })
}

struct EntrypointRegexes {
    pascal_comp_decl_re: Regex,
    inline_screen_markup_re: Regex,
    masked_import_stmt_re: Regex,
    dyn_feature_bind_re: Regex,
    inline_lazy_route_re: Regex,
    jsx_upper_tag_re: Regex,
    render_call_re: Regex,
    children_word_re: Regex,
}

impl EntrypointRegexes {
    fn new() -> Self {
        Self {
            pascal_comp_decl_re: Regex::new(
                r"\b(?:function\s+([A-Z][A-Za-z0-9_]*)\s*\(([^)]*)\)|(?:const|let)\s+([A-Z][A-Za-z0-9_]*)\s*=\s*(?:async\s*)?(?:\(([^)]*)\)|([A-Za-z0-9_]+))\s*=>)",
            )
            .expect("valid pascal component decl regex"),
            inline_screen_markup_re: Regex::new(
                r"<(?:form|table|input|select|textarea|button|dialog|section|article|h[1-6])\b",
            )
            .expect("valid inline screen markup regex"),
            masked_import_stmt_re: Regex::new(
                r"(?ms)^\s*import\b[^;\n]*(?:from\s*__SPECLIT_\d+__|__SPECLIT_\d+__)\s*;?",
            )
            .expect("valid masked import stmt regex"),
            dyn_feature_bind_re: Regex::new(
                r"\b(?:const|let|var)\s+([A-Za-z0-9_$]+)\s*=[^;\n]*?\bimport\s*\(\s*__SPECLIT_(\d+)__\s*\)",
            )
            .expect("valid dynamic feature bind regex"),
            inline_lazy_route_re: Regex::new(
                r"\b(?:component|Component|element|lazy)\s*:[^,\n}]*?\bimport\s*\(\s*__SPECLIT_(\d+)__\s*\)",
            )
            .expect("valid inline lazy route regex"),
            jsx_upper_tag_re: Regex::new(r"<(?:React\s*\.\s*)?([A-Z][A-Za-z0-9_]*)\b")
                .expect("valid uppercase jsx tag regex"),
            render_call_re: Regex::new(r"\.\s*render\s*\(").expect("valid .render( regex"),
            children_word_re: Regex::new(r"\bchildren\b").expect("valid children word regex"),
        }
    }

    fn is_valid_portal_entrypoint(&self, fname: &str, entry_code: &str) -> bool {
        let (masked_entry, entry_literals) = mask_js_string_literals(entry_code);
        let runtime_bindings = extract_runtime_value_bindings(entry_code);

        let is_boot_entry = matches!(
            fname,
            "main.tsx" | "main.jsx" | "main.ts" | "index.tsx" | "index.jsx"
        );
        let is_app_entry = matches!(fname, "App.tsx" | "App.jsx");
        let is_router_entry = matches!(fname, "router.tsx" | "router.ts");

        let is_clean_features_spec = |spec: &str| -> bool {
            spec.contains("features/") && !spec.starts_with("../") && !spec.contains("/../")
        };

        let allows_app_or_router_hop = is_boot_entry
            || (is_app_entry
                && runtime_bindings.iter().any(|(spec, _, _)| {
                    matches!(spec.as_str(), "./router" | "./router.tsx" | "./router.ts")
                }));

        let mut delegated_idents: BTreeSet<String> = runtime_bindings
            .iter()
            .filter(|(spec, _, _)| {
                is_clean_features_spec(spec)
                    || (allows_app_or_router_hop
                        && matches!(
                            spec.as_str(),
                            "./App"
                                | "./App.tsx"
                                | "./App.jsx"
                                | "./router"
                                | "./router.tsx"
                                | "./router.ts"
                        ))
            })
            .map(|(_, _, loc)| loc.clone())
            .collect();

        for cap in self.dyn_feature_bind_re.captures_iter(&masked_entry) {
            if let Some(lit_idx) = cap.get(2).and_then(|m| m.as_str().parse::<usize>().ok())
                && entry_literals
                    .get(lit_idx)
                    .is_some_and(|lit| is_clean_features_spec(lit))
            {
                delegated_idents.insert(cap[1].to_owned());
            }
        }

        let has_inline_lazy_route = is_router_entry
            && self
                .inline_lazy_route_re
                .captures_iter(&masked_entry)
                .any(|cap| {
                    cap.get(1)
                        .and_then(|m| m.as_str().parse::<usize>().ok())
                        .and_then(|idx| entry_literals.get(idx))
                        .is_some_and(|lit| is_clean_features_spec(lit))
                });

        let body = self
            .masked_import_stmt_re
            .replace_all(&masked_entry, " ")
            .into_owned();

        if self.inline_screen_markup_re.is_match(&body) {
            return false;
        }

        let is_allowed_shell_tag = |tag: &str| -> bool {
            matches!(
                tag,
                "StrictMode"
                    | "Fragment"
                    | "Suspense"
                    | "RouterProvider"
                    | "Outlet"
                    | "Routes"
                    | "Route"
                    | "Navigate"
                    | "BrowserRouter"
                    | "MemoryRouter"
            ) || tag.ends_with("Provider")
                || tag.ends_with("Boundary")
        };

        let mut pure_wrapper_names: BTreeSet<String> = BTreeSet::new();
        let mut non_wrapper_comp_count = 0usize;

        for cap in self.pascal_comp_decl_re.captures_iter(&body) {
            let Some(whole) = cap.get(0) else {
                continue;
            };
            let comp_name = cap
                .get(1)
                .or_else(|| cap.get(3))
                .map(|m| m.as_str())
                .unwrap_or("");
            let params = cap
                .get(2)
                .or_else(|| cap.get(4))
                .or_else(|| cap.get(5))
                .map(|m| m.as_str())
                .unwrap_or("");

            let comp_body = extract_component_body_slice(&body, whole.end());
            let is_pure_wrapper = self.children_word_re.is_match(params)
                && self.children_word_re.is_match(comp_body)
                && !self.inline_screen_markup_re.is_match(comp_body)
                && self
                    .jsx_upper_tag_re
                    .captures_iter(comp_body)
                    .all(|tc| is_allowed_shell_tag(&tc[1]));

            if is_pure_wrapper {
                pure_wrapper_names.insert(comp_name.to_owned());
            } else {
                non_wrapper_comp_count += 1;
            }
        }

        let max_allowed_non_wrapper_comps = if is_boot_entry { 0 } else { 1 };
        if non_wrapper_comp_count > max_allowed_non_wrapper_comps {
            return false;
        }

        // Every uppercase JSX tag in the entrypoint must be a delegated binding, a verified
        // pure `{ children }` wrapper, or a framework provider/router/boundary shell tag.
        let all_upper_tags_allowed = self.jsx_upper_tag_re.captures_iter(&body).all(|cap| {
            let tag = &cap[1];
            delegated_idents.contains(tag)
                || pure_wrapper_names.contains(tag)
                || is_allowed_shell_tag(tag)
        });
        if !all_upper_tags_allowed {
            return false;
        }

        let ident_is_mounted_in = |target_src: &str, ident: &str| -> bool {
            let esc = regex::escape(ident);
            let pat = format!(
                r"(?:<\s*{esc}\b|\b(?:router|component|Component)\s*(?:=|:)\s*\{{?\s*{esc}\b|\bcreateElement\s*\(\s*{esc}\b)"
            );
            Regex::new(&pat)
                .ok()
                .is_some_and(|re| re.is_match(target_src))
        };

        if is_boot_entry {
            self.render_call_re.find_iter(&body).any(|m| {
                let open_idx = m.end() - 1;
                find_balanced_paren_end(&body, open_idx).is_some_and(|close_end| {
                    let render_arg = &body[open_idx + 1..close_end - 1];
                    delegated_idents
                        .iter()
                        .any(|ident| ident_is_mounted_in(render_arg, ident))
                })
            })
        } else {
            has_inline_lazy_route
                || delegated_idents
                    .iter()
                    .any(|ident| ident_is_mounted_in(&body, ident))
        }
    }
}

fn extract_component_body_slice(src: &str, after_decl_idx: usize) -> &str {
    let tail = &src[after_decl_idx..];
    let trimmed_offset = tail.len() - tail.trim_start().len();
    let start = after_decl_idx + trimmed_offset;
    let bytes = src.as_bytes();
    if bytes.get(start) == Some(&b'{') {
        let mut depth = 0usize;
        for (rel, ch) in src[start..].char_indices() {
            if ch == '{' {
                depth += 1;
            } else if ch == '}' {
                depth = depth.saturating_sub(1);
                if depth == 0 {
                    return &src[start..start + rel + 1];
                }
            }
        }
        return &src[start..];
    }
    if bytes.get(start) == Some(&b'(')
        && let Some(end) = find_balanced_paren_end(src, start)
    {
        return &src[start..end];
    }
    let end_rel = src[start..].find([';', '\n']).unwrap_or(src.len() - start);
    &src[start..start + end_rel]
}

fn is_allowlisted_ui_spy(target: &str, method: &str) -> bool {
    if matches!(
        target,
        "console"
            | "Math"
            | "Date"
            | "performance"
            | "localStorage"
            | "sessionStorage"
            | "Storage.prototype"
            | "navigator.clipboard"
    ) {
        return true;
    }
    matches!(target, "window" | "globalThis" | "self")
        && matches!(
            method,
            "matchMedia"
                | "scrollTo"
                | "focus"
                | "blur"
                | "print"
                | "requestAnimationFrame"
                | "cancelAnimationFrame"
                | "getComputedStyle"
        )
}

fn has_governed_feature_ancestor(dir: &Path, valid_feature_dirs: &BTreeSet<PathBuf>) -> bool {
    let mut cur = Some(dir);
    while let Some(d) = cur {
        if valid_feature_dirs.contains(d) {
            return true;
        }
        cur = d.parent();
    }
    false
}

fn scan_web_implements_header(
    content: &str,
    rel: &str,
    known_ids: &BTreeSet<String>,
    errors: &mut Vec<String>,
) -> Vec<String> {
    let mut header_comment_lines = Vec::new();
    let mut in_block_comment = false;

    for line in content.lines() {
        let trimmed = line.trim();
        if in_block_comment {
            header_comment_lines.push(trimmed);
            if trimmed.contains("*/") {
                in_block_comment = false;
            }
            continue;
        }
        if trimmed.is_empty()
            || trimmed.starts_with("#!")
            || matches!(
                trimmed,
                "\"use client\";" | "'use client';" | "\"use client\"" | "'use client'"
            )
        {
            continue;
        }
        if trimmed.starts_with("//") {
            header_comment_lines.push(trimmed);
            continue;
        }
        if trimmed.starts_with("/*") {
            header_comment_lines.push(trimmed);
            if !trimmed.contains("*/") {
                in_block_comment = true;
            }
            continue;
        }
        // Reached first executable statement/import — stop reading header comments.
        break;
    }

    let mut raw_segments = Vec::new();
    for line in header_comment_lines {
        if let Some((_, rest)) = line.split_once("@implements") {
            let trimmed_rest = rest.trim_start();
            // Ignore standard JSDoc `@implements {TypeScriptInterface}` annotations.
            if trimmed_rest.starts_with('{') {
                continue;
            }
            raw_segments.push(trimmed_rest);
        }
    }
    if raw_segments.is_empty() {
        return Vec::new();
    }

    let declared: Vec<String> = raw_segments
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
        errors.push(format!("trace: empty @implements header in {rel}"));
        return Vec::new();
    }

    let mut valid = Vec::new();
    for id in declared {
        if known_ids.contains(&id) {
            push_unique(&mut valid, &id);
        } else {
            errors.push(format!(
                "trace: unknown spec ID '{id}' in @implements header of {rel}"
            ));
        }
    }
    valid
}

fn scan_web_feature_design_header(
    content: &str,
    rel: &str,
    known_ids: &BTreeSet<String>,
    errors: &mut Vec<String>,
) -> Vec<String> {
    let mut leading_design_segments = Vec::new();
    let mut seen_body = false;
    let mut misplaced_design = false;

    for line in content.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        if !seen_body && trimmed.starts_with('#') {
            if let Some((_, rest)) = trimmed.split_once("# Design:") {
                leading_design_segments.push(rest);
            }
            continue;
        }
        seen_body = true;
        if trimmed.contains("# Design:") {
            misplaced_design = true;
        }
    }

    if leading_design_segments.is_empty() {
        if misplaced_design {
            errors.push(format!(
                "trace: {rel}: # Design: header must appear in leading comments before Feature:"
            ));
        } else {
            errors.push(format!("trace: missing # Design: header in {rel}"));
        }
        return Vec::new();
    }

    let declared: Vec<String> = leading_design_segments
        .into_iter()
        .flat_map(|rest| rest.split([',', ' ']))
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToOwned::to_owned)
        .collect();
    if declared.is_empty() {
        errors.push(format!("trace: empty # Design: header in {rel}"));
        return Vec::new();
    }

    let mut valid = Vec::new();
    for id in declared {
        if known_ids.contains(&id) {
            push_unique(&mut valid, &id);
        } else {
            errors.push(format!(
                "trace: unknown spec ID '{id}' in # Design: header of {rel}"
            ));
        }
    }

    let has_uc_or_br = valid
        .iter()
        .any(|id| id.starts_with("UC-") || id.starts_with("BR-"));
    if !valid.is_empty() && !has_uc_or_br {
        errors.push(format!(
            "trace: web feature {rel} # Design: header must reference at least one UC-* or BR-* specification ID"
        ));
    }

    valid
}

fn validate_web_gherkin_scenarios(
    content: &str,
    rel: &str,
    web_no_http_scenarios: &mut Vec<String>,
    errors: &mut Vec<String>,
) {
    let no_http_comment_re =
        Regex::new(r"(?i)^#\s*no-http\s*:\s*(.+)$").expect("valid no-http comment regex");
    let mut scenarios: Vec<(String, usize)> = Vec::new();
    let mut current_idx: Option<usize> = None;
    let mut pending_no_http_comment: Option<String> = None;
    let mut pending_no_http_tag_reason: Option<String> = None;

    for (line_idx, line) in content.lines().enumerate() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        if trimmed.starts_with('#') {
            if let Some(cap) = no_http_comment_re.captures(trimmed) {
                let reason = cap[1].trim();
                if !reason.is_empty() {
                    pending_no_http_comment = Some(reason.to_owned());
                }
            }
            continue;
        }
        if trimmed.starts_with('@') {
            let (tag_part, inline_comment) =
                trimmed.split_once('#').map_or((trimmed, None), |(t, c)| {
                    (t, Some(format!("# {}", c.trim())))
                });
            if let Some(ref ic) = inline_comment
                && let Some(cap) = no_http_comment_re.captures(ic)
            {
                let reason = cap[1].trim();
                if !reason.is_empty() {
                    pending_no_http_comment = Some(reason.to_owned());
                }
            }
            for tag in tag_part.split_whitespace() {
                let lower = tag.to_ascii_lowercase();
                if matches!(
                    lower.as_str(),
                    "@skip"
                        | "@wip"
                        | "@todo"
                        | "@ignore"
                        | "@pending"
                        | "@only"
                        | "@manual"
                        | "@disabled"
                ) {
                    errors.push(format!(
                        "trace: web feature {rel}:{}: forbidden tag '{tag}' in Gherkin specification",
                        line_idx + 1
                    ));
                } else if lower == "@no-http" {
                    match pending_no_http_comment.take() {
                        Some(reason) => {
                            pending_no_http_tag_reason = Some(reason);
                        }
                        None => {
                            errors.push(format!(
                                "trace: web feature {rel}:{}: '@no-http' tag requires an adjacent '# no-http: <reason>' justification comment",
                                line_idx + 1
                            ));
                        }
                    }
                }
            }
            continue;
        }

        if let Some(title) = trimmed
            .strip_prefix("Scenario Outline:")
            .or_else(|| trimmed.strip_prefix("Scenario Template:"))
            .or_else(|| trimmed.strip_prefix("Scenario:"))
            .or_else(|| trimmed.strip_prefix("Example:"))
        {
            let clean_title = title.trim().to_owned();
            if let Some(reason) = pending_no_http_tag_reason.take() {
                web_no_http_scenarios.push(format!("{rel}::{clean_title} ({reason})"));
            }
            pending_no_http_comment = None;
            scenarios.push((clean_title, 0));
            current_idx = Some(scenarios.len() - 1);
            continue;
        }

        if trimmed.starts_with("Background:") || trimmed.starts_with("Rule:") {
            pending_no_http_comment = None;
            pending_no_http_tag_reason = None;
            current_idx = None;
            continue;
        }

        let is_step = ["Given ", "When ", "Then ", "And ", "But ", "* "]
            .iter()
            .any(|kw| trimmed.starts_with(kw));
        if is_step && let Some(idx) = current_idx {
            scenarios[idx].1 += 1;
        }
    }

    if scenarios.is_empty() {
        errors.push(format!(
            "trace: web feature {rel} defines no Scenario, Example, or Scenario Outline"
        ));
        return;
    }

    for (title, step_count) in scenarios {
        if step_count == 0 {
            errors.push(format!(
                "trace: web feature {rel} scenario '{title}' defines no Gherkin steps (Given/When/Then/And/But/*)"
            ));
        }
    }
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
