//! How things look, by what they mean, over the design's tokens (ADR-0102, ADR-0106): no screen names a colour. What
//! the terminal can do of it is a [`Look`], set once before the first drawing.

use std::cell::Cell;
use std::num::NonZeroU16;

use ratatui::buffer::{Buffer, CellDiffOption};
use ratatui::layout::Rect;
use ratatui::style::{Color, Modifier, Style, Styled};
use ratatui::text::{Line, Span};
use saarthi_core::vocabulary::SessionState;
use unicode_width::UnicodeWidthStr;

use super::tokens::{DAY, DUSK, Role, THEMES, Theme};

pub type Rgb = (u8, u8, u8);

/// How many colours the terminal has.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Depth {
    /// `NO_COLOR`: weight, dimness and the signs say it all.
    None,
    Sixteen,
    Many,
    Full,
}

#[derive(Clone, Copy)]
pub struct Look {
    pub theme: &'static Theme,
    pub depth: Depth,
    /// The theme's ground, strips and surfaces, which are drawn only where the theme was asked for.
    pub painted: bool,
    /// The ground everything stands on, when it is known.
    pub ground: Option<Rgb>,
    /// The terminal draws a Hindi word whole (OSC 66).
    pub hindi: bool,
    /// It can show braille.
    pub dots: bool,
}

thread_local! {
    static LOOK: Cell<Look> =
        const { Cell::new(Look { theme: &DUSK, depth: Depth::Full, painted: false, ground: None, hindi: false, dots: true }) };
}

pub fn set(look: Look) {
    LOOK.set(look);
}

fn look() -> Look {
    LOOK.get()
}

impl Look {
    /// What is asked for in `ctl.toml` or the environment, on what the terminal said of itself.
    pub fn of(theme: Option<&str>, hindi: bool, depth: Depth, told: super::ask::Told) -> anyhow::Result<Self> {
        let asked = match theme.unwrap_or("terminal") {
            "terminal" => None,
            name => Some(*THEMES.iter().find(|t| t.name == name).ok_or_else(|| {
                let all: Vec<&str> = THEMES.iter().map(|t| t.name).collect();
                anyhow::anyhow!("no theme {name:?}: terminal, {}", all.join(", "))
            })?),
        };
        let light = told.ground.is_some_and(|(r, g, b)| 299 * r as u32 + 587 * g as u32 + 114 * b as u32 > 128_000);
        Ok(Look {
            theme: asked.unwrap_or(if light { &DAY } else { &DUSK }),
            depth,
            painted: asked.is_some() && depth != Depth::None,
            ground: asked.map(|t| rgb(&t.ground)).or(told.ground),
            hindi: hindi && told.hindi,
            dots: true,
        })
    }
}

/// How many colours, as the environment says: `NO_COLOR`, then `COLORTERM`, then `TERM`.
pub fn depth(env: impl Fn(&str) -> Option<String>) -> Depth {
    let is = |name: &str| env(name).filter(|v| !v.is_empty()).unwrap_or_default();
    let term = is("TERM");
    if !is("NO_COLOR").is_empty() || term == "dumb" {
        Depth::None
    } else if ["truecolor", "24bit"].contains(&is("COLORTERM").as_str()) || term.contains("direct") {
        Depth::Full
    } else if term.contains("256") || ["kitty", "ghostty", "alacritty"].iter().any(|t| term.contains(t)) {
        Depth::Many
    } else {
        Depth::Sixteen
    }
}

/// Whether braille can be shown, as the environment says: not in a locale without UTF-8, nor on a console with a font of 256
/// or 512 signs.
pub fn dots(env: impl Fn(&str) -> Option<String>) -> bool {
    let is = |name: &str| env(name).filter(|v| !v.is_empty());
    let locale = is("LC_ALL").or_else(|| is("LC_CTYPE")).or_else(|| is("LANG")).unwrap_or_default().to_lowercase();
    let term = is("TERM").unwrap_or_default();
    // Many a Mac says nothing of its locale, and takes UTF-8.
    let utf8 = locale.is_empty() || locale.contains("utf-8") || locale.contains("utf8");
    utf8 && !["dumb", "linux", "cons25"].contains(&term.as_str()) && !term.starts_with("vt")
}

