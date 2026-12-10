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

    // 4. Standalone Gleam package checks if kit/gleam/* exists
    let gleam_dir = copied_kit.join("gleam");
    if gleam_dir.is_dir() {
        let mut pkg_dirs: Vec<std::path::PathBuf> = fs::read_dir(&gleam_dir)?
            .filter_map(Result::ok)
            .map(|e| e.path())
            .filter(|p| p.is_dir() && p.join("gleam.toml").is_file())
            .collect();
        pkg_dirs.sort();

        for pkg_dir in pkg_dirs {
            let pkg_name = pkg_dir
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default();
            // Reuse cached Hex packages if already downloaded in source kit/gleam/<pkg>/build/packages
            let src_packages = kit_dir
                .join("gleam")
                .join(&pkg_name)
                .join("build")
                .join("packages");
            if src_packages.is_dir() {
                copy_dir_all(&src_packages, &pkg_dir.join("build").join("packages"))?;
            }
            let status = Command::new("gleam")
                .arg("test")
                .current_dir(&pkg_dir)
                .status()
                .with_context(|| format!("failed to run `gleam test` in {}", pkg_dir.display()))?;
            if !status.success() {
                errors.push(format!(
                    "standalone extraction `gleam test` failed for kit/gleam/{pkg_name}"
                ));
            }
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
    let prefixes = &ws.project.purity.forbidden_id_prefixes;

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
            for prefix in prefixes {
                if line.contains(prefix) {
                    errors.push(format!(
                        "kit/{rel}:{}: forbidden project identifier prefix '{prefix}' found inside kit/",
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
            let rel_dir = crate::okf::rel_posix(kit_dir, path.parent().unwrap_or(kit_dir));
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

fn copy_dir_all(src: &Path, dst: &Path) -> Result<()> {
    fs::create_dir_all(dst)?;
    for entry in fs::read_dir(src)? {
        let entry = entry?;
        let p = entry.path();
        let target = dst.join(entry.file_name());
        if p.is_dir() {
            copy_dir_all(&p, &target)?;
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
