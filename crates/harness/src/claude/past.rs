//! Where each turn began and ended in a session recorded before nodes said so, with the whole of it in
//! view ([[EXP-20261224-k2gsd2]]). [`crate::turns`] tells it as it happens and may wait for the next word;
//! here a Stop stands before the last lines of its turn, a turn stopped at the terminal or refused by the
//! API has no event at all, and no registry says what was idle.

use std::collections::{HashMap, HashSet};

use serde_json::Value;

use super::facts::{COMMANDS, MARKER, blocks, said};
use crate::fact::Reason;

/// An event of such a record.
#[derive(Clone, Copy)]
pub enum Past<'a> {
    Line(&'a Value),
    Hook(&'a Value),
    /// The node's own words.
    Interrupted,
    Killed,
}

/// A turn: it begins before the event `start` and, if it did, ends after `end`.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct PastTurn {
    pub id: String,
    pub start: usize,
    pub end: Option<usize>,
    /// The event that says it ended, whose time is the end's.
    pub by: usize,
    pub reason: Option<Reason>,
    /// The API's error, for one it refused.
    pub reply: String,
    pub duration_ms: Option<u64>,
    /// A hook asked for it, so it is a turn whatever its lines say.
    hooked: bool,
    /// It has a line of its own that asked for it.
    line: bool,
}

/// What an event means to the turns; most mean nothing.
#[derive(Clone, Debug)]
enum Mark {
    /// The hook of a prompt, by its id.
    Prompt(String),
    /// What ended a turn, with the reply a Stop carries and the prompt it names.
    End {
        reason: Reason,
        reply: String,
        prompt: String,
    },
    /// A main line that began a turn: typed, sent, or a background task's notice.
    Asked {
        prompt: String,
        own: bool,
        parent: String,
    },
    /// A main line of an answer, or of a tool's result.
    Answer {
        text: String,
        finished: bool,
    },
    Refused(String),
    Marker,
    HooksDone,
    Duration(u64),
}

/// Whether a line is of the session's own thread.
pub fn is_main(line: &Value) -> bool {
    line["isSidechain"] != true
}

fn mark(e: &Past) -> Option<Mark> {
    let end = |reason| Some(Mark::End { reason, reply: String::new(), prompt: String::new() });
    match e {
        Past::Interrupted => end(Reason::Interrupted),
        Past::Killed => end(Reason::Killed),
        Past::Hook(v) => {
            let text = |k: &str| v[k].as_str().unwrap_or_default().to_string();
            match v["hook_event_name"].as_str()? {
                "UserPromptSubmit" => Some(Mark::Prompt(text("prompt_id"))),
                "Stop" => Some(Mark::End {
                    reason: Reason::Done,
                    reply: text("last_assistant_message"),
                    prompt: text("prompt_id"),
                }),
                "StopFailure" => end(Reason::Error),
                "SessionEnd" => end(Reason::Ended),
                _ => None,
            }
        }
        Past::Line(v) if !is_main(v) => None,
        Past::Line(v) => {
            let (text, result) = (said(v), blocks(v).contains("tool_result"));
            match v["type"].as_str()? {
                "assistant" if v["isApiErrorMessage"] == true => Some(Mark::Refused(text)),
                "assistant" => {
                    let finished = matches!(v["message"]["stop_reason"].as_str(), Some("end_turn" | "stop_sequence"));
                    Some(Mark::Answer { text, finished })
                }
                "user" if text.starts_with(MARKER) || result && text.contains(MARKER) => Some(Mark::Marker),
                "user" if result => Some(Mark::Answer { text: String::new(), finished: false }),
                "user" if v["isCompactSummary"] == true => None,
                "user" if COMMANDS.iter().any(|t| text.starts_with(t)) && !text.starts_with("<bash-input") => None,
                "user" => Some(Mark::Asked {
                    prompt: v["promptId"].as_str().unwrap_or_default().into(),
                    own: v["isMeta"] != true && !text.starts_with("<bash-input"),
                    parent: v["parentUuid"].as_str().unwrap_or_default().into(),
                }),
                "system" => match v["subtype"].as_str()? {
                    "turn_duration" => Some(Mark::Duration(v["durationMs"].as_u64().unwrap_or(0))),
                    "stop_hook_summary" => Some(Mark::HooksDone),
                    _ => None,
                },
                _ => None,
            }
        }
    }
}

/// What the events of a session mean to its turns, taken one after the other, so that none of them has to be kept
/// for it: the lines of a long session are gigabytes once they are read.
#[derive(Default)]
pub struct Marks(Vec<(usize, Mark)>);

impl Marks {
    /// The session's event number `at`.
    pub fn add(&mut self, at: usize, event: Past) {
        self.0.extend(mark(&event).map(|m| (at, m)));
    }

    /// The turns of the session, in order, none beginning before the one before it ended. `ended` when the
    /// session is over.
    pub fn turns(self, ended: bool) -> Vec<PastTurn> {
        turns(self.0, ended)
    }
}

