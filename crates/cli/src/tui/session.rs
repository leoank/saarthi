//! Drawing a session open full screen (ADR-0083, ADR-0106): the person's prompts behind `❯`, Claude's replies as they
//! are written, its tool calls as a timeline of steps, each with its sign, what it did and how it came out, a finished
//! turn folded under its line, and the prompt's pane at the bottom (or, while a request waits, the request). Rows come
//! from the core's view; text is wrapped here, so each row's height is known and the window scrolls by lines, through a
//! row taller than itself too.

use std::cell::RefCell;
use std::time::Instant;

use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::Paragraph;
use saarthi_core::agents::{agent_sign, agent_word, agent_works, agents_said, in_order};
use saarthi_core::draft::Draft;
use saarthi_core::folders::{folder_word, unfollowed_says};
use saarthi_core::format::{ago, amount, dollars, elapsed, short_path};
use saarthi_core::markdown::{self, BlockKind, Table, markdown_blocks, table_columns};
use saarthi_core::opened::OpenedSession;
use saarthi_core::quotas::{QuotaInfo, QuotaState, quota_short, quota_state};
use saarthi_core::rows::{Row, RowKind};
use saarthi_core::vocabulary::{self, SessionState, state_sign, verb};
use saarthi_core::{Agent, AgentState, AskedKind, Item, PendingInfo, Role, Sender, SessionInfo, ToolKind, ToolResult};
use unicode_width::{UnicodeWidthChar, UnicodeWidthStr};

use super::state::{Asked, Mode, Question, Screen, refused};
use super::theme::{self as t, Ink};

/// Lines of a tool's output or a diff shown when a row is opened whole, at most.
const WHOLE_LINES: usize = 400;

/// Words wrapped to `width` columns, each piece keeping its style; a word longer than a line
/// is cut. `first` and `rest` go before the first and the following lines.
fn wrap_in(pieces: &[(String, Style)], width: usize, first: Span<'static>, rest: Span<'static>) -> Vec<Line<'static>> {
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
            let flush =
                |word: &mut String, line: &mut Vec<Span<'static>>, lines: &mut Vec<Line<'static>>, used: &mut usize| {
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

/// The same with what follows the first line `indent` in, where the first line's first piece may end.
pub fn wrap(pieces: &[(String, Style)], width: usize, indent: usize) -> Vec<Line<'static>> {
    let first = pieces.first().filter(|(text, _)| text.width() == indent);
    match first {
        Some((text, style)) => {
            wrap_in(&pieces[1..], width, Span::styled(text.clone(), *style), Span::raw(" ".repeat(indent)))
        }
        None => wrap_in(pieces, width, Span::raw(""), Span::raw(" ".repeat(indent))),
    }
}

fn plain(text: &str, style: Style, width: usize, lead: &str) -> Vec<Line<'static>> {
    let pad = " ".repeat(lead.chars().count());
    wrap_in(&[(text.to_string(), style)], width, Span::styled(lead.to_string(), style), Span::raw(pad))
}

/// Runs of Markdown in the terminal's styles.
fn pieces(spans: &[markdown::Span], base: Style) -> Vec<(String, Style)> {
    let styled = |s: &markdown::Span| {
        let mut st = if s.code { base.patch(t::code()) } else { base };
        for (is, how) in [
            (s.bold, Modifier::BOLD),
            (s.italic, Modifier::ITALIC),
            (s.struck, Modifier::CROSSED_OUT),
            (s.link.is_some(), Modifier::UNDERLINED),
        ] {
            st = if is { st.add_modifier(how) } else { st };
        }
        (s.text.clone(), st)
    };
    spans.iter().map(styled).collect()
}

/// A table's cell: its runs, how wide it is, and whether it stands at the right.
type Cell = (Vec<(String, Style)>, usize, bool);

/// A table: columns where their words have room, else each row by itself, a line for each column with its name before it.
fn table(of: &Table, width: usize) -> Vec<Line<'static>> {
    const GAP: usize = 2;
    let none = || Span::raw("");
    // Cells side by side, each in its width, with their words under each other.
    let beside = |cells: &[Cell]| -> Vec<Line<'static>> {
        let cells: Vec<_> = cells.iter().map(|(c, w, right)| (wrap_in(c, *w, none(), none()), *w, *right)).collect();
        let high = cells.iter().map(|(c, ..)| c.len()).max().unwrap_or(0);
        let row = |n: usize| {
            let mut line = Vec::new();
            for (k, (cell, w, right)) in cells.iter().enumerate() {
                let said = cell.get(n).cloned().unwrap_or_default();
                let air = Span::raw(" ".repeat(w.saturating_sub(said.width())));
                if k > 0 {
                    line.push(Span::raw(" ".repeat(GAP)));
                }
                if *right {
                    line.push(air);
                    line.extend(said.spans);
                } else {
                    line.extend(said.spans);
                    line.push(air);
                }
            }
            Line::from(line)
        };
        (0..high).map(row).collect()
    };
    let across = || Line::from("─".repeat(width)).ink(t::edge());
    let mut out = Vec::new();
    if let Some(columns) = table_columns(of.clone(), width as u32, GAP as u32) {
        let row = |cells: &[markdown::TableCell], base: Style| {
            let of_each = cells.iter().zip(&columns).zip(&of.right);
            beside(&of_each.map(|((c, w), right)| (pieces(&c.spans, base), *w as usize, *right)).collect::<Vec<_>>())
        };
        out.extend(row(&of.head, t::dim()));
        out.push(across());
        of.rows.iter().for_each(|r| out.extend(row(&r.cells, t::text())));
        return out;
    }
    let names: Vec<String> = of.head.iter().map(|c| c.spans.iter().map(|s| s.text.as_str()).collect()).collect();
    let longest = names.iter().map(|n| n.width()).max().unwrap_or(0).min(width / 3).max(1);
    for (n, r) in of.rows.iter().enumerate() {
        if n > 0 {
            out.push(across());
        }
        // What a row does not say of itself is left out.
        for (name, cell) in names.iter().zip(&r.cells).filter(|(_, c)| !c.spans.is_empty()) {
            let room = width.saturating_sub(longest + GAP);
            let name = vec![(name.clone(), t::dim())];
            out.extend(beside(&[(name, longest, false), (pieces(&cell.spans, t::text()), room, false)]));
        }
    }
    out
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
        // What belongs to a list's item stands under its words.
        let under = || Span::raw("  ".repeat(b.level as usize));
        match b.kind {
            BlockKind::Paragraph => out.extend(wrap_in(&pieces(&b.spans, t::text()), width, under(), under())),
            BlockKind::Heading => {
                out.extend(wrap_in(&pieces(&b.spans, t::strong()), width, Span::raw(""), Span::raw("")))
            }
            BlockKind::ListItem => {
                let lead = format!("{}{} ", "  ".repeat(b.level as usize), b.marker);
                let pad = " ".repeat(lead.chars().count());
                out.extend(wrap_in(&pieces(&b.spans, t::text()), width, Span::styled(lead, t::dim()), Span::raw(pad)));
            }
            BlockKind::Quote => out.extend(wrap_in(
                &pieces(&b.spans, t::soft().add_modifier(Modifier::ITALIC)),
                width,
                Span::styled("│ ", t::edge()),
                Span::styled("│ ", t::edge()),
            )),
            BlockKind::Table => out.extend(b.table.iter().flat_map(|of| table(of, width))),
            BlockKind::Rule => out.push(Line::from("─".repeat(width)).ink(t::edge())),
            BlockKind::Code => {
                // On its own ground as wide as the text's, a cell in from its edge.
                for l in b.text.lines() {
                    out.extend(
                        wrap_in(&[(l.to_string(), t::text())], width, Span::raw(" "), Span::raw(" ")).into_iter().map(
                            |l| {
                                let pad = width.saturating_sub(l.width());
                                let mut l = l;
                                l.push_span(Span::raw(" ".repeat(pad)));
                                l.ink(t::block())
                            },
                        ),
                    );
                }
            }
        }
    }
    out
}

/// A diff as Claude Code computed it: `=== path` headers, `@@` hunks, `+` and `-` lines.
fn diff(text: &str, width: usize) -> Vec<Line<'static>> {
    text.lines()
        .take(WHOLE_LINES)
        .flat_map(|l| {
            let style = if l.starts_with("===") {
                t::strong()
            } else if l.starts_with("@@") {
                t::dim()
            } else if l.starts_with('+') {
                t::added()
            } else if l.starts_with('-') {
                t::removed()
            } else {
                t::soft()
            };
            let washed = l.starts_with(['+', '-']);
            plain(l, style, width, "").into_iter().map(move |mut l| {
                if washed {
                    l.push_span(Span::styled(" ".repeat(width.saturating_sub(l.width())), style));
                }
                l
            })
        })
        .collect()
}

/// Lines of a tool call's own input shown before it is opened.
const HEADLINE_LINES: usize = 3;
/// Lines of a tool's output shown under it before it is opened.
const PREVIEW_LINES: usize = 3;
/// Lines of a diff shown at once.
const DIFF_LINES: usize = 12;
/// `n` more lines, and the key that shows them.
fn more(n: usize) -> Line<'static> {
    Line::from(Span::styled(format!("… {n} more line{} ⏎", if n == 1 { "" } else { "s" }), t::dim()))
}

