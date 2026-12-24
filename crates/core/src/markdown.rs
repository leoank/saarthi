//! Enough Markdown for what Claude writes (ADR-0083): headings, bullet and numbered lists,
//! fenced code, tables and quotes as blocks; code, bold, italic and links inline. Anything
//! else is shown as it is, never hidden. The app draws the blocks with Compose and
//! `saarthi tui` with ratatui; the rules are one.

use std::sync::LazyLock;

use regex::Regex;

#[derive(Debug, Clone, Copy, PartialEq, uniffi::Enum)]
pub enum BlockKind {
    Paragraph,
    Heading,
    ListItem,
    /// Fenced code, and a table as its rows (its separator line left out).
    Code,
    Quote,
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct Block {
    pub kind: BlockKind,
    /// A heading's level (1 to 6), a list item's depth (0 at the margin).
    pub level: u32,
    /// A list item's marker: "•", or its number and a dot.
    pub marker: String,
    /// Inline Markdown, except for code: as it is.
    pub text: String,
}

/// A run of text with one style.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct Span {
    pub text: String,
    pub bold: bool,
    pub italic: bool,
    pub code: bool,
    /// A link's address; `text` is what it says.
    pub link: Option<String>,
}

static BULLET: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^(\s*)[-*+] (.*)$").unwrap());
static NUMBERED: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^(\s*)(\d+)[.)] (.*)$").unwrap());
static HEADING: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^(#{1,6}) +(.*)$").unwrap());
static TABLE_RULE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^\|[\s:|-]+\|$").unwrap());
static INLINE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(`[^`]+`)|(\*\*.+?\*\*)|(\*[^*\s][^*]*\*)|(_[^_\s][^_]*_)|(\[[^\]]+\]\([^)]+\))").unwrap()
});

fn block(kind: BlockKind, level: usize, marker: &str, text: &str) -> Block {
    Block { kind, level: level as u32, marker: marker.into(), text: text.into() }
}

/// `text`'s blocks, in order.
#[uniffi::export]
pub fn markdown_blocks(text: String) -> Vec<Block> {
    let mut out = Vec::new();
    let lines: Vec<&str> = text.lines().collect();
    let mut para = String::new();
    let flush = |out: &mut Vec<Block>, para: &mut String| {
        if !para.is_empty() {
            out.push(block(BlockKind::Paragraph, 0, "", para.trim()));
            para.clear();
        }
    };
    let mut i = 0;
    while i < lines.len() {
        let line = lines[i];
        if line.trim_start().starts_with("```") {
            // A fence closes on a bare ``` only, so a fenced sample inside a fence stays in
            // it; an empty block (a stray closing fence) is dropped.
            flush(&mut out, &mut para);
            let mut code = String::new();
            i += 1;
            while i < lines.len() && lines[i].trim() != "```" {
                code.push_str(lines[i]);
                code.push('\n');
                i += 1;
            }
            let body = code.trim_end();
            if !body.is_empty() {
                out.push(block(BlockKind::Code, 0, "", body));
            }
        } else if line.starts_with('|') && line.trim_end().ends_with('|') {
            flush(&mut out, &mut para);
            let mut rows = String::new();
            while i < lines.len() && lines[i].starts_with('|') {
                if !TABLE_RULE.is_match(lines[i]) {
                    rows.push_str(lines[i]);
                    rows.push('\n');
                }
                i += 1;
            }
            out.push(block(BlockKind::Code, 0, "", rows.trim_end()));
            continue;
        } else if let Some(m) = HEADING.captures(line) {
            flush(&mut out, &mut para);
            out.push(block(BlockKind::Heading, m[1].len(), "", &m[2]));
        } else if let Some(m) = BULLET.captures(line) {
            flush(&mut out, &mut para);
            out.push(block(BlockKind::ListItem, m[1].len() / 2, "•", &m[2]));
        } else if let Some(m) = NUMBERED.captures(line) {
            flush(&mut out, &mut para);
            out.push(block(BlockKind::ListItem, m[1].len() / 2, &format!("{}.", &m[2]), &m[3]));
        } else if line.starts_with("> ") || line == ">" {
            flush(&mut out, &mut para);
            out.push(block(BlockKind::Quote, 0, "", line.trim_start_matches('>').trim()));
        } else if line.trim().is_empty() {
            flush(&mut out, &mut para);
        } else {
            // A line break inside a paragraph stays one, as the terminal shows it.
            if !para.is_empty() {
                para.push('\n');
            }
            para.push_str(line.trim());
        }
        i += 1;
    }
    flush(&mut out, &mut para);
    out
}

