use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::fs;
use std::path::{Component, Path, PathBuf};

use anyhow::{Context, Result, bail};
use chrono::{DateTime, FixedOffset, NaiveDate, Utc};
use regex::Regex;
use walkdir::WalkDir;

use crate::config::{ProfileConfig, WorkspacePaths};
use crate::frontmatter::{self, ParsedDocument, ScalarStyle};
use crate::markdown;

#[derive(Debug, Clone)]
pub struct KnowledgeDoc {
    pub abs_path: PathBuf,
    pub rel_path: String,
    pub doc: ParsedDocument,
}

#[derive(Debug, Clone)]
pub struct BundleScan {
    pub kb_root: PathBuf,
    pub knowledge_docs: Vec<KnowledgeDoc>,
    pub sub_indexes: Vec<PathBuf>,
    pub errors: Vec<String>,
}

pub fn check_bundle(ws: &WorkspacePaths, targets: &[PathBuf]) -> Result<BundleScan> {
    let kb_root = ws.kb_dir();
    let profile = &ws.profile;
    let mut errors = Vec::new();
    let mut knowledge_docs = Vec::new();
    let mut sub_indexes = Vec::new();

    if !kb_root.is_dir() {
        bail!(
            "knowledge bundle directory does not exist: {}",
            kb_root.display()
        );
    }

    // 1. Validate root index.md manifest
    let root_index = kb_root.join(&profile.non_knowledge_files.index_name);
    if !root_index.is_file() {
        errors.push(format!(
            "missing bundle root manifest: {}",
            root_index.display()
        ));
    } else {
        check_root_manifest(&root_index, profile, &mut errors);
    }

    // 2. Discover files under kb/
    let mut all_md_files = Vec::new();
    for entry in WalkDir::new(&kb_root)
        .into_iter()
        .filter_entry(|e| !is_dot_dir(e.path(), &kb_root))
    {
        let entry = entry?;
        if entry.file_type().is_file() && entry.path().extension().is_some_and(|e| e == "md") {
            all_md_files.push(entry.into_path());
        }
    }
    all_md_files.sort();

    let target_set: Option<BTreeSet<PathBuf>> = if targets.is_empty() {
        None
    } else {
        let mut resolved = BTreeSet::new();
        for t in targets {
            let p = if t.is_absolute() {
                t.clone()
            } else {
                ws.root.join(t)
            };
            if p.is_dir() {
                for entry in WalkDir::new(&p).into_iter().filter_map(Result::ok) {
                    if entry.file_type().is_file()
                        && entry.path().extension().is_some_and(|e| e == "md")
                    {
                        resolved.insert(normalize_abs(&entry.into_path()));
                    }
                }
            } else {
                resolved.insert(normalize_abs(&p));
            }
        }
        Some(resolved)
    };

    // 3. Parse and validate every knowledge document + log.md
    let mut seen_ids: BTreeMap<(String, String), String> = BTreeMap::new();
    let mut doc_descriptions: BTreeMap<String, String> = BTreeMap::new();
    let mut file_anchors: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    let mut file_links: BTreeMap<String, Vec<(usize, String)>> = BTreeMap::new();

    for path in &all_md_files {
        let rel = rel_posix(&kb_root, path);
        let source = fs::read_to_string(path)
            .with_context(|| format!("failed to read {}", path.display()))?;

        let is_root_index = rel == profile.non_knowledge_files.index_name;
        let is_root_plain = !rel.contains('/')
            && profile
                .non_knowledge_files
                .root_plain
                .iter()
                .any(|f| f == &rel);
        let is_sub_index = rel.contains('/')
            && path.file_name().and_then(|n| n.to_str())
                == Some(profile.non_knowledge_files.index_name.as_str());

        let in_scope = target_set
            .as_ref()
            .is_none_or(|set| set.contains(&normalize_abs(path)));

        if is_root_plain {
            if rel == "log.md" && in_scope {
                check_log_md(&rel, &source, &mut errors);
            }
            let headings = markdown::extract_headings(&source, 1);
            collect_anchors_and_links(
                &rel,
                &source,
                1,
                &headings,
                &mut file_anchors,
                &mut file_links,
                in_scope,
                &mut errors,
            );
            continue;
        }

        if is_root_index {
            if let Ok(parsed) = frontmatter::parse_document(&source) {
                let headings = markdown::extract_headings(&parsed.body, parsed.body_start_line);
                collect_anchors_and_links(
                    &rel,
                    &parsed.body,
                    parsed.body_start_line,
                    &headings,
                    &mut file_anchors,
                    &mut file_links,
                    in_scope,
                    &mut errors,
                );
            }
            continue;
        }

        if is_sub_index {
            sub_indexes.push(path.clone());
            if (source.starts_with("---\n") || source.starts_with("---\r\n")) && in_scope {
                errors.push(format!(
                        "{rel}: subdirectory index.md must contain plain Markdown without YAML frontmatter"
                    ));
            }
            let headings = markdown::extract_headings(&source, 1);
            collect_anchors_and_links(
                &rel,
                &source,
                1,
                &headings,
                &mut file_anchors,
                &mut file_links,
                in_scope,
                &mut errors,
            );
            continue;
        }

        // Knowledge document
        match frontmatter::parse_document(&source) {
            Err(err) => {
                if in_scope {
                    errors.push(format!("{rel}: {err}"));
                }
            }
            Ok(parsed) => {
                if let Some(desc) = parsed.get_scalar("description") {
                    doc_descriptions.insert(rel.clone(), desc.value.clone());
                }

                // Track global uniqueness of x-*-id keys
                for f in &parsed.fields {
                    if f.key.starts_with("x-")
                        && f.key.ends_with("-id")
                        && let frontmatter::FieldValue::Scalar(ref s) = f.value
                    {
                        let id_key = (f.key.clone(), s.value.clone());
                        if let Some(prev) = seen_ids.insert(id_key, rel.clone()) {
                            errors.push(format!(
                                "{rel}: duplicate {} '{}' (already defined in {prev})",
                                f.key, s.value
                            ));
                        }
                    }
                }

                if in_scope {
                    validate_knowledge_frontmatter(&rel, &parsed, profile, &kb_root, &mut errors);
                }

                let headings = markdown::extract_headings(&parsed.body, parsed.body_start_line);
                collect_anchors_and_links(
                    &rel,
                    &parsed.body,
                    parsed.body_start_line,
                    &headings,
                    &mut file_anchors,
                    &mut file_links,
                    in_scope,
                    &mut errors,
                );

                knowledge_docs.push(KnowledgeDoc {
                    abs_path: path.clone(),
                    rel_path: rel,
                    doc: parsed,
                });
            }
        }
    }

    // 4. Validate subdirectory index.md coverage & OKF §8 format
    check_sub_indexes(
        &kb_root,
        profile,
        &knowledge_docs,
        &sub_indexes,
        &doc_descriptions,
        target_set.as_ref(),
        &mut errors,
    )?;

    // 5. Validate all relative links and heading anchors
    for (src_rel, links) in &file_links {
        let src_abs = kb_root.join(src_rel);
        let in_scope = target_set
            .as_ref()
            .is_none_or(|set| set.contains(&normalize_abs(&src_abs)));
        if !in_scope {
            continue;
        }
        for (line, target) in links {
            if is_external_link(target) {
                continue;
            }
            let (raw_path, fragment) = match target.split_once('#') {
                Some((p, f)) => (p, Some(f)),
                None => (target.as_str(), None),
            };
            let resolved_rel = if raw_path.is_empty() {
                src_rel.clone()
            } else {
                match resolve_rel_in_bundle(src_rel, raw_path) {
                    Some(r) => r,
                    None => {
                        errors.push(format!(
                            "{src_rel}:{line}: relative link '{target}' escapes bundle root"
                        ));
                        continue;
                    }
                }
            };
            let resolved_abs = kb_root.join(&resolved_rel);
            if !resolved_abs.is_file() {
                errors.push(format!(
                    "{src_rel}:{line}: broken link '{target}' (target '{resolved_rel}' not found)"
                ));
                continue;
            }
            if let Some(anchor) = fragment
                && let Some(anchors) = file_anchors.get(&resolved_rel)
                && !anchors.contains(anchor)
            {
                errors.push(format!(
                    "{src_rel}:{line}: broken heading anchor '#{anchor}' in '{resolved_rel}'"
                ));
            }
        }
    }

    // 6. Reachability from root index.md (only on full-bundle checks)
    if target_set.is_none() && root_index.is_file() {
        let mut visited: BTreeSet<String> = BTreeSet::new();
        let mut queue: VecDeque<String> = VecDeque::new();
        let root_rel = profile.non_knowledge_files.index_name.clone();
        visited.insert(root_rel.clone());
        queue.push_back(root_rel);

        while let Some(curr) = queue.pop_front() {
            if let Some(links) = file_links.get(&curr) {
                for (_, target) in links {
                    if is_external_link(target) {
                        continue;
                    }
                    let raw_path = target.split('#').next().unwrap_or("");
                    if raw_path.is_empty() {
                        continue;
                    }
                    if let Some(next_rel) = resolve_rel_in_bundle(&curr, raw_path)
                        && kb_root.join(&next_rel).is_file()
                        && visited.insert(next_rel.clone())
                    {
                        queue.push_back(next_rel);
                    }
                }
            }
        }

        for doc in &knowledge_docs {
            if !visited.contains(&doc.rel_path) {
                errors.push(format!(
                    "{}: unreachable from root {}",
                    doc.rel_path, profile.non_knowledge_files.index_name
                ));
            }
        }
        for sub in &sub_indexes {
            let rel = rel_posix(&kb_root, sub);
            if !visited.contains(&rel) {
                errors.push(format!(
                    "{rel}: subdirectory index unreachable from root {}",
                    profile.non_knowledge_files.index_name
                ));
            }
        }
    }

    Ok(BundleScan {
        kb_root,
        knowledge_docs,
        sub_indexes,
        errors,
    })
}

