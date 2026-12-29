//! Where a session's turns start and end, from what each source knows of it ([`Mark`],
//! [[EXP-20261224-j0e9jr]], [[EXP-20261224-k2gsd2]]). One machine for every harness: a source that is
//! sure says [`Mark::End`], one that outruns the last of a turn says [`Mark::Soon`], and which line or
//! hook is which is the harness's to say. It has no clock: the caller gives the time, and asks at
//! [`Turns::due`] again.
//!
//! What it holds to: a turn ends once, after every item of its own thread. A guess that turns out
//! too early is said again, under the same id, when the sure word comes.

use std::collections::HashSet;

use crate::fact::{Body, Ended, Mark, Reason, Status, Turn};

/// How long the sure word is waited for: it came within 125 ms where there was one.
const WAIT_MS: i64 = 2_000;
/// How long a harness's own word that it is idle must hold, with nothing else said, before it is said
/// again: only that second word ends a turn, as the first may be from just before the turn began. Give it
/// at every look and not only when it changes, as a turn can be taken back between two.
const IDLE_MS: i64 = 1_500;

/// What the name begins with of a turn that its harness gave none, as a hook of an older one.
const UNNAMED: &str = "at-";

#[derive(Debug, Default)]
pub struct Turns {
    /// Since when the harness's stream says each turn's end, for a session the node drives. What was
    /// written before then is an earlier run's, whose ends only its lines can say.
    driven_from: Option<i64>,
    open: Option<Open>,
    soon: Option<Soon>,
    /// A Stop after which it went on, or may have: another word, or the harness idle, makes it the end.
    held: Option<Soon>,
    /// The error of a request that failed, until the turn goes on.
    failed: Option<String>,
    /// A prompt taken when the open turn was as good as over: the next turn's.
    next: Option<Open>,
    /// The last turn, when it was ended by a guess.
    guessed: Option<Turn>,
    /// The turns that ended. A hook may be heard of after the lines it outran, and begins none of them again.
    over: HashSet<String>,
    /// The session is being killed, which is what ends any turn from then on, one not yet heard of too.
    killed: bool,
}

#[derive(Debug, Default, Clone)]
struct Open {
    id: String,
    /// The record its prompt follows, once its own record was read.
    after: Option<String>,
    reply: String,
    finished: bool,
    /// When it last went on.
    at: i64,
}

#[derive(Debug)]
struct Soon {
    reason: Reason,
    reply: Option<String>,
    until: i64,
    /// Only the harness's own word that it is idle, which its next word takes back.
    idle: bool,
}

impl Turns {
    pub fn new(driven_from: Option<i64>) -> Self {
        Self { driven_from, ..Default::default() }
    }

    /// The node drives the session from `now` on.
    pub fn drive(&mut self, now: i64) {
        (self.driven_from, self.killed) = (Some(now), false);
    }

    /// The person goes on with the session at a terminal, whatever ended it before.
    pub fn at_a_terminal(&mut self) {
        (self.driven_from, self.killed) = (None, false);
    }

    /// When to ask again if nothing else comes.
    pub fn due(&self) -> Option<i64> {
        self.soon.as_ref().filter(|s| !s.idle).map(|s| s.until)
    }

    /// The time passed.
    pub fn tick(&mut self, now: i64) -> Vec<Turn> {
        let mut out = Vec::new();
        if let Some(s) = self.soon.take_if(|s| !s.idle && s.until <= now) {
            self.end(s.reason, s.reply, None, now, true, &mut out);
        }
        out
    }

    /// Takes what a record says, written at `at`. It ends no turn of a session the node drives: the stream
    /// says that end as well, and twice said it would end the next one.
    pub fn read(&mut self, mark: &Mark, at: i64, now: i64) -> Vec<Turn> {
        if self.driven(at) && matches!(mark, Mark::End { .. }) {
            return self.tick(now);
        }
        self.see(&Body::Mark(mark.clone()), at, now)
    }

