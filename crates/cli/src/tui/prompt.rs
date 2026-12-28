//! Where one types, and what one has to know of the session there: how it stands, what it goes with and where it runs, in
//! one place at the left (the owner's answer D of 2026-12-28), or in rows under the words where the window is small (C).

use ratatui::style::Style;
use ratatui::text::{Line, Span};
use saarthi_core::format::dollars;
use unicode_width::UnicodeWidthStr;

use super::session::wrap_in;
use super::theme as t;

/// How it is drawn, as the person chose it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Way {
    /// The block where the window has the room for all of it, else the rows.
    #[default]
    BySize,
    Block,
    Rows,
}

/// From this window on the block has seven facts and the words a line of a book beside them. In a lower or a narrower one it
/// has no more than the rows say in one line. One border, of the window alone: nothing that a session does moves it.
const GOOD: (u16, u16) = (100, 30);
/// The smallest window in which the block can be asked for.
const LEAST: (u16, u16) = (80, 24);

impl Way {
    fn fits((width, height): (u16, u16), least: (u16, u16)) -> bool {
        width >= least.0 && height >= least.1
    }

    /// Whether it is the block that is drawn in a window of this size.
    pub fn is_block(self, size: (u16, u16)) -> bool {
        match self {
            Self::BySize => Self::fits(size, GOOD),
            Self::Block => Self::fits(size, LEAST),
            Self::Rows => false,
        }
    }

    /// The next of the three: first the one that is not seen now, then the other, then by the size again.
    pub fn next(self, size: (u16, u16)) -> Self {
        let (own, other) = match Self::BySize.is_block(size) {
            true => (Self::Block, Self::Rows),
            false => (Self::Rows, Self::Block),
        };
        match self {
            Self::BySize => other,
            way if way == other => own,
            _ => Self::BySize,
        }
    }

    pub fn says(self) -> &'static str {
        match self {
            Self::BySize => "the prompt is drawn by the window's size",
            Self::Block => "the prompt has its session beside it, where the window has room",
            Self::Rows => "the prompt has its session under it",
        }
    }

    /// As it is kept in a file.
    pub fn word(self) -> &'static str {
        match self {
            Self::BySize => "size",
            Self::Block => "block",
            Self::Rows => "rows",
        }
    }

    pub fn of(word: &str) -> Self {
        [Self::Block, Self::Rows].into_iter().find(|w| w.word() == word.trim()).unwrap_or_default()
    }
}

type Spans = Vec<Span<'static>>;

/// What is known of the session where one types.
#[derive(Default)]
pub struct Known {
    /// Something of it needs the person: the line and the word are in that colour.
    pub asks: bool,
    /// How it stands and for how long.
    pub now: Spans,
    /// What it does, or what is the matter with it: one of them, the most telling.
    pub detail: Option<(String, Style)>,
    /// Its mode's sign and word; none for a harness that has no modes, and empty for one that did not say it yet.
    pub mode: Option<(String, String)>,
    /// Its mode, and its model, can be changed from here.
    pub modes: bool,
    pub models: bool,
    /// How full its context is, in percent.
    pub context: Option<u64>,
    /// What it replies with, and with how much thinking.
    pub model: Option<(String, String)>,
    pub machine: String,
    pub folder: String,
    pub account: Option<(String, Style)>,
    pub cost: f64,
}

/// The effort as steps, of the five that Claude Code has; any other by its word alone.
fn stairs(effort: &str) -> Spans {
    if effort.is_empty() {
        return Vec::new();
    }
    let mut out = vec![Span::raw(" ")];
    let at = ["low", "medium", "high", "xhigh", "max"].iter().position(|e| *e == effort);
    if let Some(at) = at.filter(|_| t::dots_shown()) {
        let step = |(i, sign)| Span::styled(sign, if i <= at { t::soft() } else { t::rule() });
        out.extend(["▁", "▂", "▄", "▆", "█"].into_iter().enumerate().map(step));
        out.push(Span::raw(" "));
    }
    out.push(Span::styled(effort.to_string(), t::soft()));
    out
}

fn wide(spans: &[Span]) -> usize {
    spans.iter().map(|s| s.width()).sum()
}

/// No wider than that: the last that has room is cut.
fn fit(spans: Spans, room: usize) -> Spans {
    let mut left = room;
    let mut out = Vec::new();
    for s in spans.into_iter().take_while(|_| room > 0) {
        if left == 0 {
            break;
        }
        let s = Span::styled(t::cut(&s.content, left), s.style);
        left = left.saturating_sub(s.width());
        out.push(s);
    }
    out
}

