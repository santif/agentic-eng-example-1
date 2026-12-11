use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use anyhow::{Context, Result, bail};
use regex::Regex;
use walkdir::WalkDir;

use crate::config::WorkspacePaths;
use crate::web_common::{
    extract_module_specifiers, is_bundler_config_filename, is_js_or_ts_ext, is_style_ext,
    path_stays_within, resolve_out_of_repo_extract_base, should_skip_artifact_dir,
    strip_jsonc_comments_and_trailing_commas,
};

static EXTRACT_COUNTER: AtomicU64 = AtomicU64::new(0);

pub fn check_extraction(ws: &WorkspacePaths) -> Result<Vec<String>> {
    let kit_dir = ws.kit_dir();
    if !kit_dir.is_dir() {
        bail!("kit directory does not exist: {}", kit_dir.display());
    }

    let mut errors = Vec::new();

    // 0. Forbid symlinks and install-hook/registry override files inside kit/
    check_no_symlinks_or_hook_files(&kit_dir, &mut errors)?;

    // 1. Purity check: zero forbidden project terms or ID prefixes inside kit/
    check_purity(&kit_dir, ws, &mut errors)?;

    // 1b. Skill manifest check: valid single-line portable frontmatter on every kit/skills/*/SKILL.md
    check_skill_manifests(&kit_dir, &mut errors)?;

    // 2. Self-contained Rust Cargo.toml check (no `.workspace = true`)
    let (rust_lib_crates, has_tools) = check_cargo_manifests(&kit_dir, &mut errors)?;

    // 2b. Self-contained TypeScript workspace, tsconfig, pnpm-workspace, and import escape check
    let ts_plan = check_ts_manifests_and_imports(&kit_dir, &mut errors)?;

    if !errors.is_empty() {
        return Ok(errors);
    }

    // 3. Isolated extraction build & test in a true out-of-repository directory
    // preferring same-filesystem user cache (`SPECCTL_EXTRACT_DIR` / `$XDG_CACHE_HOME` / `~/.cache`)
    // so upward Node `node_modules` resolution cannot leak in AND pnpm store hardlinks avoid `/tmp` tmpfs EDQUOT.
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let seq = EXTRACT_COUNTER.fetch_add(1, Ordering::Relaxed);
    let extract_base = resolve_out_of_repo_extract_base(&ws.root);
    let scratch_root = extract_base.join(format!("run-{}-{nanos}-{seq}", std::process::id()));
    let cargo_target = ws.root.join("target").join("extract-check").join("target");
    if scratch_root.exists() {
        fs::remove_dir_all(&scratch_root)?;
    }
    fs::create_dir_all(&scratch_root)?;
    fs::create_dir_all(&cargo_target)?;

    let run_result = (|| -> Result<()> {
        let copied_kit = scratch_root.join("kit");
        copy_dir_filtered(&kit_dir, &copied_kit)?;

        let lock_src = ws.root.join("Cargo.lock");
        if lock_src.is_file() {
            fs::copy(&lock_src, scratch_root.join("Cargo.lock"))?;
        }

        let mut members = Vec::new();
        if has_tools {
            members.push("\"kit/tools\"".to_owned());
        }
        for rel in &rust_lib_crates {
            members.push(format!("\"kit/{rel}\""));
        }

        if !rust_lib_crates.is_empty() {
            let consumer_dir = scratch_root.join("independent-consumer");
            fs::create_dir_all(consumer_dir.join("src"))?;
            let mut deps = String::new();
            for rel in &rust_lib_crates {
                let pkg_name = read_cargo_package_name(&copied_kit.join(rel))?;
                deps.push_str(&format!("{pkg_name} = {{ path = \"../kit/{rel}\" }}\n"));
            }
            fs::write(
                consumer_dir.join("Cargo.toml"),
                format!(
                    "[package]\nname = \"independent-consumer\"\nversion = \"0.1.0\"\nedition = \"2024\"\n\n[dependencies]\n{deps}"
                ),
            )?;
            fs::write(consumer_dir.join("src/main.rs"), "fn main() {}\n")?;
            members.push("\"independent-consumer\"".to_owned());
        }

        if !members.is_empty() {
            let workspace_toml = format!(
                "[workspace]\nresolver = \"3\"\nmembers = [\n    {}\n]\n",
                members.join(",\n    ")
            );
            fs::write(scratch_root.join("Cargo.toml"), workspace_toml)?;

            let status = Command::new("cargo")
                .args(["test", "--workspace", "--offline"])
                .current_dir(&scratch_root)
                .env("CARGO_TARGET_DIR", &cargo_target)
                .status()
                .context("failed to invoke cargo for standalone extraction test")?;
            if !status.success() {
                errors.push("standalone extraction `cargo test --workspace` failed".to_owned());
            }
        }

        if ts_plan.has_valid_ts_root {
            run_standalone_ts_check(
                &copied_kit.join("typescript"),
                &ts_plan.subpackage_rel_dirs,
                &mut errors,
            )?;
        }

        Ok(())
    })();

    let _ = fs::remove_dir_all(&scratch_root);
    run_result?;

    Ok(errors)
}

