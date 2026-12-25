//! Lines being selected to copy (item 13).

use super::{Key, Mode, PAGE_ROWS, State, action::Action};

/// A key while lines are being selected to copy.
pub(super) fn select_key(
    title: String,
    lines: Vec<String>,
    anchor: usize,
    at: usize,
    back: Box<Mode>,
    key: Key,
) -> (Mode, Option<Action>) {
    let last = lines.len().saturating_sub(1);
    let moved = match key {
        Key::Up | Key::Char('k') => Some(at.saturating_sub(1)),
        Key::Down | Key::Char('j') => Some((at + 1).min(last)),
        Key::PageUp => Some(at.saturating_sub(PAGE_ROWS)),
        Key::PageDown => Some((at + PAGE_ROWS).min(last)),
        Key::Home | Key::Char('g') => Some(0),
        Key::End | Key::Char('G') => Some(last),
        Key::Char('y') | Key::Enter | Key::Esc | Key::Char('q') => None,
        _ => Some(at),
    };
    match moved {
        Some(at) => (Mode::Select { title, lines, anchor, at, back }, None),
        None if matches!(key, Key::Esc | Key::Char('q')) => (*back, None),
        None => {
            let (from, end) = (anchor.min(at), anchor.max(at));
            let text = lines.get(from..=end).map(|l| l.join("\n")).unwrap_or_default();
            let n = end + 1 - from;
            let what = if n == 1 { "a line".to_string() } else { format!("{n} lines") };
            (*back, Some(Action::Copy { text, what }))
        }
    }
}

impl State {
    /// Shows what a background shell wrote, from its end, as the hub answered; fetched again
    /// for the shell already shown, where it was scrolled to stays.
    /// Lines to select from over what is shown now (item 13), the cursor on `at`.
    pub fn select(&mut self, title: &str, lines: Vec<String>, at: usize) {
        if lines.is_empty() {
            return self.say("nothing to select yet", true);
        }
        let at = at.min(lines.len() - 1);
        let back = Box::new(self.mode.take().unwrap_or(Mode::Normal));
        self.mode = Some(Mode::Select { title: title.to_string(), lines, anchor: at, at, back });
    }
}
