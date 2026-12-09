//! Drawing a session open full screen (ADR-0083): its conversation as the app shows it, row by
//! row from the core's view, with the person's prompts, Claude's replies as Markdown, a tool
//! call on one line with its output folded to a count, a finished turn folded under its
//! header, and a row's whole output on Enter. Text is wrapped here, so each row's height is
//! known and the cursor's row is always in sight.

use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::{Color, Modifier, Style, Stylize};
use ratatui::text::{Line, Span};
use ratatui::widgets::Paragraph;
use saarthi_core::markdown::{BlockKind, markdown_blocks, markdown_spans};
use saarthi_core::opened::OpenedSession;
use saarthi_core::rows::{Row, RowKind, tool_verb};
use saarthi_core::{Item, Role};
use saarthi_proto::event::v1::{PendingRequest, Session};
use unicode_width::UnicodeWidthChar;

use super::state::Screen;
use super::view::{ACCENT, ago};

/// Lines of a tool's output or a diff shown when a row is opened whole, at most.
const WHOLE_LINES: usize = 400;

/// Words wrapped to `width` columns, each piece keeping its style; a word longer than a line
/// is cut. `first` and `rest` go before the first and the following lines.
fn wrap(pieces: &[(String, Style)], width: usize, first: Span<'static>, rest: Span<'static>) -> Vec<Line<'static>> {
    let indent = first.width().max(rest.width());
    let room = width.saturating_sub(indent).max(8);
    let mut lines = Vec::new();
    let mut line: Vec<Span<'static>> = Vec::new();
    let mut used = 0;
    let start = |line: &mut Vec<Span<'static>>, lines: &mut Vec<Line<'static>>, used: &mut usize| {
        let lead = if lines.is_empty() { first.clone() } else { rest.clone() };
        let mut l = vec![lead];
        l.append(line);
        lines.push(Line::from(l));
        *used = 0;
    };
    for (text, style) in pieces {
        for (k, part) in text.split('\n').enumerate() {
            if k > 0 {
                start(&mut line, &mut lines, &mut used);
            }
            // words with the space before them, so a line keeps its spacing
            let mut word = String::new();
            let flush = |word: &mut String, line: &mut Vec<Span<'static>>, lines: &mut Vec<Line<'static>>, used: &mut usize| {
                if word.is_empty() {
                    return;
                }
                let w: usize = word.chars().map(|c| c.width().unwrap_or(0)).sum();
                if *used + w > room && *used > 0 {
                    start(line, lines, used);
                    let trimmed = word.trim_start().to_string();
                    *word = trimmed;
                }
                let mut chunk = String::new();
                let mut cw = 0;
                for c in word.chars() {
                    let w = c.width().unwrap_or(0);
                    if *used + cw + w > room && *used + cw > 0 {
                        line.push(Span::styled(std::mem::take(&mut chunk), *style));
                        start(line, lines, used);
                        cw = 0;
                    }
                    chunk.push(c);
                    cw += w;
                }
                *used += cw;
                line.push(Span::styled(chunk, *style));
                word.clear();
            };
            for c in part.chars() {
                if c == ' ' && !word.is_empty() && !word.ends_with(' ') {
                    flush(&mut word, &mut line, &mut lines, &mut used);
                }
                word.push(c);
            }
            flush(&mut word, &mut line, &mut lines, &mut used);
        }
    }
    if !line.is_empty() || lines.is_empty() {
        start(&mut line, &mut lines, &mut used);
    }
    lines
}

fn plain(text: &str, style: Style, width: usize, lead: &str) -> Vec<Line<'static>> {
    let pad = " ".repeat(lead.chars().count());
    wrap(&[(text.to_string(), style)], width, Span::styled(lead.to_string(), style), Span::raw(pad))
}