fn check_purity(kit_dir: &Path, ws: &WorkspacePaths, errors: &mut Vec<String>) -> Result<()> {
    let terms: Vec<(String, String)> = ws
        .project
        .purity
        .forbidden_terms
        .iter()
        .map(|t| (t.clone(), normalize_term(t)))
        .collect();
    let prefixes_upper: Vec<(String, String)> = ws
        .project
        .purity
        .forbidden_id_prefixes
        .iter()
        .map(|p| (p.clone(), p.to_ascii_uppercase()))
        .collect();

    for entry in WalkDir::new(kit_dir)
        .into_iter()
        .filter_entry(|e| !should_skip_artifact_dir(e.path()))
    {
        let entry = entry?;
        if !entry.file_type().is_file() {
            continue;
        }
        let path = entry.path();
        if path
            .file_name()
            .and_then(|n| n.to_str())
            .is_some_and(|n| matches!(n, "Cargo.lock" | "pnpm-lock.yaml" | "package-lock.json"))
        {
            continue;
        }
        let Ok(content) = fs::read_to_string(path) else {
            continue;
        };
        let rel = crate::okf::rel_posix(kit_dir, path);
        for (idx, line) in content.lines().enumerate() {
            let norm_line = normalize_term(line);
            for (raw_term, norm_term) in &terms {
                if !norm_term.is_empty() && norm_line.contains(norm_term) {
                    errors.push(format!(
                        "kit/{rel}:{}: forbidden project term '{raw_term}' found inside kit/",
                        idx + 1
                    ));
                }
            }
            let line_upper = line.to_ascii_uppercase();
            for (raw_prefix, prefix_upper) in &prefixes_upper {
                if !prefix_upper.is_empty() && line_upper.contains(prefix_upper) {
                    errors.push(format!(
                        "kit/{rel}:{}: forbidden project identifier prefix '{raw_prefix}' found inside kit/",
                        idx + 1
                    ));
                }
            }
        }
    }
    Ok(())
}

fn normalize_term(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 8);
    let mut prev_lower_or_digit = false;
    for ch in s.chars() {
        if ch.is_ascii_alphanumeric() {
            if ch.is_ascii_uppercase() && prev_lower_or_digit {
                out.push(' ');
            }
            out.push(ch.to_ascii_lowercase());
            prev_lower_or_digit = ch.is_ascii_lowercase() || ch.is_ascii_digit();
        } else {
            out.push(' ');
            prev_lower_or_digit = false;
        }
    }
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn check_cargo_manifests(kit_dir: &Path, errors: &mut Vec<String>) -> Result<(Vec<String>, bool)> {
    let mut rust_libs = Vec::new();
    let mut has_tools = false;

    for entry in WalkDir::new(kit_dir)
        .into_iter()
        .filter_entry(|e| !should_skip_artifact_dir(e.path()))
    {
        let entry = entry?;
        if entry.file_type().is_file() && entry.file_name() == "Cargo.toml" {
            let path = entry.path();
            let content = fs::read_to_string(path)?;
            let manifest_dir = path.parent().unwrap_or(kit_dir);
            let rel_dir = crate::okf::rel_posix(kit_dir, manifest_dir);
            for (idx, line) in content.lines().enumerate() {
                let trimmed = line.trim();
                if trimmed.starts_with('#') {
                    continue;
                }
                if trimmed.contains(".workspace = true")
                    || trimmed.contains(".workspace=true")
                    || trimmed.contains("workspace = true")
                    || trimmed.contains("workspace=true")
                {
                    errors.push(format!(
                        "kit/{rel_dir}/Cargo.toml:{}: kit crates must be self-contained and must not inherit from the root workspace",
                        idx + 1
                    ));
                }
            }
            if let Ok(parsed) = toml::from_str::<toml::Value>(&content) {
                check_manifest_paths_stay_in_kit(kit_dir, manifest_dir, &rel_dir, &parsed, errors);
            }
            if rel_dir == "tools" {
                has_tools = true;
            } else if rel_dir.starts_with("rust/") {
                rust_libs.push(rel_dir);
            }
        }
    }
    rust_libs.sort();
    Ok((rust_libs, has_tools))
}

fn check_manifest_paths_stay_in_kit(
    kit_dir: &Path,
    manifest_dir: &Path,
    rel_dir: &str,
    val: &toml::Value,
    errors: &mut Vec<String>,
) {
    let mut path_specs = Vec::new();
    collect_toml_path_deps(val, &mut path_specs);
    for dep_path in path_specs {
        if !path_stays_within(kit_dir, manifest_dir, &dep_path) {
            errors.push(format!(
                "kit/{rel_dir}/Cargo.toml: path dependency '{dep_path}' escapes kit/"
            ));
        }
    }
}

fn collect_toml_path_deps(val: &toml::Value, out: &mut Vec<String>) {
    match val {
        toml::Value::Table(map) => {
            for (k, v) in map {
                if k == "path"
                    && let Some(s) = v.as_str()
                {
                    out.push(s.to_owned());
                } else {
                    collect_toml_path_deps(v, out);
                }
            }
        }
        toml::Value::Array(items) => {
            for item in items {
                collect_toml_path_deps(item, out);
            }
        }
        _ => {}
    }
}

fn read_cargo_package_name(crate_dir: &Path) -> Result<String> {
    let src = fs::read_to_string(crate_dir.join("Cargo.toml"))?;
    let val: toml::Value = toml::from_str(&src)?;
    let name = val
        .get("package")
        .and_then(|p| p.get("name"))
        .and_then(toml::Value::as_str)
        .context("missing [package].name in Cargo.toml")?;
    Ok(name.to_owned())
}

fn copy_dir_filtered(src: &Path, dst: &Path) -> Result<()> {
    fs::create_dir_all(dst)?;
    for entry in fs::read_dir(src)? {
        let entry = entry?;
        let p = entry.path();
        if should_skip_artifact_dir(&p) {
            continue;
        }
        let ft = fs::symlink_metadata(&p)?.file_type();
        let target = dst.join(entry.file_name());
        if ft.is_dir() {
            copy_dir_filtered(&p, &target)?;
        } else if ft.is_file() {
            fs::copy(&p, &target)?;
        }
    }
    Ok(())
}

