//! Code and commands with their parts in colour (`saarthi_core::code`). The core reads them beside the drawing: a text is
//! drawn plain until its parts are known, and they are kept by the text and its language.

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, LazyLock, Mutex, mpsc};

use ratatui::style::{Modifier, Style};
use saarthi_core::code::{CodePart, CodeRun, code_runs, command_runs};

use super::theme as t;

/// A line of code as it is drawn.
pub type Pieces = Vec<(String, Style)>;
type Lines = Arc<Vec<Vec<CodeRun>>>;
/// The text, and its language or a file's name.
type Key = (String, String);

/// The language of a command.
pub const COMMAND: &str = "\0command";
/// How many texts are kept: more than any window shows.
const KEPT: usize = 500;

#[derive(Default)]
struct Known {
    /// Nothing yet of those that are being read.
    lines: HashMap<Key, Option<Lines>>,
    reading: usize,
}

static KNOWN: LazyLock<Mutex<Known>> = LazyLock::new(Default::default);
/// Some were read since the last drawing.
static NEW: AtomicBool = AtomicBool::new(false);

static READER: LazyLock<mpsc::Sender<Key>> = LazyLock::new(|| {
    let (tx, rx) = mpsc::channel::<Key>();
    std::thread::spawn(move || {
        for key in rx {
            let lines = Arc::new(read(&key));
            let mut known = KNOWN.lock().unwrap();
            known.reading -= 1;
            // One that was let go of meanwhile is asked for again when it is drawn.
            if let Some(there) = known.lines.get_mut(&key) {
                *there = Some(lines);
            }
            NEW.store(true, Ordering::SeqCst);
        }
    });
    tx
});

fn read((text, lang): &Key) -> Vec<Vec<CodeRun>> {
    let runs = if lang == COMMAND { command_runs(text.clone()) } else { code_runs(text.clone(), lang.clone()) };
    let mut lines = vec![Vec::new()];
    for run in runs {
        for (n, text) in run.text.split('\n').enumerate() {
            if n > 0 {
                lines.push(Vec::new());
            }
            if !text.is_empty() {
                lines.last_mut().unwrap().push(CodeRun { text: text.trim_end_matches('\r').into(), part: run.part });
            }
        }
    }
    lines
}

/// Whether it is to be drawn again soon, for colours that came or are to come.
pub fn waits() -> bool {
    let reading = KNOWN.lock().unwrap().reading > 0;
    NEW.swap(false, Ordering::SeqCst) || reading
}

/// The parts of `text`, line by line; none until they are known.
fn parts(text: &str, lang: &str) -> Option<Lines> {
    if text.is_empty() || lang.is_empty() {
        return None;
    }
    let key = (text.to_string(), lang.to_string());
    let mut known = KNOWN.lock().unwrap();
    if let Some(there) = known.lines.get(&key) {
        return there.clone();
    }
    if known.lines.len() >= KEPT {
        known.lines.clear();
    }
    known.lines.insert(key.clone(), None);
    known.reading += 1;
    let _ = READER.send(key);
    None
}

/// `seen` where it is to be read before it is allowed, and on the ground of a changed line: nothing is dim there.
fn style(part: CodePart, plain: Style, seen: bool) -> Style {
    match part {
        CodePart::Program => t::code_word().add_modifier(Modifier::BOLD),
        CodePart::Keyword => t::code_word(),
        CodePart::Text => t::code_text(),
        CodePart::Number | CodePart::Variable | CodePart::Flag => t::code_value(),
        CodePart::Name => t::strong(),
        CodePart::Comment if seen => t::soft(),
        CodePart::Comment => t::dim(),
        CodePart::Plain | CodePart::Joint => plain,
    }
}

/// Each line of `text` in its pieces, as many as `text.lines()` has: in its parts where they are known, else `plain`.
pub fn lines(text: &str, lang: &str, plain: Style, seen: bool) -> Vec<Pieces> {
    let known = parts(text, lang);
    let line = |(n, l): (usize, &str)| match known.as_ref().and_then(|k| k.get(n)) {
        Some(runs) if !runs.is_empty() => runs.iter().map(|r| (r.text.clone(), style(r.part, plain, seen))).collect(),
        _ => vec![(l.to_string(), plain)],
    };
    text.lines().enumerate().map(line).collect()
}

/// The same as one text, its lines parted.
pub fn whole(text: &str, lang: &str, plain: Style) -> Pieces {
    let mut out = Pieces::new();
    for (n, line) in lines(text, lang, plain, false).into_iter().enumerate() {
        if n > 0 {
            out.push(("\n".into(), plain));
        }
        out.extend(line);
    }
    out
}

/// The code of a change, line by line, each with its kind and without its sign: what is there now is read as one text and what
/// was there as another, as a line means what those over it make of it.
pub fn changed(change: &[(char, String)], file: &str) -> Vec<Pieces> {
    let side = |not: char, plain: Style| {
        let text: Vec<&str> = change.iter().filter(|l| l.0 != not && l.0 != '@').map(|l| l.1.as_str()).collect();
        lines(&text.join("\n"), file, plain, true).into_iter()
    };
    let around = t::soft();
    let (mut now, mut was) = (side('-', t::text()), side('+', t::text()));
    change
        .iter()
        .map(|(kind, text)| match kind {
            '@' => vec![(text.clone(), t::dim())],
            '-' => was.next().unwrap_or_default(),
            '+' => now.next().unwrap_or_default(),
            _ => {
                was.next();
                let mut line = now.next().unwrap_or_default();
                line.iter_mut().filter(|p| p.1 == t::text()).for_each(|p| p.1 = around);
                line
            }
        })
        .collect()
}

/// Waits until every text that was asked for is read, as a drawing never does.
#[cfg(test)]
pub fn read_all() {
    while KNOWN.lock().unwrap().reading > 0 {
        std::thread::yield_now();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_text_is_plain_until_it_is_read_and_loses_no_letter_by_it() {
        let text = "fn main() {\r\n\n    let n = 7; // so\n}\n";
        let joined = |all: Vec<Pieces>| -> Vec<String> {
            all.iter().map(|l| l.iter().map(|(text, _)| text.as_str()).collect()).collect()
        };
        assert_eq!(lines(text, "rs", t::text(), false)[0], [("fn main() {".to_string(), t::text())]);
        assert!(waits());
        read_all();
        let known = lines(text, "rs", t::text(), false);
        assert!(known[0].len() > 1, "{known:?}");
        assert_eq!(joined(known), ["fn main() {", "", "    let n = 7; // so", "}"]);
        assert_eq!(joined(lines("x", "", t::text(), false)), ["x"], "of no language it is not asked for");
    }

    #[test]
    fn a_flag_and_a_comment_are_seen_in_what_is_to_be_allowed() {
        lines("rm -rf /srv # all", COMMAND, t::text(), true);
        read_all();
        let of = |seen| lines("rm -rf /srv # all", COMMAND, t::text(), seen).remove(0);
        let (seen, page) = (of(true), of(false));
        let ink = |all: &Pieces, what: &str| all.iter().find(|(text, _)| text.trim() == what).unwrap().1;
        assert_eq!(ink(&seen, "rm"), t::code_word().add_modifier(Modifier::BOLD));
        assert_eq!(ink(&seen, "-rf"), t::code_value());
        assert_eq!((ink(&seen, "# all"), ink(&page, "# all")), (t::soft(), t::dim()));
    }
}