    fn driven(&self, at: i64) -> bool {
        self.driven_from.is_some_and(|from| at >= from)
    }

    /// Takes a fact; those that say nothing of a turn give nothing. `at` is when it was said.
    pub fn see(&mut self, fact: &Body, at: i64, now: i64) -> Vec<Turn> {
        let mut out = self.tick(now);
        let driven = self.driven(at);
        match fact {
            Body::Status(Status::Idle) if self.held.is_some() => {
                let stop = self.held.take().expect("just seen");
                self.end(stop.reason, stop.reply, None, now, true, &mut out);
            }
            Body::Status(Status::Idle) if !driven && self.open.is_some() => match &self.soon {
                None => {
                    self.soon =
                        Some(Soon { reason: Reason::Interrupted, reply: None, until: now + IDLE_MS, idle: true });
                }
                Some(s) if s.idle && s.until <= now => {
                    // Without its hooks, its lines may have said how it went.
                    let finished = self.open.as_ref().is_some_and(|o| o.finished);
                    let (reason, reply) = match self.failed.take() {
                        Some(error) => (Reason::Error, Some(error)),
                        None if finished => (Reason::Done, None),
                        None => (Reason::Interrupted, None),
                    };
                    self.end(reason, reply, None, now, true, &mut out);
                }
                Some(_) => {}
            },
            Body::Status(Status::Busy | Status::Waiting) => {
                self.soon.take_if(|s| s.idle);
                // Its Stop hook runs, or has sent it on.
                if let Some(stop) = self.soon.take_if(|s| s.reason == Reason::Done) {
                    self.held = Some(stop);
                }
            }
            Body::Mark(mark) => self.mark(mark, at, now, driven, &mut out),
            _ => {}
        }
        out
    }