fn check_no_symlinks_or_hook_files(kit_dir: &Path, errors: &mut Vec<String>) -> Result<()> {
    for entry in WalkDir::new(kit_dir)
        .into_iter()
        .filter_entry(|e| !should_skip_artifact_dir(e.path()))
    {
        let entry = entry?;
        let path = entry.path();
        let rel = crate::okf::rel_posix(kit_dir, path);
        if entry.path_is_symlink() {
            errors.push(format!(
                "kit/{rel}: symlinks inside kit/ are forbidden to guarantee standalone purity and extraction"
            ));
            continue;
        }
        if entry.file_type().is_file() {
            let fname = entry.file_name().to_string_lossy();
            if fname == ".npmrc"
                || fname == "npmrc"
                || fname.starts_with(".pnpmfile.")
                || fname.starts_with("pnpmfile.")
            {
                errors.push(format!(
                    "kit/{rel}: `{fname}` registry/hook configuration files are forbidden inside kit/"
                ));
            }
        }
    }
    Ok(())
}

struct TsExtractPlan {
    has_valid_ts_root: bool,
    subpackage_rel_dirs: Vec<String>,
}

fn check_ts_manifests_and_imports(
    kit_dir: &Path,
    errors: &mut Vec<String>,
) -> Result<TsExtractPlan> {
    let ts_root = kit_dir.join("typescript");
    let ts_root_pkg = ts_root.join("package.json");

    let mut pkg_files = Vec::new();
    let mut tsconfig_files = Vec::new();
    let mut pnpm_ws_files = Vec::new();
    let mut source_files = Vec::new();

    for entry in WalkDir::new(kit_dir)
        .into_iter()
        .filter_entry(|e| !should_skip_artifact_dir(e.path()))
    {
        let entry = entry?;
        if !entry.file_type().is_file() {
            continue;
        }
        let path = entry.path();
        let name = entry.file_name().to_string_lossy();
        if name == "package.json" {
            pkg_files.push(path.to_path_buf());
        } else if name == "pnpm-workspace.yaml" {
            pnpm_ws_files.push(path.to_path_buf());
        } else if name == "tsconfig.json"
            || (name.starts_with("tsconfig.") && name.ends_with(".json"))
        {
            tsconfig_files.push(path.to_path_buf());
        } else if let Some(ext) = path.extension().and_then(|e| e.to_str())
            && (is_js_or_ts_ext(ext) || is_style_ext(ext))
        {
            source_files.push(path.to_path_buf());
        }
    }
    pkg_files.sort();
    tsconfig_files.sort();
    pnpm_ws_files.sort();
    source_files.sort();

    let has_ts_assets = ts_root.is_dir()
        || !pkg_files.is_empty()
        || !tsconfig_files.is_empty()
        || !pnpm_ws_files.is_empty()
        || !source_files.is_empty();
    if !has_ts_assets {
        return Ok(TsExtractPlan {
            has_valid_ts_root: false,
            subpackage_rel_dirs: Vec::new(),
        });
    }

    let mut has_valid_ts_root = false;
    if !ts_root_pkg.is_file() {
        errors.push(
            "kit/typescript/package.json: missing root package.json for kit/typescript workspace"
                .to_owned(),
        );
    } else {
        has_valid_ts_root = true;
    }

    let mut parsed_pkgs: Vec<(PathBuf, String, serde_json::Value)> = Vec::new();
    let mut internal_pkg_names = BTreeSet::new();
    let mut subpackage_rel_dirs = Vec::new();
    let pkg_mgr_re = Regex::new(r"^pnpm@\d+\.\d+\.\d+(?:\+[A-Za-z0-9._-]+)?$")
        .expect("valid packageManager regex");

    for path in &pkg_files {
        let rel = crate::okf::rel_posix(kit_dir, path);
        let content = fs::read_to_string(path)?;
        let val: serde_json::Value = match serde_json::from_str(&content) {
            Ok(v) => v,
            Err(err) => {
                errors.push(format!("kit/{rel}: invalid JSON in package.json: {err}"));
                continue;
            }
        };
        let Some(obj) = val.as_object() else {
            errors.push(format!("kit/{rel}: package.json must be a JSON object"));
            continue;
        };

        match obj.get("name").and_then(serde_json::Value::as_str) {
            Some(name) if !name.trim().is_empty() => {
                internal_pkg_names.insert(name.to_owned());
            }
            _ => errors.push(format!(
                "kit/{rel}: package.json must declare a non-empty string `name`"
            )),
        }

        let is_private = obj
            .get("private")
            .and_then(serde_json::Value::as_bool)
            .unwrap_or(false);
        if !is_private {
            match obj.get("version").and_then(serde_json::Value::as_str) {
                Some(v) if !v.trim().is_empty() => {}
                _ => errors.push(format!(
                    "kit/{rel}: non-private package.json must declare a non-empty string `version`"
                )),
            }
        }

        let check_script = obj
            .get("scripts")
            .and_then(serde_json::Value::as_object)
            .and_then(|s| s.get("check"))
            .and_then(serde_json::Value::as_str)
            .map(str::trim)
            .unwrap_or("");
        if check_script.is_empty() {
            if path == &ts_root_pkg {
                has_valid_ts_root = false;
            }
            errors.push(format!(
                "kit/{rel}: package.json must define a non-empty `scripts.check` command for standalone verification"
            ));
        }
        if path != &ts_root_pkg
            && let Some(pkg_dir) = path.parent()
            && pkg_dir.starts_with(&ts_root)
        {
            subpackage_rel_dirs.push(crate::okf::rel_posix(&ts_root, pkg_dir));
        }

        if path == &ts_root_pkg {
            let pm_ok = obj
                .get("packageManager")
                .and_then(serde_json::Value::as_str)
                .is_some_and(|s| pkg_mgr_re.is_match(s.trim()));
            if !pm_ok {
                has_valid_ts_root = false;
                errors.push(
                    "kit/typescript/package.json: root package.json must pin an exact `packageManager` (`\"pnpm@X.Y.Z\"`)"
                        .to_owned(),
                );
            }
        }

        parsed_pkgs.push((path.clone(), rel, val));
    }

    let mut has_external_npm_deps = false;

    for (path, rel, val) in &parsed_pkgs {
        let manifest_dir = path.parent().unwrap_or(kit_dir);
        let Some(obj) = val.as_object() else {
            continue;
        };

        // Validate `workspaces` field if present
        if let Some(ws_field) = obj.get("workspaces") {
            let patterns: Vec<&str> = match ws_field {
                serde_json::Value::Array(arr) => {
                    arr.iter().filter_map(serde_json::Value::as_str).collect()
                }
                serde_json::Value::Object(map) => map
                    .get("packages")
                    .and_then(serde_json::Value::as_array)
                    .map(|arr| arr.iter().filter_map(serde_json::Value::as_str).collect())
                    .unwrap_or_default(),
                _ => Vec::new(),
            };
            for pat in patterns {
                if !path_stays_within(kit_dir, manifest_dir, pat) {
                    errors.push(format!(
                        "kit/{rel}: `workspaces` entry '{pat}' escapes kit/"
                    ));
                }
            }
        }

        // Validate dependency tables
        for section in [
            "dependencies",
            "devDependencies",
            "peerDependencies",
            "optionalDependencies",
        ] {
            let Some(deps_val) = obj.get(section) else {
                continue;
            };
            let Some(deps_map) = deps_val.as_object() else {
                errors.push(format!("kit/{rel}: `{section}` must be a JSON object"));
                continue;
            };
            for (dep_name, spec_val) in deps_map {
                let Some(spec) = spec_val.as_str() else {
                    errors.push(format!(
                        "kit/{rel}: dependency `{dep_name}` in `{section}` must have a string version specifier"
                    ));
                    continue;
                };
                if validate_npm_specifier(
                    kit_dir,
                    manifest_dir,
                    rel,
                    dep_name,
                    spec,
                    &internal_pkg_names,
                    errors,
                ) {
                    has_external_npm_deps = true;
                }
            }
        }

        // Validate overrides / resolutions / pnpm.overrides recursively
        if let Some(ov) = obj.get("overrides") {
            validate_override_map(
                kit_dir,
                manifest_dir,
                rel,
                "overrides",
                ov,
                &internal_pkg_names,
                errors,
            );
        }
        if let Some(res) = obj.get("resolutions") {
            validate_override_map(
                kit_dir,
                manifest_dir,
                rel,
                "resolutions",
                res,
                &internal_pkg_names,
                errors,
            );
        }
        for hook_key in ["pnpmfile", "globalPnpmfile"] {
            if obj.contains_key(hook_key) {
                errors.push(format!(
                    "kit/{rel}: `{hook_key}` hook configuration is forbidden inside kit/"
                ));
            }
        }
        if let Some(patched) = obj.get("patchedDependencies") {
            validate_json_patched_deps(
                kit_dir,
                manifest_dir,
                rel,
                "patchedDependencies",
                patched,
                errors,
            );
        }
        if let Some(pnpm_obj) = obj.get("pnpm").and_then(serde_json::Value::as_object) {
            if let Some(pnpm_ov) = pnpm_obj.get("overrides") {
                validate_override_map(
                    kit_dir,
                    manifest_dir,
                    rel,
                    "pnpm.overrides",
                    pnpm_ov,
                    &internal_pkg_names,
                    errors,
                );
            }
            for hook_key in ["pnpmfile", "globalPnpmfile"] {
                if pnpm_obj.contains_key(hook_key) {
                    errors.push(format!(
                        "kit/{rel}: `pnpm.{hook_key}` hook configuration is forbidden inside kit/"
                    ));
                }
            }
            if let Some(patched) = pnpm_obj.get("patchedDependencies") {
                validate_json_patched_deps(
                    kit_dir,
                    manifest_dir,
                    rel,
                    "pnpm.patchedDependencies",
                    patched,
                    errors,
                );
            }
        }
        // Validate package entrypoints (`main`, `module`, `types`, `typings`, `bin`, `exports`, `imports`)
        for entry_field in [
            "main", "module", "types", "typings", "bin", "exports", "imports",
        ] {
            if let Some(entry_val) = obj.get(entry_field) {
                validate_pkg_entrypoint_paths(
                    kit_dir,
                    manifest_dir,
                    rel,
                    entry_field,
                    entry_val,
                    errors,
                );
            }
        }
    }

    let lockfile_path = ts_root.join("pnpm-lock.yaml");
    if has_external_npm_deps && !lockfile_path.is_file() {
        has_valid_ts_root = false;
        errors.push(
            "kit/typescript/pnpm-lock.yaml: missing lockfile while package.json declares external npm dependencies"
                .to_owned(),
        );
    }
    if lockfile_path.is_file()
        && !validate_pnpm_lockfile(&lockfile_path, &subpackage_rel_dirs, errors)?
    {
        has_valid_ts_root = false;
    }

    // Validate pnpm-workspace.yaml files
    for path in &pnpm_ws_files {
        let rel = crate::okf::rel_posix(kit_dir, path);
        let ws_dir = path.parent().unwrap_or(kit_dir);
        let raw = fs::read_to_string(path)?;
        let doc: serde_yaml_ng::Value = match serde_yaml_ng::from_str(&raw) {
            Ok(v) => v,
            Err(err) => {
                errors.push(format!(
                    "kit/{rel}: invalid YAML in pnpm-workspace.yaml: {err}"
                ));
                continue;
            }
        };
        if let Some(map) = doc.as_mapping() {
            if let Some(pkgs) = map
                .get(serde_yaml_ng::Value::String("packages".to_owned()))
                .and_then(serde_yaml_ng::Value::as_sequence)
            {
                for item in pkgs.iter().filter_map(serde_yaml_ng::Value::as_str) {
                    if !path_stays_within(kit_dir, ws_dir, item) {
                        errors.push(format!(
                            "kit/{rel}: pnpm-workspace `packages` entry '{item}' escapes kit/"
                        ));
                    }
                }
            }
            for hook_key in ["pnpmfile", "globalPnpmfile"] {
                if map.contains_key(serde_yaml_ng::Value::String(hook_key.to_owned())) {
                    errors.push(format!(
                        "kit/{rel}: `{hook_key}` hook configuration is forbidden in pnpm-workspace.yaml"
                    ));
                }
            }
            if let Some(patched_map) = map
                .get(serde_yaml_ng::Value::String(
                    "patchedDependencies".to_owned(),
                ))
                .and_then(serde_yaml_ng::Value::as_mapping)
            {
                for (k, v) in patched_map {
                    let key_str = k.as_str().unwrap_or("entry");
                    match v.as_str() {
                        Some(p) if path_stays_within(kit_dir, ws_dir, p) => {}
                        Some(p) => errors.push(format!(
                            "kit/{rel}: `patchedDependencies.{key_str}` patch path '{p}' escapes kit/"
                        )),
                        None => errors.push(format!(
                            "kit/{rel}: `patchedDependencies.{key_str}` must be a string path"
                        )),
                    }
                }
            }
            for field in ["overrides", "catalog", "catalogs"] {
                if let Some(val) = map.get(serde_yaml_ng::Value::String(field.to_owned())) {
                    validate_yaml_override_specs(
                        kit_dir,
                        ws_dir,
                        &rel,
                        field,
                        val,
                        &internal_pkg_names,
                        errors,
                    );
                }
            }
        }
    }

    // Validate tsconfig*.json files
    for path in &tsconfig_files {
        let rel = crate::okf::rel_posix(kit_dir, path);
        let cfg_dir = path.parent().unwrap_or(kit_dir);
        let raw = fs::read_to_string(path)?;
        let cleaned = strip_jsonc_comments_and_trailing_commas(&raw);
        let val: serde_json::Value = match serde_json::from_str(&cleaned) {
            Ok(v) => v,
            Err(err) => {
                errors.push(format!("kit/{rel}: invalid JSON/JSONC in tsconfig: {err}"));
                continue;
            }
        };
        check_tsconfig_paths_stay_in_kit(kit_dir, cfg_dir, &rel, &val, errors);
    }

    // Validate relative source/style imports stay inside kit/
    for path in &source_files {
        let rel = crate::okf::rel_posix(kit_dir, path);
        let parent = path.parent().unwrap_or(kit_dir);
        let is_style = path
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(is_style_ext);
        let is_bundler_cfg = path
            .file_name()
            .and_then(|n| n.to_str())
            .is_some_and(is_bundler_config_filename);
        let raw = fs::read_to_string(path)?;
        for (line_no, spec) in extract_module_specifiers(&raw, is_style, is_bundler_cfg) {
            if (spec.starts_with('.') || spec.starts_with('/') || spec.contains(".."))
                && !path_stays_within(kit_dir, parent, &spec)
            {
                errors.push(format!(
                    "kit/{rel}:{line_no}: module import '{spec}' escapes kit/"
                ));
            }
        }
    }

    Ok(TsExtractPlan {
        has_valid_ts_root,
        subpackage_rel_dirs,
    })
}