fn check_root_manifest(path: &Path, profile: &ProfileConfig, errors: &mut Vec<String>) {
    let Ok(source) = fs::read_to_string(path) else {
        errors.push(format!("failed to read root manifest {}", path.display()));
        return;
    };
    let parsed = match frontmatter::parse_document(&source) {
        Ok(p) => p,
        Err(e) => {
            errors.push(format!("index.md: {e}"));
            return;
        }
    };

    let keys: Vec<&str> = parsed.fields.iter().map(|f| f.key.as_str()).collect();
    let expected = ["okf_version", "title", "description"];
    if keys != expected {
        errors.push(format!(
            "index.md: root manifest must have exact keys {expected:?} in order, found {keys:?}"
        ));
    }

    for key in expected {
        match parsed.get_scalar(key) {
            Some(s) => {
                if s.style != ScalarStyle::DoubleQuoted {
                    errors.push(format!("index.md: '{key}' must be double-quoted"));
                }
                if key == "okf_version" && s.value != profile.profile.okf_version {
                    errors.push(format!(
                        "index.md: okf_version must be \"{}\", found \"{}\"",
                        profile.profile.okf_version, s.value
                    ));
                }
                if s.value.trim().is_empty() {
                    errors.push(format!("index.md: '{key}' must not be blank"));
                }
            }
            None => errors.push(format!("index.md: missing scalar '{key}'")),
        }
    }
}

