use anyhow::{Result, bail};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ScalarStyle {
    DoubleQuoted,
    SingleQuoted,
    Plain,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Scalar {
    pub value: String,
    pub style: ScalarStyle,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ActorStamp {
    pub by: Scalar,
    pub at: Scalar,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FieldValue {
    Scalar(Scalar),
    List(Vec<Scalar>),
    Stamp(ActorStamp),
    StampList(Vec<ActorStamp>),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Field {
    pub key: String,
    pub value: FieldValue,
    pub line: usize,
}

#[derive(Debug, Clone)]
pub struct ParsedDocument {
    pub fields: Vec<Field>,
    pub raw_frontmatter: String,
    pub body: String,
    pub body_start_line: usize,
}

impl ParsedDocument {
    pub fn get(&self, key: &str) -> Option<&Field> {
        self.fields.iter().find(|f| f.key == key)
    }

    pub fn get_scalar(&self, key: &str) -> Option<&Scalar> {
        match self.get(key)?.value {
            FieldValue::Scalar(ref s) => Some(s),
            _ => None,
        }
    }

    pub fn get_list(&self, key: &str) -> Option<&[Scalar]> {
        match self.get(key)?.value {
            FieldValue::List(ref items) => Some(items),
            _ => None,
        }
    }

    pub fn get_stamps(&self, key: &str) -> Option<Vec<&ActorStamp>> {
        match &self.get(key)?.value {
            FieldValue::Stamp(s) => Some(vec![s]),
            FieldValue::StampList(items) => Some(items.iter().collect()),
            _ => None,
        }
    }
}

pub fn parse_document(source: &str) -> Result<ParsedDocument> {
    let lines: Vec<&str> = source.lines().collect();
    if lines.first().copied() != Some("---") {
        bail!("missing opening YAML frontmatter delimiter '---' on line 1");
    }

    let Some(end_idx) = lines
        .iter()
        .skip(1)
        .position(|l| *l == "---")
        .map(|i| i + 1)
    else {
        bail!("missing closing YAML frontmatter delimiter '---'");
    };

    let fm_lines = &lines[1..end_idx];
    let fields = parse_frontmatter_lines(fm_lines)?;
    let raw_frontmatter = fm_lines.join("\n");
    let body = if end_idx + 1 < lines.len() {
        lines[end_idx + 1..].join("\n")
    } else {
        String::new()
    };

    Ok(ParsedDocument {
        fields,
        raw_frontmatter,
        body,
        body_start_line: end_idx + 2,
    })
}

fn parse_frontmatter_lines(lines: &[&str]) -> Result<Vec<Field>> {
    let mut fields = Vec::new();
    let mut i = 0;

    while i < lines.len() {
        let line_no = i + 2; // 1-based line number in original file
        let line = lines[i];
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            i += 1;
            continue;
        }
        if line.starts_with(' ') || line.starts_with('\t') {
            bail!("line {line_no}: unexpected indentation outside a block field");
        }

        let Some((raw_key, raw_rest)) = line.split_once(':') else {
            bail!("line {line_no}: expected 'key: value' entry in frontmatter");
        };
        let key = raw_key.trim().to_owned();
        if key.is_empty() {
            bail!("line {line_no}: empty frontmatter key");
        }
        let rest = raw_rest.trim();

        if rest.is_empty() {
            // Block sequence or block mapping under this key
            let mut block_lines = Vec::new();
            i += 1;
            while i < lines.len() {
                let next = lines[i];
                if next.trim().is_empty() || next.trim_start().starts_with('#') {
                    i += 1;
                    continue;
                }
                if next.starts_with(' ') || next.starts_with('\t') {
                    block_lines.push((i + 2, next));
                    i += 1;
                } else {
                    break;
                }
            }
            if block_lines.is_empty() {
                bail!("line {line_no}: empty value for frontmatter key '{key}'");
            }
            let value = parse_block_value(&key, &block_lines)?;
            fields.push(Field {
                key,
                value,
                line: line_no,
            });
        } else {
            let value = parse_inline_value(&key, rest, line_no)?;
            fields.push(Field {
                key,
                value,
                line: line_no,
            });
            i += 1;
        }
    }

    Ok(fields)
}

fn parse_inline_value(key: &str, rest: &str, line_no: usize) -> Result<FieldValue> {
    if rest.starts_with('[') {
        if !rest.ends_with(']') {
            bail!("line {line_no}: unterminated flow list for '{key}'");
        }
        let inner = &rest[1..rest.len() - 1];
        let items = split_flow_items(inner, line_no)?;
        let mut scalars = Vec::new();
        for item in items {
            if !item.is_empty() {
                scalars.push(parse_scalar(&item, line_no)?);
            }
        }
        return Ok(FieldValue::List(scalars));
    }

    if rest.starts_with('{') {
        let stamp = parse_flow_stamp(rest, line_no)?;
        return Ok(FieldValue::Stamp(stamp));
    }

    Ok(FieldValue::Scalar(parse_scalar(rest, line_no)?))
}

fn parse_block_value(key: &str, block_lines: &[(usize, &str)]) -> Result<FieldValue> {
    let first_trimmed = block_lines[0].1.trim();
    if first_trimmed.starts_with("- ") || first_trimmed == "-" {
        // Could be list of scalars OR list of stamps (flow or block mappings)
        let mut is_stamp_list = false;
        if let Some(after_dash) = first_trimmed.strip_prefix("- ") {
            let t = after_dash.trim();
            if t.starts_with('{') || t.contains(':') {
                is_stamp_list = true;
            }
        } else if first_trimmed == "-" {
            is_stamp_list = true;
        }

        if is_stamp_list {
            let mut stamps = Vec::new();
            let mut idx = 0;
            while idx < block_lines.len() {
                let (ln, raw) = block_lines[idx];
                let t = raw.trim();
                let Some(rest) = t.strip_prefix('-') else {
                    bail!("line {ln}: expected list item '-' under '{key}'");
                };
                let rest = rest.trim();
                if rest.starts_with('{') {
                    stamps.push(parse_flow_stamp(rest, ln)?);
                    idx += 1;
                } else {
                    let item_indent = raw.len() - raw.trim_start().len();
                    let mut pairs = Vec::new();
                    if !rest.is_empty() {
                        pairs.push((ln, rest));
                    }
                    idx += 1;
                    while idx < block_lines.len() {
                        let (next_ln, next_raw) = block_lines[idx];
                        let next_indent = next_raw.len() - next_raw.trim_start().len();
                        let next_t = next_raw.trim();
                        if next_indent <= item_indent && next_t.starts_with('-') {
                            break;
                        }
                        pairs.push((next_ln, next_t));
                        idx += 1;
                    }
                    stamps.push(parse_kv_stamp(&pairs, ln)?);
                }
            }
            return Ok(FieldValue::StampList(stamps));
        } else {
            let mut scalars = Vec::new();
            for &(ln, raw) in block_lines {
                let t = raw.trim();
                let Some(rest) = t.strip_prefix("- ") else {
                    bail!("line {ln}: expected '- <item>' under '{key}'");
                };
                scalars.push(parse_scalar(rest.trim(), ln)?);
            }
            return Ok(FieldValue::List(scalars));
        }
    }

    // Block mapping (e.g. generated: / verified:)
    let pairs: Vec<(usize, &str)> = block_lines.iter().map(|(ln, l)| (*ln, l.trim())).collect();
    let stamp = parse_kv_stamp(&pairs, block_lines[0].0)?;
    Ok(FieldValue::Stamp(stamp))
}

fn parse_flow_stamp(raw: &str, line_no: usize) -> Result<ActorStamp> {
    if !raw.starts_with('{') || !raw.ends_with('}') {
        bail!("line {line_no}: expected flow mapping '{{ by: ..., at: ... }}'");
    }
    let inner = &raw[1..raw.len() - 1];
    let parts = split_flow_items(inner, line_no)?;
    let pairs: Vec<(usize, &str)> = parts.iter().map(|p| (line_no, p.as_str())).collect();
    parse_kv_stamp(&pairs, line_no)
}

fn parse_kv_stamp(pairs: &[(usize, &str)], line_no: usize) -> Result<ActorStamp> {
    let mut by: Option<Scalar> = None;
    let mut at: Option<Scalar> = None;
    for &(ln, entry) in pairs {
        let Some((k, v)) = entry.split_once(':') else {
            bail!("line {ln}: expected 'key: value' inside provenance mapping");
        };
        match k.trim() {
            "by" => {
                if by.is_some() {
                    bail!("line {ln}: duplicate 'by' key in provenance mapping");
                }
                by = Some(parse_scalar(v.trim(), ln)?);
            }
            "at" => {
                if at.is_some() {
                    bail!("line {ln}: duplicate 'at' key in provenance mapping");
                }
                at = Some(parse_scalar(v.trim(), ln)?);
            }
            other => bail!("line {ln}: unexpected key '{other}' in provenance mapping"),
        }
    }
    let Some(by) = by else {
        bail!("line {line_no}: provenance mapping missing 'by'");
    };
    let Some(at) = at else {
        bail!("line {line_no}: provenance mapping missing 'at'");
    };
    Ok(ActorStamp { by, at })
}

fn split_flow_items(inner: &str, line_no: usize) -> Result<Vec<String>> {
    let mut items = Vec::new();
    let mut current = String::new();
    let mut in_double = false;
    let mut in_single = false;
    let mut escaped = false;

    for ch in inner.chars() {
        if escaped {
            current.push(ch);
            escaped = false;
            continue;
        }
        if in_double {
            current.push(ch);
            if ch == '\\' {
                escaped = true;
            } else if ch == '"' {
                in_double = false;
            }
            continue;
        }
        if in_single {
            current.push(ch);
            if ch == '\'' {
                in_single = false;
            }
            continue;
        }
        match ch {
            '"' => {
                in_double = true;
                current.push(ch);
            }
            '\'' => {
                in_single = true;
                current.push(ch);
            }
            ',' => {
                items.push(current.trim().to_owned());
                current.clear();
            }
            _ => current.push(ch),
        }
    }
    if in_double || in_single {
        bail!("line {line_no}: unterminated quote in flow collection");
    }
    let tail = current.trim();
    if !tail.is_empty() {
        items.push(tail.to_owned());
    }
    Ok(items)
}

pub fn parse_scalar(raw: &str, line_no: usize) -> Result<Scalar> {
    let raw = raw.trim();
    if raw.starts_with('"') {
        if raw.len() < 2 || !raw.ends_with('"') {
            bail!("line {line_no}: unterminated double-quoted string");
        }
        let inner = &raw[1..raw.len() - 1];
        let mut out = String::with_capacity(inner.len());
        let mut chars = inner.chars();
        while let Some(ch) = chars.next() {
            if ch == '\\' {
                match chars.next() {
                    Some('"') => out.push('"'),
                    Some('\\') => out.push('\\'),
                    Some('n') => out.push('\n'),
                    Some('t') => out.push('\t'),
                    Some(other) => {
                        out.push('\\');
                        out.push(other);
                    }
                    None => bail!("line {line_no}: dangling escape in double-quoted string"),
                }
            } else {
                out.push(ch);
            }
        }
        return Ok(Scalar {
            value: out,
            style: ScalarStyle::DoubleQuoted,
        });
    }
    if raw.starts_with('\'') {
        if raw.len() < 2 || !raw.ends_with('\'') {
            bail!("line {line_no}: unterminated single-quoted string");
        }
        let inner = raw[1..raw.len() - 1].replace("''", "'");
        return Ok(Scalar {
            value: inner,
            style: ScalarStyle::SingleQuoted,
        });
    }
    Ok(Scalar {
        value: raw.to_owned(),
        style: ScalarStyle::Plain,
    })
}

/// Rewrites a document's frontmatter to record a `verified` entry (preserving all
/// `x-*` extensions and body untouched) and optionally update `status`.
pub fn apply_stamp(source: &str, by: &str, at: &str, new_status: Option<&str>) -> Result<String> {
    apply_stamp_with_options(source, by, at, new_status, false)
}

/// Rewrites a document's frontmatter to record a `verified` entry. When
/// `replace_actor` is true, any existing `verified` entry with the same `by`
/// actor is replaced instead of appended while preserving all other actors'
/// entries (for example valid `human:` stamps).
pub fn apply_stamp_with_options(
    source: &str,
    by: &str,
    at: &str,
    new_status: Option<&str>,
    replace_actor: bool,
) -> Result<String> {
    let parsed = parse_document(source)?;
    let lines: Vec<&str> = source.lines().collect();
    let end_idx = lines
        .iter()
        .skip(1)
        .position(|l| *l == "---")
        .map(|i| i + 1)
        .expect("verified by parse_document");

    let mut fm_lines: Vec<String> = lines[1..end_idx].iter().map(|s| (*s).to_owned()).collect();

    // 1. Update status if requested
    if let Some(status_val) = new_status {
        let mut updated = false;
        for line in &mut fm_lines {
            if line.starts_with("status:") {
                *line = format!("status: {status_val}");
                updated = true;
                break;
            }
        }
        if !updated {
            bail!("cannot update status: 'status' key not found in frontmatter");
        }
    }

    // 2. Replace or insert `verified` immediately after `generated`
    let existing_stamps: Vec<ActorStamp> = parsed
        .get_stamps("verified")
        .unwrap_or_default()
        .into_iter()
        .filter(|s| !replace_actor || s.by.value != by)
        .cloned()
        .collect();

    let new_entry = format!("{{ by: \"{}\", at: \"{}\" }}", escape_dq(by), escape_dq(at));

    // Remove any existing verified block first
    if let Some(v_start) = fm_lines.iter().position(|l| l.starts_with("verified:")) {
        let mut v_end = v_start + 1;
        while v_end < fm_lines.len()
            && (fm_lines[v_end].starts_with(' ') || fm_lines[v_end].starts_with('\t'))
        {
            v_end += 1;
        }
        fm_lines.drain(v_start..v_end);
    }

    // Find end of `generated:` block
    let Some(g_start) = fm_lines.iter().position(|l| l.starts_with("generated:")) else {
        bail!("cannot insert 'verified': 'generated' key not found in frontmatter");
    };
    let mut g_end = g_start + 1;
    while g_end < fm_lines.len()
        && (fm_lines[g_end].starts_with(' ') || fm_lines[g_end].starts_with('\t'))
    {
        g_end += 1;
    }

    if existing_stamps.is_empty() {
        fm_lines.insert(g_end, format!("verified: {new_entry}"));
    } else {
        let mut block = Vec::with_capacity(existing_stamps.len() + 2);
        block.push("verified:".to_owned());
        for s in existing_stamps {
            block.push(format!(
                "  - {{ by: \"{}\", at: \"{}\" }}",
                escape_dq(&s.by.value),
                escape_dq(&s.at.value)
            ));
        }
        block.push(format!("  - {new_entry}"));
        for (offset, line) in block.into_iter().enumerate() {
            fm_lines.insert(g_end + offset, line);
        }
    }

    let mut out = String::new();
    out.push_str("---\n");
    for line in fm_lines {
        out.push_str(&line);
        out.push('\n');
    }
    out.push_str("---\n");
    if end_idx + 1 < lines.len() {
        out.push_str(&lines[end_idx + 1..].join("\n"));
        out.push('\n');
    }
    Ok(out)
}

fn escape_dq(s: &str) -> String {
    s.replace('\\', "\\\\").replace('"', "\\\"")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_canonical_okf_frontmatter_and_stamps_cleanly() {
        let doc = "\
---
type: Business Rule
title: \"BR-DEMO-001 Sample rule\"
description: \"Every sample item must carry a positive value.\"
tags: [alpha, behavioral, value]
status: draft
generated: { by: \"agent/test\", at: \"2026-12-10T10:00:00Z\" }
x-spec-id: BR-DEMO-001
---

# Statement

Every sample item must carry a positive value.
";
        let parsed = parse_document(doc).expect("valid doc");
        assert_eq!(parsed.get_scalar("type").unwrap().value, "Business Rule");
        assert_eq!(
            parsed.get_scalar("title").unwrap().style,
            ScalarStyle::DoubleQuoted
        );
        assert_eq!(parsed.get_list("tags").unwrap().len(), 3);
        assert_eq!(parsed.get_stamps("generated").unwrap().len(), 1);

        let stamped =
            apply_stamp(doc, "process:specctl", "2026-12-10T10:05:00Z", None).expect("stamp");
        let reparsed = parse_document(&stamped).expect("reparsed");
        assert_eq!(reparsed.get_stamps("verified").unwrap().len(), 1);
        assert_eq!(reparsed.get_scalar("status").unwrap().value, "draft");
        assert_eq!(
            reparsed.get_scalar("x-spec-id").unwrap().value,
            "BR-DEMO-001"
        );

        let human = apply_stamp(
            &stamped,
            "human:reviewer",
            "2026-12-10T10:10:00Z",
            Some("stable"),
        )
        .expect("human stamp");
        let reparsed2 = parse_document(&human).expect("reparsed2");
        assert_eq!(reparsed2.get_stamps("verified").unwrap().len(), 2);
        assert_eq!(reparsed2.get_scalar("status").unwrap().value, "stable");

        // Replacing same process actor keeps human stamp and drops prior process entries
        let restamped = apply_stamp_with_options(
            &human,
            "process:specctl",
            "2026-12-10T10:20:00Z",
            None,
            true,
        )
        .expect("restamp replace");
        let reparsed3 = parse_document(&restamped).expect("reparsed3");
        let stamps3 = reparsed3.get_stamps("verified").unwrap();
        assert_eq!(stamps3.len(), 2);
        assert_eq!(stamps3[0].by.value, "human:reviewer");
        assert_eq!(stamps3[0].at.value, "2026-12-10T10:10:00Z");
        assert_eq!(stamps3[1].by.value, "process:specctl");
        assert_eq!(stamps3[1].at.value, "2026-12-10T10:20:00Z");

        // Replacing when only the same actor exists collapses back to single mapping
        let single_replaced = apply_stamp_with_options(
            &stamped,
            "process:specctl",
            "2026-12-10T10:25:00Z",
            None,
            true,
        )
        .expect("single replace");
        let reparsed4 = parse_document(&single_replaced).expect("reparsed4");
        let stamps4 = reparsed4.get_stamps("verified").unwrap();
        assert_eq!(stamps4.len(), 1);
        assert_eq!(stamps4[0].by.value, "process:specctl");
        assert_eq!(stamps4[0].at.value, "2026-12-10T10:25:00Z");
    }
}
