use std::collections::{BTreeMap, BTreeSet};

use regex::Regex;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StepKeyword {
    Given,
    When,
    Then,
    And,
    But,
    Star,
}

impl StepKeyword {
    pub fn parse_prefix(trimmed: &str) -> Option<(Self, &str)> {
        for (prefix, kw) in [
            ("Given", Self::Given),
            ("When", Self::When),
            ("Then", Self::Then),
            ("And", Self::And),
            ("But", Self::But),
            ("*", Self::Star),
        ] {
            if let Some(rest) = trimmed.strip_prefix(prefix) {
                if rest.is_empty() {
                    return Some((kw, ""));
                }
                if rest.starts_with(' ') || rest.starts_with('\t') {
                    return Some((kw, rest.trim()));
                }
            }
        }
        None
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Given => "Given",
            Self::When => "When",
            Self::Then => "Then",
            Self::And => "And",
            Self::But => "But",
            Self::Star => "*",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StepPhase {
    Given,
    When,
    Then,
}

impl StepPhase {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Given => "Given",
            Self::When => "When",
            Self::Then => "Then",
        }
    }

    pub fn advance(self, kw: StepKeyword) -> Self {
        match kw {
            StepKeyword::Given => Self::Given,
            StepKeyword::When => Self::When,
            StepKeyword::Then => Self::Then,
            StepKeyword::And | StepKeyword::But | StepKeyword::Star => self,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParsedStep {
    pub keyword: StepKeyword,
    pub phase: StepPhase,
    pub text: String,
    pub line: usize,
    pub data_table: Option<Vec<Vec<String>>>,
    pub doc_string: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParsedScenario {
    pub title: String,
    pub raw_outline_title: Option<String>,
    pub line: usize,
    pub rule: Option<String>,
    pub tags: Vec<String>,
    pub feature_background_steps: Vec<ParsedStep>,
    pub rule_background_steps: Vec<ParsedStep>,
    pub steps: Vec<ParsedStep>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParsedFeature {
    pub title: String,
    pub file_path: String,
    pub design_ids: Vec<String>,
    pub tags: Vec<String>,
    pub background_steps: Vec<ParsedStep>,
    pub scenarios: Vec<ParsedScenario>,
}

#[derive(Debug, Clone)]
struct ExamplesBlock {
    line: usize,
    tags: Vec<String>,
    headers: Vec<String>,
    rows: Vec<(usize, Vec<String>)>,
}

#[derive(Debug, Clone)]
struct OutlineDraft {
    title: String,
    line: usize,
    rule: Option<String>,
    rule_background_steps: Vec<ParsedStep>,
    tags: Vec<String>,
    steps: Vec<ParsedStep>,
    example_blocks: Vec<ExamplesBlock>,
}

#[derive(Debug, Clone)]
struct RuleDraft {
    title: String,
    tags: Vec<String>,
    has_background: bool,
    seen_scenario: bool,
    background_steps: Vec<ParsedStep>,
}

fn has_unescaped_pipe_end(trimmed: &str) -> bool {
    if !trimmed.ends_with('|') || trimmed.len() < 2 {
        return false;
    }
    let bytes = trimmed.as_bytes();
    let mut backslashes = 0usize;
    let mut idx = bytes.len() - 2;
    loop {
        if bytes[idx] == b'\\' {
            backslashes += 1;
            if idx == 0 {
                break;
            }
            idx -= 1;
        } else {
            break;
        }
    }
    backslashes.is_multiple_of(2)
}

fn unescape_cell(raw: &str) -> String {
    let trimmed = raw.trim();
    let chars: Vec<char> = trimmed.chars().collect();
    let mut out = String::with_capacity(trimmed.len());
    let mut i = 0usize;
    while i < chars.len() {
        let ch = chars[i];
        if ch == '\\' && i + 1 < chars.len() {
            match chars[i + 1] {
                '|' => {
                    out.push('|');
                    i += 2;
                    continue;
                }
                'n' => {
                    out.push('\n');
                    i += 2;
                    continue;
                }
                '\\' => {
                    out.push('\\');
                    i += 2;
                    continue;
                }
                _ => {}
            }
        }
        out.push(ch);
        i += 1;
    }
    out
}

fn split_table_row(raw_row: &str, file_path: &str, line_no: usize) -> Result<Vec<String>, String> {
    let trimmed = raw_row.trim();
    if !trimmed.starts_with('|') || !has_unescaped_pipe_end(trimmed) {
        return Err(format!(
            "{file_path}:{line_no}: malformed Gherkin table row '{trimmed}'"
        ));
    }
    let inner = &trimmed[1..trimmed.len() - 1];
    let chars: Vec<char> = inner.chars().collect();
    let mut cells = Vec::new();
    let mut current = String::new();
    let mut i = 0usize;
    while i < chars.len() {
        let ch = chars[i];
        if ch == '\\' && i + 1 < chars.len() {
            current.push(ch);
            current.push(chars[i + 1]);
            i += 2;
            continue;
        }
        if ch == '|' {
            cells.push(unescape_cell(&current));
            current.clear();
            i += 1;
            continue;
        }
        current.push(ch);
        i += 1;
    }
    cells.push(unescape_cell(&current));
    Ok(cells)
}

fn interpolate_placeholders(template: &str, row_map: &BTreeMap<String, String>) -> String {
    let mut out = String::with_capacity(template.len());
    let chars: Vec<char> = template.chars().collect();
    let mut i = 0usize;
    while i < chars.len() {
        if chars[i] == '<' {
            let mut close = None;
            let mut j = i + 1;
            while j < chars.len() {
                if chars[j] == '<' {
                    break;
                }
                if chars[j] == '>' {
                    close = Some(j);
                    break;
                }
                j += 1;
            }
            if let Some(end_idx) = close {
                let key: String = chars[i + 1..end_idx].iter().collect();
                let clean_key = key.trim();
                if let Some(val) = row_map.get(clean_key) {
                    out.push_str(val);
                    i = end_idx + 1;
                    continue;
                }
            }
        }
        out.push(chars[i]);
        i += 1;
    }
    out
}

pub fn normalize_scenario_title(title: &str) -> String {
    let mut out = String::with_capacity(title.len());
    let mut prev_space = true;
    for ch in title.chars() {
        if ch.is_alphanumeric() {
            for lower in ch.to_lowercase() {
                out.push(lower);
            }
            prev_space = false;
        } else if !prev_space {
            out.push(' ');
            prev_space = true;
        }
    }
    out.trim().to_owned()
}

enum SectionMode {
    BeforeFeature,
    FeatureHeader,
    RuleHeader,
    Background {
        in_rule: bool,
        seen_first_step: bool,
        phase: StepPhase,
    },
    Scenario {
        scen_idx: usize,
        seen_first_step: bool,
        phase: StepPhase,
    },
    Outline {
        draft: Box<OutlineDraft>,
        seen_first_step: bool,
        phase: StepPhase,
        active_examples_idx: Option<usize>,
    },
}

#[derive(Clone, Copy)]
enum StepTarget {
    FeatureBackground(usize),
    RuleBackground(usize),
    Scenario(usize, usize),
    Outline(usize),
}

/// Strictly parses and expands a Gherkin `.feature` document into scenarios and phase-resolved steps,
/// matching `@kit/testing`'s `parseFeatureSource` expansion rules 1:1.
pub fn parse_feature_source(source: &str, file_path: &str) -> Result<ParsedFeature, Vec<String>> {
    let mut errors = Vec::new();
    let mut design_ids = Vec::new();
    let mut feature_title = String::new();
    let mut feature_tags: Vec<String> = Vec::new();
    let mut feature_background_steps: Vec<ParsedStep> = Vec::new();
    let mut current_rule: Option<RuleDraft> = None;
    let mut scenarios: Vec<ParsedScenario> = Vec::new();

    let mut seen_feature = false;
    let mut has_feature_background = false;
    let mut seen_feature_scenario_or_rule = false;
    let mut pending_tags: Vec<(String, usize)> = Vec::new();

    let mut section = SectionMode::BeforeFeature;
    let mut active_target: Option<StepTarget> = None;
    let mut active_table: Option<Vec<(usize, Vec<String>)>> = None;
    let mut active_doc_string: Option<(String, usize, usize, Vec<String>)> = None;

    let lowercase_step_re =
        Regex::new(r"^(?:given|when|then|and|but)\s+").expect("valid lowercase step regex");

    let assign_data_table = |target: Option<StepTarget>,
                             table: Vec<(usize, Vec<String>)>,
                             feat_bg: &mut Vec<ParsedStep>,
                             rule_opt: &mut Option<RuleDraft>,
                             scens: &mut Vec<ParsedScenario>,
                             sec: &mut SectionMode,
                             errs: &mut Vec<String>| {
        if table.is_empty() {
            return;
        }
        let Some(tgt) = target else {
            errs.push(format!(
                "{file_path}:{}: unexpected table row without an owning Gherkin step or Examples: block",
                table[0].0
            ));
            return;
        };
        let expected_cols = table[0].1.len();
        for (r_line, cells) in &table {
            if cells.len() != expected_cols {
                errs.push(format!(
                    "{file_path}:{r_line}: inconsistent DataTable column count: expected {expected_cols}, got {}",
                    cells.len()
                ));
                return;
            }
        }
        let rows: Vec<Vec<String>> = table.into_iter().map(|(_, c)| c).collect();
        match tgt {
            StepTarget::FeatureBackground(idx) => {
                if let Some(st) = feat_bg.get_mut(idx) {
                    st.data_table = Some(rows);
                }
            }
            StepTarget::RuleBackground(idx) => {
                if let Some(r) = rule_opt.as_mut()
                    && let Some(st) = r.background_steps.get_mut(idx)
                {
                    st.data_table = Some(rows);
                }
            }
            StepTarget::Scenario(s_idx, st_idx) => {
                if let Some(sc) = scens.get_mut(s_idx)
                    && let Some(st) = sc.steps.get_mut(st_idx)
                {
                    st.data_table = Some(rows);
                }
            }
            StepTarget::Outline(st_idx) => {
                if let SectionMode::Outline { draft, .. } = sec
                    && let Some(st) = draft.steps.get_mut(st_idx)
                {
                    st.data_table = Some(rows);
                }
            }
        }
    };

    let finalize_outline = |sec: &mut SectionMode,
                            feat_bg: &[ParsedStep],
                            scens: &mut Vec<ParsedScenario>,
                            errs: &mut Vec<String>| {
        let SectionMode::Outline { draft, .. } = sec else {
            return;
        };
        if draft.steps.is_empty() {
            errs.push(format!(
                "{file_path}:{}: Scenario Outline '{}' defines no Gherkin steps",
                draft.line, draft.title
            ));
            return;
        }
        if draft.example_blocks.is_empty() {
            errs.push(format!(
                "{file_path}:{}: Scenario Outline '{}' must define at least one Examples: block",
                draft.line, draft.title
            ));
            return;
        }
        for block in &draft.example_blocks {
            if block.headers.is_empty() || block.rows.is_empty() {
                errs.push(format!(
                    "{file_path}:{}: Examples: block in Scenario Outline '{}' must define headers and at least one data row",
                    block.line, draft.title
                ));
                continue;
            }
            let mut merged_tags = draft.tags.clone();
            merged_tags.extend(block.tags.iter().cloned());

            for (row_line, cells) in &block.rows {
                let mut row_map = BTreeMap::new();
                for (idx, h) in block.headers.iter().enumerate() {
                    row_map.insert(h.clone(), cells.get(idx).cloned().unwrap_or_default());
                }
                let summary: String = block
                    .headers
                    .iter()
                    .map(|h| {
                        format!(
                            "{h}={}",
                            row_map.get(h).map(String::as_str).unwrap_or_default()
                        )
                    })
                    .collect::<Vec<_>>()
                    .join(", ");
                let expanded_title = if summary.is_empty() {
                    draft.title.clone()
                } else {
                    format!("{} [{summary}]", draft.title)
                };
                let expanded_steps: Vec<ParsedStep> = draft
                    .steps
                    .iter()
                    .map(|s| ParsedStep {
                        keyword: s.keyword,
                        phase: s.phase,
                        text: interpolate_placeholders(&s.text, &row_map),
                        line: s.line,
                        data_table: s.data_table.as_ref().map(|rows| {
                            rows.iter()
                                .map(|r| {
                                    r.iter()
                                        .map(|cell| interpolate_placeholders(cell, &row_map))
                                        .collect()
                                })
                                .collect()
                        }),
                        doc_string: s
                            .doc_string
                            .as_ref()
                            .map(|ds| interpolate_placeholders(ds, &row_map)),
                    })
                    .collect();
                scens.push(ParsedScenario {
                    title: expanded_title,
                    raw_outline_title: Some(draft.title.clone()),
                    line: *row_line,
                    rule: draft.rule.clone(),
                    tags: merged_tags.clone(),
                    feature_background_steps: feat_bg.to_vec(),
                    rule_background_steps: draft.rule_background_steps.clone(),
                    steps: expanded_steps,
                });
            }
        }
    };

    let lines: Vec<&str> = source.lines().collect();
    for (idx, raw_line) in lines.iter().enumerate() {
        let line_no = idx + 1;
        let trimmed = raw_line.trim();

        if let Some((ref delim, indent, _, ref mut ds_lines)) = active_doc_string {
            if let Some(rest) = trimmed.strip_prefix(delim.as_str())
                && rest.trim().is_empty()
            {
                let text = ds_lines.join("\n");
                active_doc_string = None;
                match active_target {
                    Some(StepTarget::FeatureBackground(i)) => {
                        if let Some(st) = feature_background_steps.get_mut(i) {
                            st.doc_string = Some(text);
                        }
                    }
                    Some(StepTarget::RuleBackground(i)) => {
                        if let Some(r) = current_rule.as_mut()
                            && let Some(st) = r.background_steps.get_mut(i)
                        {
                            st.doc_string = Some(text);
                        }
                    }
                    Some(StepTarget::Scenario(s_i, st_i)) => {
                        if let Some(sc) = scenarios.get_mut(s_i)
                            && let Some(st) = sc.steps.get_mut(st_i)
                        {
                            st.doc_string = Some(text);
                        }
                    }
                    Some(StepTarget::Outline(st_i)) => {
                        if let SectionMode::Outline { draft, .. } = &mut section
                            && let Some(st) = draft.steps.get_mut(st_i)
                        {
                            st.doc_string = Some(text);
                        }
                    }
                    None => {}
                }
                continue;
            }
            let mut removed = 0usize;
            let mut byte_offset = 0usize;
            for ch in raw_line.chars() {
                if removed < indent && (ch == ' ' || ch == '\t') {
                    removed += 1;
                    byte_offset += ch.len_utf8();
                } else {
                    break;
                }
            }
            ds_lines.push(raw_line[byte_offset..].to_owned());
            continue;
        }

        if trimmed.starts_with("\"\"\"") || trimmed.starts_with("```") {
            if let Some(tbl) = active_table.take() {
                assign_data_table(
                    active_target,
                    tbl,
                    &mut feature_background_steps,
                    &mut current_rule,
                    &mut scenarios,
                    &mut section,
                    &mut errors,
                );
            }
            if let Some((tag, t_line)) = pending_tags.first() {
                errors.push(format!(
                    "{file_path}:{t_line}: tag '{tag}' is not attached to a Feature, Rule, Scenario, Scenario Outline, or Examples block"
                ));
                pending_tags.clear();
            }
            if active_target.is_none() {
                errors.push(format!(
                    "{file_path}:{line_no}: unexpected DocString without an owning Gherkin step"
                ));
            }
            let delim = if trimmed.starts_with("\"\"\"") {
                "\"\"\"".to_owned()
            } else {
                "```".to_owned()
            };
            let indent = raw_line
                .chars()
                .take_while(|c| *c == ' ' || *c == '\t')
                .count();
            active_doc_string = Some((delim, indent, line_no, Vec::new()));
            continue;
        }

        if trimmed.starts_with('|') {
            if let Some((tag, t_line)) = pending_tags.first() {
                errors.push(format!(
                    "{file_path}:{t_line}: tag '{tag}' is not attached to a Feature, Rule, Scenario, Scenario Outline, or Examples block"
                ));
                pending_tags.clear();
            }
            let cells = match split_table_row(trimmed, file_path, line_no) {
                Ok(c) => c,
                Err(e) => {
                    errors.push(e);
                    continue;
                }
            };
            if let SectionMode::Outline {
                draft,
                active_examples_idx: Some(ex_idx),
                ..
            } = &mut section
            {
                if let Some(block) = draft.example_blocks.get_mut(*ex_idx) {
                    if block.headers.is_empty() {
                        block.headers = cells;
                    } else if cells.len() != block.headers.len() {
                        errors.push(format!(
                            "{file_path}:{line_no}: inconsistent Examples column count: expected {}, got {}",
                            block.headers.len(),
                            cells.len()
                        ));
                    } else {
                        block.rows.push((line_no, cells));
                    }
                }
            } else if active_target.is_none() {
                errors.push(format!(
                    "{file_path}:{line_no}: unexpected table row without an owning Gherkin step or Examples: block"
                ));
            } else {
                active_table
                    .get_or_insert_with(Vec::new)
                    .push((line_no, cells));
            }
            continue;
        }

        if let Some(tbl) = active_table.take() {
            assign_data_table(
                active_target,
                tbl,
                &mut feature_background_steps,
                &mut current_rule,
                &mut scenarios,
                &mut section,
                &mut errors,
            );
        }

        if trimmed.is_empty() {
            continue;
        }

        if trimmed.starts_with('#') {
            if !seen_feature && let Some((_, after)) = trimmed.split_once("# Design:") {
                for tok in after.split(|c: char| c == ',' || c.is_whitespace()) {
                    let clean = tok.trim();
                    if !clean.is_empty() && !design_ids.iter().any(|d| d == clean) {
                        design_ids.push(clean.to_owned());
                    }
                }
            }
            continue;
        }

        if trimmed.starts_with('@') {
            let tag_part = trimmed.split('#').next().unwrap_or(trimmed).trim();
            for tok in tag_part.split_whitespace() {
                if !tok.starts_with('@') || tok.len() < 2 {
                    errors.push(format!(
                        "{file_path}:{line_no}: invalid Gherkin tag '{tok}'"
                    ));
                } else {
                    pending_tags.push((tok.to_owned(), line_no));
                }
            }
            continue;
        }

        if let Some(rest) = trimmed.strip_prefix("Feature:") {
            if seen_feature {
                errors.push(format!(
                    "{file_path}:{line_no}: multiple Feature: declarations in one file"
                ));
                continue;
            }
            seen_feature = true;
            feature_title = rest.trim().to_owned();
            feature_tags = pending_tags.drain(..).map(|(t, _)| t).collect();
            section = SectionMode::FeatureHeader;
            active_target = None;
            continue;
        }

        if !seen_feature {
            errors.push(format!(
                "{file_path}:{line_no}: unexpected line before 'Feature:' declaration: '{trimmed}'"
            ));
            continue;
        }

        if let Some(rest) = trimmed.strip_prefix("Rule:") {
            finalize_outline(
                &mut section,
                &feature_background_steps,
                &mut scenarios,
                &mut errors,
            );
            seen_feature_scenario_or_rule = true;
            let rule_title = rest.trim().to_owned();
            if rule_title.is_empty() {
                errors.push(format!(
                    "{file_path}:{line_no}: Rule: declaration requires a non-empty title"
                ));
            }
            let r_tags = pending_tags.drain(..).map(|(t, _)| t).collect();
            current_rule = Some(RuleDraft {
                title: rule_title,
                tags: r_tags,
                has_background: false,
                seen_scenario: false,
                background_steps: Vec::new(),
            });
            section = SectionMode::RuleHeader;
            active_target = None;
            continue;
        }

        if trimmed.starts_with("Background:") {
            if let Some((tag, t_line)) = pending_tags.first() {
                errors.push(format!(
                    "{file_path}:{t_line}: tag '{tag}' cannot be attached to Background:"
                ));
                pending_tags.clear();
            }
            finalize_outline(
                &mut section,
                &feature_background_steps,
                &mut scenarios,
                &mut errors,
            );
            let in_rule = if let Some(ref mut r) = current_rule {
                if r.has_background {
                    errors.push(format!(
                        "{file_path}:{line_no}: duplicate Background: declaration in Rule '{}'",
                        r.title
                    ));
                }
                if r.seen_scenario {
                    errors.push(format!(
                        "{file_path}:{line_no}: Background: must appear before any Scenario in Rule '{}'",
                        r.title
                    ));
                }
                r.has_background = true;
                true
            } else {
                if has_feature_background {
                    errors.push(format!(
                        "{file_path}:{line_no}: duplicate Background: declaration in Feature scope"
                    ));
                }
                if seen_feature_scenario_or_rule {
                    errors.push(format!(
                        "{file_path}:{line_no}: Background: must appear before any Scenario or Rule in Feature scope"
                    ));
                }
                has_feature_background = true;
                false
            };
            section = SectionMode::Background {
                in_rule,
                seen_first_step: false,
                phase: StepPhase::Given,
            };
            active_target = None;
            continue;
        }

        if trimmed.starts_with("Examples:") || trimmed.starts_with("Scenarios:") {
            if let SectionMode::Outline {
                draft,
                active_examples_idx,
                ..
            } = &mut section
            {
                let b_tags = pending_tags.drain(..).map(|(t, _)| t).collect();
                draft.example_blocks.push(ExamplesBlock {
                    line: line_no,
                    tags: b_tags,
                    headers: Vec::new(),
                    rows: Vec::new(),
                });
                *active_examples_idx = Some(draft.example_blocks.len() - 1);
                active_target = None;
            } else {
                errors.push(format!(
                    "{file_path}:{line_no}: Examples: block is only valid inside a Scenario Outline"
                ));
            }
            continue;
        }

        if let Some(rest) = trimmed
            .strip_prefix("Scenario Outline:")
            .or_else(|| trimmed.strip_prefix("Scenario Template:"))
        {
            finalize_outline(
                &mut section,
                &feature_background_steps,
                &mut scenarios,
                &mut errors,
            );
            if let Some(ref mut r) = current_rule {
                r.seen_scenario = true;
            } else {
                seen_feature_scenario_or_rule = true;
            }
            let title = rest.trim().to_owned();
            if title.is_empty() {
                errors.push(format!(
                    "{file_path}:{line_no}: Scenario Outline requires a non-empty title"
                ));
            }
            let mut merged_tags = feature_tags.clone();
            if let Some(ref r) = current_rule {
                merged_tags.extend(r.tags.iter().cloned());
            }
            merged_tags.extend(pending_tags.drain(..).map(|(t, _)| t));
            let draft = OutlineDraft {
                title,
                line: line_no,
                rule: current_rule.as_ref().map(|r| r.title.clone()),
                rule_background_steps: current_rule
                    .as_ref()
                    .map(|r| r.background_steps.clone())
                    .unwrap_or_default(),
                tags: merged_tags,
                steps: Vec::new(),
                example_blocks: Vec::new(),
            };
            section = SectionMode::Outline {
                draft: Box::new(draft),
                seen_first_step: false,
                phase: StepPhase::Given,
                active_examples_idx: None,
            };
            active_target = None;
            continue;
        }

        if let Some(rest) = trimmed
            .strip_prefix("Scenario:")
            .or_else(|| trimmed.strip_prefix("Example:"))
        {
            finalize_outline(
                &mut section,
                &feature_background_steps,
                &mut scenarios,
                &mut errors,
            );
            if let Some(ref mut r) = current_rule {
                r.seen_scenario = true;
            } else {
                seen_feature_scenario_or_rule = true;
            }
            let title = rest.trim().to_owned();
            if title.is_empty() {
                errors.push(format!(
                    "{file_path}:{line_no}: Scenario requires a non-empty title"
                ));
            }
            let mut merged_tags = feature_tags.clone();
            if let Some(ref r) = current_rule {
                merged_tags.extend(r.tags.iter().cloned());
            }
            merged_tags.extend(pending_tags.drain(..).map(|(t, _)| t));
            scenarios.push(ParsedScenario {
                title,
                raw_outline_title: None,
                line: line_no,
                rule: current_rule.as_ref().map(|r| r.title.clone()),
                tags: merged_tags,
                feature_background_steps: feature_background_steps.clone(),
                rule_background_steps: current_rule
                    .as_ref()
                    .map(|r| r.background_steps.clone())
                    .unwrap_or_default(),
                steps: Vec::new(),
            });
            let scen_idx = scenarios.len() - 1;
            section = SectionMode::Scenario {
                scen_idx,
                seen_first_step: false,
                phase: StepPhase::Given,
            };
            active_target = None;
            continue;
        }

        if let Some((tag, t_line)) = pending_tags.first() {
            errors.push(format!(
                "{file_path}:{t_line}: tag '{tag}' is not attached to a Feature, Rule, Scenario, Scenario Outline, or Examples block"
            ));
            pending_tags.clear();
        }

        let in_step_block = match &section {
            SectionMode::Background { .. } | SectionMode::Scenario { .. } => true,
            SectionMode::Outline {
                active_examples_idx,
                ..
            } => active_examples_idx.is_none(),
            SectionMode::BeforeFeature | SectionMode::FeatureHeader | SectionMode::RuleHeader => {
                false
            }
        };

        if in_step_block && lowercase_step_re.is_match(trimmed) {
            errors.push(format!(
                "{file_path}:{line_no}: Gherkin step keyword must be capitalized ('{trimmed}')"
            ));
            continue;
        }

        if let Some((kw, step_body)) = StepKeyword::parse_prefix(trimmed) {
            if step_body.is_empty() {
                errors.push(format!(
                    "{file_path}:{line_no}: Gherkin step '{}' must have a non-empty body",
                    kw.as_str()
                ));
                continue;
            }
            match &mut section {
                SectionMode::BeforeFeature
                | SectionMode::FeatureHeader
                | SectionMode::RuleHeader => {
                    errors.push(format!(
                        "{file_path}:{line_no}: orphan Gherkin step '{trimmed}' outside Scenario or Background"
                    ));
                }
                SectionMode::Background {
                    in_rule,
                    seen_first_step,
                    phase,
                } => {
                    *seen_first_step = true;
                    *phase = phase.advance(kw);
                    let st = ParsedStep {
                        keyword: kw,
                        phase: *phase,
                        text: step_body.to_owned(),
                        line: line_no,
                        data_table: None,
                        doc_string: None,
                    };
                    if *in_rule {
                        if let Some(ref mut r) = current_rule {
                            r.background_steps.push(st);
                            active_target =
                                Some(StepTarget::RuleBackground(r.background_steps.len() - 1));
                        }
                    } else {
                        feature_background_steps.push(st);
                        active_target = Some(StepTarget::FeatureBackground(
                            feature_background_steps.len() - 1,
                        ));
                    }
                }
                SectionMode::Scenario {
                    scen_idx,
                    seen_first_step,
                    phase,
                } => {
                    *seen_first_step = true;
                    *phase = phase.advance(kw);
                    let st = ParsedStep {
                        keyword: kw,
                        phase: *phase,
                        text: step_body.to_owned(),
                        line: line_no,
                        data_table: None,
                        doc_string: None,
                    };
                    if let Some(sc) = scenarios.get_mut(*scen_idx) {
                        sc.steps.push(st);
                        active_target = Some(StepTarget::Scenario(*scen_idx, sc.steps.len() - 1));
                    }
                }
                SectionMode::Outline {
                    draft,
                    seen_first_step,
                    phase,
                    active_examples_idx,
                } => {
                    if active_examples_idx.is_some() {
                        errors.push(format!(
                            "{file_path}:{line_no}: Gherkin step '{trimmed}' cannot appear after Examples: in Scenario Outline '{}'",
                            draft.title
                        ));
                    } else {
                        *seen_first_step = true;
                        *phase = phase.advance(kw);
                        draft.steps.push(ParsedStep {
                            keyword: kw,
                            phase: *phase,
                            text: step_body.to_owned(),
                            line: line_no,
                            data_table: None,
                            doc_string: None,
                        });
                        active_target = Some(StepTarget::Outline(draft.steps.len() - 1));
                    }
                }
            }
            continue;
        }

        let allows_description = match &section {
            SectionMode::FeatureHeader | SectionMode::RuleHeader => true,
            SectionMode::Background {
                seen_first_step, ..
            } => !*seen_first_step,
            SectionMode::Scenario {
                seen_first_step, ..
            } => !*seen_first_step,
            SectionMode::Outline {
                seen_first_step,
                active_examples_idx,
                ..
            } => active_examples_idx.is_none() && !*seen_first_step,
            SectionMode::BeforeFeature => false,
        };
        if !allows_description {
            errors.push(format!(
                "{file_path}:{line_no}: unrecognized Gherkin line '{trimmed}'"
            ));
        }
    }

    if let Some((delim, _, open_line, _)) = active_doc_string {
        errors.push(format!(
            "{file_path}:{open_line}: unclosed DocString ({delim})"
        ));
    }
    if let Some(tbl) = active_table.take() {
        assign_data_table(
            active_target,
            tbl,
            &mut feature_background_steps,
            &mut current_rule,
            &mut scenarios,
            &mut section,
            &mut errors,
        );
    }
    if let Some((tag, t_line)) = pending_tags.first() {
        errors.push(format!(
            "{file_path}:{t_line}: dangling Gherkin tag '{tag}' at end of file"
        ));
    }
    finalize_outline(
        &mut section,
        &feature_background_steps,
        &mut scenarios,
        &mut errors,
    );

    if !seen_feature || feature_title.is_empty() {
        errors.push(format!(
            "{file_path}: Gherkin feature is missing a non-empty 'Feature:' declaration"
        ));
    }
    if seen_feature && scenarios.is_empty() {
        errors.push(format!(
            "{file_path}: defines no Scenario, Example, or Scenario Outline"
        ));
    }

    // Populate feature_background_steps on plain scenarios declared after Feature Background
    for sc in &mut scenarios {
        if sc.feature_background_steps.is_empty() && !feature_background_steps.is_empty() {
            sc.feature_background_steps = feature_background_steps.clone();
        }
    }

    let mut seen_titles = BTreeSet::new();
    for sc in &scenarios {
        if !seen_titles.insert(sc.title.clone()) {
            errors.push(format!(
                "{file_path}:{}: duplicate Scenario title '{}'",
                sc.line, sc.title
            ));
        }
    }

    if errors.is_empty() {
        Ok(ParsedFeature {
            title: feature_title,
            file_path: file_path.to_owned(),
            design_ids,
            tags: feature_tags,
            background_steps: feature_background_steps,
            scenarios,
        })
    } else {
        Err(errors)
    }
}

pub struct GherkinPurityLinter {
    selector_re: Regex,
    css_id_selector_re: Regex,
    xpath_slash_re: Regex,
    http_verb_path_re: Regex,
    http_endpoint_re: Regex,
    explicit_http_status_re: Regex,
    refusal_error_http_status_re: Regex,
    refusal_error_trailing_re: Regex,
    verb_http_status_re: Regex,
    verb_http_trailing_re: Regex,
    wire_header_media_re: Regex,
    framework_mock_re: Regex,
    snake_ident_re: Regex,
    no_http_comment_re: Regex,
}

impl GherkinPurityLinter {
    pub fn new() -> Self {
        Self {
            selector_re: Regex::new(
                r"(?i)(?:\b(?:data-testid|data-cy|data-qa|querySelector|querySelectorAll|getElementById|getElementsByClassName|getByRole|getByLabelText|getByPlaceholderText|getByText|getByTestId|findByRole|findByText|findByLabelText|queryByRole|queryByText)\b|\bpage\s*\.\s*locator\s*\(|\b(?:xpath|css)\s*=|\[\s*data-[a-z0-9_-]+)",
            )
            .expect("valid selector regex"),
            css_id_selector_re: Regex::new(r#"['"`]#[a-z][a-z0-9_-]{2,}['"`]"#)
                .expect("valid case-sensitive css id selector regex"),
            xpath_slash_re: Regex::new(
                r#"(?i)(?:^|[\s"'(\[])//(?:div|span|button|input|form|table|tbody|thead|tr|td|th|section|main|header|footer|nav|dialog|ul|ol|li|a|p|h[1-6])\b"#,
            )
            .expect("valid xpath slash regex"),
            http_verb_path_re: Regex::new(
                r"\b(?:GET|POST|PUT|PATCH|DELETE|HEAD|OPTIONS)\s+/[A-Za-z0-9_./{}:-]*",
            )
            .expect("valid http verb+path regex"),
            http_endpoint_re: Regex::new(
                r#"(?i)(?:^|[\s"'`(\[])/(?:api|auth)(?:/[A-Za-z0-9_./{}:-]*)?(?:$|[\s"'`),.:;\]?])"#,
            )
            .expect("valid http endpoint regex"),
            explicit_http_status_re: Regex::new(
                r"(?i)(?:\bHTTP(?:/\d(?:\.\d)?)?\s+[1-5]\d{2}\b|\bstatus(?:\s+code)?\s*:?\s*[1-5]\d{2}\b|\b(?:status|response|error|HTTP|refusal|rejection|returned|return)\s+code\s+is\s+[45]\d{2}\b|\b(?:is\s+refused(?:\s+with)?|(?:refuses?|refused|rejects?|rejected)(?:\s+[A-Za-z0-9_-]+){0,3}\s+with|fails?(?:\s+with)?|failed(?:\s+with)?|returns?|returned|responds?(?:\s+with)?|responded(?:\s+with)?|replies(?:\s+with)?|replied(?:\s+with)?|answers?(?:\s+with)?|answered(?:\s+with)?)\s+(?:an?\s+|the\s+)?(?:(?:HTTP|status|error|refusal|response)\s+)?code\s+(?:10[0-3]|20[0-8]|226|30[0-8]|40[0-9]|41[0-8]|42[1-9]|431|451|50[0-8]|51[01])\b|\b(?:an?\s+(?:HTTP\s*)?|HTTP\s+)(?:10[0-3]|20[0-8]|226|30[0-8]|40[0-9]|41[0-8]|42[1-9]|431|451|50[0-8]|51[01])\s+(?:is|was)\s+(?:returned|received|responded|replied|answered|reported|emitted|sent|thrown|raised)\b|(?:^|\b(?:then|and|but|when|that|if)\s+)(?:40[0-9]|41[0-8]|42[1-9]|431|451|50[0-8]|51[01])\s+(?:is|was)\s+(?:returned|received|reported|emitted|thrown|raised)\b|\b(?:responds?(?:\s+with)?|responded(?:\s+with)?|replies(?:\s+with)?|replied(?:\s+with)?|answers?\s+with|answered\s+with)\s+(?:an?\s+)?(?:HTTP\s*)?(?:10[0-3]|20[0-8]|226|30[0-8]|40[0-9]|41[0-8]|42[1-9]|431|451|50[0-8]|51[01])\b|\b(?:(?:answers?|answered|fails?(?:\s+with)?|failed(?:\s+with)?)\s+(?:an?\s+)?HTTP\s*|(?:rejects?|rejected)(?:\s+[A-Za-z0-9_-]+){0,3}\s+with\s+(?:an?\s+)?(?:HTTP\s*)?)(?:40[0-9]|41[0-8]|42[1-9]|431|451|50[0-8]|51[01])\b|\b(?:HTTP\s*)?(?:40[0-9]|41[0-8]|42[1-9]|431|451|50[0-8]|51[01])\s+(?:refusals?|rejections?|Bad\s+Request|Unauthorized|Payment\s+Required|Forbidden|Not\s+Found|Method\s+Not\s+Allowed|Not\s+Acceptable|Request\s+Timeout|Conflict|Gone|Precondition\s+Failed|Payload\s+Too\s+Large|Unsupported\s+Media\s+Type|Unprocessable(?:\s+(?:Entity|Content))?|Too\s+Many\s+Requests|Internal\s+Server\s+Error|Not\s+Implemented|Bad\s+Gateway|Service\s+Unavailable|Gateway\s+Timeout)\b|\b(?:Bad\s+Request|Unauthorized|Payment\s+Required|Forbidden|Not\s+Found|Method\s+Not\s+Allowed|Not\s+Acceptable|Request\s+Timeout|Conflict|Precondition\s+Failed|Payload\s+Too\s+Large|Unsupported\s+Media\s+Type|Unprocessable(?:\s+(?:Entity|Content))?|Too\s+Many\s+Requests|Internal\s+Server\s+Error|Not\s+Implemented|Bad\s+Gateway|Service\s+Unavailable|Gateway\s+Timeout)\s+(?:HTTP\s*)?(?:40[0-9]|41[0-8]|42[1-9]|431|451|50[0-8]|51[01])\b|\b(?:returns?|returned|receives?|received|gets?|got|refuses?|refused|replies|replied|says|said)\s+(?:an?\s+)?(?:HTTP\s*)?(?:40[0-9]|41[0-8]|42[1-9]|431|451|50[0-8]|51[01])\s+(?:with|because|when|if|due\s+to|on|for|after)\b)",
            )
            .expect("valid explicit http status regex"),
            refusal_error_http_status_re: Regex::new(
                r"(?i)\b(?:error\s+(?:HTTP\s*)?[45]\d{2}|(?:(?:refuses?|refused)(?:\s+[A-Za-z0-9_-]+){0,3}\s+with|is\s+refused(?:\s+with)?|fails?(?:\s+with)?|failed(?:\s+with)?|answers?|answered)\s+(?:an?\s+)?(?:HTTP\s*)?(?:40[0-9]|41[0-8]|42[1-9]|431|451|50[0-8]|51[01]))\b",
            )
            .expect("valid refusal/error http status regex"),
            refusal_error_trailing_re: Regex::new(
                r#"(?i)^\s*(?:$|[,.;:!?)}\]"']|(?:(?:with|because(?:\s+of)?)\s+(?:an?\s+|the\s+)?)?(?:status|responses?|errors?|codes?|http|refusals?|rejections?|problems?|payloads?|bod(?:y|ies)|headers?|json|ok|created|accepted|no\s+content|bad\s+request|unauthorized|forbidden|not\s+found|method\s+not\s+allowed|conflict|gone|precondition|unsupported|unprocessable|too\s+many|internal|bad\s+gateway|unavailable|gateway\s+timeout)\b|(?:with|because(?:\s+of)?)\s+(?:an?\s+|the\s+)?(?:messages?|banners?|alerts?|notices?|warnings?|details?|descriptions?|texts?|dialogs?|toasts?|popups?|modals?|summaries|summary)\b|(?:banners?|alerts?|messages?|notices?|dialogs?|toasts?|badges?|screens?|pages?|warnings?|popups?|modals?|overlays?|panels?|cards?|bars?|fields?|summaries|summary|indicators?|details?|is|was|appears?|appeared|occurs?|occurred|shows?|shown|displays?|displayed|blocks?|blocked|prevents?|prevented|stops?|stopped|halts?|halted|rejects?|rejected|indicates?|indicated|states?|stated|explains?|explained|lists?|listed|highlights?|highlighted|reports?|reported|returns?|returned|because|when|if|due\s+to|on|for|after|from|in|at|into|across|during|while|until|upon|over|under|by|against)\b)"#,
            )
            .expect("valid refusal/error trailing regex"),
            verb_http_status_re: Regex::new(
                r"(?i)\b(?:returns?|returned|answers?|answered|receives?|received|gets?|got|refuses?|refused|replies|replied|says|said)\s+(?:an?\s+)?(?:HTTP\s*)?(?:10[0-3]|20[0-8]|226|30[0-8]|40[0-9]|41[0-8]|42[1-9]|431|451|50[0-8]|51[01])\b",
            )
            .expect("valid verb http status regex"),
            verb_http_trailing_re: Regex::new(
                r#"(?i)^\s*(?:$|[,.;:!?)}\]"']|(?:(?:with|because(?:\s+of)?)\s+(?:an?\s+|the\s+)?)?(?:status|responses?|errors?|codes?|http|refusals?|rejections?|problems?|payloads?|bod(?:y|ies)|headers?|json|ok|created|accepted|no\s+content|bad\s+request|unauthorized|forbidden|not\s+found|method\s+not\s+allowed|conflict|gone|precondition|unsupported|unprocessable|too\s+many|internal|bad\s+gateway|unavailable|gateway\s+timeout)\b)"#,
            )
            .expect("valid verb http trailing regex"),
            wire_header_media_re: Regex::new(
                r"(?i)(?:\b(?:x-csrf-token|idempotency-key|content-type|set-cookie|www-authenticate|sec-fetch-site|x-forwarded-for)\b|\bauthorization\s*:\s*(?:bearer|basic)\b|\bapplication/(?:json|problem\+json|x-www-form-urlencoded)\b)",
            )
            .expect("valid wire header/media regex"),
            framework_mock_re: Regex::new(
                r"\b(?:React|Vitest|Playwright|MSW|HttpResponse|ContractTestServer|createContractTestServer|useSample|useRefusal|useNoContent|withContractTest|loadFeature|loadFeatureSpec|describeFeature|defineFeature|jsdom|vitest-axe)\b",
            )
            .expect("valid framework/mock jargon regex"),
            snake_ident_re: Regex::new(r"\b([a-z][a-z0-9]*(?:_[a-z0-9]+)+)\b")
                .expect("valid snake_case regex"),
            no_http_comment_re: Regex::new(r"(?i)^#\s*no-http\s*:").expect("valid no-http comment"),
        }
    }

    pub fn lint_feature(
        &self,
        raw_source: &str,
        rel: &str,
        wire_snake_fields: &BTreeSet<String>,
        errors: &mut Vec<String>,
    ) -> Option<ParsedFeature> {
        // 1. Tag & comment scan across raw lines (so forbidden tags & technical leaks are caught even if syntax also fails)
        for (line_idx, raw_line) in raw_source.lines().enumerate() {
            let line_no = line_idx + 1;
            let trimmed = raw_line.trim();
            if trimmed.is_empty() {
                continue;
            }
            if trimmed.starts_with('#') {
                if self.no_http_comment_re.is_match(trimmed) {
                    errors.push(format!(
                        "trace: feature {rel}:{line_no}: '# no-http:' directive is forbidden in durable business/UX Gherkin specifications"
                    ));
                }
                continue;
            }
            if trimmed.starts_with('@') {
                let tag_part = trimmed.split('#').next().unwrap_or(trimmed);
                for tag in tag_part.split_whitespace() {
                    let lower = tag.to_ascii_lowercase();
                    if matches!(
                        lower.as_str(),
                        "@skip"
                            | "@wip"
                            | "@todo"
                            | "@ignore"
                            | "@pending"
                            | "@only"
                            | "@manual"
                            | "@disabled"
                            | "@no-http"
                    ) {
                        errors.push(format!(
                            "trace: feature {rel}:{line_no}: forbidden tag '{tag}' in Gherkin specification"
                        ));
                    }
                }
                continue;
            }

            for m in self
                .selector_re
                .find_iter(trimmed)
                .chain(self.css_id_selector_re.find_iter(trimmed))
                .chain(self.xpath_slash_re.find_iter(trimmed))
            {
                errors.push(format!(
                    "trace: feature {rel}:{line_no}: DOM/CSS/XPath/test selector '{}' is forbidden in pure business/UX Gherkin",
                    m.as_str().trim()
                ));
            }
            for m in self
                .http_verb_path_re
                .find_iter(trimmed)
                .chain(self.http_endpoint_re.find_iter(trimmed))
            {
                errors.push(format!(
                    "trace: feature {rel}:{line_no}: HTTP route/endpoint '{}' is forbidden in pure business/UX Gherkin",
                    m.as_str().trim()
                ));
            }
            for m in self
                .explicit_http_status_re
                .find_iter(trimmed)
                .chain(
                    self.refusal_error_http_status_re
                        .find_iter(trimmed)
                        .filter(|m| self.refusal_error_trailing_re.is_match(&trimmed[m.end()..])),
                )
                .chain(
                    self.verb_http_status_re
                        .find_iter(trimmed)
                        .filter(|m| self.verb_http_trailing_re.is_match(&trimmed[m.end()..])),
                )
            {
                errors.push(format!(
                    "trace: feature {rel}:{line_no}: HTTP status phrase '{}' is forbidden in pure business/UX Gherkin",
                    m.as_str().trim()
                ));
            }
            for m in self.wire_header_media_re.find_iter(trimmed) {
                errors.push(format!(
                    "trace: feature {rel}:{line_no}: wire header or media-type '{}' is forbidden in pure business/UX Gherkin",
                    m.as_str().trim()
                ));
            }
            for m in self.framework_mock_re.find_iter(trimmed) {
                errors.push(format!(
                    "trace: feature {rel}:{line_no}: framework or mock identifier '{}' is forbidden in pure business/UX Gherkin",
                    m.as_str().trim()
                ));
            }
            if !wire_snake_fields.is_empty() {
                for cap in self.snake_ident_re.captures_iter(trimmed) {
                    let ident = &cap[1];
                    if wire_snake_fields.contains(ident) {
                        errors.push(format!(
                            "trace: feature {rel}:{line_no}: wire schema snake_case property '{ident}' is forbidden in pure business/UX Gherkin"
                        ));
                    }
                }
            }
        }

        // 2. Structural parse & scenario step / `Then` check
        match parse_feature_source(raw_source, rel) {
            Err(parse_errs) => {
                for pe in parse_errs {
                    errors.push(format!("trace: feature {pe}"));
                }
                None
            }
            Ok(parsed) => {
                for scen in &parsed.scenarios {
                    if scen.steps.is_empty() {
                        errors.push(format!(
                            "trace: feature {rel}:{}: scenario '{}' defines no Gherkin steps",
                            scen.line, scen.title
                        ));
                        continue;
                    }
                    let has_then = scen.steps.iter().any(|s| s.phase == StepPhase::Then);
                    if !has_then {
                        errors.push(format!(
                            "trace: feature {rel}:{}: scenario '{}' must declare at least one observable 'Then' outcome step",
                            scen.line, scen.title
                        ));
                    }
                }
                Some(parsed)
            }
        }
    }
}

impl Default for GherkinPurityLinter {
    fn default() -> Self {
        Self::new()
    }
}
