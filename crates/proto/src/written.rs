//! What a program wrote, as a terminal would show it: lines that write over themselves stand as they are at the end, colours are
//! colours, and all else that a terminal does by a sign is left out. For the output of a shell in the background, which was
//! written into a file and is anybody's text ([[EXP-20261228-39sbs7]]).

use std::collections::BTreeMap;

/// How many lines are kept, the last ones, and how long one can be: a program may write either without an end.
const LINES: usize = 5000;
const LONGEST: usize = 4000;
/// How wide all of them are together, with what is empty between their letters: a few bytes make a line of the longest.
const WIDEST: usize = 500_000;

/// A colour as a terminal has it: one of 256, or its own.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Colour {
    Indexed(u8),
    Rgb(u8, u8, u8),
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Style {
    pub text: Option<Colour>,
    pub ground: Option<Colour>,
    pub bold: bool,
    pub dim: bool,
    pub italic: bool,
    pub underline: bool,
    pub inverse: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Span {
    pub text: String,
    pub style: Style,
}

/// What is written in a line, by its column. What was only passed over is not there, so that a sign costs no more than its bytes.
type Line = BTreeMap<u16, (char, Style)>;

fn wide(line: &Line) -> usize {
    line.last_key_value().map_or(0, |(col, _)| usize::from(*col) + 1)
}

/// Its letters in their places, with blanks between them.
fn letters(line: &Line) -> impl Iterator<Item = (char, Style)> {
    let mut next = 0;
    line.iter().flat_map(move |(col, cell)| {
        let blanks = std::mem::replace(&mut next, col + 1)..*col;
        blanks.map(|_| (' ', Style::default())).chain([*cell])
    })
}

/// Takes what was written in pieces that are cut anywhere.
#[derive(Debug, Default)]
pub struct Reader {
    lines: Vec<Line>,
    /// How wide they are together.
    wide: usize,
    row: usize,
    col: usize,
    style: Style,
    /// The beginning of a sign whose end has not come.
    part: String,
    /// How many lines went that were before these.
    gone: usize,
}

/// What turns the words of a line round: it is written out, so that nobody reads them otherwise than they are.
fn turns(c: char) -> bool {
    matches!(c, '\u{61c}' | '\u{200e}' | '\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}')
}

/// What is not to stand in a text of somebody else's: it does not show, or moves what is beside it.
pub fn hidden(c: char) -> bool {
    turns(c) || dropped(c)
}

/// Whether nobody sees that a character is there, also of those that belong in a text: what joins the letters of a word or the
/// parts of an emoji, and what chooses its form. The ends of lines are none.
pub fn unseen(c: char) -> bool {
    matches!(u32::from(c), 0xAD | 0x34F | 0x61C | 0x115F..=0x1160 | 0x17B4..=0x17B5 | 0x180B..=0x180F | 0x200B..=0x200F
        | 0x202A..=0x202E | 0x2060..=0x206F | 0x3164 | 0xFE00..=0xFE0F | 0xFEFF | 0xFFA0 | 0xFFF0..=0xFFFB
        | 0x1BCA0..=0x1BCA3 | 0x1D173..=0x1D17A | 0xE0000..=0xE0FFF)
}

/// A prompt as it is typed at a terminal, but for its control characters, which are for whoever types it to refuse: line ends and
/// tabs made plain, without what nobody sees, and with no backslash at the end, which would make the Enter a new line. What is so
/// already stays.
pub fn typed(prompt: &str) -> String {
    let prompt = prompt.replace("\r\n", "\n").replace(['\r', '\u{2028}', '\u{2029}'], "\n").replace('\t', "    ");
    let mut out = String::with_capacity(prompt.len());
    for c in prompt.chars() {
        // What joins the parts of an emoji or the letters of a word stays.
        let joins = matches!(c, '\u{200c}' | '\u{200d}' | '\u{fe00}'..='\u{fe0f}' | '\u{e0020}'..='\u{e007f}');
        let to = out.chars().next_back();
        let keycap = c == '\u{fe0f}' && to.is_some_and(|p| p.is_ascii_digit() || "#*".contains(p));
        if !unseen(c) || joins && to.is_some_and(|p| !p.is_ascii()) || keycap {
            out.push(c);
        }
    }
    if out.ends_with('\\') {
        out.push(' ');
    }
    out
}

/// What nobody sees, and what a text shown to somebody goes without.
fn dropped(c: char) -> bool {
    c.is_control()
        || matches!(
            c,
            '\u{ad}' | '\u{115f}' | '\u{1160}' | '\u{180e}' | '\u{200b}' | '\u{2028}' | '\u{2029}' | '\u{3164}'
        )
        || matches!(c, '\u{2060}'..='\u{206f}' | '\u{feff}' | '\u{ffa0}' | '\u{fff0}'..='\u{fffb}' | '\u{e0000}'..='\u{e0fff}')
}

impl Reader {
    pub fn take(&mut self, text: &str) {
        let whole = std::mem::take(&mut self.part) + text;
        let mut rest = whole.as_str();
        while let Some(c) = rest.chars().next() {
            if c != '\u{1b}' {
                self.put(c);
                rest = &rest[c.len_utf8()..];
                continue;
            }
            match sign(rest) {
                Some((len, does)) => {
                    if let Some((by, last)) = does {
                        self.does(by, last);
                    }
                    rest = &rest[len..];
                }
                // Its end is to come, unless it is none.
                None if rest.len() < 256 => {
                    self.part = rest.into();
                    return;
                }
                None => rest = &rest[1..],
            }
        }
    }

    /// Changes the line that is written in.
    fn line(&mut self, does: impl FnOnce(&mut Line)) {
        while self.lines.len() <= self.row {
            self.lines.push(Line::new());
        }
        let line = &mut self.lines[self.row];
        self.wide -= wide(line);
        does(line);
        self.wide += wide(line);
        if self.wide > WIDEST {
            // More than has to go, as each time takes as long as all.
            let mut left = self.wide;
            let mut first = 0;
            while first < self.row && left > WIDEST / 10 * 9 {
                left -= wide(&self.lines[first]);
                first += 1;
            }
            self.goes(first);
        }
    }

    /// The first of them go.
    fn goes(&mut self, first: usize) {
        self.wide -= self.lines.drain(..first).map(|l| wide(&l)).sum::<usize>();
        (self.row, self.gone) = (self.row - first, self.gone + first);
    }

    fn put(&mut self, c: char) {
        match c {
            '\n' => {
                self.line(|_| ());
                (self.row, self.col) = (self.row + 1, 0);
                if self.row >= LINES {
                    self.goes(LINES / 10);
                }
            }
            '\r' => self.col = 0,
            '\u{8}' => self.col = self.col.saturating_sub(1),
            '\t' => self.col = (self.col / 8 + 1) * 8,
            c if turns(c) => c.escape_unicode().for_each(|c| self.put(c)),
            c if dropped(c) => {}
            c => {
                let (col, style) = (self.col, self.style);
                self.col += 1;
                if col < LONGEST {
                    self.line(|line| _ = line.insert(col as u16, (c, style)));
                }
            }
        }
    }

    fn does(&mut self, by: Vec<u32>, last: char) {
        let n = by.first().copied().unwrap_or(0);
        let steps = (n.max(1) as usize).min(LONGEST);
        let col = self.col;
        // Letter by letter: none goes twice.
        let from = |line: &mut Line| {
            while line.last_entry().filter(|c| usize::from(*c.key()) >= col).map(|c| c.remove()).is_some() {}
        };
        let upto = |line: &mut Line| {
            while line.first_entry().filter(|c| usize::from(*c.key()) <= col).map(|c| c.remove()).is_some() {}
        };
        match last {
            'm' => self.styled(&by),
            'K' => match n {
                0 => self.line(from),
                1 => self.line(upto),
                _ => self.line(Line::clear),
            },
            'J' if n == 0 => {
                self.line(from);
                self.wide -= self.lines.drain(self.row + 1..).map(|l| wide(&l)).sum::<usize>();
            }
            'J' => {
                self.gone += self.lines.len();
                (self.lines, self.wide, self.row, self.col) = (Vec::new(), 0, 0, 0);
            }
            'A' | 'F' => self.row = self.row.saturating_sub(steps),
            'B' | 'E' => self.row = (self.row + steps).min(self.lines.len().saturating_sub(1).max(self.row)),
            'C' => self.col = (self.col + steps).min(LONGEST),
            'D' => self.col = self.col.saturating_sub(steps),
            'G' => self.col = steps - 1,
            _ => {}
        }
        if matches!(last, 'E' | 'F') {
            self.col = 0;
        }
    }

    fn styled(&mut self, by: &[u32]) {
        let mut all = by.iter().copied();
        if by.is_empty() {
            self.style = Style::default();
        }
        let s = &mut self.style;
        while let Some(n) = all.next() {
            let small = |n: u32| Some(Colour::Indexed(n as u8));
            match n {
                0 => *s = Style::default(),
                1 => s.bold = true,
                2 => s.dim = true,
                3 => s.italic = true,
                4 => s.underline = true,
                7 => s.inverse = true,
                22 => (s.bold, s.dim) = (false, false),
                23 => s.italic = false,
                24 => s.underline = false,
                27 => s.inverse = false,
                30..=37 => s.text = small(n - 30),
                39 => s.text = None,
                40..=47 => s.ground = small(n - 40),
                49 => s.ground = None,
                90..=97 => s.text = small(n - 82),
                100..=107 => s.ground = small(n - 92),
                38 | 48 => {
                    let mut next = || all.next().unwrap_or(0).min(255) as u8;
                    let colour = match next() {
                        5 => Some(Colour::Indexed(next())),
                        2 => Some(Colour::Rgb(next(), next(), next())),
                        _ => None,
                    };
                    if n == 38 { s.text = colour } else { s.ground = colour }
                }
                _ => {}
            }
        }
    }

    /// How many lines were there before the first of these.
    pub fn gone(&self) -> usize {
        self.gone
    }

    pub fn len(&self) -> usize {
        self.lines.len()
    }

    pub fn is_empty(&self) -> bool {
        self.lines.is_empty()
    }

    /// The lines from `from` on, each in pieces of one style, with nothing at their ends that is not seen.
    pub fn lines(&self, from: usize) -> Vec<Vec<Span>> {
        let shown = |line: &Line| {
            let seen = |(_, (c, style)): &(&u16, &(char, Style))| *c != ' ' || style.ground.is_some() || style.inverse;
            let most = line.iter().rfind(seen).map_or(0, |(col, _)| usize::from(*col) + 1);
            let mut out: Vec<Span> = Vec::new();
            for (c, style) in letters(line).take(most) {
                match out.last_mut() {
                    Some(s) if s.style == style => s.text.push(c),
                    _ => out.push(Span { text: c.into(), style }),
                }
            }
            out
        };
        self.lines.iter().skip(from).map(shown).collect()
    }

    fn plain(&self) -> impl DoubleEndedIterator<Item = String> {
        self.lines.iter().map(|l| letters(l).map(|c| c.0).collect::<String>())
    }
}

/// A sign that begins `text`: how long it is, and what it does if that is anything here. Nothing for one whose end is missing.
#[allow(clippy::type_complexity)]
fn sign(text: &str) -> Option<(usize, Option<(Vec<u32>, char)>)> {
    let bytes = text.as_bytes();
    match bytes.get(1)? {
        b'[' => {
            let end = 2 + bytes[2..].iter().position(|b| (0x40..=0x7e).contains(b) || *b < 0x20 || *b >= 0x80)?;
            if !(0x40..=0x7e).contains(&bytes[end]) {
                return Some((end, None));
            }
            let by = &text[2..end];
            // One of a kind that begins with a mark is a terminal's own matter.
            if by.starts_with(|c: char| !c.is_ascii_digit() && c != ';') {
                return Some((end + 1, None));
            }
            let by = by.split([';', ':']).take(32).map(|n| n.parse().unwrap_or(0)).collect::<Vec<u32>>();
            let by = if text[2..end].is_empty() { Vec::new() } else { by };
            Some((end + 1, Some((by, bytes[end] as char))))
        }
        // A title, a link and such, to a bell or its own end.
        b']' | b'P' | b'X' | b'^' | b'_' => {
            let end = bytes[2..].iter().position(|b| *b == 7 || *b == 0x1b)? + 2;
            let two = bytes[end] == 0x1b;
            if two && bytes.get(end + 1)? != &b'\\' {
                return Some((end, None));
            }
            Some((end + 1 + usize::from(two), None))
        }
        b'(' | b')' | b'#' | b'%' => bytes.get(2).map(|b| (if b.is_ascii() { 3 } else { 2 }, None)),
        b if b.is_ascii() => Some((2, None)),
        _ => Some((1, None)),
    }
}

/// The last line that has anything in it, by the end of what was written, at most `most` letters of it.
pub fn last_line(end: &str, most: usize) -> String {
    let mut r = Reader::default();
    r.take(end);
    let line = r.plain().rev().find(|l| !l.trim().is_empty()).unwrap_or_default();
    line.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(most).collect()
}

/// Whether a line begins as programs begin one with an error. It is the word that is looked for and nothing else.
pub fn is_error(line: &str) -> bool {
    let line = line.trim_start();
    let low: String = line.chars().take(24).collect::<String>().to_lowercase();
    ["error:", "error[", "fatal:", "fatal error", "panic:", "traceback (most recent", "npm err!"]
        .iter()
        .any(|w| low.starts_with(w))
        || (low.starts_with("thread '") && line.contains("panicked at"))
}

/// The first line that [`is_error`]; there may be an error and no such line.
pub fn first_error(text: &str, most: usize) -> Option<String> {
    let mut r = Reader::default();
    r.take(text);
    r.plain()
        .find(|l| is_error(l))
        .map(|l| l.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(most).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn plain(text: &str) -> Vec<String> {
        let mut r = Reader::default();
        r.take(text);
        r.lines(0).iter().map(|l| l.iter().map(|s| s.text.as_str()).collect()).collect()
    }

    #[test]
    fn a_line_stands_as_it_is_at_the_end() {
        assert_eq!(plain("10%\r50%\r100% done\nnext"), ["100% done", "next"]);
        assert_eq!(plain("downloading\rok"), ["okwnloading"], "as a terminal has it");
        assert_eq!(plain("downloading\r\u{1b}[Kok"), ["ok"]);
        assert_eq!(plain("a\r\nb\r\n"), ["a", "b"]);
        assert_eq!(
            plain("one\ntwo\n\u{1b}[2A\u{1b}[2Kuno\n\u{1b}[2Kdos\nthree"),
            ["uno", "dos", "three"],
            "several at once"
        );
        assert_eq!(plain("a\tb\u{8}c"), ["a       c"]);
        assert_eq!(plain("\u{1b}]0;a title\u{7}\u{1b}]8;;http://x\u{1b}\\link\u{1b}[?25l\u{1b}(B!"), ["link!"]);
        assert_eq!(plain("a\u{200b}\u{ad}\u{180e}\u{e0041}\u{0}c"), ["ac"]);
        assert_eq!(plain("a\u{202e}b\u{61c}c"), ["a\\u{202e}b\\u{61c}c"], "nothing turns it round unseen");
        assert_eq!(plain("क्\u{200d}ष"), ["क्\u{200d}ष"]);
        assert_eq!(plain("\u{1b}[10Cx\u{1b}[3Dabcdef\u{1b}[9G\u{1b}[1Kz"), ["        zbcdef"]);
        let many = (0..1000).map(|i| format!("{i}/1000\r")).collect::<String>();
        assert_eq!(last_line(&(many + "\n\n   \n"), 80), "999/1000");
    }

    #[test]
    fn it_is_the_same_wherever_the_pieces_are_cut() {
        let all =
            "\u{1b}[1;38;5;208mwarn\u{1b}[0m: \u{1b}]0;t\u{7}x\r\u{1b}[31mW\u{1b}[39m\nनमस्ते\u{1b}[48;2;1;2;3m!\u{1b}[m";
        let mut whole = Reader::default();
        whole.take(all);
        for cut in 1..all.chars().count() {
            let mut r = Reader::default();
            let letters: Vec<char> = all.chars().collect();
            letters.chunks(cut).for_each(|c| r.take(&c.iter().collect::<String>()));
            assert_eq!(r.lines(0), whole.lines(0), "{cut}");
        }
        let first = &whole.lines(0)[0];
        assert_eq!((first[0].text.as_str(), first[0].style.text), ("W", Some(Colour::Indexed(1))));
        assert_eq!((first[1].text.as_str(), first[1].style.bold), ("arn", true));
        let last = whole.lines(1)[0].last().unwrap().clone();
        assert_eq!((last.text.as_str(), last.style.ground), ("!", Some(Colour::Rgb(1, 2, 3))));
    }

    #[test]
    fn no_text_makes_it_grow_without_end_or_fall_over() {
        let mut r = Reader::default();
        r.take(&"x".repeat(1 << 20));
        assert_eq!(r.lines(0)[0][0].text.len(), LONGEST);
        r.take(&"line\n".repeat(20_000));
        assert!(r.len() <= LINES && r.gone() + r.len() >= 20_000, "{} {}", r.len(), r.gone());
        // A few bytes that make a line of the longest: however many, and also from the last line up.
        for sign in ["\u{1b}[3990CX\n", "\u{1b}[3999GX\r\u{1b}[K\n", "\u{1b}[3999G.\u{1b}[1K", "\t\t\t\t\t\t\t\tX\n"] {
            for up in ["", "\u{1b}[999A", "\u{1b}[2A"] {
                let mut r = Reader::default();
                for _ in 0..200 {
                    r.take(&(sign.repeat(100) + up));
                    let all: usize = r.lines.iter().map(wide).sum();
                    assert!(r.wide == all && all <= WIDEST + LONGEST, "{sign:?} {up:?}: {all} {}", r.wide);
                }
                assert!(r.lines.iter().map(Line::len).sum::<usize>() <= 20_000, "no more than was written");
            }
        }
        let odd = [
            "\u{1b}[999999999999A",
            "\u{1b}[;;;;m",
            "\u{1b}[38m",
            "\u{1b}[99999G",
            "\u{1b}",
            "\u{1b}[",
            "\u{1b}[1é",
            "\u{1b}]",
            "\u{1b}é",
            "\u{1b}[999B",
            "\u{1b}[2J",
        ];
        for a in odd {
            for b in odd {
                let mut r = Reader::default();
                r.take(&format!("a{a}b{b}c\n{a}"));
                r.take("d");
                assert!(r.len() < 1000);
            }
        }
        let mut never = Reader::default();
        never.take("\u{1b}]");
        (0..100).for_each(|_| never.take("title without an end "));
        assert!(!never.is_empty(), "it is text after all");
    }

    #[test]
    fn an_error_is_a_line_that_begins_as_one() {
        let said = "0 errors\n\u{1b}[31merror[E0433]\u{1b}[0m: cannot find\n  --> x\nerror: aborting";
        assert_eq!(first_error(said, 80).unwrap(), "error[E0433]: cannot find");
        assert_eq!(
            first_error("thread 'main' panicked at src/x.rs:1:1:\nboom", 30).unwrap(),
            "thread 'main' panicked at src/"
        );
        assert_eq!(first_error("it went wrong\nan error: maybe", 80), None);
    }
}
