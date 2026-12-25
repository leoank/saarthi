//! A session's background shells over it: the sheet, and what one wrote.

use ratatui::Frame;
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::Style;
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Borders, Padding, Paragraph, Wrap};
use saarthi_core::format::{ago, lasted};
use saarthi_core::vocabulary::task_sign;

use super::help::wrapped_rows;
use super::{keys_of, line_text, popup, sheet};
use crate::tui::state::State;
use crate::tui::theme::{self as t, Ink};

/// A shell's status as its sign and style.
fn task_mark(status: &str) -> (String, Style) {
    let style = match status {
        "running" => t::works(),
        "completed" => t::bright(),
        "failed" => t::bad(),
        _ => t::dim(),
    };
    (task_sign(status), style)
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
    let running = tasks.iter().filter(|t| t.status == "running").count();
    let mut keys = keys_of(s);
    if !s.sheet_focus && tasks.get(at).is_some_and(|t| t.status != "running") {
        keys.retain(|(k, _)| *k != "s");
    }
    sheet(f, area, Some(t::SHELLS), &format!("background shells, {running} running"), &keys);
    let inner = Rect {
        x: area.x + 1,
        y: area.y + 2,
        width: area.width.saturating_sub(2),
        height: area.height.saturating_sub(3),
    };
    let [list_area, detail_area] = if inner.width >= 100 {
        Layout::horizontal([Constraint::Percentage(45), Constraint::Percentage(55)]).areas(inner)
    } else {
        Layout::vertical([Constraint::Percentage(45), Constraint::Percentage(55)]).areas(inner)
    };
    let row_w = list_area.width.saturating_sub(1) as usize;
    let rows: Vec<Line> = tasks
        .iter()
        .enumerate()
        .map(|(k, task)| {
            let what = own_description(task)
                .map(str::to_string)
                .unwrap_or_else(|| task.command.lines().next().unwrap_or(&task.description).to_string());
            let (mark, style) = task_mark(&task.status);
            let line = t::ends(
                vec![Span::raw(" "), Span::styled(mark, style), Span::raw(" "), Span::styled(what, t::text())],
                vec![Span::styled(task_took(task, now_ms), t::dim()), Span::raw(" ")],
                row_w.saturating_sub(1),
            );
            t::pick(k == at, line, row_w)
        })
        .collect();
    f.render_widget(Paragraph::new(rows), list_area);
    if let Some(task) = tasks.get((at).min(tasks.len().saturating_sub(1))) {
        let (mark, style) = task_mark(&task.status);
        let mut lines = vec![Line::from(vec![
            Span::styled(format!("{mark} {}", task.status), style),
            Span::styled(format!(" · {}", task_took(task, now_ms)), t::dim()),
        ])];
        if let Some(d) = own_description(task) {
            lines.push(Line::from(Span::styled(d.to_string(), t::strong())));
        }
        lines.push(Line::from(""));
        if task.command.is_empty() {
            lines.push(Line::from("its command is not known yet: the node learns it at the turn's end").ink(t::dim()));
        } else {
            // Folded to its first lines until `e` shows it whole (item 11).
            let room = detail_area.width.saturating_sub(3) as usize;
            let (cmd, cut) = fold(&task.command, room, if s.shell_whole { usize::MAX } else { COMMAND_LINES });
            lines.extend(cmd.into_iter().map(|l| Line::from(l).ink(t::code())));
            if cut {
                lines.push(Line::from("… e shows the whole command").ink(t::dim()));
            }
        }
        lines.push(Line::from(""));
        lines.push(
            Line::from(format!("started {} · {} {}", ago(task.started_ms, now_ms), task.kind, task.id)).ink(t::dim()),
        );
        let border = if s.sheet_focus { t::place() } else { t::rule() };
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
        let key = (node.to_string(), session.to_string(), task.id.clone());
        let mut out: Vec<Line> = vec![Line::from("")];
        match s.sheet_output.as_ref().filter(|(k, _)| *k == key) {
            Some((_, text)) if text.trim().is_empty() => {
                out.push(Line::from("it has written nothing yet").ink(t::dim()))
            }
            Some((_, text)) => {
                out.push(
                    Line::from(if task.status == "running" { "what it writes" } else { "what it wrote" }).ink(t::dim()),
                );
                // long lines cut to the pane, so its end is where the drawing ends
                out.extend(text.lines().map(|l| Line::from(fold(l, w, 1).0.concat()).ink(t::soft())));
            }
            None => out.push(Line::from("its output, coming…").ink(t::dim())),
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
    let (w, h) = (area.width.saturating_sub(4), area.height.saturating_sub(5));
    let all: Vec<&str> = text.lines().collect();
    let shell = s.tasks(node, session).into_iter().find(|t| t.id == task);
    let head = match &shell {
        Some(t) if s.shell_whole => {
            1 + fold(
                if t.command.is_empty() { &t.description } else { &t.command },
                w.saturating_sub(4) as usize,
                usize::MAX,
            )
            .0
            .len()
        }
        Some(_) => 2,
        None => 0,
    };
    let shown = (h as usize).saturating_sub(1 + head);
    let end = all.len().saturating_sub(back).max(shown.min(all.len()));
    let mut lines = Vec::new();
    if let Some(shell) = &shell {
        let (mark, style) = task_mark(&shell.status);
        let live = if shell.status == "running" { " · following" } else { "" };
        let how = format!("{mark} {} · {}{live}", shell.status, task_took(shell, now_ms));
        lines.push(Line::from(Span::styled(how, style)));
        // The command on a line, whole with `e` (item 11).
        let cmd = if shell.command.is_empty() { &shell.description } else { &shell.command };
        // room kept on a folded line for the hint after it
        let room = w.saturating_sub(4) as usize;
        let (cmd, cut) =
            if s.shell_whole { fold(cmd, room, usize::MAX) } else { fold(cmd, room.saturating_sub(10), 1) };
        let n = cmd.len();
        for (k, l) in cmd.into_iter().enumerate() {
            let mut spans = vec![Span::styled(l, t::code())];
            if cut && k + 1 == n {
                spans.push(Span::styled(" (e whole)", t::dim()));
            }
            lines.push(Line::from(spans));
        }
    }
    lines.extend(all[end.saturating_sub(shown)..end].iter().map(|l| Line::from(l.to_string()).ink(t::text())));
    if all.is_empty() {
        lines.push(Line::from("(nothing yet)").ink(t::dim()));
    }
    let name = shell.as_ref().and_then(own_description).map(str::to_string).unwrap_or_else(|| task.to_string());
    let name = t::cut(&name, w.saturating_sub(30) as usize);
    let title = if truncated { format!("{name} · its end") } else { name };
    popup(f, s, Some(t::SHELLS), &title, lines, w, h);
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
