//! Drawing a session open full screen (ADR-0083), the way Claude Code's terminal shows a
//! conversation and the app follows it: the person's prompts as `❯` on a band, Claude's
//! replies after `⏺` as Markdown, a tool call as `⏺` and what it did with `⎿` and the first
//! lines of its output under it, thinking as `✻`, a finished turn folded under its line, and
//! the prompt box at the bottom (or, while a request waits, the request's box). Rows come
//! from the core's view; text is wrapped here, so each row's height is known and the window
//! scrolls by lines, through a row taller than itself too.

use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::{Color, Modifier, Style, Stylize};
use ratatui::text::{Line, Span};
use ratatui::widgets::Paragraph;
use saarthi_core::agents::{agent_sign, agent_word, agent_works, agents_said, in_order};
use saarthi_core::format::{ago, amount, dollars, elapsed};
use saarthi_core::markdown::{BlockKind, markdown_blocks, markdown_spans};
use saarthi_core::opened::OpenedSession;
use saarthi_core::rows::{Row, RowKind};
use saarthi_core::vocabulary::{self, verb};
use saarthi_core::{Agent, AgentState, Item, Role, Sender, ToolKind, ToolResult};
use saarthi_proto::event::v1::{PendingRequest, Session};
use unicode_width::UnicodeWidthChar;

use super::state::{Mode, Question, Screen};
use super::view::ACCENT;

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
            BlockKind::Paragraph => {
                out.extend(wrap(&spans(&b.text, Style::new()), width, Span::raw(""), Span::raw("")))
            }
            BlockKind::Heading => {
                out.extend(wrap(&spans(&b.text, Style::new().bold()), width, Span::raw(""), Span::raw("")))
            }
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

/// Lines of a tool call's own input shown before it is opened.
const HEADLINE_LINES: usize = 3;
/// Lines of a tool's output shown under it before it is opened, as Claude Code shows them.
const PREVIEW_LINES: usize = 3;
/// Lines of a diff shown at once, as Claude Code shows an edit.
const DIFF_LINES: usize = 12;
/// The band a prompt of the person's sits on.
const BAND: Color = Color::Indexed(236);

/// `n` more lines, as Claude Code says it.
fn more(n: usize, width: usize) -> Vec<Line<'static>> {
    plain(&format!("… +{n} line{} (⏎ to expand)", if n == 1 { "" } else { "s" }), Style::new().dim(), width, "     ")
}

/// What a tool returned, under its call: `⎿` and its first lines, or an error's in red.
fn output(r: &ToolResult, open: bool, width: usize) -> Vec<Line<'static>> {
    let text = r.text.trim_end();
    let style = if r.error { Style::new().fg(Color::Red) } else { Style::new().dim() };
    let mut out = Vec::new();
    let mut lines = text.lines();
    let first = lines.next().unwrap_or(if r.error { "failed" } else { "(no output)" });
    out.extend(wrap(&[(first.to_string(), style)], width, Span::raw("  ⎿  ").dim(), Span::raw("     ")));
    let rest: Vec<&str> = lines.collect();
    let shown = if open { WHOLE_LINES } else { PREVIEW_LINES.saturating_sub(1) };
    for l in rest.iter().take(shown) {
        out.extend(plain(l, style, width, "     "));
    }
    if rest.len() > shown {
        out.extend(more(rest.len() - shown, width));
    }
    out
}

/// Lines of a message shown before it is opened: what it says first.
const MESSAGE_LINES: usize = 3;

fn agent_color(state: AgentState) -> Color {
    match state {
        s if agent_works(s) => ACCENT,
        AgentState::Failed | AgentState::Limit => Color::Red,
        _ => Color::DarkGray,
    }
}

/// How an agent stands, in words and colour: one at work that has been silent for long may be over.
fn standing(a: &Agent) -> (String, Color) {
    if a.silent {
        return ("not heard of".into(), Color::Yellow);
    }
    (agent_word(a.state), agent_color(a.state))
}

/// `text` cut to `width` columns.
fn cut(text: &str, width: usize) -> String {
    if text.chars().map(|c| c.width().unwrap_or(0)).sum::<usize>() <= width {
        return text.to_string();
    }
    let mut used = 0;
    let fits = |c: &char| {
        used += c.width().unwrap_or(0);
        used < width
    };
    text.chars().take_while(fits).chain(['…']).collect()
}

/// Two ends of a line, the first cut to leave room for the second.
fn ends(lead: Span<'static>, left: &str, style: Style, right: Span<'static>, width: usize) -> Line<'static> {
    let room = width.saturating_sub(lead.width() + right.width() + 2);
    let left = Span::styled(cut(left, room), style);
    let gap = width.saturating_sub(lead.width() + left.width() + right.width());
    Line::from(vec![lead, left, Span::raw(" ".repeat(gap)), right])
}

/// Where an agent was started: what for, and how it stands now.
fn started(a: &Agent, width: usize) -> Line<'static> {
    let (word, c) = standing(a);
    let style = if agent_works(a.state) { Style::new() } else { Style::new().dim() };
    let lead = Span::raw(format!("{} ", agent_sign(a.state))).fg(c);
    ends(lead, &a.name, style, Span::raw(word).fg(c), width)
}