fn validate_knowledge_frontmatter(
    rel: &str,
    parsed: &ParsedDocument,
    profile: &ProfileConfig,
    kb_root: &Path,
    errors: &mut Vec<String>,
) {
    // 1. No duplicate keys
    let mut seen_keys = BTreeSet::new();
    for f in &parsed.fields {
        if !seen_keys.insert(f.key.as_str()) {
            errors.push(format!(
                "{rel}:{}: duplicate frontmatter key '{}'",
                f.line, f.key
            ));
        }
    }

    // 2. Canonical OKF key ordering before x-* extensions
    let mut last_canonical_idx: Option<usize> = None;
    let mut seen_extension = false;
    for f in &parsed.fields {
        if f.key.starts_with("x-") {
            seen_extension = true;
            continue;
        }
        if seen_extension {
            errors.push(format!(
                "{rel}:{}: standard key '{}' must appear before 'x-*' extension keys",
                f.line, f.key
            ));
        }
        match profile
            .frontmatter
            .canonical_keys
            .iter()
            .position(|k| k == &f.key)
        {
            Some(pos) => {
                if let Some(prev) = last_canonical_idx
                    && pos < prev
                {
                    errors.push(format!(
                        "{rel}:{}: frontmatter key '{}' is out of canonical order",
                        f.line, f.key
                    ));
                }
                last_canonical_idx = Some(pos);
            }
            None => {
                errors.push(format!(
                    "{rel}:{}: unknown non-extension frontmatter key '{}'",
                    f.line, f.key
                ));
            }
        }
    }

    // 3. Required keys
    for req in &profile.frontmatter.required_keys {
        if parsed.get(req).is_none() {
            errors.push(format!("{rel}: missing required frontmatter key '{req}'"));
        }
    }

    // 4. Quoted title & description
    for quoted_key in ["title", "description"] {
        if let Some(s) = parsed.get_scalar(quoted_key) {
            if s.style != ScalarStyle::DoubleQuoted {
                errors.push(format!("{rel}: '{quoted_key}' must be double-quoted"));
            }
            if s.value.trim().is_empty() {
                errors.push(format!("{rel}: '{quoted_key}' must not be blank"));
            }
        } else if parsed.get(quoted_key).is_some() {
            errors.push(format!("{rel}: '{quoted_key}' must be a scalar string"));
        }
    }

    // 5. Status & superseded_by
    if let Some(status) = parsed.get_scalar("status") {
        if !profile.frontmatter.statuses.contains(&status.value) {
            errors.push(format!(
                "{rel}: invalid status '{}' (allowed: {:?})",
                status.value, profile.frontmatter.statuses
            ));
        }
        if status.value == "deprecated" {
            match parsed.get_scalar("superseded_by") {
                Some(sup) if !sup.value.trim().is_empty() => {
                    match resolve_rel_in_bundle(rel, &sup.value) {
                        Some(target_rel) if kb_root.join(&target_rel).is_file() => {}
                        _ => errors.push(format!(
                            "{rel}: 'superseded_by' target '{}' does not exist in bundle",
                            sup.value
                        )),
                    }
                }
                _ => errors.push(format!(
                    "{rel}: deprecated document must declare a non-empty 'superseded_by' path"
                )),
            }
        }
    }

    // 6. Generated and Verified timestamps + monotonicity
    let gen_dt = match parsed.get_stamps("generated") {
        Some(stamps) if stamps.len() == 1 => {
            let s = stamps[0];
            if s.by.style != ScalarStyle::DoubleQuoted || s.by.value.trim().is_empty() {
                errors.push(format!(
                    "{rel}: generated.by must be a non-empty double-quoted string"
                ));
            }
            if s.at.style != ScalarStyle::DoubleQuoted {
                errors.push(format!("{rel}: generated.at must be double-quoted"));
            }
            match parse_iso8601(&s.at.value) {
                Ok(dt) => Some(dt),
                Err(e) => {
                    errors.push(format!("{rel}: invalid generated.at '{}': {e}", s.at.value));
                    None
                }
            }
        }
        Some(_) => {
            errors.push(format!(
                "{rel}: 'generated' must be a single provenance mapping"
            ));
            None
        }
        None => None,
    };

    if let Some(v_stamps) = parsed.get_stamps("verified") {
        for (i, s) in v_stamps.iter().enumerate() {
            if s.by.style != ScalarStyle::DoubleQuoted || s.by.value.trim().is_empty() {
                errors.push(format!(
                    "{rel}: verified[{i}].by must be a non-empty double-quoted string"
                ));
            }
            if s.at.style != ScalarStyle::DoubleQuoted {
                errors.push(format!("{rel}: verified[{i}].at must be double-quoted"));
            }
            match parse_iso8601(&s.at.value) {
                Ok(v_dt) => {
                    if let Some(g_dt) = gen_dt
                        && v_dt <= g_dt
                    {
                        errors.push(format!(
                            "{rel}: verified[{i}].at ({}) must be strictly later than generated.at",
                            s.at.value
                        ));
                    }
                }
                Err(e) => errors.push(format!(
                    "{rel}: invalid verified[{i}].at '{}': {e}",
                    s.at.value
                )),
            }
        }
    } else if parsed.get("verified").is_some() {
        errors.push(format!(
            "{rel}: 'verified' must be a provenance mapping or list of mappings"
        ));
    }

    // 7. Body must start with a level-1 heading
    let first_non_empty = parsed.body.lines().find(|l| !l.trim().is_empty());
    if !first_non_empty.is_some_and(|l| l.starts_with("# ")) {
        errors.push(format!("{rel}: body must open with a level-1 '#' heading"));
    }
}