/// saarthi's mark beside its name: the wheel as a ring of dots.
pub fn mark_of_ours() -> &'static str {
    if look().dots { "⢎⡱" } else { "⊕" }
}

/// Whether signs beyond the usual can be shown: braille, and steps of a block.
pub fn dots_shown() -> bool {
    look().dots
}

fn rgb(role: &Role) -> Rgb {
    match role.rgb {
        Color::Rgb(r, g, b) => (r, g, b),
        _ => (0, 0, 0),
    }
}

/// `a` with a part of `b` in it.
fn mix(a: Rgb, b: Rgb, part: f32) -> Rgb {
    let of = |a: u8, b: u8| (a as f32 + (b as f32 - a as f32) * part).round() as u8;
    (of(a.0, b.0), of(a.1, b.1), of(a.2, b.2))
}

/// The nearest of the 240 colours that every terminal of 256 has alike.
fn nearest(c: Rgb) -> u8 {
    let level = |v: u8| if v < 48 { 0 } else { ((v as u16).saturating_sub(35) / 40).min(5) as u8 };
    let value = |l: u8| if l == 0 { 0 } else { 55 + 40 * l };
    let far = |x: Rgb| {
        let d = |a: u8, b: u8| (a as i32 - b as i32).pow(2);
        d(x.0, c.0) + d(x.1, c.1) + d(x.2, c.2)
    };
    let (r, g, b) = (level(c.0), level(c.1), level(c.2));
    let grey = ((c.0 as u16 + c.1 as u16 + c.2 as u16) / 3).saturating_sub(3) / 10;
    let grey = grey.min(23) as u8;
    let cube = (value(r), value(g), value(b));
    if far((8 + 10 * grey, 8 + 10 * grey, 8 + 10 * grey)) < far(cube) { 232 + grey } else { 16 + 36 * r + 6 * g + b }
}

fn color(c: Rgb) -> Color {
    match look().depth {
        Depth::Full => Color::Rgb(c.0, c.1, c.2),
        Depth::Many => Color::Indexed(nearest(c)),
        _ => Color::Reset,
    }
}

fn ink(role: fn(&Theme) -> &Role) -> Style {
    let l = look();
    let role = role(l.theme);
    match l.depth {
        Depth::Full | Depth::Many => Style::new().fg(color(rgb(role))),
        Depth::Sixteen => Style::new().fg(role.ansi),
        Depth::None => Style::new(),
    }
}

/// A ground lifted a little towards a role: the theme's own where it is painted, worked out where the terminal's is known.
fn lift(own: fn(&Theme) -> &Role, towards: fn(&Theme) -> &Role, part: f32) -> Style {
    let l = look();
    if !matches!(l.depth, Depth::Full | Depth::Many) {
        return Style::new();
    }
    match l.ground {
        _ if l.painted => Style::new().bg(color(rgb(own(l.theme)))),
        Some(g) => Style::new().bg(color(mix(g, rgb(towards(l.theme)), part))),
        None => Style::new(),
    }
}

fn few() -> bool {
    matches!(look().depth, Depth::Sixteen | Depth::None)
}

/// The page itself, under everything.
pub fn page() -> Style {
    let l = look();
    if l.painted { ink(|t| &t.text).bg(ground_of(|t| &t.ground)) } else { Style::new() }
}

/// The strip at the head and the foot.
pub fn strip() -> Style {
    if look().painted { Style::new().bg(ground_of(|t| &t.shade)) } else { Style::new() }
}

fn ground_of(role: fn(&Theme) -> &Role) -> Color {
    let l = look();
    if l.depth == Depth::Sixteen { role(l.theme).ansi } else { color(rgb(role(l.theme))) }
}

