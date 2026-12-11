use std::path::{Component, Path, PathBuf};

use regex::Regex;

/// Lexically normalizes `.` and `..` components without touching the filesystem.
pub fn normalize_lexical_path(path: &Path) -> PathBuf {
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

/// Checks whether `raw_spec` (which may contain glob suffixes like `/**` or `/*`) resolved
/// relative to `base_dir` stays strictly inside `boundary`, both lexically and through any
/// existing symlink ancestors on disk.
pub fn path_stays_within(boundary: &Path, base_dir: &Path, raw_spec: &str) -> bool {
    let trimmed = raw_spec.trim();
    if trimmed.is_empty() {
        return true;
    }
    let without_neg = trimmed.strip_prefix('!').unwrap_or(trimmed).trim();
    let prefix = without_neg.split('*').next().unwrap_or(without_neg);
    let candidate = if prefix.is_empty() {
        Path::new(".")
    } else {
        Path::new(prefix)
    };

    let norm_boundary = normalize_lexical_path(boundary);
    let joined = if candidate.is_absolute() {
        candidate.to_path_buf()
    } else {
        base_dir.join(candidate)
    };
    let norm_joined = normalize_lexical_path(&joined);
    if !norm_joined.starts_with(&norm_boundary) {
        return false;
    }

    // Symlink check: resolve deepest existing ancestor on disk and re-attach remaining components.
    if let Ok(canon_boundary) = boundary.canonicalize() {
        let mut probe = joined.as_path();
        let mut tail: Vec<Component<'_>> = Vec::new();
        while !probe.exists() {
            if let Some(name) = probe.file_name() {
                tail.push(Component::Normal(name));
            }
            match probe.parent() {
                Some(p) if !p.as_os_str().is_empty() => probe = p,
                _ => break,
            }
        }
        if probe.exists()
            && let Ok(mut canon_probe) = probe.canonicalize()
        {
            for comp in tail.into_iter().rev() {
                canon_probe.push(comp);
            }
            let norm_canon = normalize_lexical_path(&canon_probe);
            if !norm_canon.starts_with(&canon_boundary) {
                return false;
            }
        }
    }

    true
}

/// Context-aware directory skip predicate so package-root build outputs (`node_modules`, `dist`,
/// `coverage`, `target`) are skipped without blinding scans to source folders like `src/dist/`
/// or `kit/rust/<crate>/build/`.
pub fn should_skip_artifact_dir(path: &Path) -> bool {
    let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
        return false;
    };
    if name == ".git" {
        return true;
    }
    let Some(parent) = path.parent() else {
        return false;
    };
    if name == "target" {
        return parent.join("Cargo.toml").is_file() || parent.join("project.toml").is_file();
    }
    if matches!(
        name,
        "node_modules" | "dist" | "coverage" | ".turbo" | ".vite" | "build"
    ) {
        return parent.join("package.json").is_file()
            || parent.join("pnpm-workspace.yaml").is_file()
            || parent.join("gleam.toml").is_file();
    }
    false
}

pub fn is_js_or_ts_ext(ext: &str) -> bool {
    matches!(
        ext,
        "ts" | "tsx" | "js" | "jsx" | "mjs" | "cjs" | "mts" | "cts"
    )
}

pub fn is_style_ext(ext: &str) -> bool {
    matches!(ext, "css" | "scss")
}

pub fn is_markup_ext(ext: &str) -> bool {
    ext == "html"
}

pub fn is_web_test_file(rel: &str) -> bool {
    const SUFFIXES: &[&str] = &[
        ".test.ts",
        ".test.tsx",
        ".test.js",
        ".test.jsx",
        ".test.mts",
        ".test.mjs",
        ".spec.ts",
        ".spec.tsx",
        ".spec.js",
        ".spec.jsx",
        ".steps.ts",
        ".steps.tsx",
        ".steps.js",
        ".steps.jsx",
    ];
    SUFFIXES.iter().any(|s| rel.ends_with(s))
}