fn turns(marks: Vec<(usize, Mark)>, ended: bool) -> Vec<PastTurn> {
    let mut out = begun(&marks);
    // By their place in the record: a hook outruns the lines before it, so a turn begins at its own line.
    out.sort_by_key(|t| t.start);
    for k in 0..out.len() {
        let until = out.get(k + 1).map_or(usize::MAX, |n| n.start);
        let last = k + 1 == out.len();
        out[k].close(marks.iter().filter(|(i, _)| *i < until), last, ended);
    }
    // A line of its own that came to nothing was no turn.
    let by_itself: HashSet<usize> =
        marks.iter().filter_map(|(i, m)| matches!(m, Mark::Asked { own: false, .. }).then_some(*i)).collect();
    out.retain(|t| t.hooked || !by_itself.contains(&t.start) || t.end.is_some_and(|e| e != t.start));
    for k in 1..out.len() {
        let before = out[k - 1].end.unwrap_or(0);
        if out[k].start < before {
            out[k].start = before + 1;
            out[k].end = out[k].end.map(|e| e.max(before + 1));
        }
    }
    let mut ids = HashSet::new();
    for t in &mut out {
        if !ids.insert(t.id.clone()) {
            t.id = format!("{}+{}", t.id, t.start);
            ids.insert(t.id.clone());
        }
    }
    out
}

/// The turns by what asked for each, with the ends that events say.
fn begun(marks: &[(usize, Mark)]) -> Vec<PastTurn> {
    let hooked: HashSet<&str> =
        marks.iter().filter_map(|(_, m)| if let Mark::Prompt(p) = m { Some(p.as_str()) } else { None }).collect();
    let mut asked: HashMap<&str, usize> = HashMap::new();
    let mut parents: HashMap<usize, &str> = HashMap::new();
    for (i, m) in marks {
        if let Mark::Asked { prompt, parent, .. } = m {
            parents.insert(*i, parent);
            if !prompt.is_empty() {
                asked.entry(prompt).or_insert(*i);
            }
        }
    }
    // Whether the turn that began at one event was over when a prompt's line came at another. One typed
    // while it ran and given to claude as a line of its own, under a new id at times, joined it all the same;
    // two after the same line, and the first was taken back.
    let over = |start: usize, line: usize| {
        let same = parents.get(&start).is_some_and(|p| !p.is_empty() && parents.get(&line) == Some(p));
        let last = marks.iter().rfind(|(i, m)| {
            start < *i && *i < line && !matches!(m, Mark::Prompt(_) | Mark::Asked { .. } | Mark::HooksDone)
        });
        same || matches!(last, Some((_, Mark::Marker | Mark::Duration(_) | Mark::Refused(_))))
    };
    let mut out: Vec<PastTurn> = Vec::new();
    let mut open = false;
    let mut used: HashSet<usize> = HashSet::new();
    for (i, m) in marks {
        let running = if open { out.last().map(|t| t.start) } else { None };
        match m {
            Mark::Prompt(p) => {
                let line = asked.get(p.as_str()).copied().filter(|l| used.insert(*l));
                if running.is_some_and(|start| line.is_none_or(|l| !over(start, l))) {
                    // Typed while the turn ran, it joined it: no line of its own but an attachment.
                    continue;
                }
                let start = line.unwrap_or(*i);
                out.push(PastTurn { id: p.clone(), hooked: true, start, line: line.is_some(), ..Default::default() });
                open = true;
            }
            // A turn whose hook the node never had, as the session was read from its transcript later. A
            // line claude wrote to itself begins one too, when it is the first of its prompt.
            Mark::Asked { prompt, own, .. }
                if !hooked.contains(prompt.as_str())
                    && if prompt.is_empty() {
                        *own && hooked.is_empty()
                    } else {
                        asked.get(prompt.as_str()) == Some(i)
                    } =>
            {
                let fresh = used.insert(*i);
                if fresh && running.is_none_or(|start| over(start, *i)) {
                    let id = if prompt.is_empty() { format!("line-{i}") } else { prompt.clone() };
                    out.push(PastTurn { id, start: *i, line: true, ..Default::default() });
                    open = true;
                }
            }
            Mark::End { reason, reply, prompt } => {
                if !open {
                    if *reason != Reason::Done {
                        continue; // the session's end, or a kill, with nothing running
                    }
                    let line = asked.get(prompt.as_str()).copied().filter(|l| used.insert(*l));
                    let (id, start) = (format!("{prompt}+{i}"), line.unwrap_or(*i));
                    out.push(PastTurn { id, hooked: true, start, line: line.is_some(), ..Default::default() });
                }
                let t = out.last_mut().expect("open, or just begun");
                (t.reason, t.reply, t.by) = (Some(*reason), reply.clone(), *i);
                open = false;
            }
            _ => {}
        }
    }
    out
}