fn check_sub_indexes(
    kb_root: &Path,
    profile: &ProfileConfig,
    knowledge_docs: &[KnowledgeDoc],
    sub_indexes: &[PathBuf],
    doc_descriptions: &BTreeMap<String, String>,
    target_set: Option<&BTreeSet<PathBuf>>,
    errors: &mut Vec<String>,
) -> Result<()> {
    // Every subdirectory containing at least one knowledge document (directly or nested) must have an index.md
    let mut dirs_needing_index: BTreeSet<PathBuf> = BTreeSet::new();
    for doc in knowledge_docs {
        let mut cur = doc.abs_path.parent().map(Path::to_path_buf);
        while let Some(dir) = cur {
            if dir == kb_root {
                break;
            }
            dirs_needing_index.insert(dir.clone());
            cur = dir.parent().map(Path::to_path_buf);
        }
    }

    let sub_index_set: BTreeSet<PathBuf> = sub_indexes.iter().map(|p| normalize_abs(p)).collect();
    for dir in &dirs_needing_index {
        let expected_idx = normalize_abs(&dir.join(&profile.non_knowledge_files.index_name));
        if !sub_index_set.contains(&expected_idx) {
            let rel_dir = rel_posix(kb_root, dir);
            errors.push(format!(
                "{rel_dir}: missing subdirectory {}",
                profile.non_knowledge_files.index_name
            ));
        }
    }

    let bullet_re = Regex::new(r"^- \[([^\]]+)\]\(([^)]+)\) - (.+)$").expect("valid regex");

    for idx_path in sub_indexes {
        let in_scope = target_set.is_none_or(|set| set.contains(&normalize_abs(idx_path)));
        if !in_scope {
            continue;
        }
        let rel = rel_posix(kb_root, idx_path);
        let dir = idx_path.parent().expect("index has parent");
        let source = fs::read_to_string(idx_path)?;

        // Expected direct children: knowledge .md files and child subdirectories with index.md
        let mut expected_entries: BTreeSet<String> = BTreeSet::new();
        for entry in fs::read_dir(dir)? {
            let entry = entry?;
            let p = entry.path();
            let name = entry.file_name().to_string_lossy().to_string();
            if name.starts_with('.') {
                continue;
            }
            if p.is_file()
                && p.extension().is_some_and(|e| e == "md")
                && name != profile.non_knowledge_files.index_name
            {
                expected_entries.insert(name);
            } else if p.is_dir() && p.join(&profile.non_knowledge_files.index_name).is_file() {
                expected_entries
                    .insert(format!("{name}/{}", profile.non_knowledge_files.index_name));
            }
        }

        let mut listed_entries: BTreeSet<String> = BTreeSet::new();
        for (line_idx, line) in source.lines().enumerate() {
            let trimmed = line.trim();
            if !trimmed.starts_with("- ") {
                continue;
            }
            let Some(cap) = bullet_re.captures(trimmed) else {
                errors.push(format!(
                    "{rel}:{}: OKF §8 index bullet must match '- [Title](rel.md) - <description>'",
                    line_idx + 1
                ));
                continue;
            };
            let target = cap[2].to_owned();
            let desc = cap[3].trim();
            if !listed_entries.insert(target.clone()) {
                errors.push(format!(
                    "{rel}:{}: duplicate index entry '{target}'",
                    line_idx + 1
                ));
            }
            if let Some(member_rel) = resolve_rel_in_bundle(&rel, &target)
                && let Some(expected_desc) = doc_descriptions.get(&member_rel)
                && desc != expected_desc
            {
                errors.push(format!(
                    "{rel}:{}: description for '{target}' does not match frontmatter verbatim",
                    line_idx + 1
                ));
            }
        }

        for missing in expected_entries.difference(&listed_entries) {
            errors.push(format!("{rel}: missing member '{missing}' in index"));
        }
        for extra in listed_entries.difference(&expected_entries) {
            errors.push(format!(
                "{rel}: listed member '{extra}' is not a direct member of this directory"
            ));
        }
    }

    Ok(())
}