/// Whether the strips are seen, so that no line has to part them from the page.
pub fn painted() -> bool {
    look().painted && look().depth != Depth::Sixteen
}

/// What a person or Claude wrote.
pub fn text() -> Style {
    if look().painted { ink(|t| &t.text) } else { Style::new() }
}

/// Titles, values, keys.
pub fn strong() -> Style {
    text().add_modifier(Modifier::BOLD)
}

/// Second lines.
pub fn soft() -> Style {
    if few() { Style::new() } else { ink(|t| &t.text_soft) }
}

/// Facts at the edge of sight. In 16 colours its grey is the ground itself in some schemes, so it is dimmed instead.
pub fn dim() -> Style {
    if few() { Style::new().add_modifier(Modifier::DIM) } else { ink(|t| &t.text_dim) }
}

/// Without colours what matters is bold.
fn said(s: Style) -> Style {
    if look().depth == Depth::None { s.add_modifier(Modifier::BOLD) } else { s }
}

/// What needs the person, and nothing else.
pub fn asks() -> Style {
    said(ink(|t| &t.attention))
}

pub fn asks_rule() -> Style {
    ink(|t| &t.attention_rule)
}

/// At work.
pub fn works() -> Style {
    ink(|t| &t.run)
}

/// The wheel; what was added, what passed.
pub fn bright() -> Style {
    ink(|t| &t.run_bright)
}

/// Failed, removed, running out, or not to be undone.
pub fn bad() -> Style {
    said(ink(|t| &t.bad))
}

/// Where the person is: the mark at what is chosen and the cursor. Never text.
pub fn place() -> Style {
    ink(|t| &t.place)
}

/// Hairlines.
pub fn rule() -> Style {
    if look().depth == Depth::None { Style::new().add_modifier(Modifier::DIM) } else { ink(|t| &t.rule) }
}

/// The edge of a pane.
pub fn edge() -> Style {
    if look().depth == Depth::None { Style::new() } else { ink(|t| &t.rule_strong) }
}

/// Behind what is chosen, whose mark is [`CHOSEN`]: the one way it is shown, in a list, a picker and a form.
pub fn chosen() -> Style {
    if look().ground.is_none() && !few() && !look().painted {
        return Style::new().bg(Color::Indexed(236));
    }
    lift(|t| &t.surface, |t| &t.text, 0.09)
}

/// Behind a block of code, or not at all where its ground is not known.
pub fn block() -> Style {
    lift(|t| &t.shade, |t| &t.text, 0.05)
}

/// Whether there are words to hang, which need the row under their heading.
pub fn hangs() -> bool {
    look().hindi
}

/// Code in a sentence.
pub fn code() -> Style {
    if few() { Style::new().add_modifier(Modifier::UNDERLINED) } else { chosen() }
}

/// The parts of code: the language's words and a command's programs, what is in quotes, and numbers, options and variables.
/// In 16 colours they have the text's own ink: of the two that mean nothing else, blue is hardly read on a dark ground (1.5 to
/// 3.9) and green on a light one (2.2 to 3.4), and an option is what one has to see before one allows.
pub fn code_word() -> Style {
    ink(|t| &t.code_word)
}

pub fn code_text() -> Style {
    ink(|t| &t.code_text)
}

pub fn code_value() -> Style {
    ink(|t| &t.code_value)
}

pub fn added() -> Style {
    bright().patch(lift(|t| &t.run_wash, |t| &t.run_bright, 0.13))
}

pub fn removed() -> Style {
    bad().patch(lift(|t| &t.bad_wash, |t| &t.bad, 0.13))
}

/// Behind what is looked for.
pub fn found() -> Style {
    if few() { Style::new().add_modifier(Modifier::REVERSED) } else { Style::new().bg(ground_of(|t| &t.rule_strong)) }
}

/// The weight of one ink on another, as WCAG counts it.
fn contrast(a: Rgb, b: Rgb) -> f32 {
    let part = |v: u8| {
        let v = v as f32 / 255.0;
        if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) }
    };
    let light = |c: Rgb| 0.2126 * part(c.0) + 0.7152 * part(c.1) + 0.0722 * part(c.2);
    let (a, b) = (light(a), light(b));
    (a.max(b) + 0.05) / (a.min(b) + 0.05)
}