fn validate_pkg_entrypoint_paths(
    kit_dir: &Path,
    manifest_dir: &Path,
    rel: &str,
    field_label: &str,
    val: &serde_json::Value,
    errors: &mut Vec<String>,
) {
    match val {
        serde_json::Value::String(s) => {
            let trimmed = s.trim();
            if (trimmed.starts_with('.') || trimmed.starts_with('/') || trimmed.contains(".."))
                && !path_stays_within(kit_dir, manifest_dir, trimmed)
            {
                errors.push(format!(
                    "kit/{rel}: `{field_label}` path '{trimmed}' escapes kit/"
                ));
            }
        }
        serde_json::Value::Array(arr) => {
            for item in arr {
                validate_pkg_entrypoint_paths(
                    kit_dir,
                    manifest_dir,
                    rel,
                    field_label,
                    item,
                    errors,
                );
            }
        }
        serde_json::Value::Object(map) => {
            for child in map.values() {
                validate_pkg_entrypoint_paths(
                    kit_dir,
                    manifest_dir,
                    rel,
                    field_label,
                    child,
                    errors,
                );
            }
        }
        _ => {}
    }
}

fn validate_pnpm_lockfile(
    lockfile_path: &Path,
    expected_subpackages: &[String],
    errors: &mut Vec<String>,
) -> Result<bool> {
    let raw = fs::read_to_string(lockfile_path)?;
    let doc: serde_yaml_ng::Value = match serde_yaml_ng::from_str(&raw) {
        Ok(v) => v,
        Err(err) => {
            errors.push(format!(
                "kit/typescript/pnpm-lock.yaml: invalid YAML in pnpm-lock.yaml: {err}"
            ));
            return Ok(false);
        }
    };
    let Some(map) = doc.as_mapping() else {
        errors.push(
            "kit/typescript/pnpm-lock.yaml: pnpm-lock.yaml top-level document must be a YAML mapping"
                .to_owned(),
        );
        return Ok(false);
    };

    let mut ok = true;
    let ver_str = match map.get(serde_yaml_ng::Value::String("lockfileVersion".to_owned())) {
        Some(serde_yaml_ng::Value::String(s)) => Some(s.trim().to_owned()),
        Some(serde_yaml_ng::Value::Number(n)) => Some(n.to_string()),
        _ => None,
    };
    if !ver_str
        .as_deref()
        .is_some_and(|v| v.starts_with("9.") || v == "9")
    {
        ok = false;
        errors.push(format!(
            "kit/typescript/pnpm-lock.yaml: missing or unsupported `lockfileVersion` {:?} (expected '9.0')",
            ver_str
        ));
    }

    let Some(importers) = map
        .get(serde_yaml_ng::Value::String("importers".to_owned()))
        .and_then(serde_yaml_ng::Value::as_mapping)
    else {
        errors.push(
            "kit/typescript/pnpm-lock.yaml: missing `importers` mapping in pnpm-lock.yaml"
                .to_owned(),
        );
        return Ok(false);
    };

    if !importers.contains_key(serde_yaml_ng::Value::String(".".to_owned())) {
        ok = false;
        errors.push(
            "kit/typescript/pnpm-lock.yaml: missing root importer `.` in `importers`".to_owned(),
        );
    }
    for sub in expected_subpackages {
        if !importers.contains_key(serde_yaml_ng::Value::String(sub.clone())) {
            ok = false;
            errors.push(format!(
                "kit/typescript/pnpm-lock.yaml: missing subpackage importer `{sub}` in `importers`"
            ));
        }
    }

    Ok(ok)
}

