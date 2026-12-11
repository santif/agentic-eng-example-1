use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Component, Path, PathBuf};

use anyhow::Result;
use regex::Regex;
use serde_yaml_ng::Value as YamlValue;
use walkdir::WalkDir;

use crate::config::WorkspacePaths;

const FORBIDDEN_DOMAIN_DEPS: &[&str] = &[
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
];

const FORBIDDEN_APP_DEPS: &[&str] = &[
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
];

const FORBIDDEN_INFRA_DEPS: &[&str] = &["axum", "httpkit", "edgekit"];

const FORBIDDEN_PRESENTATION_DEPS: &[&str] = &[
    "sqlx",
    "pgkit",
    "natskit",
    "rediskit",
    "mailkit",
    "async-nats",
    "reqwest",
    "lettre",
    "redis",
];

/// Verifies architectural & operational invariants:
/// 1. Context layer & cross-context dependency boundaries across `services/crates/*`.
/// 2. No `json`/`jsonb` domain columns in `services/migrations/**/*.sql`.
/// 3. Every environment variable read via `envcfg` under `services/` is documented in `env_doc_file`.
/// 4. Production Dockerfile stage excludes configured dev-only features and binaries.
/// 5. Compose file enforces `127.0.0.1` host port binding and `restart` policies on long-running services.
pub fn check_invariants(ws: &WorkspacePaths) -> Result<Vec<String>> {
    let mut errors = Vec::new();

    if let Some(services_dir) = ws.services_dir() {
        if services_dir.is_dir() {
            check_crate_boundaries(ws, &services_dir, &mut errors)?;
            check_sql_migrations(ws, &services_dir, &mut errors)?;
            check_env_var_documentation(ws, &services_dir, &mut errors)?;
        } else {
            errors.push(format!(
                "invariants: configured services_root '{}' does not exist",
                services_dir.display()
            ));
        }
    }

    if let Some(dockerfile_rel) = &ws.project.invariants.dockerfile {
        let path = ws.root.join(dockerfile_rel);
        if path.is_file() {
            check_dockerfile(ws, &path, &mut errors)?;
        } else {
            errors.push(format!(
                "invariants: configured Dockerfile '{}' does not exist",
                dockerfile_rel.display()
            ));
        }
    }

    if let Some(compose_rel) = &ws.project.invariants.compose_file {
        let path = ws.root.join(compose_rel);
        if path.is_file() {
            check_compose(ws, &path, &mut errors)?;
        } else {
            errors.push(format!(
                "invariants: configured compose file '{}' does not exist",
                compose_rel.display()
            ));
        }
    }

    if let Some(web_dir) = ws.web_dir() {
        if web_dir.is_dir() {
            check_web_invariants(ws, &web_dir, &mut errors)?;
        } else {
            errors.push(format!(
                "invariants: configured web_root '{}' does not exist",
                web_dir.display()
            ));
        }
    }

    Ok(errors)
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

fn read_manifest_deps(path: &Path, errors: &mut Vec<String>) -> Option<BTreeSet<String>> {
    let content = match fs::read_to_string(path) {
        Ok(c) => c,
        Err(err) => {
            errors.push(format!(
                "invariants: failed to read manifest {}: {err}",
                path.display()
            ));
            return None;
        }
    };
    match toml::from_str::<toml::Value>(&content) {
        Ok(val) => Some(dependency_names(&val)),
        Err(err) => {
            errors.push(format!(
                "invariants: invalid TOML in {}: {err}",
                path.display()
            ));
            None
        }
    }
}

fn check_cross_context(
    crate_label: &str,
    deps: &BTreeSet<String>,
    other_contexts: &[String],
    errors: &mut Vec<String>,
) {
    for other in other_contexts {
        let prefix = format!("{other}-");
        for dep in deps {
            if dep == other || dep.starts_with(&prefix) {
                errors.push(format!(
                    "invariants: {crate_label} must not depend on foreign context crate '{dep}'"
                ));
            }
        }
    }
}

fn check_crate_boundaries(
    ws: &WorkspacePaths,
    services_dir: &Path,
    errors: &mut Vec<String>,
) -> Result<()> {
    let crates_dir = services_dir.join("crates");
    if !crates_dir.is_dir() {
        errors.push(format!(
            "invariants: missing crates directory '{}'",
            crates_dir.display()
        ));
        return Ok(());
    }
    let contexts: Vec<String> = ws.context_names().into_iter().collect();

    for ctx in &contexts {
        let spec = &ws.project.contexts[ctx];
        let other_contexts: Vec<String> = contexts.iter().filter(|c| *c != ctx).cloned().collect();

        // 1. <ctx>-domain
        let domain_toml = crates_dir.join(format!("{ctx}-domain/Cargo.toml"));
        if domain_toml.is_file() {
            if let Some(deps) = read_manifest_deps(&domain_toml, errors) {
                for forbidden in FORBIDDEN_DOMAIN_DEPS {
                    if deps.contains(*forbidden) {
                        errors.push(format!(
                            "invariants: {ctx}-domain must not depend on '{forbidden}'"
                        ));
                    }
                }
                for own_outer in [
                    format!("{ctx}-application"),
                    format!("{ctx}-infra"),
                    format!("{ctx}-presentation"),
                ] {
                    if deps.contains(&own_outer) {
                        errors.push(format!(
                            "invariants: {ctx}-domain must not depend on '{own_outer}'"
                        ));
                    }
                }
                check_cross_context(&format!("{ctx}-domain"), &deps, &other_contexts, errors);
            }
        } else {
            errors.push(format!(
                "invariants: missing domain crate manifest for context '{ctx}' at services/crates/{ctx}-domain/Cargo.toml"
            ));
        }

        // 2. <ctx>-application
        let app_toml = crates_dir.join(format!("{ctx}-application/Cargo.toml"));
        if app_toml.is_file() {
            if let Some(deps) = read_manifest_deps(&app_toml, errors) {
                for forbidden in FORBIDDEN_APP_DEPS {
                    if deps.contains(*forbidden) {
                        errors.push(format!(
                            "invariants: {ctx}-application must not depend on '{forbidden}'"
                        ));
                    }
                }
                for own_outer in [format!("{ctx}-infra"), format!("{ctx}-presentation")] {
                    if deps.contains(&own_outer) {
                        errors.push(format!(
                            "invariants: {ctx}-application must not depend on '{own_outer}'"
                        ));
                    }
                }
                check_cross_context(
                    &format!("{ctx}-application"),
                    &deps,
                    &other_contexts,
                    errors,
                );
            }
        } else {
            errors.push(format!(
                "invariants: missing application crate manifest for context '{ctx}' at services/crates/{ctx}-application/Cargo.toml"
            ));
        }

        // 3. <ctx>-infra
        let infra_toml = crates_dir.join(format!("{ctx}-infra/Cargo.toml"));
        if infra_toml.is_file() {
            if let Some(deps) = read_manifest_deps(&infra_toml, errors) {
                let pres = format!("{ctx}-presentation");
                if deps.contains(&pres) {
                    errors.push(format!(
                        "invariants: {ctx}-infra must not depend on '{pres}'"
                    ));
                }
                for forbidden in FORBIDDEN_INFRA_DEPS {
                    if deps.contains(*forbidden) {
                        errors.push(format!(
                            "invariants: {ctx}-infra must not depend on '{forbidden}'"
                        ));
                    }
                }
                check_cross_context(&format!("{ctx}-infra"), &deps, &other_contexts, errors);
            }
        } else {
            errors.push(format!(
                "invariants: missing infra crate manifest for context '{ctx}' at services/crates/{ctx}-infra/Cargo.toml"
            ));
        }

        // 4. <ctx>-presentation (required when has_http = true, checked whenever present)
        let pres_toml = crates_dir.join(format!("{ctx}-presentation/Cargo.toml"));
        if pres_toml.is_file() {
            if let Some(deps) = read_manifest_deps(&pres_toml, errors) {
                let infra = format!("{ctx}-infra");
                if deps.contains(&infra) {
                    errors.push(format!(
                        "invariants: {ctx}-presentation must not depend on '{infra}'"
                    ));
                }
                for forbidden in FORBIDDEN_PRESENTATION_DEPS {
                    if deps.contains(*forbidden) {
                        errors.push(format!(
                            "invariants: {ctx}-presentation must not depend on '{forbidden}'"
                        ));
                    }
                }
                check_cross_context(
                    &format!("{ctx}-presentation"),
                    &deps,
                    &other_contexts,
                    errors,
                );
            }
        } else if spec.has_http {
            errors.push(format!(
                "invariants: HTTP context '{ctx}' is missing services/crates/{ctx}-presentation/Cargo.toml"
            ));
        }
    }

    Ok(())
}

fn check_sql_migrations(
    ws: &WorkspacePaths,
    services_dir: &Path,
    errors: &mut Vec<String>,
) -> Result<()> {
    let migrations_dir = services_dir.join("migrations");
    if !migrations_dir.is_dir() {
        return Ok(());
    }
    let mut sql_files: Vec<_> = WalkDir::new(&migrations_dir)
        .into_iter()
        .filter_map(|e| e.ok())
        .filter(|e| e.file_type().is_file())
        .map(|e| e.into_path())
        .filter(|p| p.extension().and_then(|e| e.to_str()) == Some("sql"))
        .collect();
    sql_files.sort();

    let expected_schemas: usize = ws
        .project
        .contexts
        .values()
        .filter(|c| c.schema.is_some())
        .count();
    if expected_schemas > 0 && sql_files.is_empty() {
        errors.push("invariants: services/migrations contains no .sql files".to_owned());
        return Ok(());
    }

    for path in sql_files {
        let rel = path
            .strip_prefix(&ws.root)
            .unwrap_or(&path)
            .to_string_lossy()
            .replace('\\', "/");
        let content = fs::read_to_string(&path)?;
        for (line_idx, line) in content.lines().enumerate() {
            let code_part = line.split("--").next().unwrap_or("").to_ascii_lowercase();
            for token in code_part.split(|c: char| !c.is_ascii_alphanumeric() && c != '_') {
                if token == "json" || token == "jsonb" {
                    errors.push(format!(
                        "invariants: {rel}:{}: forbidden column type '{token}' in SQL migration",
                        line_idx + 1
                    ));
                }
            }
        }
    }
    Ok(())
}

fn check_env_var_documentation(
    ws: &WorkspacePaths,
    services_dir: &Path,
    errors: &mut Vec<String>,
) -> Result<()> {
    let Some(doc_rel) = &ws.project.invariants.env_doc_file else {
        return Ok(());
    };
    let doc_path = ws.root.join(doc_rel);
    if !doc_path.is_file() {
        errors.push(format!(
            "invariants: configured env_doc_file '{}' does not exist",
            doc_rel.display()
        ));
        return Ok(());
    }
    let doc_text = fs::read_to_string(&doc_path)?;
    let env_re = Regex::new(r#"envcfg::[a-z_]+\(\s*"([A-Z0-9_]+)""#).expect("valid regex");

    let mut env_sites: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for entry in WalkDir::new(services_dir)
        .into_iter()
        .filter_map(|e| e.ok())
        .filter(|e| e.file_type().is_file())
    {
        let path = entry.into_path();
        if path.extension().and_then(|e| e.to_str()) != Some("rs") {
            continue;
        }
        let rel = path
            .strip_prefix(&ws.root)
            .unwrap_or(&path)
            .to_string_lossy()
            .replace('\\', "/");
        let content = fs::read_to_string(&path)?;
        for cap in env_re.captures_iter(&content) {
            env_sites
                .entry(cap[1].to_owned())
                .or_default()
                .push(rel.clone());
        }
    }

    let doc_display = doc_rel.to_string_lossy().replace('\\', "/");
    for (var, mut files) in env_sites {
        let needle = format!("`{var}`");
        if !doc_text.contains(&needle) {
            files.sort();
            files.dedup();
            errors.push(format!(
                "invariants: environment variable '{var}' read via envcfg in {} is not documented in {doc_display}",
                files.join(", ")
            ));
        }
    }
    Ok(())
}

fn check_dockerfile(ws: &WorkspacePaths, path: &Path, errors: &mut Vec<String>) -> Result<()> {
    let content = fs::read_to_string(path)?;
    let stage = &ws.project.invariants.prod_stage_name;
    let marker = format!("AS {stage}");
    let Some(start) = content.find(&marker) else {
        errors.push(format!(
            "invariants: Dockerfile does not declare production build stage '{marker}'"
        ));
        return Ok(());
    };
    let tail = &content[start + marker.len()..];
    let stage_end = tail
        .lines()
        .enumerate()
        .skip(1)
        .find(|(_, line)| line.trim_start().to_ascii_uppercase().starts_with("FROM "))
        .map(|(idx, _)| idx);

    let prod_lines: Vec<&str> = match stage_end {
        Some(end_idx) => tail.lines().take(end_idx).collect(),
        None => tail.lines().collect(),
    };
    let prod_code: String = prod_lines
        .into_iter()
        .filter(|line| !line.trim_start().starts_with('#'))
        .collect::<Vec<_>>()
        .join("\n");

    for feat in &ws.project.invariants.dev_only_features {
        if prod_code.contains(feat.as_str()) {
            errors.push(format!(
                "invariants: Dockerfile production stage '{stage}' must not enable dev-only feature '{feat}'"
            ));
        }
    }
    for bin in &ws.project.invariants.dev_only_binaries {
        let flag = format!("--bin {bin}");
        let out_copy = format!("/{bin}");
        if prod_code.contains(&flag) || prod_code.contains(&out_copy) {
            errors.push(format!(
                "invariants: Dockerfile production stage '{stage}' must not build dev-only binary '{bin}'"
            ));
        }
    }
    Ok(())
}

fn check_compose(ws: &WorkspacePaths, path: &Path, errors: &mut Vec<String>) -> Result<()> {
    let content = fs::read_to_string(path)?;
    let doc: YamlValue = match serde_yaml_ng::from_str(&content) {
        Ok(v) => v,
        Err(err) => {
            errors.push(format!(
                "invariants: invalid YAML in {}: {err}",
                path.display()
            ));
            return Ok(());
        }
    };
    let Some(services) = doc.get("services").and_then(|v| v.as_mapping()) else {
        errors.push("invariants: compose file defines no 'services' map".to_owned());
        return Ok(());
    };

    let one_shots: BTreeSet<&str> = ws
        .project
        .invariants
        .one_shot_services
        .iter()
        .map(String::as_str)
        .collect();

    for (svc_key, svc_val) in services {
        let Some(svc_name) = svc_key.as_str() else {
            continue;
        };
        let Some(svc_map) = svc_val.as_mapping() else {
            continue;
        };

        if ws.project.invariants.require_restart_policy && !one_shots.contains(svc_name) {
            let restart = svc_map
                .get(YamlValue::String("restart".to_owned()))
                .and_then(|v| v.as_str());
            if !matches!(restart, Some("unless-stopped" | "always")) {
                errors.push(format!(
                    "invariants: compose service '{svc_name}' must declare restart: unless-stopped (found {:?})",
                    restart
                ));
            }
        }

        if ws.project.invariants.require_localhost_ports
            && let Some(ports) = svc_map
                .get(YamlValue::String("ports".to_owned()))
                .and_then(|v| v.as_sequence())
        {
            for entry in ports {
                let bound_localhost = match entry {
                    YamlValue::String(s) => s.trim().starts_with("127.0.0.1:"),
                    YamlValue::Mapping(m) => {
                        m.get(YamlValue::String("host_ip".to_owned()))
                            .and_then(|v| v.as_str())
                            == Some("127.0.0.1")
                    }
                    _ => false,
                };
                if !bound_localhost {
                    errors.push(format!(
                        "invariants: compose service '{svc_name}' publishes non-localhost port {entry:?} (must bind 127.0.0.1)"
                    ));
                }
            }
        }
    }

    Ok(())
}

fn should_skip_web_dir(path: &Path) -> bool {
    path.file_name().and_then(|n| n.to_str()).is_some_and(|n| {
        matches!(
            n,
            "node_modules" | "dist" | "build" | "coverage" | ".turbo" | ".vite" | "target" | ".git"
        )
    })
}

fn normalize_lexical_path(path: &Path) -> PathBuf {
    let mut normalized = PathBuf::new();
    for comp in path.components() {
        match comp {
            Component::CurDir => {}
            Component::ParentDir => {
                if !normalized.pop() {
                    normalized.push(Component::ParentDir);
                }
            }
            other => normalized.push(other),
        }
    }
    normalized
}

fn is_web_test_path(rel: &str) -> bool {
    rel.ends_with(".test.ts")
        || rel.ends_with(".test.tsx")
        || rel.ends_with(".spec.ts")
        || rel.ends_with(".spec.tsx")
        || rel.ends_with(".steps.ts")
        || rel.ends_with(".steps.tsx")
        || rel.contains("/__tests__/")
        || rel.contains("/e2e/")
}

fn strip_js_and_css_comments_preserving_lines(src: &str) -> String {
    let bytes = src.as_bytes();
    let mut out = String::with_capacity(src.len());
    let mut i = 0usize;
    let mut quote: Option<u8> = None;

    while i < bytes.len() {
        if let Some(q) = quote {
            if bytes[i] == b'\\' && i + 1 < bytes.len() {
                out.push(bytes[i] as char);
                out.push(bytes[i + 1] as char);
                i += 2;
                continue;
            }
            if bytes[i] == q {
                quote = None;
            }
            let ch = src[i..].chars().next().unwrap_or(' ');
            out.push(ch);
            i += ch.len_utf8();
            continue;
        }
        if matches!(bytes[i], b'"' | b'\'' | b'`') {
            quote = Some(bytes[i]);
            out.push(bytes[i] as char);
            i += 1;
            continue;
        }
        if i + 1 < bytes.len() && bytes[i] == b'/' && bytes[i + 1] == b'/' {
            i += 2;
            while i < bytes.len() && bytes[i] != b'\n' {
                i += 1;
            }
            continue;
        }
        if i + 1 < bytes.len() && bytes[i] == b'/' && bytes[i + 1] == b'*' {
            i += 2;
            while i + 1 < bytes.len() && !(bytes[i] == b'*' && bytes[i + 1] == b'/') {
                if bytes[i] == b'\n' {
                    out.push('\n');
                }
                i += 1;
            }
            i = (i + 2).min(bytes.len());
            continue;
        }
        let ch = src[i..].chars().next().unwrap_or(' ');
        out.push(ch);
        i += ch.len_utf8();
    }
    out
}

fn check_web_invariants(
    ws: &WorkspacePaths,
    web_dir: &Path,
    errors: &mut Vec<String>,
) -> Result<()> {
    let apps_dir = web_dir.join("apps");
    if !apps_dir.is_dir() {
        return Ok(());
    }

    let mut portals: BTreeMap<String, PathBuf> = BTreeMap::new();
    for entry in fs::read_dir(&apps_dir)? {
        let entry = entry?;
        if entry.file_type()?.is_dir() {
            let name = entry.file_name().to_string_lossy().into_owned();
            if !name.starts_with('.') {
                portals.insert(name, entry.path());
            }
        }
    }

    let mut pkg_to_portal: BTreeMap<String, String> = BTreeMap::new();
    let mut portal_pkgs: BTreeMap<String, serde_json::Value> = BTreeMap::new();
    for (portal, dir) in &portals {
        let pkg_path = dir.join("package.json");
        if pkg_path.is_file() {
            let content = fs::read_to_string(&pkg_path)?;
            match serde_json::from_str::<serde_json::Value>(&content) {
                Ok(val) => {
                    if let Some(pkg_name) = val.get("name").and_then(serde_json::Value::as_str) {
                        pkg_to_portal.insert(pkg_name.to_owned(), portal.clone());
                    }
                    portal_pkgs.insert(portal.clone(), val);
                }
                Err(err) => {
                    let rel = pkg_path
                        .strip_prefix(&ws.root)
                        .unwrap_or(&pkg_path)
                        .to_string_lossy()
                        .replace('\\', "/");
                    errors.push(format!("invariants: invalid JSON in {rel}: {err}"));
                }
            }
        }
    }

    let norm_services = ws.services_dir().map(|p| normalize_lexical_path(&p));
    let norm_portals: BTreeMap<String, PathBuf> = portals
        .iter()
        .map(|(k, v)| (k.clone(), normalize_lexical_path(v)))
        .collect();

    // 1. Check portal package.json dependencies
    for (portal, val) in &portal_pkgs {
        let portal_dir = &portals[portal];
        let pkg_rel = portal_dir
            .join("package.json")
            .strip_prefix(&ws.root)
            .unwrap_or(portal_dir)
            .to_string_lossy()
            .replace('\\', "/");
        if let Some(obj) = val.as_object() {
            for section in [
                "dependencies",
                "devDependencies",
                "peerDependencies",
                "optionalDependencies",
            ] {
                let Some(deps) = obj.get(section).and_then(serde_json::Value::as_object) else {
                    continue;
                };
                for (dep_name, spec_val) in deps {
                    if let Some(other_portal) = pkg_to_portal.get(dep_name)
                        && other_portal != portal
                    {
                        errors.push(format!(
                            "invariants: {pkg_rel}: web portal '{portal}' must not depend on sibling portal package '{dep_name}'"
                        ));
                    }
                    if let Some(spec) = spec_val.as_str() {
                        let trimmed = spec.trim();
                        let raw_path = trimmed
                            .strip_prefix("file:")
                            .or_else(|| trimmed.strip_prefix("link:"))
                            .or_else(|| trimmed.strip_prefix("portal:"))
                            .or_else(|| {
                                if trimmed.starts_with('.') || trimmed.starts_with('/') {
                                    Some(trimmed)
                                } else {
                                    None
                                }
                            });
                        if let Some(p) = raw_path {
                            let resolved = normalize_lexical_path(&portal_dir.join(p));
                            for (other_portal, norm_other) in &norm_portals {
                                if other_portal != portal && resolved.starts_with(norm_other) {
                                    errors.push(format!(
                                        "invariants: {pkg_rel}: web portal '{portal}' dependency '{dep_name}' ('{trimmed}') crosses into sibling portal '{other_portal}'"
                                    ));
                                }
                            }
                            if let Some(ref srv) = norm_services
                                && resolved.starts_with(srv)
                            {
                                errors.push(format!(
                                    "invariants: {pkg_rel}: web portal '{portal}' dependency '{dep_name}' ('{trimmed}') must not reference services_root"
                                ));
                            }
                        }
                    }
                }
            }
        }
    }

    // 2. Check portal TS/TSX imports and Design-System token discipline
    let import_from_re = Regex::new(
        r#"(?:\bfrom\s+['"]([^'"]+)['"]|^\s*import\s+['"]([^'"]+)['"]|\b(?:import|require)\s*\(\s*['"]([^'"]+)['"]\s*\))"#,
    )
    .expect("valid import regex");
    let arbitrary_color_re = Regex::new(
        r#"(?:bg|text|border|ring|fill|stroke|from|via|to|outline|decoration|accent|caret|divide|placeholder|shadow)-\[(?:#[0-9a-fA-F]{3,8}|rgba?\(|hsla?\(|oklch\()[^\]]*\]"#,
    )
    .expect("valid arbitrary color regex");
    let inline_hex_style_re = Regex::new(
        r##"(?:color|background(?:Color)?|border(?:Color|Top|Right|Bottom|Left)?|outline(?:Color)?|boxShadow|textShadow|fill|stroke)\s*:\s*['"`][^'"`\n]*#[0-9a-fA-F]{3,8}\b"##,
    )
    .expect("valid inline style hex regex");
    let css_hex_re = Regex::new(r#":\s*[^;\n]*#[0-9a-fA-F]{3,8}\b"#).expect("valid css hex regex");

    for (portal, portal_dir) in &portals {
        let src_dir = portal_dir.join("src");
        for entry in WalkDir::new(portal_dir)
            .into_iter()
            .filter_entry(|e| !should_skip_web_dir(e.path()))
        {
            let entry = entry?;
            if !entry.file_type().is_file() {
                continue;
            }
            let path = entry.into_path();
            let Some(ext) = path.extension().and_then(|e| e.to_str()) else {
                continue;
            };
            if !matches!(ext, "ts" | "tsx" | "css") {
                continue;
            }
            let rel = path
                .strip_prefix(&ws.root)
                .unwrap_or(&path)
                .to_string_lossy()
                .replace('\\', "/");
            let raw = fs::read_to_string(&path)?;
            let stripped = strip_js_and_css_comments_preserving_lines(&raw);
            let file_parent = path.parent().unwrap_or(portal_dir);

            if matches!(ext, "ts" | "tsx") {
                for (idx, line) in stripped.lines().enumerate() {
                    let line_no = idx + 1;
                    for cap in import_from_re.captures_iter(line) {
                        let Some(spec_match) =
                            cap.get(1).or_else(|| cap.get(2)).or_else(|| cap.get(3))
                        else {
                            continue;
                        };
                        let spec = spec_match.as_str();
                        for (pkg_name, other_portal) in &pkg_to_portal {
                            if other_portal != portal
                                && (spec == pkg_name || spec.starts_with(&format!("{pkg_name}/")))
                            {
                                errors.push(format!(
                                    "invariants: {rel}:{line_no}: web portal '{portal}' must not import sibling portal package '{spec}'"
                                ));
                            }
                        }
                        if spec.starts_with('.') {
                            let resolved = normalize_lexical_path(&file_parent.join(spec));
                            for (other_portal, norm_other) in &norm_portals {
                                if other_portal != portal && resolved.starts_with(norm_other) {
                                    errors.push(format!(
                                        "invariants: {rel}:{line_no}: web portal '{portal}' must not import from sibling portal '{other_portal}' ('{spec}')"
                                    ));
                                }
                            }
                            if let Some(ref srv) = norm_services
                                && resolved.starts_with(srv)
                            {
                                errors.push(format!(
                                    "invariants: {rel}:{line_no}: web portal '{portal}' must not import directly from services_root ('{spec}')"
                                ));
                            }
                        }
                    }
                }
            }

            if path.starts_with(&src_dir) && !is_web_test_path(&rel) {
                for (idx, line) in stripped.lines().enumerate() {
                    let line_no = idx + 1;
                    if let Some(m) = arbitrary_color_re.find(line) {
                        errors.push(format!(
                            "invariants: {rel}:{line_no}: portal source must use semantic design-system tokens instead of arbitrary color utility '{}'",
                            m.as_str()
                        ));
                    }
                    if matches!(ext, "ts" | "tsx") && inline_hex_style_re.is_match(line) {
                        errors.push(format!(
                            "invariants: {rel}:{line_no}: portal source must use semantic design-system tokens instead of hardcoded inline hex color"
                        ));
                    }
                    if ext == "css" && css_hex_re.is_match(line) {
                        errors.push(format!(
                            "invariants: {rel}:{line_no}: portal stylesheet must use semantic design-system tokens instead of hardcoded hex color"
                        ));
                    }
                }
            }
        }
    }

    Ok(())
}