fn check_log_md(rel: &str, source: &str, errors: &mut Vec<String>) {
    let mut prev_date: Option<NaiveDate> = None;
    let mut seen_date_section = false;
    let mut current_date_has_bullet = false;
    let mut current_date_label = String::new();

    for (idx, line) in source.lines().enumerate() {
        let ln = idx + 1;
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        if line.starts_with("# ") && !seen_date_section {
            continue;
        }
        if let Some(date_str) = line.strip_prefix("## ") {
            if seen_date_section && !current_date_has_bullet {
                errors.push(format!(
                    "{rel}: date section '{current_date_label}' must contain at least one bullet"
                ));
            }
            let date_str = date_str.trim();
            match NaiveDate::parse_from_str(date_str, "%Y-%m-%d") {
                Ok(d) => {
                    if let Some(prev) = prev_date
                        && d >= prev
                    {
                        errors.push(format!(
                                "{rel}:{ln}: log dates must be in strictly reverse chronological order ('{date_str}' after '{prev}')"
                            ));
                    }
                    prev_date = Some(d);
                    seen_date_section = true;
                    current_date_has_bullet = false;
                    current_date_label = date_str.to_owned();
                }
                Err(_) => {
                    errors.push(format!(
                        "{rel}:{ln}: OKF §9 log heading must be '## YYYY-MM-DD', found '{line}'"
                    ));
                }
            }
            continue;
        }

        if seen_date_section {
            if line.starts_with("- ") {
                current_date_has_bullet = true;
            } else {
                errors.push(format!(
                    "{rel}:{ln}: OKF §9 log entries under a date heading must be flat '- ' bullets"
                ));
            }
        }
    }

    if seen_date_section && !current_date_has_bullet {
        errors.push(format!(
            "{rel}: date section '{current_date_label}' must contain at least one bullet"
        ));
    }
}