/// What a program wrote, in its colours: a terminal's sixteen are roles of the theme, and one of its own is kept where it can
/// be read. In a line that begins as an error the rest is as [`bad`].
pub fn written(s: &saarthi_core::written::WrittenSpan, error: bool) -> Style {
    let step = |n: u32| if n == 0 { 0 } else { 55 + 40 * n as u8 };
    let usual = if error { bad() } else { text() };
    let own = |c: Rgb| {
        let l = look();
        let ground = l.ground.filter(|_| !l.painted).unwrap_or(rgb(&l.theme.ground));
        (!few() && contrast(c, ground) >= 4.5).then(|| Style::new().fg(color(c)))
    };
    let ink = match s.colour {
        None if s.dim => soft(),
        None => usual,
        Some(0 | 8) => dim(),
        Some(1 | 9) => bad(),
        Some(2 | 10) => bright(),
        Some(3 | 11) => code_value(),
        Some(4 | 12) => code_text(),
        Some(5 | 13) => code_word(),
        Some(6 | 14) => works(),
        Some(7 | 15) => text(),
        Some(c @ 16..232) => own((step((c - 16) / 36), step((c - 16) / 6 % 6), step((c - 16) % 6))).unwrap_or(usual),
        Some(c @ 232..256) => own([8 + 10 * (c - 232) as u8; 3].into()).unwrap_or(usual),
        Some(c) => own(((c >> 16) as u8, (c >> 8) as u8, c as u8)).unwrap_or(usual),
    };
    let mut ink = if s.inverse || s.ground.is_some() { ink.patch(chosen()) } else { ink };
    for (is, how) in [(s.bold, Modifier::BOLD), (s.italic, Modifier::ITALIC), (s.underline, Modifier::UNDERLINED)] {
        ink = if is { ink.add_modifier(how) } else { ink };
    }
    ink
}

/// How a session stands.
pub fn state(state: SessionState) -> Style {
    match state {
        SessionState::NeedsYou => asks(),
        SessionState::Working => bright(),
        SessionState::Waits | SessionState::Ready => soft(),
        SessionState::Ended => dim(),
    }
}

/// The mark at what is chosen, in [`place`].
pub const CHOSEN: &str = "▐";
/// What a person writes stands behind it, and nothing else does.
pub const PROMPT: &str = "❯";
/// The cursor, in [`place`].
pub const CURSOR: &str = "█";

/// The mark's cell, or an empty one.
pub fn mark(on: bool) -> Span<'static> {
    if on { Span::styled(CHOSEN, place()) } else { Span::raw(" ") }
}

/// A line of a list or a picker, `width` wide: the mark and the ground behind it when it is chosen.
pub fn pick(on: bool, line: Line<'static>, width: usize) -> Line<'static> {
    let mut line = line;
    line.spans.insert(0, mark(on));
    if on {
        line.spans.push(Span::raw(" ".repeat(width.saturating_sub(line.width()))));
        line = line.ink(chosen());
    }
    line
}

pub fn cursor() -> Span<'static> {
    Span::styled(CURSOR, place())
}

/// The wheel, which turns an eighth in a second, as the drawn one does.
pub fn wheel(now_ms: i64) -> &'static str {
    if (now_ms / 1000).rem_euclid(2) == 0 { "⊕" } else { "⊗" }
}

/// Adds a style to a span's or a line's own.
pub trait Ink: Sized {
    fn ink(self, s: Style) -> Self;
}

impl<T: Styled<Item = T>> Ink for T {
    fn ink(self, s: Style) -> T {
        let own = self.style();
        self.set_style(own.patch(s))
    }
}