/// What a tool returned, under its call: its first lines, or an error's.
fn output(r: &ToolResult, open: bool, width: usize) -> Vec<Line<'static>> {
    let text = r.text.trim_end();
    let style = if r.error { t::bad() } else { t::dim() };
    let lines: Vec<&str> = match text {
        "" => vec![if r.error { "failed" } else { "(no output)" }],
        _ => text.lines().filter(|l| open || !l.trim().is_empty()).collect(),
    };
    let shown = if open { WHOLE_LINES } else { PREVIEW_LINES };
    let mut out: Vec<Line<'static>> = lines.iter().take(shown).flat_map(|l| plain(l, style, width, "")).collect();
    if lines.len() > shown {
        out.push(more(lines.len() - shown));
    }
    out
}

/// Lines of a message shown before it is opened: what it says first.
const MESSAGE_LINES: usize = 3;

/// How an agent stands, in words and style: one at work that has been silent for long may be over.
fn standing(a: &Agent) -> (String, Style) {
    let style = match a.state {
        s if a.silent && agent_works(s) => return ("not heard of".into(), t::bad()),
        s if agent_works(s) => t::works(),
        AgentState::Failed | AgentState::Limit => t::bad(),
        _ => t::dim(),
    };
    (agent_word(a.state), style)
}

/// Whose message it is, and which way it went, `→` to the agent and `←` from it, on either page: in the talk its
/// agent's name says it; in an agent's own conversation it is whoever started that, or it itself.
fn whose(i: &Item, agents: &[Agent], of: Option<&str>) -> (&'static str, String) {
    let m = i.message.clone().unwrap_or_default();
    let name = |id: &str| agents.iter().find(|a| a.id == id).map(|a| a.name.clone()).unwrap_or("An agent".into());
    match (m.from, of) {
        (Sender::Session, _) => ("← ", "Another session".into()),
        (Sender::Agent, Some(own)) if m.agent == own => ("← ", if m.report { "Its report" } else { "It wrote" }.into()),
        (Sender::Agent, _) => ("← ", name(&m.agent)),
        (Sender::Parent, Some(own)) if m.agent == own => {
            let by = agents.iter().find(|a| a.id == own).and_then(|a| agents.iter().find(|b| b.id == a.parent));
            ("→ ", by.map_or("Claude asked".into(), |b| format!("{} asked", b.name)))
        }
        (Sender::Parent, _) => ("→ ", name(&m.agent)),
    }
}

fn message(i: &Item, agents: &[Agent], of: Option<&str>, open: bool, width: usize) -> Vec<Line<'static>> {
    let (arrow, who) = whose(i, agents, of);
    let mut out =
        vec![Line::from(vec![Span::styled(arrow, t::works()), Span::styled(t::cut(&who, width - 2), t::strong())])];
    let mut text = markdown(&i.text, width.saturating_sub(2));
    if !open {
        text.retain(|l| l.width() > 0);
    }
    let n = text.len();
    let shown = if open { WHOLE_LINES } else { MESSAGE_LINES };
    out.extend(text.into_iter().take(shown).map(|l| {
        let mut spans = vec![Span::raw("  ")];
        spans.extend(l.spans);
        Line::from(spans)
    }));
    if n > shown {
        out.push(under(more(n - shown), Span::raw("  ")));
    }
    // It did not go.
    if let Some(r) = i.result.as_ref().filter(|r| r.error) {
        out.extend(output(r, open, width - 2).into_iter().map(|l| under(l, Span::raw("  "))));
    }
    out
}

/// A line behind `lead`.
fn under(mut l: Line<'static>, lead: Span<'static>) -> Line<'static> {
    l.spans.insert(0, lead);
    l
}

/// What the conversation a row is of has beside its rows.
#[derive(Clone, Copy, Default)]
struct Of<'a> {
    working: bool,
    cwd: &'a str,
    agents: &'a [Agent],
    /// The agent it is of, when it is not the session's own.
    agent: Option<&'a str>,
}

/// Whether a step stands right before a row and right after it, which the line of the timeline joins it to.
#[derive(Clone, Copy, Default)]
struct Joined {
    before: bool,
    after: bool,
}

fn is_step(r: &Row) -> bool {
    r.kind != RowKind::Header && r.item.role == Role::Tool
}

/// A step's sign, by what it does.
fn step_sign(kind: ToolKind) -> &'static str {
    match kind {
        ToolKind::Shell => "$",
        ToolKind::Read => "◦",
        ToolKind::Edit => "~",
        ToolKind::Write => "+",
        ToolKind::Search => "/",
        ToolKind::Fetch => "↓",
        ToolKind::Agent => "⊕",
        ToolKind::Todo => "☐",
        ToolKind::Ask => "?",
        ToolKind::Other => "·",
    }
}

/// How a step came out, for the end of its line: what an edit changed, that it failed, that it is not over.
fn outcome(item: &Item, working: bool, now_ms: i64) -> Vec<Span<'static>> {
    match &item.result {
        Some(r) if r.error => vec![Span::styled("failed", t::bad())],
        Some(ToolResult { diff: Some(d), .. }) => {
            let (add, del) = changed(d);
            vec![Span::styled(format!("+{add}"), t::bright()), Span::styled(format!(" −{del}"), t::bad())]
        }
        None if working => vec![Span::styled(t::wheel(now_ms), t::bright())],
        _ => Vec::new(),
    }
}

/// A step: its sign, what it did, and at the right end how it came out.
fn step(
    sign: Span<'static>,
    what: &[(String, Style)],
    right: Vec<Span<'static>>,
    rest: Span<'static>,
    width: usize,
) -> Vec<Line<'static>> {
    let end: usize = right.iter().map(|s| s.width()).sum();
    let room = if end > 0 { width.saturating_sub(end + 2) } else { width };
    let lead = Span::styled(format!("{} ", sign.content), sign.style);
    let mut out = wrap_in(what, room, lead, rest);
    if end > 0
        && let Some(l) = out.first_mut()
    {
        l.push_span(Span::raw(" ".repeat(width.saturating_sub(l.width() + end))));
        l.spans.extend(right);
    }
    out
}

/// A tool call as a step of the timeline: the line goes down from it to the next, past what it returned.
fn step_lines(item: &Item, open: bool, of: Of, joined: Joined, width: usize, now_ms: i64) -> Vec<Line<'static>> {
    let Of { working, cwd, agents, .. } = of;
    let mut out = Vec::new();
    if !joined.before {
        out.push(Line::from(""));
    }
    let rest = if joined.after { Span::styled("│ ", t::edge()) } else { Span::raw("  ") };
    let inner = width.saturating_sub(2);
    let mut below: Vec<Line<'static>> = Vec::new();
    // The line an agent was started at says how it stands; its report comes as a message, but for one that was waited
    // for, whose report is what the call returned.
    if let Some(a) = agents.iter().find(|a| a.call == item.id) {
        let (word, style) = standing(a);
        let name = if agent_works(a.state) { t::strong() } else { t::soft() };
        let sign = Span::styled(agent_sign(a.state), style);
        out.extend(step(sign, &[(a.name.clone(), name)], vec![Span::styled(word, style)], rest.clone(), width));
        if let Some(res) = item.result.as_ref().filter(|r| !r.text.starts_with("Async agent launched")) {
            below.extend(report(res, inner));
        }
        out.extend(below.into_iter().map(|l| under(l, rest.clone())));
        return out;
    }
    let headline = match item.text.strip_prefix(&format!("{}/", cwd.trim_end_matches('/'))) {
        Some(rel) if !cwd.is_empty() => rel.to_string(),
        _ => item.text.clone(),
    };
    let failed = item.result.as_ref().is_some_and(|r| r.error);
    let sign = Span::styled(step_sign(item.kind), if failed { t::bad() } else { t::works() });
    let what = [(format!("{} ", verb(item.kind, &item.tool)), t::soft()), (headline, t::text())];
    let mut call = step(sign, &what, outcome(item, working, now_ms), rest.clone(), width);
    // A long call folds to its first lines until opened, as the app folds it.
    if !open && call.len() > HEADLINE_LINES {
        call.truncate(HEADLINE_LINES);
        if let Some(l) = call.last_mut() {
            l.push_span(Span::styled(" …", t::dim()));
        }
    }
    out.extend(call);
    match (item.kind, &item.result) {
        // What these two came to is in the drawing of them, not under it.
        (ToolKind::Ask, res) => {
            below.extend(questions(&item.questions, res.as_ref().map(|r| r.text.as_str()), inner));
        }
        (ToolKind::Todo, _) => below.extend(todos(item.detail.as_deref().unwrap_or_default(), inner)),
        // A subagent's report, longer folded than a tool's output: it is what it found.
        (ToolKind::Agent, Some(res)) if !open => below.extend(report(res, inner)),
        (_, res) => {
            if open && let Some(d) = &item.detail {
                below.extend(whole(d, t::soft(), inner));
            }
            match res {
                // An edit shows its diff at once.
                Some(ToolResult { diff: Some(d), .. }) => {
                    // One file's name is in the line above.
                    let one = d.lines().filter(|l| l.starts_with("===")).count() == 1;
                    let lines: Vec<&str> = d.lines().filter(|l| !(one && l.starts_with("==="))).collect();
                    let shown = if open { WHOLE_LINES } else { DIFF_LINES };
                    below.extend(diff(&lines.iter().take(shown).copied().collect::<Vec<_>>().join("\n"), inner));
                    if lines.len() > shown {
                        below.push(more(lines.len() - shown));
                    }
                }
                Some(r) => below.extend(output(r, open, inner)),
                None => {}
            }
        }
    }
    out.extend(below.into_iter().map(|l| under(l, rest.clone())));
    out
}