/// Whose message it is, and whether it went from here: in the talk its agent's name says it; in an agent's own
/// conversation it is whoever started that, or it itself.
fn whose(i: &Item, agents: &[Agent], of: Option<&str>) -> (&'static str, String) {
    let m = i.message.clone().unwrap_or_default();
    let name = |id: &str| agents.iter().find(|a| a.id == id).map(|a| a.name.clone()).unwrap_or("An agent".into());
    match (m.from, of) {
        (Sender::Session, _) => ("← ", "Another session".into()),
        (Sender::Agent, Some(own)) if m.agent == own => ("→ ", if m.report { "Its report" } else { "It wrote" }.into()),
        (Sender::Agent, _) => ("← ", name(&m.agent)),
        (Sender::Parent, Some(own)) if m.agent == own => {
            let by = agents.iter().find(|a| a.id == own).and_then(|a| agents.iter().find(|b| b.id == a.parent));
            ("← ", by.map_or("Claude asked".into(), |b| format!("{} asked", b.name)))
        }
        (Sender::Parent, _) => ("→ ", name(&m.agent)),
    }
}

fn message(i: &Item, agents: &[Agent], of: Option<&str>, open: bool, width: usize) -> Vec<Line<'static>> {
    let (arrow, who) = whose(i, agents, of);
    let mut out = vec![Line::from(vec![Span::raw(arrow).fg(ACCENT), Span::raw(cut(&who, width - 2)).bold()])];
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
        out.extend(plain(
            &format!("… {} more line{} (⏎)", n - shown, if n - shown == 1 { "" } else { "s" }),
            Style::new().dim(),
            width,
            "  ",
        ));
    }
    // It did not go.
    if let Some(r) = i.result.as_ref().filter(|r| r.error) {
        out.extend(output(r, open, width));
    }
    out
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

