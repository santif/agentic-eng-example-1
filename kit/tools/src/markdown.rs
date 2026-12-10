use std::collections::BTreeMap;

use regex::Regex;

#[derive(Debug, Clone)]
pub struct Heading {
    pub level: usize,
    pub text: String,
    pub anchor: String,
    pub line: usize,
}

#[derive(Debug, Clone)]
pub struct Link {
    pub label: String,
    pub target: String,
    pub line: usize,
}

#[derive(Debug, Clone)]
pub struct Section {
    pub level: usize,
    pub title: String,
    pub anchor: String,
    pub content: String,
    pub line: usize,
}

/// Converts a Markdown heading into a GitHub-style slug anchor.
pub fn slugify_heading(raw: &str) -> String {
    let cleaned = strip_inline_markdown(raw);
    let mut slug = String::new();
    for ch in cleaned.to_lowercase().chars() {
        if ch.is_alphanumeric() || ch == '-' || ch == '_' {
            slug.push(ch);
        } else if ch.is_whitespace() {
            slug.push('-');
        }
    }
    slug
}

fn strip_inline_markdown(s: &str) -> String {
    // Strip markdown links `[label](url)` -> `label` and backticks/emphasis
    let link_re = Regex::new(r"\[([^\]]+)\]\([^)]+\)").expect("valid regex");
    let without_links = link_re.replace_all(s, "$1");
    without_links.replace(['`', '*', '~'], "").trim().to_owned()
}

pub fn extract_headings(body: &str, start_line: usize) -> Vec<Heading> {
    let mut headings = Vec::new();
    let mut in_fence = false;
    let mut fence_char = '`';

    for (idx, line) in body.lines().enumerate() {
        let trimmed = line.trim_start();
        if let Some(fc) = fence_marker(trimmed) {
            if !in_fence {
                in_fence = true;
                fence_char = fc;
            } else if fc == fence_char {
                in_fence = false;
            }
            continue;
        }
        if in_fence {
            continue;
        }
        let hashes = trimmed.bytes().take_while(|b| *b == b'#').count();
        if (1..=6).contains(&hashes) {
            let after = &trimmed[hashes..];
            if after.starts_with(' ') || after.starts_with('\t') {
                let text = after.trim().trim_end_matches('#').trim().to_owned();
                let anchor = slugify_heading(&text);
                headings.push(Heading {
                    level: hashes,
                    text,
                    anchor,
                    line: start_line + idx,
                });
            }
        }
    }
    headings
}

pub fn extract_sections(body: &str, start_line: usize) -> Vec<Section> {
    let mut sections: Vec<Section> = Vec::new();
    let mut in_fence = false;
    let mut fence_char = '`';

    for (idx, line) in body.lines().enumerate() {
        let trimmed = line.trim_start();
        if let Some(fc) = fence_marker(trimmed) {
            if !in_fence {
                in_fence = true;
                fence_char = fc;
            } else if fc == fence_char {
                in_fence = false;
            }
            if let Some(current) = sections.last_mut() {
                current.content.push_str(line);
                current.content.push('\n');
            }
            continue;
        }

        if !in_fence {
            let hashes = trimmed.bytes().take_while(|b| *b == b'#').count();
            if (1..=6).contains(&hashes) {
                let after = &trimmed[hashes..];
                if after.starts_with(' ') || after.starts_with('\t') {
                    let title = after.trim().trim_end_matches('#').trim().to_owned();
                    let anchor = slugify_heading(&title);
                    sections.push(Section {
                        level: hashes,
                        title,
                        anchor,
                        content: String::new(),
                        line: start_line + idx,
                    });
                    continue;
                }
            }
        }

        if let Some(current) = sections.last_mut() {
            current.content.push_str(line);
            current.content.push('\n');
        }
    }
    sections
}

/// Extracts Markdown links `[label](target)` outside fenced code blocks and inline code spans.
pub fn extract_links(body: &str, start_line: usize) -> Vec<Link> {
    let link_re = Regex::new(r"(!?)\[([^\]]*)\]\(([^)\s]+)(?:\s+[^)]*)?\)").expect("valid regex");
    let mut links = Vec::new();
    let mut in_fence = false;
    let mut fence_char = '`';

    for (idx, line) in body.lines().enumerate() {
        let trimmed = line.trim_start();
        if let Some(fc) = fence_marker(trimmed) {
            if !in_fence {
                in_fence = true;
                fence_char = fc;
            } else if fc == fence_char {
                in_fence = false;
            }
            continue;
        }
        if in_fence {
            continue;
        }

        let clean = strip_inline_code_spans(line);
        for cap in link_re.captures_iter(&clean) {
            if &cap[1] == "!" {
                continue; // skip image embeds
            }
            links.push(Link {
                label: cap[2].to_owned(),
                target: cap[3].to_owned(),
                line: start_line + idx,
            });
        }
    }
    links
}

pub fn duplicate_anchors(headings: &[Heading]) -> Vec<(String, Vec<usize>)> {
    let mut by_anchor: BTreeMap<String, Vec<usize>> = BTreeMap::new();
    for h in headings {
        by_anchor.entry(h.anchor.clone()).or_default().push(h.line);
    }
    by_anchor
        .into_iter()
        .filter(|(_, lines)| lines.len() > 1)
        .collect()
}

fn fence_marker(trimmed: &str) -> Option<char> {
    if trimmed.starts_with("```") {
        Some('`')
    } else if trimmed.starts_with("~~~") {
        Some('~')
    } else {
        None
    }
}

fn strip_inline_code_spans(line: &str) -> String {
    let mut out = String::with_capacity(line.len());
    let mut in_code = false;
    for ch in line.chars() {
        if ch == '`' {
            in_code = !in_code;
        } else if !in_code {
            out.push(ch);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ignores_code_blocks_and_inline_code_when_extracting_links_and_headings() {
        let md = "\
# Real Heading

See [Doc](other.md#section-1) and `[not a link](fake.md)`.

```markdown
# Not A Heading
[also ignored](nope.md)
```

## Section 1
";
        let headings = extract_headings(md, 1);
        assert_eq!(headings.len(), 2);
        assert_eq!(headings[0].anchor, "real-heading");
        assert_eq!(headings[1].anchor, "section-1");

        let links = extract_links(md, 1);
        assert_eq!(links.len(), 1);
        assert_eq!(links[0].target, "other.md#section-1");
    }
}
