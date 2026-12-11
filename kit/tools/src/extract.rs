use std::collections::BTreeSet;
use std::fs;
use std::path::{Component, Path, PathBuf};
use std::process::Command;

use anyhow::{Context, Result, bail};
use walkdir::WalkDir;

use crate::config::WorkspacePaths;

pub fn check_extraction(ws: &WorkspacePaths) -> Result<Vec<String>> {
    let kit_dir = ws.kit_dir();
    if !kit_dir.is_dir() {
        bail!("kit directory does not exist: {}", kit_dir.display());
    }

    let mut errors = Vec::new();

    // 1. Purity check: zero forbidden project terms or ID prefixes inside kit/
    check_purity(&kit_dir, ws, &mut errors)?;

    // 1b. Skill manifest check: valid single-line portable frontmatter on every kit/skills/*/SKILL.md
    check_skill_manifests(&kit_dir, &mut errors)?;

    // 2. Self-contained Rust Cargo.toml check (no `.workspace = true`)
    let (rust_lib_crates, has_tools) = check_cargo_manifests(&kit_dir, &mut errors)?;

    // 2b. Self-contained TypeScript package.json & tsconfig check inside kit/
    let has_ts_root = check_ts_manifests(&kit_dir, &mut errors)?;

    if !errors.is_empty() {
        return Ok(errors);
    }

    // 3. Isolated extraction build & test inside persistent target/extract-check/
    let extract_root = ws.root.join("target").join("extract-check");
    let scratch_root = extract_root.join("workspace");
    let cargo_target = extract_root.join("target");
    if scratch_root.exists() {
        fs::remove_dir_all(&scratch_root)?;
    }
    fs::create_dir_all(&scratch_root)?;
    fs::create_dir_all(&cargo_target)?;

    let copied_kit = scratch_root.join("kit");
    copy_dir_filtered(&kit_dir, &copied_kit)?;

    // Copy Cargo.lock if present so offline/reproducible builds resolve cleanly
    let lock_src = ws.root.join("Cargo.lock");
    if lock_src.is_file() {
        fs::copy(&lock_src, scratch_root.join("Cargo.lock"))?;
    }

    // Build standalone workspace manifest
    let mut members = Vec::new();
    if has_tools {
        members.push("\"kit/tools\"".to_owned());
    }
    for rel in &rust_lib_crates {
        members.push(format!("\"kit/{rel}\""));
    }

    if !rust_lib_crates.is_empty() {
        // Synthesize an independent consumer crate verifying external usage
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

    if has_ts_root {
        run_standalone_ts_check(&copied_kit.join("typescript"), &mut errors)?;
    }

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
        .filter_entry(|e| !should_skip_dir(e.path()))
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
            continue; // skip binary files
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

/// Splits CamelCase boundaries and replaces non-alphanumeric separators with single spaces,
/// lowercasing everything so `WidgetStatus`, `widgets`, `item_code`, and `item-code`
/// all normalize consistently for substring detection.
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
        .filter_entry(|e| !should_skip_dir(e.path()))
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
    let Ok(canon_kit) = kit_dir.canonicalize() else {
        return;
    };
    let mut path_specs = Vec::new();
    collect_toml_path_deps(val, &mut path_specs);
    for dep_path in path_specs {
        let joined = manifest_dir.join(&dep_path);
        match joined.canonicalize() {
            Ok(canon_target) if canon_target.starts_with(&canon_kit) => {}
            _ => errors.push(format!(
                "kit/{rel_dir}/Cargo.toml: path dependency '{dep_path}' escapes kit/"
            )),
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
        if should_skip_dir(&p) {
            continue;
        }
        let target = dst.join(entry.file_name());
        if p.is_dir() {
            copy_dir_filtered(&p, &target)?;
        } else if p.is_file() {
            fs::copy(&p, &target)?;
        }
    }
    Ok(())
}

fn should_skip_dir(path: &Path) -> bool {
    path.file_name().and_then(|n| n.to_str()).is_some_and(|n| {
        matches!(
            n,
            "target" | "build" | ".git" | "node_modules" | "dist" | "coverage" | ".turbo" | ".vite"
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

fn path_stays_in_kit(kit_dir: &Path, base_dir: &Path, raw_spec: &str) -> bool {
    let candidate = Path::new(raw_spec);
    if candidate.is_absolute() {
        let norm_kit = normalize_lexical_path(kit_dir);
        let norm_cand = normalize_lexical_path(candidate);
        if !norm_cand.starts_with(&norm_kit) {
            return false;
        }
    } else {
        let norm_kit = normalize_lexical_path(kit_dir);
        let norm_joined = normalize_lexical_path(&base_dir.join(candidate));
        if !norm_joined.starts_with(&norm_kit) {
            return false;
        }
    }
    let joined = base_dir.join(candidate);
    if joined.exists()
        && let (Ok(canon_kit), Ok(canon_target)) = (kit_dir.canonicalize(), joined.canonicalize())
        && !canon_target.starts_with(&canon_kit)
    {
        return false;
    }
    true
}

fn check_ts_manifests(kit_dir: &Path, errors: &mut Vec<String>) -> Result<bool> {
    let ts_root = kit_dir.join("typescript");
    let ts_root_pkg = ts_root.join("package.json");

    let mut pkg_files = Vec::new();
    let mut tsconfig_files = Vec::new();
    for entry in WalkDir::new(kit_dir)
        .into_iter()
        .filter_entry(|e| !should_skip_dir(e.path()))
    {
        let entry = entry?;
        if !entry.file_type().is_file() {
            continue;
        }
        let name = entry.file_name().to_string_lossy();
        if name == "package.json" {
            pkg_files.push(entry.into_path());
        } else if name == "tsconfig.json"
            || (name.starts_with("tsconfig.") && name.ends_with(".json"))
        {
            tsconfig_files.push(entry.into_path());
        }
    }
    pkg_files.sort();
    tsconfig_files.sort();

    let has_ts_assets = ts_root.is_dir() || !pkg_files.is_empty() || !tsconfig_files.is_empty();
    if !has_ts_assets {
        return Ok(false);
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

        if path == &ts_root_pkg {
            let check_script = obj
                .get("scripts")
                .and_then(serde_json::Value::as_object)
                .and_then(|s| s.get("check"))
                .and_then(serde_json::Value::as_str)
                .map(str::trim)
                .unwrap_or("");
            if check_script.is_empty() {
                has_valid_ts_root = false;
                errors.push(
                    "kit/typescript/package.json: root package.json must define a non-empty `scripts.check` command for standalone verification"
                        .to_owned(),
                );
            }
        }

        parsed_pkgs.push((path.clone(), rel, val));
    }

    for (path, rel, val) in &parsed_pkgs {
        let manifest_dir = path.parent().unwrap_or(kit_dir);
        let Some(obj) = val.as_object() else {
            continue;
        };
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
                let trimmed = spec.trim();
                if let Some(local_path) = trimmed
                    .strip_prefix("file:")
                    .or_else(|| trimmed.strip_prefix("link:"))
                    .or_else(|| trimmed.strip_prefix("portal:"))
                {
                    if !path_stays_in_kit(kit_dir, manifest_dir, local_path) {
                        errors.push(format!(
                            "kit/{rel}: dependency '{dep_name}' ('{trimmed}') escapes kit/"
                        ));
                    }
                } else if trimmed.starts_with('.') || trimmed.starts_with('/') {
                    if !path_stays_in_kit(kit_dir, manifest_dir, trimmed) {
                        errors.push(format!(
                            "kit/{rel}: dependency '{dep_name}' ('{trimmed}') escapes kit/"
                        ));
                    }
                } else if trimmed.starts_with("workspace:")
                    && !internal_pkg_names.contains(dep_name)
                {
                    errors.push(format!(
                        "kit/{rel}: workspace dependency '{dep_name}' ('{trimmed}') is not defined inside kit/"
                    ));
                }
            }
        }
    }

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

    Ok(has_valid_ts_root)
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

    let check_rel_ref = |field: &str, target: &str, base: &Path, errors: &mut Vec<String>| {
        let prefix = target.split('*').next().unwrap_or(target);
        if (prefix.starts_with('.') || prefix.starts_with('/'))
            && !path_stays_in_kit(kit_dir, base, prefix)
        {
            errors.push(format!(
                "kit/{rel}: tsconfig `{field}` path '{target}' escapes kit/"
            ));
        }
    };

    if let Some(ext) = obj.get("extends") {
        if let Some(s) = ext.as_str() {
            check_rel_ref("extends", s, cfg_dir, errors);
        } else if let Some(arr) = ext.as_array() {
            for item in arr.iter().filter_map(serde_json::Value::as_str) {
                check_rel_ref("extends", item, cfg_dir, errors);
            }
        }
    }

    if let Some(refs) = obj.get("references").and_then(serde_json::Value::as_array) {
        for r in refs {
            if let Some(p) = r.get("path").and_then(serde_json::Value::as_str) {
                check_rel_ref("references", p, cfg_dir, errors);
            }
        }
    }

    for list_field in ["include", "files"] {
        if let Some(items) = obj.get(list_field).and_then(serde_json::Value::as_array) {
            for item in items.iter().filter_map(serde_json::Value::as_str) {
                check_rel_ref(list_field, item, cfg_dir, errors);
            }
        }
    }

    if let Some(co) = obj
        .get("compilerOptions")
        .and_then(serde_json::Value::as_object)
    {
        let mut paths_base = cfg_dir.to_path_buf();
        if let Some(base_url) = co.get("baseUrl").and_then(serde_json::Value::as_str) {
            check_rel_ref("compilerOptions.baseUrl", base_url, cfg_dir, errors);
            paths_base = cfg_dir.join(base_url);
        }
        if let Some(paths_map) = co.get("paths").and_then(serde_json::Value::as_object) {
            for targets in paths_map.values() {
                if let Some(arr) = targets.as_array() {
                    for t in arr.iter().filter_map(serde_json::Value::as_str) {
                        check_rel_ref("compilerOptions.paths", t, &paths_base, errors);
                    }
                }
            }
        }
    }
}

fn strip_jsonc_comments_and_trailing_commas(src: &str) -> String {
    let bytes = src.as_bytes();
    let mut no_comments = String::with_capacity(src.len());
    let mut i = 0usize;
    let mut in_str = false;

    while i < bytes.len() {
        if in_str {
            if bytes[i] == b'\\' && i + 1 < bytes.len() {
                no_comments.push(bytes[i] as char);
                no_comments.push(bytes[i + 1] as char);
                i += 2;
                continue;
            }
            if bytes[i] == b'"' {
                in_str = false;
            }
            let ch = src[i..].chars().next().unwrap_or(' ');
            no_comments.push(ch);
            i += ch.len_utf8();
            continue;
        }
        if bytes[i] == b'"' {
            in_str = true;
            no_comments.push('"');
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
                    no_comments.push('\n');
                }
                i += 1;
            }
            i = (i + 2).min(bytes.len());
            continue;
        }
        let ch = src[i..].chars().next().unwrap_or(' ');
        no_comments.push(ch);
        i += ch.len_utf8();
    }

    // Remove trailing commas immediately preceding `}` or `]` outside strings.
    let cb = no_comments.as_bytes();
    let mut out = String::with_capacity(no_comments.len());
    let mut j = 0usize;
    let mut str_mode = false;
    while j < cb.len() {
        if str_mode {
            if cb[j] == b'\\' && j + 1 < cb.len() {
                out.push(cb[j] as char);
                out.push(cb[j + 1] as char);
                j += 2;
                continue;
            }
            if cb[j] == b'"' {
                str_mode = false;
            }
            let ch = no_comments[j..].chars().next().unwrap_or(' ');
            out.push(ch);
            j += ch.len_utf8();
            continue;
        }
        if cb[j] == b'"' {
            str_mode = true;
            out.push('"');
            j += 1;
            continue;
        }
        if cb[j] == b',' {
            let mut k = j + 1;
            while k < cb.len() && cb[k].is_ascii_whitespace() {
                k += 1;
            }
            if k < cb.len() && (cb[k] == b'}' || cb[k] == b']') {
                j += 1;
                continue;
            }
        }
        let ch = no_comments[j..].chars().next().unwrap_or(' ');
        out.push(ch);
        j += ch.len_utf8();
    }
    out
}

fn resolve_pnpm_launcher() -> Option<(String, Vec<String>)> {
    let candidates: &[(&str, &[&str])] = &[
        ("pnpm", &[]),
        ("corepack", &["pnpm"]),
        ("npx", &["--yes", "pnpm@10"]),
    ];
    for (bin, prefix) in candidates {
        let mut cmd = Command::new(bin);
        cmd.args(*prefix).arg("--version");
        if cmd.output().is_ok_and(|out| out.status.success()) {
            return Some((
                (*bin).to_owned(),
                prefix.iter().map(|s| (*s).to_owned()).collect(),
            ));
        }
    }
    None
}

fn run_standalone_ts_check(copied_ts_dir: &Path, errors: &mut Vec<String>) -> Result<()> {
    let Some((bin, prefix_args)) = resolve_pnpm_launcher() else {
        errors.push(
            "standalone extraction requires `pnpm` (or `corepack` / `npx`) to verify kit/typescript"
                .to_owned(),
        );
        return Ok(());
    };

    if copied_ts_dir.join("pnpm-lock.yaml").is_file() {
        let install_status = Command::new(&bin)
            .args(&prefix_args)
            .args(["install", "--frozen-lockfile", "--prefer-offline"])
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

    let check_status = Command::new(&bin)
        .args(&prefix_args)
        .args(["run", "check"])
        .current_dir(copied_ts_dir)
        .status()
        .context("failed to invoke pnpm run check for standalone kit/typescript test")?;
    if !check_status.success() {
        errors.push("standalone extraction `pnpm run check` failed in kit/typescript".to_owned());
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