/// A row's lines, without the cursor's gutter.
fn row_lines(r: &Row, open: bool, of: Of, width: usize, now_ms: i64) -> Vec<Line<'static>> {
    let Of { working, cwd, agents, agent } = of;
    let mut out = Vec::new();
    if let Some(ms) = r.caption_ms {
        out.push(Line::from(format!("── {} ──", ago(ms, now_ms))).dim().centered());
    }
    let dot = |c: Color| Span::raw("⏺ ").fg(c);
    if r.kind == RowKind::Header {
        let s = r.summary.clone().unwrap_or(saarthi_core::rows::TurnSummary {
            finished: true,
            worked: String::new(),
            parts: Vec::new(),
            failed: 0,
        });
        let mut spans = vec![Span::raw("✻ ").fg(ACCENT)];
        if working && !s.finished {
            spans.push(Span::raw("Working…").fg(ACCENT).italic());
        } else {
            spans.push(Span::raw(format!("Worked for {}", s.worked)).dim());
        }
        for p in &s.parts {
            spans.push(Span::raw(format!(" · {p}")).dim());
        }
        if s.failed > 0 {
            spans.push(Span::raw(format!(" · {} failed", s.failed)).fg(Color::Red));
        }
        if !r.open {
            spans.push(Span::raw("  (⏎ for every step)").dim());
        }
        out.push(Line::from(""));
        out.push(Line::from(spans));
        return out;
    }
    let item = &r.item;
    match item.role {
        Role::User => {
            out.push(Line::from(""));
            let lines = wrap(
                &[(item.text.clone(), Style::new().fg(Color::White).bg(BAND))],
                width,
                Span::raw("❯ ").fg(ACCENT).bold().bg(BAND),
                Span::raw("  ").bg(BAND),
            );
            // the band runs the window's width
            out.extend(lines.into_iter().map(|mut l| {
                let pad = width.saturating_sub(l.width());
                l.push_span(Span::raw(" ".repeat(pad)).bg(BAND));
                l
            }));
        }
        Role::Assistant => {
            out.push(Line::from(""));
            let md = markdown(&item.text, width.saturating_sub(2));
            for (k, l) in md.into_iter().enumerate() {
                let mut spans = vec![if k == 0 { dot(Color::White) } else { Span::raw("  ") }];
                spans.extend(l.spans);
                out.push(Line::from(spans));
            }
        }
        Role::Thinking => {
            out.push(Line::from(""));
            out.push(Line::from(vec![Span::raw("✻ ").dim(), Span::raw("Thinking…").dim().italic()]));
            if open {
                out.extend(whole(&item.text, Style::new().dim().italic(), width));
            }
        }
        // The line an agent was started at says how it stands; its report comes as a message, but for one that
        // was waited for, whose report is what the call returned.
        Role::Tool if agents.iter().any(|a| a.call == item.id) => {
            let a = agents.iter().find(|a| a.call == item.id).expect("just found");
            out.push(Line::from(""));
            out.push(started(a, width));
            if let Some(res) = item.result.as_ref().filter(|r| !r.text.starts_with("Async agent launched")) {
                out.extend(report(res, width));
            }
        }
        Role::Tool => {
            out.push(Line::from(""));
            let headline = match item.text.strip_prefix(&format!("{}/", cwd.trim_end_matches('/'))) {
                Some(rel) if !cwd.is_empty() => rel.to_string(),
                _ => item.text.clone(),
            };
            let color = match &item.result {
                Some(res) if res.error => Color::Red,
                Some(_) => Color::Green,
                None => Color::DarkGray,
            };
            let verb = verb(item.kind, &item.tool);
            let lead = Span::raw("⏺ ").fg(color);
            let mut call = wrap(
                &[(format!("{verb} "), Style::new().bold()), (headline, Style::new())],
                width,
                lead,
                Span::raw("  "),
            );
            // A long call folds to its first lines until opened, as the app folds it.
            if !open && call.len() > HEADLINE_LINES {
                call.truncate(HEADLINE_LINES);
                if let Some(l) = call.last_mut() {
                    l.push_span(Span::raw(" …").dim());
                }
            }
            out.extend(call);
            // Three tools drawn as Claude Code draws them (item 25); their results are in the
            // drawing, not under it.
            match item.kind {
                ToolKind::Ask => {
                    out.extend(questions(&item.questions, item.result.as_ref().map(|res| res.text.as_str()), width));
                    return out;
                }
                ToolKind::Todo => {
                    out.extend(todos(item.detail.as_deref().unwrap_or_default(), width));
                    return out;
                }
                _ => {}
            }
            if open && let Some(d) = &item.detail {
                out.extend(whole(d, Style::new().dim(), width));
            }
            // A subagent's report, longer folded than a tool's output: it is what it found.
            if item.kind == ToolKind::Agent
                && let Some(res) = &item.result
                && !open
            {
                out.extend(report(res, width));
                return out;
            }
            if let Some(res) = &item.result {
                match &res.diff {
                    // An edit shows its diff at once, as Claude Code shows it.
                    Some(d) => {
                        out.extend(plain(&diff_summary(d), Style::new().dim(), width, "  ⎿  "));
                        let lines: Vec<&str> = d.lines().collect();
                        let shown = if open { WHOLE_LINES } else { DIFF_LINES };
                        out.extend(diff(&lines.iter().take(shown).copied().collect::<Vec<_>>().join("\n"), width));
                        if lines.len() > shown {
                            out.extend(more(lines.len() - shown, width));
                        }
                    }
                    None => out.extend(output(res, open, width)),
                }
            }
        }
        Role::Output => {
            out.extend(output(&ToolResult { text: item.text.clone(), ..Default::default() }, open, width));
        }
        Role::Compaction => {
            out.push(Line::from(""));
            out.push(Line::from(vec![
                Span::raw("✻ ").dim(),
                Span::raw("Conversation compacted").dim(),
                Span::raw("  (⏎ for its summary)").dim(),
            ]));
            if open {
                out.extend(markdown(&item.text, width.saturating_sub(4)).into_iter().map(|l| {
                    let mut spans = vec![Span::raw("    ")];
                    spans.extend(l.spans);
                    Line::from(spans)
                }));
            }
        }
        Role::Message => {
            out.push(Line::from(""));
            out.extend(message(item, agents, agent, open, width));
        }
        Role::System => out.extend(plain(&item.text, Style::new().dim(), width, "  ⎿  ")),
        Role::Stopped => {
            out.push(Line::from(""));
            out.extend(wrap(
                &[(item.text.to_uppercase(), Style::new().fg(Color::Red))],
                width,
                dot(Color::Red),
                Span::raw("  "),
            ));
            // The error's own words.
            if let Some(why) = &item.detail {
                out.extend(plain(why, Style::new().fg(Color::Red), width, "  ⎿  "));
            }
        }
        Role::Turn => out.push(Line::from(item.text.clone()).dim().right_aligned()),
    }
    out
}

/// The end of a conversation, as many lines as `want` (or all it has), oldest first, drawn
/// as the open session draws it with every row folded: the Agents tab's preview (phase
/// PHS-20261214-rk9bm8 item 12). Claude at work shows after the last row.
pub fn tail_lines(
    o: &OpenedSession,
    session: Option<&Session>,
    width: usize,
    want: usize,
    now_ms: i64,
) -> Vec<Line<'static>> {
    let view = o.view();
    let working = session.is_some_and(super::state::busy);
    let cwd = session.map(|s| s.cwd.clone()).unwrap_or_default();
    let agents = o.agents();
    let of = Of { working, cwd: &cwd, agents: &agents, agent: None };
    let mut tail: Vec<Line<'static>> = Vec::new();
    if working {
        tail.push(Line::from(""));
        tail.push(Line::from(vec![Span::raw("✻ ").fg(ACCENT), Span::raw("Working…").fg(ACCENT).italic()]));
    }
    let mut out: Vec<Line<'static>> = Vec::new();
    let mut i = view.len() as usize;
    while i > 0 && out.len() + tail.len() < want {
        i -= 1;
        let Some(r) = view.rows(i as u32, 1).pop() else { break };
        let mut lines = row_lines(&r, false, of, width, now_ms);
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

/// What a call asks, with the options, those picked marked ✔ once `result` has the answers, or a note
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
        out.extend(wrap(&[(head, Style::new().bold())], width, Span::raw("  ⎿  ").dim(), Span::raw("     ")));
        for (i, (label, desc)) in q.options.iter().zip(&q.descriptions).enumerate() {
            let chosen = picked.iter().any(|p| p == label);
            let (mark, style) =
                if chosen { ("✔ ", Style::new().fg(Color::Green).bold()) } else { ("  ", Style::new().dim()) };
            let text = if desc.is_empty() || desc == label {
                format!("{}. {label}", i + 1)
            } else {
                format!("{}. {label} — {desc}", i + 1)
            };
            out.extend(wrap(
                &[(text, style)],
                width,
                Span::styled(format!("     {mark}"), style),
                Span::raw("       "),
            ));
        }
        // an answer in the person's own words, not one of the options
        for own in picked.iter().filter(|p| !q.options.contains(p)) {
            out.extend(wrap(
                &[(own.clone(), Style::new().fg(Color::Green).bold())],
                width,
                Span::raw("     ✔ ").fg(Color::Green),
                Span::raw("       "),
            ));
        }
    }
    if result.is_none() {
        out.push(Line::from(vec![Span::raw("     "), Span::raw("waiting for an answer").fg(Color::Yellow).italic()]));
    }
    out
}