/// Validates a single dependency version specifier; returns `true` if it refers to an external npm package.
fn validate_npm_specifier(
    kit_dir: &Path,
    manifest_dir: &Path,
    rel: &str,
    dep_name: &str,
    raw_spec: &str,
    internal_pkg_names: &BTreeSet<String>,
    errors: &mut Vec<String>,
) -> bool {
    let trimmed = raw_spec.trim();
    if let Some(local_path) = trimmed
        .strip_prefix("git+file:")
        .or_else(|| trimmed.strip_prefix("file:"))
        .or_else(|| trimmed.strip_prefix("link:"))
        .or_else(|| trimmed.strip_prefix("portal:"))
    {
        if !path_stays_within(kit_dir, manifest_dir, local_path) {
            errors.push(format!(
                "kit/{rel}: dependency '{dep_name}' ('{trimmed}') escapes kit/"
            ));
        }
        false
    } else if trimmed.starts_with('.') || trimmed.starts_with('/') {
        if !path_stays_within(kit_dir, manifest_dir, trimmed) {
            errors.push(format!(
                "kit/{rel}: dependency '{dep_name}' ('{trimmed}') escapes kit/"
            ));
        }
        false
    } else if let Some(ws_rest) = trimmed.strip_prefix("workspace:") {
        if ws_rest.starts_with('.') || ws_rest.starts_with('/') || ws_rest.contains("..") {
            if !path_stays_within(kit_dir, manifest_dir, ws_rest) {
                errors.push(format!(
                    "kit/{rel}: workspace dependency '{dep_name}' ('{trimmed}') escapes kit/"
                ));
            }
        } else {
            let target_pkg = extract_workspace_alias_pkg(dep_name, ws_rest);
            if !internal_pkg_names.contains(target_pkg) {
                errors.push(format!(
                    "kit/{rel}: workspace dependency '{dep_name}' ('{trimmed}') is not defined inside kit/"
                ));
            }
        }
        false
    } else {
        true
    }
}