impl Known {
    fn mode(&self) -> Option<Spans> {
        let (sign, said) = self.mode.as_ref()?;
        Some(match said.is_empty() {
            true => vec![Span::styled("no mode yet", t::dim())],
            false => vec![Span::styled(format!("{sign} {said}"), t::works())],
        })
    }

    fn context(&self) -> Spans {
        let Some(full) = self.context else { return vec![Span::styled("no context yet", t::dim())] };
        let (ink, word) = if full >= 80 { (t::asks(), t::asks()) } else { (t::soft(), t::dim()) };
        [vec![Span::styled(format!("{full}% "), ink)], t::bar(full as f64, 8), vec![Span::styled(" context", word)]]
            .concat()
    }

    /// Where a long name has no room beside the effort, that is told by its word alone.
    fn model(&self, room: usize) -> Spans {
        let Some((label, effort)) = &self.model else { return vec![Span::styled("no model yet", t::dim())] };
        let name = |name: String| Span::styled(name, t::soft());
        let whole = [vec![name(label.clone())], stairs(effort)].concat();
        if effort.is_empty() || whole.iter().map(Span::width).sum::<usize>() <= room {
            return whole;
        }
        let left = room.saturating_sub(effort.width() + 1);
        vec![name(t::cut(label, left)), Span::styled(format!(" {effort}"), t::soft())]
    }

    /// The folder with its branch. Where that has no room it is the folder's own name, and as much of the branch as there is.
    fn folder(&self, room: usize) -> String {
        if self.folder.width() <= room {
            return self.folder.clone();
        }
        let path = self.folder.split(':').next().unwrap_or_default().trim_end_matches('/').len();
        let name = self.folder[..path].rfind('/').map_or(0, |at| at + 1);
        t::cut(&format!("…/{}", &self.folder[name..]), room)
    }

    fn cost(&self) -> Option<Spans> {
        (self.cost > 0.0).then(|| vec![Span::styled(dollars(self.cost), t::dim())])
    }

    fn account(&self) -> Option<Spans> {
        self.account.as_ref().map(|(said, ink)| vec![Span::styled(said.clone(), *ink)])
    }

    /// A fact a line, each always at its own: the second is empty when there is nothing to say of the first, but for a window
    /// that has no line to spare.
    fn lines(&self, room: usize, low: bool) -> Vec<Spans> {
        let detail = self.detail.as_ref().map(|(said, ink)| vec![Span::styled(said.clone(), *ink)]);
        let mut out = vec![self.now.clone()];
        out.extend(if low { detail } else { Some(detail.unwrap_or_default()) });
        out.extend(self.mode());
        out.push(self.context());
        out.push(self.model(room));
        out.push(vec![Span::styled(self.machine.clone(), t::soft())]);
        out.extend((!self.folder.is_empty()).then(|| vec![Span::styled(self.folder(room), t::soft())]));
        out.extend(self.account());
        out.extend(self.cost());
        out.into_iter().map(|l| fit(l, room)).collect()
    }

    /// The same as short rows, no wider than `room` and no more than `rows`: what it does has the first for itself.
    fn rows(&self, room: usize, rows: usize, keys: bool) -> Vec<Spans> {
        const GAP: usize = 4;
        let key = |spans: Spans, key: &str| match keys {
            true => [spans, vec![Span::styled(format!(" {key}"), t::dim())]].concat(),
            false => spans,
        };
        let mut first = self.now.clone();
        if let Some((said, ink)) = &self.detail {
            first.push(Span::raw(if rows > 1 { "  " } else { "    " }));
            first.push(Span::styled(said.clone(), *ink));
        }
        let mut place = self.machine.clone();
        if !self.folder.is_empty() {
            place = format!("{place}  {}", self.folder(room.saturating_sub(place.width() + 2)));
        }
        let mut rest: Vec<Spans> = Vec::new();
        rest.extend(self.mode().map(|m| if self.modes { key(m, "shift+tab") } else { m }));
        rest.push(self.context());
        rest.push(if self.models { key(self.model(room), "ctrl-o") } else { self.model(room) });
        rest.push(vec![Span::styled(place, t::soft())]);
        rest.extend(self.account());
        rest.extend(self.cost());
        let mut out = vec![fit(first, room)];
        for (k, fact) in rest.into_iter().enumerate() {
            let used = out.last().map_or(0, |l| wide(l));
            if used + GAP + wide(&fact) <= room && !(k == 0 && rows > 1) {
                let last = out.last_mut().expect("the first");
                last.push(Span::raw(" ".repeat(GAP)));
                last.extend(fact);
            } else if out.len() < rows {
                out.push(fit(fact, room));
            } else {
                // What comes after it matters less, so nothing shorter takes its place.
                break;
            }
        }
        out
    }
}

