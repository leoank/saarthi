//! What a session did, read out of its harness's own records as the hub is sent it, and then what it does; and the end of
//! a turn that somebody waits for.

use std::collections::{HashSet, VecDeque};
use std::io::BufRead;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use saarthi_harness::fact::Fact as Said;
use saarthi_harness::{Harness, ParseState, wire};
use saarthi_proto::control::v2::failure::Why;
use saarthi_proto::control::v2::*;
use saarthi_proto::event::v2::{Before, Ended, Event, Reason, Title, Turn, fact::Body};
use saarthi_proto::failure::fail;
use tokio::sync::broadcast::error::RecvError;
use tokio::sync::mpsc;
use tokio_stream::wrappers::ReceiverStream;
use tonic::{Response, Status};

use super::{Answer, Local, Stream_};
use crate::heard::Shown;
use crate::outbox::now_ms;
use crate::transcript::is_record;

/// How many of the records read last are known again when they are heard too.
const READ_LATELY: usize = 4096;

/// How long the end of a session may be ahead of its last words.
const LAST_WORDS: Duration = Duration::from_secs(3);

/// What ends a stream that is opened again from where its client is.
pub(super) fn again(why: &str) -> Status {
    fail(why, Why::Again(Again {}))
}

/// A session's records on disk, and which part of them is asked for.
struct Records {
    harness: Arc<dyn Harness>,
    file: PathBuf,
    own: String,
    id: String,
    turns: Vec<(Turn, i64)>,
    ask: EventsRequest,
}

/// Whether what an event says belongs to the conversation of `agent`, or with none to the session's own; the rest of it
/// is taken out. What becomes of agents the hub puts together, and nothing half of that is told.
fn in_thread(mut e: Event, agent: &str) -> Option<Event> {
    e.facts.retain(|f| match &f.body {
        Some(Body::Item(i)) => i.parent == agent,
        Some(Body::Agent(_) | Body::AtWork(_)) => false,
        _ => agent.is_empty(),
    });
    (!e.facts.is_empty()).then_some(e)
}

impl Records {
    fn lines(&self) -> Result<impl Iterator<Item = String> + use<>, Status> {
        let file = match crate::containment::open(&self.file) {
            Ok(file) => Some(file),
            // One that has just begun has none yet.
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
            Err(e) => return Err(Status::not_found(format!("its records cannot be read: {e}"))),
        };
        Ok(file.into_iter().flat_map(|f| std::io::BufReader::new(f).lines().map_while(Result::ok)))
    }

