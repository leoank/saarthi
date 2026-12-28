//! A session's background shells over it: a list that says how each goes on, and a page for what one wrote.

use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::Style;
use ratatui::text::{Line, Span};
use ratatui::widgets::Paragraph;
use saarthi_core::BackgroundTask;
use saarthi_core::asked::{shown_name, shown_text};
use saarthi_core::vocabulary::task_sign;

use super::{keys_of, sheet};
use crate::tui::code;
use crate::tui::prompt::fit;
use crate::tui::session::wrap_in;
use crate::tui::state::{ShellPage, State, Wrote, shell_says};
use crate::tui::theme::{self as t, Ink};

/// A shell's status as its sign and style.
fn stands(status: &str) -> (String, Style) {
    let style = match status {
        "running" => t::works(),
        "completed" => t::bright(),
        "failed" => t::bad(),
        _ => t::dim(),
    };
    (task_sign(status), style)
}

/// What Claude calls it.
pub(super) fn name_of(t: &BackgroundTask) -> String {
    match shown_name(&t.description) {
        name if name.trim().is_empty() => "a shell".into(),
        name => name,
    }
}

/// The sheet of either, as large as the window but for its edges: what is within them.
fn page(f: &mut Frame, s: &State, title: &str) -> Rect {
    let all = f.area();
    let rect =
        Rect { x: all.x + 2, y: all.y + 1, width: all.width.saturating_sub(4), height: all.height.saturating_sub(3) };
    let title = t::cut(title, rect.width.saturating_sub(24) as usize);
    sheet(f, rect, Some(t::SHELLS), &title, &keys_of(s));
    Rect { x: rect.x + 1, y: rect.y + 2, width: rect.width.saturating_sub(2), height: rect.height.saturating_sub(3) }
}

/// Each in three lines: its name; how it goes on or how it ended; its last line, or of one that failed the first that says why.
pub(super) fn tasks_overlay(f: &mut Frame, s: &State, session: &str, at: usize, now_ms: i64) {
    let tasks = s.tasks(session);
    let title = match tasks.iter().filter(|t| t.running()).count() {
        0 => "background shells, none runs".to_string(),
        n => format!("background shells, {n} running"),
    };
    let area = page(f, s, &title);
    let width = area.width as usize;
    let mut rows = Vec::new();
    for (k, task) in tasks.iter().enumerate() {
        let (sign, ink) = stands(&task.status);
        let under = |what: Vec<(String, Style)>| {
            [vec![Span::raw("   ")], what.into_iter().map(|(text, ink)| Span::styled(text, ink)).collect()].concat()
        };
        let head =
            vec![Span::raw(" "), Span::styled(sign, ink), Span::raw(" "), Span::styled(name_of(task), t::strong())];
        let says = if task.status == "failed" { t::bad() } else { t::soft() };
        let said = match task.status == "failed" && !task.first_error.is_empty() {
            true => &task.first_error,
            false => &task.last_line,
        };
        let last = match said.is_empty() {
            false => vec![(shown_text(said.trim()), t::dim())],
            // From a machine that does not say it, what runs there.
            true => code::lines(&shown_text(&task.command), code::COMMAND, t::dim(), false)
                .into_iter()
                .next()
                .unwrap_or_default(),
        };
        for line in [head, under(vec![(shell_says(task, now_ms), says)]), under(last)] {
            rows.push(t::pick(k == at, Line::from(fit(line, width.saturating_sub(2))), width));
        }
        rows.push(Line::from(""));
    }
    let high = area.height as usize;
    let from = (4 * at + 3).saturating_sub(high);
    f.render_widget(Paragraph::new(rows.into_iter().skip(from).take(high).collect::<Vec<_>>()), area);
}

/// A line that a shell wrote, wrapped, with what is looked for on a ground of its own.
fn wrote_line(l: &Wrote, find: &str, width: usize) -> Vec<Line<'static>> {
    let ground = t::removed().bg.filter(|_| l.line.error);
    let mut pieces = Vec::new();
    for s in &l.line.spans {
        let text = shown_text(&s.text);
        let mut style = t::written(s, l.line.error);
        if let Some(ground) = ground {
            style = style.bg(ground);
        }
        let (low, find) = (text.to_ascii_lowercase(), find.to_ascii_lowercase());
        let mut from = 0;
        while !find.is_empty()
            && let Some(at) = low[from..].find(&find).map(|at| from + at)
        {
            pieces.push((text[from..at].to_string(), style));
            pieces.push((text[at..at + find.len()].to_string(), style.patch(t::found())));
            from = at + find.len();
        }
        pieces.push((text[from..].to_string(), style));
    }
    if l.times > 1 {
        pieces.push((format!("  {} times", l.times), t::dim()));
    }
    let mut lines = wrap_in(&pieces, width, Span::raw(" "), Span::raw(" "));
    if let Some(ground) = ground {
        for l in &mut lines {
            l.push_span(Span::raw(" ".repeat(width.saturating_sub(l.width()))));
            l.style = l.style.bg(ground);
        }
    }
    lines
}

