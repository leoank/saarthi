//! What each answer that the relay passes on takes of its account (ADR-0111): its tokens, read out of a copy as it
//! passes, and whose the points of the account's windows are.

use std::collections::HashMap;
use std::io::Write;

use flate2::write::MultiGzDecoder;
use saarthi_proto::prices::{self, Tokens};
use serde_json::Value;

/// A window's end is said to the second and not always the same: one this much later is another window's.
const ANOTHER_S: i64 = 600;

/// What an answer has said of itself so far.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Usage {
    pub model: String,
    /// Input, output, read from the cache, written to it, and the part of that kept for an hour.
    pub tokens: Tokens,
}

impl Usage {
    /// What did not come from the cache.
    pub fn fresh(&self) -> u64 {
        self.tokens[0] + self.tokens[1] + self.tokens[3]
    }

    pub fn worth(&self) -> f64 {
        prices::cost(&self.model, self.tokens, prices::long(self.tokens))
    }

    /// Takes in a `usage` object. A later one has the count so far, and may leave out what it said before.
    fn take(&mut self, usage: &Value) {
        let hour = &usage["cache_creation"]["ephemeral_1h_input_tokens"];
        let said = [
            &usage["input_tokens"],
            &usage["output_tokens"],
            &usage["cache_read_input_tokens"],
            &usage["cache_creation_input_tokens"],
            hour,
        ];
        for (is, said) in self.tokens.iter_mut().zip(said) {
            if let Some(n) = said.as_u64() {
                *is = n;
            }
        }
    }

    /// The same of OpenAI's completions, whose input has what was read from the cache in it, and which say nothing of what was
    /// written to it.
    fn take_completions(&mut self, usage: &Value) {
        let (input, output) = (usage["prompt_tokens"].as_u64(), usage["completion_tokens"].as_u64());
        let cached = usage["prompt_tokens_details"]["cached_tokens"].as_u64().unwrap_or_default();
        self.tokens = [input.unwrap_or_default().saturating_sub(cached), output.unwrap_or_default(), cached, 0, 0];
    }
}

/// Reads an answer's usage as its bytes pass, in pieces cut anywhere: from a copy, with its compression undone, which
/// the answer keeps on its way. No word of it is kept.
#[derive(Debug, Default)]
pub struct Reader {
    /// It came compressed.
    packed: Option<MultiGzDecoder<Vec<u8>>>,
    /// It is packed in a way that cannot be undone here.
    strange: bool,
    /// It comes as events, and not as one object.
    events: bool,
    /// What came of the line, or of the object, that is not whole yet.
    part: Vec<u8>,
    pub usage: Option<Usage>,
    /// It said how much it was at its end.
    pub whole: bool,
    /// The letters that were written since the last count.
    letters: u64,
    /// Of OpenAI's completions since the last count: the bytes that were written, and in how many pieces.
    bytes: u64,
    pieces: u64,
    /// It said a count.
    pub told: bool,
}

/// An object longer than this is not held to be read.
const MOST: usize = 32 << 20;

impl Reader {
    /// By an answer's `content-type` and `content-encoding`.
    pub fn new(kind: &str, encoding: &str) -> Self {
        let (plain, gzip) = (matches!(encoding, "" | "identity"), encoding == "gzip");
        Self {
            events: kind.starts_with("text/event-stream"),
            packed: gzip.then(|| MultiGzDecoder::new(Vec::new())),
            strange: !plain && !gzip,
            ..Default::default()
        }
    }

    /// Takes the next piece; whether the usage is known better than before.
    pub fn take(&mut self, piece: &[u8]) -> bool {
        if self.strange {
            self.bytes += piece.len() as u64;
            return false;
        }
        let Some(packed) = &mut self.packed else { return self.read(piece) };
        // What the API writes at once can be read at once: it flushes each of its events.
        self.strange = packed.write_all(piece).and_then(|()| packed.flush()).is_err();
        let plain = std::mem::take(packed.get_mut());
        self.read(&plain)
    }