fn extract_workspace_alias_pkg<'a>(dep_name: &'a str, ws_rest: &'a str) -> &'a str {
    let r = ws_rest.trim();
    if r.is_empty()
        || matches!(r, "*" | "^" | "~")
        || r.starts_with('^')
        || r.starts_with('~')
        || r.chars().next().is_some_and(|c| c.is_ascii_digit())
    {
        return dep_name;
    }
    if let Some(stripped) = r.strip_prefix('@') {
        if let Some((scope_and_name, _ver)) = stripped.split_once('@') {
            let len = 1 + scope_and_name.len();
            return &r[..len];
        }
        return r;
    }
    if let Some((pkg, _ver)) = r.split_once('@')
        && !pkg.is_empty()
    {
        return pkg;
    }
    dep_name
}

fn validate_override_map(
    kit_dir: &Path,
    manifest_dir: &Path,
    rel: &str,
    field_label: &str,
    val: &serde_json::Value,
    internal_pkg_names: &BTreeSet<String>,
    errors: &mut Vec<String>,
) {
    if let serde_json::Value::Object(map) = val {
        for (k, v) in map {
            if let Some(s) = v.as_str() {
                let _ = validate_npm_specifier(
                    kit_dir,
                    manifest_dir,
                    rel,
                    &format!("{field_label}.{k}"),
                    s,
                    internal_pkg_names,
                    errors,
                );
            } else {
                validate_override_map(
                    kit_dir,
                    manifest_dir,
                    rel,
                    field_label,
                    v,
                    internal_pkg_names,
                    errors,
                );
            }
        }
    }
}

fn validate_yaml_override_specs(
    kit_dir: &Path,
    ws_dir: &Path,
    rel: &str,
    field_label: &str,
    val: &serde_yaml_ng::Value,
    internal_pkg_names: &BTreeSet<String>,
    errors: &mut Vec<String>,
) {
    if let Some(map) = val.as_mapping() {
        for (k, v) in map {
            let key_str = k.as_str().unwrap_or("entry");
            if let Some(s) = v.as_str() {
                let _ = validate_npm_specifier(
                    kit_dir,
                    ws_dir,
                    rel,
                    &format!("{field_label}.{key_str}"),
                    s,
                    internal_pkg_names,
                    errors,
                );
            } else {
                validate_yaml_override_specs(
                    kit_dir,
                    ws_dir,
                    rel,
                    field_label,
                    v,
                    internal_pkg_names,
                    errors,
                );
            }
        }
    }
}

