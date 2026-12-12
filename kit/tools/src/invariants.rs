use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};

use anyhow::Result;
use regex::Regex;
use serde_yaml_ng::Value as YamlValue;
use walkdir::WalkDir;

use crate::config::WorkspacePaths;
use crate::web_common::{
    expand_tsconfig_dir_placeholder, extract_bundler_config_aliases, extract_module_specifiers,
    extract_runtime_import_specifiers, is_bundler_config_filename, is_js_or_ts_ext, is_markup_ext,
    is_style_ext, is_web_test_file, line_number_at_offset, matches_clean_pkg_or_subpath,
    normalize_lexical_path, should_skip_artifact_dir, strip_js_comments_jsx_safe,
    strip_jsonc_comments_and_trailing_commas,
};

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
    "oidckit",
    "tuikit",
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
    "oidckit",
    "tuikit",
    "envcfg",
    "lettre",
    "redis",
    "serde",
    "serde_json",
];

const FORBIDDEN_INFRA_DEPS: &[&str] = &["axum", "httpkit", "edgekit", "oidckit", "tuikit"];

const FORBIDDEN_PRESENTATION_DEPS: &[&str] = &[
    "sqlx",
    "pgkit",
    "natskit",
    "rediskit",
    "mailkit",
    "oidckit",
    "tuikit",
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
/// 6. When `web_root` is configured: portal/package boundary isolation and design-system token discipline.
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

    if let Some(tui_dir) = ws.tui_dir() {
        if tui_dir.is_dir() {
            check_tui_isolation(ws, &tui_dir, &mut errors)?;
        } else {
            errors.push(format!(
                "invariants: configured tui_root '{}' does not exist",
                tui_dir.display()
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

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum WebUnitKind {
    Portal,
    SharedPackage,
}

#[derive(Debug, Clone)]
struct WebUnit {
    kind: WebUnitKind,
    slug: String,
    dir: PathBuf,
    norm_dir: PathBuf,
    pkg_name: Option<String>,
    pkg_json: Option<serde_json::Value>,
    path_aliases: Vec<(String, Vec<PathBuf>)>,
}

const CSS_NAMED_COLORS: &[&str] = &[
    "aliceblue",
    "antiquewhite",
    "aqua",
    "aquamarine",
    "azure",
    "beige",
    "bisque",
    "black",
    "blanchedalmond",
    "blue",
    "blueviolet",
    "brown",
    "burlywood",
    "cadetblue",
    "chartreuse",
    "chocolate",
    "coral",
    "cornflowerblue",
    "cornsilk",
    "crimson",
    "cyan",
    "darkblue",
    "darkcyan",
    "darkgoldenrod",
    "darkgray",
    "darkgreen",
    "darkgrey",
    "darkkhaki",
    "darkmagenta",
    "darkolivegreen",
    "darkorange",
    "darkorchid",
    "darkred",
    "darksalmon",
    "darkseagreen",
    "darkslateblue",
    "darkslategray",
    "darkslategrey",
    "darkturquoise",
    "darkviolet",
    "deeppink",
    "deepskyblue",
    "dimgray",
    "dimgrey",
    "dodgerblue",
    "firebrick",
    "floralwhite",
    "forestgreen",
    "fuchsia",
    "gainsboro",
    "ghostwhite",
    "gold",
    "goldenrod",
    "gray",
    "green",
    "greenyellow",
    "grey",
    "honeydew",
    "hotpink",
    "indianred",
    "indigo",
    "ivory",
    "khaki",
    "lavender",
    "lavenderblush",
    "lawngreen",
    "lemonchiffon",
    "lightblue",
    "lightcoral",
    "lightcyan",
    "lightgoldenrodyellow",
    "lightgray",
    "lightgreen",
    "lightgrey",
    "lightpink",
    "lightsalmon",
    "lightseagreen",
    "lightskyblue",
    "lightslategray",
    "lightslategrey",
    "lightsteelblue",
    "lightyellow",
    "lime",
    "limegreen",
    "linen",
    "magenta",
    "maroon",
    "mediumaquamarine",
    "mediumblue",
    "mediumorchid",
    "mediumpurple",
    "mediumseagreen",
    "mediumslateblue",
    "mediumspringgreen",
    "mediumturquoise",
    "mediumvioletred",
    "midnightblue",
    "mintcream",
    "mistyrose",
    "moccasin",
    "navajowhite",
    "navy",
    "oldlace",
    "olive",
    "olivedrab",
    "orange",
    "orangered",
    "orchid",
    "palegoldenrod",
    "palegreen",
    "paleturquoise",
    "palevioletred",
    "papayawhip",
    "peachpuff",
    "peru",
    "pink",
    "plum",
    "powderblue",
    "purple",
    "rebeccapurple",
    "red",
    "rosybrown",
    "royalblue",
    "saddlebrown",
    "salmon",
    "sandybrown",
    "seagreen",
    "seashell",
    "sienna",
    "silver",
    "skyblue",
    "slateblue",
    "slategray",
    "slategrey",
    "snow",
    "springgreen",
    "steelblue",
    "tan",
    "teal",
    "thistle",
    "tomato",
    "turquoise",
    "violet",
    "wheat",
    "white",
    "whitesmoke",
    "yellow",
    "yellowgreen",
];

fn is_css_named_color(word: &str) -> bool {
    CSS_NAMED_COLORS
        .binary_search(&word.to_ascii_lowercase().as_str())
        .is_ok()
}

fn rel_posix_from_root(root: &Path, path: &Path) -> String {
    path.strip_prefix(root)
        .unwrap_or(path)
        .to_string_lossy()
        .replace('\\', "/")
}

fn check_web_invariants(
    ws: &WorkspacePaths,
    web_dir: &Path,
    errors: &mut Vec<String>,
) -> Result<()> {
    let web_rel = rel_posix_from_root(&ws.root, web_dir);

    // 1. Validate top-level web_root layout: only `apps/` and `packages/` may contain workspaces or source
    for entry in fs::read_dir(web_dir)? {
        let entry = entry?;
        if !entry.file_type()?.is_dir() {
            continue;
        }
        let name = entry.file_name().to_string_lossy().into_owned();
        if name.starts_with('.') || should_skip_artifact_dir(&entry.path()) {
            continue;
        }
        if !matches!(name.as_str(), "apps" | "packages") {
            let rogue = entry.path();
            let has_code_or_pkg = WalkDir::new(&rogue)
                .into_iter()
                .filter_entry(|e| !should_skip_artifact_dir(e.path()))
                .filter_map(|e| e.ok())
                .any(|e| {
                    e.file_type().is_file()
                        && (e.file_name() == "package.json"
                            || e.path()
                                .extension()
                                .and_then(|x| x.to_str())
                                .is_some_and(|ext| {
                                    is_js_or_ts_ext(ext) || is_style_ext(ext) || is_markup_ext(ext)
                                }))
                });
            if has_code_or_pkg || rogue.join("src").is_dir() {
                errors.push(format!(
                    "invariants: web_root directory '{}' outside 'apps/' and 'packages/' must not contain packages or source code",
                    rel_posix_from_root(&ws.root, &rogue)
                ));
            }
        }
    }

    let apps_dir = web_dir.join("apps");
    if !apps_dir.is_dir() {
        errors.push(format!(
            "invariants: configured web_root '{web_rel}' must define an 'apps/' directory"
        ));
        return Ok(());
    }

    let mut units: Vec<WebUnit> = Vec::new();
    for (container_name, kind) in [
        ("apps", WebUnitKind::Portal),
        ("packages", WebUnitKind::SharedPackage),
    ] {
        let container = web_dir.join(container_name);
        if !container.is_dir() {
            continue;
        }
        let mut entries: Vec<PathBuf> = fs::read_dir(&container)?
            .filter_map(|e| e.ok())
            .filter(|e| {
                e.file_type().is_ok_and(|ft| ft.is_dir())
                    && !e.file_name().to_string_lossy().starts_with('.')
            })
            .map(|e| e.path())
            .collect();
        entries.sort();

        for dir in entries {
            let slug = dir
                .file_name()
                .map(|s| s.to_string_lossy().into_owned())
                .unwrap_or_default();
            let norm_dir = normalize_lexical_path(&dir);
            let pkg_path = dir.join("package.json");
            let mut pkg_name = None;
            let mut pkg_json = None;
            if pkg_path.is_file() {
                let content = fs::read_to_string(&pkg_path)?;
                match serde_json::from_str::<serde_json::Value>(&content) {
                    Ok(val) => {
                        if let Some(n) = val.get("name").and_then(serde_json::Value::as_str) {
                            pkg_name = Some(n.to_owned());
                        }
                        pkg_json = Some(val);
                    }
                    Err(err) => {
                        errors.push(format!(
                            "invariants: invalid JSON in {}: {err}",
                            rel_posix_from_root(&ws.root, &pkg_path)
                        ));
                    }
                }
            }
            units.push(WebUnit {
                kind,
                slug,
                dir,
                norm_dir,
                pkg_name,
                pkg_json,
                path_aliases: Vec::new(),
            });
        }
    }

    let portal_count = units
        .iter()
        .filter(|u| u.kind == WebUnitKind::Portal)
        .count();
    if portal_count == 0 {
        errors.push(format!(
            "invariants: '{web_rel}/apps' defines no portal directories"
        ));
        return Ok(());
    }

    let norm_services = ws.services_dir().map(|p| normalize_lexical_path(&p));
    let canon_services = ws.services_dir().and_then(|p| p.canonicalize().ok());
    let norm_web = normalize_lexical_path(web_dir);
    let norm_kit = normalize_lexical_path(&ws.kit_dir());

    // 1b. Validate root `web/package.json`, `web/pnpm-workspace.yaml`, and loose root files (`web/*.ts`, etc.)
    check_web_root_configs_and_files(
        ws,
        web_dir,
        &norm_web,
        &norm_kit,
        &units,
        norm_services.as_deref(),
        canon_services.as_deref(),
        errors,
    )?;

    let is_forbidden_unit_edge = |from: &WebUnit, target: &WebUnit| -> bool {
        match from.kind {
            WebUnitKind::Portal => target.kind == WebUnitKind::Portal && target.slug != from.slug,
            WebUnitKind::SharedPackage => target.kind == WebUnitKind::Portal,
        }
    };

    // 2. Inspect tsconfig*.json and bundler *.config.* inside every unit, checking escapes and collecting path aliases
    for i in 0..units.len() {
        let unit_dir = units[i].dir.clone();
        let mut tsconfig_paths = Vec::new();
        let mut bundler_cfg_paths = Vec::new();
        for entry in WalkDir::new(&unit_dir)
            .into_iter()
            .filter_entry(|e| !should_skip_artifact_dir(e.path()))
        {
            let entry = entry?;
            if entry.file_type().is_file() {
                let fname = entry.file_name().to_string_lossy();
                if fname == "tsconfig.json"
                    || (fname.starts_with("tsconfig.") && fname.ends_with(".json"))
                {
                    tsconfig_paths.push(entry.into_path());
                } else if is_bundler_config_filename(&fname) {
                    bundler_cfg_paths.push(entry.into_path());
                }
            }
        }
        tsconfig_paths.sort();
        bundler_cfg_paths.sort();

        let mut collected_aliases: Vec<(String, Vec<PathBuf>)> = Vec::new();
        for bcfg_path in bundler_cfg_paths {
            let bcfg_dir = bcfg_path.parent().unwrap_or(&unit_dir);
            let raw = fs::read_to_string(&bcfg_path)?;
            for (alias_prefix, resolved_target) in extract_bundler_config_aliases(&raw, bcfg_dir) {
                collected_aliases.push((alias_prefix, vec![resolved_target]));
            }
        }

        for cfg_path in tsconfig_paths {
            let cfg_rel = rel_posix_from_root(&ws.root, &cfg_path);
            let cfg_dir = cfg_path.parent().unwrap_or(&unit_dir);
            let raw = fs::read_to_string(&cfg_path)?;
            let cleaned = strip_jsonc_comments_and_trailing_commas(&raw);
            let val: serde_json::Value = match serde_json::from_str(&cleaned) {
                Ok(v) => v,
                Err(err) => {
                    errors.push(format!(
                        "invariants: invalid JSON/JSONC in {cfg_rel}: {err}"
                    ));
                    continue;
                }
            };
            let Some(obj) = val.as_object() else {
                continue;
            };

            let mut check_target = |field: &str, raw_target: &str, base: &Path| {
                let expanded = expand_tsconfig_dir_placeholder(raw_target, cfg_dir);
                let prefix = expanded.split('*').next().unwrap_or(&expanded);
                let joined = if Path::new(prefix).is_absolute() {
                    PathBuf::from(prefix)
                } else {
                    base.join(prefix)
                };
                check_resolved_path_against_boundaries(
                    &units[i],
                    &units,
                    &is_forbidden_unit_edge,
                    norm_services.as_deref(),
                    canon_services.as_deref(),
                    &joined,
                    &format!("{cfg_rel} (`{field}`: '{raw_target}')"),
                    errors,
                );
            };

            if let Some(ext) = obj.get("extends") {
                if let Some(s) = ext.as_str()
                    && (s.starts_with('.') || s.starts_with('/') || s.contains(".."))
                {
                    check_target("extends", s, cfg_dir);
                } else if let Some(arr) = ext.as_array() {
                    for s in arr.iter().filter_map(serde_json::Value::as_str) {
                        if s.starts_with('.') || s.starts_with('/') || s.contains("..") {
                            check_target("extends", s, cfg_dir);
                        }
                    }
                }
            }
            if let Some(refs) = obj.get("references").and_then(serde_json::Value::as_array) {
                for r in refs {
                    if let Some(p) = r.get("path").and_then(serde_json::Value::as_str) {
                        check_target("references", p, cfg_dir);
                    }
                }
            }
            for list_field in ["include", "files", "exclude"] {
                if let Some(arr) = obj.get(list_field).and_then(serde_json::Value::as_array) {
                    for item in arr.iter().filter_map(serde_json::Value::as_str) {
                        check_target(list_field, item, cfg_dir);
                    }
                }
            }
            if let Some(co) = obj
                .get("compilerOptions")
                .and_then(serde_json::Value::as_object)
            {
                let mut paths_base = cfg_dir.to_path_buf();
                if let Some(base_url) = co.get("baseUrl").and_then(serde_json::Value::as_str) {
                    check_target("compilerOptions.baseUrl", base_url, cfg_dir);
                    paths_base = cfg_dir.join(expand_tsconfig_dir_placeholder(base_url, cfg_dir));
                }
                for single in ["rootDir", "outDir"] {
                    if let Some(s) = co.get(single).and_then(serde_json::Value::as_str) {
                        check_target(&format!("compilerOptions.{single}"), s, cfg_dir);
                    }
                }
                for arr_f in ["rootDirs", "typeRoots"] {
                    if let Some(arr) = co.get(arr_f).and_then(serde_json::Value::as_array) {
                        for s in arr.iter().filter_map(serde_json::Value::as_str) {
                            check_target(&format!("compilerOptions.{arr_f}"), s, cfg_dir);
                        }
                    }
                }
                if let Some(paths_map) = co.get("paths").and_then(serde_json::Value::as_object) {
                    for (alias_key, targets_val) in paths_map {
                        let alias_prefix =
                            alias_key.split('*').next().unwrap_or(alias_key).to_owned();
                        let mut resolved_targets = Vec::new();
                        if let Some(arr) = targets_val.as_array() {
                            for t in arr.iter().filter_map(serde_json::Value::as_str) {
                                check_target("compilerOptions.paths", t, &paths_base);
                                let expanded_t = expand_tsconfig_dir_placeholder(t, cfg_dir);
                                let t_prefix = expanded_t.split('*').next().unwrap_or(&expanded_t);
                                resolved_targets.push(paths_base.join(t_prefix));
                            }
                        }
                        if !alias_prefix.is_empty() && !resolved_targets.is_empty() {
                            collected_aliases.push((alias_prefix, resolved_targets));
                        }
                    }
                }
            }
        }
        units[i].path_aliases = collected_aliases;
    }

    // 3. Check package.json dependencies, workspace/npm aliases, overrides, and file/link paths
    for unit in &units {
        let Some(ref val) = unit.pkg_json else {
            continue;
        };
        let Some(obj) = val.as_object() else {
            continue;
        };
        let pkg_rel = rel_posix_from_root(&ws.root, &unit.dir.join("package.json"));

        let mut dep_entries: Vec<(String, String)> = Vec::new();
        for section in [
            "dependencies",
            "devDependencies",
            "peerDependencies",
            "optionalDependencies",
        ] {
            if let Some(deps) = obj.get(section).and_then(serde_json::Value::as_object) {
                for (k, v) in deps {
                    if let Some(s) = v.as_str() {
                        dep_entries.push((k.clone(), s.trim().to_owned()));
                    }
                }
            }
        }
        collect_json_override_entries(obj.get("overrides"), &mut dep_entries);
        collect_json_override_entries(obj.get("resolutions"), &mut dep_entries);
        collect_json_override_entries(
            obj.get("pnpm")
                .and_then(serde_json::Value::as_object)
                .and_then(|p| p.get("overrides")),
            &mut dep_entries,
        );

        for (dep_name, spec) in dep_entries {
            let aliased_pkg = extract_aliased_pkg_name(&dep_name, &spec);
            for other in &units {
                if is_forbidden_unit_edge(unit, other)
                    && let Some(ref other_pkg) = other.pkg_name
                    && (dep_name == *other_pkg || aliased_pkg == Some(other_pkg.as_str()))
                {
                    errors.push(format!(
                        "invariants: {pkg_rel}: web {} '{}' must not depend on portal package '{}' (via '{dep_name}': '{spec}')",
                        unit_label(unit.kind),
                        unit.slug,
                        other_pkg
                    ));
                }
            }

            if let Some(raw_p) = extract_local_path_spec(&spec) {
                let joined = if Path::new(raw_p).is_absolute() {
                    PathBuf::from(raw_p)
                } else {
                    unit.dir.join(raw_p)
                };
                check_resolved_path_against_boundaries(
                    unit,
                    &units,
                    &is_forbidden_unit_edge,
                    norm_services.as_deref(),
                    canon_services.as_deref(),
                    &joined,
                    &format!("{pkg_rel} (dependency '{dep_name}': '{spec}')"),
                    errors,
                );
            }
        }
    }

    // 4. Scan all source, stylesheet, and HTML files across every unit (raw fail-closed for imports)
    let html_asset_re =
        Regex::new(r#"\b(?:src|href)\s*=\s*['"]([^'"]+)['"]"#).expect("valid html asset regex");
    let css_block_comment_re = Regex::new(r"(?s)/\*.*?\*/").expect("valid css block comment regex");
    let ds_pkg = ws.project.web.design_systems_package.as_str();

    for unit in &units {
        let mut portal_imports_design_systems = false;

        for entry in WalkDir::new(&unit.dir)
            .into_iter()
            .filter_entry(|e| !should_skip_artifact_dir(e.path()))
        {
            let entry = entry?;
            if !entry.file_type().is_file() {
                continue;
            }
            let path = entry.into_path();
            let Some(ext) = path.extension().and_then(|e| e.to_str()) else {
                continue;
            };
            let is_code = is_js_or_ts_ext(ext);
            let is_style = is_style_ext(ext);
            let is_html = is_markup_ext(ext);
            if !(is_code || is_style || is_html) {
                continue;
            }
            let is_bundler_cfg = path
                .file_name()
                .and_then(|n| n.to_str())
                .is_some_and(is_bundler_config_filename);

            let rel = rel_posix_from_root(&ws.root, &path);
            let raw = fs::read_to_string(&path)?;
            let file_parent = path.parent().unwrap_or(&unit.dir);

            // 4a. Module & asset import isolation
            let mut specifiers = if is_html {
                let mut v = Vec::new();
                for cap in html_asset_re.captures_iter(&raw) {
                    if let Some(m) = cap.get(1) {
                        let s = m.as_str().trim();
                        if !s.starts_with('#')
                            && !s.starts_with("http://")
                            && !s.starts_with("https://")
                            && !s.starts_with("data:")
                            && !s.starts_with("mailto:")
                        {
                            v.push((line_number_at_offset(&raw, m.start()), s.to_owned()));
                        }
                    }
                }
                v
            } else {
                extract_module_specifiers(&raw, is_style, is_bundler_cfg)
            };
            specifiers.sort();
            specifiers.dedup();

            if !is_web_test_file(&rel) && (is_code || is_style) {
                let runtime_src = if is_code {
                    strip_js_comments_jsx_safe(&raw)
                } else {
                    css_block_comment_re.replace_all(&raw, " ").into_owned()
                };
                if extract_runtime_import_specifiers(&runtime_src, is_style)
                    .iter()
                    .any(|(_, spec)| matches_clean_pkg_or_subpath(spec, ds_pkg))
                {
                    portal_imports_design_systems = true;
                }
            }

            for (line_no, spec) in specifiers {
                for other in &units {
                    if is_forbidden_unit_edge(unit, other)
                        && let Some(ref other_pkg) = other.pkg_name
                        && (spec == *other_pkg || spec.starts_with(&format!("{other_pkg}/")))
                    {
                        errors.push(format!(
                            "invariants: {rel}:{line_no}: web {} '{}' must not import portal package '{spec}'",
                            unit_label(unit.kind),
                            unit.slug
                        ));
                    }
                }

                let mut candidate_paths = Vec::new();
                if spec.starts_with('.') || spec.contains("..") {
                    candidate_paths.push(file_parent.join(&spec));
                } else if spec.starts_with('/') && !is_html {
                    candidate_paths.push(PathBuf::from(&spec));
                }
                for (alias_prefix, targets) in &unit.path_aliases {
                    if alias_prefix.ends_with('/') {
                        if let Some(rest) = spec.strip_prefix(alias_prefix.as_str()) {
                            for t in targets {
                                candidate_paths.push(t.join(rest));
                            }
                        }
                    } else if spec == *alias_prefix {
                        for t in targets {
                            candidate_paths.push(t.clone());
                        }
                    }
                }

                for joined in candidate_paths {
                    check_resolved_path_against_boundaries(
                        unit,
                        &units,
                        &is_forbidden_unit_edge,
                        norm_services.as_deref(),
                        canon_services.as_deref(),
                        &joined,
                        &format!("{rel}:{line_no} ('{spec}')"),
                        errors,
                    );
                }
            }

            // 4b. Design-system token discipline on all non-test files across the portal/package
            if !is_web_test_file(&rel) {
                check_design_system_tokens(&raw, &rel, is_code, is_style, is_html, errors);
            }
        }

        if unit.kind == WebUnitKind::Portal
            && unit.dir.join("src").is_dir()
            && !portal_imports_design_systems
        {
            errors.push(format!(
                "invariants: web portal '{}' ('{}') must import '{ds_pkg}' so the `@theme` default-palette reset and semantic tokens are active",
                unit.slug,
                rel_posix_from_root(&ws.root, &unit.dir)
            ));
        }
    }

    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn check_web_root_configs_and_files(
    ws: &WorkspacePaths,
    web_dir: &Path,
    norm_web: &Path,
    norm_kit: &Path,
    units: &[WebUnit],
    norm_services: Option<&Path>,
    canon_services: Option<&Path>,
    errors: &mut Vec<String>,
) -> Result<()> {
    let root_pkg = web_dir.join("package.json");
    if root_pkg.is_file() {
        let pkg_rel = rel_posix_from_root(&ws.root, &root_pkg);
        let raw = fs::read_to_string(&root_pkg)?;
        match serde_json::from_str::<serde_json::Value>(&raw) {
            Err(err) => errors.push(format!("invariants: invalid JSON in {pkg_rel}: {err}")),
            Ok(val) => {
                if let Some(obj) = val.as_object() {
                    let pkg_mgr_re = Regex::new(r"^pnpm@\d+\.\d+\.\d+(?:\+[A-Za-z0-9._-]+)?$")
                        .expect("valid packageManager regex");
                    let pm_val = obj
                        .get("packageManager")
                        .and_then(serde_json::Value::as_str)
                        .map(str::trim);
                    if !pm_val.is_some_and(|s| pkg_mgr_re.is_match(s)) {
                        errors.push(format!(
                            "invariants: {pkg_rel}: root web package.json must pin an exact `packageManager` (`\"pnpm@X.Y.Z\"`)"
                        ));
                    } else if let Some(web_pm) = pm_val {
                        let kit_ts_pkg = ws.kit_dir().join("typescript").join("package.json");
                        if kit_ts_pkg.is_file()
                            && let Ok(kit_raw) = fs::read_to_string(&kit_ts_pkg)
                            && let Ok(kit_json) =
                                serde_json::from_str::<serde_json::Value>(&kit_raw)
                            && let Some(kit_pm) = kit_json
                                .get("packageManager")
                                .and_then(serde_json::Value::as_str)
                                .map(str::trim)
                            && !kit_pm.is_empty()
                            && kit_pm != web_pm
                        {
                            errors.push(format!(
                                "invariants: {pkg_rel}: `packageManager` ('{web_pm}') must match kit/typescript/package.json ('{kit_pm}')"
                            ));
                        }
                    }

                    if let Some(ws_field) = obj.get("workspaces") {
                        let patterns: Vec<&str> = match ws_field {
                            serde_json::Value::Array(arr) => {
                                arr.iter().filter_map(serde_json::Value::as_str).collect()
                            }
                            serde_json::Value::Object(m) => m
                                .get("packages")
                                .and_then(serde_json::Value::as_array)
                                .map(|arr| {
                                    arr.iter().filter_map(serde_json::Value::as_str).collect()
                                })
                                .unwrap_or_default(),
                            _ => Vec::new(),
                        };
                        for pat in patterns {
                            let prefix =
                                pat.trim_start_matches('!').split('*').next().unwrap_or(pat);
                            let norm = normalize_lexical_path(&web_dir.join(prefix));
                            if !norm.starts_with(norm_web) && !norm.starts_with(norm_kit) {
                                errors.push(format!(
                                    "invariants: {pkg_rel}: `workspaces` entry '{pat}' escapes web_root and kit_root"
                                ));
                            }
                            if norm_services.is_some_and(|srv| norm.starts_with(srv)) {
                                errors.push(format!(
                                    "invariants: {pkg_rel}: `workspaces` entry '{pat}' must not reference services_root"
                                ));
                            }
                        }
                    }

                    let mut root_entries: Vec<(String, String)> = Vec::new();
                    for sec in [
                        "dependencies",
                        "devDependencies",
                        "peerDependencies",
                        "optionalDependencies",
                    ] {
                        if let Some(m) = obj.get(sec).and_then(serde_json::Value::as_object) {
                            for (k, v) in m {
                                if let Some(s) = v.as_str() {
                                    root_entries.push((k.clone(), s.trim().to_owned()));
                                }
                            }
                        }
                    }
                    collect_json_override_entries(obj.get("overrides"), &mut root_entries);
                    collect_json_override_entries(obj.get("resolutions"), &mut root_entries);
                    collect_json_override_entries(
                        obj.get("pnpm")
                            .and_then(serde_json::Value::as_object)
                            .and_then(|p| p.get("overrides")),
                        &mut root_entries,
                    );

                    for (dep_name, spec) in root_entries {
                        check_web_root_spec_target(
                            web_dir,
                            &pkg_rel,
                            &dep_name,
                            &spec,
                            norm_web,
                            norm_kit,
                            units,
                            norm_services,
                            canon_services,
                            errors,
                        );
                    }
                }
            }
        }
    }

    let pnpm_ws = web_dir.join("pnpm-workspace.yaml");
    if pnpm_ws.is_file() {
        let ws_rel = rel_posix_from_root(&ws.root, &pnpm_ws);
        let raw = fs::read_to_string(&pnpm_ws)?;
        match serde_yaml_ng::from_str::<YamlValue>(&raw) {
            Err(err) => errors.push(format!("invariants: invalid YAML in {ws_rel}: {err}")),
            Ok(doc) => {
                if let Some(map) = doc.as_mapping() {
                    if let Some(pkgs) = map
                        .get(YamlValue::String("packages".to_owned()))
                        .and_then(YamlValue::as_sequence)
                    {
                        for item in pkgs.iter().filter_map(YamlValue::as_str) {
                            let prefix = item
                                .trim_start_matches('!')
                                .split('*')
                                .next()
                                .unwrap_or(item);
                            let norm = normalize_lexical_path(&web_dir.join(prefix));
                            if !norm.starts_with(norm_web) && !norm.starts_with(norm_kit) {
                                errors.push(format!(
                                    "invariants: {ws_rel}: `packages` entry '{item}' escapes web_root and kit_root"
                                ));
                            }
                            if norm_services.is_some_and(|srv| norm.starts_with(srv)) {
                                errors.push(format!(
                                    "invariants: {ws_rel}: `packages` entry '{item}' must not reference services_root"
                                ));
                            }
                        }
                    }
                    let mut yaml_entries = Vec::new();
                    for field in ["overrides", "catalog", "catalogs"] {
                        if let Some(v) = map.get(YamlValue::String(field.to_owned())) {
                            collect_yaml_override_entries(v, &mut yaml_entries);
                        }
                    }
                    for (dep_name, spec) in yaml_entries {
                        check_web_root_spec_target(
                            web_dir,
                            &ws_rel,
                            &dep_name,
                            &spec,
                            norm_web,
                            norm_kit,
                            units,
                            norm_services,
                            canon_services,
                            errors,
                        );
                    }
                }
            }
        }
    }

    // Scan loose code/style/html files directly inside `web_dir` (e.g. `web/tailwind.preset.ts`)
    for entry in fs::read_dir(web_dir)? {
        let entry = entry?;
        if !entry.file_type()?.is_file() {
            continue;
        }
        let path = entry.path();
        let Some(ext) = path.extension().and_then(|e| e.to_str()) else {
            continue;
        };
        let is_code = is_js_or_ts_ext(ext);
        let is_style = is_style_ext(ext);
        let is_html = is_markup_ext(ext);
        if !(is_code || is_style || is_html) {
            continue;
        }
        let is_bundler_cfg = path
            .file_name()
            .and_then(|n| n.to_str())
            .is_some_and(is_bundler_config_filename);
        let rel = rel_posix_from_root(&ws.root, &path);
        let raw = fs::read_to_string(&path)?;

        if !is_html {
            for (line_no, spec) in extract_module_specifiers(&raw, is_style, is_bundler_cfg) {
                for u in units.iter().filter(|u| u.kind == WebUnitKind::Portal) {
                    if let Some(ref p_pkg) = u.pkg_name
                        && (spec == *p_pkg || spec.starts_with(&format!("{p_pkg}/")))
                    {
                        errors.push(format!(
                            "invariants: {rel}:{line_no}: root web file must not import portal package '{spec}'"
                        ));
                    }
                }
                if spec.starts_with('.') || spec.starts_with('/') || spec.contains("..") {
                    let joined = if Path::new(&spec).is_absolute() {
                        PathBuf::from(&spec)
                    } else {
                        web_dir.join(&spec)
                    };
                    let norm = normalize_lexical_path(&joined);
                    for u in units.iter().filter(|u| u.kind == WebUnitKind::Portal) {
                        if norm.starts_with(&u.norm_dir) {
                            errors.push(format!(
                                "invariants: {rel}:{line_no} ('{spec}'): root web file must not import from portal '{}'",
                                u.slug
                            ));
                        }
                    }
                    if norm_services.is_some_and(|srv| norm.starts_with(srv)) {
                        errors.push(format!(
                            "invariants: {rel}:{line_no} ('{spec}'): root web file must not reference services_root"
                        ));
                    }
                }
            }
        }

        if !is_web_test_file(&rel) {
            check_design_system_tokens(&raw, &rel, is_code, is_style, is_html, errors);
        }
    }

    Ok(())
}

fn collect_yaml_override_entries(val: &YamlValue, out: &mut Vec<(String, String)>) {
    if let Some(map) = val.as_mapping() {
        for (k, v) in map {
            let key = k.as_str().unwrap_or("entry").to_owned();
            if let Some(s) = v.as_str() {
                out.push((key, s.trim().to_owned()));
            } else {
                collect_yaml_override_entries(v, out);
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn check_web_root_spec_target(
    web_dir: &Path,
    file_rel: &str,
    dep_name: &str,
    spec: &str,
    norm_web: &Path,
    norm_kit: &Path,
    units: &[WebUnit],
    norm_services: Option<&Path>,
    canon_services: Option<&Path>,
    errors: &mut Vec<String>,
) {
    let aliased = extract_aliased_pkg_name(dep_name, spec);
    for u in units.iter().filter(|u| u.kind == WebUnitKind::Portal) {
        if let Some(ref p_pkg) = u.pkg_name
            && (dep_name == *p_pkg || aliased == Some(p_pkg.as_str()))
        {
            errors.push(format!(
                "invariants: {file_rel}: root web manifest must not link or override portal package '{p_pkg}' (via '{dep_name}': '{spec}')"
            ));
        }
    }
    if let Some(raw_p) = extract_local_path_spec(spec) {
        let joined = if Path::new(raw_p).is_absolute() {
            PathBuf::from(raw_p)
        } else {
            web_dir.join(raw_p)
        };
        let norm = normalize_lexical_path(&joined);
        let canon = canonicalize_with_existing_ancestor(&joined);
        for u in units.iter().filter(|u| u.kind == WebUnitKind::Portal) {
            let sym_hit = match (&canon, u.dir.canonicalize().ok()) {
                (Some(c), Some(uc)) => c.starts_with(&uc),
                _ => false,
            };
            if norm.starts_with(&u.norm_dir) || sym_hit {
                errors.push(format!(
                    "invariants: {file_rel} ('{dep_name}': '{spec}'): root web manifest must not reference portal '{}'",
                    u.slug
                ));
            }
        }
        let srv_sym = match (&canon, canon_services) {
            (Some(c), Some(sc)) => c.starts_with(sc),
            _ => false,
        };
        if norm_services.is_some_and(|srv| norm.starts_with(srv)) || srv_sym {
            errors.push(format!(
                "invariants: {file_rel} ('{dep_name}': '{spec}'): root web manifest must not reference services_root"
            ));
        } else if !norm.starts_with(norm_web) && !norm.starts_with(norm_kit) {
            errors.push(format!(
                "invariants: {file_rel} ('{dep_name}': '{spec}'): path escapes web_root and kit_root"
            ));
        }
    }
}

fn unit_label(kind: WebUnitKind) -> &'static str {
    match kind {
        WebUnitKind::Portal => "portal",
        WebUnitKind::SharedPackage => "shared package",
    }
}

fn collect_json_override_entries(val: Option<&serde_json::Value>, out: &mut Vec<(String, String)>) {
    let Some(v) = val else {
        return;
    };
    if let Some(map) = v.as_object() {
        for (k, child) in map {
            if let Some(s) = child.as_str() {
                out.push((k.clone(), s.trim().to_owned()));
            } else {
                collect_json_override_entries(Some(child), out);
            }
        }
    }
}

fn extract_aliased_pkg_name<'a>(_dep_name: &'a str, spec: &'a str) -> Option<&'a str> {
    let rest = spec
        .strip_prefix("workspace:")
        .or_else(|| spec.strip_prefix("npm:"))?
        .trim();
    if rest.is_empty()
        || rest.starts_with('.')
        || rest.starts_with('/')
        || matches!(rest, "*" | "^" | "~")
        || rest.starts_with('^')
        || rest.starts_with('~')
        || rest.chars().next().is_some_and(|c| c.is_ascii_digit())
    {
        return None;
    }
    if let Some(after_at) = rest.strip_prefix('@') {
        if let Some((scope_pkg, _ver)) = after_at.split_once('@') {
            return Some(&rest[..1 + scope_pkg.len()]);
        }
        return Some(rest);
    }
    if let Some((pkg, _ver)) = rest.split_once('@')
        && !pkg.is_empty()
    {
        return Some(pkg);
    }
    Some(rest)
}

fn extract_local_path_spec(spec: &str) -> Option<&str> {
    let trimmed = spec.trim();
    if let Some(p) = trimmed
        .strip_prefix("git+file:")
        .or_else(|| trimmed.strip_prefix("file:"))
        .or_else(|| trimmed.strip_prefix("link:"))
        .or_else(|| trimmed.strip_prefix("portal:"))
    {
        return Some(p);
    }
    if let Some(ws_rest) = trimmed.strip_prefix("workspace:")
        && (ws_rest.starts_with('.') || ws_rest.starts_with('/') || ws_rest.contains(".."))
    {
        return Some(ws_rest);
    }
    if trimmed.starts_with('.') || trimmed.starts_with('/') {
        return Some(trimmed);
    }
    None
}

fn canonicalize_with_existing_ancestor(path: &Path) -> Option<PathBuf> {
    let mut probe = path;
    let mut tail = Vec::new();
    while !probe.exists() {
        if let Some(name) = probe.file_name() {
            tail.push(name.to_owned());
        }
        match probe.parent() {
            Some(p) if !p.as_os_str().is_empty() => probe = p,
            _ => break,
        }
    }
    let mut canon = probe.canonicalize().ok()?;
    for seg in tail.into_iter().rev() {
        canon.push(seg);
    }
    Some(normalize_lexical_path(&canon))
}

#[allow(clippy::too_many_arguments)]
fn check_resolved_path_against_boundaries(
    unit: &WebUnit,
    all_units: &[WebUnit],
    is_forbidden_edge: &dyn Fn(&WebUnit, &WebUnit) -> bool,
    norm_services: Option<&Path>,
    canon_services: Option<&Path>,
    joined: &Path,
    site_label: &str,
    errors: &mut Vec<String>,
) {
    let norm = normalize_lexical_path(joined);
    let canon = canonicalize_with_existing_ancestor(joined);

    for other in all_units {
        if !is_forbidden_edge(unit, other) {
            continue;
        }
        let lexical_hit = norm.starts_with(&other.norm_dir);
        let symlink_hit = match (&canon, other.dir.canonicalize().ok()) {
            (Some(c), Some(other_c)) => c.starts_with(&other_c),
            _ => false,
        };
        if lexical_hit || symlink_hit {
            errors.push(format!(
                "invariants: {site_label}: web {} '{}' must not reference portal '{}'",
                unit_label(unit.kind),
                unit.slug,
                other.slug
            ));
        }
    }

    let services_lexical_hit = norm_services.is_some_and(|srv| norm.starts_with(srv));
    let services_symlink_hit = match (&canon, canon_services) {
        (Some(c), Some(srv_c)) => c.starts_with(srv_c),
        _ => false,
    };
    if services_lexical_hit || services_symlink_hit {
        errors.push(format!(
            "invariants: {site_label}: web {} '{}' must not reference services_root",
            unit_label(unit.kind),
            unit.slug
        ));
    }
}

fn check_design_system_tokens(
    raw: &str,
    rel: &str,
    is_code: bool,
    is_style: bool,
    is_html: bool,
    errors: &mut Vec<String>,
) {
    let tw_default_palette_re = Regex::new(
        r"\b(?:[a-z0-9-]+:)*(?:bg|text|border(?:-[trblxyse])?|ring(?:-offset)?|outline|fill|stroke|from|via|to|divide|accent|caret|decoration|placeholder|shadow)-(?:(?:slate|gray|zinc|neutral|stone|red|orange|amber|yellow|lime|green|emerald|teal|cyan|sky|blue|indigo|violet|purple|fuchsia|pink|rose)-(?:50|[1-9]00|950)(?:/[0-9]+)?|(?:white|black)(?:/[0-9]+)?)\b",
    )
    .expect("valid tw default palette regex");
    let tw_dynamic_palette_re = Regex::new(
        r"\b(?:[a-z0-9-]+:)*(?:bg|text|border(?:-[trblxyse])?|ring(?:-offset)?|outline|fill|stroke|from|via|to|divide|accent|caret|decoration|placeholder|shadow)-\$\{[^}\n]+\}-(?:50|[1-9]00|950)(?:/[0-9]+)?\b",
    )
    .expect("valid tw dynamic palette regex");

    let bracket_token_re =
        Regex::new(r"([A-Za-z0-9_:-]*)\[([^\]\n]+)\]").expect("valid bracket token regex");
    let hex_in_text_re = Regex::new(r"#[0-9a-fA-F]{3,8}\b").expect("valid hex regex");
    let color_fn_re =
        Regex::new(r"\b(?:rgba?|hsla?|oklch|oklab|hwb|lab|lch|color|color-mix)\s*\(\s*([^)]*)")
            .expect("valid color fn regex");
    let color_utility_prefix_re = Regex::new(
        r"(?:^|:)(?:bg|text|border(?:-[trblxyse])?|ring(?:-offset)?|outline|fill|stroke|from|via|to|divide|accent|caret|decoration|placeholder|shadow)-$",
    )
    .expect("valid color utility prefix regex");
    let arbitrary_css_prop_re = Regex::new(
        r"^(?:color|background(?:-color)?|border(?:-(?:top|right|bottom|left))?(?:-color)?|outline(?:-color)?|fill|stroke):(.+)$",
    )
    .expect("valid arbitrary css prop regex");

    let code_no_comments = if is_code {
        strip_js_comments_jsx_safe(raw)
    } else if is_html {
        let html_comment_re = Regex::new(r"(?s)<!--.*?-->").expect("valid html comment regex");
        html_comment_re
            .replace_all(raw, |caps: &regex::Captures<'_>| {
                caps[0]
                    .chars()
                    .map(|c| if c == '\n' { '\n' } else { ' ' })
                    .collect::<String>()
            })
            .into_owned()
    } else {
        raw.to_owned()
    };

    // Blank ONLY the `content="..."` attribute inside `<meta ... name="theme-color" ...>` tags
    // (preserving exact byte offsets and line numbers so sibling styles on minified HTML lines are still scanned).
    let code_sanitized = blank_theme_color_meta_content(&code_no_comments);

    for (idx, line) in code_sanitized.lines().enumerate() {
        let line_no = idx + 1;
        if let Some(m) = tw_default_palette_re.find(line) {
            errors.push(format!(
                "invariants: {rel}:{line_no}: portal source must use semantic design-system tokens instead of default Tailwind palette class '{}'",
                m.as_str()
            ));
        }
        if let Some(m) = tw_dynamic_palette_re.find(line) {
            errors.push(format!(
                "invariants: {rel}:{line_no}: portal source must use semantic design-system tokens instead of interpolated Tailwind palette class '{}'",
                m.as_str()
            ));
        }

        for cap in bracket_token_re.captures_iter(line) {
            let full = cap.get(0).map(|m| m.as_str()).unwrap_or("");
            let prefix = cap.get(1).map(|m| m.as_str()).unwrap_or("");
            let inside = cap.get(2).map(|m| m.as_str()).unwrap_or("").trim();

            let has_hex = hex_in_text_re.is_match(inside);
            let has_raw_color_fn = color_fn_re
                .captures_iter(inside)
                .any(|c| !c[1].trim_start().starts_with("var(--"));
            let has_named_color = (color_utility_prefix_re.is_match(prefix)
                && is_css_named_color(inside))
                || arbitrary_css_prop_re
                    .captures(inside)
                    .is_some_and(|c| is_css_named_color(c[1].trim()));

            if has_hex || has_raw_color_fn || has_named_color {
                errors.push(format!(
                    "invariants: {rel}:{line_no}: portal source must use semantic design-system tokens instead of arbitrary color utility '{full}'"
                ));
            }
        }
    }

    if is_code || is_html {
        let quoted_literal_re = Regex::new(
            r#"(?s)(?:'((?:\\.|[^'\\\n])*)'|"((?:\\.|[^"\\\n])*)"|`((?:\\.|[^`\\])*)`)"#,
        )
        .expect("valid quoted/template literal regex");
        let inline_style_named_re = Regex::new(
            r#"(?:['"`]--[A-Za-z0-9_-]+['"`]|\b(?:color|background(?:Color)?|border(?:(?:Top|Right|Bottom|Left)?Color)?|outline(?:Color)?|fill|stroke|caretColor|accentColor|textDecorationColor))\s*:\s*['"`]([A-Za-z]+)['"`]"#,
        )
        .expect("valid inline style named color regex");
        let native_color_attr_re = Regex::new(
            r#"\b(?:fill|stroke|color|bgcolor)\s*=\s*(?:\{\s*)?['"`]([A-Za-z]+)['"`](?:\s*\})?"#,
        )
        .expect("valid native color attr regex");
        let exempt_attr_prefix_re =
            Regex::new(r"(?:\b(?:xlink:)?href|\b(?:data|aria)-[A-Za-z0-9_-]+)\s*=\s*(?:\{\s*)?$")
                .expect("valid exempt attr prefix regex");
        let exempt_selector_call_re =
            Regex::new(r"\b(?:querySelector(?:All)?|closest|matches|getElementById)\s*\(\s*$")
                .expect("valid selector call regex");
        let css_template_decl_re = Regex::new(
            r"(?im)(?:^|[;\n{])\s*(?:--[A-Za-z0-9_-]+|\$[A-Za-z0-9_-]+|color|background(?:-color|-image)?|border(?:-(?:top|right|bottom|left))?(?:-color)?|outline(?:-color)?|fill|stroke|box-shadow|text-shadow)\s*:",
        )
        .expect("valid css template decl regex");

        // Blank `[...]` bracket utilities in-place (preserving exact byte offsets and newlines)
        let code_without_brackets = bracket_token_re
            .replace_all(&code_sanitized, |caps: &regex::Captures<'_>| {
                " ".repeat(caps[0].len())
            })
            .into_owned();

        // 1. Quoted strings and multiline template literals (`'...'`, `"..."`, `` `...` ``)
        for lit_cap in quoted_literal_re.captures_iter(&code_without_brackets) {
            let Some(whole_m) = lit_cap.get(0) else {
                continue;
            };
            let is_template = lit_cap.get(3).is_some();
            let Some(inner_m) = lit_cap
                .get(1)
                .or_else(|| lit_cap.get(2))
                .or_else(|| lit_cap.get(3))
            else {
                continue;
            };
            let before_quote = &code_without_brackets[..whole_m.start()];
            let before_line_tail = before_quote.rsplit('\n').next().unwrap_or(before_quote);
            if exempt_attr_prefix_re.is_match(before_line_tail)
                || exempt_selector_call_re.is_match(before_line_tail)
            {
                continue;
            }
            let inner = inner_m.as_str();

            if is_template && css_template_decl_re.is_match(inner) {
                let start_line = line_number_at_offset(&code_without_brackets, inner_m.start());
                let padded = format!("{}{inner}", "\n".repeat(start_line.saturating_sub(1)));
                check_css_declaration_blocks(&padded, rel, true, errors);
                continue;
            }

            for hm in hex_in_text_re.find_iter(inner) {
                let before_hex = &inner[..hm.start()];
                if before_hex.ends_with("url(") {
                    continue;
                }
                let line_no =
                    line_number_at_offset(&code_without_brackets, inner_m.start() + hm.start());
                errors.push(format!(
                    "invariants: {rel}:{line_no}: portal source must use semantic design-system tokens instead of hardcoded hex color '{}'",
                    hm.as_str()
                ));
            }
        }

        // 2. Raw color functions and JS inline style named colors (including `'--custom': 'crimson'`)
        for (idx, line) in code_without_brackets.lines().enumerate() {
            let line_no = idx + 1;
            if line_no == 1 && line.starts_with("#!") {
                continue;
            }
            for cap in color_fn_re.captures_iter(line) {
                let fn_name = cap
                    .get(0)
                    .map(|m| m.as_str().split('(').next().unwrap_or(""))
                    .unwrap_or("")
                    .trim();
                if matches!(
                    fn_name,
                    "rgb" | "rgba" | "hsl" | "hsla" | "oklch" | "oklab" | "hwb" | "color-mix"
                ) && !cap[1].trim_start().starts_with("var(--")
                {
                    errors.push(format!(
                        "invariants: {rel}:{line_no}: portal source must use semantic design-system tokens instead of raw color function '{fn_name}(...)'"
                    ));
                }
            }

            if is_code {
                for cap in inline_style_named_re.captures_iter(line) {
                    let val = &cap[1];
                    if is_css_named_color(val) {
                        errors.push(format!(
                            "invariants: {rel}:{line_no}: portal source must use semantic design-system tokens instead of inline style named color '{val}'"
                        ));
                    }
                }
            }
        }

        // 3. Multiline-aware native lowercase HTML/SVG tag color attributes (`fill`, `stroke`, `color`, `bgcolor`)
        //    with arbitrary `{ ... }` JSX expression depth (`<svg onClick={() => { track({ id: 1 }); }} fill="red" />`).
        for (attrs_start, masked_attrs) in extract_native_opening_tag_attrs(&code_sanitized) {
            for attr_cap in native_color_attr_re.captures_iter(&masked_attrs) {
                let val = &attr_cap[1];
                if !matches!(
                    val.to_ascii_lowercase().as_str(),
                    "none"
                        | "currentcolor"
                        | "inherit"
                        | "transparent"
                        | "context-fill"
                        | "context-stroke"
                ) && is_css_named_color(val)
                {
                    let attr_offset = attrs_start + attr_cap.get(0).map(|m| m.start()).unwrap_or(0);
                    let line_no = line_number_at_offset(&code_sanitized, attr_offset);
                    errors.push(format!(
                        "invariants: {rel}:{line_no}: portal markup must use semantic tokens or `currentColor` instead of named color '{val}'"
                    ));
                }
            }
        }
    }

    if is_style {
        check_css_declaration_blocks(raw, rel, false, errors);
    } else if is_html {
        let style_tag_re =
            Regex::new(r"(?is)<style\b[^>]*>(.*?)</style>").expect("valid <style> regex");
        for cap in style_tag_re.captures_iter(&code_sanitized) {
            if let Some(m) = cap.get(1) {
                let start_line = line_number_at_offset(&code_sanitized, m.start());
                let padded = format!(
                    "{}{}",
                    "\n".repeat(start_line.saturating_sub(1)),
                    m.as_str()
                );
                check_css_declaration_blocks(&padded, rel, true, errors);
            }
        }
    }
}

/// Extracts `(attrs_byte_start, masked_attrs)` for every lowercase native HTML/SVG opening tag
/// (`<svg ...>`, `<path ...>`, `<div ...>`), supporting arbitrary `{ ... }` JSX nesting depth.
/// Complex `{ ... }` JSX expressions are blanked to spaces (preserving `\n` and exact byte offsets)
/// while simple quoted attribute expressions like `fill={'red'}` are preserved intact.
fn extract_native_opening_tag_attrs(src: &str) -> Vec<(usize, String)> {
    let simple_quoted_word_re =
        Regex::new(r#"^['"`][A-Za-z]+['"`]$"#).expect("valid simple quoted word regex");
    let bytes = src.as_bytes();
    let len = bytes.len();
    let mut out = Vec::new();
    let mut i = 0usize;

    'outer: while i < len {
        if bytes[i] != b'<' {
            i += 1;
            continue;
        }
        if i + 1 >= len || !bytes[i + 1].is_ascii_lowercase() {
            i += 1;
            continue;
        }
        let mut name_end = i + 2;
        while name_end < len
            && (bytes[name_end].is_ascii_lowercase()
                || bytes[name_end].is_ascii_digit()
                || bytes[name_end] == b'-')
        {
            name_end += 1;
        }
        if name_end >= len {
            break;
        }
        if bytes[name_end] == b'>' {
            i = name_end + 1;
            continue;
        }
        if bytes[name_end] == b'/' && bytes.get(name_end + 1) == Some(&b'>') {
            i = name_end + 2;
            continue;
        }
        if !bytes[name_end].is_ascii_whitespace() {
            i = name_end;
            continue;
        }

        let attrs_start = name_end;
        let mut cur = attrs_start;
        let mut masked = Vec::with_capacity(64);
        let mut attr_quote: Option<u8> = None;

        while cur < len {
            let b = bytes[cur];
            if let Some(q) = attr_quote {
                masked.push(b);
                cur += 1;
                if b == b'\\' && cur < len {
                    masked.push(bytes[cur]);
                    cur += 1;
                    continue;
                }
                if b == q || b == b'\n' {
                    attr_quote = None;
                }
                continue;
            }

            match b {
                b'\'' | b'"' => {
                    attr_quote = Some(b);
                    masked.push(b);
                    cur += 1;
                }
                b'{' => {
                    let brace_open = cur;
                    let mut depth = 0usize;
                    let mut expr_quote: Option<u8> = None;
                    let mut j = cur;
                    let mut closed = None;
                    while j < len {
                        let eb = bytes[j];
                        if let Some(eq) = expr_quote {
                            j += 1;
                            if eb == b'\\' && j < len {
                                j += 1;
                                continue;
                            }
                            if eb == eq || (eb == b'\n' && (eq == b'\'' || eq == b'"')) {
                                expr_quote = None;
                            }
                            continue;
                        }
                        match eb {
                            b'\'' | b'"' | b'`' => {
                                expr_quote = Some(eb);
                                j += 1;
                            }
                            b'{' => {
                                depth += 1;
                                j += 1;
                            }
                            b'}' => {
                                depth = depth.saturating_sub(1);
                                j += 1;
                                if depth == 0 {
                                    closed = Some(j);
                                    break;
                                }
                            }
                            _ => j += 1,
                        }
                    }
                    let Some(brace_end) = closed else {
                        break 'outer;
                    };
                    let inner_str = &src[brace_open + 1..brace_end - 1];
                    if simple_quoted_word_re.is_match(inner_str.trim()) {
                        masked.extend_from_slice(&bytes[brace_open..brace_end]);
                    } else {
                        masked.push(b'{');
                        for &ib in &bytes[brace_open + 1..brace_end - 1] {
                            masked.push(if ib == b'\n' { b'\n' } else { b' ' });
                        }
                        masked.push(b'}');
                    }
                    cur = brace_end;
                }
                b'>' => {
                    if let Ok(s) = String::from_utf8(masked) {
                        out.push((attrs_start, s));
                    }
                    i = cur + 1;
                    continue 'outer;
                }
                b'<' => {
                    i = cur;
                    continue 'outer;
                }
                _ => {
                    masked.push(b);
                    cur += 1;
                }
            }
        }
        break;
    }

    out
}

fn blank_theme_color_meta_content(src: &str) -> String {
    let meta_tag_re = Regex::new(r"(?is)<meta\b[^<>]*>").expect("valid meta tag regex");
    let theme_name_re =
        Regex::new(r#"(?i)\bname\s*=\s*['"]theme-color['"]"#).expect("valid theme-color name");
    let content_attr_re =
        Regex::new(r#"(?is)\bcontent\s*=\s*(?:'[^']*'|"[^"]*")"#).expect("valid meta content");

    meta_tag_re
        .replace_all(src, |caps: &regex::Captures<'_>| {
            let tag = &caps[0];
            if !theme_name_re.is_match(tag) {
                return tag.to_owned();
            }
            content_attr_re
                .replace_all(tag, |cc: &regex::Captures<'_>| {
                    cc[0]
                        .chars()
                        .map(|c| if c == '\n' { '\n' } else { ' ' })
                        .collect::<String>()
                })
                .into_owned()
        })
        .into_owned()
}

fn check_css_declaration_blocks(
    css: &str,
    rel: &str,
    flush_trailing: bool,
    errors: &mut Vec<String>,
) {
    let mut cleaned = String::with_capacity(css.len());
    let mut chars = css.chars().peekable();
    let mut quote: Option<char> = None;
    while let Some(ch) = chars.next() {
        if let Some(q) = quote {
            cleaned.push(ch);
            if ch == '\\' {
                if let Some(esc) = chars.next() {
                    cleaned.push(esc);
                }
                continue;
            }
            if ch == q {
                quote = None;
            }
            continue;
        }
        if ch == '"' || ch == '\'' {
            quote = Some(ch);
            cleaned.push(ch);
            continue;
        }
        if ch == '/' && chars.peek() == Some(&'*') {
            let _ = chars.next();
            while let Some(c) = chars.next() {
                if c == '\n' {
                    cleaned.push('\n');
                } else if c == '*' && chars.peek() == Some(&'/') {
                    let _ = chars.next();
                    break;
                }
            }
            continue;
        }
        cleaned.push(ch);
    }

    let url_span_re = Regex::new(r#"(?is)\burl\s*\(\s*(?:"[^"]*"|'[^']*'|[^)'"]*)\s*\)"#)
        .expect("valid css url span regex");
    let hex_re = Regex::new(r"#[0-9a-fA-F]{3,8}\b").expect("valid css hex regex");
    let fn_re = Regex::new(r"\b(rgba?|hsla?|oklch|oklab|hwb|lab|lch|color-mix)\s*\(\s*([^)]*)")
        .expect("valid css color fn regex");
    let word_re = Regex::new(r"\b[a-zA-Z]+\b").expect("valid word regex");

    let mut depth = 0usize;
    let mut stmt_start = 0usize;
    let mut stmt_buf = String::new();
    let mut str_q: Option<char> = None;

    for (byte_idx, ch) in cleaned.char_indices() {
        if let Some(q) = str_q {
            stmt_buf.push(ch);
            if ch == '\\' {
                continue;
            }
            if ch == q {
                str_q = None;
            }
            continue;
        }
        if ch == '"' || ch == '\'' {
            str_q = Some(ch);
            stmt_buf.push(ch);
            continue;
        }
        match ch {
            '{' => {
                depth += 1;
                stmt_buf.clear();
                stmt_start = byte_idx + 1;
            }
            ';' => {
                // Inspect both top-level SCSS variable declarations (`$brand: #ff0000;`) and block declarations
                inspect_css_declaration(
                    &stmt_buf,
                    line_number_at_offset(&cleaned, stmt_start),
                    rel,
                    &url_span_re,
                    &hex_re,
                    &fn_re,
                    &word_re,
                    errors,
                );
                stmt_buf.clear();
                stmt_start = byte_idx + 1;
            }
            '}' => {
                if depth >= 1 {
                    inspect_css_declaration(
                        &stmt_buf,
                        line_number_at_offset(&cleaned, stmt_start),
                        rel,
                        &url_span_re,
                        &hex_re,
                        &fn_re,
                        &word_re,
                        errors,
                    );
                    depth -= 1;
                }
                stmt_buf.clear();
                stmt_start = byte_idx + 1;
            }
            _ => {
                if stmt_buf.is_empty() && ch.is_whitespace() {
                    stmt_start = byte_idx + ch.len_utf8();
                } else {
                    stmt_buf.push(ch);
                }
            }
        }
    }
    if flush_trailing && !stmt_buf.trim().is_empty() {
        inspect_css_declaration(
            &stmt_buf,
            line_number_at_offset(&cleaned, stmt_start),
            rel,
            &url_span_re,
            &hex_re,
            &fn_re,
            &word_re,
            errors,
        );
    }
}

#[allow(clippy::too_many_arguments)]
fn inspect_css_declaration(
    stmt: &str,
    line_no: usize,
    rel: &str,
    url_span_re: &Regex,
    hex_re: &Regex,
    fn_re: &Regex,
    word_re: &Regex,
    errors: &mut Vec<String>,
) {
    let trimmed = stmt.trim();
    if trimmed.is_empty() || trimmed.starts_with('@') {
        return;
    }
    let Some((prop, raw_val)) = trimmed.split_once(':') else {
        return;
    };
    let prop_name = prop.trim().to_ascii_lowercase();
    // CSS `content: "#123"` is generated text content, not a color declaration;
    // also reject non-identifier left-hand sides (e.g. unbraced pseudo-class selectors).
    if prop_name == "content"
        || prop_name.is_empty()
        || !prop_name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '$'))
    {
        return;
    }
    let val_without_urls = url_span_re.replace_all(raw_val, " ");

    if let Some(m) = hex_re.find(&val_without_urls) {
        errors.push(format!(
            "invariants: {rel}:{line_no}: portal stylesheet property '{prop_name}' must use semantic design-system tokens instead of hardcoded hex color '{}'",
            m.as_str()
        ));
    }

    for cap in fn_re.captures_iter(&val_without_urls) {
        let fn_name = &cap[1];
        let args = cap[2].trim_start();
        if !args.starts_with("var(--") {
            errors.push(format!(
                "invariants: {rel}:{line_no}: portal stylesheet property '{prop_name}' must use semantic design-system tokens instead of raw color function '{fn_name}(...)'"
            ));
        }
    }

    let is_color_prop = prop_name.starts_with("--")
        || prop_name.starts_with('$')
        || prop_name.contains("color")
        || prop_name.starts_with("background")
        || prop_name.starts_with("border")
        || prop_name.starts_with("outline")
        || prop_name.contains("shadow")
        || matches!(prop_name.as_str(), "fill" | "stroke" | "caret" | "accent");
    if is_color_prop {
        let var_re = Regex::new(r"var\s*\([^)]*\)").expect("valid var() regex");
        let val_without_vars = var_re.replace_all(&val_without_urls, " ");
        for m in word_re.find_iter(&val_without_vars) {
            if is_css_named_color(m.as_str()) {
                errors.push(format!(
                    "invariants: {rel}:{line_no}: portal stylesheet property '{prop_name}' must use semantic design-system tokens instead of named color '{}'",
                    m.as_str()
                ));
            }
        }
    }
}

fn check_tui_isolation(
    ws: &WorkspacePaths,
    tui_dir: &Path,
    errors: &mut Vec<String>,
) -> Result<()> {
    let services_dir = ws.services_dir();
    let canonical_services = services_dir.as_ref().and_then(|d| d.canonicalize().ok());
    let context_names: Vec<String> = ws.context_names().into_iter().collect();

    for entry in WalkDir::new(tui_dir)
        .into_iter()
        .filter_entry(|e| {
            !e.file_type().is_dir() || !matches!(e.file_name().to_str(), Some("target" | ".git"))
        })
        .filter_map(|e| e.ok())
    {
        if !entry.file_type().is_file() || entry.file_name() != "Cargo.toml" {
            continue;
        }
        let manifest_path = entry.path();
        let rel = manifest_path
            .strip_prefix(&ws.root)
            .unwrap_or(manifest_path)
            .to_string_lossy()
            .replace('\\', "/");
        let content = match fs::read_to_string(manifest_path) {
            Ok(c) => c,
            Err(err) => {
                errors.push(format!("invariants: failed to read {rel}: {err}"));
                continue;
            }
        };
        let manifest: toml::Value = match toml::from_str(&content) {
            Ok(v) => v,
            Err(err) => {
                errors.push(format!("invariants: invalid TOML in {rel}: {err}"));
                continue;
            }
        };

        let mut all_deps = BTreeSet::new();
        let mut dep_paths = Vec::new();
        collect_all_manifest_deps_and_paths(&manifest, &mut all_deps, &mut dep_paths);

        for dep in &all_deps {
            for ctx in &context_names {
                if dep == &format!("{ctx}-domain")
                    || dep == &format!("{ctx}-application")
                    || dep == &format!("{ctx}-infra")
                    || dep == &format!("{ctx}-presentation")
                {
                    errors.push(format!(
                        "invariants: {rel} must not depend on service context crate '{dep}'"
                    ));
                }
            }
        }

        if let Some(svc_dir) = &services_dir {
            let manifest_dir = manifest_path.parent().unwrap_or(tui_dir);
            for raw_path in dep_paths {
                let joined = manifest_dir.join(&raw_path);
                let normalized = normalize_lexically(&joined);
                let points_into_services = match (&canonical_services, joined.canonicalize().ok()) {
                    (Some(c_svc), Some(c_dep)) => c_dep.starts_with(c_svc),
                    _ => normalized.starts_with(normalize_lexically(svc_dir)),
                };
                if points_into_services {
                    errors.push(format!(
                        "invariants: {rel} must not reference services path dependency '{raw_path}'"
                    ));
                }
            }
        }
    }

    Ok(())
}

fn collect_all_manifest_deps_and_paths(
    manifest: &toml::Value,
    deps: &mut BTreeSet<String>,
    paths: &mut Vec<String>,
) {
    let mut visit_table = |table: &toml::map::Map<String, toml::Value>| {
        collect_dep_table(table, deps);
        for v in table.values() {
            if let Some(p) = v
                .as_table()
                .and_then(|t| t.get("path"))
                .and_then(toml::Value::as_str)
            {
                paths.push(p.to_owned());
            }
        }
    };

    for section in ["dependencies", "dev-dependencies", "build-dependencies"] {
        if let Some(table) = manifest.get(section).and_then(|v| v.as_table()) {
            visit_table(table);
        }
    }
    if let Some(ws_deps) = manifest
        .get("workspace")
        .and_then(|v| v.as_table())
        .and_then(|t| t.get("dependencies"))
        .and_then(|v| v.as_table())
    {
        visit_table(ws_deps);
    }
    if let Some(targets) = manifest.get("target").and_then(|v| v.as_table()) {
        for target_cfg in targets.values() {
            for section in ["dependencies", "dev-dependencies", "build-dependencies"] {
                if let Some(table) = target_cfg.get(section).and_then(|v| v.as_table()) {
                    visit_table(table);
                }
            }
        }
    }
}

fn normalize_lexically(path: &Path) -> std::path::PathBuf {
    use std::path::Component;
    let mut out = std::path::PathBuf::new();
    for comp in path.components() {
        match comp {
            Component::CurDir => {}
            Component::ParentDir => {
                out.pop();
            }
            other => out.push(other.as_os_str()),
        }
    }
    out
}