    fn read(&mut self, piece: &[u8]) -> bool {
        if !self.events {
            if self.part.len() + piece.len() <= MOST {
                self.part.extend_from_slice(piece);
            }
            return false;
        }
        let mut news = false;
        let mut rest = piece;
        while let Some(end) = rest.iter().position(|b| *b == b'\n') {
            let (line, after) = (&rest[..end], &rest[end + 1..]);
            rest = after;
            if self.part.is_empty() {
                news |= self.line(line);
            } else {
                self.part.extend_from_slice(line);
                let line = std::mem::take(&mut self.part);
                news |= self.line(&line);
            }
        }
        self.part.extend_from_slice(rest);
        news
    }

    fn line(&mut self, line: &[u8]) -> bool {
        let Some(data) = line.strip_prefix(b"data:") else { return false };
        let Ok(v) = serde_json::from_slice::<Value>(data) else { return false };
        if v["choices"].is_array() {
            return self.completions(&v);
        }
        match v["type"].as_str() {
            Some("message_start") => {
                let mut usage = Usage { model: text(&v["message"]["model"]), ..Default::default() };
                usage.take(&v["message"]["usage"]);
                (self.usage, self.told) = (Some(usage), true);
                true
            }
            Some("message_delta") => {
                let Some(usage) = &mut self.usage else { return false };
                usage.take(&v["usage"]);
                (self.whole, self.letters) = (true, 0);
                true
            }
            Some("content_block_delta") => {
                let of = |k: &str| v["delta"][k].as_str().map_or(0, |t| t.chars().count() as u64);
                self.letters += of("text") + of("thinking") + of("partial_json");
                false
            }
            _ => false,
        }
    }

    /// A piece as OpenAI's completions have it. The last one says the use and has no more of the answer; some servers say it
    /// with each, so far.
    fn completions(&mut self, v: &Value) -> bool {
        fn written(v: &Value) -> u64 {
            match v {
                Value::String(s) => s.len() as u64,
                Value::Array(all) => all.iter().map(written).sum(),
                Value::Object(all) => all.values().map(written).sum(),
                _ => 0,
            }
        }
        // So that one that is broken off is known by what came.
        let usage = self.usage.get_or_insert_with(|| Usage { model: text(&v["model"]), ..Default::default() });
        let choices = v["choices"].as_array().map(Vec::as_slice).unwrap_or_default();
        for c in choices {
            self.bytes += written(&c["delta"]);
            self.pieces += 1;
        }
        if !v["usage"]["prompt_tokens"].is_u64() {
            return false;
        }
        usage.take_completions(&v["usage"]);
        (self.told, self.whole, self.bytes, self.pieces) = (true, choices.is_empty(), 0, 0);
        true
    }

    /// The tokens of what was written in OpenAI's shape and not counted, by the higher of two readings: one is seldom less than
    /// three bytes, and each piece has one at least.
    pub fn uncounted(&self) -> u64 {
        self.bytes.div_ceil(3).max(self.pieces)
    }

    /// No more comes. One that was broken off has written a token for about every four letters that came.
    pub fn end(&mut self) -> Option<&Usage> {
        if !self.events {
            let part = std::mem::take(&mut self.part);
            let v: Value = serde_json::from_slice(&part).unwrap_or_default();
            if !v["usage"].is_object() {
                self.bytes += part.len() as u64;
            } else {
                let mut usage = Usage { model: text(&v["model"]), ..Default::default() };
                match v["choices"].is_array() {
                    true => usage.take_completions(&v["usage"]),
                    false => usage.take(&v["usage"]),
                }
                (self.usage, self.whole, self.told) = (Some(usage), true, true);
            }
        }
        if let Some(usage) = &mut self.usage {
            usage.tokens[1] += std::mem::take(&mut self.letters).div_ceil(4) + self.bytes.div_ceil(3).max(self.pieces);
            (self.bytes, self.pieces) = (0, 0);
        }
        self.usage.as_ref()
    }
}

fn text(v: &Value) -> String {
    v.as_str().unwrap_or_default().to_string()
}

/// One of an account's windows, and whose its points are. Each rise of what it says goes to the sessions whose answers
/// ended since the last one, by their worth; one with none beside it was used elsewhere.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Window {
    /// When it ends, in seconds; none before it said so.
    pub resets_s: Option<i64>,
    pub pct: f64,
    /// By session.
    pub points: HashMap<String, f64>,
    pub elsewhere: f64,
    /// What ended since the last rise, by session: its worth, and when the last of it did.
    since: HashMap<String, (f64, i64)>,
    /// When it was last heard to be so much; and when it was taken to have fallen.
    pub heard_ms: i64,
    fell_ms: i64,
    /// An answer to a request that was sent since then said less: how much, and when.
    less: Option<(f64, i64)>,
}

