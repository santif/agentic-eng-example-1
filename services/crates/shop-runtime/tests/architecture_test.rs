//! Architectural boundary & traceability guard tests for all Rust crates under `services/`.
//! @implements ADR-0005, ADR-0006, ADR-0008, ADR-0012

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../..")
}

fn collect_files(dir: &Path, ext: &str, out: &mut Vec<PathBuf>) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            collect_files(&path, ext, out);
        } else if path.extension().and_then(|e| e.to_str()) == Some(ext) {
            out.push(path);
        }
    }
}

fn collect_dep_table(table: &toml::map::Map<String, toml::Value>, deps: &mut BTreeSet<String>) {
    for (k, v) in table {
        deps.insert(k.clone());
        if let Some(pkg) = v
            .as_table()
            .and_then(|t| t.get("package"))
            .and_then(toml::Value::as_str)
        {
            deps.insert(pkg.to_owned());
        }
    }
}

fn dependency_names(manifest: &toml::Value) -> BTreeSet<String> {
    let mut deps = BTreeSet::new();
    if let Some(table) = manifest.get("dependencies").and_then(|v| v.as_table()) {
        collect_dep_table(table, &mut deps);
    }
    if let Some(targets) = manifest.get("target").and_then(|v| v.as_table()) {
        for target_cfg in targets.values() {
            if let Some(table) = target_cfg.get("dependencies").and_then(|v| v.as_table()) {
                collect_dep_table(table, &mut deps);
            }
        }
    }
    deps
}