    fn mark(&mut self, mark: &Mark, at: i64, now: i64, driven: bool, out: &mut Vec<Turn>) {
        // An earlier run's last turn, which no stream will end.
        if let Some(open) = self.open.as_ref().filter(|o| driven && self.driven_from.is_some_and(|from| o.at < from)) {
            let (reason, at) = (if open.finished { Reason::Done } else { Reason::Ended }, open.at);
            self.end(reason, None, None, at, false, out);
        }
        self.killed |= matches!(mark, Mark::Soon { reason: Reason::Killed, .. });
        match mark {
            Mark::Asked { id } if self.over.contains(id) => {}
            Mark::Asked { id } => match &self.open {
                None => self.start(Open { id: id.clone(), ..Default::default() }, at, out),
                // The turn's end was said and its last lines are on their way.
                Some(_) if self.soon.as_ref().is_some_and(|s| !s.idle) => {
                    self.next = Some(Open { id: id.clone(), ..Default::default() });
                }
                Some(_) => {}
            },
            Mark::Prompt { id, after } => {
                let new = Open { id: id.clone(), after: Some(after.clone()), ..Default::default() };
                match &mut self.open {
                    None if self.guessed.as_ref().is_some_and(|t| t.id == *id) => {}
                    None => self.start(new, at, out),
                    Some(open) if open.after.is_none() => {
                        open.after = new.after;
                        // It keeps the name that it was told of by.
                        if open.id.starts_with(UNNAMED) {
                            self.over.insert(new.id);
                        }
                    }
                    Some(open) if !after.is_empty() && open.after.as_ref() == Some(after) => {
                        self.end(Reason::Interrupted, None, None, at, false, out);
                        self.next = None;
                        self.start(new, at, out);
                    }
                    // The word that ends it is still in the stream.
                    Some(open) if open.finished && driven => self.next = Some(new),
                    Some(open) if open.finished => {
                        self.end(Reason::Done, None, None, at, false, out);
                        self.next = None;
                        self.start(new, at, out);
                    }
                    Some(_) => {}
                }
            }
            Mark::Answer { record, text, finished } => {
                self.failed = None;
                self.soon.take_if(|s| s.reason == Reason::Interrupted);
                // The line a Stop outran has its reply; any other says that there is more.
                let its = |s: &Soon| *finished && s.reply.as_ref().is_none_or(|r| r == text);
                if let Some(stop) = self.soon.take_if(|s| s.reason == Reason::Done && !its(s)) {
                    self.held = Some(stop);
                } else if let Some(stop) = self.held.take_if(|s| its(s)) {
                    self.soon = Some(Soon { until: now + WAIT_MS, ..stop });
                }
                if let Some(e) = self.guessed.as_mut().and_then(|t| t.ended.as_mut()).filter(|_| !text.is_empty()) {
                    e.reply.clone_from(text);
                }
                if self.open.is_none() && self.guessed.is_none() {
                    // It went on by itself: a hook's output or a command of the person's set it off.
                    self.start(Open { id: record.clone(), ..Default::default() }, at, out);
                }
                if let Some(open) = &mut self.open {
                    (open.finished, open.at) = (*finished, at);
                    if !text.is_empty() {
                        open.reply.clone_from(text);
                    }
                }
            }
            Mark::End { reason, reply, duration_ms } => {
                if self.open.is_some() {
                    self.end(*reason, reply.clone(), *duration_ms, at, false, out);
                } else if let Some(mut t) = self.guessed.take_if(|_| *reason == Reason::Done) {
                    if let Some(e) = &mut t.ended {
                        (e.reason, e.maybe_early, e.duration_ms) = (Reason::Done, false, *duration_ms);
                    }
                    out.push(t);
                }
            }
            Mark::Soon { reason, reply } if self.open.is_some() => match self.failed.take() {
                Some(error) if *reason == Reason::Error => self.end(*reason, Some(error), None, at, false, out),
                _ => {
                    self.held = None;
                    self.soon = Some(Soon { reason: *reason, reply: reply.clone(), until: now + WAIT_MS, idle: false });
                }
            },
            Mark::Soon { .. } => {}
            Mark::Failed { error } => {
                if self.soon.as_ref().is_some_and(|s| s.reason == Reason::Error) {
                    self.end(Reason::Error, Some(error.clone()), None, at, false, out);
                } else {
                    self.failed = Some(error.clone());
                }
            }
            // The stream of a session the node drives has said it.
            Mark::Did { id, reply } if !driven && self.open.is_none() && !self.over.contains(id) => {
                self.start(Open { id: id.clone(), ..Default::default() }, at, out);
                self.end(Reason::Done, Some(reply.clone()), None, at, false, out);
            }
            Mark::Did { .. } => {}
            Mark::Gone => {
                let finished = self.open.as_ref().is_some_and(|o| o.finished);
                let reason = match &self.soon {
                    Some(s) => s.reason,
                    None if finished => Reason::Done,
                    None => Reason::Ended,
                };
                self.next = None;
                self.end(reason, None, None, at, false, out);
            }
        }
    }

    fn start(&mut self, mut open: Open, at_ms: i64, out: &mut Vec<Turn>) {
        // Everybody calls it by one name, so whoever does not know it from its harness is told one here.
        if open.id.is_empty() {
            open.id = format!("{UNNAMED}{at_ms}");
        }
        out.push(Turn { id: open.id.clone(), at_ms, ended: None });
        (self.open, self.guessed) = (Some(Open { at: at_ms, ..open }), None);
    }