/// UTF-8 safe JSONC comment (`//`, `/* */`) and trailing-comma stripper.
/// Uses `char` iteration exclusively so escaped multibyte characters (`\é`, `\🚀`) never panic.
pub fn strip_jsonc_comments_and_trailing_commas(src: &str) -> String {
    let mut no_comments = String::with_capacity(src.len());
    let mut chars = src.chars().peekable();
    let mut in_str = false;

    while let Some(ch) = chars.next() {
        if in_str {
            no_comments.push(ch);
            if ch == '\\' {
                if let Some(escaped) = chars.next() {
                    no_comments.push(escaped);
                }
                continue;
            }
            if ch == '"' {
                in_str = false;
            }
            continue;
        }
        if ch == '"' {
            in_str = true;
            no_comments.push('"');
            continue;
        }
        if ch == '/' {
            if chars.peek() == Some(&'/') {
                let _ = chars.next();
                for c in chars.by_ref() {
                    if c == '\n' {
                        no_comments.push('\n');
                        break;
                    }
                }
                continue;
            }
            if chars.peek() == Some(&'*') {
                let _ = chars.next();
                while let Some(c) = chars.next() {
                    if c == '\n' {
                        no_comments.push('\n');
                    } else if c == '*' && chars.peek() == Some(&'/') {
                        let _ = chars.next();
                        break;
                    }
                }
                continue;
            }
        }
        no_comments.push(ch);
    }

    // Second pass: strip commas immediately followed (ignoring whitespace) by `}` or `]` outside strings.
    let mut out = String::with_capacity(no_comments.len());
    let mut chars2 = no_comments.chars().peekable();
    let mut str_mode = false;

    while let Some(ch) = chars2.next() {
        if str_mode {
            out.push(ch);
            if ch == '\\' {
                if let Some(escaped) = chars2.next() {
                    out.push(escaped);
                }
                continue;
            }
            if ch == '"' {
                str_mode = false;
            }
            continue;
        }
        if ch == '"' {
            str_mode = true;
            out.push('"');
            continue;
        }
        if ch == ',' {
            let mut lookahead = chars2.clone();
            let mut drop_comma = false;
            for next_ch in lookahead.by_ref() {
                if next_ch.is_whitespace() {
                    continue;
                }
                if next_ch == '}' || next_ch == ']' {
                    drop_comma = true;
                }
                break;
            }
            if drop_comma {
                continue;
            }
        }
        out.push(ch);
    }

    out
}

pub fn line_number_at_offset(src: &str, byte_offset: usize) -> usize {
    let end = byte_offset.min(src.len());
    src.as_bytes()[..end]
        .iter()
        .filter(|b| **b == b'\n')
        .count()
        + 1
}