/// A line that something folds under: `›` closed, `▾` open.
fn fold_line(open: bool, what: Vec<Span<'static>>) -> Line<'static> {
    let mut spans = vec![Span::styled(if open { "▾ " } else { "› " }, t::soft())];
    spans.extend(what);
    Line::from(spans)
}

/// A row's lines, without the cursor's gutter.
fn row_lines(r: &Row, open: bool, of: Of, joined: Joined, width: usize, now_ms: i64) -> Vec<Line<'static>> {
    let mut out = Vec::new();
    if let Some(ms) = r.caption_ms {
        out.push(Line::from(format!("── {} ──", ago(ms, now_ms))).ink(t::dim()).centered());
    }
    if r.kind == RowKind::Header {
        let s = r.summary.clone().unwrap_or(saarthi_core::rows::TurnSummary {
            finished: true,
            worked: String::new(),
            parts: Vec::new(),
            failed: 0,
        });
        out.push(Line::from(""));
        let mut said = Vec::new();
        if of.working && !s.finished {
            said.push(Span::styled("at work", t::works()));
        } else {
            said.push(Span::styled(s.worked.clone(), t::soft()));
        }
        for p in &s.parts {
            said.push(Span::styled(format!(", {p}"), t::dim()));
        }
        if s.failed > 0 {
            said.push(Span::styled(format!(", {} failed", s.failed), t::bad()));
        }
        out.push(fold_line(r.open, said));
        return out;
    }
    let item = &r.item;
    let indented = |l: Line<'static>| under(l, Span::raw("  "));
    match item.role {
        Role::User => {
            out.push(Line::from(""));
            let lead = Span::styled(format!("{} ", t::PROMPT), t::place());
            out.extend(wrap_in(&[(item.text.clone(), t::strong())], width, lead, Span::raw("  ")));
        }
        Role::Assistant => {
            out.push(Line::from(""));
            out.extend(markdown(&item.text, width.saturating_sub(2)).into_iter().map(indented));
        }
        Role::Thinking => {
            out.push(Line::from(""));
            out.push(fold_line(open, vec![Span::styled("thinking", t::dim())]));
            if open {
                let style = t::soft().add_modifier(Modifier::ITALIC);
                out.extend(whole(&item.text, style, width - 2).into_iter().map(indented));
            }
        }
        Role::Tool => out.extend(step_lines(item, open, of, joined, width, now_ms)),
        Role::Output => {
            let r = ToolResult { text: item.text.clone(), ..Default::default() };
            out.extend(output(&r, open, width - 2).into_iter().map(indented));
        }
        Role::Compaction => {
            out.push(Line::from(""));
            out.push(fold_line(open, vec![Span::styled("the conversation was compacted", t::dim())]));
            if open {
                out.extend(markdown(&item.text, width.saturating_sub(2)).into_iter().map(indented));
            }
        }
        Role::Message => {
            out.push(Line::from(""));
            out.extend(message(item, of.agents, of.agent, open, width));
        }
        Role::System => out.extend(plain(&item.text, t::dim(), width, "  ")),
        Role::Stopped => {
            out.push(Line::from(""));
            let lead = Span::styled("× ", t::bad());
            out.extend(wrap_in(&[(item.text.to_uppercase(), t::bad())], width, lead, Span::raw("  ")));
            // The error's own words.
            if let Some(why) = &item.detail {
                out.extend(plain(why, t::bad(), width, "  "));
            }
        }
        Role::Turn => out.push(Line::from(item.text.clone()).ink(t::dim()).right_aligned()),
    }
    out
}

/// The row `i` of `n` as it is drawn, joined to the steps beside it.
fn lines_at(
    view: &saarthi_core::rows::ConversationView,
    (i, n): (usize, usize),
    open: impl Fn(&Row) -> bool,
    of: Of,
    width: usize,
    now_ms: i64,
) -> Vec<Line<'static>> {
    let from = i.saturating_sub(1);
    let near = view.rows(from as u32, 3);
    let Some(r) = near.get(i - from) else { return Vec::new() };
    let joined = Joined {
        before: i > 0 && is_step(&near[0]) && r.caption_ms.is_none(),
        after: i + 1 < n && near.get(i - from + 1).is_some_and(|r| is_step(r) && r.caption_ms.is_none()),
    };
    row_lines(r, open(r), of, joined, width, now_ms)
}

/// The end of a conversation, as many lines as `want` (or all it has), oldest first, drawn
/// as the open session draws it with every row folded: the Agents tab's preview (phase
/// PHS-20261214-rk9bm8 item 12). Claude at work shows after the last row.
pub fn tail_lines(
    o: &OpenedSession,
    session: Option<&SessionInfo>,
    width: usize,
    want: usize,
    now_ms: i64,
) -> Vec<Line<'static>> {
    let view = o.view();
    let working = session.is_some_and(|s| s.busy);
    let cwd = session.map(|s| s.cwd.clone()).unwrap_or_default();
    let agents = o.agents();
    let of = Of { working, cwd: &cwd, agents: &agents, agent: None };
    let mut tail: Vec<Line<'static>> = Vec::new();
    if working {
        tail.push(Line::from(""));
        tail.push(at_work_line(now_ms, String::new()));
    }
    let mut out: Vec<Line<'static>> = Vec::new();
    let n = view.len() as usize;
    let mut i = n;
    while i > 0 && out.len() + tail.len() < want {
        i -= 1;
        let mut lines = lines_at(&view, (i, n), |_| false, of, width, now_ms);
        lines.append(&mut out);
        out = lines;
    }
    out.extend(tail);
    // a row's leading blank line at the very top only wastes a line
    while out.first().is_some_and(|l| l.width() == 0) {
        out.remove(0);
    }
    out
}

/// Claude at work, the wheel turning.
fn at_work_line(now_ms: i64, progress: String) -> Line<'static> {
    let wheel = Span::styled(format!("{} ", t::wheel(now_ms)), t::bright());
    Line::from(vec![wheel, Span::styled("working", t::works()), Span::styled(progress, t::soft())])
}

/// What a call asks, with the options, those picked marked ✓ once `result` has the answers, or a note
/// that it waits for one.
fn questions(asked: &[Question], result: Option<&str>, width: usize) -> Vec<Line<'static>> {
    let answers = result.map(saarthi_core::conversation::question_answers).unwrap_or_default();
    let mut out = Vec::new();
    for (k, q) in asked.iter().enumerate() {
        if k > 0 {
            out.push(Line::from(""));
        }
        let picked: Vec<String> = answers
            .iter()
            .filter(|(aq, _)| *aq == q.question)
            .flat_map(|(_, a)| a.split(", ").map(str::to_string))
            .collect();
        let head = if q.header.is_empty() { q.question.clone() } else { format!("{}: {}", q.header, q.question) };
        let head = if q.multi_select { format!("{head} (any of them)") } else { head };
        out.extend(plain(&head, t::strong(), width, ""));
        for (i, (label, desc)) in q.options.iter().zip(&q.descriptions).enumerate() {
            let chosen = picked.iter().any(|p| p == label);
            let (mark, style) = if chosen { ("✓ ", t::bright()) } else { ("  ", t::dim()) };
            let text = if desc.is_empty() || desc == label {
                format!("{}. {label}", i + 1)
            } else {
                format!("{}. {label}: {desc}", i + 1)
            };
            out.extend(wrap_in(&[(text, style)], width, Span::styled(mark, style), Span::raw("     ")));
        }
        // an answer in the person's own words, not one of the options
        for own in picked.iter().filter(|p| !q.options.contains(p)) {
            out.extend(wrap_in(&[(own.clone(), t::bright())], width, Span::styled("✓ ", t::bright()), Span::raw("  ")));
        }
    }
    if result.is_none() {
        out.push(Line::from(Span::styled("waiting for an answer", t::asks())));
    }
    out
}

/// TodoWrite's list: ✓ done, ▸ under way, ☐ to do.
fn todos(detail: &str, width: usize) -> Vec<Line<'static>> {
    let of = |l: &str| {
        let (mark, text, style) = if let Some(text) = l.strip_prefix("[x] ") {
            ("✓ ", text, t::dim())
        } else if let Some(text) = l.strip_prefix("[~] ") {
            ("▸ ", text, t::strong())
        } else {
            ("☐ ", l.strip_prefix("[ ] ").unwrap_or(l), t::soft())
        };
        wrap_in(&[(text.to_string(), style)], width, Span::styled(mark, style), Span::raw("  "))
    };
    detail.lines().flat_map(of).collect()
}