/// A heading's two words. The Hindi takes twice `half` cells at three quarters of double size, where its own headline
/// falls on the box rule. It stands in the middle of them with some to spare, as each font has its own width for a word
/// and what does not fit is cut off.
#[derive(Clone, Copy)]
pub struct Word {
    pub hindi: &'static str,
    half: u16,
    pub english: &'static str,
}

const fn word(hindi: &'static str, half: u16, english: &'static str) -> Word {
    Word { hindi, half, english }
}

pub const WORDS: [Word; 14] = [
    word("आज्ञा", 4, "needs you"),
    word("कार्यरत", 5, "working"),
    word("परिणाम", 5, "ready"),
    word("प्रश्न", 4, "Claude asks"),
    word("निर्देश", 4, "your prompt"),
    word("इतिहास", 5, "history"),
    word("यंत्र", 3, "machines"),
    word("कोष", 3, "accounts"),
    word("उपयोग", 4, "usage"),
    word("नव सत्र", 5, "new session"),
    word("टर्मिनल", 5, "background shells"),
    word("बुद्धि", 4, "model and effort"),
    word("विश्राम", 5, "all quiet"),
    word("अनुमति", 5, "permission mode"),
];
pub const NEEDS_YOU: usize = 0;
pub const WORKING: usize = 1;
pub const READY: usize = 2;
pub const ASKS: usize = 3;
pub const YOUR_PROMPT: usize = 4;
pub const HISTORY: usize = 5;
pub const MACHINES: usize = 6;
pub const ACCOUNTS: usize = 7;
pub const USAGE: usize = 8;
pub const NEW_SESSION: usize = 9;
pub const SHELLS: usize = 10;
pub const MODEL: usize = 11;
pub const QUIET: usize = 12;
pub const PERMISSION: usize = 13;

/// Where a word is to hang: a character of nobody's, found again in what was drawn.
const HOOK: u32 = 0xE1A0;

/// A heading: the box rule with the word in it, the Hindi hanging from it where it can be drawn, then `note` at the
/// right end. What stands under it has to leave the row below the word free.
pub fn heading(
    word: usize,
    english: Option<&str>,
    note: Span<'static>,
    ink: Style,
    line: Style,
    width: usize,
) -> Line<'static> {
    let w = WORDS[word];
    let mut spans = vec![Span::styled("── ", line)];
    if look().hindi {
        spans.push(Span::styled(hook(word), ink));
        spans.push(Span::raw(" "));
    }
    spans.push(Span::styled(english.unwrap_or(w.english).to_string(), strong()));
    spans.push(Span::raw(" "));
    let used: usize = spans.iter().map(|s| s.width()).sum::<usize>();
    let tail = if note.content.is_empty() { 0 } else { note.width() + 1 };
    spans.push(Span::styled("─".repeat(width.saturating_sub(used + tail)), line));
    if tail > 0 {
        spans.push(Span::raw(" "));
        spans.push(note);
    }
    Line::from(spans)
}

fn hook(word: usize) -> String {
    let mark = char::from_u32(HOOK + word as u32).expect("a private character");
    format!("{mark}{}", " ".repeat(2 * WORDS[word].half as usize - 1))
}

/// Puts the words on their hooks, once all is drawn. One that has no room, as something lies under it, is left out and
/// its rule goes on.
pub fn hang(buf: &mut Buffer) {
    each_hook(buf, |buf, x, y, word| {
        let w = 2 * WORDS[word].half;
        let area = buf.area;
        let free = x + w <= area.right()
            && y + 1 < area.bottom()
            && (0..w).all(|i| buf[(x + i, y + 1)].symbol() == " " && (i == 0 || buf[(x + i, y)].symbol() == " "));
        if !free {
            return unhook(buf, x, y, w);
        }
        let Word { hindi, half, .. } = WORDS[word];
        let Some(width) = NonZeroU16::new(w) else { return };
        buf[(x, y)].set_symbol(&format!("\x1b]66;s=2:w={half}:n=3:d=4:h=2;{hindi}\x07"));
        buf[(x, y)].set_diff_option(CellDiffOption::ForcedWidth(width));
        for (i, j) in (0..w).flat_map(|i| [(i, 0), (i, 1)]).skip(1) {
            buf[(x + i, y + j)].set_diff_option(CellDiffOption::Skip);
        }
    });
}