/// What it wrote in `high` lines, the end of it unless one scrolled up.
fn wrote(p: &ShellPage, running: bool, width: usize, high: usize) -> Vec<Line<'static>> {
    let shown = p.shown();
    let find = p.find.as_deref().unwrap_or_default().trim();
    if shown.is_empty() {
        p.drawn.set((0, 0));
        let (said, ink) = match (&p.error, &p.lines) {
            (Some(why), _) => (why.as_str(), t::bad()),
            (None, None) => ("one moment", t::dim()),
            _ if !find.is_empty() => ("No line has that.", t::dim()),
            _ if running => ("It has written nothing yet. That may be right for what it does.", t::dim()),
            _ => ("It wrote nothing.", t::dim()),
        };
        return wrap_in(&[(said.to_string(), ink)], width, Span::raw(" "), Span::raw(" "));
    }
    let cut = (p.cut && find.is_empty()).then(|| Line::from(" what came before is not kept").ink(t::dim()));
    if let Some(top) = p.top.get().map(|top| top.min(shown.len() - 1)) {
        let mut out: Vec<Line> = if top == 0 { cut.clone().into_iter().collect() } else { Vec::new() };
        let mut whole = 0;
        for l in &shown[top..] {
            out.extend(wrote_line(l, find, width));
            if out.len() > high {
                break;
            }
            whole += 1;
        }
        // With its end in view it is followed again.
        if top + whole < shown.len() {
            p.drawn.set((top, whole.max(1)));
            out.truncate(high);
            return out;
        }
        p.top.set(None);
    }
    let mut out: Vec<Line> = Vec::new();
    let mut first = shown.len();
    while first > 0 && out.len() < high {
        let mut lines = wrote_line(shown[first - 1], find, width);
        lines.append(&mut out);
        out = lines;
        first -= 1;
    }
    if first == 0 && out.len() < high {
        out.splice(0..0, cut);
    }
    // The first may have its beginning over the page.
    let over = out.len().saturating_sub(high);
    let first = first + (over > 0) as usize;
    p.drawn.set((first, shown.len() - first));
    out.split_off(over)
}

/// The page of one: how it goes on, what it wrote, and under that what runs.
pub(super) fn shell_overlay(f: &mut Frame, s: &State, session: &str, task: &str, now_ms: i64) {
    let tasks = s.tasks(session);
    let (Some(t), Some(p)) = (tasks.iter().find(|t| t.id == task), s.shell.as_ref()) else { return };
    let area = page(f, s, &name_of(t));
    let (width, high) = (area.width as usize, area.height as usize);
    let (sign, ink) = stands(&t.status);
    let silent = t.running() && t.wrote_ms <= 0 && p.lines.as_ref().is_some_and(Vec::is_empty);
    let says = format!("{}{}", shell_says(t, now_ms), if silent { ", has written nothing" } else { "" });
    let says_ink = if t.status == "failed" { t::bad() } else { t::soft() };
    let mut head = vec![Line::from(vec![Span::styled(format!(" {sign} "), ink), Span::styled(says, says_ink)])];
    if let Some(find) = &p.find {
        let mut line = vec![Span::styled(" / ", t::place()), Span::styled(find.clone(), t::text())];
        line.extend(p.typing.then(t::cursor));
        line.push(Span::styled(format!("  finds in {} lines", p.count()), t::dim()));
        head.push(Line::from(line));
    }
    let rule = || Line::from(Span::styled("─".repeat(width), t::rule()));
    head.push(rule());

    let errors = p.shown().iter().filter(|l| l.line.error).count();
    let mut foot = vec![rule()];
    if !t.command.is_empty() {
        let lines = code::lines(&shown_text(&t.command), code::COMMAND, t::text(), true);
        let lead = |n| if n == 0 { Span::styled(" $ ", t::dim()) } else { Span::raw("   ") };
        let whole: Vec<Line> =
            lines.iter().enumerate().flat_map(|(n, l)| wrap_in(l, width, lead(n), Span::raw("   "))).collect();
        let most = if p.whole { (high / 3).max(1) } else { 1 };
        let more = whole.len().saturating_sub(most);
        foot.extend(whole.into_iter().take(most));
        if more > 0 {
            let keys = if p.whole { "Y copies all of it" } else { "e shows it whole" };
            let lines = if more == 1 { "line" } else { "lines" };
            foot.push(Line::from(format!("   … {more} more {lines}, {keys}")).ink(t::dim()));
        }
    }
    let room = high.saturating_sub(head.len() + foot.len() + 1).max(1);
    let mut out = wrote(p, t.running(), width, room);
    out.resize(room, Line::from(""));
    // Known once it is drawn.
    let left = match errors {
        0 => Vec::new(),
        1 => vec![Span::styled(" ! to the error", t::bad())],
        n => vec![Span::styled(format!(" ! to the first of {n} errors"), t::bad())],
    };
    let right = match (p.top.get().is_some(), t.running(), p.shown().is_empty()) {
        (_, _, true) => Vec::new(),
        _ if p.error.is_some() => vec![Span::styled("not read since, r asks again ", t::bad())],
        (true, true, _) => vec![Span::styled("end follows it ", t::soft())],
        (true, false, _) => vec![Span::styled("end goes to it ", t::soft())],
        (false, true, _) => vec![Span::styled("followed ", t::dim())],
        (false, false, _) => vec![Span::styled("the end ", t::dim())],
    };
    head.append(&mut out);
    head.push(t::ends(left, right, width));
    head.append(&mut foot);
    f.render_widget(Paragraph::new(head), area);
}