/// TodoWrite's list as Claude Code shows it: ☒ done, ◼ under way, ☐ to do.
fn todos(detail: &str, width: usize) -> Vec<Line<'static>> {
    detail
        .lines()
        .enumerate()
        .flat_map(|(k, l)| {
            let (mark, text, style) = if let Some(t) = l.strip_prefix("[x] ") {
                ("☒ ", t, Style::new().dim().add_modifier(Modifier::CROSSED_OUT))
            } else if let Some(t) = l.strip_prefix("[~] ") {
                ("◼ ", t, Style::new().bold())
            } else {
                ("☐ ", l.strip_prefix("[ ] ").unwrap_or(l), Style::new())
            };
            let lead = if k == 0 { "  ⎿  " } else { "     " };
            wrap(
                &[(text.to_string(), style)],
                width,
                Span::styled(format!("{lead}{mark}"), style),
                Span::raw("       "),
            )
        })
        .collect()
}

/// Lines of a subagent's report shown before it is opened.
const REPORT_LINES: usize = 8;

/// A subagent's report under its call, its first lines as Markdown.
fn report(res: &ToolResult, width: usize) -> Vec<Line<'static>> {
    if res.error {
        return output(res, false, width);
    }
    let md = markdown(res.text.trim(), width.saturating_sub(5));
    let n = md.len();
    let mut out: Vec<Line<'static>> = md
        .into_iter()
        .take(REPORT_LINES)
        .enumerate()
        .map(|(k, l)| {
            let mut spans = vec![Span::raw(if k == 0 { "  ⎿  " } else { "     " }).dim()];
            spans.extend(l.spans);
            Line::from(spans)
        })
        .collect();
    if n > REPORT_LINES {
        out.extend(more(n - REPORT_LINES, width));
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
        return r.summary.as_ref().map(|s| format!("✻ Worked for {}", s.worked)).unwrap_or_default();
    }
    let i = &r.item;
    match i.role {
        Role::User => format!("❯ {}", i.text),
        Role::Message => i.text.clone(),
        Role::Tool => {
            let mut t = format!("⏺ {} {}", verb(i.kind, &i.tool), i.text);
            if let Some(res) = &i.result {
                t.push('\n');
                t.push_str(res.diff.as_deref().unwrap_or(&res.text));
            }
            t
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

/// "Updated · +2 −1", from a diff's lines.
fn diff_summary(d: &str) -> String {
    let (add, del) = d.lines().fold((0, 0), |(a, m), l| {
        if l.starts_with('+') && !l.starts_with("+++") {
            (a + 1, m)
        } else if l.starts_with('-') && !l.starts_with("---") {
            (a, m + 1)
        } else {
            (a, m)
        }
    });
    format!("Updated · +{add} −{del}")
}

fn whole(text: &str, style: Style, width: usize) -> Vec<Line<'static>> {
    text.lines().take(WHOLE_LINES).flat_map(|l| plain(l, style, width, "     ")).collect()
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

/// A question as Claude Code asks it: the question, each option numbered with its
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
    out.extend(wrap(
        &[(q.question.clone(), Style::new().bold()), (count, Style::new().dim())],
        width,
        Span::raw(""),
        Span::raw(""),
    ));
    out.push(Line::from(""));
    for (i, (label, desc)) in q.options.iter().zip(&q.descriptions).enumerate() {
        let on = i == cursor;
        let tick = if q.multi_select {
            if picks.get(at).is_some_and(|p| p.contains(&i)) { "[x] " } else { "[ ] " }
        } else {
            ""
        };
        let style = if on { Style::new().fg(ACCENT).bold() } else { Style::new() };
        out.extend(wrap(
            &[(format!("{}. {tick}{label}", i + 1), style)],
            width,
            Span::styled(if on { "❯ " } else { "  " }, style),
            Span::raw("     "),
        ));
        if !desc.is_empty() {
            out.extend(plain(desc, Style::new().dim(), width, "     "));
        }
    }
    let typing = cursor == q.options.len();
    let typed = own.get(at).cloned().unwrap_or_default();
    let style = if typing { Style::new().fg(ACCENT).bold() } else { Style::new().dim() };
    let mut pieces = vec![(format!("{}. ", q.options.len() + 1), style)];
    if typed.is_empty() && !typing {
        pieces.push(("Type your own answer".into(), Style::new().dim()));
    } else {
        pieces.push((typed, Style::new()));
        if typing {
            pieces.push(("▏".into(), Style::new().fg(ACCENT)));
        }
    }
    out.extend(wrap(&pieces, width, Span::styled(if typing { "❯ " } else { "  " }, style), Span::raw("     ")));
    out.push(Line::from(""));
    let keys = if q.multi_select {
        "↑↓ move · space or a number ticks · ⏎ next · esc back"
    } else {
        "↑↓ move · a number or ⏎ picks · esc back"
    };
    out.push(Line::from(keys).dim());
    out
}

/// The box at the bottom: the prompt being typed, as in Claude Code, or a request of the
/// session's waiting for an answer.
fn input_box(
    sc: &Screen,
    waiting: &[&PendingRequest],
    mode: &Mode,
    suggestion: &str,
    ended: bool,
    here: bool,
    width: usize,
) -> Vec<Line<'static>> {
    let inner = width.saturating_sub(4);
    let edge = |l: &str, r: &str, c: Color| {
        Line::from(Span::raw(format!("{l}{}{r}", "─".repeat(width.saturating_sub(2)))).fg(c))
    };
    let side = |l: Line<'static>, c: Color| {
        let pad = inner.saturating_sub(l.width());
        let mut spans = vec![Span::raw("│ ").fg(c)];
        spans.extend(l.spans);
        spans.push(Span::raw(" ".repeat(pad)));
        spans.push(Span::raw(" │").fg(c));
        Line::from(spans)
    };
    let mut out = Vec::new();
    // A question: answered in the box, as it is asked, or shown there before the first key.
    let question = waiting.first().filter(|p| p.kind() == saarthi_proto::event::v1::PendingKind::Question);
    let answering = match mode {
        Mode::Answer { pending, questions, at, cursor, picks, own, .. }
            if question.is_some_and(|p| &p.id == pending) =>
        {
            Some(question_lines(questions, *at, *cursor, picks, own, inner))
        }
        _ => None,
    };
    if let Some(p) = question {
        let lines = answering.unwrap_or_else(|| {
            let qs = saarthi_core::lists::questions_of(&p.tool_input_json);
            let picks = vec![Default::default(); qs.len()];
            let own = vec![String::new(); qs.len()];
            question_lines(&qs, 0, 0, &picks, &own, inner)
        });
        let c = Color::Yellow;
        out.push(edge("╭", "╮", c));
        for l in lines {
            out.push(side(l, c));
        }
        out.push(edge("╰", "╯", c));
        return out;
    }
    // A question the transcript shows open, the hub holding none (item 26): in the box as it is
    // answered, else as it was asked; said to be the terminal's when keys cannot reach it.
    if waiting.is_empty()
        && let Some(qs) = &sc.open_question
    {
        let lines = match mode {
            Mode::Answer { pending, questions, at, cursor, picks, own, .. } if pending.is_empty() => {
                question_lines(questions, *at, *cursor, picks, own, inner)
            }
            _ => {
                let picks = vec![Default::default(); qs.len()];
                let own = vec![String::new(); qs.len()];
                question_lines(qs, 0, 0, &picks, &own, inner)
            }
        };
        let c = Color::Yellow;
        out.push(edge("╭", "╮", c));
        for l in lines {
            out.push(side(l, c));
        }
        if !here {
            out.push(side(
                Line::from("Answer it at its terminal: this session is not under saarthi run.").fg(Color::Yellow),
                c,
            ));
        }
        out.push(edge("╰", "╯", c));
        return out;
    }
    if let Some(p) = waiting.first() {
        let c = Color::Yellow;
        out.push(edge("╭", "╮", c));
        let question = p.kind() == saarthi_proto::event::v1::PendingKind::Question;
        for l in wrap(&[(super::state::summary(p), Style::new().bold())], inner, Span::raw(""), Span::raw("")) {
            out.push(side(l, c));
        }
        out.push(side(Line::from(if question { "Claude has a question." } else { "Do you want to proceed?" }), c));
        let choices = if question {
            ["Answer it", "Decline, and tell Claude what to do instead"]
        } else {
            ["Yes", "No, and tell Claude what to do differently"]
        };
        for (k, text) in choices.iter().enumerate() {
            let on = sc.choice.min(1) == k;
            let l = Line::from(vec![
                Span::raw(if on { "❯ " } else { "  " }).fg(ACCENT),
                Span::raw(format!("{}. {text}", k + 1)),
            ]);
            out.push(side(if on { l.fg(ACCENT) } else { l }, c));
        }
        out.push(edge("╰", "╯", c));
        return out;
    }
    let c = Color::DarkGray;
    out.push(edge("╭", "╮", c));
    let typed = if sc.draft.is_empty() && !suggestion.is_empty() {
        // Claude Code's suggested next prompt, dim, for Tab to take (EXP-20261209-krtvaq)
        vec![Line::from(vec![
            Span::raw("> ").bold(),
            Span::raw("▏").fg(ACCENT),
            Span::raw(suggestion.to_string()).dim().italic(),
            Span::raw("  (tab to take)").dim(),
        ])]
    } else if sc.draft.is_empty() {
        let hint = if ended { "it ended: a prompt resumes it here" } else { "type a prompt for Claude" };
        vec![Line::from(vec![Span::raw("> ").bold(), Span::raw("▏").fg(ACCENT), Span::raw(hint).dim()])]
    } else {
        let mut lines = wrap(&[(sc.draft.clone(), Style::new())], inner, Span::raw("> ").bold(), Span::raw("  "));
        if let Some(l) = lines.last_mut() {
            l.push_span(Span::raw("▏").fg(ACCENT));
        }
        let skip = lines.len().saturating_sub(6);
        lines.into_iter().skip(skip).collect()
    };
    for l in typed {
        out.push(side(l, c));
    }
    out.push(edge("╰", "╯", c));
    out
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
        let gutter = if on { "▌" } else { " " };
        let pad = "  ".repeat((*depth).min(4));
        let lead = Span::raw(format!("{gutter}{pad}{} ", agent_sign(a.state)));
        let lead = if on { lead.fg(ACCENT) } else { lead.fg(standing(a).1) };
        let ran = if agent_works(a.state) { now_ms } else { a.since_ms } - a.started_ms;
        let took = Span::raw(format!("{} ", elapsed(ran.max(0) as u64))).dim();
        out.push(ends(lead, &a.name, Style::new().bold(), took, width));
        let room = width.saturating_sub(pad.len() + 4);
        let (said, style) = match a.state {
            AgentState::Failed | AgentState::Limit if !a.error.is_empty() => {
                (a.error.lines().next().unwrap_or_default().to_string(), Style::new().fg(Color::Red))
            }
            _ if a.silent => (format!("not heard of since: {}", a.doing), Style::new().fg(Color::Yellow)),
            AgentState::Working if !a.doing.is_empty() => (a.doing.clone(), Style::new()),
            state => (agent_word(state), Style::new().dim()),
        };
        for (text, style) in [
            (said, style),
            (
                format!("{} tokens, {}, {}", amount(a.tokens), a.model.trim_start_matches("claude-"), a.kind),
                Style::new().dim(),
            ),
        ] {
            out.push(Line::from(vec![Span::raw(format!(" {pad}  ")), Span::styled(cut(&text, room), style)]));
        }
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
    let mut out = vec![Line::from("─".repeat(width)).fg(Color::DarkGray)];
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
    out.push(Line::from(vec![Span::raw(state).fg(c).bold(), Span::raw(cut(&facts.join(" · "), room)).dim()]));
    if !a.error.is_empty() {
        out.extend(plain(&a.error, Style::new().fg(Color::Red), width, "   ").into_iter().take(3));
    }
    out
}