fn unhook(buf: &mut Buffer, x: u16, y: u16, w: u16) {
    let line = buf[(x.saturating_sub(2), y)].style();
    for x in x.saturating_sub(1)..(x + w).min(buf.area.right()) {
        buf[(x, y)].set_symbol("─").set_style(line);
    }
}

fn each_hook(buf: &mut Buffer, mut what: impl FnMut(&mut Buffer, u16, u16, usize)) {
    for y in buf.area.top()..buf.area.bottom() {
        for x in buf.area.left()..buf.area.right() {
            let Some(c) = buf[(x, y)].symbol().chars().next() else { continue };
            let word = (c as u32).wrapping_sub(HOOK) as usize;
            if word < WORDS.len() {
                what(buf, x, y, word);
            }
        }
    }
}

/// The page behind a sheet: all of it there and none of it loud, its words off their hooks, the keys gone as the sheet
/// has its own.
pub fn veil(buf: &mut Buffer) {
    each_hook(buf, |buf, x, y, word| unhook(buf, x, y, 2 * WORDS[word].half));
    let quiet = if few() { Style::new().add_modifier(Modifier::DIM) } else { edge() };
    let area = buf.area;
    for (x, y) in area.positions().map(|p| (p.x, p.y)) {
        let cell = &mut buf[(x, y)];
        cell.modifier = Modifier::empty();
        cell.set_style(quiet);
        if y + 1 == area.bottom() {
            cell.set_symbol(" ");
        } else if y > area.top() {
            cell.set_bg(page().bg.unwrap_or(Color::Reset));
        }
    }
}

/// The keys that work now, the ones that matter most first: as many as there is room for, and `?` always.
pub fn keys(keys: &[(&str, &str)], width: usize) -> Line<'static> {
    let of = |(key, what): &(&str, &str)| key.width() + what.width() + 4;
    let Some((last, first)) = keys.split_last() else { return Line::default() };
    let mut room = width.saturating_sub(of(last));
    let mut spans = vec![Span::raw(" ")];
    let fits = first.iter().take_while(|k| {
        let fits = of(k) <= room;
        room = room.saturating_sub(of(k));
        fits
    });
    for (key, what) in fits.chain([last]) {
        spans.extend([Span::styled(key.to_string(), strong()), Span::styled(format!(" {what}   "), dim())]);
    }
    // The last needs no room after it.
    if let Some(l) = spans.last_mut() {
        l.content = format!("{} ", l.content.trim_end()).into();
    }
    Line::from(spans)
}

/// `text` cut to `width` columns.
pub fn cut(text: &str, width: usize) -> String {
    use unicode_width::UnicodeWidthChar;
    if text.width() <= width {
        return text.to_string();
    }
    let mut used = 0;
    let fits = |c: &char| {
        used += c.width().unwrap_or(0);
        used < width
    };
    text.chars().take_while(fits).chain(['…']).collect()
}

/// The end of a path in `width` columns: what tells it from another.
pub fn path_end(path: &str, width: usize) -> String {
    use unicode_width::UnicodeWidthChar;
    if path.width() <= width {
        return path.to_string();
    }
    let mut used = 1;
    let fits = |c: &char| {
        used += c.width().unwrap_or(0);
        used <= width
    };
    let end: Vec<char> = path.chars().rev().take_while(fits).collect();
    ['…'].into_iter().chain(end.into_iter().rev()).collect()
}

/// Two ends of a line, the first cut to leave room for the second.
pub fn ends(left: Vec<Span<'static>>, right: Vec<Span<'static>>, width: usize) -> Line<'static> {
    let of = |s: &[Span]| s.iter().map(|s| s.width()).sum::<usize>();
    let room = width.saturating_sub(of(&right) + 2);
    let mut out: Vec<Span<'static>> = Vec::new();
    let mut used = 0;
    for s in left {
        // Two letters and three dots say nothing.
        if used >= room || (used > 0 && room - used < 8 && s.width() > room - used) {
            break;
        }
        let s = Span::styled(cut(&s.content, room - used), s.style);
        used += s.width();
        out.push(s);
    }
    out.push(Span::raw(" ".repeat(width.saturating_sub(used + of(&right)))));
    out.extend(right);
    Line::from(out)
}