/// Lines of a subagent's report shown before it is opened.
const REPORT_LINES: usize = 8;

/// A subagent's report under its call, its first lines as Markdown.
fn report(res: &ToolResult, width: usize) -> Vec<Line<'static>> {
    if res.error {
        return output(res, false, width);
    }
    let mut out = markdown(res.text.trim(), width);
    let n = out.len();
    if n > REPORT_LINES {
        out.truncate(REPORT_LINES);
        out.push(more(n - REPORT_LINES));
    }
    out
}

/// The question at the end of a conversation that has no answer yet (item 26), as the core
/// finds it.
pub fn open_question(o: &OpenedSession) -> Option<Vec<Question>> {
    let qs = o.view().open_question();
    (!qs.is_empty()).then_some(qs)
}

/// A row as plain text, to copy (item 13): a prompt after `❯`, Claude's Markdown as written,
/// a tool call with what it returned (an edit's diff), a turn's header as its summary.
pub fn row_text(r: &Row) -> String {
    if r.kind == RowKind::Header {
        return r.summary.as_ref().map(|s| format!("worked for {}", s.worked)).unwrap_or_default();
    }
    let i = &r.item;
    match i.role {
        Role::User => format!("{} {}", t::PROMPT, i.text),
        Role::Message => i.text.clone(),
        Role::Tool => {
            let mut said = format!("{} {} {}", step_sign(i.kind), verb(i.kind, &i.tool), i.text);
            if let Some(res) = &i.result {
                said.push('\n');
                said.push_str(res.diff.as_deref().unwrap_or(&res.text));
            }
            said
        }
        _ => [Some(i.text.as_str()), i.detail.as_deref()].into_iter().flatten().collect::<Vec<_>>().join("\n"),
    }
}

/// A conversation's rows as plain lines, to select from (item 13), with the line each row
/// starts on.
pub fn conversation_text(o: &OpenedSession) -> (Vec<String>, Vec<usize>) {
    let view = o.view();
    let mut lines = Vec::new();
    let mut starts = Vec::new();
    for r in view.rows(0, view.len()) {
        let t = row_text(&r);
        if t.trim().is_empty() {
            starts.push(lines.len());
            continue;
        }
        if !lines.is_empty() {
            lines.push(String::new());
        }
        // where its text starts, past the blank line between rows (T16)
        starts.push(lines.len());
        lines.extend(t.lines().map(str::to_string));
    }
    (lines, starts)
}

/// Lines a diff adds and takes away.
fn changed(d: &str) -> (usize, usize) {
    d.lines().fold((0, 0), |(a, m), l| {
        if l.starts_with('+') && !l.starts_with("+++") {
            (a + 1, m)
        } else if l.starts_with('-') && !l.starts_with("---") {
            (a, m + 1)
        } else {
            (a, m)
        }
    })
}

fn whole(text: &str, style: Style, width: usize) -> Vec<Line<'static>> {
    text.lines().take(WHOLE_LINES).flat_map(|l| plain(l, style, width, "")).collect()
}

/// Pads a centered or right-aligned line itself, so the gutter stays at the left edge.
fn placed(l: Line<'static>, width: usize, gutter: Span<'static>) -> Line<'static> {
    let room = width.saturating_sub(l.width());
    let pad = match l.alignment {
        Some(ratatui::layout::Alignment::Right) => room,
        Some(ratatui::layout::Alignment::Center) => room / 2,
        _ => 0,
    };
    let mut spans = vec![gutter, Span::raw(" ".repeat(pad))];
    spans.extend(l.spans);
    Line::from(spans)
}

/// A question as it is answered: the question, each option numbered with its
/// description under it, and the person's own answer after them; ↑↓ move, a number picks.
pub fn question_lines(
    questions: &[Question],
    at: usize,
    cursor: usize,
    picks: &[std::collections::BTreeSet<usize>],
    own: &[String],
    width: usize,
) -> Vec<Line<'static>> {
    let Some(q) = questions.get(at) else { return Vec::new() };
    let mut out = Vec::new();
    let count = if questions.len() > 1 { format!("  ({} of {})", at + 1, questions.len()) } else { String::new() };
    out.extend(wrap_in(&[(q.question.clone(), t::strong()), (count, t::dim())], width, Span::raw(""), Span::raw("")));
    out.push(Line::from(""));
    for (i, (label, desc)) in q.options.iter().zip(&q.descriptions).enumerate() {
        let on = i == cursor;
        let tick = match picks.get(at).is_some_and(|p| p.contains(&i)) {
            _ if !q.multi_select => "",
            true => "☑ ",
            false => "☐ ",
        };
        let text = [(format!("{tick}{label}"), if on { t::strong() } else { t::text() })];
        let mut lines = wrap_in(&text, width - 1, number(i, on), Span::raw("    "));
        if !desc.is_empty() {
            lines.extend(plain(desc, t::soft(), width - 5, "").into_iter().map(|l| under(l, Span::raw("    "))));
        }
        out.extend(lines.into_iter().map(|l| t::pick(on, l, width)));
    }
    let typing = cursor == q.options.len();
    let typed = own.get(at).cloned().unwrap_or_default();
    let mut pieces = Vec::new();
    if typed.is_empty() && !typing {
        pieces.push(("Type your own answer".into(), t::dim()));
    } else {
        pieces.push((typed, t::text()));
        if typing {
            pieces.push((t::CURSOR.into(), t::place()));
        }
    }
    let lines = wrap_in(&pieces, width - 1, number(q.options.len(), typing), Span::raw("    "));
    out.extend(lines.into_iter().map(|l| t::pick(typing, l, width)));
    out
}

/// Why something typed stands in its box again.
pub fn reason(what: &str, why: &str, width: usize) -> Vec<Line<'static>> {
    wrap_in(&[(format!("{what}: {why}"), t::bad())], width, Span::raw(""), Span::raw(""))
}

/// A choice's number, the key that picks it.
pub fn number(k: usize, on: bool) -> Span<'static> {
    Span::styled(format!(" {}  ", k + 1), if on { t::asks() } else { t::soft() })
}

/// A pane's edges round its lines: the heading in the upper one, and none below when `closed` is not set, as the keys
/// end it. Where there is a word to hang, the row under it is left free.
fn pane(
    word: usize,
    note: Span<'static>,
    line: Style,
    lines: Vec<Line<'static>>,
    closed: bool,
    width: usize,
) -> Vec<Line<'static>> {
    let ink = if closed { t::asks() } else { t::soft() };
    let mut head = t::heading(word, None, note, ink, line, width.saturating_sub(2));
    head.spans.insert(0, Span::styled("╭", line));
    head.spans.push(Span::styled("╮", line));
    let side = |l: Line<'static>| {
        let pad = width.saturating_sub(4 + l.width());
        // A ground of its own ends where its line does.
        let own = l.style;
        let mut spans = vec![Span::styled("│ ", line)];
        spans.extend(l.spans.into_iter().map(|s| Span::styled(s.content, own.patch(s.style))));
        spans.extend([Span::raw(" ".repeat(pad)), Span::styled(" │", line)]);
        Line::from(spans)
    };
    let mut out = vec![head];
    if t::hangs() {
        out.push(side(Line::from("")));
    }
    out.extend(lines.into_iter().map(side));
    if closed {
        out.push(Line::from(Span::styled(format!("╰{}╯", "─".repeat(width.saturating_sub(2))), line)));
    }
    out
}

/// All of what is to be allowed, wrapped: what it is, line by line, and what else it is given.
fn asked_to_allow(p: &PendingInfo, width: usize) -> Vec<Line<'static>> {
    let mut out = Vec::new();
    let mut say = |lead: String, style: Style, text: String, ink: Style| {
        let pad = " ".repeat(lead.width());
        out.extend(wrap_in(&[(text, ink)], width, Span::styled(lead, style), Span::raw(pad)));
    };
    if p.sandbox_off {
        say("× ".into(), t::bad(), "its sandbox is off for this command".into(), t::bad());
    }
    let outside = if p.sandbox_off { " without its sandbox" } else { "" };
    let tool = saarthi_core::asked::visible(&p.tool_name).0;
    say(String::new(), t::strong(), format!("Allow {tool}{outside}?"), t::strong());
    let lines = saarthi_core::asked::asked(p);
    let digits = lines.iter().map(|l| l.number).max().unwrap_or(0).to_string().len();
    for l in lines {
        match l.kind {
            // A line that is only wrapped has no number, and so is not taken for one of its own.
            AskedKind::What if l.number > 0 => say(format!("{:>digits$} ", l.number), t::dim(), l.text, t::text()),
            AskedKind::What | AskedKind::Path => say("  ".into(), t::dim(), l.text, t::text()),
            AskedKind::Added => say("+ ".into(), t::added(), l.text, t::added()),
            AskedKind::Removed => say("− ".into(), t::removed(), l.text, t::removed()),
            AskedKind::Input => say(format!("  {}: ", l.name), t::soft(), l.text, t::text()),
            AskedKind::Note => say("  ".into(), t::dim(), l.text, t::asks()),
            AskedKind::About => say("  Claude: ".into(), t::dim(), format!("“{}”", l.text), t::dim()),
        }
    }
    out
}