#[allow(clippy::too_many_arguments)]
fn collect_anchors_and_links(
    rel: &str,
    body: &str,
    start_line: usize,
    headings: &[markdown::Heading],
    file_anchors: &mut BTreeMap<String, BTreeSet<String>>,
    file_links: &mut BTreeMap<String, Vec<(usize, String)>>,
    in_scope: bool,
    errors: &mut Vec<String>,
) {
    if in_scope {
        for (dup, lines) in markdown::duplicate_anchors(headings) {
            errors.push(format!(
                "{rel}: duplicate heading anchor '#{dup}' on lines {lines:?}"
            ));
        }
    }
    let anchors: BTreeSet<String> = headings.iter().map(|h| h.anchor.clone()).collect();
    file_anchors.insert(rel.to_owned(), anchors);

    let links: Vec<(usize, String)> = markdown::extract_links(body, start_line)
        .into_iter()
        .map(|l| (l.line, l.target))
        .collect();
    file_links.insert(rel.to_owned(), links);
}

pub fn print_status(
    ws: &WorkspacePaths,
    group_by: &str,
    verbose: bool,
    targets: &[PathBuf],
) -> Result<()> {
    let scan = check_bundle(ws, targets)?;
    let human_prefix = &ws.profile.frontmatter.human_actor_prefix;
    let machine_prefix = &ws.profile.frontmatter.machine_actor_prefix;

    let mut groups: BTreeMap<String, (usize, usize, usize, usize)> = BTreeMap::new();
    for kd in &scan.knowledge_docs {
        let key = match group_by {
            "type" => kd
                .doc
                .get_scalar("type")
                .map_or_else(|| "<unknown>".to_owned(), |s| s.value.clone()),
            _ => kd.rel_path.split('/').next().unwrap_or(".").to_owned(),
        };
        let status = kd
            .doc
            .get_scalar("status")
            .map_or("unknown", |s| s.value.as_str());
        let stamps = kd.doc.get_stamps("verified").unwrap_or_default();
        let has_machine = stamps
            .iter()
            .any(|s| s.by.value.starts_with(machine_prefix));
        let has_human = stamps.iter().any(|s| s.by.value.starts_with(human_prefix));

        let entry = groups.entry(key).or_default();
        match status {
            "stable" => entry.2 += 1,
            "deprecated" => entry.3 += 1,
            _ if has_machine => entry.1 += 1,
            _ => entry.0 += 1,
        }

        if verbose {
            let tier = match status {
                "stable" => "stable",
                "deprecated" => "deprecated",
                _ if has_machine && !has_human => "draft (machine-verified)",
                _ => "draft",
            };
            println!("  {tier:<26} {}", kd.rel_path);
        }
    }

    if groups.is_empty() {
        println!(
            "Knowledge bundle ({}) contains 0 knowledge documents.",
            scan.kb_root.display()
        );
        return Ok(());
    }

    println!(
        "{:<24} {:>8} {:>16} {:>8} {:>10}",
        "Group", "Draft", "Machine-Verified", "Stable", "Deprecated"
    );
    for (k, (draft, machine, stable, dep)) in groups {
        println!("{k:<24} {draft:>8} {machine:>16} {stable:>8} {dep:>10}");
    }
    Ok(())
}

pub fn stamp_targets(
    ws: &WorkspacePaths,
    by: &str,
    at: Option<&str>,
    status: Option<&str>,
    dry_run: bool,
    targets: &[PathBuf],
) -> Result<()> {
    stamp_targets_with_options(ws, by, at, status, dry_run, false, targets)
}