    /// Sends them, the first event saying whether it goes on from where the client is; gives back the records read last.
    fn read(self, shown: Shown, to: &mpsc::Sender<Result<Event, Status>>) -> Result<HashSet<String>, Status> {
        let (harness, agent) = (self.harness.clone(), self.ask.agent.clone());
        let records = harness.records().ok_or_else(|| super::away("its harness keeps no records on this machine"))?;
        let after = self.ask.after.as_ref().map(|c| c.record.clone()).filter(|r| !r.is_empty());
        let until = self.ask.before.as_ref().map(|c| c.record.clone()).filter(|r| !r.is_empty());
        let main = agent.is_empty();
        let goes_on = match &after {
            Some(record) => self.lines()?.any(|raw| is_record(records, &raw, record)),
            None => false,
        };
        let mut facts = vec![wire::fact(Body::Before(Before::default()))];
        if main {
            facts.push(wire::fact(Body::State(stands(shown))));
        }
        let first = Event {
            session: self.id.clone(),
            from_record: after.clone().filter(|_| goes_on).unwrap_or_default(),
            facts,
            ..Default::default()
        };
        // Whoever asked may have gone.
        let send = |e: Event| to.blocking_send(Ok(e)).is_ok();
        let (mut lately, mut tail) = (VecDeque::new(), VecDeque::new());
        if !send(first) {
            return Ok(HashSet::new());
        }
        let tail_of = if goes_on { 0 } else { self.ask.tail as usize };
        let mut state = ParseState::default();
        state.own.clone_from(&self.own);
        let mut skips = goes_on;
        for raw in self.lines()? {
            let Some(record) = records.read(&raw, main) else { continue };
            // Also of what is passed over, as a call's result is told by the call.
            let said = records.facts(&record, &mut state);
            if !record.kept {
                continue;
            }
            if until.as_ref() == Some(&record.id) {
                break;
            }
            if skips {
                skips = after.as_ref() != Some(&record.id);
                continue;
            }
            let time_ms = said.iter().find_map(|f: &Said| f.time_ms).unwrap_or_else(now_ms);
            let event = Event {
                session: self.id.clone(),
                from_record: record.id.clone(),
                time_ms,
                facts: wire::of_record(&record, &said),
                ..Default::default()
            };
            let mut events: Vec<Event> = in_thread(event, &agent).into_iter().collect();
            // A turn's end stands after its last record, and is in none.
            let ends = |t: &Turn| t.ended.as_ref().is_some_and(|e| e.last_record == record.id);
            events.extend(self.turns.iter().filter(|(t, _)| main && ends(t)).map(|(t, at)| self.turn(t, *at)));
            lately.push_back(record.id);
            if lately.len() > READ_LATELY {
                lately.pop_front();
            }
            if tail_of > 0 {
                tail.push_back(events);
                if tail.len() > tail_of {
                    tail.pop_front();
                }
            } else if !events.into_iter().all(send) {
                return Ok(HashSet::new());
            }
        }
        let open = self.turns.last().filter(|(t, _)| main && until.is_none() && t.ended.is_none());
        let open = open.map(|(t, at)| self.turn(t, *at));
        tail.into_iter().flatten().chain(open).all(send);
        Ok(lately.into_iter().collect())
    }

    fn turn(&self, turn: &Turn, time_ms: i64) -> Event {
        Event {
            session: self.id.clone(),
            time_ms,
            facts: vec![wire::fact(Body::Turn(turn.clone()))],
            ..Default::default()
        }
    }
}

/// How a session stands where its events begin.
fn stands(shown: Shown) -> saarthi_proto::event::v2::State {
    let some = |text: String| Some(text).filter(|t| !t.is_empty());
    saarthi_proto::event::v2::State {
        title: some(shown.title).map(|text| Title { text, ..Default::default() }),
        branch: some(shown.branch),
        model: some(shown.model),
        effort: some(shown.effort),
        queue: shown.queue,
        ..Default::default()
    }
}

/// Where the lines of an agent are, beside its session's.
fn of_agent(harness: &dyn Harness, main: &Path, agent: &str) -> Option<PathBuf> {
    let beside = crate::containment::list(&harness.records()?.beside(main)?);
    let its = |f: &PathBuf| {
        let name = f.file_stem().and_then(|s| s.to_str()).unwrap_or_default();
        f.extension().is_some_and(|e| e == "jsonl") && name.rsplit('-').next() == Some(agent)
    };
    beside.into_iter().find(its)
}

