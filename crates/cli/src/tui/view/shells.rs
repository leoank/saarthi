//! A session's background shells over it: the sheet, and what one wrote.

use ratatui::Frame;
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::{Color, Style, Stylize};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, BorderType, Borders, Clear, Padding, Paragraph, Wrap};
use saarthi_core::format::{ago, lasted};
use saarthi_core::vocabulary::task_sign;

use super::help::wrapped_rows;
use super::{ACCENT, line_text, popup};
use crate::tui::state::State;

/// A shell's status as its sign and colour.
fn task_mark(status: &str) -> (String, Color) {
    let color = match status {
        "running" => ACCENT,
        "completed" => Color::Green,
        "failed" => Color::Red,
        "killed" | "stopped" => Color::Yellow,
        _ => Color::DarkGray,
    };
    (task_sign(status), color)
}

/// How long a shell has run, or ran: `running 4m`, `ran 12s`, or when it started.
fn task_took(t: &saarthi_proto::event::v1::BackgroundTask, now_ms: i64) -> String {
    match (t.status.as_str(), t.ended_ms) {
        ("running", _) if t.started_ms > 0 => format!("running {}", lasted(now_ms - t.started_ms)),
        (_, end) if end > 0 && t.started_ms > 0 => format!("ran {}", lasted(end - t.started_ms)),
        _ if t.started_ms > 0 => format!("from {}", ago(t.started_ms, now_ms)),
        _ => String::new(),
    }
}

/// A session's background shells.
pub(super) fn tasks_overlay(f: &mut Frame, s: &State, node: &str, session: &str, at: usize, now_ms: i64) {
    // The shells, running first, and the one under the cursor in full beside them.
    let tasks = s.tasks(node, session);
    let area = f.area();
    let area = Rect {
        x: area.x + 2,
        y: area.y + 1,
        width: area.width.saturating_sub(4),
        height: area.height.saturating_sub(3),
    };
    let block = Block::bordered()
        .border_type(BorderType::Rounded)
        .title(format!(" Background shells · {} running ", tasks.iter().filter(|t| t.status == "running").count()));
    let inner = block.inner(area);
    f.render_widget(Clear, area);
    f.render_widget(block, area);
    let [list_area, detail_area] = if inner.width >= 100 {
        Layout::horizontal([Constraint::Percentage(45), Constraint::Percentage(55)]).areas(inner)
    } else {
        Layout::vertical([Constraint::Percentage(45), Constraint::Percentage(55)]).areas(inner)
    };
    let row_w = list_area.width.saturating_sub(4) as usize;
    let rows: Vec<Line> = tasks
        .iter()
        .enumerate()
        .map(|(k, t)| {
            let what = own_description(t)
                .map(str::to_string)
                .unwrap_or_else(|| t.command.lines().next().unwrap_or(&t.description).to_string());
            let (mark, color) = task_mark(&t.status);
            let took = task_took(t, now_ms);
            let room = row_w.saturating_sub(took.chars().count() + 4);
            let what: String = if what.chars().count() > room {
                format!("{}…", what.chars().take(room.saturating_sub(1)).collect::<String>())
            } else {
                what
            };
            let line = Line::from(vec![
                Span::raw(if k == at { "▸ " } else { "  " }),
                Span::raw(format!("{mark} ")).fg(color),
                Span::raw(format!("{what:<room$}  ")),
                Span::raw(took).dim(),
            ]);
            if k == at { line.bold() } else { line }
        })
        .collect();
    f.render_widget(Paragraph::new(rows), list_area);
    if let Some(t) = tasks.get((at).min(tasks.len().saturating_sub(1))) {
        let (mark, color) = task_mark(&t.status);
        let mut lines = vec![Line::from(vec![
            Span::raw(format!("{mark} {}", t.status)).fg(color).bold(),
            Span::raw(format!(" · {}", task_took(t, now_ms))).dim(),
        ])];
        if let Some(d) = own_description(t) {
            lines.push(Line::from(d.to_string()));
        }
        lines.push(Line::from(""));
        if t.command.is_empty() {
            lines.push(Line::from("its command is not known yet: the node learns it at the turn's end").dim());
        } else {
            // Folded to its first lines until `e` shows it whole (item 11).
            let room = detail_area.width.saturating_sub(3) as usize;
            let (cmd, cut) = fold(&t.command, room, if s.shell_whole { usize::MAX } else { COMMAND_LINES });
            lines.extend(cmd.into_iter().map(|l| Line::from(l).fg(ACCENT)));
            if cut {
                lines.push(Line::from("… e shows the whole command").dim());
            }
        }
        lines.push(Line::from(""));
        lines.push(Line::from(format!("started {} · {} {}", ago(t.started_ms, now_ms), t.kind, t.id)).dim());
        lines.push(
            Line::from(if t.status == "running" {
                "⏎ what it writes, as it writes · s stop it"
            } else {
                "⏎ what it wrote"
            })
            .dim(),
        );
        lines.push(
            Line::from(if s.sheet_focus {
                "↑↓ scroll · y copy the command · V select · ← back"
            } else {
                "→ into this pane · y copy the command · V select"
            })
            .dim(),
        );
        let border = if s.sheet_focus { Style::new().fg(ACCENT) } else { Style::new().dim() };
        let detail = Block::default().borders(Borders::LEFT).border_style(border).padding(Padding::horizontal(1));
        let inner = detail.inner(detail_area);
        f.render_widget(detail, detail_area);
        // The shell's details on top, at most half the pane; what it wrote below them,
        // its end in sight (item 28), → and ↑↓ scrolling back through it.
        let w = inner.width as usize;
        let head_rows: usize = lines.iter().map(|l| wrapped_rows(&line_text(l), w).max(1)).sum();
        let head_h = (head_rows as u16).min(inner.height / 2).max(1);
        let [head, body] = Layout::vertical([Constraint::Length(head_h), Constraint::Min(1)]).areas(inner);
        f.render_widget(Paragraph::new(lines).wrap(Wrap { trim: false }), head);
        let key = (node.to_string(), session.to_string(), t.id.clone());
        let mut out: Vec<Line> = vec![Line::from("")];
        match s.sheet_output.as_ref().filter(|(k, _)| *k == key) {
            Some((_, text)) if text.trim().is_empty() => out.push(Line::from("it has written nothing yet").dim()),
            Some((_, text)) => {
                out.push(Line::from(if t.status == "running" { "what it writes" } else { "what it wrote" }).dim());
                // long lines cut to the pane, so its end is where the drawing ends
                out.extend(text.lines().map(|l| Line::from(fold(l, w, 1).0.concat())));
            }
            None => out.push(Line::from("its output, coming…").dim()),
        }
        let h = body.height as usize;
        let max = out.len().saturating_sub(h);
        s.sheet_scroll.set(s.sheet_scroll.get().min(max));
        let end = out.len() - s.sheet_scroll.get();
        f.render_widget(Paragraph::new(out[end.saturating_sub(h)..end].to_vec()), body);
    }
}