impl PastTurn {
    /// Finds the end in the turn's lines: where its last one is, and what ended it when no event says.
    fn close<'a>(&mut self, marks: impl Iterator<Item = &'a (usize, Mark)>, last: bool, ended: bool) {
        let mut closing: Option<(usize, Reason, String)> = None;
        let (mut answer, mut finished) = (None, false);
        let mut end = self.start;
        for (i, m) in marks.filter(|(i, _)| *i >= self.start) {
            match m {
                Mark::Answer { text, finished: f } => {
                    (answer, finished) = (Some(text.clone()), *f);
                    closing.take_if(|c| c.1 == Reason::Error); // the request was tried again
                }
                Mark::Refused(text) => closing = Some((*i, Reason::Error, text.clone())),
                Mark::Marker => closing = Some((*i, Reason::Interrupted, String::new())),
                Mark::Duration(ms) => {
                    self.duration_ms = Some(*ms);
                    closing.get_or_insert((*i, Reason::Done, answer.clone().unwrap_or_default()));
                }
                Mark::HooksDone => {}
                _ => continue,
            }
            end = *i;
        }
        match (self.reason, closing) {
            (Some(Reason::Error), Some((_, Reason::Error, text))) => self.reply = text,
            // No event ends it, or only the session's end: its lines may say more.
            (None | Some(Reason::Ended), closing) => {
                let silent = self.reason.is_none();
                let said = match closing {
                    Some(c) => Some(c),
                    None if finished => Some((end, Reason::Done, answer.unwrap_or_default())),
                    // Taken back before any answer, or cut inside, and another prompt followed.
                    None if !last && silent => Some((end, Reason::Interrupted, String::new())),
                    None if last && ended && silent => Some((end, Reason::Ended, String::new())),
                    None => None,
                };
                if let Some((by, reason, reply)) = said {
                    (self.by, self.reason, self.reply) = (by, Some(reason), reply);
                }
            }
            _ => {}
        }
        if self.reason.is_some() {
            // After its hook too, when it has no lines.
            self.end = Some(if self.line || end > self.start { end } else { self.by.max(end) });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn hook(name: &str, id: &str) -> Value {
        json!({"hook_event_name": name, "prompt_id": id, "last_assistant_message": format!("reply {id}")})
    }
    fn typed(id: &str, parent: &str) -> Value {
        json!({"type": "user", "promptId": id, "parentUuid": parent, "message": {"content": "go"}})
    }
    fn answer(text: &str) -> Value {
        json!({"type": "assistant", "message": {"stop_reason": "end_turn", "content": [{"type": "text", "text": text}]}})
    }

    /// Each turn as `id start..end reason reply`.
    fn told(record: &[Value], ended: bool) -> Vec<String> {
        fn past(v: &Value) -> Past<'_> {
            if v["type"].is_string() { Past::Line(v) } else { Past::Hook(v) }
        }
        let show = |t: PastTurn| {
            let end = t.end.map(|e| e.to_string()).unwrap_or_default();
            format!("{} {}..{end} {:?} {}", t.id, t.start, t.reason, t.reply)
        };
        let mut marks = Marks::default();
        record.iter().enumerate().for_each(|(i, v)| marks.add(i, past(v)));
        marks.turns(ended).into_iter().map(show).collect()
    }

    #[test]
    fn a_stop_is_before_its_turns_last_lines_and_the_end_after_them() {
        let duration = json!({"type": "system", "subtype": "turn_duration", "durationMs": 5});
        let record = [
            hook("UserPromptSubmit", "a"),
            typed("a", "x"),
            hook("Stop", "a"),
            answer("reply a"),
            duration,
            hook("UserPromptSubmit", "b"),
            typed("b", "y"),
        ];
        assert_eq!(told(&record, false), ["a 1..4 Some(Done) reply a", "b 6.. None "]);
        assert_eq!(told(&record, true)[1], "b 6..6 Some(Ended) ");
    }

    #[test]
    fn turns_that_no_event_ended_end_as_their_lines_say() {
        let refused = json!({"type": "assistant", "isApiErrorMessage": true, "message": {"content": [{"type": "text", "text": "overloaded"}]}});
        let cut = json!({"type": "user", "message": {"content": [{"type": "text", "text": "[Request interrupted by user]"}]}});
        let record = [
            hook("UserPromptSubmit", "a"),
            typed("a", "x"),
            refused.clone(),
            hook("UserPromptSubmit", "b"),
            typed("b", "y"),
            answer("half"),
            cut,
            // Taken back: the next follows the same line.
            hook("UserPromptSubmit", "c"),
            typed("c", "z"),
            hook("UserPromptSubmit", "d"),
            typed("d", "z"),
            // Typed while it ran, and given to claude under an id of its own.
            hook("UserPromptSubmit", "e"),
            typed("e2", "w"),
            hook("Stop", "d"),
            hook("UserPromptSubmit", "f"),
            hook("StopFailure", "f"),
            refused,
        ];
        let ends = [
            "a 1..2 Some(Error) overloaded",
            "b 4..6 Some(Interrupted) ",
            "c 8..8 Some(Interrupted) ",
            "d 10..10 Some(Done) reply d",
            "f 14..16 Some(Error) overloaded",
        ];
        assert_eq!(told(&record, false), ends);
    }
}
