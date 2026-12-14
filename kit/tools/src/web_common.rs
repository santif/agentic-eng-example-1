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

/// Resolves an out-of-repository base directory for `specctl extract-check` that:
/// 1. Never lies inside `repo_root` (preventing upward Node `node_modules` leaks), and
/// 2. Prefers `SPECCTL_EXTRACT_DIR` or `$XDG_CACHE_HOME` / `$HOME/.cache` over `/tmp` `tmpfs`
///    so `pnpm install` can hardlink/reflink from the user's pnpm store without `EDQUOT`.
pub fn resolve_out_of_repo_extract_base(repo_root: &Path) -> PathBuf {
    resolve_out_of_repo_extract_base_with_env(
        repo_root,
        std::env::var("SPECCTL_EXTRACT_DIR").ok().as_deref(),
        std::env::var("XDG_CACHE_HOME").ok().as_deref(),
        std::env::var("HOME").ok().as_deref(),
    )
}

pub fn resolve_out_of_repo_extract_base_with_env(
    repo_root: &Path,
    explicit_dir: Option<&str>,
    xdg_cache: Option<&str>,
    home: Option<&str>,
) -> PathBuf {
    let norm_repo = normalize_lexical_path(repo_root);
    let is_outside_repo = |candidate: &Path| -> bool {
        let norm_cand = normalize_lexical_path(candidate);
        !norm_cand.starts_with(&norm_repo)
    };

    if let Some(explicit) = explicit_dir {
        let p = PathBuf::from(explicit.trim());
        if !p.as_os_str().is_empty() && p.is_absolute() && is_outside_repo(&p) {
            return p;
        }
    }

    if let Some(xdg) = xdg_cache {
        let p = PathBuf::from(xdg.trim()).join("specctl-extract");
        if p.is_absolute() && is_outside_repo(&p) {
            return p;
        }
    }

    if let Some(h) = home {
        let p = PathBuf::from(h.trim())
            .join(".cache")
            .join("specctl-extract");
        if p.is_absolute() && is_outside_repo(&p) {
            return p;
        }
    }

    std::env::temp_dir().join("specctl-extract")
}

/// Replaces common JS current-directory interpolations (`${__dirname}`, `${import.meta.dirname}`,
/// `${process.cwd()}`) with `.` before splitting dynamic `${...}` suffixes.
pub fn expand_js_dir_interpolation(raw: &str) -> String {
    raw.replace("${__dirname}", ".")
        .replace("${import.meta.dirname}", ".")
        .replace("${process.cwd()}", ".")
}

/// Converts string-concatenation fragments like `'/../portal-b/src'` (from `__dirname + '/../portal-b/src'`)
/// into relative `'../portal-b/src'` so lexical resolution anchors to the enclosing file rather than `/`.
pub fn normalize_js_concat_path(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed == "/.." || trimmed.starts_with("/../") {
        trimmed.trim_start_matches('/').to_owned()
    } else {
        trimmed.to_owned()
    }
}

/// Expands TypeScript 5.5+ `${configDir}` placeholders against `base_dir`.
pub fn expand_tsconfig_dir_placeholder(raw_spec: &str, base_dir: &Path) -> String {
    if raw_spec.contains("${configDir}") {
        raw_spec.replace("${configDir}", &base_dir.to_string_lossy())
    } else {
        raw_spec.to_owned()
    }
}