/// A block's inline Markdown as styled runs. Bold and italic may wrap code or a link, so
/// their insides go through the same rules.
#[uniffi::export]
pub fn markdown_spans(text: String) -> Vec<Span> {
    let mut out = Vec::new();
    spans(&text, false, false, &mut out);
    out
}

fn spans(text: &str, bold: bool, italic: bool, out: &mut Vec<Span>) {
    let plain = |out: &mut Vec<Span>, t: &str| {
        if !t.is_empty() {
            out.push(Span { text: t.into(), bold, italic, code: false, link: None });
        }
    };
    let mut last = 0;
    for m in INLINE.find_iter(text) {
        plain(out, &text[last..m.start()]);
        let t = m.as_str();
        if t.starts_with('`') {
            out.push(Span { text: t.trim_matches('`').into(), bold, italic, code: true, link: None });
        } else if let Some(inner) = t.strip_prefix("**").and_then(|t| t.strip_suffix("**")) {
            spans(inner, true, italic, out);
        } else if t.starts_with('*') || t.starts_with('_') {
            spans(&t[1..t.len() - 1], bold, true, out);
        } else {
            let close = t.find(']').unwrap_or(t.len());
            let url = t.get(close + 2..t.len() - 1).map(String::from);
            out.push(Span { text: t[1..close].into(), bold, italic, code: false, link: url });
        }
        last = m.end();
    }
    plain(out, &text[last..]);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn kinds(text: &str) -> Vec<(BlockKind, u32, String, String)> {
        markdown_blocks(text.into()).into_iter().map(|b| (b.kind, b.level, b.marker, b.text)).collect()
    }

    #[test]
    fn blocks_as_the_app_drew_them() {
        use BlockKind::*;
        let text = "# Title\nSome text\nwith a break\n\n- one\n  - two\n3. three\n> quoted\n\n```rust\nfn x() {}\n```\n| a | b |\n|---|---|\n| 1 | 2 |\nafter";
        assert_eq!(
            kinds(text),
            vec![
                (Heading, 1, "".into(), "Title".into()),
                (Paragraph, 0, "".into(), "Some text\nwith a break".into()),
                (ListItem, 0, "•".into(), "one".into()),
                (ListItem, 1, "•".into(), "two".into()),
                (ListItem, 0, "3.".into(), "three".into()),
                (Quote, 0, "".into(), "quoted".into()),
                (Code, 0, "".into(), "fn x() {}".into()),
                (Code, 0, "".into(), "| a | b |\n| 1 | 2 |".into()),
                (Paragraph, 0, "".into(), "after".into()),
            ]
        );
        // a fence closes on a bare ``` only; a stray closing fence leaves nothing
        assert_eq!(kinds("```\n```md\n```\n```"), vec![(Code, 0, "".into(), "```md".into())]);
    }

    #[test]
    fn inline_styles_nest_and_links_keep_their_address() {
        let s = markdown_spans("a `code` and **bold `x`** *it* [docs](https://e.org) end".into());
        let shape: Vec<(&str, bool, bool, bool, Option<&str>)> =
            s.iter().map(|s| (s.text.as_str(), s.bold, s.italic, s.code, s.link.as_deref())).collect();
        assert_eq!(
            shape,
            vec![
                ("a ", false, false, false, None),
                ("code", false, false, true, None),
                (" and ", false, false, false, None),
                ("bold ", true, false, false, None),
                ("x", true, false, true, None),
                (" ", false, false, false, None),
                ("it", false, true, false, None),
                (" ", false, false, false, None),
                ("docs", false, false, false, Some("https://e.org")),
                (" end", false, false, false, None),
            ]
        );
        // what is not Markdown stays as it is
        assert_eq!(markdown_spans("2 * 3 * 4".into())[0].text, "2 * 3 * 4");
    }
}