impl Known {
    /// In a sheet that has a prompt in it: how the session stands, and what else two rows have room for. Of one that is not open
    /// what its conversation alone says is not known, and is not said to be missing.
    pub fn in_a_sheet(&self, width: usize) -> Vec<Line<'static>> {
        let mut of = self.rows(width.saturating_sub(2), 2, false);
        if self.model.is_none() && self.context.is_none() {
            let place = format!("{}  {}", self.machine, self.folder(width.saturating_sub(self.machine.width() + 4)));
            let mode = self.mode().filter(|_| self.mode.as_ref().is_some_and(|m| !m.1.is_empty()));
            let mut second = mode.map(|m| [m, vec![Span::raw("    ")]].concat()).unwrap_or_default();
            second.push(Span::styled(place, t::soft()));
            of.truncate(1);
            of.push(fit(second, width.saturating_sub(2)));
        }
        let indent = |l: Spans| Line::from([vec![Span::raw("  ")], l].concat());
        of.into_iter().map(indent).collect()
    }
}

/// How much air there is for: none in a low window, more in a high one.
fn air(height: usize) -> usize {
    match height {
        0..30 => 0,
        30..50 => 1,
        _ => 2,
    }
}

/// How wide the block is.
fn side(width: usize) -> usize {
    if width < 100 { 27 } else { 32 }
}

/// How long a line of what is typed is at most, as in a book.
const LINE: usize = 110;

/// A window, and how it is drawn there.
#[derive(Clone, Copy)]
pub struct Window {
    pub width: usize,
    pub height: usize,
    pub block: bool,
    /// How many lines there are for all of it.
    pub room: usize,
}

impl Window {
    /// How wide the words can be.
    pub fn words(&self) -> usize {
        match self.block {
            true => self.width.saturating_sub(side(self.width) + 4),
            false => self.width.saturating_sub(2),
        }
        .max(8)
    }

    /// How many lines there are for the words, with the heading and the least of the facts beside or under them.
    pub fn lines(&self) -> usize {
        self.room.saturating_sub(if self.block { 2 } else { 3 }).max(1)
    }

    /// The prompt: the words with what is known of their session, and under both what one can do about it.
    pub fn draw(
        &self,
        word: usize,
        words: Vec<Line<'static>>,
        notes: Vec<Line<'static>>,
        known: &Known,
    ) -> Vec<Line<'static>> {
        let (ink, line) = if known.asks { (t::asks(), t::asks_rule()) } else { (t::soft(), t::edge()) };
        // The air goes first, as soon as the words want the room.
        let most = air(self.height);
        let spent = |air: usize| 2 + words.len() + notes.len() + 2 * air + if self.block { 0 } else { 1 + air };
        let air = (0..=most).rev().find(|a| spent(*a) <= self.room).unwrap_or(0);
        let mut out = vec![Line::from(""); air.min(1)];
        out.push(t::heading(word, None, Span::raw(""), ink, line, self.width));
        // The Hindi hangs into the row under it.
        let under = usize::from(t::hangs() || air > 0);
        out.extend(match self.block {
            true => self.block(words, notes, known, air, under),
            false => self.rows(words, notes, known, air, under),
        });
        out.extend(vec![Line::from(""); air.min(1)]);
        out.truncate(self.room);
        out
    }

    fn block(
        &self,
        mut words: Vec<Line<'static>>,
        notes: Vec<Line<'static>>,
        known: &Known,
        air: usize,
        under: usize,
    ) -> Vec<Line<'static>> {
        let side = side(self.width);
        if !notes.is_empty() {
            words.extend((air > 0).then(|| Line::from("")));
            words.extend(notes);
        }
        let mut facts = known.lines(side - 2, air == 0);
        facts.truncate([3, 7, 9][air].max(words.len()));
        let rows = facts.len().max(words.len());
        let (mut facts, mut words) = (facts.into_iter(), words.into_iter());
        let mut row = || {
            let mut l = vec![Span::raw(" ")];
            l.extend(facts.next().unwrap_or_default());
            l.push(Span::raw(" ".repeat(side.saturating_sub(wide(&l)))));
            l.push(Span::styled("│", t::rule()));
            l.push(Span::raw(" "));
            // A line of a choice has a ground of its own.
            let words = words.next().unwrap_or_default();
            l.extend(words.spans.into_iter().map(|s| Span::styled(s.content, words.style.patch(s.style))));
            Line::from(l)
        };
        let mut out = vec![Line::from(""); under];
        out.extend((0..rows).map(|_| row()));
        out
    }

    fn rows(
        &self,
        words: Vec<Line<'static>>,
        notes: Vec<Line<'static>>,
        known: &Known,
        air: usize,
        under: usize,
    ) -> Vec<Line<'static>> {
        let blank = |n: usize| vec![Line::from(""); n];
        let mut out = blank(under + air.saturating_sub(1));
        let indent = |mut l: Line<'static>, by: &'static str| {
            l.spans.insert(0, Span::raw(by));
            l
        };
        out.extend(words.into_iter().map(|l| indent(l, " ")));
        out.extend(blank(air.min(1)));
        // Short rows, as one looks down and not along them.
        let room = if air == 0 { 100 } else { 78 }.min(self.width.saturating_sub(4));
        let facts = known.rows(room, [1, 3, 4][air], self.width >= 100 && air > 0);
        out.extend(facts.into_iter().map(|l| indent(Line::from(l), "   ")));
        out.extend(notes.into_iter().map(|l| indent(l, "   ")));
        out
    }
}

