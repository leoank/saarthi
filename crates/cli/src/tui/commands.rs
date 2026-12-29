//! The menu at a slash: a list over the end of the talk, right over the prompt, which stays where it is (the owner's answer A of
//! 2026-12-29).

use ratatui::text::{Line, Span};
use saarthi_core::commands::CommandOf;
use unicode_width::UnicodeWidthStr;

use super::state::Shown;
use super::theme::{self as t, Ink};

/// A window with room for more of them, and for what each takes beside what it does.
fn is_wide(width: usize, height: usize) -> bool {
    width >= 100 && height >= 30
}

/// How long what one takes is told in its line.
const TAKES: usize = 28;

/// Whose it is, at the end of its line. The agent's own have no word.
fn whose(of: CommandOf) -> &'static str {
    match of {
        CommandOf::Project => "project",
        CommandOf::Person => "yours",
        CommandOf::Extension => "extension",
        CommandOf::Server => "server",
        CommandOf::Agent => "",
    }
}

/// `/name` with what was typed of it standing out, cut to `room`.
pub(super) fn name(name: &str, typed: &str, on: bool, room: usize) -> Vec<Span<'static>> {
    let said = t::cut(&format!("/{name}"), room);
    // A small letter may be longer than its capital, or be two: each knows where its own stands.
    let low: Vec<_> = said
        .char_indices()
        .skip(1)
        .flat_map(|(at, c)| c.to_lowercase().map(move |l| (l, at, at + c.len_utf8())))
        .collect();
    let typed: Vec<_> = typed.to_lowercase().chars().collect();
    let found = low.windows(typed.len().max(1)).find(|w| w.iter().map(|(l, ..)| l).eq(&typed));
    let base = if on { t::strong() } else { t::soft() };
    let Some((at, to)) = found.map(|w| (w[0].1, w[w.len() - 1].2)) else { return vec![Span::styled(said, base)] };
    [(&said[..at], base), (&said[at..to], t::strong()), (&said[to..], base)]
        .map(|(s, ink)| Span::styled(s.to_string(), ink))
        .into()
}

/// The lines of the menu for a window of this size, `most` of them where the talk has no more.
pub fn lines(menu: &Shown, width: usize, height: usize, most: usize) -> Vec<Line<'static>> {
    let wide = is_wide(width, height);
    let n = if wide { 12 } else { 8 }.min(menu.hits.len()).min(most.saturating_sub(1)).max(1);
    let count = if menu.hits.is_empty() { String::new() } else { format!(" {} of {} ", menu.at + 1, menu.hits.len()) };
    let rule = |n: usize| Span::styled("─".repeat(n), t::rule());
    let head = " commands ";
    let left = width.saturating_sub(3 + head.len() + count.len() + usize::from(!count.is_empty()));
    let mut out =
        vec![Line::from(vec![rule(3), Span::styled(head, t::dim()), rule(left), Span::styled(count, t::dim())])];
    if out[0].width() < width {
        out[0].push_span(rule(1));
    }
    if menu.hits.is_empty() {
        let says = "No command has that in its name. Sent, it is a prompt.";
        out.push(Line::from(vec![Span::raw("    "), Span::styled(t::cut(says, width.saturating_sub(5)), t::dim())]));
        return out;
    }
    let (names, kinds) = (if wide { 26 } else { 22 }, 11);
    let top = menu.top(n);
    for (i, c) in menu.hits.iter().enumerate().skip(top).take(n) {
        let on = i == menu.at;
        // The whole of the name under the cursor, as two may differ at their ends alone.
        let room = if on { width / 2 } else { names - 1 };
        let mut line = vec![Span::raw(" "), t::mark(on), Span::raw("  ")];
        line.extend(name(&c.name, &menu.typed, on, room));
        let used: usize = line.iter().map(Span::width).sum();
        line.push(Span::raw(" ".repeat((4 + names).saturating_sub(used).max(1))));
        let used = used + line.last().map_or(0, Span::width);
        let room = width.saturating_sub(used + kinds + 2);
        let takes = match c.hint.as_str() {
            // What it does comes first: a long one is cut, and is whole behind the cursor once it is put in.
            hint if wide && !hint.is_empty() => {
                let marked = hint.starts_with(['<', '[', '(', '‹']);
                let said = if marked { hint.to_string() } else { format!("‹{hint}›") };
                format!(" {}", t::cut(&said, TAKES))
            }
            _ => String::new(),
        };
        let cut = t::cut(&c.description, room - takes.width().min(room));
        let does = cut.strip_suffix('…').map_or(cut.clone(), |c| format!("{}…", c.trim_end()));
        line.extend([Span::styled(does, if on { t::text() } else { t::soft() }), Span::styled(takes, t::dim())]);
        let used: usize = line.iter().map(Span::width).sum();
        let kind = whose(c.of);
        line.push(Span::raw(" ".repeat(width.saturating_sub(used + kind.len() + 1))));
        line.push(Span::styled(format!("{kind} "), t::dim()));
        let line = Line::from(line);
        out.push(if on { line.ink(t::chosen()) } else { line });
    }
    out
}

/// The keys while it is there.
pub fn keys(menu: &Shown) -> Vec<(&'static str, &'static str)> {
    if menu.hits.is_empty() {
        return vec![("⏎", "send"), ("esc", "no menu")];
    }
    let enter = if menu.is_whole() { "send" } else { "put it in" };
    vec![("⏎", enter), ("↑↓", "pick"), ("tab", "put it in"), ("esc", "no menu"), ("type", "to narrow")]
}