/// The open session: its title line, its conversation, the prompts the node holds and those
/// sent from here, the box at the bottom and the keys under it.
#[allow(clippy::too_many_arguments)]
pub fn draw(
    f: &mut Frame,
    area: Rect,
    sc: &Screen,
    mode: &Mode,
    o: &OpenedSession,
    session: Option<&Session>,
    waiting: &[&PendingRequest],
    unfiled: bool,
    now_ms: i64,
) {
    let suggestion = session.map(|s| s.prompt_suggestion.as_str()).unwrap_or_default();
    let caps = session.and_then(|s| s.caps.clone()).unwrap_or_default();
    let own = sc.agent.is_none();
    let agent = sc.agents.iter().find(|a| Some(&a.id) == sc.agent.as_ref());
    let mut bottom = if own {
        input_box(sc, waiting, mode, suggestion, session.is_none(), caps.dialogs, area.width as usize)
    } else {
        agent_foot(agent, area.width as usize, now_ms)
    };
    // the conversation keeps a few lines however tall the box
    bottom.truncate((area.height as usize).saturating_sub(6).max(3));
    let mut queued: Vec<Line<'static>> = sc
        .queued
        .iter()
        .map(|(_, text)| {
            Line::from(vec![
                Span::raw("  ⏳ ").dim(),
                Span::raw(text.lines().next().unwrap_or_default().to_string()).dim(),
            ])
        })
        .collect();
    if !queued.is_empty() {
        queued.insert(
            0,
            Line::from("  queued, for when Claude is next idle (ctrl-u sends the first now, ctrl-k drops it)").dim(),
        );
    }
    queued.truncate(4);
    // Asked in a line, and not while the box asks something.
    if unfiled && waiting.is_empty() && own {
        queued.push(Line::from("  no project yet · ctrl-g files it").dim());
    }
    let [title, body, held, boxed, keys] = ratatui::layout::Layout::vertical([
        ratatui::layout::Constraint::Length(1),
        ratatui::layout::Constraint::Min(1),
        ratatui::layout::Constraint::Length(queued.len() as u16),
        ratatui::layout::Constraint::Length(bottom.len() as u16),
        ratatui::layout::Constraint::Length(1),
    ])
    .areas(area);
    f.render_widget(Paragraph::new(queued), held);
    f.render_widget(Paragraph::new(bottom), boxed);
    let hint = if !own {
        " esc back to the session · ↑↓ PgUp PgDn scroll · ⏎ fold/open · [ ] the agent before or after · ctrl-a all · ? keys"
    } else if session.is_none() {
        " ended · ⏎ resumes it with the prompt · esc back · ↑↓ scroll · ? keys"
    } else if waiting.is_empty() {
        " esc back · ⏎ send, or fold/open · ↑↓ scroll · ctrl-y copy · ctrl-v select · ctrl-c interrupt · ? keys"
    } else if waiting[0].kind() == saarthi_proto::event::v1::PendingKind::Question {
        " answer in the box · PgUp PgDn scroll · esc back · ? keys"
    } else {
        " ↑↓ or 1 2 choose · ⏎ decide · esc back · ? keys"
    };
    // The permission mode under the box, as Claude Code shows it.
    let line = match session.and_then(|s| vocabulary::mode(&s.permission_mode)) {
        Some(m) if waiting.is_empty() && own => Line::from(vec![
            Span::raw(format!(" {} {}", m.sign, m.said)).fg(ACCENT),
            Span::raw(
                " (shift+tab to cycle) · esc back · ⏎ send · ctrl-y copy · ctrl-v select · ctrl-c interrupt · ? keys",
            )
            .dim(),
        ]),
        _ => Line::from(hint).dim(),
    };
    // Its agents at work and running background shells, as Claude Code counts them under its box: at the right
    // end, where a narrow window does not cut them off.
    let running = session.map_or(0, super::state::running_shells);
    let at_work = agents_said(&sc.agents);
    if own && (running > 0 || !at_work.is_empty()) {
        let mut count = String::from(" ");
        if !at_work.is_empty() {
            count += &format!(" ⊕ {at_work} · ctrl+a ");
        }
        if running > 0 {
            count += &format!(" ◌ {} · ctrl+b ", super::state::shells(running));
        }
        let [left, right] = ratatui::layout::Layout::horizontal([
            ratatui::layout::Constraint::Min(1),
            ratatui::layout::Constraint::Length(count.chars().count() as u16),
        ])
        .areas(keys);
        f.render_widget(Paragraph::new(line), left);
        f.render_widget(Paragraph::new(Line::from(count).fg(ACCENT)), right);
    } else {
        f.render_widget(Paragraph::new(line), keys);
    }

    // The title line: the session and what its stream says of it.
    let mut head = Vec::new();
    if let Some(a) = agent {
        head.push(Span::raw(format!(" {} ", a.name)).bold());
        let of = session.map(|s| s.title.clone()).filter(|t| !t.is_empty()).unwrap_or("its session".into());
        head.push(Span::raw(format!(" agent of {of} ")).dim());
    } else if let Some(s) = session {
        if !s.title.is_empty() {
            head.push(Span::raw(format!(" {} ", s.title)).bold());
        }
        head.push(Span::raw(format!(" {} ", s.cwd)).dim());
    } else {
        head.push(Span::raw(format!(" {} ", sc.session)).bold());
        head.push(Span::raw(" ended").dim());
    }
    let mut facts = Vec::new();
    if let Some(a) = agent {
        facts.extend([a.kind.clone(), a.model.trim_start_matches("claude-").to_string()]);
    } else if let Some(s) = session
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
        facts.push(dollars(sc.cost));
    }
    if !facts.is_empty() {
        head.push(Span::raw(format!(" {}", facts.join(" · "))).dim());
    }
    if o.older_loading() {
        head.push(Span::raw("  loading older lines…").fg(Color::Yellow));
    }
    f.render_widget(Paragraph::new(Line::from(head)), title);

    // Beside the talk while any of them works, and when they are asked for.
    let picking = if let Mode::Agents { at } = mode { Some(*at) } else { None };
    let beside = own && area.width >= TEAM_FROM && (!at_work.is_empty() || picking.is_some());
    let [body, team] = ratatui::layout::Layout::horizontal([
        ratatui::layout::Constraint::Min(1),
        ratatui::layout::Constraint::Length(if beside { TEAM_WIDTH } else { 0 }),
    ])
    .areas(body);
    let width = body.width.saturating_sub(if beside { 3 } else { 2 }) as usize;
    if beside {
        let block = ratatui::widgets::Block::new()
            .borders(ratatui::widgets::Borders::LEFT)
            .border_style(Style::new().fg(Color::DarkGray));
        let inner = block.inner(team);
        f.render_widget(block, team);
        let all: Vec<(usize, Agent)> = in_order(&sc.agents).into_iter().map(|(d, a)| (d, a.clone())).collect();
        let (mut lines, sight) = team_lines(&all, picking, inner.width as usize, now_ms);
        // "2 at work", under the word for them.
        let count = at_work.replacen(" agents", "", 1).replacen(" agent", "", 1) + " ";
        lines.insert(
            0,
            ends(Span::raw(" "), "agents", Style::new().bold(), Span::raw(count).fg(ACCENT), inner.width as usize),
        );
        lines.insert(1, Line::from(""));
        let skip = (sight.end + 2).saturating_sub(inner.height as usize);
        f.render_widget(Paragraph::new(lines.into_iter().skip(skip).collect::<Vec<_>>()), inner);
    }

    let working = own && session.is_some_and(super::state::busy);
    let height = body.height as usize;
    // What follows the rows: prompts sent from here not yet in the transcript, and Claude at
    // work.
    let mut tail: Vec<Line<'static>> = Vec::new();
    for p in o.sending() {
        tail.push(Line::from(""));
        tail.extend(wrap(&[(p.text, Style::new().dim())], width, Span::raw("❯ ").dim(), Span::raw("  ")));
        tail.push(Line::from("sent, not yet in the transcript").dim().right_aligned());
    }
    if working && waiting.is_empty() {
        let frames = ['·', '✢', '✳', '✶', '✻', '✽'];
        let frame = frames[((now_ms / 1000) as usize) % frames.len()];
        tail.push(Line::from(""));
        // How long the turn has run and the tokens it has written, as Claude Code counts them
        // under its box (item 30).
        let progress = o.working().map(|p| {
            let took = elapsed((now_ms - p.since_ms).max(0) as u64);
            match p.output_tokens {
                Some(t) => format!(" ({took} · ↓ {} tokens)", amount(t)),
                None => format!(" ({took})"),
            }
        });
        tail.push(Line::from(vec![
            Span::raw(format!("{frame} ")).fg(ACCENT),
            Span::raw("Working…").fg(ACCENT).italic(),
            Span::raw(progress.unwrap_or_default()).fg(ACCENT),
            Span::raw("  (ctrl-c to interrupt)").dim(),
        ]));
    }
    let tail: Vec<Line<'static>> = tail.into_iter().map(|l| placed(l, width, Span::raw("  "))).collect();

    if sc.rows == 0 {
        let mut lines = vec![
            Line::from("  Nothing here yet: the conversation appears as the session's transcript is written.").dim(),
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
            .or_insert_with(|| {
                view.rows(i as u32, 1)
                    .first()
                    .map(|r| row_lines(r, sc.expanded.contains(&r.key), of, width, now_ms))
                    .unwrap_or_default()
            })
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
        let gutter = if i == cursor { Span::raw("▌ ").fg(ACCENT) } else { Span::raw("  ") };
        let rows = lines_of(i);
        let total = rows.len();
        for (k, l) in rows.into_iter().enumerate().skip(skip) {
            if out.len() >= height {
                break;
            }
            if i == cursor {
                cursor_first.get_or_insert(k);
                cursor_last = Some(k);
            }
            out.push(placed(l, width, gutter.clone()));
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
    fn words_wrap_with_their_lead_and_long_words_are_cut() {
        let l = wrap(&[("one two three four".into(), Style::new())], 12, Span::raw("❯ "), Span::raw("  "));
        assert_eq!(text(&l), vec!["❯ one two", "  three four"]);
        let l = wrap(&[("abcdefghijklmnop".into(), Style::new())], 10, Span::raw(""), Span::raw(""));
        assert_eq!(text(&l), vec!["abcdefghij", "klmnop"]);
        let l = wrap(&[("a\nb".into(), Style::new())], 20, Span::raw("│ "), Span::raw("│ "));
        assert_eq!(text(&l), vec!["│ a", "│ b"]);
    }

    #[test]
    fn markdown_becomes_lines_and_a_tool_shows_the_first_lines_of_its_output() {
        let md = markdown("# Head\n- one\n```\ncode\n```", 40);
        assert_eq!(text(&md), vec!["Head", "", "• one", "", "│ code"]);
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
            caption_ms: None,
        };
        assert_eq!(
            text(&row_lines(&row, false, Of::default(), 40, 0)),
            vec!["", "⏺ Ran cargo test", "  ⎿  a", "     b", "     c", "     … +2 lines (⏎ to expand)"]
        );
        assert_eq!(text(&row_lines(&row, true, Of::default(), 40, 0)).len(), 7);
    }

    /// AskUserQuestion, TodoWrite and Agent as Claude Code draws them (item 25).
    #[test]
    fn a_question_a_todo_list_and_a_subagent_are_drawn_as_claude_code_draws_them() {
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
        let open = text(&row_lines(&row(ask.clone(), None), false, Of::default(), 60, 0));
        assert_eq!(
            open[2..],
            ["  ⎿  Principal: Who?", "       1. Machine — per backend", "       2. User", "     waiting for an answer"]
        );
        let done = text(&row_lines(
            &row(ask, Some(r#"User has answered your questions: "Who?"="User". You can now continue."#)),
            false,
            Of::default(),
            60,
            0,
        ));
        assert_eq!(done[2..], ["  ⎿  Principal: Who?", "       1. Machine — per backend", "     ✔ 2. User"]);
        let todo = text(&row_lines(
            &row(call(ToolKind::Todo, "2 todos", "[x] read\n[~] write\n[ ] test"), Some("ok")),
            false,
            Of::default(),
            60,
            0,
        ));
        assert_eq!(todo[2..], ["  ⎿  ☒ read", "     ◼ write", "     ☐ test"]);
        let report = (1..=12).map(|k| format!("line {k}")).collect::<Vec<_>>().join("\n\n");
        let agent = text(&row_lines(
            &row(call(ToolKind::Agent, "Find it", "the prompt"), Some(&report)),
            false,
            Of::default(),
            60,
            0,
        ));
        assert!(
            agent.contains(&"  ⎿  line 1".to_string()) && agent.last().unwrap().contains("(⏎ to expand)"),
            "{agent:?}"
        );
    }
}
