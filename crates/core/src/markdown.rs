//! The Markdown that agents write (ADR-0083), by CommonMark and GitHub's tables: blocks, each with its styled runs. What is no
//! Markdown is shown as it is, never hidden. The app draws the blocks with Compose and `saarthi tui` with ratatui; the rules
//! are one, and so is how wide a table's columns are.

use pulldown_cmark::{Alignment, CodeBlockKind, Event, Options, Parser, Tag, TagEnd};
use unicode_width::UnicodeWidthStr;

#[derive(Debug, Clone, Copy, PartialEq, uniffi::Enum)]
pub enum BlockKind {
    Paragraph,
    Heading,
    ListItem,
    Code,
    Quote,
    Table,
    /// A line across.
    Rule,
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct Block {
    pub kind: BlockKind,
    /// A heading's level (1 to 6); of all others how many lists it lies in, a list's first items in none.
    pub level: u32,
    /// A list item's marker: "•", its number and a dot, or a box.
    pub marker: String,
    /// Code, as it is; of others none.
    pub text: String,
    /// The language that code says it is in, for `code_runs`; empty when it says none.
    pub lang: String,
    pub spans: Vec<Span>,
    /// Code that is a picture of letters, a table or a diagram: it is nothing any more once its lines are broken.
    pub drawn: bool,
    pub table: Option<Table>,
}

#[derive(Debug, Clone, Default, PartialEq, uniffi::Record)]
pub struct Table {
    /// Which columns stand at the right, as numbers do.
    pub right: Vec<bool>,
    pub head: Vec<TableCell>,
    /// Each with as many cells as the head.
    pub rows: Vec<TableRow>,
}

#[derive(Debug, Clone, Default, PartialEq, uniffi::Record)]
pub struct TableRow {
    pub cells: Vec<TableCell>,
}

#[derive(Debug, Clone, Default, PartialEq, uniffi::Record)]
pub struct TableCell {
    pub spans: Vec<Span>,
}

/// A run of text with one style.
#[derive(Debug, Clone, Default, PartialEq, uniffi::Record)]
pub struct Span {
    pub text: String,
    pub bold: bool,
    pub italic: bool,
    pub code: bool,
    pub struck: bool,
    /// A link's address; `text` is what it says.
    pub link: Option<String>,
}

impl TableCell {
    fn text(&self) -> String {
        self.spans.iter().map(|s| s.text.as_str()).collect()
    }
}

/// The styles that are open.
#[derive(Default)]
struct Style {
    bold: u32,
    italic: u32,
    struck: u32,
    link: Option<String>,
}

impl Style {
    fn turn(&mut self, tag: TagEnd, by: i32) {
        let one = match tag {
            TagEnd::Strong => &mut self.bold,
            TagEnd::Emphasis => &mut self.italic,
            TagEnd::Strikethrough => &mut self.struck,
            _ => return,
        };
        *one = one.saturating_add_signed(by);
    }