/// A machine's three strokes, as on its seal on the phone and the hub's page: its name's alone, so they are the same
/// everywhere.
pub fn strokes(name: &str) -> String {
    use sha2::Digest;
    const SIGNS: [&str; 7] = ["≡", "⋈", "Ⅲ", "∧", "◇", "φ", "∩"];
    let mut out: Vec<&str> = Vec::new();
    for b in sha2::Sha256::digest(name.as_bytes()).iter().skip(2) {
        let sign = SIGNS[*b as usize % SIGNS.len()];
        if !out.contains(&sign) {
            out.push(sign);
        }
        if out.len() == 3 {
            break;
        }
    }
    out.concat()
}

/// A bar of `width` cells, `pct` of it full.
pub fn bar(pct: f64, width: usize) -> Vec<Span<'static>> {
    let full = ((pct / 100.0) * width as f64).round().clamp(0.0, width as f64) as usize;
    let ink = if pct >= 90.0 { bad() } else { works() };
    vec![Span::styled("━".repeat(full), ink), Span::styled("─".repeat(width - full), rule())]
}

/// The window under everything: the theme's ground, and its strips over the first and the last row.
pub fn ground(buf: &mut Buffer, head: Rect, foot: Rect) {
    if !look().painted {
        return;
    }
    let area = buf.area;
    buf.set_style(area, page());
    buf.set_style(head, strip());
    buf.set_style(foot, strip());
}

#[cfg(test)]
mod tests {
    use super::super::ask::Told;
    use super::*;

    fn look_of(theme: Option<&str>, depth: Depth, ground: Option<Rgb>) -> Look {
        Look::of(theme, true, depth, Told { ground, hindi: true }).unwrap()
    }

    #[test]
    fn the_terminal_s_ground_is_left_alone_until_a_theme_is_asked_for() {
        set(look_of(None, Depth::Full, Some((0x10, 0x10, 0x18))));
        assert_eq!((page(), strip()), (Style::new(), Style::new()));
        assert_eq!(asks().fg, Some(DUSK.attention.rgb));
        assert!(matches!(chosen().bg, Some(Color::Rgb(r, ..)) if r > 0x10 && r < 0x30));
        set(look_of(None, Depth::Full, Some((0xff, 0xff, 0xff))));
        assert_eq!(asks().fg, Some(DAY.attention.rgb), "day's inks on a light ground");
        set(look_of(Some("lac"), Depth::Full, Some((0xff, 0xff, 0xff))));
        assert_eq!(page().bg, Some(super::super::tokens::LAC.ground.rgb));
        assert!(Look::of(Some("teal"), true, Depth::Full, Told::default()).is_err());
    }

    #[test]
    fn with_fewer_colours_nothing_is_lost_and_nothing_is_black_on_black() {
        assert_eq!(nearest((0xff, 0, 0)), 196);
        assert_eq!(nearest((0x12, 0x10, 0x10)), 233);
        assert_eq!(nearest((0xe9, 0xe2, 0xd2)), 254);
        set(look_of(Some("dusk"), Depth::Many, None));
        assert!(matches!(page().bg, Some(Color::Indexed(233))));
        for d in [Depth::Sixteen, Depth::None] {
            set(look_of(None, d, None));
            assert_eq!(dim(), Style::new().add_modifier(Modifier::DIM));
            assert_eq!(chosen(), Style::new(), "its mark says it");
        }
        assert_eq!(asks(), Style::new().add_modifier(Modifier::BOLD));
        assert_eq!(bad(), asks());
    }

