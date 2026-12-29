//! What the node said of its sessions, for whoever answers at the machine itself while the hub is away (ADR-0109, 8).
//! The hub hears it by the outbox; a second reader hears each event as it is said. Where a turn began and ended is in no
//! transcript, so of each session the latest turns are kept, and its last record: what a cursor names.

use std::collections::{HashMap, VecDeque};
use std::sync::{Arc, Mutex};

use saarthi_harness::fact::{Body as Said, Fact, Role};
use saarthi_harness::wire::{PROMPT_CHARS, REPLY_CHARS, opening};
use saarthi_proto::control::v2::{Cursor, LastTurn};
use saarthi_proto::event::v1::{HealthSample, PendingClosed, PendingRequest};
use saarthi_proto::event::v2::{Event, Queue, State, Turn, Unanswered, Unfollowed, fact::Body};
use tokio::sync::broadcast;

/// How many turns of a session are kept. Whoever waits for one names the turn before it.
const TURNS: usize = 8;
/// How far a reader may fall behind before it has to look anew.
const EVENTS: usize = 1024;
/// How many samples of the machine's health are kept: an hour of them, at one in five seconds.
const SAMPLES: usize = 720;

/// What a list shows of a session has changed, by the harness's own id.
#[derive(Clone, Debug)]
pub enum News {
    Session(String),
    Request(PendingRequest),
    Closed { session: String, closed: PendingClosed },
}

/// What a list shows of a session that its records say, as the hub reads it out of the same.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Shown {
    pub title: String,
    pub branch: String,
    /// The repository that it began in, by its name.
    pub remote: String,
    pub model: String,
    pub effort: String,
    pub first_prompt: String,
    pub last_reply: String,
    pub last_turn: Option<LastTurn>,
    pub queue: Option<Queue>,
    pub unfollowed: Unfollowed,
    /// Of the turn at work.
    pub unanswered: Option<Unanswered>,
    /// Nothing more comes of it.
    pub over: bool,
}

pub struct Heard {
    said: broadcast::Sender<Arc<Event>>,
    news: broadcast::Sender<News>,
    health: Mutex<VecDeque<HealthSample>>,
    /// By the harness's own id.
    sessions: Mutex<HashMap<String, Stands>>,
}

#[derive(Default)]
struct Stands {
    record: String,
    /// In the order that they began, each with when that or its end was said.
    turns: VecDeque<(Turn, i64)>,
    shown: Shown,
}

impl Default for Heard {
    fn default() -> Self {
        Self {
            said: broadcast::Sender::new(EVENTS),
            news: broadcast::Sender::new(EVENTS),
            health: Default::default(),
            sessions: Default::default(),
        }
    }
}

impl Heard {
    /// Every event from now on, its session called as its harness does and `from_record` set. What the hub is sent
    /// again is heard again.
    pub fn listen(&self) -> broadcast::Receiver<Arc<Event>> {
        self.said.subscribe()
    }

    /// What changes from now on of what a list shows.
    pub fn changes(&self) -> broadcast::Receiver<News> {
        self.news.subscribe()
    }

    pub(crate) fn tell(&self, news: News) {
        let _ = self.news.send(news);
    }

    pub(crate) fn sample(&self, sample: HealthSample) {
        let mut all = self.health.lock().expect("not poisoned");
        if all.len() == SAMPLES {
            all.pop_front();
        }
        all.push_back(sample);
    }

    /// The samples of the machine's health since then.
    pub fn health(&self, since_ms: i64) -> Vec<HealthSample> {
        self.health.lock().expect("not poisoned").iter().filter(|s| s.time_ms >= since_ms).cloned().collect()
    }

    pub fn shown(&self, session: &str) -> Shown {
        self.sessions.lock().expect("not poisoned").get(session).map(|s| s.shown.clone()).unwrap_or_default()
    }

    /// The latest turns of a session, in the order that they began.
    pub fn turns(&self, session: &str) -> Vec<(Turn, i64)> {
        let sessions = self.sessions.lock().expect("not poisoned");
        sessions.get(session).map(|s| s.turns.iter().cloned().collect()).unwrap_or_default()
    }

    /// Where a session stands before it is prompted: after the turn that is over, or that `breaks` ends; or before the
    /// one at work, which takes the prompt.
    pub(crate) fn before_a_prompt(&self, session: &str, breaks: bool) -> Cursor {
        self.cursor(session, !breaks)
    }

