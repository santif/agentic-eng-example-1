use std::collections::{BTreeMap, BTreeSet};

use anyhow::Result;
use regex::Regex;

use crate::config::WorkspacePaths;
use crate::markdown;
use crate::okf::{self, KnowledgeDoc};

pub fn check_profile(ws: &WorkspacePaths) -> Result<Vec<String>> {
    let scan = okf::check_bundle(ws, &[])?;
    let mut errors = Vec::new();
    let profile = &ws.profile;
    let project = &ws.project;

    let ext_prefix = &profile.profile.extension_prefix;
    let context_names = ws.context_names();
    let context_codes = ws.context_codes();
    let mut valid_codes = context_codes.clone();
    valid_codes.insert(project.taxonomy.general_code.clone());

    let mut valid_owner_contexts = context_names.clone();
    valid_owner_contexts.insert(project.taxonomy.shared_owner.clone());

    let kind_tags: BTreeSet<&str> = profile
        .taxonomy
        .kind_tags
        .iter()
        .map(String::as_str)
        .collect();
    let topic_tags: BTreeSet<&str> = project
        .taxonomy
        .topic_tags
        .iter()
        .map(String::as_str)
        .collect();

    let known_extensions: BTreeSet<String> = [
        "concept-kind",
        "owner-context",
        "id",
        "rule-kind",
        "rule-scope",
        "operation-kind",
        "trigger",
        "validation-mode",
        "computation-kind",
    ]
    .into_iter()
    .map(|suffix| format!("{ext_prefix}{suffix}"))
    .collect();

    let br_re = Regex::new(r"^BR-([A-Z]{2,5})-[0-9]{3,}$").expect("valid regex");
    let uc_re = Regex::new(r"^UC-[0-9]{3,}$").expect("valid regex");
    let adr_re = Regex::new(r"^ADR-[0-9]{4}$").expect("valid regex");
    let ac_re = Regex::new(r"^AC-(RULE|SCENARIO|RACE)-[A-Z0-9-]+$").expect("valid regex");

    // Traceability maps for full bidirectional checks
    let mut rule_applies_in: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    let mut op_rules_applied: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    let mut op_requirements: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    let mut req_to_ops: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    let mut req_to_rules: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    let mut wildcard_frs: BTreeSet<String> = BTreeSet::new();
    let mut defined_rules: BTreeSet<String> = BTreeSet::new();
    let mut defined_ops: BTreeSet<String> = BTreeSet::new();
    let mut defined_frs: BTreeSet<String> = BTreeSet::new();

    for kd in &scan.knowledge_docs {
        let rel = &kd.rel_path;
        let doc = &kd.doc;

        let Some(doc_type) = doc.get_scalar("type").map(|s| s.value.as_str()) else {
            continue;
        };

        // 1. Directory -> document type mapping
        let top_dir = rel.split('/').next().unwrap_or("");
        match profile.directories.get(top_dir) {
            Some(allowed_types) => {
                if !allowed_types.iter().any(|t| t == doc_type) {
                    errors.push(format!(
                        "{rel}: document type '{doc_type}' is not allowed in '{top_dir}/' (allowed: {allowed_types:?})"
                    ));
                }
            }
            None => {
                errors.push(format!(
                    "{rel}: directory '{top_dir}/' is not declared in profile [directories]"
                ));
            }
        }

        // 2. Extension keys: prefix and known keys
        for f in &doc.fields {
            if f.key.starts_with("x-") {
                if !f.key.starts_with(ext_prefix) {
                    errors.push(format!(
                        "{rel}:{}: extension key '{}' must use prefix '{ext_prefix}'",
                        f.line, f.key
                    ));
                } else if !known_extensions.contains(&f.key) {
                    errors.push(format!(
                        "{rel}:{}: unknown profile extension key '{}'",
                        f.line, f.key
                    ));
                }
            }
        }

        if let Some(req_exts) = profile.required_extensions.get(doc_type) {
            for ext in req_exts {
                if doc.get(ext).is_none() {
                    errors.push(format!(
                        "{rel}: '{doc_type}' requires extension key '{ext}'"
                    ));
                }
            }
        }

        // 3. Taxonomy enum values & deterministic derivations
        let ext_val = |suffix: &str| -> Option<&str> {
            let key = format!("{ext_prefix}{suffix}");
            doc.get_scalar(&key).map(|s| s.value.as_str())
        };

        if let Some(ck) = ext_val("concept-kind")
            && !profile.taxonomy.concept_kinds.iter().any(|v| v == ck)
        {
            errors.push(format!("{rel}: invalid {ext_prefix}concept-kind '{ck}'"));
        }
        if let Some(oc) = ext_val("owner-context")
            && !valid_owner_contexts.contains(oc)
        {
            errors.push(format!(
                "{rel}: invalid {ext_prefix}owner-context '{oc}' (allowed: {valid_owner_contexts:?})"
            ));
        }
        if let Some(rk) = ext_val("rule-kind")
            && !profile.taxonomy.rule_kinds.iter().any(|v| v == rk)
        {
            errors.push(format!("{rel}: invalid {ext_prefix}rule-kind '{rk}'"));
        }
        if let Some(rs) = ext_val("rule-scope")
            && !profile.taxonomy.rule_scopes.iter().any(|v| v == rs)
        {
            errors.push(format!("{rel}: invalid {ext_prefix}rule-scope '{rs}'"));
        }
        if let Some(ok) = ext_val("operation-kind") {
            if !profile.taxonomy.operation_kinds.iter().any(|v| v == ok) {
                errors.push(format!("{rel}: invalid {ext_prefix}operation-kind '{ok}'"));
            }
            if let Some(tr) = ext_val("trigger") {
                let expected = if ok == "scheduled-action" {
                    "time"
                } else {
                    "actor"
                };
                if tr != expected {
                    errors.push(format!(
                        "{rel}: {ext_prefix}trigger must be '{expected}' when {ext_prefix}operation-kind is '{ok}'"
                    ));
                }
            }
            if let Some(vm) = ext_val("validation-mode") {
                if ok == "query" && vm != "read-only" {
                    errors.push(format!(
                        "{rel}: {ext_prefix}validation-mode must be 'read-only' for query use cases"
                    ));
                }
                if ok != "query" && vm == "read-only" {
                    errors.push(format!(
                        "{rel}: {ext_prefix}validation-mode 'read-only' is only valid for query use cases"
                    ));
                }
            }
        }
        if let Some(tr) = ext_val("trigger")
            && !profile.taxonomy.triggers.iter().any(|v| v == tr)
        {
            errors.push(format!("{rel}: invalid {ext_prefix}trigger '{tr}'"));
        }
        if let Some(vm) = ext_val("validation-mode")
            && !profile.taxonomy.validation_modes.iter().any(|v| v == vm)
        {
            errors.push(format!("{rel}: invalid {ext_prefix}validation-mode '{vm}'"));
        }
        if let Some(comp_k) = ext_val("computation-kind")
            && !profile
                .taxonomy
                .computation_kinds
                .iter()
                .any(|v| v == comp_k)
        {
            errors.push(format!(
                "{rel}: invalid {ext_prefix}computation-kind '{comp_k}'"
            ));
        }

        // 4. ID format validation
        if let Some(id) = ext_val("id") {
            match doc_type {
                "Business Rule" => {
                    if let Some(cap) = br_re.captures(id) {
                        let code = &cap[1];
                        if !valid_codes.contains(code) {
                            errors.push(format!(
                                "{rel}: unknown context code '{code}' in rule id '{id}'"
                            ));
                        }
                    } else {
                        errors.push(format!(
                            "{rel}: invalid Business Rule id '{id}' (expected BR-<CTX>-<NNN>)"
                        ));
                    }
                    defined_rules.insert(id.to_owned());
                }
                "Use Case" => {
                    if !uc_re.is_match(id) {
                        errors.push(format!(
                            "{rel}: invalid Use Case id '{id}' (expected UC-<NNN>)"
                        ));
                    }
                    defined_ops.insert(id.to_owned());
                }
                "Architecture Decision" if !adr_re.is_match(id) => {
                    errors.push(format!(
                        "{rel}: invalid Architecture Decision id '{id}' (expected ADR-<NNNN>)"
                    ));
                }
                "Attested Computation" if !ac_re.is_match(id) => {
                    errors.push(format!(
                        "{rel}: invalid Attested Computation id '{id}' (expected AC-(RULE|SCENARIO|RACE)-<ID>)"
                    ));
                }
                _ => {}
            }
        }

        // 5. Tags validation (known tags, context tags first)
        if let Some(tags) = doc.get_list("tags") {
            if tags.is_empty() {
                errors.push(format!("{rel}: 'tags' must contain at least one tag"));
            }
            let mut seen_non_context = false;
            for t in tags {
                let tv = t.value.as_str();
                let is_ctx = context_names.contains(tv);
                let is_known = is_ctx || kind_tags.contains(tv) || topic_tags.contains(tv);
                if !is_known {
                    errors.push(format!("{rel}: unknown tag '{tv}'"));
                }
                if is_ctx && seen_non_context {
                    errors.push(format!(
                        "{rel}: context tag '{tv}' must appear before kind/topic tags"
                    ));
                }
                if !is_ctx {
                    seen_non_context = true;
                }
            }
        }

        // 6. Only people sign documents, and status stable requires a signature
        let human_prefix = &profile.frontmatter.human_actor_prefix;
        let signatures = doc.get_stamps("verified").unwrap_or_default();
        for s in &signatures {
            if !s.by.value.starts_with(human_prefix) {
                errors.push(format!(
                    "{rel}: verified entry by '{}' must start with '{human_prefix}' (attestation receipts carry machine results, never the bundle)",
                    s.by.value
                ));
            }
        }
        if doc.get_scalar("status").map(|s| s.value.as_str()) == Some("stable") {
            let has_human = signatures
                .iter()
                .any(|s| s.by.value.starts_with(human_prefix));
            if !has_human {
                errors.push(format!(
                    "{rel}: status 'stable' requires at least one verified entry by '{human_prefix}'"
                ));
            }
        }

        // 7. Required level-1 sections
        let sections = markdown::extract_sections(&doc.body, doc.body_start_line);
        let h1_titles: BTreeSet<&str> = sections
            .iter()
            .filter(|s| s.level == 1)
            .map(|s| s.title.as_str())
            .collect();
        if let Some(req_secs) = profile.required_sections.get(doc_type) {
            for sec in req_secs {
                if !h1_titles.contains(sec.as_str()) {
                    errors.push(format!(
                        "{rel}: '{doc_type}' missing required section '# {sec}'"
                    ));
                }
            }
        }

        // Business Rule # Examples must include a concrete Markdown table with at least one non-placeholder data row
        if doc_type == "Business Rule"
            && let Some(ex) = sections
                .iter()
                .find(|s| s.level == 1 && s.title == "Examples")
            && !has_concrete_example_table(&ex.content)
        {
            errors.push(format!(
                "{rel}: '# Examples' must include a Markdown table with at least one concrete non-placeholder example row"
            ));
        }

        // 8. Collect bidirectional traceability links
        collect_traceability(
            kd,
            doc_type,
            &sections,
            &valid_codes,
            &mut defined_ops,
            &mut defined_frs,
            &mut rule_applies_in,
            &mut op_rules_applied,
            &mut op_requirements,
            &mut req_to_ops,
            &mut req_to_rules,
            &mut wildcard_frs,
        );
    }

    // 9. Verify bidirectional traceability across the bundle

    // 9a. Every Business Rule must apply in at least one operation
    for br_id in &defined_rules {
        let has_ops = rule_applies_in
            .get(br_id)
            .is_some_and(|ops| !ops.is_empty());
        if !has_ops {
            errors.push(format!(
                "traceability: rule '{br_id}' lists no operations under '# Applies in'"
            ));
        }
    }

    // 9b. Operation `# Rules applied` <-> Rule `# Applies in`
    for (op_id, rules) in &op_rules_applied {
        for br_id in rules {
            if !defined_rules.contains(br_id) {
                errors.push(format!(
                    "traceability: operation '{op_id}' cites undefined rule '{br_id}'"
                ));
                continue;
            }
            let back = rule_applies_in
                .get(br_id)
                .is_some_and(|ops| ops.contains(op_id));
            if !back {
                errors.push(format!(
                    "traceability: operation '{op_id}' applies '{br_id}', but '{br_id}' does not list '{op_id}' under '# Applies in'"
                ));
            }
        }
    }

    for (br_id, ops) in &rule_applies_in {
        for op_id in ops {
            if !defined_ops.contains(op_id) {
                errors.push(format!(
                    "traceability: rule '{br_id}' cites undefined operation '{op_id}' in '# Applies in'"
                ));
                continue;
            }
            let forward = op_rules_applied
                .get(op_id)
                .is_some_and(|rules| rules.contains(br_id));
            if !forward {
                errors.push(format!(
                    "traceability: rule '{br_id}' lists '{op_id}' under '# Applies in', but '{op_id}' does not list '{br_id}' under '# Rules applied'"
                ));
            }
        }
    }

    // 9c. Requirement Set cited rules must all exist
    for (fr_id, rules) in &req_to_rules {
        for br_id in rules {
            if !defined_rules.contains(br_id) {
                errors.push(format!(
                    "traceability: requirement '{fr_id}' cites undefined rule '{br_id}'"
                ));
            }
        }
    }

    // 9d. Requirement Set <-> Operation `# Requirements` (both directions)
    for (fr_id, ops) in &req_to_ops {
        for op_id in ops {
            if !defined_ops.contains(op_id) {
                errors.push(format!(
                    "traceability: requirement '{fr_id}' cites undefined operation '{op_id}'"
                ));
                continue;
            }
            let back = op_requirements
                .get(op_id)
                .is_some_and(|frs| frs.contains(fr_id));
            if !back {
                errors.push(format!(
                    "traceability: requirement '{fr_id}' cites '{op_id}', but '{op_id}' does not list '{fr_id}' under '# Requirements'"
                ));
            }
        }
    }

    for (op_id, frs) in &op_requirements {
        for fr_id in frs {
            if !defined_frs.contains(fr_id) {
                errors.push(format!(
                    "traceability: operation '{op_id}' cites undefined requirement '{fr_id}'"
                ));
                continue;
            }
            if wildcard_frs.contains(fr_id) {
                continue;
            }
            let forward = req_to_ops.get(fr_id).is_some_and(|ops| ops.contains(op_id));
            if !forward {
                errors.push(format!(
                    "traceability: operation '{op_id}' cites requirement '{fr_id}', but '{fr_id}' does not cite '{op_id}'"
                ));
            }
        }
    }

    Ok(errors)
}