#[test]
fn enforces_strict_layer_and_context_boundaries_across_services() {
    let root = repo_root();
    let contexts = ["ordering", "billing", "shipping", "notifications"];

    for ctx in contexts {
        let other_contexts: Vec<&str> = contexts.iter().copied().filter(|&c| c != ctx).collect();

        // 1. domain crate: pure only (no serde, sqlx, axum, reqwest, async-nats, tokio, kit infra, own outer layers, or other contexts)
        let domain_toml = root.join(format!("services/crates/{ctx}-domain/Cargo.toml"));
        let manifest: toml::Value =
            toml::from_str(&fs::read_to_string(&domain_toml).unwrap()).unwrap();
        let deps = dependency_names(&manifest);
        for forbidden in [
            "serde",
            "serde_json",
            "sqlx",
            "axum",
            "reqwest",
            "async-nats",
            "tokio",
            "pgkit",
            "natskit",
            "httpkit",
            "rediskit",
            "edgekit",
            "mailkit",
            "envcfg",
            "workflow",
            "lettre",
            "redis",
        ] {
            assert!(
                !deps.contains(forbidden),
                "{ctx}-domain must not depend on {forbidden}"
            );
        }
        for own_outer in [
            format!("{ctx}-application"),
            format!("{ctx}-infra"),
            format!("{ctx}-presentation"),
        ] {
            assert!(
                !deps.contains(&own_outer),
                "{ctx}-domain must not depend on {own_outer}"
            );
        }
        for other in &other_contexts {
            assert!(
                !deps
                    .iter()
                    .any(|d| *d == *other || d.starts_with(&format!("{other}-"))),
                "{ctx}-domain must not depend on context {other}"
            );
        }

        // 2. application crate: no infra/presentation/drivers or other contexts
        let app_toml = root.join(format!("services/crates/{ctx}-application/Cargo.toml"));
        let manifest: toml::Value =
            toml::from_str(&fs::read_to_string(&app_toml).unwrap()).unwrap();
        let deps = dependency_names(&manifest);
        for forbidden in [
            "sqlx",
            "axum",
            "reqwest",
            "async-nats",
            "pgkit",
            "natskit",
            "httpkit",
            "rediskit",
            "edgekit",
            "envcfg",
            "lettre",
            "redis",
            "serde",
            "serde_json",
        ] {
            assert!(
                !deps.contains(forbidden),
                "{ctx}-application must not depend on {forbidden}"
            );
        }
        assert!(!deps.contains(&format!("{ctx}-infra")));
        assert!(!deps.contains(&format!("{ctx}-presentation")));
        for other in &other_contexts {
            assert!(
                !deps
                    .iter()
                    .any(|d| *d == *other || d.starts_with(&format!("{other}-"))),
                "{ctx}-application must not depend on context {other}"
            );
        }

        // 3. infra crate: never imports presentation, HTTP/Axum crates, or other contexts
        let infra_toml = root.join(format!("services/crates/{ctx}-infra/Cargo.toml"));
        let manifest: toml::Value =
            toml::from_str(&fs::read_to_string(&infra_toml).unwrap()).unwrap();
        let deps = dependency_names(&manifest);
        assert!(
            !deps.contains(&format!("{ctx}-presentation")),
            "{ctx}-infra must never depend on {ctx}-presentation"
        );
        for forbidden in ["axum", "httpkit", "edgekit"] {
            assert!(
                !deps.contains(forbidden),
                "{ctx}-infra must never depend on {forbidden}"
            );
        }
        for other in &other_contexts {
            assert!(
                !deps
                    .iter()
                    .any(|d| *d == *other || d.starts_with(&format!("{other}-"))),
                "{ctx}-infra must not depend on context {other}"
            );
        }

        // 4. presentation crate (where present): never imports infra, persistence/broker drivers, or other contexts
        let pres_toml = root.join(format!("services/crates/{ctx}-presentation/Cargo.toml"));
        if pres_toml.exists() {
            let manifest: toml::Value =
                toml::from_str(&fs::read_to_string(&pres_toml).unwrap()).unwrap();
            let deps = dependency_names(&manifest);
            assert!(
                !deps.contains(&format!("{ctx}-infra")),
                "{ctx}-presentation must never depend on {ctx}-infra"
            );
            for forbidden in [
                "sqlx",
                "pgkit",
                "natskit",
                "rediskit",
                "mailkit",
                "async-nats",
                "reqwest",
                "lettre",
                "redis",
            ] {
                assert!(
                    !deps.contains(forbidden),
                    "{ctx}-presentation must never depend on {forbidden}"
                );
            }
            for other in &other_contexts {
                assert!(
                    !deps
                        .iter()
                        .any(|d| *d == *other || d.starts_with(&format!("{other}-"))),
                    "{ctx}-presentation must not depend on context {other}"
                );
            }
        }
    }
}

#[test]
fn verifies_no_json_or_jsonb_domain_columns_in_sql_migrations() {
    let root = repo_root();
    let migrations_dir = root.join("services/migrations");
    let migrator_src = fs::read_to_string(root.join("services/bins/migrator/src/main.rs"))
        .expect("read migrator main.rs");
    let mut sql_files = Vec::new();
    collect_files(&migrations_dir, "sql", &mut sql_files);
    assert!(
        sql_files.len() >= 4,
        "expected at least 4 context SQL migrations, found {}",
        sql_files.len()
    );

    for path in sql_files {
        let rel = path
            .strip_prefix(&migrations_dir)
            .unwrap()
            .to_string_lossy()
            .replace('\\', "/");
        assert!(
            migrator_src.contains(&format!("migrations/{rel}")),
            "SQL migration services/migrations/{rel} is not registered in services/bins/migrator/src/main.rs"
        );
        let content = fs::read_to_string(&path).unwrap().to_ascii_lowercase();
        for token in content.split(|c: char| !c.is_ascii_alphanumeric() && c != '_') {
            assert!(
                token != "json" && token != "jsonb",
                "forbidden json/jsonb column type in {}",
                path.display()
            );
        }
    }
}

