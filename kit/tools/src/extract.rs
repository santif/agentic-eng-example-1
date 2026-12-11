use std::collections::BTreeSet;
use std::fs;
use std::path::Path;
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
    path.file_name()
        .and_then(|n| n.to_str())
        .is_some_and(|n| matches!(n, "target" | "build" | ".git"))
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