fn has_concrete_example_table(content: &str) -> bool {
    let sep_re = Regex::new(r"^\|[\s:|-]+\|$").expect("valid regex");
    let mut seen_separator = false;
    for line in content.lines() {
        let trimmed = line.trim();
        if !trimmed.starts_with('|') || !trimmed.ends_with('|') {
            continue;
        }
        if sep_re.is_match(trimmed) {
            seen_separator = true;
            continue;
        }
        if seen_separator {
            let cells: Vec<&str> = trimmed
                .trim_matches('|')
                .split('|')
                .map(str::trim)
                .collect();
            let has_real_value = cells.iter().any(|c| {
                let lc = c.trim_matches('`').to_lowercase();
                !lc.is_empty()
                    && !matches!(
                        lc.as_str(),
                        "tbd" | "todo" | "fixme" | "n/a" | "..." | "-" | "—"
                    )
            });
            if has_real_value {
                return true;
            }
        }
    }
    false
}

#[allow(clippy::too_many_arguments)]
fn collect_traceability(
    kd: &KnowledgeDoc,
    doc_type: &str,
    sections: &[markdown::Section],
    valid_codes: &BTreeSet<String>,
    defined_ops: &mut BTreeSet<String>,
    defined_frs: &mut BTreeSet<String>,
    rule_applies_in: &mut BTreeMap<String, BTreeSet<String>>,
    op_rules_applied: &mut BTreeMap<String, BTreeSet<String>>,
    op_requirements: &mut BTreeMap<String, BTreeSet<String>>,
    req_to_ops: &mut BTreeMap<String, BTreeSet<String>>,
    req_to_rules: &mut BTreeMap<String, BTreeSet<String>>,
    wildcard_frs: &mut BTreeSet<String>,
) {
    let br_find = Regex::new(r"\bBR-[A-Z]{2,5}-[0-9]{3,}\b").expect("valid regex");
    let uc_find = Regex::new(r"\bUC-[0-9]{3,}\b").expect("valid regex");
    let reaction_find = Regex::new(r"\b([A-Z]{2,5})-R[0-9]{3,}\b").expect("valid regex");
    let fr_find = Regex::new(r"\bFR-[A-Z]{2,5}-[0-9]{3,}\b").expect("valid regex");

    let extract_ops = |text: &str| -> BTreeSet<String> {
        let mut set = BTreeSet::new();
        for m in uc_find.find_iter(text) {
            set.insert(m.as_str().to_owned());
        }
        for cap in reaction_find.captures_iter(text) {
            if valid_codes.contains(&cap[1]) {
                set.insert(cap[0].to_owned());
            }
        }
        set
    };
    let extract_brs = |text: &str| -> BTreeSet<String> {
        br_find
            .find_iter(text)
            .map(|m| m.as_str().to_owned())
            .collect()
    };
    let extract_frs = |text: &str| -> BTreeSet<String> {
        fr_find
            .find_iter(text)
            .map(|m| m.as_str().to_owned())
            .collect()
    };

    match doc_type {
        "Business Rule" => {
            if let Some(id) = kd.doc.fields.iter().find_map(|f| {
                if f.key.ends_with("-id")
                    && let crate::frontmatter::FieldValue::Scalar(ref s) = f.value
                {
                    return Some(s.value.clone());
                }
                None
            }) {
                let ops = sections
                    .iter()
                    .find(|s| s.level == 1 && s.title == "Applies in")
                    .map(|s| extract_ops(&s.content))
                    .unwrap_or_default();
                rule_applies_in.insert(id, ops);
            }
        }
        "Use Case" => {
            if let Some(id) = kd.doc.fields.iter().find_map(|f| {
                if f.key.ends_with("-id")
                    && let crate::frontmatter::FieldValue::Scalar(ref s) = f.value
                {
                    return Some(s.value.clone());
                }
                None
            }) {
                let rules = sections
                    .iter()
                    .find(|s| s.level == 1 && s.title == "Rules applied")
                    .map(|s| extract_brs(&s.content))
                    .unwrap_or_default();
                op_rules_applied.insert(id.clone(), rules);

                let frs = sections
                    .iter()
                    .find(|s| s.level == 1 && s.title == "Requirements")
                    .map(|s| extract_frs(&s.content))
                    .unwrap_or_default();
                op_requirements.insert(id, frs);
            }
        }
        "Reaction Catalog" => {
            for sec in sections.iter().filter(|s| s.level == 2) {
                if let Some(cap) = reaction_find.captures(&sec.title)
                    && valid_codes.contains(&cap[1])
                {
                    let reaction_id = cap[0].to_owned();
                    defined_ops.insert(reaction_id.clone());

                    let mut rules = BTreeSet::new();
                    let mut frs = BTreeSet::new();
                    for line in sec.content.lines() {
                        let lower = line.to_lowercase();
                        if lower.contains("rules applied") {
                            rules.extend(extract_brs(line));
                        }
                        if lower.contains("requirements") {
                            frs.extend(extract_frs(line));
                        }
                    }
                    op_rules_applied.insert(reaction_id.clone(), rules);
                    op_requirements.insert(reaction_id, frs);
                }
            }
        }
        "Requirement Set" => {
            for line in kd.doc.body.lines() {
                let trimmed = line.trim();
                if let Some(m) = fr_find.find(trimmed)
                    && (trimmed.starts_with('|') || trimmed.starts_with("- "))
                {
                    let fr_id = m.as_str().to_owned();
                    defined_frs.insert(fr_id.clone());

                    if trimmed.starts_with('|') {
                        let cols: Vec<&str> = trimmed
                            .trim_matches('|')
                            .split('|')
                            .map(str::trim)
                            .collect();
                        // Standard 4-column requirement table: | Id | Statement | Operations | Rules |
                        let ops_col = cols.get(2).copied().unwrap_or(trimmed);
                        let rules_col = cols.get(3).copied().unwrap_or("");
                        let ops_lower = ops_col.to_lowercase();
                        if ops_lower.starts_with("all") {
                            wildcard_frs.insert(fr_id.clone());
                        } else {
                            req_to_ops
                                .entry(fr_id.clone())
                                .or_default()
                                .extend(extract_ops(ops_col));
                        }
                        req_to_rules
                            .entry(fr_id)
                            .or_default()
                            .extend(extract_brs(rules_col));
                    } else {
                        req_to_ops
                            .entry(fr_id.clone())
                            .or_default()
                            .extend(extract_ops(trimmed));
                        req_to_rules
                            .entry(fr_id)
                            .or_default()
                            .extend(extract_brs(trimmed));
                    }
                }
            }
        }
        _ => {}
    }
}