    fn end(
        &mut self,
        reason: Reason,
        reply: Option<String>,
        duration_ms: Option<u64>,
        at_ms: i64,
        guess: bool,
        out: &mut Vec<Turn>,
    ) {
        let Some(open) = self.open.take() else { return };
        let reason = if self.killed { Reason::Killed } else { reason };
        // What a Stop said of a turn that went on is not what that came to.
        let said = self.soon.take().and_then(|s| s.reply);
        self.held = None;
        self.failed = None;
        let reply = match reason {
            Reason::Done => reply.or(said).unwrap_or(open.reply),
            _ => reply.or(said).unwrap_or_default(),
        };
        self.over.insert(open.id.clone());
        let maybe_early = guess && reason == Reason::Done;
        let turn = Turn { id: open.id, at_ms, ended: Some(Ended { reason, reply, duration_ms, maybe_early }) };
        out.push(turn.clone());
        self.guessed = guess.then_some(turn);
        if let Some(next) = self.next.take() {
            self.start(next, at_ms, out);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn asked(id: &str) -> Body {
        Body::Mark(Mark::Asked { id: id.into() })
    }
    fn prompt(id: &str, after: &str) -> Body {
        Body::Mark(Mark::Prompt { id: id.into(), after: after.into() })
    }
    fn answer(text: &str, finished: bool) -> Body {
        Body::Mark(Mark::Answer { record: format!("r-{text}"), text: text.into(), finished })
    }
    fn end(ms: u64) -> Body {
        Body::Mark(Mark::End { reason: Reason::Done, reply: None, duration_ms: Some(ms) })
    }
    fn soon(reason: Reason, reply: &str) -> Body {
        Body::Mark(Mark::Soon { reason, reply: Some(reply.into()) })
    }

    /// The turns as `id` when one starts and `id reason reply` when one ends.
    fn said(turns: &mut Turns, facts: &[(i64, Body)]) -> Vec<String> {
        let mut out = Vec::new();
        for (t, f) in facts {
            out.extend(turns.see(f, *t, *t));
        }
        let show = |t: Turn| match t.ended {
            None => t.id,
            Some(e) => format!("{} {:?} {}{}", t.id, e.reason, e.reply, if e.maybe_early { " ?" } else { "" }),
        };
        out.into_iter().map(show).collect()
    }

    /// A whole turn's lines can be read before its hooks are heard of, when both wait for the same reader.
    #[test]
    fn hooks_heard_after_the_lines_of_their_turn_begin_none() {
        let mut t = Turns::default();
        let lines = [(1, prompt("a", "")), (2, answer("one", true)), (3, end(5))];
        assert_eq!(said(&mut t, &lines), ["a", "a Done one"]);
        let late = [(4, asked("a")), (4, soon(Reason::Done, "one")), (5, asked("b")), (6, prompt("b", "r-one"))];
        assert_eq!(said(&mut t, &late), ["b"]);
        assert_eq!(said(&mut t, &[(7, answer("two", true)), (8, end(5))]), ["b Done two"]);
    }

    #[test]
    fn a_command_that_was_no_turn_begins_and_ends_one_unless_one_runs() {
        let did = |id: &str| Body::Mark(Mark::Did { id: id.into(), reply: "Compacted".into() });
        let mut t = Turns::default();
        assert_eq!(said(&mut t, &[(1, did("a")), (2, did("a"))]), ["a", "a Done Compacted"]);
        assert_eq!(said(&mut t, &[(3, prompt("b", "")), (4, did("c")), (5, end(5))]), ["b", "b Done "]);
        t.drive(6);
        assert!(said(&mut t, &[(7, did("d"))]).is_empty(), "its stream says it");
    }

    /// One name for its beginning and its end, or whoever waits by the one would not know the other.
    #[test]
    fn a_turn_that_its_harness_does_not_name_has_one_name_all_the_same() {
        let mut t = Turns::default();
        let one = [(5, asked("")), (6, prompt("a", "")), (7, answer("one", true)), (8, end(5)), (9, asked("a"))];
        assert_eq!(said(&mut t, &one), ["at-5", "at-5 Done one"]);
        assert_eq!(
            said(&mut t, &[(20, asked("")), (21, answer("two", true)), (22, end(5))]),
            ["at-20", "at-20 Done two"]
        );
    }

    #[test]
    fn a_turn_at_a_terminal_ends_at_its_closing_line_and_not_at_the_hook() {
        let mut t = Turns::default();
        let got = said(
            &mut t,
            &[
                (0, asked("a")),
                (1, prompt("a", "")),
                (50, soon(Reason::Done, "ok")),
                // The next prompt goes before the last lines of this turn were read.
                (60, asked("b")),
                (150, answer("ok", true)),
                (150, end(50)),
                (151, prompt("b", "x")),
                (200, soon(Reason::Done, "yes")),
                // No closing line: said after two seconds, and again when it comes after all.
                (2300, Body::Mode("plan".into())),
                (2400, answer("yes", true)),
                (2401, end(9)),
            ],
        );
        assert_eq!(got, ["a", "a Done ok", "b", "b Done yes ?", "b Done yes"]);
    }

    /// A Stop hook can send the harness on: that Stop was no end, and the end has the last reply.
    #[test]
    fn a_turn_that_goes_on_after_its_stop_ends_with_the_last_reply() {
        let is = |s| Body::Status(s);
        let first = || {
            vec![(0, asked("a")), (1, prompt("a", "")), (50, soon(Reason::Done, "first")), (60, answer("first", true))]
        };
        let run = |more: Vec<(i64, Body)>| said(&mut Turns::default(), &[first(), more].concat());
        // Something else came after it in time.
        let got = run(vec![
            (1000, answer("", false)),
            (9000, soon(Reason::Done, "real")),
            (9100, answer("real", true)),
            (9101, end(9)),
        ]);
        assert_eq!(got, ["a", "a Done real"]);
        // It thinks for longer, which the registry tells.
        let got =
            run(vec![(1500, is(Status::Busy)), (3500, is(Status::Busy)), (7000, answer("real", true)), (7001, end(9))]);
        assert_eq!(got, ["a", "a Done real"]);
        // Nothing tells: it is said again, with what it came to.
        let got = run(vec![(3000, answer("", false)), (9000, answer("real", true)), (9001, end(9))]);
        assert_eq!(got, ["a", "a Done first ?", "a Done real"]);
        // Looked at while the hook ran, and no closing line: over once it is idle.
        let got = run(vec![(100, is(Status::Busy)), (2100, is(Status::Idle))]);
        assert_eq!(got, ["a", "a Done first ?"]);
        // The lines the Stop outran are no sign of more.
        let mut t = Turns::default();
        let late = [
            (0, asked("a")),
            (50, soon(Reason::Done, "ok")),
            (60, prompt("a", "")),
            (61, answer("", false)),
            (62, answer("ok", true)),
            (2100, Body::Mode("plan".into())),
        ];
        assert_eq!(said(&mut t, &late), ["a", "a Done ok ?"]);
    }

    #[test]
    fn a_prompt_taken_back_ends_by_the_registry_or_by_the_next_one_after_the_same_record() {
        let is = |s| Body::Status(s);
        let mut t = Turns::default();
        let got = said(
            &mut t,
            &[
                // The first may be a look from before the prompt.
                (0, asked("a")),
                (100, is(Status::Idle)),
                (2100, is(Status::Idle)),
                (2101, asked("b")),
                (2102, prompt("b", "x")),
                // Joined: typed while it worked, a line of its own under another id.
                (2150, asked("c")),
                (2160, answer("", false)),
                (2170, prompt("d", "y")),
                (2200, asked("e")),
                (2201, prompt("e", "x")),
                // Busy again takes the word back, and so does a dialog, however long it waits.
                (2300, is(Status::Idle)),
                (4300, is(Status::Busy)),
                (6300, is(Status::Idle)),
                (8300, is(Status::Waiting)),
                (90_000, is(Status::Waiting)),
                (92_000, answer("fine", true)),
                (92_001, end(1)),
            ],
        );
        assert_eq!(got, ["a", "a Interrupted ", "b", "b Interrupted ", "e", "e Done fine"]);
    }

    /// Where the node's hooks are not all registered: the lines say how it went, the registry that it is over.
    #[test]
    fn without_hooks_an_idle_harness_ends_a_turn_as_its_lines_went() {
        let idle = |t| (t, Body::Status(Status::Idle));
        let mut t = Turns::default();
        let got = said(
            &mut t,
            &[
                (0, prompt("a", "x")),
                (1, Body::Mark(Mark::Failed { error: "no such model".into() })),
                idle(100),
                idle(2100),
                (3000, prompt("b", "y")),
                (3001, answer("ok", true)),
                idle(3100),
                idle(5100),
            ],
        );
        assert_eq!(got, ["a", "a Error no such model", "b", "b Done ok ?"]);
    }

    #[test]
    fn a_kill_is_what_ended_it_whatever_is_said_after() {
        let mut t = Turns::new(Some(0));
        let cut = Mark::End { reason: Reason::Interrupted, reply: None, duration_ms: None };
        // Begun by a hook that did not say its id, it keeps the name it was told of by.
        let facts =
            [(1, asked("")), (2, prompt("a", "x")), (3, soon(Reason::Killed, "")), (4, Body::Mark(cut.clone()))];
        assert_eq!(said(&mut t, &facts), ["at-1", "at-1 Killed "]);
        // Sent before the turn was heard of.
        let mut t = Turns::new(Some(0));
        let facts = [(1, soon(Reason::Killed, "")), (2, prompt("a", "x")), (3, Body::Mark(cut.clone()))];
        assert_eq!(said(&mut t, &facts), ["a", "a Killed "]);
        // Started again, it is a session like any other.
        t.drive(4);
        assert_eq!(said(&mut t, &[(5, prompt("b", "y")), (6, Body::Mark(cut))]), ["b", "b Interrupted "]);
    }

    #[test]
    fn a_failed_request_ends_a_turn_only_once_the_harness_gave_up() {
        let failed = |e: &str| Body::Mark(Mark::Failed { error: e.into() });
        let mut t = Turns::default();
        let got = said(
            &mut t,
            &[
                (0, asked("a")),
                (1, failed("overloaded")),
                (2, answer("ok", true)),
                (3, end(3)),
                (4, asked("b")),
                (5, soon(Reason::Error, "")),
                (6, failed("no such model")),
                (7, asked("c")),
                // The other way round.
                (8, failed("no such model")),
                (9, soon(Reason::Error, "")),
            ],
        );
        assert_eq!(got, ["a", "a Done ok", "b", "b Error no such model", "c", "c Error no such model"]);
    }

    #[test]
    fn a_driven_session_s_next_prompt_waits_for_the_stream_and_its_history_does_not() {
        let mut t = Turns::new(Some(100));
        let got = said(
            &mut t,
            &[
                // An earlier run's lines, whose ends only they can say.
                (0, prompt("a", "")),
                (1, answer("one", true)),
                (2, prompt("b", "x")),
                (3, answer("two", true)),
                (100, asked("c")),
                (101, prompt("c", "y")),
                (102, answer("three", true)),
                // Read in one go with the line that the result is still to end.
                (103, prompt("d", "z")),
                (104, end(1)),
                (105, Body::Mark(Mark::Gone)),
            ],
        );
        assert_eq!(got, ["a", "a Done one", "b", "b Done two", "c", "c Done three", "d", "d Ended "]);
    }

    #[test]
    fn a_driven_turn_ends_by_the_stream_alone() {
        let cut = Mark::End { reason: Reason::Interrupted, reply: None, duration_ms: None };
        let mut t = Turns::new(Some(100));
        // An earlier run's are ended by their lines.
        assert_eq!(said(&mut t, &[(1, prompt("a", ""))]), ["a"]);
        assert_eq!(t.read(&cut, 2, 200).len(), 1);
        assert_eq!(said(&mut t, &[(101, prompt("b", "x"))]), ["b"]);
        assert!(t.read(&cut, 102, 200).is_empty(), "its line");
        assert_eq!(said(&mut t, &[(103, Body::Mark(cut))]), ["b Interrupted "]);
    }

    #[test]
    fn a_turn_the_agent_begins_itself_has_the_id_of_its_first_record() {
        let mut t = Turns::default();
        assert_eq!(said(&mut t, &[(0, answer("hm", false)), (1, end(1)), (2, end(1))]), ["r-hm", "r-hm Done hm"]);
    }
}