    /// Where a session stands, for a cursor: its last record, and its latest turn, with `over` the latest that ended.
    pub fn cursor(&self, session: &str, over: bool) -> Cursor {
        let sessions = self.sessions.lock().expect("not poisoned");
        let Some(s) = sessions.get(session) else { return Cursor::default() };
        let turn = s.turns.iter().rfind(|(t, _)| !over || t.ended.is_some());
        let turn = turn.map(|(t, _)| t.id.clone()).unwrap_or_default();
        Cursor { record: s.record.clone(), turn, ..Default::default() }
    }

    /// The first turn that began after `turn`, or of all that are known here.
    pub(crate) fn turn_after(&self, session: &str, turn: &str) -> Option<String> {
        let sessions = self.sessions.lock().expect("not poisoned");
        let turns = &sessions.get(session)?.turns;
        let after = turns.iter().position(|(t, _)| t.id == turn).map_or(0, |at| at + 1);
        turns.get(after).map(|(t, _)| t.id.clone())
    }

    /// The first turn that ended of those that began after `turn`. One that is not known here is of before those
    /// that are.
    pub fn turn_end_after(&self, session: &str, turn: &str) -> Option<(Turn, i64)> {
        let sessions = self.sessions.lock().expect("not poisoned");
        let turns = &sessions.get(session)?.turns;
        let after = turns.iter().position(|(t, _)| t.id == turn).map_or(0, |at| at + 1);
        turns.iter().skip(after).find(|(t, _)| t.ended.is_some()).cloned()
    }

    /// Takes what is being said, and tells of it.
    pub(crate) fn hears(&self, event: &Event, record: Option<&str>) {
        self.keep(event, record);
        if self.said.receiver_count() > 0 {
            let event = Event { from_record: record.unwrap_or_default().into(), ..event.clone() };
            let _ = self.said.send(Arc::new(event));
        }
    }

    /// Takes what was said, as by an earlier run.
    pub(crate) fn keep(&self, event: &Event, record: Option<&str>) {
        let turns = event.facts.iter().filter_map(|f| if let Some(Body::Turn(t)) = &f.body { Some(t) } else { None });
        let mut sessions = self.sessions.lock().expect("not poisoned");
        let s = sessions.entry(event.session.clone()).or_default();
        if let Some(record) = record {
            s.record = record.into();
        }
        for turn in turns {
            s.shown.unanswered = None;
            if let Some(end) = &turn.ended {
                s.shown.last_turn = Some(LastTurn {
                    reason: end.reason,
                    error: end.error.clone(),
                    ended_ms: event.time_ms,
                    at_quota: None,
                });
                if !end.error.is_empty() {
                    s.shown.last_reply = opening(&end.error, REPLY_CHARS);
                }
            }
            match s.turns.iter_mut().find(|(t, _)| t.id == turn.id) {
                // Said again, it says no less.
                Some(known) if turn.ended.is_some() => *known = (turn.clone(), event.time_ms),
                Some(_) => {}
                None => s.turns.push_back((turn.clone(), event.time_ms)),
            }
        }
        while s.turns.len() > TURNS {
            s.turns.pop_front();
        }
        for state in event.facts.iter().filter_map(|f| if let Some(Body::State(s)) = &f.body { Some(s) } else { None })
        {
            s.shown.takes(state);
        }
        let tells = |f: &saarthi_proto::event::v2::Fact| match &f.body {
            Some(Body::State(_)) => true,
            Some(Body::Turn(t)) => t.ended.is_some(),
            _ => false,
        };
        if event.facts.iter().any(tells) {
            self.tell(News::Session(event.session.clone()));
        }
    }

