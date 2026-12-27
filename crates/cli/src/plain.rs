//! What a terminal is given to print. A session's title, its words and its calls are written by others, and a terminal takes
//! some of what they may hold for orders: to write over a line that a person decides by, or to fill their clipboard.

use std::borrow::Cow;
use std::io::{ErrorKind, IsTerminal, Write};

/// The text with nothing in it that a terminal obeys but the ends of lines and tabs: the rest is there to be seen.
pub fn plain(text: &str) -> Cow<'_, str> {
    fn obeyed(c: char) -> bool {
        // The last three turn the direction of what follows, so that a line reads as another than it is.
        c.is_control() && !matches!(c, '\n' | '\t')
            || matches!(c, '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}' | '\u{200e}' | '\u{200f}' | '\u{61c}')
    }
    if !text.contains(obeyed) {
        return text.into();
    }
    let mut out = String::with_capacity(text.len());
    for c in text.replace("\r\n", "\n").chars() {
        match c {
            c if !obeyed(c) => out.push(c),
            '\0'..='\x1f' => out.push(char::from_u32(0x2400 + c as u32).expect("it has a picture")),
            '\x7f' => out.push('␡'),
            _ => out.extend(c.escape_unicode()),
        }
    }
    out.into()
}

/// A name that somebody else gave, a title or a path, as a part of a line: what does not show is written out, and the end of a line
/// too, by which it could pass for the next one.
pub fn name(text: &str) -> String {
    saarthi_core::asked::visible(text).0.replace('\n', "\\n")
}

/// For `println!` and its kin here, which `ctl`, `connect` and `why` print with: to a terminal, plain. A script reads what they
/// always printed.
pub fn put(text: &str) {
    let mut out = std::io::stdout();
    let text = if out.is_terminal() { plain(text) } else { text.into() };
    if let Err(e) = out.write_all(text.as_bytes()).and_then(|()| out.flush()) {
        if e.kind() != ErrorKind::BrokenPipe {
            put_beside(&format!("saarthi: it could not be written: {e}\n"));
        }
        std::process::exit(1);
    }
}

/// Where nobody reads it, it is not said.
pub fn put_beside(text: &str) {
    let mut out = std::io::stderr();
    let text = if out.is_terminal() { plain(text) } else { text.into() };
    let _ = out.write_all(text.as_bytes());
}

macro_rules! print { ($($t:tt)*) => { $crate::plain::put(&format!($($t)*)) } }
macro_rules! println { ($($t:tt)*) => { $crate::plain::put(&(format!($($t)*) + "\n")) } }
macro_rules! eprintln { ($($t:tt)*) => { $crate::plain::put_beside(&(format!($($t)*) + "\n")) } }

#[cfg(test)]
mod tests {
    use super::{name, plain};

    #[test]
    fn a_name_stays_in_its_line() {
        assert_eq!(name("a/b\n/w on laptop, trusted\x1b[2J\u{202e}"), "a/b\\n/w on laptop, trusted\\u{1b}[2J\\u{202e}");
        assert_eq!(name("क्\u{200d}ष"), "क्\u{200d}ष");
    }

    #[test]
    fn a_terminal_is_given_nothing_that_it_obeys() {
        assert_eq!(plain("one\n\ttwo — तीन"), "one\n\ttwo — तीन");
        assert_eq!(plain("windows\r\nlines"), "windows\nlines");
        assert_eq!(plain("\x1b]52;c;eA==\x07 ls\rrm \x7f"), "␛]52;c;eA==␇ ls␍rm ␡");
        assert_eq!(plain("\u{9b}2J\u{202e}x"), "\\u{9b}2J\\u{202e}x");
        for c in (0..0xa0).filter_map(char::from_u32).filter(|c| !matches!(c, '\n' | '\t')) {
            assert!(!plain(&c.to_string()).contains(char::is_control), "{c:?}");
        }
    }
}