impl Local {
    pub(super) async fn stream(&self, ask: EventsRequest) -> Answer<Stream_<Event>> {
        let own = self.own(&ask.session)?;
        let sessions = &self.parts.sessions;
        let heard = sessions.outbox().heard();
        // Before anything is read, so that nothing falls between.
        let mut live = heard.listen();
        let none = || super::away("this machine has no records of the session at hand");
        let main = sessions.transcript_path(&own).await.ok_or_else(none)?;
        let harness = sessions.harness_of(&own).await;
        let file = match ask.agent.as_str() {
            "" => main,
            agent => {
                of_agent(&*harness, &main, agent).ok_or_else(|| Status::not_found("no such agent in this session"))?
            }
        };
        let (follow, agent, id) = (ask.follow && ask.before.is_none(), ask.agent.clone(), ask.session.clone());
        let records = Records { harness, file, own: own.clone(), id: id.clone(), turns: heard.turns(&own), ask };
        let shown = heard.shown(&own);
        let (to, events) = mpsc::channel(64);
        tokio::spawn(async move {
            let reads = to.clone();
            let read = tokio::task::spawn_blocking(move || records.read(shown, &reads)).await;
            let lately = match read {
                Ok(Ok(lately)) => lately,
                Ok(Err(e)) => {
                    let _ = to.send(Err(e)).await;
                    return;
                }
                Err(_) => return,
            };
            if !follow {
                return;
            }
            loop {
                let heard = tokio::select! {
                    () = to.closed() => return,
                    heard = live.recv() => heard,
                };
                let e = match heard {
                    Ok(e) if e.session != own || lately.contains(&e.from_record) => continue,
                    Ok(e) => Event { session: id.clone(), ..(*e).clone() },
                    Err(RecvError::Lagged(_)) => {
                        let _ = to.send(Err(again("it fell behind: go on from the last event"))).await;
                        return;
                    }
                    Err(RecvError::Closed) => return,
                };
                if let Some(e) = in_thread(e, &agent)
                    && to.send(Ok(e)).await.is_err()
                {
                    return;
                }
            }
        });
        Ok(Response::new(Box::pin(ReceiverStream::new(events))))
    }

    /// The first end of a turn after `r.after`, or without it of the latest turn; or a request that is open, when that is
    /// asked for too.
    pub(super) async fn first_end(&self, r: WaitRequest) -> Answer<WaitResponse> {
        let own = self.own(&r.session)?;
        let heard = self.parts.sessions.outbox().heard();
        let (mut events, mut news) = (heard.listen(), heard.changes());
        let before = match &r.after {
            Some(c) => c.turn.clone(),
            None => {
                let turns = heard.turns(&own);
                turns.len().checked_sub(2).map(|n| turns[n].0.id.clone()).unwrap_or_default()
            }
        };
        let place = |turn: String| Some(Cursor { turn, ..heard.cursor(&own, false) });
        let until = tokio::time::Instant::now() + Duration::from_secs(r.timeout_s.unwrap_or(300).min(3600).into());
        let mut over_since = None;
        loop {
            let session = self.session(&own).await.ok_or_else(|| Status::not_found("no such session"))?;
            let agents = session.agents.len() as u32;
            if let Some((turn, time_ms)) = heard.turn_end_after(&own, &before) {
                let cursor = place(turn.id.clone());
                let what = Some(wait_response::What::Turn(turn));
                return Ok(Response::new(WaitResponse { what, cursor, time_ms, agents }));
            }
            if r.or_request
                && let Some(p) = self.parts.pending.snapshot().await.into_iter().find(|p| p.session_id == own)
            {
                let time_ms = p.created_ms;
                let what = Some(wait_response::What::Request(self.request(p).await));
                return Ok(Response::new(WaitResponse { what, cursor: place(before), time_ms, agents }));
            }
            if session.ended_ms > 0 {
                let since = *over_since.get_or_insert_with(tokio::time::Instant::now);
                if heard.shown(&own).over || since.elapsed() >= LAST_WORDS {
                    let ended = Ended { reason: Reason::Ended.into(), ..Default::default() };
                    let what = Some(wait_response::What::Turn(Turn { id: String::new(), ended: Some(ended) }));
                    let time_ms = session.ended_ms;
                    return Ok(Response::new(WaitResponse { what, cursor: place(before), time_ms, agents }));
                }
            }
            tokio::select! {
                _ = events.recv() => {}
                _ = news.recv() => {}
                () = tokio::time::sleep(LAST_WORDS), if over_since.is_some() => {}
                () = tokio::time::sleep_until(until) => {
                    return Ok(Response::new(WaitResponse { cursor: place(before), agents, ..Default::default() }));
                }
            }
        }
    }
}