/// Claude's Markdown, block by block.
fn markdown(text: &str, width: usize) -> Vec<Line<'static>> {
    let mut out = Vec::new();
    let mut was: Option<BlockKind> = None;
    for b in markdown_blocks(text.to_string()) {
        if was.is_some() && !(was == Some(BlockKind::ListItem) && b.kind == BlockKind::ListItem) {
            out.push(Line::from(""));
        }
        was = Some(b.kind);
        let spans = |t: &str, base: Style| -> Vec<(String, Style)> {
            markdown_spans(t.to_string())
                .into_iter()
                .map(|s| {
                    let mut st = base;
                    if s.bold {
                        st = st.add_modifier(Modifier::BOLD);
                    }
                    if s.italic {
                        st = st.add_modifier(Modifier::ITALIC);
                    }
                    if s.code {
                        st = st.fg(Color::Cyan);
                    }
                    if s.link.is_some() {
                        st = st.fg(ACCENT).add_modifier(Modifier::UNDERLINED);
                    }
                    (s.text, st)
                })
                .collect()
        };
        match b.kind {
            BlockKind::Paragraph => out.extend(wrap(&spans(&b.text, Style::new()), width, Span::raw(""), Span::raw(""))),
            BlockKind::Heading => out.extend(wrap(&spans(&b.text, Style::new().bold()), width, Span::raw(""), Span::raw(""))),
            BlockKind::ListItem => {
                let lead = format!("{}{} ", "  ".repeat(b.level as usize), b.marker);
                let pad = " ".repeat(lead.chars().count());
                out.extend(wrap(&spans(&b.text, Style::new()), width, Span::raw(lead).dim(), Span::raw(pad)));
            }
            BlockKind::Quote => out.extend(wrap(
                &spans(&b.text, Style::new().italic().dim()),
                width,
                Span::raw("▎ ").dim(),
                Span::raw("▎ ").dim(),
            )),
            BlockKind::Code => {
                for l in b.text.lines() {
                    out.extend(plain(l, Style::new().fg(Color::Cyan), width, "│ "));
                }
            }
        }
    }
    out
}

fn line_count(text: &str) -> usize {
    text.lines().count().max(1)
}

/// A diff as Claude Code computed it: `=== path` headers, `@@` hunks, `+` and `-` lines.
fn diff(text: &str, width: usize) -> Vec<Line<'static>> {
    text.lines()
        .take(WHOLE_LINES)
        .flat_map(|l| {
            let style = if l.starts_with("===") {
                Style::new().bold()
            } else if l.starts_with("@@") {
                Style::new().fg(Color::Cyan)
            } else if l.starts_with('+') {
                Style::new().fg(Color::Green)
            } else if l.starts_with('-') {
                Style::new().fg(Color::Red)
            } else {
                Style::new().dim()
            };
            plain(l, style, width, "    ")
        })
        .collect()
}

/// A result folded to one line: its count of lines, or an error's first line.
fn folded_result(r: &Item, width: usize) -> Vec<Line<'static>> {
    if r.error {
        let first = r.text.lines().next().unwrap_or("failed");
        plain(first, Style::new().fg(Color::Red), width, "  └ ")
    } else {
        let n = line_count(&r.text);
        let diff = r.diff.as_deref().map(|d| {
            let (add, del) = d.lines().fold((0, 0), |(a, m), l| {
                if l.starts_with('+') && !l.starts_with("+++") {
                    (a + 1, m)
                } else if l.starts_with('-') && !l.starts_with("---") {
                    (a, m + 1)
                } else {
                    (a, m)
                }
            });
            format!(" · +{add} −{del}")
        });
        plain(&format!("{n} line{}{}", if n == 1 { "" } else { "s" }, diff.unwrap_or_default()), Style::new().dim(), width, "  └ ")
    }
}

fn whole(text: &str, style: Style, width: usize) -> Vec<Line<'static>> {
    text.lines().take(WHOLE_LINES).flat_map(|l| plain(l, style, width, "    ")).collect()
}