    /// Takes what a line of the session's own conversation says, whether the hub has it already or not.
    pub(crate) fn reads(&self, session: &str, facts: &[Fact]) {
        let mut sessions = self.sessions.lock().expect("not poisoned");
        let shown = &mut sessions.entry(session.into()).or_default().shown;
        let mut reply = Vec::new();
        for fact in facts {
            match &fact.body {
                Said::Usage(u) if u.agent.is_empty() && !u.model.starts_with('<') => {
                    shown.model.clone_from(&u.model);
                    if !u.effort.is_empty() {
                        shown.effort.clone_from(&u.effort);
                    }
                }
                Said::Model { id, effort } => {
                    shown.model = id.clone().unwrap_or(std::mem::take(&mut shown.model));
                    shown.effort = effort.clone().unwrap_or(std::mem::take(&mut shown.effort));
                }
                Said::Item(i) if i.text.is_empty() || !i.parent.is_empty() => {}
                Said::Item(i) if i.role == Role::User && shown.first_prompt.is_empty() => {
                    shown.first_prompt = i.text.chars().take(PROMPT_CHARS).collect();
                }
                Said::Item(i) if i.role == Role::Assistant => reply.push(i.text.as_str()),
                _ => {}
            }
        }
        if !reply.is_empty() {
            shown.last_reply = opening(&reply.join("\n\n"), REPLY_CHARS);
        }
    }
}

impl Shown {
    fn takes(&mut self, state: &State) {
        if let Some(title) = &state.title {
            self.title.clone_from(&title.text);
        }
        for (is, new) in
            [(&mut self.branch, &state.branch), (&mut self.model, &state.model), (&mut self.effort, &state.effort)]
        {
            if let Some(new) = new {
                is.clone_from(new);
            }
        }
        if let Some(new) = &state.checkout {
            self.remote.clone_from(&new.remote);
        }
        if let Some(new) = &state.unfollowed {
            self.unfollowed.clone_from(new);
        }
        if let Some(new) = &state.unanswered {
            self.unanswered = Some(new.clone()).filter(|u| u.since_ms > 0);
        }
        if state.queue.is_some() {
            self.queue.clone_from(&state.queue);
        }
        self.over = state.ended_ms.is_some();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::outbox::Outbox;
    use saarthi_proto::event::v2::{Ended, Fact, Reason, Record, RecordKind};

    fn turn(id: &str, reply: Option<&str>) -> Vec<Fact> {
        let ended = reply.map(|r| Ended { reason: Reason::Done.into(), reply: r.into(), ..Default::default() });
        vec![Fact { body: Some(Body::Turn(Turn { id: id.into(), ended })) }]
    }

    /// A prompt sent while a turn runs waits for the end of its own, and not for the one before.
    #[tokio::test]
    async fn the_end_that_is_waited_for_is_of_a_turn_that_began_after_the_cursor_s() {
        let (outbox, _rx) = Outbox::new(100);
        let end = |after: &str| outbox.heard().turn_end_after("s", after).map(|(t, _)| t.ended.unwrap().reply);
        assert_eq!((outbox.heard().cursor("s", false), end("")), (Cursor::default(), None));
        outbox.said("s", turn("a", None)).await;
        let record = Record { kind: RecordKind::Line.into(), id: "line".into(), body: Vec::new() };
        outbox.record("s", record, Vec::new(), 1, None).await;
        let (at, over) = (outbox.heard().cursor("s", false), outbox.heard().cursor("s", true));
        assert_eq!((at.record.as_str(), at.turn.as_str(), over.turn.as_str()), ("line", "a", ""));
        outbox.said("s", turn("a", Some("one"))).await;
        assert_eq!((end(""), end("a")), (Some("one".into()), None));
        outbox.said("s", turn("b", None)).await;
        assert_eq!(end("a"), None);
        outbox.said("s", turn("b", Some("two"))).await;
        outbox.said("s", turn("a", Some("one, for sure"))).await;
        assert_eq!((end(""), end("a"), end("b")), (Some("one, for sure".into()), Some("two".into()), None));
        assert_eq!(outbox.heard().turn_end_after("t", ""), None);
        for n in 0..TURNS {
            outbox.said("s", turn(&n.to_string(), Some("later"))).await;
        }
        assert_eq!(end("a"), Some("later".into()), "of before all that are kept");
    }

    #[tokio::test]
    async fn a_second_reader_hears_what_the_hub_is_sent() {
        let (outbox, mut rx) = Outbox::new(100);
        let mut heard = outbox.heard().listen();
        let record = Record { kind: RecordKind::Line.into(), id: "line".into(), body: b"{}".to_vec() };
        outbox.record("s", record, turn("a", None), 7, None).await;
        let e = heard.recv().await.unwrap();
        assert_eq!(
            (e.session.as_str(), e.from_record.as_str(), e.time_ms, &e.facts),
            ("s", "line", 7, &turn("a", None))
        );
        assert!(rx.recv().await.is_some(), "and the hub all the same");
    }
}