/// As much of it as there is `room` for, from where it was read to. Its end has to be in view before it is allowed; till then
/// the last line says how many are not.
pub fn read_to_allow(
    read: &RefCell<Asked>,
    id: &str,
    lines: Vec<Line<'static>>,
    width: usize,
    room: usize,
) -> Vec<Line<'static>> {
    let mut read = read.borrow_mut();
    if read.id != id {
        *read = Asked { id: id.into(), ..Default::default() };
    }
    let (all, room) = (lines.len(), room.max(3));
    if all <= room {
        (read.top, read.page, read.drawn) = (0, room, true);
        read.seen.get_or_insert_with(Instant::now);
        return lines;
    }
    read.page = room - 1;
    read.top = read.top.min(all - read.page);
    let under = all - read.top - read.page;
    read.drawn = true;
    if under == 0 {
        read.seen.get_or_insert_with(Instant::now);
    }
    let mut out: Vec<Line<'static>> = lines.into_iter().skip(read.top).take(read.page).collect();
    let said = match under {
        0 => "that is all of it · pgup goes back".to_string(),
        n => format!("{n} more line{} · pgdn goes on", if n == 1 { "" } else { "s" }),
    };
    out.push(Line::from(Span::styled(t::cut(&said, width), if under == 0 { t::dim() } else { t::asks() })));
    out
}

/// Of a request in a session that another one started.
const ONLY_YOU: &str = "The session that started it cannot answer this. Only you can.";

/// The pane at the bottom: the prompt being typed, or a request of the session's waiting for an answer.
/// It has `room` lines at most.
#[allow(clippy::too_many_arguments)]
fn input_box(
    sc: &Screen,
    draft: &Draft,
    waiting: &[&PendingInfo],
    mode: &Mode,
    suggestion: &str,
    ended: bool,
    here: bool,
    from: bool,
    (width, room): (usize, usize),
) -> Vec<Line<'static>> {
    let inner = width.saturating_sub(4);
    // Whoever watches the one that started it would wait there in vain.
    let whose: Vec<Line> = match from && !waiting.is_empty() && room > 14 {
        true => wrap_in(&[(ONLY_YOU.into(), t::soft())], inner, Span::raw(""), Span::raw("")),
        false => Vec::new(),
    };
    let whose = if whose.is_empty() { whose } else { [whose, vec![Line::from("")]].concat() };
    let taken = whose.len();
    let of = |lines: Vec<Line<'static>>| [whose.clone(), lines].concat();
    let asked = |lines: Vec<Line<'static>>| pane(t::ASKS, Span::raw(""), t::asks_rule(), of(lines), true, width);
    // As it is asked, before the first key.
    let untouched = |qs: &[Question]| {
        let picks = vec![Default::default(); qs.len()];
        let own = vec![String::new(); qs.len()];
        question_lines(qs, 0, 0, &picks, &own, inner)
    };
    // The one that is being answered, by its request's id, or none's (item 26).
    let answering = |id: &str| match mode {
        Mode::Answer { pending, questions, at, cursor, picks, own, .. } if id == pending => {
            Some(question_lines(questions, *at, *cursor, picks, own, inner))
        }
        _ => None,
    };
    let is_question = |p: &&&PendingInfo| p.question;
    if let Some(p) = waiting.first().filter(is_question) {
        return asked(answering(&p.id).unwrap_or_else(|| untouched(&p.questions)));
    }
    // A question the transcript shows open, the hub holding none (item 26); said to be the terminal's when keys
    // cannot reach it.
    if waiting.is_empty()
        && let Some(qs) = &sc.open_question
    {
        let mut lines = answering("").unwrap_or_else(|| untouched(qs));
        if !here {
            let where_ = "Answer it at its terminal: this session is not under saarthi run.";
            lines.push(Line::from(Span::styled(where_, t::asks())));
        }
        return asked(lines);
    }
    if let Some(p) = waiting.first() {
        let mut lines =
            read_to_allow(&sc.asked, &p.id, asked_to_allow(p, inner), inner, room.saturating_sub(6 + taken));
        let seen = sc.asked.borrow().seen.is_some();
        lines.push(Line::from(""));
        for (k, text) in ["Yes", "No, and tell Claude what to do differently"].iter().enumerate() {
            let on = sc.choice.min(1) == k;
            let (text, ink) = match k == 0 && !seen {
                true => ("Yes, once the rest was seen", t::dim()),
                false => (*text, if on { t::strong() } else { t::text() }),
            };
            lines.push(t::pick(on, Line::from(vec![number(k, on), Span::styled(text, ink)]), inner));
        }
        return pane(t::NEEDS_YOU, Span::raw(""), t::asks_rule(), of(lines), true, width);
    }
    let lead = Span::styled(format!("{} ", t::PROMPT), t::place());
    let mut typed = if draft.text.is_empty() {
        // Claude Code's suggested next prompt, for Tab to take (EXP-20261209-krtvaq).
        let hint = match suggestion {
            _ if draft.going().is_some() => String::new(),
            "" if ended => "it ended: a prompt resumes it here".to_string(),
            "" => "type a prompt for Claude".to_string(),
            s => format!("{s}  (tab takes it)"),
        };
        vec![Line::from(vec![lead, t::cursor(), Span::styled(t::cut(&hint, inner.saturating_sub(3)), t::dim())])]
    } else {
        let pieces = [(draft.text.clone(), t::text()), (t::CURSOR.to_string(), t::place())];
        let lines = wrap_in(&pieces, inner, lead, Span::raw("  "));
        let skip = lines.len().saturating_sub(6);
        lines.into_iter().skip(skip).collect::<Vec<_>>()
    };
    if let Some(said) = draft.going() {
        typed.insert(
            0,
            Line::from(Span::styled(t::cut(&format!("sending: {}", said.replace('\n', " ")), inner), t::dim())),
        );
    } else if let Some(why) = &draft.why {
        typed.splice(0..0, reason("not sent", why, inner));
    }
    pane(t::YOUR_PROMPT, Span::raw(""), t::edge(), typed, false, width)
}

/// The list of a session's agents, each with what it did last or how it ended; and the lines of the one under
/// the cursor, to keep in sight.
pub fn team_lines(
    team: &[(usize, Agent)],
    at: Option<usize>,
    width: usize,
    now_ms: i64,
) -> (Vec<Line<'static>>, std::ops::Range<usize>) {
    let (mut out, mut sight) = (Vec::new(), 0..0);
    for (k, (depth, a)) in team.iter().enumerate() {
        let from = out.len();
        let on = at == Some(k);
        let pad = " ".repeat(2 * (*depth).min(4));
        let ran = if agent_works(a.state) { now_ms } else { a.since_ms } - a.started_ms;
        let took = Span::styled(elapsed(ran.max(0) as u64), t::dim());
        let sign = Span::styled(format!(" {pad}{} ", agent_sign(a.state)), standing(a).1);
        let mut lines = vec![t::ends(vec![sign, Span::styled(a.name.clone(), t::strong())], vec![took], width - 2)];
        let room = width.saturating_sub(pad.len() + 4);
        let (said, style) = match a.state {
            AgentState::Failed | AgentState::Limit if !a.error.is_empty() => {
                (a.error.lines().next().unwrap_or_default().to_string(), t::bad())
            }
            _ if a.silent => (format!("not heard of since: {}", a.doing), t::bad()),
            AgentState::Working if !a.doing.is_empty() => (a.doing.clone(), t::text()),
            AgentState::Done if !a.report.is_empty() => (a.report.clone(), t::soft()),
            state => (agent_word(state), t::soft()),
        };
        let facts = format!("{} tokens, {}, {}", amount(a.tokens), a.model.trim_start_matches("claude-"), a.kind);
        for (text, style) in [(said, style), (facts, t::dim())] {
            lines.push(Line::from(vec![Span::raw(format!(" {pad}  ")), Span::styled(t::cut(&text, room), style)]));
        }
        out.extend(lines.into_iter().map(|l| t::pick(on, l, width)));
        if on {
            sight = from..out.len();
        }
        out.push(Line::from(""));
    }
    (out, sight)
}

/// How wide the list of agents is beside the talk, and from what width of the window on it is there: with less
/// it is a sheet over it.
const TEAM_WIDTH: u16 = 38;
pub const TEAM_FROM: u16 = 100;