/// A row's lines, without the gutter.
fn row_lines(r: &Row, open: bool, working: bool, cwd: &str, width: usize, now_ms: i64) -> Vec<Line<'static>> {
    let mut out = Vec::new();
    if let Some(ms) = r.caption_ms {
        out.push(Line::from(format!("── {} ──", ago(ms, now_ms))).dim().centered());
    }
    if r.kind == RowKind::Header {
        let s = r.summary.clone().unwrap_or_else(|| saarthi_core::rows::TurnSummary {
            finished: true,
            worked: String::new(),
            parts: Vec::new(),
            failed: 0,
        });
        let mut spans = vec![Span::raw(if r.open { "▾ " } else { "▸ " }).dim()];
        if working && !s.finished {
            spans.push(Span::raw("Working…").fg(ACCENT));
        } else {
            spans.push(Span::raw(format!("Worked for {}", s.worked)));
        }
        for p in &s.parts {
            spans.push(Span::raw(format!(" · {p}")).dim());
        }
        if s.failed > 0 {
            spans.push(Span::raw(format!(" · {} failed", s.failed)).fg(Color::Red));
        }
        out.push(Line::from(spans));
        return out;
    }
    let item = &r.item;
    match item.role {
        Role::User => {
            if r.caption_ms.is_none() {
                out.push(Line::from(""));
            }
            out.extend(wrap(&[(item.text.clone(), Style::new().bold())], width, Span::raw("❯ ").fg(ACCENT).bold(), Span::raw("  ")));
        }
        Role::Assistant => out.extend(markdown(&item.text, width)),
        Role::Thinking => {
            out.push(Line::from(vec![Span::raw("∴ Thinking").dim().italic()]));
            if open {
                out.extend(whole(&item.text, Style::new().dim().italic(), width));
            }
        }
        Role::Tool => {
            let verb = Span::styled(format!("{} ", tool_verb(item.tool.clone())), Style::new().fg(Color::Blue).bold());
            let pad = Span::raw(" ".repeat(verb.width()));
            let headline = match item.text.strip_prefix(&format!("{}/", cwd.trim_end_matches('/'))) {
                Some(rel) if !cwd.is_empty() => rel.to_string(),
                _ => item.text.clone(),
            };
            out.extend(wrap(&[(headline, Style::new())], width, verb, pad));
            if open {
                if let Some(d) = &item.detail {
                    out.extend(whole(d, Style::new().dim(), width));
                }
                if let Some(res) = &r.result {
                    if let Some(d) = &res.diff {
                        out.extend(diff(d, width));
                    }
                    out.extend(whole(&res.text, if res.error { Style::new().fg(Color::Red) } else { Style::new() }, width));
                }
            } else if let Some(res) = &r.result {
                out.extend(folded_result(res, width));
            }
        }
        Role::ToolResult => {
            if open {
                out.extend(whole(&item.text, Style::new(), width));
            } else {
                out.extend(folded_result(item, width));
            }
        }
        Role::Compaction => {
            out.push(Line::from("Compaction summary").dim().italic());
            if open {
                out.extend(markdown(&item.text, width.saturating_sub(2)));
            }
        }
        Role::System => out.extend(plain(&item.text, Style::new().dim(), width, "")),
        Role::Daemon => out.extend(plain(&item.text.to_uppercase(), Style::new().fg(Color::Red), width, "")),
        Role::Turn => out.push(Line::from(item.text.clone()).dim().right_aligned()),
    }
    out
}