    #[test]
    fn the_colours_are_what_the_environment_says() {
        let of = |vars: &'static [(&str, &str)]| {
            depth(move |n| vars.iter().find(|(k, _)| *k == n).map(|(_, v)| v.to_string()))
        };
        assert_eq!(of(&[("TERM", "xterm-256color"), ("COLORTERM", "truecolor")]), Depth::Full);
        assert_eq!(of(&[("TERM", "tmux-256color")]), Depth::Many);
        assert_eq!(of(&[("TERM", "xterm")]), Depth::Sixteen);
        assert_eq!(of(&[("TERM", "xterm-kitty"), ("COLORTERM", "truecolor"), ("NO_COLOR", "1")]), Depth::None);
        assert_eq!(of(&[("TERM", "xterm-kitty"), ("NO_COLOR", "")]), Depth::Many, "an empty one is none");
    }

    #[test]
    fn the_mark_is_in_dots_where_they_can_be_shown() {
        let of = |vars: &'static [(&str, &str)]| {
            dots(move |n| vars.iter().find(|(k, _)| *k == n).map(|(_, v)| v.to_string()))
        };
        assert!(of(&[("TERM", "xterm-kitty"), ("LANG", "en_GB.UTF-8")]) && of(&[("TERM", "tmux-256color")]));
        assert!(!of(&[("TERM", "xterm"), ("LANG", "en_GB.UTF-8"), ("LC_ALL", "C")]), "the first that is said counts");
        assert!(!of(&[("TERM", "linux"), ("LANG", "C.utf8")]) && !of(&[("TERM", "vt220")]));
        assert_eq!(mark_of_ours(), "⢎⡱");
        LOOK.set(Look { dots: false, ..look() });
        assert_eq!(mark_of_ours(), "⊕");
    }

    #[test]
    fn a_word_hangs_from_its_heading_where_there_is_room_and_is_left_out_where_there_is_none() {
        set(look_of(Some("dusk"), Depth::Full, None));
        let mut buf = Buffer::empty(Rect::new(0, 0, 40, 3));
        let line = heading(NEEDS_YOU, None, Span::raw("2"), asks(), asks_rule(), 40);
        assert_eq!(line.width(), 40);
        buf.set_line(0, 0, &line, 40);
        let bare = buf.clone();
        hang(&mut buf);
        assert_eq!(buf[(3, 0)].symbol(), "\x1b]66;s=2:w=4:n=3:d=4:h=2;आज्ञा\x07");
        assert_eq!(buf[(3, 1)].diff_option, CellDiffOption::Skip);
        assert_eq!(buf[(12, 0)].symbol(), "n");
        let mut full = bare.clone();
        full.set_string(4, 1, "x", Style::new());
        hang(&mut full);
        assert_eq!((full[(3, 0)].symbol(), full[(8, 0)].symbol()), ("─", "─"));
        set(look_of(None, Depth::Full, None));
        LOOK.set(Look { hindi: false, ..look() });
        let plain = heading(NEEDS_YOU, None, Span::raw(""), asks(), asks_rule(), 20);
        assert_eq!(plain.spans.iter().map(|s| s.content.as_ref()).collect::<String>(), "── needs you ───────");
    }

    #[test]
    fn the_keys_that_matter_most_stay_when_there_is_little_room() {
        let all = [("⏎", "open"), ("a", "allow"), ("n", "new"), ("?", "keys")];
        let said = |w| keys(&all, w).spans.iter().map(|s| s.content.as_ref()).collect::<String>();
        assert_eq!(said(80).trim(), "⏎ open   a allow   n new   ? keys");
        assert_eq!(said(20).trim(), "⏎ open   ? keys");
        assert_eq!(said(5).trim(), "? keys");
    }

    #[test]
    fn a_machine_s_strokes_are_its_seal_s() {
        // `from_name` in design/tools/seals.py: heron 1 2 3, laptop 6 0 4.
        assert_eq!((strokes("heron"), strokes("laptop")), ("⋈Ⅲ∧".to_string(), "∩≡◇".to_string()));
    }
}