/// What a background shell wrote.
pub(super) fn output_overlay(
    f: &mut Frame,
    s: &State,
    (node, session, task): (&str, &str, &str),
    text: &str,
    truncated: bool,
    back: usize,
    now_ms: i64,
) {
    let area = f.area();
    let (w, h) = (area.width.saturating_sub(4), area.height.saturating_sub(4));
    let all: Vec<&str> = text.lines().collect();
    let t = s.tasks(node, session).into_iter().find(|t| t.id == task);
    let head = match &t {
        Some(t) if s.shell_whole => {
            1 + fold(
                if t.command.is_empty() { &t.description } else { &t.command },
                w.saturating_sub(2) as usize,
                usize::MAX,
            )
            .0
            .len()
        }
        Some(_) => 2,
        None => 0,
    };
    let shown = (h as usize).saturating_sub(2 + head);
    let end = all.len().saturating_sub(back).max(shown.min(all.len()));
    let mut lines = Vec::new();
    if let Some(t) = &t {
        let (mark, color) = task_mark(&t.status);
        let live = if t.status == "running" { " · following" } else { "" };
        lines.push(Line::from(Span::raw(format!("{mark} {} · {}{live}", t.status, task_took(t, now_ms)))).fg(color));
        // The command on a line, whole with `e` (item 11).
        let cmd = if t.command.is_empty() { &t.description } else { &t.command };
        // room kept on a folded line for the hint after it
        let room = w.saturating_sub(2) as usize;
        let (cmd, cut) =
            if s.shell_whole { fold(cmd, room, usize::MAX) } else { fold(cmd, room.saturating_sub(10), 1) };
        let n = cmd.len();
        for (k, l) in cmd.into_iter().enumerate() {
            let mut spans = vec![Span::raw(l).fg(ACCENT)];
            if cut && k + 1 == n {
                spans.push(Span::raw(" (e whole)").dim());
            }
            lines.push(Line::from(spans));
        }
    }
    lines.extend(all[end.saturating_sub(shown)..end].iter().map(|l| Line::from(l.to_string())));
    if all.is_empty() {
        lines.push(Line::from("(nothing yet)").dim());
    }
    let name = t.as_ref().and_then(|t| own_description(t)).map(str::to_string).unwrap_or_else(|| task.to_string());
    let room = w.saturating_sub(16) as usize;
    let name = if name.chars().count() > room {
        format!("{}…", name.chars().take(room.saturating_sub(1)).collect::<String>())
    } else {
        name
    };
    let title = if truncated { format!("{name} · its end") } else { name };
    popup(f, &title, lines, w, h);
}

/// Lines of a background shell's command shown in its sheet before `e` shows it whole.
const COMMAND_LINES: usize = 2;

/// What Claude said a background shell does, when it said more than the command: Claude
/// Code gives the command itself, or its start, as the description when it was told none.
pub(super) fn own_description(t: &saarthi_proto::event::v1::BackgroundTask) -> Option<&str> {
    let d = t.description.trim();
    let start = d.trim_end_matches('…').trim_end();
    (!d.is_empty() && !t.command.trim_start().starts_with(start)).then_some(d)
}

/// A text cut into lines of `width` columns, at most `max` of them, and whether it was cut
/// short: a command has few spaces to wrap at, so it is cut anywhere.
pub(super) fn fold(text: &str, width: usize, max: usize) -> (Vec<String>, bool) {
    let width = width.max(8);
    let mut out = Vec::new();
    for line in text.lines() {
        let chars: Vec<char> = line.chars().collect();
        if chars.is_empty() {
            out.push(String::new());
        }
        for chunk in chars.chunks(width) {
            out.push(chunk.iter().collect());
        }
    }
    if out.len() <= max {
        return (out, false);
    }
    out.truncate(max);
    if let Some(l) = out.last_mut() {
        let keep = l.chars().count().min(width.saturating_sub(1));
        *l = format!("{}…", l.chars().take(keep).collect::<String>());
    }
    (out, true)
}