/// The open session: its title line, its conversation and what was sent from here, and under
/// it what of it waits for the person and the prompts the node holds for it.
pub fn draw(f: &mut Frame, area: Rect, sc: &Screen, o: &OpenedSession, session: Option<&Session>, waiting: &[&PendingRequest], now_ms: i64) {
    let mut bar: Vec<Line<'static>> = waiting
        .iter()
        .map(|p| {
            Line::from(vec![
                Span::raw(" ! ").fg(Color::Yellow).bold(),
                Span::raw(super::state::summary(p)),
                Span::raw("  a answer/allow · d deny").dim(),
            ])
        })
        .collect();
    bar.extend(sc.queued.iter().enumerate().map(|(k, (_, text))| {
        let mut spans = vec![Span::raw(" ⏳ ").dim(), Span::raw(text.lines().next().unwrap_or_default().to_string()).dim()];
        if k == 0 {
            spans.push(Span::raw("  u send now · U drop").dim());
        }
        Line::from(spans)
    }));
    bar.truncate(4);
    let [title, body, under] = ratatui::layout::Layout::vertical([
        ratatui::layout::Constraint::Length(1),
        ratatui::layout::Constraint::Min(1),
        ratatui::layout::Constraint::Length(bar.len() as u16),
    ])
    .areas(area);
    f.render_widget(Paragraph::new(bar), under);
    let mut head = Vec::new();
    if let Some(s) = session {
        if !s.title.is_empty() {
            head.push(Span::raw(format!(" {} ", s.title)).bold());
        }
        head.push(Span::raw(format!(" {} ", s.cwd)).dim());
        if super::state::busy(s) {
            head.push(Span::raw(" working").fg(ACCENT));
        }
    } else {
        head.push(Span::raw(format!(" {} ", sc.session)).bold());
        head.push(Span::raw(" ended").dim());
    }
    let mut facts = Vec::new();
    if let Some(s) = session
        && !s.claude_token.is_empty()
    {
        facts.push(format!("account {}", s.claude_token));
    }
    if let Some((label, effort)) = &sc.model {
        facts.push(if effort.is_empty() { label.clone() } else { format!("{label} {effort}") });
    }
    if let Some((used, max)) = sc.context
        && max > 0
    {
        facts.push(format!("{}% context", used * 100 / max));
    }
    if sc.cost > 0.0 {
        facts.push(saarthi_core::conversation::dollars(sc.cost));
    }
    if !facts.is_empty() {
        head.push(Span::raw(format!(" {}", facts.join(" · "))).dim());
    }
    if o.older_loading() {
        head.push(Span::raw("  loading older lines…").fg(Color::Yellow));
    }
    f.render_widget(Paragraph::new(Line::from(head)), title);

    let view = o.view();
    let width = body.width.saturating_sub(2) as usize;
    let height = body.height as usize;
    let working = session.is_some_and(super::state::busy);
    let cwd = session.map(|s| s.cwd.clone()).unwrap_or_default();
    let lines_of = |r: &Row| -> Vec<Line<'static>> { row_lines(r, sc.expanded.contains(&r.key), working, &cwd, width, now_ms) };
    let mut out: Vec<Line<'static>> = Vec::new();
    if sc.rows == 0 {
        out.push(Line::from("Nothing here yet: the conversation appears as the session's transcript is written.").dim());
    } else {
        let cursor = sc.cursor.min(sc.rows - 1);
        // From the top row kept, or, following the end, as many rows above the cursor as fit.
        let mut top = sc.top.get().min(cursor);
        let heights = |from: usize, to: usize| -> usize {
            view.rows(from as u32, (to + 1 - from) as u32).iter().map(|r| lines_of(r).len()).sum()
        };
        while top < cursor && heights(top, cursor) > height {
            top += 1;
        }
        if sc.follow {
            while top > 0 && heights(top - 1, cursor) <= height {
                top -= 1;
            }
        }
        sc.top.set(top);
        let mut at = top;
        'fill: while at < sc.rows {
            for r in view.rows(at as u32, 40) {
                let gutter = if at == cursor { Span::raw("▌ ").fg(ACCENT) } else { Span::raw("  ") };
                for l in lines_of(&r) {
                    // Centered and right-aligned lines are padded here, so the gutter stays
                    // at the left edge.
                    let room = width.saturating_sub(l.width());
                    let pad = match l.alignment {
                        Some(ratatui::layout::Alignment::Right) => room,
                        Some(ratatui::layout::Alignment::Center) => room / 2,
                        _ => 0,
                    };
                    let mut spans = vec![gutter.clone(), Span::raw(" ".repeat(pad))];
                    spans.extend(l.spans);
                    out.push(Line::from(spans));
                }
                at += 1;
                if out.len() >= height {
                    break 'fill;
                }
            }
        }
    }
    // Prompts sent from here, until the transcript has them.
    if sc.follow {
        for p in o.sending() {
            out.extend(wrap(&[(p.text, Style::new().dim())], width, Span::raw("  ❯ ").dim(), Span::raw("    ")));
            out.push(Line::from(format!("{}sent ✓", " ".repeat(width.saturating_sub(4)))).dim());
        }
    }
    // Following the end, the last lines show; otherwise the first.
    let skip = if sc.follow { out.len().saturating_sub(height) } else { 0 };
    let shown: Vec<Line<'static>> = out.into_iter().skip(skip).take(height).collect();
    f.render_widget(Paragraph::new(shown), body);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text(lines: &[Line]) -> Vec<String> {
        lines.iter().map(|l| l.spans.iter().map(|s| s.content.as_ref()).collect::<String>()).collect()
    }

    #[test]
    fn words_wrap_with_their_lead_and_long_words_are_cut() {
        let l = wrap(&[("one two three four".into(), Style::new())], 12, Span::raw("❯ "), Span::raw("  "));
        assert_eq!(text(&l), vec!["❯ one two", "  three four"]);
        let l = wrap(&[("abcdefghijklmnop".into(), Style::new())], 10, Span::raw(""), Span::raw(""));
        assert_eq!(text(&l), vec!["abcdefghij", "klmnop"]);
        let l = wrap(&[("a\nb".into(), Style::new())], 20, Span::raw("│ "), Span::raw("│ "));
        assert_eq!(text(&l), vec!["│ a", "│ b"]);
    }

    #[test]
    fn markdown_becomes_lines_and_a_tool_folds_to_its_count() {
        let md = markdown("# Head\n- one\n```\ncode\n```", 40);
        assert_eq!(text(&md), vec!["Head", "", "• one", "", "│ code"]);
        let item = |role, text: &str| Item { seq: 1, time_ms: 0, role, tool: "Bash".into(), text: text.into(), detail: None, diff: None, error: false };
        let row = Row {
            kind: RowKind::Shown,
            key: "1-1".into(),
            item: item(Role::Tool, "cargo test"),
            result: Some(item(Role::ToolResult, "a\nb\nc")),
            turn_start: 1,
            open: false,
            summary: None,
            caption_ms: None,
        };
        assert_eq!(text(&row_lines(&row, false, false, "", 40, 0)), vec!["Ran cargo test", "  └ 3 lines"]);
        assert_eq!(text(&row_lines(&row, true, false, "", 40, 0)), vec!["Ran cargo test", "    a", "    b", "    c"]);
    }
}