/// An agent's conversation has no box, as nobody writes in it: how the agent stands is there instead.
fn agent_foot(a: Option<&Agent>, width: usize, now_ms: i64) -> Vec<Line<'static>> {
    let mut out = vec![Line::from("─".repeat(width)).ink(t::rule())];
    let Some(a) = a else { return out };
    let ran = if agent_works(a.state) { now_ms } else { a.since_ms } - a.started_ms;
    let mut facts = vec![
        format!("{} step{}", a.steps, if a.steps == 1 { "" } else { "s" }),
        format!("{} tokens", amount(a.tokens)),
        elapsed(ran.max(0) as u64),
    ];
    if agent_works(a.state) && !a.doing.is_empty() {
        facts.insert(0, a.doing.clone());
    }
    let (word, c) = standing(a);
    let state = format!(" {} {}  ", agent_sign(a.state), word);
    let room = width.saturating_sub(state.chars().count());
    out.push(Line::from(vec![Span::styled(state, c), Span::styled(t::cut(&facts.join(" · "), room), t::soft())]));
    if !a.error.is_empty() {
        out.extend(plain(&a.error, t::bad(), width, "   ").into_iter().take(3));
    }
    out
}

/// The keys of an open session, the ones that matter most first.
fn keys_here(own: bool, ended: bool, waiting: &[&PendingInfo], mode: &Mode) -> Vec<(&'static str, &'static str)> {
    let mut keys = if let Mode::Agents { .. } = mode {
        return vec![("↑↓", "pick"), ("⏎", "its conversation"), ("esc", "back")];
    } else if let Mode::Answer { .. } = mode {
        vec![("⏎", "next, or send"), ("1-9", "picks"), ("space", "ticks"), ("↑↓", "move"), ("esc", "later")]
    } else if !own {
        vec![("esc", "the session"), ("⏎", "fold, open"), ("[ ]", "the agent before, after"), ("ctrl-a", "all of them")]
    } else if ended {
        vec![("⏎", "resume with the prompt"), ("esc", "back"), ("↑↓", "scroll")]
    } else {
        match waiting.first().map(|p| p.question) {
            None => vec![
                ("⏎", "send"),
                ("esc", "back"),
                ("ctrl-c", "interrupt"),
                ("↑↓", "scroll"),
                ("ctrl-y", "copy"),
                ("ctrl-v", "select"),
            ],
            Some(true) => {
                vec![("⏎", "answer"), ("PgUp PgDn", "scroll"), ("esc", "back")]
            }
            Some(false) => vec![("⏎", "decide"), ("1 2", "choose"), ("esc", "back"), ("PgUp PgDn", "scroll")],
        }
    };
    keys.push(("?", "keys"));
    keys
}

