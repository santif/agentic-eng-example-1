use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};

use anyhow::Result;
use regex::Regex;
use serde::Serialize;
use walkdir::WalkDir;

use crate::config::WorkspacePaths;
use crate::frontmatter::FieldValue;
use crate::markdown;
use crate::okf;

#[derive(Debug, Clone, Serialize)]
pub struct ContextTestParity {
    pub gleam_domain_tests: usize,
    pub rust_domain_tests: usize,
}

#[derive(Debug, Clone, Serialize)]
pub struct SpecCoverage {
    pub gleam_modules: Vec<String>,
    pub rust_modules: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct TraceReport {
    pub defined_ids: usize,
    pub gleam_modules_scanned: usize,
    pub rust_modules_scanned: usize,
    pub domain_test_parity: BTreeMap<String, ContextTestParity>,
    pub coverage: BTreeMap<String, SpecCoverage>,
    #[serde(skip)]
    pub errors: Vec<String>,
}

struct DefinedIds {
    all: BTreeSet<String>,
    rules_and_ops: BTreeSet<String>,
}

/// Validates `@implements` traceability across design (Gleam) and services (Rust),
/// checks per-context domain test parity, and writes `target/traceability.json`.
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
                    gleam_modules: Vec::new(),
                    rust_modules: Vec::new(),
                },
            )
        })
        .collect();

    let mut gleam_modules_scanned = 0usize;
    let mut rust_modules_scanned = 0usize;

    // 1. Scan Gleam design source modules (design/src/**/*.gleam)
    let gleam_src_dir = ws.design_dir().map(|d| d.join("src"));
    let has_gleam_src = gleam_src_dir.as_ref().is_some_and(|d| d.is_dir());
    if let Some(dir) = &gleam_src_dir
        && dir.is_dir()
    {
        for path in collect_files_with_ext(dir, "gleam") {
            gleam_modules_scanned += 1;
            let rel = rel_display(&ws.root, &path);
            let declared = scan_implements_header(&path, &rel, &defined.all, &mut errors)?;
            for id in declared {
                if let Some(entry) = coverage.get_mut(&id) {
                    entry.gleam_modules.push(rel.clone());
                }
            }
        }
    }

    // 2. Scan Rust service source & test modules (services/**/*.rs)
    let services_dir = ws.services_dir();
    let has_rust_services = services_dir.as_ref().is_some_and(|d| d.is_dir());
    if let Some(dir) = &services_dir
        && dir.is_dir()
    {
        for path in collect_files_with_ext(dir, "rs") {
            rust_modules_scanned += 1;
            let rel = rel_display(&ws.root, &path);
            let declared = scan_implements_header(&path, &rel, &defined.all, &mut errors)?;
            for id in declared {
                if let Some(entry) = coverage.get_mut(&id) {
                    entry.rust_modules.push(rel.clone());
                }
            }
        }
    }

    // 3. Ensure every Business Rule, Use Case, and Reaction defined in kb/ is implemented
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

    // 4. Per-context domain test parity: Rust domain test count >= Gleam domain test count
    let mut domain_test_parity = BTreeMap::new();
    let gleam_test_dir = ws.design_dir().map(|d| d.join("test"));
    let rust_crates_dir = services_dir.as_ref().map(|d| d.join("crates"));

    if let (Some(g_test), Some(r_crates)) = (&gleam_test_dir, &rust_crates_dir)
        && g_test.is_dir()
        && r_crates.is_dir()
    {
        let gleam_test_re =
            Regex::new(r"(?m)^\s*pub\s+fn\s+[A-Za-z0-9_]+_test\s*\(").expect("valid regex");
        let rust_test_re =
            Regex::new(r"(?m)^\s*#\[(?:tokio::)?test(?:\([^)]*\))?\]").expect("valid regex");

        for ctx in ws.context_names() {
            let g_domain_dir = g_test.join(&ctx).join("domain");
            let r_domain_dir = r_crates.join(format!("{ctx}-domain"));

            let gleam_count = if g_domain_dir.is_dir() {
                count_matches_in_dir(&g_domain_dir, "gleam", &gleam_test_re)?
            } else {
                0
            };
            let rust_count = if r_domain_dir.is_dir() {
                count_matches_in_dir(&r_domain_dir, "rs", &rust_test_re)?
            } else {
                0
            };

            domain_test_parity.insert(
                ctx.clone(),
                ContextTestParity {
                    gleam_domain_tests: gleam_count,
                    rust_domain_tests: rust_count,
                },
            );

            if rust_count < gleam_count {
                errors.push(format!(
                    "trace: domain test parity shortfall for context '{ctx}': Rust has {rust_count} domain tests, expected at least {gleam_count} matching Gleam"
                ));
            }
        }
    }

    let report = TraceReport {
        defined_ids: defined.all.len(),
        gleam_modules_scanned,
        rust_modules_scanned,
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

fn scan_implements_header(
    path: &Path,
    rel: &str,
    known_ids: &BTreeSet<String>,
    errors: &mut Vec<String>,
) -> Result<Vec<String>> {
    let content = fs::read_to_string(path)?;
    let tag_rest = content
        .lines()
        .take(15)
        .find_map(|line| line.split_once("@implements").map(|(_, rest)| rest));
    let Some(rest) = tag_rest else {
        errors.push(format!("trace: missing @implements header in {rel}"));
        return Ok(Vec::new());
    };
    let declared: Vec<String> = rest
        .split([',', ' '])
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToOwned::to_owned)
        .collect();
    if declared.is_empty() {
        errors.push(format!("trace: empty @implements header in {rel}"));
        return Ok(Vec::new());
    }
    let mut valid = Vec::new();
    for id in declared {
        if known_ids.contains(&id) {
            valid.push(id);
        } else {
            errors.push(format!(
                "trace: unknown spec ID '{id}' in @implements header of {rel}"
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

fn count_matches_in_dir(dir: &Path, ext: &str, re: &Regex) -> Result<usize> {
    let mut total = 0usize;
    for path in collect_files_with_ext(dir, ext) {
        let content = fs::read_to_string(&path)?;
        total += re.find_iter(&content).count();
    }
    Ok(total)
}

fn rel_display(root: &Path, path: &Path) -> String {
    path.strip_prefix(root)
        .unwrap_or(path)
        .to_string_lossy()
        .replace('\\', "/")
}