fn check_tsconfig_paths_stay_in_kit(
    kit_dir: &Path,
    cfg_dir: &Path,
    rel: &str,
    val: &serde_json::Value,
    errors: &mut Vec<String>,
) {
    let Some(obj) = val.as_object() else {
        errors.push(format!("kit/{rel}: tsconfig must be a JSON object"));
        return;
    };

    // Always normalize filesystem fields unconditionally (catches `src/../../../outside/**` too).
    let check_fs_path = |field: &str, target: &str, base: &Path, errors: &mut Vec<String>| {
        if !path_stays_within(kit_dir, base, target) {
            errors.push(format!(
                "kit/{rel}: tsconfig `{field}` path '{target}' escapes kit/"
            ));
        }
    };

    // `extends` can reference a bare npm preset name (`@tsconfig/node22/tsconfig.json`);
    // treat as filesystem path whenever it starts with `.`/`/` or contains `..`.
    let check_extends = |target: &str, errors: &mut Vec<String>| {
        if (target.starts_with('.')
            || target.starts_with('/')
            || target.contains("..")
            || target.contains("${configDir}"))
            && !path_stays_within(kit_dir, cfg_dir, target)
        {
            errors.push(format!(
                "kit/{rel}: tsconfig `extends` path '{target}' escapes kit/"
            ));
        }
    };

    if let Some(ext) = obj.get("extends") {
        if let Some(s) = ext.as_str() {
            check_extends(s, errors);
        } else if let Some(arr) = ext.as_array() {
            for item in arr.iter().filter_map(serde_json::Value::as_str) {
                check_extends(item, errors);
            }
        }
    }

    if let Some(refs) = obj.get("references").and_then(serde_json::Value::as_array) {
        for r in refs {
            if let Some(p) = r.get("path").and_then(serde_json::Value::as_str) {
                check_fs_path("references", p, cfg_dir, errors);
            }
        }
    }

    for list_field in ["include", "files", "exclude"] {
        if let Some(items) = obj.get(list_field).and_then(serde_json::Value::as_array) {
            for item in items.iter().filter_map(serde_json::Value::as_str) {
                check_fs_path(list_field, item, cfg_dir, errors);
            }
        }
    }

    if let Some(co) = obj
        .get("compilerOptions")
        .and_then(serde_json::Value::as_object)
    {
        let mut paths_base = cfg_dir.to_path_buf();
        if let Some(base_url) = co.get("baseUrl").and_then(serde_json::Value::as_str) {
            check_fs_path("compilerOptions.baseUrl", base_url, cfg_dir, errors);
            paths_base = cfg_dir.join(crate::web_common::expand_tsconfig_dir_placeholder(
                base_url, cfg_dir,
            ));
        }
        for single_field in ["rootDir", "outDir"] {
            if let Some(v) = co.get(single_field).and_then(serde_json::Value::as_str) {
                check_fs_path(
                    &format!("compilerOptions.{single_field}"),
                    v,
                    cfg_dir,
                    errors,
                );
            }
        }
        for arr_field in ["rootDirs", "typeRoots"] {
            if let Some(arr) = co.get(arr_field).and_then(serde_json::Value::as_array) {
                for item in arr.iter().filter_map(serde_json::Value::as_str) {
                    check_fs_path(
                        &format!("compilerOptions.{arr_field}"),
                        item,
                        cfg_dir,
                        errors,
                    );
                }
            }
        }
        if let Some(paths_map) = co.get("paths").and_then(serde_json::Value::as_object) {
            for targets in paths_map.values() {
                if let Some(arr) = targets.as_array() {
                    for t in arr.iter().filter_map(serde_json::Value::as_str) {
                        check_fs_path("compilerOptions.paths", t, &paths_base, errors);
                    }
                }
            }
        }
    }
}

fn validate_json_patched_deps(
    kit_dir: &Path,
    manifest_dir: &Path,
    rel: &str,
    field_label: &str,
    val: &serde_json::Value,
    errors: &mut Vec<String>,
) {
    let Some(map) = val.as_object() else {
        errors.push(format!("kit/{rel}: `{field_label}` must be a JSON object"));
        return;
    };
    for (k, v) in map {
        match v.as_str() {
            Some(p) if path_stays_within(kit_dir, manifest_dir, p) => {}
            Some(p) => errors.push(format!(
                "kit/{rel}: `{field_label}.{k}` patch path '{p}' escapes kit/"
            )),
            None => errors.push(format!(
                "kit/{rel}: `{field_label}.{k}` must be a string path"
            )),
        }
    }
}

fn run_standalone_ts_check(
    copied_ts_dir: &Path,
    subpackage_rel_dirs: &[String],
    errors: &mut Vec<String>,
) -> Result<()> {
    let has_pnpm = Command::new("pnpm")
        .arg("--version")
        .output()
        .is_ok_and(|out| out.status.success());
    if !has_pnpm {
        errors.push(
            "standalone extraction requires `pnpm` on PATH to verify kit/typescript".to_owned(),
        );
        return Ok(());
    }

    if copied_ts_dir.join("pnpm-lock.yaml").is_file() {
        let install_status = Command::new("pnpm")
            .args([
                "install",
                "--frozen-lockfile",
                "--prefer-offline",
                "--ignore-pnpmfile",
            ])
            .current_dir(copied_ts_dir)
            .status()
            .context("failed to invoke pnpm install for standalone kit/typescript test")?;
        if !install_status.success() {
            errors.push(
                "standalone extraction `pnpm install --frozen-lockfile` failed in kit/typescript"
                    .to_owned(),
            );
            return Ok(());
        }
    }

    let check_status = Command::new("pnpm")
        .args(["run", "check"])
        .current_dir(copied_ts_dir)
        .status()
        .context("failed to invoke pnpm run check for standalone kit/typescript test")?;
    if !check_status.success() {
        errors.push("standalone extraction `pnpm run check` failed in kit/typescript".to_owned());
        return Ok(());
    }

    for sub_rel in subpackage_rel_dirs {
        let sub_dir = copied_ts_dir.join(sub_rel);
        let sub_status = Command::new("pnpm")
            .args(["run", "check"])
            .current_dir(&sub_dir)
            .status()
            .with_context(|| {
                format!("failed to invoke pnpm run check in subpackage kit/typescript/{sub_rel}")
            })?;
        if !sub_status.success() {
            errors.push(format!(
                "standalone extraction `pnpm run check` failed in subpackage kit/typescript/{sub_rel}"
            ));
        }
    }

    Ok(())
}