/// Extracts module/asset specifiers (with 1-based line numbers) across multi-line raw JS/TS and CSS/SCSS source.
/// Intentionally operates on raw text (fail-closed) so JSX apostrophes (`Don't`) never desynchronize scanning.
pub fn extract_module_specifiers(src: &str, is_style: bool) -> Vec<(usize, String)> {
    let mut out = Vec::new();

    if is_style {
        let css_import_re =
            Regex::new(r#"@import\s+(?:url\(\s*)?['"]?([^'"\)\s;]+)"#).expect("valid css @import");
        let css_url_re = Regex::new(r#"\burl\(\s*['"]?([^'"\)\s]+)"#).expect("valid css url()");
        for cap in css_import_re.captures_iter(src) {
            if let Some(m) = cap.get(1) {
                push_specifier(&mut out, src, m.start(), m.as_str());
            }
        }
        for cap in css_url_re.captures_iter(src) {
            if let Some(m) = cap.get(1) {
                let s = m.as_str();
                if !s.starts_with("data:")
                    && !s.starts_with("http://")
                    && !s.starts_with("https://")
                    && !s.starts_with('#')
                {
                    push_specifier(&mut out, src, m.start(), s);
                }
            }
        }
        return out;
    }

    // 1. Static ESM import/export ... from "..." (multi-line safe)
    let esm_from_re = Regex::new(
        r#"(?s)\b(?:import|export)\b(?:\s+type)?(?:\s+\*\s+as\s+[A-Za-z0-9_$]+|\s+\*|\s+[A-Za-z0-9_$]+(?:\s*,\s*\{[^}]*\})?|\s*\{[^}]*\})\s*from\s*['"`]([^'"`\n]+)['"`]"#,
    )
    .expect("valid esm from regex");
    for cap in esm_from_re.captures_iter(src) {
        if let Some(m) = cap.get(1) {
            push_specifier(&mut out, src, m.start(), m.as_str());
        }
    }

    // 2. Side-effect import "..."
    let side_effect_re =
        Regex::new(r#"(?m)^\s*import\s*['"`]([^'"`\n]+)['"`]"#).expect("valid side-effect regex");
    for cap in side_effect_re.captures_iter(src) {
        if let Some(m) = cap.get(1) {
            push_specifier(&mut out, src, m.start(), m.as_str());
        }
    }

    // 3. Dynamic import(...) and require(...) across newlines (including template literals)
    let dyn_import_re = Regex::new(
        r#"(?s)\b(?:import|require)\s*\(\s*(?:/\*.*?\*/\s*)?(?:'([^']+)'|"([^"]+)"|`([^`]+)`)"#,
    )
    .expect("valid dynamic import regex");
    for cap in dyn_import_re.captures_iter(src) {
        if let Some(m) = cap.get(1).or_else(|| cap.get(2)).or_else(|| cap.get(3)) {
            push_specifier(&mut out, src, m.start(), m.as_str());
        }
    }

    // 4. Vite import.meta.glob(...) — single literal or array of literals
    let glob_re = Regex::new(
        r#"(?s)\bimport\.meta\.glob(?:<[^>]*>)?\s*\(\s*(?:\[([^\]]*)\]|'([^']+)'|"([^"]+)"|`([^`]+)`)"#,
    )
    .expect("valid import.meta.glob regex");
    let literal_re =
        Regex::new(r#"(?:'([^']+)'|"([^"]+)"|`([^`]+)`)"#).expect("valid string literal regex");
    for cap in glob_re.captures_iter(src) {
        if let Some(arr) = cap.get(1) {
            let base_offset = arr.start();
            for item in literal_re.captures_iter(arr.as_str()) {
                if let Some(m) = item.get(1).or_else(|| item.get(2)).or_else(|| item.get(3)) {
                    push_specifier(&mut out, src, base_offset + m.start(), m.as_str());
                }
            }
        } else if let Some(m) = cap.get(2).or_else(|| cap.get(3)).or_else(|| cap.get(4)) {
            push_specifier(&mut out, src, m.start(), m.as_str());
        }
    }

    // 5. new URL(..., import.meta.url) across newlines
    let url_meta_re = Regex::new(
        r#"(?s)\bnew\s+URL\s*\(\s*(?:'([^']+)'|"([^"]+)"|`([^`]+)`)\s*,\s*import\.meta\.url\b"#,
    )
    .expect("valid new URL import.meta.url regex");
    for cap in url_meta_re.captures_iter(src) {
        if let Some(m) = cap.get(1).or_else(|| cap.get(2)).or_else(|| cap.get(3)) {
            push_specifier(&mut out, src, m.start(), m.as_str());
        }
    }

    out.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.cmp(&b.1)));
    out.dedup();
    out
}

fn push_specifier(out: &mut Vec<(usize, String)>, src: &str, start_offset: usize, raw: &str) {
    let static_prefix = raw.split("${").next().unwrap_or(raw).trim();
    if !static_prefix.is_empty() {
        out.push((
            line_number_at_offset(src, start_offset),
            static_prefix.to_owned(),
        ));
    }
}