/// What a reading of a window was taken for.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Heard {
    /// It is so much.
    Is,
    /// It is less than it was: the provider gave some of it back.
    Fell,
    /// It is not what the window is now, or not known to be: an answer that was overtaken, or the first to say less.
    No,
}

impl Window {
    /// An answer's headers say so much of the window that ends then; `length_s` is how long one lasts. Its request was sent
    /// at `sent_ms`, and it is heard at `at_ms`.
    ///
    /// Less than before is mostly an answer that was overtaken: of two at once one may tell of less. When the request was sent
    /// after more had been heard it cannot be that. Still one such answer is not believed alone, as nobody knows that all of
    /// the provider's machines say the same; the next one that was sent after it, and says less too, is.
    pub fn says(&mut self, pct: f64, resets_s: Option<i64>, length_s: i64, sent_ms: i64, at_ms: i64) -> Heard {
        if let (Some(now), Some(before)) = (resets_s, self.resets_s) {
            if now < before - ANOTHER_S {
                return Heard::No;
            }
            if now > before + ANOTHER_S {
                let began_ms = (now - length_s) * 1000;
                self.since.retain(|_, (_, at)| *at >= began_ms);
                (self.pct, self.elsewhere, self.less, self.fell_ms) = (0.0, 0.0, None, 0);
                self.points.clear();
            }
        }
        // It may still tell of what was before the fall.
        if sent_ms < self.fell_ms {
            return Heard::No;
        }
        if pct < self.pct {
            if sent_ms <= self.heard_ms {
                return Heard::No;
            }
            return match self.less {
                Some((less, when)) if sent_ms > when => {
                    self.falls_to(pct.max(less), at_ms);
                    self.resets_s = resets_s.or(self.resets_s);
                    Heard::Fell
                }
                Some(_) => Heard::No,
                None => {
                    self.less = Some((pct, at_ms));
                    Heard::No
                }
            };
        }
        (self.heard_ms, self.less) = (at_ms, None);
        self.resets_s = resets_s.or(self.resets_s);
        let rise = pct - self.pct;
        if rise <= 0.0 {
            return Heard::Is;
        }
        self.pct = pct;
        let all: f64 = self.since.values().map(|(worth, _)| worth).sum();
        if all <= 0.0 {
            self.elsewhere += rise;
            return Heard::Is;
        }
        for (session, (worth, _)) in self.since.drain() {
            *self.points.entry(session).or_default() += rise * worth / all;
        }
        Heard::Is
    }

    /// The provider gave back what is between: to everybody by what they had of it, as it does not say to whom.
    pub fn falls_to(&mut self, pct: f64, at_ms: i64) {
        let part = if self.pct > 0.0 { pct / self.pct } else { 0.0 };
        self.points.values_mut().for_each(|p| *p *= part);
        self.points.retain(|_, p| *p > 0.0);
        self.elsewhere *= part;
        (self.pct, self.heard_ms, self.fell_ms, self.less) = (pct, at_ms, at_ms, None);
    }

    pub fn ended(&mut self, session: &str, worth: f64, at_ms: i64) {
        let since = self.since.entry(session.into()).or_default();
        *since = (since.0 + worth, at_ms);
    }