pub fn stamp_targets_with_options(
    ws: &WorkspacePaths,
    by: &str,
    at: Option<&str>,
    status: Option<&str>,
    dry_run: bool,
    replace_actor: bool,
    targets: &[PathBuf],
) -> Result<()> {
    if targets.is_empty() {
        bail!("stamp requires at least one target file path");
    }

    let human_prefix = &ws.profile.frontmatter.human_actor_prefix;
    let machine_prefix = &ws.profile.frontmatter.machine_actor_prefix;
    if !by.starts_with(human_prefix) && !by.starts_with(machine_prefix) {
        bail!("--by must start with '{human_prefix}' or '{machine_prefix}', got '{by}'");
    }
    if status == Some("stable") && !by.starts_with(human_prefix) {
        bail!("only a '{human_prefix}' actor may promote a document to 'status: stable'");
    }

    let ts = match at {
        Some(custom) => {
            parse_iso8601(custom).with_context(|| format!("invalid --at timestamp '{custom}'"))?;
            custom.to_owned()
        }
        None => Utc::now().format("%Y-%m-%dT%H:%M:%SZ").to_string(),
    };
    let stamp_dt = parse_iso8601(&ts)?;

    // Pre-check targets
    let pre = check_bundle(ws, targets)?;
    if !pre.errors.is_empty() {
        bail!(
            "refusing to stamp: pre-check failed with {} error(s):\n{}",
            pre.errors.len(),
            pre.errors.join("\n")
        );
    }

    let mut target_files = Vec::new();
    for t in targets {
        let abs = if t.is_absolute() {
            t.clone()
        } else {
            ws.root.join(t)
        };
        if !abs.is_file() {
            bail!("target file not found: {}", abs.display());
        }
        target_files.push(abs);
    }

    for file in &target_files {
        let src = fs::read_to_string(file)?;
        let parsed = frontmatter::parse_document(&src)?;
        let Some(gen_stamps) = parsed.get_stamps("generated") else {
            bail!("{}: missing 'generated' metadata", file.display());
        };
        let gen_dt = parse_iso8601(&gen_stamps[0].at.value)?;
        if stamp_dt <= gen_dt {
            bail!(
                "{}: stamp timestamp '{ts}' must be strictly later than generated.at '{}'",
                file.display(),
                gen_stamps[0].at.value
            );
        }

        let updated = frontmatter::apply_stamp_with_options(&src, by, &ts, status, replace_actor)?;
        if dry_run {
            println!("[dry-run] would stamp {} ({by} @ {ts})", file.display());
        } else {
            fs::write(file, updated)?;
            println!("stamped {} ({by} @ {ts})", file.display());
        }
    }

    if !dry_run {
        let post = check_bundle(ws, targets)?;
        if !post.errors.is_empty() {
            bail!("post-stamp validation failed:\n{}", post.errors.join("\n"));
        }
    }

    Ok(())
}

pub fn parse_iso8601(raw: &str) -> Result<DateTime<FixedOffset>> {
    DateTime::parse_from_rfc3339(raw).map_err(|e| anyhow::anyhow!(e))
}

fn is_dot_dir(path: &Path, root: &Path) -> bool {
    if path == root {
        return false;
    }
    path.file_name()
        .and_then(|n| n.to_str())
        .is_some_and(|n| n.starts_with('.'))
}

fn is_external_link(target: &str) -> bool {
    target.starts_with("http://") || target.starts_with("https://") || target.starts_with("mailto:")
}

pub fn rel_posix(base: &Path, path: &Path) -> String {
    let rel = path.strip_prefix(base).unwrap_or(path);
    rel.components()
        .map(|c| c.as_os_str().to_string_lossy().to_string())
        .collect::<Vec<_>>()
        .join("/")
}

fn normalize_abs(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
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

pub fn resolve_rel_in_bundle(src_rel: &str, raw_target: &str) -> Option<String> {
    let mut stack: Vec<String> = src_rel.split('/').map(str::to_owned).collect();
    stack.pop(); // remove filename

    for part in raw_target.split('/') {
        match part {
            "" | "." => {}
            ".." => {
                stack.pop()?;
            }
            seg => stack.push(seg.to_owned()),
        }
    }
    if stack.is_empty() {
        None
    } else {
        Some(stack.join("/"))
    }
}
