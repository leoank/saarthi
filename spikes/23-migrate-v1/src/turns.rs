//! Where each turn starts and ends in a recorded session, with the whole of it in view. v1 stored a Stop before the
//! turn's last lines (defect 13) and nothing for a turn stopped at the terminal or refused by the API: those end by
//! their lines, by the rule of EXP-20261224-j0e9jr.

use std::collections::{HashMap, HashSet};

use crate::fact::Reason;

/// What an event of the session means to its turns; most mean nothing.
#[derive(Clone, Debug)]
pub enum Mark {
    /// The hook of a prompt, by its id.
    Prompt(String),
    /// An event that ends a turn at the hub today, with the reply a Stop carries and the prompt it names.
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

#[derive(Debug, Default, Clone)]
pub struct Turn {
    pub id: String,
    /// The hooks of the prompts it answers.
    pub prompts: Vec<usize>,
    /// It starts before this event and ends after that one.
    pub start: usize,
    pub end: Option<usize>,
    pub reason: i32,
    pub reply: String,
    pub duration_ms: Option<u64>,
    /// The event that says it ended.
    pub by: Option<usize>,
    /// The time it is said to have ended is that event's; no v1 event says it, its lines do.
    pub from_lines: bool,
    /// What in the lines says so.
    pub why: &'static str,
    /// It has a line of its own that asked for it.
    line: bool,
}

#[derive(Default, Debug)]
pub struct Odd {
    /// Duration lines that no turn takes.
    pub durations_unclaimed: u64,
    /// Turns that would start before the one before them ended, by the order of the record.
    pub overlapping: u64,
    /// Main lines of an answer between a turn's end and the next one's start.
    pub items_after_end: u64,
    /// Ends that no prompt opened.
    pub unasked: u64,
}

pub fn turns(marks: &[(usize, Mark)], session_ended: bool) -> (Vec<Turn>, Odd) {
    let mut odd = Odd::default();
    let hooked: HashSet<&str> =
        marks.iter().filter_map(|(_, m)| if let Mark::Prompt(p) = m { Some(p.as_str()) } else { None }).collect();
    let mut asked: HashMap<&str, usize> = HashMap::new();
    for (i, m) in marks {
        if let Mark::Asked { prompt, .. } = m
            && !prompt.is_empty()
        {
            asked.entry(prompt).or_insert(*i);
        }
    }
    let parents: HashMap<usize, &String> = marks
        .iter()
        .filter_map(|(i, m)| if let Mark::Asked { parent, .. } = m { Some((*i, parent)) } else { None })
        .collect();
    let same_parent = |a: usize, b: usize| parents.get(&a).is_some_and(|p| !p.is_empty() && parents.get(&b) == Some(p));
    // Whether the turn that began at one event was over when a prompt's line came at another. One typed while it ran and
    // given to claude as a line of its own, under a new id at times, joined it all the same.
    let over = |start: usize, line: usize| {
        let last = marks.iter().rfind(|(i, m)| {
            start < *i && *i < line && !matches!(m, Mark::Prompt(_) | Mark::Asked { .. } | Mark::HooksDone)
        });
        same_parent(start, line) || matches!(last, Some((_, Mark::Marker | Mark::Duration(_) | Mark::Refused(_))))
    };
    let mut out: Vec<Turn> = Vec::new();
    let mut open = false;
    let mut used: HashSet<usize> = HashSet::new();
    for (i, m) in marks {
        match m {
            Mark::Prompt(p) => {
                let line = asked.get(p.as_str()).copied().filter(|l| used.insert(*l));
                if open && line.is_none_or(|l| !over(out.last().expect("open").start, l)) {
                    // Typed while the turn ran, it joined it: no line of its own but an attachment.
                    out.last_mut().expect("open").prompts.push(*i);
                    continue;
                }
                out.push(Turn {
                    id: p.clone(),
                    prompts: vec![*i],
                    start: line.unwrap_or(*i),
                    line: line.is_some(),
                    ..Default::default()
                });
                open = true;
            }
            // A turn whose hook the node never had: the session was read from its transcript later.
            // A line claude wrote to itself begins one too, when it is the first of its prompt.
            Mark::Asked { prompt, own, .. }
                if !hooked.contains(prompt.as_str())
                    && if prompt.is_empty() {
                        *own && hooked.is_empty()
                    } else {
                        asked.get(prompt.as_str()) == Some(i)
                    } =>
            {
                if open && !over(out.last().expect("open").start, *i) {
                    used.insert(*i);
                    continue;
                }
                let id = if prompt.is_empty() { format!("line-{i}") } else { prompt.clone() };
                if used.insert(*i) {
                    out.push(Turn { id, start: *i, line: true, ..Default::default() });
                    open = true;
                }
            }
            Mark::End { reason, reply, prompt } => {
                if !open {
                    if *reason != Reason::Done {
                        continue; // the session's end, or a kill, with nothing running
                    }
                    odd.unasked += 1;
                    let line = asked.get(prompt.as_str()).copied().filter(|l| used.insert(*l));
                    out.push(Turn {
                        id: format!("{prompt}+{i}"),
                        start: line.unwrap_or(*i),
                        line: line.is_some(),
                        ..Default::default()
                    });
                }
                let t = out.last_mut().expect("open");
                (t.reason, t.reply, t.by) = (*reason as i32, reply.clone(), Some(*i));
                open = false;
            }
            _ => {}
        }
    }
    // By their place in the record: a hook outruns the lines before it, so a turn starts at its own line.
    out.sort_by_key(|t| t.start);
    for k in 0..out.len() {
        let until = out.get(k + 1).map_or(usize::MAX, |n| n.start);
        let last = k + 1 == out.len();
        let taken_back = same_parent(out[k].start, until);
        let t = &mut out[k];
        let mut closing: Option<(usize, Reason, String)> = None;
        let (mut answer, mut finished) = (None, false);
        let (mut end, mut marker) = (t.start, false);
        for (i, m) in marks.iter().filter(|(i, _)| *i >= t.start && *i < until) {
            match m {
                Mark::Answer { text, finished: f } => {
                    (answer, finished) = (Some(text.clone()), *f);
                    end = *i;
                    if closing.as_ref().is_some_and(|c| c.1 == Reason::Error) {
                        closing = None; // the request was tried again
                    }
                }
                Mark::Refused(text) => {
                    closing = Some((*i, Reason::Error, text.clone()));
                    end = *i;
                }
                Mark::Marker => {
                    closing = Some((*i, Reason::Interrupted, String::new()));
                    marker = true;
                    end = *i;
                }
                Mark::Duration(ms) => {
                    t.duration_ms = Some(*ms);
                    closing.get_or_insert((*i, Reason::Done, answer.clone().unwrap_or_default()));
                    end = *i;
                }
                Mark::HooksDone => end = *i,
                _ => {}
            }
        }
        // A prompt whose turn no event ends, or only the session's end: its lines may say more.
        if t.by.is_none() || t.reason == Reason::Ended as i32 {
            let said = match closing {
                Some(c) => Some(c),
                None if finished => Some((end, Reason::Done, answer.clone().unwrap_or_default())),
                // Taken back before any answer, or cut inside, and another prompt followed.
                None if !last && t.by.is_none() => Some((end, Reason::Interrupted, String::new())),
                None if last && session_ended && t.by.is_none() => Some((end, Reason::Ended, String::new())),
                None => None,
            };
            t.why = match (&said, &answer) {
                (Some((_, Reason::Error, _)), _) => "an API error's line",
                (Some((_, Reason::Interrupted, _)), _) if marker => "the interrupt's marker",
                (Some((_, Reason::Interrupted, _)), _) if taken_back => "taken back: the next prompt has its parent",
                (Some((_, Reason::Interrupted, _)), None) => "no answer before the next prompt",
                (Some((_, Reason::Interrupted, _)), Some(_)) => "cut inside, before the next prompt",
                (Some((_, Reason::Done, _)), _) if t.duration_ms.is_some() => "a turn_duration and no Stop",
                (Some((_, Reason::Done, _)), _) => "a finished answer and no Stop",
                _ => "the session's end",
            };
            if let Some((i, reason, reply)) = said {
                (t.reason, t.reply, t.by, t.from_lines) = (reason as i32, reply, Some(i), true);
            }
        }
        if t.reason != 0 {
            // After its hook too, when it has no lines.
            t.end = Some(if t.line || end > t.start { end } else { t.by.unwrap_or(end).max(end) });
        }
    }
    // A line of its own that came to nothing was no turn.
    let asked_by_itself: HashSet<usize> =
        marks.iter().filter_map(|(i, m)| matches!(m, Mark::Asked { own: false, .. }).then_some(*i)).collect();
    out.retain(|t| !(t.prompts.is_empty() && asked_by_itself.contains(&t.start) && t.end.is_none_or(|e| e == t.start)));
    for k in 1..out.len() {
        let before = out[k - 1].end.unwrap_or(0);
        if out[k].start < before {
            odd.overlapping += 1;
            out[k].start = before + 1;
            out[k].end = out[k].end.map(|e| e.max(before + 1));
        }
    }
    let spans: Vec<(usize, usize)> = out.iter().filter_map(|t| t.end.map(|e| (t.start, e))).collect();
    let mut k = 0;
    for (i, m) in marks {
        while k + 1 < spans.len() && spans[k + 1].0 <= *i {
            k += 1;
        }
        let inside = spans.get(k).is_some_and(|(s, e)| s <= i && i <= e);
        match m {
            Mark::Duration(_) if !inside => odd.durations_unclaimed += 1,
            Mark::Answer { .. } if !inside && spans.get(k).is_some_and(|(s, _)| s <= i) => odd.items_after_end += 1,
            _ => {}
        }
    }
    (out, odd)
}