/// The open session: its title line, its conversation, the prompts the node holds and those
/// sent from here, the box at the bottom and the keys under it.
#[allow(clippy::too_many_arguments)]
pub fn draw(
    f: &mut Frame,
    area: Rect,
    sc: &Screen,
    draft: &Draft,
    mode: &Mode,
    o: &OpenedSession,
    session: Option<&SessionInfo>,
    machine: &str,
    waiting: &[&PendingInfo],
    unfiled: bool,
    quota: Option<&QuotaInfo>,
    by: &str,
    trusted: bool,
    now_ms: i64,
) {
    let suggestion = session.map(|s| s.prompt_suggestion.as_str()).unwrap_or_default();
    let caps = session.map(|s| s.caps.clone()).unwrap_or_default();
    let own = sc.agent.is_none();
    let agent = sc.agents.iter().find(|a| Some(&a.id) == sc.agent.as_ref());
    // the conversation keeps a few lines however tall the box
    let room = (area.height as usize).saturating_sub(6).max(3);
    let mut bottom = if own {
        let size = (area.width as usize, room);
        let from = session.is_some_and(|s| s.launched_by.starts_with("session:"));
        input_box(sc, draft, waiting, mode, suggestion, session.is_none(), caps.dialogs, from, size)
    } else {
        agent_foot(agent, area.width as usize, now_ms)
    };
    bottom.truncate(room);
    let mut queued: Vec<Line<'static>> = sc
        .queued
        .iter()
        .map(|(_, text)| {
            let first = text.lines().next().unwrap_or_default();
            Line::from(vec![
                Span::styled("  ▹ ", t::soft()),
                Span::styled(t::cut(first, area.width as usize - 6), t::soft()),
            ])
        })
        .collect();
    if !queued.is_empty() {
        let head = "  queued, for when Claude is next idle (ctrl-u sends the first now, ctrl-k drops it)";
        queued.insert(0, Line::from(head).ink(t::dim()));
    }
    queued.truncate(4);
    if let Some(u) = session.and_then(|s| s.unfollowed.as_ref()).filter(|_| waiting.is_empty() && own) {
        queued.push(match trusted {
            true => Line::from(format!("  {} is trusted from the next start", folder_word(&u.folder))).ink(t::dim()),
            false => Line::from(format!("  {}: ctrl-s shows them", unfollowed_says(u))).ink(if u.changed {
                t::asks()
            } else {
                t::dim()
            }),
        });
    }
    // Asked in a line, and not while the box asks something.
    if unfiled && waiting.is_empty() && own {
        queued.push(Line::from("  no project yet: ctrl-g files it").ink(t::dim()));
    }
    let [title, rule, body, held, boxed, keys] = ratatui::layout::Layout::vertical([
        ratatui::layout::Constraint::Length(1),
        ratatui::layout::Constraint::Length(1),
        ratatui::layout::Constraint::Min(1),
        ratatui::layout::Constraint::Length(queued.len() as u16),
        ratatui::layout::Constraint::Length(bottom.len() as u16),
        ratatui::layout::Constraint::Length(1),
    ])
    .areas(area);
    if !t::painted() {
        f.render_widget(Paragraph::new("─".repeat(rule.width as usize)).style(t::rule()), rule);
    }
    f.render_widget(Paragraph::new(queued), held);
    f.render_widget(Paragraph::new(bottom), boxed);

    // The keys, with what goes on beside the talk at the right end, as it matters more than most of them.
    let running = session.map_or(0, super::state::running_shells);
    let at_work = agents_said(&sc.agents);
    let hint = |key: &str| Span::styled(if area.width < 100 { " ".into() } else { format!(" {key} ") }, t::dim());
    let mut right = Vec::new();
    if own && let Some(m) = session.and_then(|s| vocabulary::mode(&s.permission_mode)).filter(|_| waiting.is_empty()) {
        right.push(Span::styled(format!("{} {}", m.sign, m.said), t::works()));
        right.push(hint("shift+tab"));
    }
    if own && !at_work.is_empty() {
        right.push(Span::styled(format!(" {} {at_work}", t::wheel(now_ms)), t::works()));
        right.push(hint("ctrl-a"));
    }
    if own && running > 0 {
        right.push(Span::styled(format!(" {} {}", t::wheel(now_ms), super::state::shells(running)), t::works()));
        right.push(hint("ctrl-b"));
    }
    let room = (keys.width as usize).saturating_sub(right.iter().map(|s| s.width()).sum::<usize>() + 2);
    let left = t::keys(&keys_here(own, session.is_none(), waiting, mode), room);
    f.render_widget(Paragraph::new(t::ends(left.spans, right, keys.width as usize)), keys);

    // The title line: how it stands and what it is about, then what its stream says of it, as much as fits.
    let mut left = Vec::new();
    if let Some(a) = agent {
        left.push(Span::styled(format!(" {} ", agent_sign(a.state)), standing(a).1));
        left.push(Span::styled(a.name.clone(), t::strong()));
        let of = session.map(|s| s.title.clone()).filter(|t| !t.is_empty()).unwrap_or("its session".into());
        left.push(Span::styled(format!("  agent of {of}"), t::dim()));
    } else if let Some(s) = session {
        let state = super::view::stands(s, waiting.len(), now_ms);
        let sign = if state == SessionState::Working { t::wheel(now_ms).to_string() } else { state_sign(state) };
        left.push(Span::styled(format!(" {sign} "), t::state(state)));
        let place = short_path(&s.cwd);
        if s.title.is_empty() {
            left.push(Span::styled(place, t::strong()));
        } else {
            left.push(Span::styled(s.title.clone(), t::strong()));
            // Before the folder, which may be long.
            if !by.is_empty() {
                left.push(Span::styled(format!("  {by}"), t::soft()));
            }
            left.push(Span::styled(format!("  {place}"), t::dim()));
        }
    } else {
        left.push(Span::styled(format!(" {} ", state_sign(SessionState::Ended)), t::dim()));
        left.push(Span::styled(sc.session.clone(), t::strong()));
        left.push(Span::styled("  ended", t::dim()));
    }
    // Each with how much it matters: the least leaves first.
    let mut facts: Vec<(u8, String, Style)> = Vec::new();
    if !machine.is_empty() && own {
        facts.push((2, format!("{} {machine}", t::strokes(machine)), t::soft()));
    }
    if let Some(a) = agent {
        facts.push((1, format!("{} · {}", a.kind, a.model.trim_start_matches("claude-")), t::dim()));
    } else if let Some(s) = session
        && !s.claude_token.is_empty()
    {
        facts.push((4, format!("account {}", s.claude_token), t::dim()));
    }
    if own && let Some(q) = quota {
        let line = quota_short(q);
        let ink = if quota_state(q) == QuotaState::Spent { t::bad() } else { t::asks() };
        facts.push((0, format!("{} {}", line.who, line.says), ink));
    }
    if let Some((label, effort)) = &sc.model {
        facts.push((3, if effort.is_empty() { label.clone() } else { format!("{label} {effort}") }, t::dim()));
    }
    if let Some((used, max)) = sc.context
        && max > 0
    {
        let pct = used * 100 / max;
        facts.push((
            if pct >= 80 { 0 } else { 1 },
            format!("{pct}% context"),
            if pct >= 80 { t::bad() } else { t::soft() },
        ));
    }
    if sc.cost > 0.0 {
        facts.push((5, dollars(sc.cost), t::dim()));
    }
    if o.older_loading() {
        facts.push((0, format!("{} older lines", t::wheel(now_ms)), t::works()));
    }
    let width = title.width as usize;
    let wide = |facts: &[(u8, String, Style)]| facts.iter().map(|f| f.1.width() + 3).sum::<usize>();
    while wide(&facts) + 34 > width
        && let Some(least) = facts.iter().map(|f| f.0).max().filter(|p| *p > 0)
    {
        facts.retain(|f| f.0 != least);
    }
    let right = facts.into_iter().map(|(_, text, style)| Span::styled(format!("{text}   "), style)).collect();
    f.render_widget(Paragraph::new(t::ends(left, right, width)), title);

    // Beside the talk while any of them works, and when they are asked for.
    let picking = if let Mode::Agents { at } = mode { Some(*at) } else { None };
    let beside = own && area.width >= TEAM_FROM && (!at_work.is_empty() || picking.is_some());
    let [body, team] = ratatui::layout::Layout::horizontal([
        ratatui::layout::Constraint::Min(1),
        ratatui::layout::Constraint::Length(if beside { TEAM_WIDTH } else { 0 }),
    ])
    .areas(body);
    let width = body.width.saturating_sub(if beside { 4 } else { 3 }) as usize;
    if beside {
        let block = ratatui::widgets::Block::new().borders(ratatui::widgets::Borders::LEFT).border_style(t::rule());
        let inner = block.inner(team);
        f.render_widget(block, team);
        let all: Vec<(usize, Agent)> = in_order(&sc.agents).into_iter().map(|(d, a)| (d, a.clone())).collect();
        let (mut lines, sight) = team_lines(&all, picking, inner.width as usize, now_ms);
        // "2 at work", under the word for them.
        let count = at_work.replacen(" agents", "", 1).replacen(" agent", "", 1) + " ";
        let count = Span::styled(count, t::works());
        lines.insert(0, t::ends(vec![Span::styled(" agents", t::strong())], vec![count], inner.width as usize));
        lines.insert(1, Line::from(""));
        let skip = (sight.end + 2).saturating_sub(inner.height as usize);
        f.render_widget(Paragraph::new(lines.into_iter().skip(skip).collect::<Vec<_>>()), inner);
    }

    let working = own && session.is_some_and(|s| s.busy);
    let height = body.height as usize;
    // What follows the rows: prompts sent from here not yet in the transcript, and Claude at
    // work.
    let mut tail: Vec<Line<'static>> = Vec::new();
    for p in o.sending() {
        tail.push(Line::from(""));
        let lead = Span::styled(format!("{} ", t::PROMPT), t::dim());
        tail.extend(wrap_in(&[(p.text, t::soft())], width, lead, Span::raw("  ")));
        tail.push(Line::from("sent, not yet in the transcript").ink(t::dim()).right_aligned());
    }
    if working && waiting.is_empty() {
        tail.push(Line::from(""));
        // How long the turn has run and the tokens it has written, as Claude Code counts them
        // under its box (item 30).
        let progress = o.working().map(|p| {
            let took = elapsed((now_ms - p.since_ms).max(0) as u64);
            match p.output_tokens {
                Some(n) => format!("  {took}, {} tokens", amount(n)),
                None => format!("  {took}"),
            }
        });
        let progress = progress.unwrap_or_default();
        match session.and_then(|s| super::view::waits_now(s, now_ms)) {
            Some(_) => {
                let said = "Waits for its turn: others are answered first. It goes on by itself.";
                tail.push(Line::from(vec![
                    Span::styled(format!("{} ", state_sign(SessionState::Waits)), t::soft()),
                    Span::styled(said, t::soft()),
                    Span::styled(progress, t::dim()),
                ]));
            }
            None => tail.push(at_work_line(now_ms, progress)),
        }
    }
    if own && waiting.is_empty() && o.sending().is_empty() && session.is_some_and(|s| refused(s).is_some()) {
        tail.push(Line::from(""));
        tail.push(Line::from(vec![
            Span::styled("ctrl-r", t::strong()),
            Span::styled(" how it can go on: with more, as it is, or with another account", t::soft()),
        ]));
    }
    let tail: Vec<Line<'static>> = tail.into_iter().map(|l| placed(l, width, Span::raw("  "))).collect();

    if sc.rows == 0 {
        let mut lines = vec![
            Line::from("  Nothing here yet: the conversation appears as the session's transcript is written.")
                .ink(t::dim()),
        ];
        lines.extend(tail);
        f.render_widget(Paragraph::new(lines), body);
        return;
    }
    let view = o.view();
    let cwd = session.map(|s| s.cwd.clone()).unwrap_or_default();
    let of = Of { working, cwd: &cwd, agents: &sc.agents, agent: sc.agent.as_deref() };
    let n = sc.rows;
    let cursor = sc.cursor.min(n - 1);
    let mut memo: std::collections::HashMap<usize, Vec<Line<'static>>> = std::collections::HashMap::new();
    let mut lines_of = |i: usize| -> Vec<Line<'static>> {
        memo.entry(i)
            .or_insert_with(|| lines_at(&view, (i, n), |r| sc.expanded.contains(&r.key), of, width, now_ms))
            .clone()
    };
    let (mut tr, mut tl) = (sc.top_row.get().min(n - 1), sc.top_line.get());
    if sc.follow {
        // From the end, as many lines as fit above the tail.
        let mut need = height as isize - tail.len() as isize;
        let mut i = n;
        while i > 0 && need > 0 {
            i -= 1;
            need -= lines_of(i).len() as isize;
        }
        tr = i;
        tl = if need < 0 { (-need) as usize } else { 0 };
    } else {
        // Scroll by the lines asked for, across rows.
        let mut s = sc.scroll.replace(0);
        while s > 0 {
            if tl + 1 < lines_of(tr).len() {
                tl += 1;
            } else if tr + 1 < n {
                tr += 1;
                tl = 0;
            } else {
                break;
            }
            s -= 1;
        }
        while s < 0 {
            if tl > 0 {
                tl -= 1;
            } else if tr > 0 {
                tr -= 1;
                tl = lines_of(tr).len().saturating_sub(1);
            } else {
                break;
            }
            s += 1;
        }
        tl = tl.min(lines_of(tr).len().saturating_sub(1));
        // The cursor's row in sight: above the top, it starts the window; below the bottom,
        // it ends it, or starts it when it is taller.
        if cursor < tr {
            (tr, tl) = (cursor, 0);
        } else {
            let mut before = lines_of(tr).len().saturating_sub(tl);
            for i in tr + 1..cursor {
                before += lines_of(i).len();
                if before >= height {
                    break;
                }
            }
            let own = lines_of(cursor).len();
            if cursor > tr && before + 1 > height.saturating_sub(1) {
                if own >= height {
                    (tr, tl) = (cursor, 0);
                } else {
                    // back from the cursor's end by a window's lines
                    let mut need = height as isize - own as isize;
                    let mut i = cursor;
                    while i > 0 && need > 0 {
                        i -= 1;
                        need -= lines_of(i).len() as isize;
                    }
                    tr = i;
                    tl = if need < 0 { (-need) as usize } else { 0 };
                }
            }
        }
    }
    sc.scroll.set(0);
    sc.top_row.set(tr);
    sc.top_line.set(tl);
    // The window's lines, the cursor's row marked in the gutter.
    let mut out: Vec<Line<'static>> = Vec::new();
    let mut cursor_first = None;
    let mut cursor_last = None;
    let mut i = tr;
    let mut skip = tl;
    while i < n && out.len() < height {
        let gutter = Span::styled(format!("{} ", t::mark(i == cursor).content), t::place());
        let rows = lines_of(i);
        let total = rows.len();
        // The blank line over a row is not of it.
        for (k, l) in rows.into_iter().enumerate().skip(skip) {
            if out.len() >= height {
                break;
            }
            if i == cursor {
                cursor_first.get_or_insert(k);
                cursor_last = Some(k);
            }
            let apart = k == 0 && total > 1 && l.width() == 0;
            out.push(placed(l, width, if apart { Span::raw("  ") } else { gutter.clone() }));
        }
        if i == cursor && cursor_last.is_some_and(|k| k + 1 < total) {
            cursor_last = Some(cursor_last.unwrap());
            sc.below.set(true);
        } else if i == cursor {
            sc.below.set(false);
        }
        skip = 0;
        i += 1;
    }
    sc.above.set(cursor == tr && tl > 0 && cursor_first.is_some());
    if cursor_first.is_none() {
        sc.below.set(false);
    }
    if i >= n {
        for l in tail {
            if out.len() >= height {
                break;
            }
            out.push(l);
        }
    }
    f.render_widget(Paragraph::new(out), body);
}