/// Checks whether `raw_spec` (which may contain `${configDir}` or glob suffixes like `/**`)
/// resolved relative to `base_dir` stays strictly inside `boundary`, both lexically and through
/// any existing symlink ancestors on disk.
pub fn path_stays_within(boundary: &Path, base_dir: &Path, raw_spec: &str) -> bool {
    let expanded = expand_tsconfig_dir_placeholder(raw_spec.trim(), base_dir);
    let trimmed = expanded.trim();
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

pub fn is_bundler_config_filename(file_name: &str) -> bool {
    const CONFIG_EXTS: &[&str] = &[
        ".config.ts",
        ".config.tsx",
        ".config.js",
        ".config.jsx",
        ".config.mjs",
        ".config.cjs",
        ".config.mts",
        ".config.cts",
    ];
    CONFIG_EXTS.iter().any(|s| file_name.ends_with(s))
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

/// Returns `true` for web test files (`*.test.*`, `*.spec.*`, `*.steps.*`) as well as test-support
/// modules (`setupTests*`, `vitest.setup*`, `jest.setup*`, `*.test-utils.*`, `mocks/`, `test-support/`, `__tests__/`).
pub fn is_web_test_or_support_file(rel: &str) -> bool {
    if is_web_test_file(rel) {
        return true;
    }
    let fname = rel.rsplit('/').next().unwrap_or(rel);
    if fname.starts_with("setupTests.")
        || fname.starts_with("setup-tests.")
        || fname.starts_with("vitest.setup.")
        || fname.starts_with("jest.setup.")
        || fname.contains(".test-utils.")
        || fname.contains(".test-support.")
        || fname.contains(".mock.")
        || fname.contains(".mocks.")
    {
        return true;
    }
    [
        "/mocks/",
        "/__mocks__/",
        "/__tests__/",
        "/test-support/",
        "/test-utils/",
        "/testing/",
    ]
    .iter()
    .any(|seg| rel.contains(seg))
}

/// Matches `pkg` or a clean subpath `pkg/<sub>` while rejecting any `.` or `..` path-traversal segments
/// (such as `@kit/testing/../../stub`).
pub fn matches_clean_pkg_or_subpath(spec: &str, pkg: &str) -> bool {
    let clean_no_traversal = !spec.split('/').any(|seg| seg == "." || seg == "..");
    clean_no_traversal && (spec == pkg || spec.starts_with(&format!("{pkg}/")))
}

/// Given the byte index of an opening `'('` in `src`, returns the byte index immediately AFTER the
/// matching closing `')'`, respecting `'...'`, `"..."`, and `` `...` `` string literals.
pub fn find_balanced_paren_end(src: &str, open_paren_idx: usize) -> Option<usize> {
    if src.as_bytes().get(open_paren_idx) != Some(&b'(') {
        return None;
    }
    let mut depth = 0usize;
    let mut quote: Option<char> = None;
    let mut chars = src[open_paren_idx..].char_indices().peekable();
    while let Some((rel_idx, ch)) = chars.next() {
        if let Some(q) = quote {
            if ch == '\\' {
                let _ = chars.next();
                continue;
            }
            if ch == q || (ch == '\n' && (q == '\'' || q == '"')) {
                quote = None;
            }
            continue;
        }
        match ch {
            '\'' | '"' | '`' => quote = Some(ch),
            '(' => depth += 1,
            ')' => {
                depth = depth.saturating_sub(1);
                if depth == 0 {
                    return Some(open_paren_idx + rel_idx + 1);
                }
            }
            _ => {}
        }
    }
    None
}

/// UTF-8 safe JSONC comment (`//`, `/* */`) and trailing-comma stripper.
/// Uses `char` iteration exclusively so escaped multibyte characters (`\é`, `\🚀`) never panic,
/// and preserves `\"` inside strings so `//` inside string values is never stripped (`W-M26`).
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

/// Strips JS/TS `//` and `/* ... */` comments while preserving line structure and remaining
/// JSX-contraction-safe (`<p>Don't</p>`): single/double quotes reset at unescaped `\n` and
/// word-internal contractions (`[A-Za-z]'[A-Za-z]`) never enter string mode.
/// Used ONLY where comments must not spoof required calls (`trace.rs`) or trigger `#1234` issue
/// false positives (`L1`); import boundary checks continue scanning raw text fail-closed.
pub fn strip_js_comments_jsx_safe(src: &str) -> String {
    let mut out = String::with_capacity(src.len());
    let mut chars = src.chars().peekable();
    let mut quote: Option<char> = None;
    let mut prev_non_quote: Option<char> = None;

    while let Some(ch) = chars.next() {
        if let Some(q) = quote {
            out.push(ch);
            if ch == '\\' {
                if let Some(esc) = chars.next() {
                    out.push(esc);
                }
                continue;
            }
            if ch == '\n' && (q == '\'' || q == '"') {
                // JS single/double-quoted literals cannot span unescaped newlines.
                quote = None;
                prev_non_quote = Some('\n');
                continue;
            }
            if ch == q {
                quote = None;
            }
            continue;
        }

        if matches!(ch, '\'' | '"' | '`') {
            let is_word_apostrophe = ch == '\''
                && prev_non_quote.is_some_and(|p| p.is_ascii_alphanumeric())
                && chars.peek().is_some_and(|n| n.is_ascii_alphanumeric());
            out.push(ch);
            if !is_word_apostrophe {
                quote = Some(ch);
            }
            prev_non_quote = Some(ch);
            continue;
        }

        if ch == '/' {
            if chars.peek() == Some(&'/') {
                let _ = chars.next();
                for c in chars.by_ref() {
                    if c == '\n' {
                        out.push('\n');
                        break;
                    }
                }
                prev_non_quote = Some('\n');
                continue;
            }
            if chars.peek() == Some(&'*') {
                let _ = chars.next();
                while let Some(c) = chars.next() {
                    if c == '\n' {
                        out.push('\n');
                    } else if c == '*' && chars.peek() == Some(&'/') {
                        let _ = chars.next();
                        break;
                    }
                }
                prev_non_quote = Some(' ');
                continue;
            }
        }

        out.push(ch);
        prev_non_quote = Some(ch);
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
/// Operates on raw text (fail-closed) so JSX apostrophes never blind boundary checks.
pub fn extract_module_specifiers(
    src: &str,
    is_style: bool,
    is_bundler_config: bool,
) -> Vec<(usize, String)> {
    let mut out = Vec::new();

    if is_style {
        // CSS/SCSS `@import`, `@use`, and `@forward`
        let css_at_re = Regex::new(r#"@(?:import|use|forward)\s+(?:url\(\s*)?['"]?([^'"\)\s;]+)"#)
            .expect("valid css @import/@use/@forward");
        // CSS Modules `composes: className from '...'`
        let css_composes_re = Regex::new(r#"\bcomposes\s*:[^;\n{}]*?\bfrom\s*['"]([^'"]+)['"]"#)
            .expect("valid css composes regex");
        let css_url_re = Regex::new(r#"\burl\(\s*['"]?([^'"\)\s]+)"#).expect("valid css url()");

        for cap in css_at_re.captures_iter(src) {
            if let Some(m) = cap.get(1) {
                push_specifier(&mut out, src, m.start(), m.as_str());
            }
        }
        for cap in css_composes_re.captures_iter(src) {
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
        out.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.cmp(&b.1)));
        out.dedup();
        return out;
    }

    // 1. Static ESM import/export ... from "..." (including `import D, * as NS from` and `import D, { a } from`)
    let esm_from_re = Regex::new(
        r#"(?s)\b(?:import|export)\b(?:\s+type)?(?:\s+\*\s+as\s+[A-Za-z0-9_$]+|\s+\*|\s+[A-Za-z0-9_$]+(?:\s*,\s*(?:\*\s+as\s+[A-Za-z0-9_$]+|\{[^}]*\}))?|\s*\{[^}]*\})\s*from\s*['"`]([^'"`\n]+)['"`]"#,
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

    // 3. Dynamic import(...), require(...), require.resolve(...), vi.importActual/mock(...), jest.requireActual/mock(...)
    let dyn_import_re = Regex::new(
        r#"(?s)\b(?:import|require(?:\s*\.\s*resolve)?|(?:vi|jest)\s*\.\s*(?:importActual|importMock|requireActual|mock|doMock))\s*(?:<[^>]*>)?\s*\(\s*(?:/\*.*?\*/\s*)?(?:'([^']+)'|"([^"]+)"|`([^`]+)`)"#,
    )
    .expect("valid dynamic import regex");
    for cap in dyn_import_re.captures_iter(src) {
        if let Some(m) = cap.get(1).or_else(|| cap.get(2)).or_else(|| cap.get(3)) {
            push_specifier(&mut out, src, m.start(), m.as_str());
        }
    }

    // 4. Vite import.meta.glob(...)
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

    // 6. `node:path` / `path` calls across default (`nodePath.resolve(...)`), namespace (`p.join(...)`),
    //    ambient `path.join(...)` / `path.resolve(...)`, CJS `require('node:path')`, and named/aliased
    //    `join` / `resolve` (`import { join as j } from 'node:path'; j(...)`), NEVER matching member calls
    //    like `segments.join('/')` or `Promise.resolve('/')`.
    let is_node_path_spec = |spec: &str| {
        matches!(spec, "node:path" | "path")
            || spec.starts_with("node:path/")
            || spec.starts_with("path/")
    };
    let mut path_obj_idents = std::collections::BTreeSet::new();
    path_obj_idents.insert("path".to_owned());
    let mut path_fn_idents = std::collections::BTreeSet::new();

    let code_for_bindings = strip_js_comments_jsx_safe(src);
    for (spec, exported, local) in extract_runtime_value_bindings(&code_for_bindings) {
        if is_node_path_spec(&spec) {
            if matches!(exported.as_str(), "*" | "default") {
                path_obj_idents.insert(local);
            } else if matches!(exported.as_str(), "join" | "resolve") {
                path_fn_idents.insert(local);
            }
        }
    }

    let cjs_path_obj_re = Regex::new(
        r#"\b(?:const|let|var)\s+([A-Za-z0-9_$]+)\s*=\s*require\s*\(\s*['"](?:node:)?path(?:/posix|/win32)?['"]\s*\)"#,
    )
    .expect("valid cjs path obj regex");
    for cap in cjs_path_obj_re.captures_iter(&code_for_bindings) {
        path_obj_idents.insert(cap[1].to_owned());
    }
    let cjs_path_destruct_re = Regex::new(
        r#"\b(?:const|let|var)\s*\{([^}]*)\}\s*=\s*require\s*\(\s*['"](?:node:)?path(?:/posix|/win32)?['"]\s*\)"#,
    )
    .expect("valid cjs path destruct regex");
    for cap in cjs_path_destruct_re.captures_iter(&code_for_bindings) {
        for raw_item in cap[1].split(',') {
            let item = raw_item.trim();
            if let Some((orig, alias)) = item.split_once(':') {
                let o = orig.trim();
                let a = alias.trim();
                if matches!(o, "join" | "resolve") && !a.is_empty() {
                    path_fn_idents.insert(a.to_owned());
                }
            } else if matches!(item, "join" | "resolve") {
                path_fn_idents.insert(item.to_owned());
            }
        }
    }

    let collect_path_args = |args_str: &str,
                             start_offset: usize,
                             out: &mut Vec<(usize, String)>| {
        let mut joined_rel = PathBuf::new();
        let mut has_rel = false;
        for lit in literal_re.captures_iter(args_str) {
            if let Some(m) = lit.get(1).or_else(|| lit.get(2)).or_else(|| lit.get(3)) {
                let expanded = normalize_js_concat_path(&expand_js_dir_interpolation(m.as_str()));
                let seg = expanded.split("${").next().unwrap_or(&expanded).trim();
                if !seg.is_empty() {
                    joined_rel.push(seg);
                    if seg.starts_with('.') || seg.starts_with('/') || seg.contains("..") {
                        has_rel = true;
                    }
                }
            }
        }
        if has_rel {
            push_specifier(out, src, start_offset, &joined_rel.to_string_lossy());
        }
    };

    for obj_ident in &path_obj_idents {
        let pat = format!(
            r"(?s)\b{}\s*\.\s*(?:resolve|join)\s*\(",
            regex::escape(obj_ident)
        );
        if let Ok(re) = Regex::new(&pat) {
            for m in re.find_iter(src) {
                let open_idx = m.end() - 1;
                if let Some(close_end) = find_balanced_paren_end(src, open_idx) {
                    collect_path_args(&src[open_idx + 1..close_end - 1], open_idx + 1, &mut out);
                }
            }
        }
    }

    for fn_ident in &path_fn_idents {
        let pat = format!(r"(?s)\b({})\s*\(", regex::escape(fn_ident));
        if let Ok(re) = Regex::new(&pat) {
            for cap in re.captures_iter(src) {
                let Some(whole) = cap.get(0) else {
                    continue;
                };
                let Some(id_m) = cap.get(1) else {
                    continue;
                };
                let before_trimmed = src[..id_m.start()].trim_end();
                if before_trimmed.ends_with('.') || before_trimmed.ends_with("function") {
                    continue;
                }
                let open_idx = whole.end() - 1;
                if let Some(close_end) = find_balanced_paren_end(src, open_idx) {
                    collect_path_args(&src[open_idx + 1..close_end - 1], open_idx + 1, &mut out);
                }
            }
        }
    }

    // 7. `(fs.)readFileSync` / `readFile` / `createReadStream` direct relative path arguments
    let fs_read_re = Regex::new(
        r#"(?s)\b(?:readFileSync|readFile|createReadStream)\s*\(\s*(?:'([^']+)'|"([^"]+)"|`([^`]+)`)"#,
    )
    .expect("valid fs read regex");
    for cap in fs_read_re.captures_iter(src) {
        if let Some(m) = cap.get(1).or_else(|| cap.get(2)).or_else(|| cap.get(3)) {
            push_specifier(&mut out, src, m.start(), m.as_str());
        }
    }

    if is_bundler_config {
        for cap in literal_re.captures_iter(src) {
            if let Some(m) = cap.get(1).or_else(|| cap.get(2)).or_else(|| cap.get(3)) {
                let expanded = normalize_js_concat_path(&expand_js_dir_interpolation(m.as_str()));
                let s = expanded.split("${").next().unwrap_or(&expanded).trim();
                if s.starts_with("../")
                    || s.starts_with("./../")
                    || s.contains("/../")
                    || s == ".."
                    || s == "./.."
                {
                    push_specifier(&mut out, src, m.start(), s);
                }
            }
        }
    }

    out.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.cmp(&b.1)));
    out.dedup();
    out
}

/// Extracts Vite/Vitest `resolve.alias` mappings (object or `{ find, replacement }` array syntax,
/// covering `(path.)resolve/join`, `fileURLToPath(new URL(...))`, `__dirname + '/...'`,
/// `` `${__dirname}/...` ``, and plain relative literals) from bundler config files (`*.config.*`).
pub fn extract_bundler_config_aliases(src: &str, cfg_dir: &Path) -> Vec<(String, PathBuf)> {
    let mut aliases = Vec::new();
    let target_expr = r#"(?:(?:[A-Za-z0-9_$]+\s*\.\s*)?\b(?:resolve|join)\s*\([^)]*?,\s*['"`]([^'"`]+)['"`]\s*\)|fileURLToPath\s*\(\s*new\s+URL\s*\(\s*['"`]([^'"`]+)['"`][^)]*\)\s*\)|(?:__dirname|import\.meta\.dirname)\s*\+\s*['"`]([^'"`]+)['"`]|`([^`]+)`|['"](\.[^'"]+)['"])"#;
    let obj_alias_re = Regex::new(&format!(
        r#"(?s)(?:['"](@?[A-Za-z0-9_./-]+)['"]|([A-Za-z0-9_$-]+))\s*:\s*{target_expr}"#
    ))
    .expect("valid bundler alias regex");

    let mut register_alias = |raw_key: &str, raw_target: &str| {
        let expanded = normalize_js_concat_path(&expand_js_dir_interpolation(raw_target));
        let clean_target = expanded.split("${").next().unwrap_or(&expanded).trim();
        if clean_target.is_empty()
            || !(clean_target.starts_with('.')
                || clean_target.starts_with('/')
                || clean_target.contains(".."))
        {
            return;
        }
        let mut key = raw_key.trim_end_matches("/*").to_owned();
        if !key.ends_with('/') {
            key.push('/');
        }
        aliases.push((key.clone(), cfg_dir.join(clean_target)));
        let exact_key = key.trim_end_matches('/').to_owned();
        if !exact_key.is_empty() {
            aliases.push((exact_key, cfg_dir.join(clean_target)));
        }
    };

    for cap in obj_alias_re.captures_iter(src) {
        let Some(key_m) = cap.get(1).or_else(|| cap.get(2)) else {
            continue;
        };
        let Some(target_m) = cap
            .get(3)
            .or_else(|| cap.get(4))
            .or_else(|| cap.get(5))
            .or_else(|| cap.get(6))
            .or_else(|| cap.get(7))
        else {
            continue;
        };
        register_alias(key_m.as_str(), target_m.as_str());
    }

    let arr_alias_re = Regex::new(&format!(
        r#"(?s)\bfind\s*:\s*['"]([^'"]+)['"][^}}]*?\breplacement\s*:\s*{target_expr}"#
    ))
    .expect("valid bundler array alias regex");
    for cap in arr_alias_re.captures_iter(src) {
        let Some(key_m) = cap.get(1) else {
            continue;
        };
        let Some(target_m) = cap
            .get(2)
            .or_else(|| cap.get(3))
            .or_else(|| cap.get(4))
            .or_else(|| cap.get(5))
            .or_else(|| cap.get(6))
        else {
            continue;
        };
        register_alias(key_m.as_str(), target_m.as_str());
    }
    aliases
}

/// Extracts ONLY runtime value imports (excluding `import type ...`, `export type ...`, and
/// `import { type Foo } from ...` where every named specifier is type-only) from comment-stripped source.
pub fn extract_runtime_import_specifiers(
    code_no_comments: &str,
    is_style: bool,
) -> Vec<(usize, String)> {
    if is_style {
        return extract_module_specifiers(code_no_comments, true, false);
    }

    let mut out = Vec::new();

    // Side-effect `import "pkg"`
    let side_effect_re =
        Regex::new(r#"(?m)^\s*import\s*['"`]([^'"`\n]+)['"`]"#).expect("valid side-effect regex");
    for cap in side_effect_re.captures_iter(code_no_comments) {
        if let Some(m) = cap.get(1) {
            push_specifier(&mut out, code_no_comments, m.start(), m.as_str());
        }
    }

    // ESM `import <clause> from "pkg"` — inspect `<clause>` to filter out `import type` and `{ type A, type B }`
    let esm_import_re = Regex::new(
        r#"(?s)\bimport\s+((?:\*\s+as\s+[A-Za-z0-9_$]+|[A-Za-z0-9_$]+(?:\s*,\s*(?:\*\s+as\s+[A-Za-z0-9_$]+|\{[^}]*\}))?|\{[^}]*\}))\s*from\s*['"`]([^'"`\n]+)['"`]"#,
    )
    .expect("valid runtime esm import regex");
    for cap in esm_import_re.captures_iter(code_no_comments) {
        let Some(clause_m) = cap.get(1) else {
            continue;
        };
        let Some(spec_m) = cap.get(2) else {
            continue;
        };
        let clause = clause_m.as_str().trim();
        if clause.starts_with('{') && clause.ends_with('}') {
            let inner = &clause[1..clause.len() - 1];
            let has_value_binding = inner
                .split(',')
                .map(str::trim)
                .filter(|item| !item.is_empty())
                .any(|item| {
                    !(item.starts_with("type ")
                        || item.starts_with("type\t")
                        || item.starts_with("type\n"))
                });
            if !has_value_binding {
                continue;
            }
        }
        push_specifier(&mut out, code_no_comments, spec_m.start(), spec_m.as_str());
    }

    // Dynamic `import("pkg")` or `require("pkg")`
    let dyn_val_re =
        Regex::new(r#"(?s)\b(?:import|require)\s*\(\s*(?:'([^']+)'|"([^"]+)"|`([^`]+)`)"#)
            .expect("valid runtime dynamic import regex");
    for cap in dyn_val_re.captures_iter(code_no_comments) {
        if let Some(m) = cap.get(1).or_else(|| cap.get(2)).or_else(|| cap.get(3)) {
            push_specifier(&mut out, code_no_comments, m.start(), m.as_str());
        }
    }

    out.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.cmp(&b.1)));
    out.dedup();
    out
}

/// Extracts runtime ESM value bindings `(module_specifier, exported_name, local_ident)` from
/// comment-stripped source (`exported_name` is `"default"` for default imports, `"*"` for namespace
/// imports, or the original export name for `{ foo as bar }`, excluding `import type` and `{ type T }`).
pub fn extract_runtime_value_bindings(code_no_comments: &str) -> Vec<(String, String, String)> {
    let mut bindings = Vec::new();
    let esm_import_re = Regex::new(
        r#"(?s)\bimport\s+((?:\*\s+as\s+[A-Za-z0-9_$]+|[A-Za-z0-9_$]+(?:\s*,\s*(?:\*\s+as\s+[A-Za-z0-9_$]+|\{[^}]*\}))?|\{[^}]*\}))\s*from\s*['"`]([^'"`\n]+)['"`]"#,
    )
    .expect("valid runtime esm bindings regex");

    let parse_named_brace =
        |brace_str: &str, spec: &str, out: &mut Vec<(String, String, String)>| {
            let inner = brace_str
                .trim()
                .trim_start_matches('{')
                .trim_end_matches('}');
            for raw_item in inner.split(',') {
                let item = raw_item.trim();
                if item.is_empty()
                    || item.starts_with("type ")
                    || item.starts_with("type\t")
                    || item.starts_with("type\n")
                {
                    continue;
                }
                if let Some((orig, alias)) = item.split_once(" as ") {
                    let o = orig.trim();
                    let a = alias.trim();
                    if !o.is_empty() && !a.is_empty() {
                        out.push((spec.to_owned(), o.to_owned(), a.to_owned()));
                    }
                } else {
                    out.push((spec.to_owned(), item.to_owned(), item.to_owned()));
                }
            }
        };

    for cap in esm_import_re.captures_iter(code_no_comments) {
        let Some(clause_m) = cap.get(1) else {
            continue;
        };
        let Some(spec_m) = cap.get(2) else {
            continue;
        };
        let spec = spec_m.as_str().trim();
        let clause = clause_m.as_str().trim();

        if let Some(ns_rest) = clause.strip_prefix('*') {
            if let Some((_, ns_ident)) = ns_rest.split_once("as") {
                let ident = ns_ident.trim();
                if !ident.is_empty() {
                    bindings.push((spec.to_owned(), "*".to_owned(), ident.to_owned()));
                }
            }
        } else if clause.starts_with('{') {
            parse_named_brace(clause, spec, &mut bindings);
        } else if let Some((def_part, rest_part)) = clause.split_once(',') {
            let def_ident = def_part.trim();
            if !def_ident.is_empty() {
                bindings.push((spec.to_owned(), "default".to_owned(), def_ident.to_owned()));
            }
            let rest = rest_part.trim();
            if let Some(ns_rest) = rest.strip_prefix('*') {
                if let Some((_, ns_ident)) = ns_rest.split_once("as") {
                    let ident = ns_ident.trim();
                    if !ident.is_empty() {
                        bindings.push((spec.to_owned(), "*".to_owned(), ident.to_owned()));
                    }
                }
            } else if rest.starts_with('{') {
                parse_named_brace(rest, spec, &mut bindings);
            }
        } else {
            bindings.push((spec.to_owned(), "default".to_owned(), clause.to_owned()));
        }
    }

    bindings
}

/// Replaces JS/TS string and template literals in comment-stripped source with `__SPECLIT_<idx>__`
/// placeholders (preserving internal newlines) and returns `(masked_code, literal_values)`.
pub fn mask_js_string_literals(code_no_comments: &str) -> (String, Vec<String>) {
    let mut masked = String::with_capacity(code_no_comments.len());
    let mut literals = Vec::new();
    let mut chars = code_no_comments.chars().peekable();
    let mut quote: Option<char> = None;
    let mut cur_lit = String::new();
    let mut cur_newlines = 0usize;
    let mut prev_non_quote: Option<char> = None;

    while let Some(ch) = chars.next() {
        if let Some(q) = quote {
            if ch == '\\' {
                if let Some(esc) = chars.next() {
                    if esc == '\n' {
                        cur_newlines += 1;
                    }
                    cur_lit.push(esc);
                }
                continue;
            }
            if ch == '\n' && (q == '\'' || q == '"') {
                let idx = literals.len();
                literals.push(std::mem::take(&mut cur_lit));
                masked.push_str(&format!("__SPECLIT_{idx}__"));
                for _ in 0..cur_newlines {
                    masked.push('\n');
                }
                cur_newlines = 0;
                masked.push('\n');
                quote = None;
                prev_non_quote = Some('\n');
                continue;
            }
            if ch == q {
                let idx = literals.len();
                literals.push(std::mem::take(&mut cur_lit));
                masked.push_str(&format!("__SPECLIT_{idx}__"));
                for _ in 0..cur_newlines {
                    masked.push('\n');
                }
                cur_newlines = 0;
                quote = None;
                continue;
            }
            if ch == '\n' {
                cur_newlines += 1;
            }
            cur_lit.push(ch);
            continue;
        }

        if matches!(ch, '\'' | '"' | '`') {
            let is_word_apostrophe = ch == '\''
                && prev_non_quote.is_some_and(|p| p.is_ascii_alphanumeric())
                && chars.peek().is_some_and(|n| n.is_ascii_alphanumeric());
            if is_word_apostrophe {
                masked.push(ch);
            } else {
                quote = Some(ch);
                cur_lit.clear();
                cur_newlines = 0;
            }
            prev_non_quote = Some(ch);
            continue;
        }

        masked.push(ch);
        prev_non_quote = Some(ch);
    }

    if quote.is_some() {
        let idx = literals.len();
        literals.push(cur_lit);
        masked.push_str(&format!("__SPECLIT_{idx}__"));
        for _ in 0..cur_newlines {
            masked.push('\n');
        }
    }

    (masked, literals)
}

fn push_specifier(out: &mut Vec<(usize, String)>, src: &str, start_offset: usize, raw: &str) {
    let expanded = normalize_js_concat_path(&expand_js_dir_interpolation(raw));
    let static_prefix = expanded.split("${").next().unwrap_or(&expanded).trim();
    if !static_prefix.is_empty() {
        out.push((
            line_number_at_offset(src, start_offset),
            static_prefix.to_owned(),
        ));
    }
}