fn check_skill_manifests(kit_dir: &Path, errors: &mut Vec<String>) -> Result<()> {
    let skills_dir = kit_dir.join("skills");
    if !skills_dir.is_dir() {
        return Ok(());
    }

    for entry in fs::read_dir(&skills_dir)? {
        let entry = entry?;
        if !entry.file_type()?.is_dir() {
            continue;
        }
        let dir_name = entry.file_name().to_string_lossy().into_owned();
        if dir_name.starts_with('.') {
            continue;
        }
        let skill_md = entry.path().join("SKILL.md");
        let rel = format!("kit/skills/{dir_name}/SKILL.md");
        if !skill_md.is_file() {
            errors.push(format!("{rel}: missing SKILL.md in skill directory"));
            continue;
        }
        let content = fs::read_to_string(&skill_md)?;
        let normalized = content.replace("\r\n", "\n");
        let Some(after_open) = normalized.strip_prefix("---\n") else {
            errors.push(format!(
                "{rel}: missing opening YAML frontmatter delimiter `---`"
            ));
            continue;
        };
        let Some((fm_block, _body)) = after_open.split_once("\n---\n") else {
            errors.push(format!(
                "{rel}: missing closing YAML frontmatter delimiter `---`"
            ));
            continue;
        };

        let mut seen_keys = BTreeSet::new();
        let mut has_desc_syntax_error = false;

        for (idx, line) in fm_block.lines().enumerate() {
            let line_no = idx + 2;
            let trimmed = line.trim();
            if trimmed.is_empty() || trimmed.starts_with('#') {
                continue;
            }
            if line.starts_with(' ') || line.starts_with('\t') {
                errors.push(format!(
                    "{rel}:{line_no}: multi-line or indented frontmatter values are forbidden for cross-agent compatibility; use single-line `description: \"...\"`"
                ));
                continue;
            }
            let Some((raw_key, raw_val)) = line.split_once(':') else {
                errors.push(format!("{rel}:{line_no}: malformed frontmatter line"));
                continue;
            };
            let key = raw_key.trim();
            if key.is_empty() {
                errors.push(format!("{rel}:{line_no}: malformed frontmatter line"));
                continue;
            }
            if !seen_keys.insert(key.to_owned()) {
                errors.push(format!(
                    "{rel}:{line_no}: duplicate frontmatter key `{key}`"
                ));
            }
            let val = raw_val.trim();
            if key == "description" {
                if matches!(val, ">-" | ">" | "|" | "|-" | ">+" | "|+") {
                    has_desc_syntax_error = true;
                    errors.push(format!(
                        "{rel}:{line_no}: block scalar `description: {val}` breaks line-oriented skill loaders; use single-line double-quoted `description: \"...\"`"
                    ));
                } else if !is_valid_single_line_double_quoted(val) {
                    has_desc_syntax_error = true;
                    errors.push(format!(
                        "{rel}:{line_no}: `description` must be a properly escaped single-line double-quoted string (`description: \"...\"`)"
                    ));
                }
            }
        }

        let parsed_yaml = match serde_yaml_ng::from_str::<serde_yaml_ng::Value>(fm_block) {
            Ok(v) => v,
            Err(err) => {
                errors.push(format!("{rel}: invalid YAML frontmatter: {err}"));
                continue;
            }
        };
        let Some(map) = parsed_yaml.as_mapping() else {
            errors.push(format!("{rel}: YAML frontmatter must be a mapping"));
            continue;
        };

        match map.get(serde_yaml_ng::Value::String("name".to_owned())) {
            Some(serde_yaml_ng::Value::String(n)) if n == &dir_name => {}
            Some(serde_yaml_ng::Value::String(n)) => errors.push(format!(
                "{rel}: frontmatter `name: {n}` does not match directory name `{dir_name}`"
            )),
            Some(_) => errors.push(format!("{rel}: frontmatter `name` must be a string")),
            None => errors.push(format!("{rel}: missing `name` in frontmatter")),
        }

        if !has_desc_syntax_error {
            match map.get(serde_yaml_ng::Value::String("description".to_owned())) {
                Some(serde_yaml_ng::Value::String(d))
                    if !d.trim().is_empty() && d.chars().count() <= 1024 => {}
                Some(serde_yaml_ng::Value::String(d)) if d.trim().is_empty() => {
                    errors.push(format!("{rel}: `description` must not be empty"));
                }
                Some(serde_yaml_ng::Value::String(d)) => errors.push(format!(
                    "{rel}: `description` exceeds 1024 characters ({} chars)",
                    d.chars().count()
                )),
                Some(_) => errors.push(format!("{rel}: `description` must be a string")),
                None => errors.push(format!("{rel}: missing valid `description` in frontmatter")),
            }
        }
    }
    Ok(())
}

fn is_valid_single_line_double_quoted(val: &str) -> bool {
    let bytes = val.as_bytes();
    if bytes.len() < 2 || bytes[0] != b'"' {
        return false;
    }
    let mut escaped = false;
    for (idx, ch) in val[1..].char_indices() {
        if escaped {
            escaped = false;
            continue;
        }
        if ch == '\\' {
            escaped = true;
        } else if ch == '"' {
            return 1 + idx + ch.len_utf8() == val.len();
        }
    }
    false
}