    fn say(&self, spans: &mut Vec<Span>, text: &str, code: bool) {
        let (bold, italic, struck) = (self.bold > 0, self.italic > 0, self.struck > 0);
        let new = Span { text: text.into(), bold, italic, code, struck, link: self.link.clone() };
        match spans.last_mut() {
            Some(last)
                if !code
                    && Span { text: String::new(), ..last.clone() } == Span { text: String::new(), ..new.clone() } =>
            {
                last.text.push_str(text)
            }
            _ => spans.push(new),
        }
    }
}

/// `text`'s blocks, in order.
#[uniffi::export]
pub fn markdown_blocks(text: String) -> Vec<Block> {
    let text = apart(&text);
    let options = Options::ENABLE_TABLES | Options::ENABLE_STRIKETHROUGH | Options::ENABLE_TASKLISTS;
    let mut out: Vec<Block> = Vec::new();
    let mut style = Style::default();
    // The number of each open list's next item; none for one of bullets.
    let mut lists: Vec<Option<u64>> = Vec::new();
    let mut quotes = 0;
    let mut now: Option<Block> = None;
    let plain = |kind, level: usize| Block {
        kind,
        level: level as u32,
        marker: String::new(),
        text: String::new(),
        lang: String::new(),
        spans: Vec::new(),
        drawn: false,
        table: None,
    };
    let end = |out: &mut Vec<Block>, now: &mut Option<Block>| {
        let Some(mut b) = now.take() else { return };
        if b.kind == BlockKind::Code {
            b.text.truncate(b.text.trim_end().len());
            b.drawn = is_drawn(&b.text);
        }
        let says = !b.spans.is_empty() || !b.text.is_empty() || !b.marker.is_empty() || b.table.is_some();
        if says || b.kind == BlockKind::Rule {
            out.push(b);
        }
    };
    for event in Parser::new_ext(&text, options) {
        let words = if quotes > 0 { BlockKind::Quote } else { BlockKind::Paragraph };
        match event {
            Event::Start(Tag::Paragraph) => {
                // A list item's first is the item itself.
                if now.as_ref().is_none_or(|b| !b.spans.is_empty()) {
                    end(&mut out, &mut now);
                    now = Some(plain(words, lists.len()));
                }
            }
            Event::Start(Tag::Heading { level, .. }) => {
                end(&mut out, &mut now);
                now = Some(plain(BlockKind::Heading, level as usize));
            }
            Event::Start(Tag::CodeBlock(kind)) => {
                end(&mut out, &mut now);
                let lang = if let CodeBlockKind::Fenced(lang) = kind { lang.into() } else { String::new() };
                now = Some(Block { lang, ..plain(BlockKind::Code, lists.len()) });
            }
            Event::Start(Tag::HtmlBlock) => {
                end(&mut out, &mut now);
                now = Some(plain(words, lists.len()));
            }
            Event::Start(Tag::BlockQuote(_)) => {
                end(&mut out, &mut now);
                quotes += 1;
            }
            Event::Start(Tag::List(first)) => {
                end(&mut out, &mut now);
                lists.push(first);
            }
            Event::Start(Tag::Item) => {
                end(&mut out, &mut now);
                let marker = match lists.last_mut() {
                    Some(Some(n)) => {
                        *n += 1;
                        format!("{}.", *n - 1)
                    }
                    _ => "•".into(),
                };
                now = Some(Block { marker, ..plain(BlockKind::ListItem, lists.len().saturating_sub(1)) });
            }
            Event::TaskListMarker(done) => {
                if let Some(b) = &mut now {
                    b.marker = if done { "☑" } else { "☐" }.into();
                }
            }
            Event::Start(Tag::Table(align)) => {
                end(&mut out, &mut now);
                let right = align.iter().map(|a| *a == Alignment::Right).collect();
                now = Some(Block {
                    table: Some(Table { right, ..Default::default() }),
                    ..plain(BlockKind::Table, lists.len())
                });
            }
            Event::Start(Tag::TableRow) => {
                if let Some(t) = now.as_mut().and_then(|b| b.table.as_mut()) {
                    t.rows.push(TableRow::default());
                }
            }
            Event::End(TagEnd::TableCell) => {
                let Some(b) = &mut now else { continue };
                let cell = TableCell { spans: std::mem::take(&mut b.spans) };
                if let Some(t) = &mut b.table {
                    t.rows.last_mut().map_or(&mut t.head, |r| &mut r.cells).push(cell);
                }
            }
            Event::Start(Tag::Link { dest_url, .. } | Tag::Image { dest_url, .. }) => {
                style.link = Some(dest_url.into())
            }
            Event::End(TagEnd::Link | TagEnd::Image) => style.link = None,
            Event::Start(tag @ (Tag::Strong | Tag::Emphasis | Tag::Strikethrough)) => style.turn(tag.to_end(), 1),
            Event::End(tag @ (TagEnd::Strong | TagEnd::Emphasis | TagEnd::Strikethrough)) => style.turn(tag, -1),
            Event::End(TagEnd::BlockQuote(_)) => {
                end(&mut out, &mut now);
                quotes -= 1;
            }
            Event::End(TagEnd::List(_)) => {
                end(&mut out, &mut now);
                lists.pop();
            }
            Event::End(
                TagEnd::Paragraph
                | TagEnd::Heading(_)
                | TagEnd::CodeBlock
                | TagEnd::HtmlBlock
                | TagEnd::Table
                | TagEnd::Item,
            ) => end(&mut out, &mut now),
            Event::Rule => {
                end(&mut out, &mut now);
                out.push(plain(BlockKind::Rule, 0));
            }
            // A line break inside a paragraph stays one, as the terminal shows it.
            Event::SoftBreak
            | Event::HardBreak
            | Event::Text(_)
            | Event::Code(_)
            | Event::Html(_)
            | Event::InlineHtml(_) => {
                let b = now.get_or_insert_with(|| plain(words, lists.len()));
                let (said, code) = match &event {
                    Event::Code(t) => (t.as_ref(), true),
                    Event::Text(t) | Event::Html(t) | Event::InlineHtml(t) => (t.as_ref(), false),
                    _ => ("\n", false),
                };
                match b.kind {
                    BlockKind::Code => b.text.push_str(said),
                    _ => style.say(&mut b.spans, said, code),
                }
            }
            _ => {}
        }
    }
    end(&mut out, &mut now);
    out
}

/// Whether a line is one of a picture's: lines and corners, by their own signs or by `+--`, `|`.
fn is_line(line: &str) -> bool {
    line.contains(|c| matches!(c, '\u{2500}'..='\u{259f}')) || line.trim_start().starts_with("+-")
}

/// Whether code is a picture of letters.
fn is_drawn(code: &str) -> bool {
    let framed = |l: &str| l.trim().len() > 1 && l.trim().starts_with('|') && l.trim().ends_with('|');
    code.lines().any(is_line) || code.lines().filter(|l| framed(l)).count() > 1
}

/// `text` with what agents write and Markdown would read otherwise set apart: a picture that nobody put into a fence gets
/// one, and a table an empty line before it and after its last row.
fn apart(text: &str) -> String {
    let lines: Vec<&str> = text.lines().collect();
    // What a line in a quote or a list begins with, for one that is put before it.
    let lead = |l: &str| l[..l.len() - l.trim_start_matches([' ', '>']).len()].to_string();
    let rule = |l: &str| {
        let l = l.trim_start_matches([' ', '>']).trim_end();
        l.contains('-') && l.contains('|') && l.chars().all(|c| matches!(c, '|' | '-' | ':' | ' '))
    };
    let mut out: Vec<String> = Vec::with_capacity(lines.len());
    let (mut fence, mut table, mut i) = (None::<(char, usize)>, false, 0);
    while i < lines.len() {
        let line = lines[i];
        let bare = line.trim_start_matches([' ', '>']);
        let sign = bare.chars().next().filter(|c| matches!(c, '`' | '~'));
        let run = sign.map_or(0, |s| bare.chars().take_while(|c| *c == s).count());
        if let Some((s, n)) = fence {
            if sign == Some(s) && run >= n && bare.trim_end().len() == run {
                fence = None;
            }
        } else if let Some(s) = sign.filter(|_| run > 2) {
            fence = Some((s, run));
        } else if is_line(line) || (bare.starts_with('|') && lines.get(i + 1).is_some_and(|l| is_line(l))) {
            let until = lines[i..].iter().take_while(|l| is_line(l) || l.trim_start().starts_with('|')).count();
            if until > 1 {
                // A tree's first line is its root's name, which has no stroke of its own.
                let root = bare.starts_with(['├', '└'])
                    && out.last().is_some_and(|l| {
                        let n = l.split_whitespace().count();
                        (1..=2).contains(&n) && !l.ends_with([':', '.', ',', '`'])
                    });
                let root = if root { out.pop() } else { None };
                out.push("````".into());
                out.extend(root);
                out.extend(lines[i..i + until].iter().map(|l| l.to_string()));
                out.push("````".into());
                i += until;
                continue;
            }
        } else if table {
            if !line.contains('|') {
                table = false;
                out.push(lead(line));
            }
        } else if line.contains('|') && lines.get(i + 1).is_some_and(|l| rule(l)) {
            table = true;
            out.push(lead(line));
        }
        out.push(line.into());
        i += 1;
    }
    out.join("\n")
}

/// The least that a column of words is read in.
const WORDS: usize = 14;

/// How wide each column of a table is, in cells of a letter each, in `room` of them with `gap` between two: as wide as
/// what is in it, or its words go on under each other. None where that would leave columns of a few letters: there each row
/// is better read by itself, a line for each column.
#[uniffi::export]
pub fn table_columns(table: Table, room: u32, gap: u32) -> Option<Vec<u32>> {
    let all = || std::iter::once(&table.head).chain(table.rows.iter().map(|r| &r.cells));
    let of = |n: usize| all().filter_map(move |r| r.get(n)).map(TableCell::text);
    let widest = |n: usize| of(n).flat_map(|t| t.lines().map(|l| l.width()).max()).max().unwrap_or(0).max(1);
    let word = |n: usize| of(n).flat_map(|t| t.split_whitespace().map(|w| w.width()).max()).max().unwrap_or(0).max(1);
    let full: Vec<usize> = (0..table.head.len()).map(widest).collect();
    let least: Vec<usize> = (0..full.len()).map(|n| full[n].min(word(n).clamp(WORDS, WORDS + 4))).collect();
    let room = (room as usize).checked_sub(gap as usize * full.len().saturating_sub(1))?;
    let (needs, wants): (usize, usize) = (least.iter().sum(), full.iter().sum());
    let of_each = |n: usize| match wants <= room {
        true => full[n],
        false => least[n] + (full[n] - least[n]) * (room - needs) / (wants - needs),
    };
    (wants <= room || needs <= room).then(|| (0..full.len()).map(|n| of_each(n) as u32).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn said(spans: &[Span]) -> String {
        spans.iter().map(|s| s.text.as_str()).collect()
    }

    fn kinds(text: &str) -> Vec<(BlockKind, u32, String, String)> {
        let blocks = markdown_blocks(text.into()).into_iter();
        blocks.map(|b| (b.kind, b.level, b.marker, if b.spans.is_empty() { b.text } else { said(&b.spans) })).collect()
    }

    fn table(text: &str) -> (Vec<String>, Vec<Vec<String>>, Vec<bool>) {
        let t = markdown_blocks(text.into()).into_iter().find_map(|b| b.table).expect("a table");
        let row = |cells: &[TableCell]| cells.iter().map(|c| said(&c.spans)).collect::<Vec<_>>();
        (row(&t.head), t.rows.iter().map(|r| row(&r.cells)).collect(), t.right)
    }

    #[test]
    fn blocks_as_they_are_written() {
        use BlockKind::*;
        let text = "# Title\nSome text\nwith a break\n\n- one\n  - two\n\n    under two\n3. three\n4. four\n\n> quoted\n\n---\n```rust\nfn x() {}\n```\nafter";
        let is = [
            (Heading, 1, "", "Title"),
            (Paragraph, 0, "", "Some text\nwith a break"),
            (ListItem, 0, "•", "one"),
            (ListItem, 1, "•", "two"),
            (Paragraph, 2, "", "under two"),
            (ListItem, 0, "3.", "three"),
            (ListItem, 0, "4.", "four"),
            (Quote, 0, "", "quoted"),
            (Rule, 0, "", ""),
            (Code, 0, "", "fn x() {}"),
            (Paragraph, 0, "", "after"),
        ];
        assert_eq!(kinds(text), is.map(|(k, l, m, t)| (k, l, m.to_string(), t.to_string())));
        // a fence closes on a bare ``` only; a stray closing fence leaves nothing
        assert_eq!(kinds("```\n```md\n```\n```"), vec![(Code, 0, "".into(), "```md".into())]);
        assert_eq!(markdown_blocks("```rust\nfn x() {}\n```".into())[0].lang, "rust");
        // One that is written still, and what is no Markdown.
        assert_eq!(kinds("```sh\nls"), vec![(Code, 0, "".into(), "ls".into())]);
        assert_eq!(kinds("a <b>bold</b> & <T>\n\n<div>\nx\n</div>")[0].3, "a <b>bold</b> & <T>");
        assert_eq!(kinds("<div>\nx\n</div>")[0].3.trim_end(), "<div>\nx\n</div>");
        assert_eq!(kinds("- [ ] do\n- [x] done").iter().map(|b| b.2.as_str()).collect::<Vec<_>>(), ["☐", "☑"]);
        assert_eq!(kinds(""), []);
    }

    #[test]
    fn a_table_is_one_wherever_an_agent_puts_it() {
        let (head, rows, right) = table("| a | `b\\|c` |\n|:--|--:|\n| **1** | 2 |\n| 3 |");
        assert_eq!((head, right), (vec!["a".into(), "b|c".into()], vec![false, true]));
        assert_eq!(rows[0], ["1", "2"]);
        assert_eq!(rows[1], ["3", ""], "a cell that is missing is an empty one");
        // Right under a line of words, with words right under it, without the outer strokes, in a list and in a quote.
        for (text, after) in [
            ("So:\n| a | b |\n|---|---|\n| 1 | 2 |\nafter", "after"),
            ("a | b\n--|--\n1 | 2\n\nafter", "after"),
            ("- x\n\n  | a | b |\n  |---|---|\n  | 1 | 2 |\n\nafter", "after"),
            ("> | a | b |\n> |---|---|\n> | 1 | 2 |\n> after", "after"),
        ] {
            let (head, rows, _) = table(text);
            assert_eq!((head.join(","), rows), ("a,b".to_string(), vec![vec!["1".to_string(), "2".into()]]), "{text}");
            assert_eq!(kinds(text).last().unwrap().3, after, "{text}");
        }
        // Not yet one, as it is written, and none in a fence.
        assert_eq!(kinds("| a | b |")[0].0, BlockKind::Paragraph);
        assert_eq!(kinds("```\n| a | b |\n|---|---|\n```").len(), 1);
    }

    #[test]
    fn a_picture_of_letters_keeps_its_lines() {
        let boxed = "┌───┬───┐\n│ a │ b │\n└───┴───┘";
        let plus = "+---+---+\n| a | b |\n+---+---+";
        for picture in [boxed, plus] {
            for text in [picture.to_string(), format!("```\n{picture}\n```"), format!("So:\n{picture}\nafter")] {
                let b = markdown_blocks(text.clone()).into_iter().find(|b| b.kind == BlockKind::Code).expect(&text);
                assert_eq!((b.text.as_str(), b.drawn), (picture, true), "{text}");
            }
        }
        let tree = "quill/\n├── a.rs\n└── b.rs";
        assert_eq!(kinds(tree), [(BlockKind::Code, 0, String::new(), tree.into())]);
        assert_eq!(kinds(&format!("It has:\n{}", &tree[7..]))[0].0, BlockKind::Paragraph);
        let code = |text: &str| markdown_blocks(format!("```\n{text}\n```")).remove(0).drawn;
        assert!(code("| a | b |\n|---|---|") && code("src\n├── a.rs\n└── b.rs"));
        assert!(!code("let x = a | b;\nlet y = |z| z + 1;") && !code("a - b"));
    }

    #[test]
    fn inline_styles_nest_and_links_keep_their_address() {
        let of = |text: &str| markdown_blocks(text.into()).remove(0).spans;
        let s = of("a `code` and **bold `x`** *it* ~~no~~ [docs](https://e.org) end");
        let plain = |text: &str| Span { text: text.into(), ..Default::default() };
        let is = [
            plain("a "),
            Span { code: true, ..plain("code") },
            plain(" and "),
            Span { bold: true, ..plain("bold ") },
            Span { bold: true, code: true, ..plain("x") },
            plain(" "),
            Span { italic: true, ..plain("it") },
            plain(" "),
            Span { struck: true, ..plain("no") },
            plain(" "),
            Span { link: Some("https://e.org".into()), ..plain("docs") },
            plain(" end"),
        ];
        assert_eq!(s, is);
        // what is not Markdown stays as it is
        for text in ["2 * 3 * 4", "my_long_name and other_long_name", "~5 min, ~6 GB", "a ** b", "x < y && z"] {
            assert_eq!(of(text), [plain(text)]);
        }
    }

    #[test]
    fn a_tables_columns_have_their_words_or_give_way_to_rows() {
        let t = |text: &str| markdown_blocks(text.into()).into_iter().find_map(|b| b.table).unwrap();
        let small = t("| name | size |\n|--|--:|\n| a.rs | 12 |");
        assert_eq!(table_columns(small.clone(), 40, 2), Some(vec![4, 4]));
        assert_eq!(table_columns(small, 9, 2), None);
        let words = "x".repeat(8) + " " + &"word ".repeat(12);
        let long = t(&format!("| file | what it does |\n|--|--|\n| src/a.rs | {words} |"));
        let fits = table_columns(long.clone(), 40, 2).unwrap();
        assert_eq!((fits[0], fits.iter().sum::<u32>() + 2 <= 40, fits[1] >= 14), (8, true, true));
        let many = t(&format!("| a | b | c | d |\n|--|--|--|--|\n| {words} | {words} | {words} | {words} |"));
        assert_eq!(table_columns(many.clone(), 40, 2), None, "four columns of words are no table on a phone");
        assert!(table_columns(many, 100, 2).unwrap().iter().sum::<u32>() + 6 <= 100);
    }
}