/// What is typed, in lines no longer than a book's, the last `most` of them; over those how many there are above. With nothing
/// typed the `hint`.
pub fn typed(text: &str, hint: &str, width: usize, most: usize) -> Vec<Line<'static>> {
    let lead = Span::styled(format!("{} ", t::PROMPT), t::place());
    if text.is_empty() {
        let hint = Span::styled(t::cut(hint, width.saturating_sub(3)), t::dim());
        return vec![Line::from(vec![lead, t::cursor(), hint])];
    }
    let pieces = [(text.to_string(), t::text()), (t::CURSOR.to_string(), t::place())];
    let lines = wrap_in(&pieces, width.min(LINE), lead, Span::raw("  "));
    let most = most.max(1);
    if lines.len() <= most {
        return lines;
    }
    let over = lines.len() + 1 - most.max(2);
    let above =
        Line::from(Span::styled(format!("  … {over} line{} above", if over == 1 { "" } else { "s" }), t::dim()));
    let last = lines.into_iter().skip(over);
    if most == 1 { last.collect() } else { std::iter::once(above).chain(last).collect() }
}

/// How many lines what is typed may take of a window: a third of it.
pub fn typed_most(height: usize) -> usize {
    (height / 3).clamp(3, 14)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text(lines: &[Line]) -> Vec<String> {
        lines.iter().map(|l| l.spans.iter().map(|s| s.content.as_ref()).collect::<String>().trim_end().into()).collect()
    }

    fn known() -> Known {
        Known {
            now: vec![Span::raw("▹ ready"), Span::raw(" for 12 min")],
            mode: Some(("▸▸".into(), "accept edits".into())),
            context: Some(31),
            model: Some(("Opus 5.6".into(), "high".into())),
            machine: "⋈Ⅲ∧ heron".into(),
            folder: "~/work/a/very/long/way/down/to/parcel:retry-queue".into(),
            account: Some(("account work".into(), Style::new())),
            cost: 1.84,
            ..Default::default()
        }
    }

    fn window(width: usize, height: usize, block: bool) -> Window {
        Window { width, height, block, room: height - 6 }
    }

    #[test]
    fn the_block_is_there_from_one_size_on_and_nothing_else_moves_it() {
        for (size, is) in [((99, 60), false), ((100, 29), false), ((100, 30), true), ((240, 60), true)] {
            assert_eq!(Way::BySize.is_block(size), is, "{size:?}");
            assert!(!Way::Rows.is_block(size) && Way::Block.is_block(size));
        }
        assert!(!Way::Block.is_block((79, 60)) && !Way::Block.is_block((200, 23)), "it falls to the rows");
        // Dragged across the border and back it changes once each way.
        let across = (90..110).chain((90..110).rev()).map(|w| Way::BySize.is_block((w, 40)));
        let all: Vec<bool> = across.collect();
        assert_eq!(all.windows(2).filter(|w| w[0] != w[1]).count(), 2);
    }

    #[test]
    fn a_key_goes_through_the_three_and_the_first_press_is_seen() {
        for (size, first, second) in [((120, 40), Way::Rows, Way::Block), ((90, 30), Way::Block, Way::Rows)] {
            assert_ne!(Way::BySize.next(size).is_block(size), Way::BySize.is_block(size));
            assert_eq!(Way::BySize.next(size), first);
            assert_eq!(first.next(size), second);
            assert_eq!(second.next(size), Way::BySize);
        }
        for way in [Way::BySize, Way::Block, Way::Rows] {
            assert_eq!(Way::of(&format!("{}\n", way.word())), way);
        }
        assert_eq!(Way::of("what an older one wrote"), Way::BySize);
    }

    #[test]
    fn each_fact_has_its_line_whatever_the_session_does() {
        let words = || vec![Line::from("❯ go on")];
        let at = |k: &Known, what: &str| {
            let lines = text(&window(120, 40, true).draw(t::YOUR_PROMPT, words(), Vec::new(), k));
            lines.iter().position(|l| l.contains(what)).unwrap_or_else(|| panic!("no {what} in {lines:#?}"))
        };
        let (ready, mut works) = (known(), known());
        works.detail = Some(("$ cargo test".into(), Style::new()));
        let mut fresh = Known { context: None, model: None, ..known() };
        fresh.mode = Some(Default::default());
        for (what, then) in [("accept edits", "no mode yet"), ("31%", "no context yet"), ("Opus 5.6", "no model yet")] {
            assert_eq!(at(&ready, what), at(&works, what));
            assert_eq!(at(&ready, what), at(&fresh, then));
        }
        assert_eq!((at(&ready, "heron"), at(&ready, "❯ go on")), (at(&works, "heron"), at(&ready, "ready")));
        // One without modes never has the line.
        let none = Known { mode: None, ..known() };
        assert_eq!(at(&none, "31%") + 1, at(&ready, "31%"));
    }

    #[test]
    fn what_matters_least_goes_first_and_the_words_never_do() {
        let words = |n: usize| (0..n).map(|k| Line::from(format!("line {k}"))).collect::<Vec<_>>();
        let draw = |w: Window, n: usize| text(&w.draw(t::YOUR_PROMPT, words(n), Vec::new(), &known()));
        let has = |lines: &[String], what: &str| lines.iter().any(|l| l.contains(what));
        let high = draw(window(200, 60, true), 1);
        assert!(has(&high, "account work") && has(&high, "$1.84"), "{high:#?}");
        let usual = draw(window(200, 40, true), 1);
        assert!(has(&usual, "parcel:retry-queue") && !has(&usual, "account"), "{usual:#?}");
        let low = draw(window(200, 24, true), 1);
        assert!(has(&low, "31%") && !has(&low, "Opus"), "{low:#?}");
        assert!(has(&draw(window(200, 40, true), 9), "$1.84"), "beside many words there is room for all");
        for block in [true, false] {
            for (w, h) in [(80, 24), (100, 30), (120, 40), (240, 60)] {
                let window = window(w, h, block);
                for n in [1, 5, window.lines()] {
                    let lines = draw(window, n);
                    assert!(lines.len() <= window.room, "{w}x{h} {block} {n}");
                    assert!(has(&lines, &format!("line {}", n - 1)) && has(&lines, "ready"), "{w}x{h} {n}: {lines:#?}");
                    assert!(lines.iter().all(|l| l.width() <= w), "{lines:#?}");
                }
            }
        }
    }

    #[test]
    fn a_long_folder_keeps_its_name() {
        let of = |folder: &str, room| Known { folder: folder.into(), ..Default::default() }.folder(room);
        let long = "~/work/clients/harbour/monorepo/parcel:feature/retry-the-queue";
        assert_eq!(of(long, 30), "…/parcel:feature/retry-the-qu…");
        assert_eq!(of(long, 12), "…/parcel:fe…");
        assert_eq!((of("~/work/parcel", 30), of("/a/b/", 4)), ("~/work/parcel".into(), "…/b/".into()));
    }

    #[test]
    fn a_long_paste_says_how_much_of_it_is_above() {
        let paste: Vec<String> = (1..=200).map(|n| format!("line {n}")).collect();
        let lines = text(&typed(&paste.join("\n"), "", 200, 13));
        assert_eq!((lines.len(), lines[0].as_str(), lines[12].as_str()), (13, "  … 188 lines above", "  line 200█"));
        let long = typed(&"word ".repeat(100), "", 240, 13);
        assert!(long.iter().all(|l| l.width() <= LINE));
        assert_eq!(text(&typed("", "what next?", 40, 5)), ["❯ █what next?"]);
        assert_eq!(text(&typed("a\nb", "", 40, 1)), ["  b█"]);
    }
}