    /// Whether it is over by then, and what it said counts no more.
    pub fn is_over(&self, now_ms: i64) -> bool {
        self.resets_s.is_some_and(|s| s * 1000 <= now_ms)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const WEEK: i64 = 7 * 24 * 3600;

    fn stream() -> String {
        let events = [
            r#"{"type":"message_start","message":{"id":"m","model":"claude-opus-5-6","usage":{"input_tokens":3,"cache_creation_input_tokens":1000,"cache_read_input_tokens":50000,"cache_creation":{"ephemeral_5m_input_tokens":400,"ephemeral_1h_input_tokens":600},"output_tokens":1}}}"#,
            r#"{"type":"content_block_delta","index":0,"delta":{"type":"text_delta","text":"twelve words"}}"#,
            r#"{"type":"ping"}"#,
            r#"{"type":"content_block_delta","index":0,"delta":{"type":"thinking_delta","thinking":"नमस्ते data: \n {"}}"#,
            r#"{"type":"message_delta","delta":{"stop_reason":"end_turn"},"usage":{"output_tokens":210}}"#,
            r#"{"type":"message_stop"}"#,
        ];
        events.iter().map(|e| format!("event: x\r\ndata: {e}\r\n\r\n")).collect()
    }

    #[test]
    fn an_answers_usage_is_read_wherever_its_pieces_are_cut() {
        let all = stream();
        for size in 1..=all.len() {
            let mut r = Reader::new("text/event-stream; charset=utf-8", "");
            let news = all.as_bytes().chunks(size).filter(|c| r.take(c)).count();
            assert!((1..=2).contains(&news) && r.whole, "in pieces of {size}");
            let usage = r.end().unwrap();
            assert_eq!((usage.model.as_str(), usage.tokens), ("claude-opus-5-6", [3, 210, 50000, 1000, 600]));
            assert_eq!(usage.fresh(), 1213);
        }
    }

    #[test]
    fn a_server_of_ones_own_says_its_use_at_the_end_and_its_input_has_the_cache_in_it() {
        let piece = |delta: &str| {
            format!(
                r#"data: {{"model":"m","choices":[{{"index":0,"delta":{delta}}}],"usage":null}}

"#
            )
        };
        let said = [
            piece(r#"{"role":"assistant","content":""}"#),
            piece(r#"{"reasoning":"twelve words"}"#),
            piece(r#"{"tool_calls":[{"function":{"arguments":"{\"a\":1}!"}}]}"#),
        ];
        let end = r#"data: {"model":"m","choices":[],"usage":{"prompt_tokens":130,"completion_tokens":7,"prompt_tokens_details":{"cached_tokens":30}}}"#;
        let all = format!("{}{end}\n\ndata: [DONE]\n\n", said.concat());
        for size in 1..=all.len() {
            let mut r = Reader::new("text/event-stream", "");
            all.as_bytes().chunks(size).for_each(|c| _ = r.take(c));
            assert!(r.whole);
            assert_eq!((r.end().unwrap().tokens, r.end().unwrap().worth()), ([100, 7, 30, 0, 0], 0.0));
        }
        // One that is cut has what was written alone: 9, 12 and 8 bytes. Of pieces that are nearly empty each is a token.
        let mut r = Reader::new("text/event-stream", "");
        r.take(said.concat().as_bytes());
        assert_eq!((r.whole, r.told, r.end().unwrap().tokens), (false, false, [0, 10, 0, 0, 0]));
        let mut r = Reader::new("text/event-stream", "");
        r.take(piece(r#"{"content":"a"}"#).repeat(20).as_bytes());
        assert_eq!(r.end().unwrap().tokens, [0, 20, 0, 0, 0]);
        // One that says its use with each piece is not over with the first, and what comes after its last word counts too.
        let so_far = |n: u64| {
            format!(
                "data: {{\"model\":\"m\",\"choices\":[{{\"delta\":{{\"content\":\"abcdef\"}}}}],\"usage\":{{\"prompt_tokens\":9,\"completion_tokens\":{n}}}}}\n\n"
            )
        };
        let mut r = Reader::new("text/event-stream", "");
        r.take(so_far(1).as_bytes());
        assert!(r.told && !r.whole);
        r.take((so_far(50) + &piece(r#"{"content":"abcdef"}"#)).as_bytes());
        assert_eq!(r.end().unwrap().tokens, [9, 52, 0, 0, 0]);
        // As one object that does not say it, and in a way that is not known here.
        for encoding in ["", "br"] {
            let mut r = Reader::new("application/json", encoding);
            r.take(&[b'x'; 30]);
            assert_eq!(r.end(), None);
            assert_eq!(r.uncounted(), 10, "{encoding}");
        }
        // Whole, as one object.
        let mut r = Reader::new("application/json", "");
        r.take(br#"{"model":"m","choices":[{}],"usage":{"prompt_tokens":3,"completion_tokens":4}}"#);
        assert_eq!(r.end().unwrap().tokens, [3, 4, 0, 0, 0]);
    }

    /// As the API sends it: each event is flushed, so that it can be read before the next one comes.
    #[test]
    fn a_compressed_answer_is_read_as_soon_as_it_comes() {
        use flate2::{Compression, write::GzEncoder};
        let mut packer = GzEncoder::new(Vec::new(), Compression::default());
        let pieces: Vec<Vec<u8>> = stream()
            .split_inclusive("\r\n\r\n")
            .map(|event| {
                packer.write_all(event.as_bytes()).and_then(|()| packer.flush()).unwrap();
                std::mem::take(packer.get_mut())
            })
            .collect();
        let end = packer.finish().unwrap();
        let mut r = Reader::new("text/event-stream", "gzip");
        let news: Vec<bool> = pieces.iter().map(|p| r.take(p)).collect();
        assert_eq!(news, [true, false, false, false, true, false]);
        assert!(!r.take(&end));
        assert_eq!(r.end().unwrap().tokens, [3, 210, 50000, 1000, 600]);
        let whole = [pieces.concat(), end].concat();
        for size in 1..60 {
            let mut r = Reader::new("text/event-stream", "gzip");
            for piece in whole.chunks(size) {
                r.take(piece);
            }
            assert_eq!(r.end().unwrap().tokens, [3, 210, 50000, 1000, 600], "in pieces of {size}");
        }
        for encoding in ["br", "gzip"] {
            let mut r = Reader::new("text/event-stream", encoding);
            r.take(b"not what it says it is");
            assert_eq!(r.end(), None);
        }
    }

    #[test]
    fn one_that_is_broken_off_counts_what_it_wrote() {
        let all = stream();
        let cut = all.find("message_delta").unwrap();
        let mut r = Reader::new("text/event-stream", "");
        r.take(&all.as_bytes()[..cut]);
        assert!(!r.whole);
        // Twelve letters and sixteen, which are seven tokens, beside the one of its beginning.
        assert_eq!(r.end().unwrap().tokens, [3, 8, 50000, 1000, 600]);
    }

    #[test]
    fn an_answer_in_one_object_is_read_too_and_what_is_none_says_nothing() {
        let mut r = Reader::new("application/json", "identity");
        for piece in br#"{"model":"claude-haiku-5-5","usage":{"input_tokens":7,"output_tokens":2}}"#.chunks(5) {
            assert!(!r.take(piece));
        }
        assert_eq!(r.end().unwrap().tokens, [7, 2, 0, 0, 0]);
        for (kind, body) in
            [("application/json", r#"{"type":"error"}"#), ("text/event-stream", "data: {\n\n"), ("", "\u{1f}")]
        {
            let mut r = Reader::new(kind, "");
            r.take(body.as_bytes());
            assert_eq!(r.end(), None);
        }
    }

    #[test]
    fn a_rise_goes_to_those_who_were_at_it_by_what_it_was_worth() {
        let mut w = Window::default();
        w.says(40.0, Some(WEEK), WEEK, 0, 1);
        assert_eq!(w.elsewhere, 40.0, "what was used before the hub counted is nobody's");
        w.ended("a", 3.0, 1);
        w.ended("b", 1.0, 2);
        w.says(40.0, Some(WEEK), WEEK, 0, 1);
        assert!(w.points.is_empty(), "no rise yet, and nothing is forgotten");
        w.says(44.0, Some(WEEK - 1), WEEK, 0, 1);
        assert_eq!((w.points["a"], w.points["b"]), (3.0, 1.0));
        w.says(43.0, Some(WEEK), WEEK, 0, 1);
        w.says(46.0, Some(WEEK), WEEK, 0, 1);
        assert_eq!(
            (w.pct, w.elsewhere),
            (46.0, 42.0),
            "an answer that is late says less, and nobody of ours was at it"
        );
    }

    #[test]
    fn a_window_that_begins_anew_takes_with_it_only_what_ended_in_it() {
        let mut w = Window::default();
        w.says(10.0, Some(WEEK), WEEK, 0, 1);
        w.ended("old", 5.0, WEEK * 1000 - 1);
        w.ended("new", 5.0, WEEK * 1000 + 1);
        assert!(w.is_over(WEEK * 1000) && !w.is_over(WEEK * 1000 - 1));
        w.says(2.0, Some(2 * WEEK), WEEK, 0, 1);
        assert_eq!((w.points.get("old"), w.points.get("new"), w.elsewhere), (None, Some(&2.0), 0.0));
        w.says(50.0, Some(WEEK), WEEK, 0, 1);
        assert_eq!(w.pct, 2.0, "the old one's last word is no news of this one");
    }

    /// A window of which `a` has 30 points, `b` 10 and nobody of ours 20, heard at 100.
    fn sixty() -> Window {
        let mut w = Window::default();
        w.says(20.0, Some(WEEK), WEEK, 0, 1);
        w.ended("a", 3.0, 2);
        w.ended("b", 1.0, 3);
        assert_eq!(w.says(60.0, Some(WEEK), WEEK, 50, 100), Heard::Is);
        w
    }

    #[test]
    fn an_answer_that_was_overtaken_lowers_nothing() {
        let mut w = sixty();
        let was = w.clone();
        // Sent before the sixty were heard, however many of them, however little they say.
        for (sent, at) in [(60, 101), (99, 102), (100, 103)] {
            assert_eq!(w.says(5.0, Some(WEEK), WEEK, sent, at), Heard::No);
            assert_eq!(w, was);
        }
        // One that was sent after is not believed alone, nor two that were under way at once, nor one after which more is heard.
        assert_eq!(w.says(5.0, Some(WEEK), WEEK, 110, 120), Heard::No);
        assert_eq!(w.says(5.0, Some(WEEK), WEEK, 111, 121), Heard::No);
        assert_eq!(w.says(60.0, Some(WEEK), WEEK, 112, 122), Heard::Is);
        assert_eq!(w.says(5.0, Some(WEEK), WEEK, 130, 140), Heard::No);
        assert_eq!((w.pct, w.points["a"]), (60.0, 30.0));
    }

    #[test]
    fn what_the_provider_gave_back_is_given_back_to_everybody() {
        let mut w = sixty();
        assert_eq!(w.says(14.0, Some(WEEK), WEEK, 110, 120), Heard::No);
        assert_eq!(w.says(15.0, Some(WEEK), WEEK, 121, 130), Heard::Fell);
        assert_eq!((w.pct, w.points["a"], w.points["b"], w.elsewhere), (15.0, 7.5, 2.5, 5.0));
        // One of before the fall is late, and is no rise; what is asked for after it is one.
        assert_eq!(w.says(60.0, Some(WEEK), WEEK, 115, 140), Heard::No);
        w.ended("b", 1.0, 141);
        assert_eq!(w.says(16.0, Some(WEEK), WEEK, 142, 150), Heard::Is);
        assert_eq!((w.pct, w.points["b"]), (16.0, 3.5));
        // And all of it.
        assert_eq!(w.says(0.0, Some(WEEK), WEEK, 151, 160), Heard::No);
        assert_eq!(w.says(0.0, Some(WEEK), WEEK, 161, 170), Heard::Fell);
        assert_eq!((w.pct, w.points.len(), w.elsewhere), (0.0, 0, 0.0));
    }

    /// Whatever comes in whatever order, every point is somebody's or elsewhere's, and none is less than nothing.
    #[test]
    fn the_points_add_up_to_what_the_window_says() {
        let mut dice = 0x9e37_79b9_7f4a_7c15u64;
        let mut roll = |n: u64| {
            dice ^= dice << 13;
            dice ^= dice >> 7;
            dice ^= dice << 17;
            (dice >> 20) % n
        };
        for _ in 0..500 {
            let (mut w, mut resets, mut pct) = (Window::default(), WEEK, 0u64);
            for at in 0..200 {
                match roll(12) {
                    0 => (resets, pct) = (resets + WEEK, roll(3)),
                    1..=5 => {
                        pct = (pct + roll(3)).min(100);
                        // Now and then one that is late, by a little or by a window.
                        let late = [0, 0, 0, 1, WEEK][roll(5) as usize];
                        let (sent, at) = (at * 10 - roll(30) as i64, at * 10);
                        w.says(pct.saturating_sub(roll(2)) as f64, Some(resets - late), WEEK, sent, at);
                    }
                    6 => pct = roll(pct + 1),
                    _ => w.ended(&format!("s{}", roll(5)), roll(100) as f64 / 10.0, at),
                }
                let all: f64 = w.points.values().sum::<f64>() + w.elsewhere;
                assert!((all - w.pct).abs() < 1e-6, "{all} of {}", w.pct);
                assert!(w.points.values().all(|p| *p >= 0.0));
            }
        }
    }
}