#[cfg(test)]
mod tests {
    use super::*;
    use saarthi_core::Item;

    fn text(lines: &[Line]) -> Vec<String> {
        lines.iter().map(|l| l.spans.iter().map(|s| s.content.as_ref()).collect::<String>()).collect()
    }

    #[test]
    fn all_of_a_command_is_seen_before_it_is_allowed() {
        let bash = |command: &str| PendingInfo {
            id: "p".into(),
            tool_name: "Bash".into(),
            kind: ToolKind::Shell,
            summary: command.into(),
            ..Default::default()
        };
        let asks = |p: &PendingInfo| text(&asked_to_allow(p, 40));
        assert_eq!(asks(&bash("ls")), ["Allow Bash?", "  ls"]);
        assert_eq!(asks(&bash("git status\nrm -rf ~/work\n")), ["Allow Bash?", "1 git status", "2 rm -rf ~/work"]);
        let off = PendingInfo { sandbox_off: true, about: "Look".into(), ..bash("ls") };
        let off = asks(&off);
        assert!(off[0].contains("sandbox is off") && off[1] == "Allow Bash without its sandbox?", "{off:?}");
        assert_eq!(off[3], "  Claude: “Look”");
        // One long line is as many of the pane, none of them with a number of its own.
        assert_eq!(asks(&bash(&"x".repeat(90))).concat().matches('x').count(), 90);

        let sc = Screen::default();
        let long: Vec<String> = (1..=30).map(|n| format!("echo {n}")).collect();
        let p = bash(&long.join("\n"));
        let draw = |room| text(&read_to_allow(&sc.asked, &p.id, asked_to_allow(&p, 40), 40, room));
        let first = draw(11);
        assert_eq!((first.len(), first[10].as_str()), (11, "21 more lines · pgdn goes on"));
        assert!(sc.asked.borrow().seen.is_none());
        sc.asked.borrow_mut().top = 9;
        assert_eq!(draw(11)[1], "10 echo 10");
        sc.asked.borrow_mut().top = 99;
        let last = draw(11);
        assert_eq!((last[9].as_str(), last[10].as_str()), ("30 echo 30", "that is all of it · pgup goes back"));
        assert!(sc.asked.borrow().seen.is_some(), "and it stays so when one goes back");
        sc.asked.borrow_mut().top = 0;
        draw(11);
        assert!(sc.asked.borrow().seen.is_some());
        // Another is another.
        read_to_allow(&sc.asked, "q", asked_to_allow(&p, 40), 40, 11);
        assert!(sc.asked.borrow().seen.is_none());
    }

    #[test]
    fn words_wrap_with_their_lead_and_long_words_are_cut() {
        let l = wrap_in(&[("one two three four".into(), Style::new())], 12, Span::raw("❯ "), Span::raw("  "));
        assert_eq!(text(&l), vec!["❯ one two", "  three four"]);
        let l = wrap_in(&[("abcdefghijklmnop".into(), Style::new())], 10, Span::raw(""), Span::raw(""));
        assert_eq!(text(&l), vec!["abcdefghij", "klmnop"]);
        let l = wrap_in(&[("a\nb".into(), Style::new())], 20, Span::raw("│ "), Span::raw("│ "));
        assert_eq!(text(&l), vec!["│ a", "│ b"]);
    }

    /// The letters of each line, without the air at its end.
    fn letters(text: &str, width: usize) -> Vec<String> {
        let lines = markdown(text, width);
        assert!(lines.iter().all(|l| l.width() <= width), "{lines:?}");
        lines.iter().map(|l| l.to_string().trim_end().to_string()).collect()
    }

    #[test]
    fn a_table_has_columns_where_they_fit_and_rows_where_not() {
        let text = "| file | lines | what it does |\n|---|---:|---|\n| `queue.rs` | 412 | keeps the parts until they are **sent** |\n| old.rs | 9 | reads the old format |";
        let wide = [
            "file      lines  what it does",
            &"─".repeat(60),
            "queue.rs    412  keeps the parts until they are sent",
            "old.rs        9  reads the old format",
        ];
        assert_eq!(letters(text, 60), wide);
        let narrow = [
            "file      lines  what it does",
            &"─".repeat(36),
            "queue.rs    412  keeps the parts",
            "                 until they are sent",
            "old.rs        9  reads the old",
            "                 format",
        ];
        assert_eq!(letters(text, 36), narrow);
        let rows = [
            "file      queue.rs",
            "lines     412",
            "what it   keeps the",
            "does      parts until",
            "          they are sent",
            &"─".repeat(24),
            "file      old.rs",
            "lines     9",
            "what it   reads the old",
            "does      format",
        ];
        assert_eq!(letters(text, 24), rows);
    }

    #[test]
    fn markdown_becomes_lines_and_a_tool_shows_the_first_lines_of_its_output() {
        let md = markdown("# Head\n- one\n```\ncode\n```", 40);
        assert_eq!(
            text(&md),
            vec!["Head".to_string(), "".into(), "• one".into(), "".into(), format!(" code{}", " ".repeat(35))]
        );
        let row = Row {
            kind: RowKind::Shown,
            key: "1".into(),
            item: Item {
                role: Role::Tool,
                kind: ToolKind::Shell,
                tool: "Bash".into(),
                text: "cargo test".into(),
                result: Some(ToolResult { text: "a\nb\nc\nd\ne".into(), ..Default::default() }),
                ..Default::default()
            },
            turn_start: 1,
            open: false,
            summary: None,
            steps: None,
            thread: saarthi_core::rows::Thread::Out,
            like: Vec::new(),
            caption_ms: None,
        };
        assert_eq!(
            text(&row_lines(&row, false, Of::default(), Joined::default(), 40, 0)),
            vec!["", "$ Ran cargo test", "  a", "  b", "  c", "  … 2 more lines ⏎"]
        );
        assert_eq!(text(&row_lines(&row, true, Of::default(), Joined::default(), 40, 0)).len(), 7);
        let between = Joined { before: true, after: true };
        assert_eq!(text(&row_lines(&row, false, Of::default(), between, 40, 0))[..2], ["$ Ran cargo test", "│ a"]);
        let failed = Item { result: Some(ToolResult { error: true, ..Default::default() }), ..row.item.clone() };
        let line = &text(&row_lines(&Row { item: failed, ..row }, false, Of::default(), between, 40, 0))[0];
        assert_eq!(line, &format!("$ Ran cargo test{}failed", " ".repeat(18)), "how it came out is at the end");
    }

    /// What these three came to is in the drawing of them (item 25).
    #[test]
    fn a_question_a_todo_list_and_a_subagent_are_drawn_with_what_they_came_to() {
        let call = |kind: ToolKind, text: &str, detail: &str| Item {
            role: Role::Tool,
            kind,
            tool: format!("{kind:?}"),
            text: text.into(),
            detail: Some(detail.into()),
            ..Default::default()
        };
        let row = |item: Item, result: Option<&str>| Row {
            kind: RowKind::Shown,
            key: "1".into(),
            item: Item { result: result.map(|t| ToolResult { text: t.into(), ..Default::default() }), ..item },
            turn_start: 1,
            open: false,
            summary: None,
            steps: None,
            thread: saarthi_core::rows::Thread::Out,
            like: Vec::new(),
            caption_ms: None,
        };
        let asked = Question {
            question: "Who?".into(),
            header: "Principal".into(),
            multi_select: false,
            options: vec!["Machine".into(), "User".into()],
            descriptions: vec!["per backend".into(), String::new()],
        };
        let ask = Item { questions: vec![asked], ..call(ToolKind::Ask, "Who?", "") };
        let open = text(&row_lines(&row(ask.clone(), None), false, Of::default(), Joined::default(), 60, 0));
        assert_eq!(
            open[2..],
            ["  Principal: Who?", "    1. Machine: per backend", "    2. User", "  waiting for an answer"]
        );
        let done = text(&row_lines(
            &row(ask, Some(r#"User has answered your questions: "Who?"="User". You can now continue."#)),
            false,
            Of::default(),
            Joined::default(),
            60,
            0,
        ));
        assert_eq!(done[2..], ["  Principal: Who?", "    1. Machine: per backend", "  ✓ 2. User"]);
        let todo = text(&row_lines(
            &row(call(ToolKind::Todo, "2 todos", "[x] read\n[~] write\n[ ] test"), Some("ok")),
            false,
            Of::default(),
            Joined::default(),
            60,
            0,
        ));
        assert_eq!(todo[2..], ["  ✓ read", "  ▸ write", "  ☐ test"]);
        let report = (1..=12).map(|k| format!("line {k}")).collect::<Vec<_>>().join("\n\n");
        let agent = text(&row_lines(
            &row(call(ToolKind::Agent, "Find it", "the prompt"), Some(&report)),
            false,
            Of::default(),
            Joined::default(),
            60,
            0,
        ));
        assert!(agent.contains(&"  line 1".to_string()) && agent.last().unwrap().contains("more lines ⏎"), "{agent:?}");
    }
}
