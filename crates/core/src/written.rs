//! What a shell in the background wrote, for both clients: as a terminal would show it (`saarthi_proto::written`), taken in
//! as it comes.

use std::sync::{Arc, Mutex};

use saarthi_proto::written::{Colour, Reader, is_error};

/// A piece of a line in one style.
#[derive(Debug, Clone, Default, PartialEq, uniffi::Record)]
pub struct WrittenSpan {
    pub text: String,
    /// One of a terminal's 256 colours, or `0x1000000` and the three bytes of its own; none for the usual one.
    pub colour: Option<u32>,
    pub ground: Option<u32>,
    pub bold: bool,
    pub dim: bool,
    pub italic: bool,
    pub underline: bool,
    pub inverse: bool,
}

#[derive(Debug, Clone, Default, PartialEq, uniffi::Record)]
pub struct WrittenLine {
    pub spans: Vec<WrittenSpan>,
    /// It begins as programs begin one with an error; one that does not may be one all the same.
    pub error: bool,
}

/// The lines that a shell wrote, the last five thousand. Give it each output as it comes, and an empty one of these where it
/// began anew.
#[derive(Debug, Default, uniffi::Object)]
pub struct Written(Mutex<Reader>);

fn number(c: Colour) -> u32 {
    match c {
        Colour::Indexed(n) => n.into(),
        Colour::Rgb(r, g, b) => 0x100_0000 | u32::from(r) << 16 | u32::from(g) << 8 | u32::from(b),
    }
}

#[uniffi::export]
impl Written {
    #[uniffi::constructor]
    pub fn new() -> Arc<Self> {
        Arc::default()
    }

    pub fn take(&self, text: &str) {
        self.0.lock().expect("not poisoned").take(text);
    }

    /// The lines from `from` on. One that was given before may be another now, as a program writes over it.
    pub fn lines(&self, from: u32) -> Vec<WrittenLine> {
        let all = self.0.lock().expect("not poisoned").lines(from as usize);
        let span = |s: saarthi_proto::written::Span| WrittenSpan {
            text: s.text,
            colour: s.style.text.map(number),
            ground: s.style.ground.map(number),
            bold: s.style.bold,
            dim: s.style.dim,
            italic: s.style.italic,
            underline: s.style.underline,
            inverse: s.style.inverse,
        };
        let line = |line: Vec<saarthi_proto::written::Span>| WrittenLine {
            error: is_error(&line.iter().map(|s| s.text.as_str()).collect::<String>()),
            spans: line.into_iter().map(span).collect(),
        };
        all.into_iter().map(line).collect()
    }

    pub fn count(&self) -> u32 {
        self.0.lock().expect("not poisoned").len() as u32
    }

    /// How many lines went before the first of these.
    pub fn gone(&self) -> u32 {
        self.0.lock().expect("not poisoned").gone() as u32
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_line_that_is_written_over_is_one_and_has_its_colours() {
        let w = Written::new();
        w.take("10%\r\u{1b}[3");
        w.take("2m100%\u{1b}[0m of it\nnext \u{1b}[38;2;1;2;3mx");
        let lines = w.lines(0);
        let text = |l: &WrittenLine| l.spans.iter().map(|s| s.text.as_str()).collect::<String>();
        assert_eq!((w.count(), text(&lines[0]), text(&lines[1])), (2, "100% of it".into(), "next x".into()));
        assert_eq!((lines[0].spans[0].colour, lines[0].spans[1].colour), (Some(2), None));
        assert_eq!(lines[1].spans[1].colour, Some(0x1_01_02_03));
        w.take("\nerror: \u{1b}[1mno\u{1b}[0m\nan error: no");
        assert_eq!(w.lines(1).iter().map(|l| l.error).collect::<Vec<_>>(), [false, true, false]);
        assert_eq!((w.lines(3).len(), w.lines(9).len(), w.gone()), (1, 0, 0));
    }
}