fn collect_defined_kb_ids(kb_root: &Path) -> BTreeSet<String> {
    let mut ids = BTreeSet::new();
    let mut md_files = Vec::new();
    collect_files(kb_root, "md", &mut md_files);
    for path in md_files {
        let Ok(text) = fs::read_to_string(&path) else {
            continue;
        };
        let Some(after_open) = text.strip_prefix("---\n") else {
            continue;
        };
        let Some((frontmatter, body)) = after_open.split_once("\n---\n") else {
            continue;
        };
        for line in frontmatter.lines() {
            if let Some((k, v)) = line.split_once(':')
                && k.trim().ends_with("-id")
            {
                let id = v.trim().trim_matches('"');
                if !id.is_empty() {
                    ids.insert(id.to_owned());
                }
            }
        }
        for line in body.lines() {
            let trimmed = line.trim();
            if let Some(heading) = trimmed.strip_prefix("## ") {
                if let Some(tok) = heading.split_whitespace().next()
                    && is_reaction_id(tok)
                {
                    ids.insert(tok.to_owned());
                }
            } else if (trimmed.starts_with('|') || trimmed.starts_with("- "))
                && let Some(fr) = trimmed
                    .split(|c: char| !c.is_ascii_alphanumeric() && c != '-')
                    .find(|t| is_fr_id(t))
            {
                ids.insert(fr.to_owned());
            }
        }
    }
    ids
}

fn is_reaction_id(token: &str) -> bool {
    ["ORD-R", "BIL-R", "SHP-R", "NTF-R"]
        .iter()
        .any(|p| token.starts_with(p))
        && token.chars().last().is_some_and(|c| c.is_ascii_digit())
}

fn is_fr_id(token: &str) -> bool {
    token.starts_with("FR-") && token.chars().last().is_some_and(|c| c.is_ascii_digit())
}

#[test]
fn verifies_every_rust_module_in_services_declares_valid_implements_annotation() {
    let root = repo_root();
    let known_ids = collect_defined_kb_ids(&root.join("kb"));
    assert!(!known_ids.is_empty(), "expected defined spec IDs in kb/");

    let mut rs_files = Vec::new();
    collect_files(&root.join("services"), "rs", &mut rs_files);
    assert!(!rs_files.is_empty());

    for path in rs_files {
        let content = fs::read_to_string(&path).unwrap();
        let matching_lines: Vec<&str> = content
            .lines()
            .take(20)
            .filter_map(|l| l.split_once("@implements").map(|(_, rest)| rest))
            .collect();
        assert!(
            !matching_lines.is_empty(),
            "missing //! @implements header in {}",
            path.display()
        );
        let declared: Vec<&str> = matching_lines
            .into_iter()
            .flat_map(|rest| rest.split([',', ' ']))
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .collect();
        assert!(
            !declared.is_empty(),
            "empty @implements header in {}",
            path.display()
        );
        for id in declared {
            assert!(
                known_ids.contains(id),
                "unknown spec ID '{id}' in @implements header of {}",
                path.display()
            );
        }
    }
}

#[test]
fn verifies_dockerfile_production_build_excludes_dev_clock_and_dev_binaries() {
    let root = repo_root();
    let dockerfile = fs::read_to_string(root.join("Dockerfile")).unwrap();
    let prod_start = dockerfile
        .find("AS build-prod")
        .expect("Dockerfile must define build-prod stage");
    let prod_end = dockerfile[prod_start..]
        .find("FROM base-src AS build-dev")
        .expect("Dockerfile must separate build-prod from build-dev");
    let prod_code: String = dockerfile[prod_start..prod_start + prod_end]
        .lines()
        .filter(|l| !l.trim_start().starts_with('#'))
        .collect::<Vec<_>>()
        .join("\n");

    assert!(
        !prod_code.contains("dev-clock"),
        "build-prod must not enable dev-clock"
    );
    assert!(
        !prod_code.contains("--bin ops"),
        "build-prod must not build ops"
    );
    assert!(
        !prod_code.contains("--bin payment-provider-sim"),
        "build-prod must not build payment-provider-sim"
    );
}
