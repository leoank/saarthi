//! What a session did and does, and the end of its turns.

use std::time::Duration;

use saarthi_proto::control::v1::update;
use saarthi_proto::event::v1::PendingRequest;
use saarthi_proto::event::v2::{self, Ended, Event};
use serde_json::json;
use tokio::sync::broadcast::error::RecvError;
use tonic::Status;

use super::{LINE_WAIT, Stream_, async_stream, internal};
use crate::agents::is_waited_for;
use crate::live::News;
use crate::node_service::Hub;
use crate::who::Who;

/// Which of a session's events, and of which conversation.
#[derive(Default)]
pub(crate) struct Span {
    /// Go on after this one, had in this reading; without one, in whichever.
    pub after: u64,
    pub reading: Option<u32>,
    /// Only what is before this one; 0 for all.
    pub before: u64,
    /// Not going on: at most this many of the last lines; 0 for all.
    pub tail: u32,
    /// The agent's own conversation; empty for the session's.
    pub agent: String,
    /// Not staying for what comes.
    pub ends: bool,
}

/// From where somebody waits: after a turn, or with none named after the event of this seq.
#[derive(Default)]
pub(crate) struct After {
    pub seq: u64,
    pub turn: String,
}

/// What somebody waited for.
pub(crate) enum Waited {
    For(Turned),
    /// The session waits for a person.
    Asked(PendingRequest),
    /// The time is over.
    Not,
}

/// How a turn ended; with no `end` it is the session that did.
#[derive(Default)]
pub(crate) struct Turned {
    pub seq: u64,
    pub turn: String,
    pub time_ms: i64,
    pub end: Option<Ended>,
    /// How many of its agents are still at work, which begin another turn when they end.
    pub agents: u32,
}

impl Hub {
    pub(crate) async fn events(
        &self,
        client: &Who,
        node: &str,
        id: &str,
        from: Span,
    ) -> Result<Stream_<Event>, Status> {
        self.may_session(client, "StreamSession", node, id, json!({})).await?;
        // Subscribe before reading the record, so nothing stored in between is missed; the
        // live part skips what the stored part already sent.
        let mut live = self.live.subscribe_events();
        let lost =
            self.clone().until_lost(self.live.subscribe(), client.clone(), "StreamSession", node.into(), id.into());
        let (db, id) = (self.db.clone(), id.to_string());
        let stream = async_stream(move |tx| async move {
            let (id, agent) = (id.as_str(), from.agent.as_str());
            let end = if from.before > 0 { from.before } else { u64::MAX };
            let begin = async {
                // What a client has of an earlier reading may say something else now.
                let goes_on = from.after > 0 && (from.reading.is_none() || from.reading == Some(db.reading(id).await?));
                let after = match goes_on {
                    true => from.after,
                    // A page, from its first line; one asked for by its end stops there.
                    false if from.tail > 0 || from.before > 0 => {
                        db.page_start(id, agent, from.before, from.tail).await?.saturating_sub(1)
                    }
                    false => 0,
                };
                if agent.is_empty() {
                    return db.before(id, after, end == u64::MAX).await;
                }
                // What it cost is on the agent itself.
                let before = v2::Before { reading: db.reading(id).await?, ..Default::default() };
                let facts = vec![v2::Fact { body: Some(v2::fact::Body::Before(before)) }];
                Ok(Event { session: id.into(), seq: after, facts, ..Default::default() })
            };
            let before = match begin.await {
                Ok(before) => before,
                Err(e) => {
                    let _ = tx.send(Err(internal(e))).await;
                    return;
                }
            };
            let mut last = before.seq;
            if tx.send(Ok(before)).await.is_err() {
                return;
            }
            loop {
                let stored = match db.events_of(id, agent, last, 500).await {
                    Ok(stored) => stored,
                    Err(e) => {
                        let _ = tx.send(Err(internal(e))).await;
                        return;
                    }
                };
                let done = stored.len() < 500;
                for (e, _) in stored {
                    if e.seq >= end {
                        return;
                    }
                    last = e.seq;
                    if let Some(e) = in_thread(e, agent, &[])
                        && tx.send(Ok(e)).await.is_err()
                    {
                        return;
                    }
                }
                if done {
                    break;
                }
            }
            if end != u64::MAX || from.ends {
                return;
            }
            // Read after the last of those, so that what is said of an agent from here on is newer.
            let known = match db.agents(id).await {
                Ok(known) => known,
                Err(e) => {
                    let _ = tx.send(Err(internal(e))).await;
                    return;
                }
            };
            if let Some(e) = in_thread(Event { session: id.into(), seq: last, ..Default::default() }, agent, &known)
                && !e.facts.is_empty()
                && tx.send(Ok(e)).await.is_err()
            {
                return;
            }
            tokio::pin!(lost);
            loop {
                let heard = tokio::select! {
                    biased;
                    refused = &mut lost => {
                        let _ = tx.send(Err(refused)).await;
                        return;
                    }
                    heard = live.recv() => heard,
                };
                match heard {
                    Ok(s) => {
                        // One with no seq says only what became of agents as time passed.
                        if s.event.session == id && s.event.seq == 0 {
                            let now = Event { seq: last, ..s.event.clone() };
                            if let Some(e) = in_thread(now, agent, &s.agents)
                                && !e.facts.is_empty()
                                && tx.send(Ok(e)).await.is_err()
                            {
                                return;
                            }
                        } else if s.event.session == id && s.event.seq > last {
                            last = s.event.seq;
                            if let Some(e) = in_thread(s.event.clone(), agent, &s.agents)
                                && tx.send(Ok(e)).await.is_err()
                            {
                                return;
                            }
                        }
                    }
                    Err(RecvError::Lagged(_)) => {
                        let _ = tx.send(Err(Status::data_loss("fell behind; stream again from the last seq"))).await;
                        return;
                    }
                    Err(RecvError::Closed) => return,
                }
            }
        });
        Ok(stream)
    }

    /// The first end of a turn after `after`, or without it of the latest turn, and after what it was; or a
    /// request that opens first or is open, when `or_asked`.
    pub(crate) async fn await_end(
        &self,
        client: &Who,
        node: &str,
        id: &str,
        after: Option<After>,
        or_asked: bool,
        timeout: Duration,
    ) -> Result<(After, Waited), Status> {
        self.may_session(client, "AwaitTurn", node, id, json!({})).await?;
        let news = self.live.subscribe();
        let lost = self.clone().until_lost(news, client.clone(), "AwaitTurn", node.into(), id.into());
        tokio::select! {
            biased;
            refused = lost => Err(refused),
            waited = self.first_end(node, id, after, or_asked, timeout) => waited,
        }
    }

    async fn first_end(
        &self,
        node: &str,
        id: &str,
        after: Option<After>,
        or_asked: bool,
        timeout: Duration,
    ) -> Result<(After, Waited), Status> {
        // Subscribe before reading the record, so an end stored in between is not missed.
        let (mut events, mut updates) = (self.live.subscribe_events(), self.live.subscribe());
        let db = &self.db;
        let after = match after {
            None => After {
                seq: db.latest_turn(id).await.map_err(internal)?,
                turn: db.turn_before_the_last(id).await.map_err(internal)?,
            },
            Some(after) => after,
        };
        let answer = async |e: &Event, end: &Ended| {
            let agents = db.agents(id).await.map_err(internal)?.iter().filter(|a| is_waited_for(a)).count() as u32;
            let of = |f: &v2::Fact| match &f.body {
                Some(v2::fact::Body::Turn(t)) if t.ended.is_some() => Some(t.id.clone()),
                _ => None,
            };
            let turn = e.facts.iter().find_map(of).unwrap_or_default();
            Ok::<_, Status>(Turned { seq: e.seq, turn, time_ms: e.time_ms, end: Some(end.clone()), agents })
        };
        let seq = after.seq;
        let ended = |time_ms: i64| Turned { seq, time_ms, ..Default::default() };
        // The answer as the record stands, and when the session ended if it has.
        let stands = async || {
            let session = db.session(node, id).await.map_err(internal)?;
            let over = session.as_ref().and_then(|s| s.ended_ms);
            let all = match &session {
                Some(s) => self.all_said(s).await?,
                None => false,
            };
            // Looked for after that, as it comes before the word that nothing more does.
            Ok::<_, Status>(match db.turn_end_after(id, after.seq, &after.turn).await.map_err(internal)? {
                Some((e, end)) => (Some(answer(&e, &end).await?), over),
                None => (over.filter(|_| all).map(ended), over),
            })
        };
        let (now, mut over) = stands().await?;
        if let Some(now) = now {
            return Ok((after, Waited::For(now)));
        }
        if or_asked {
            let open = db.open_pendings().await.map_err(internal)?;
            if let Some((_, p)) = open.into_iter().find(|(_, p)| p.session_id == id) {
                return Ok((after, Waited::Asked(p)));
            }
        }
        let deadline = tokio::time::sleep(timeout);
        let last_words = tokio::time::sleep(LINE_WAIT);
        tokio::pin!(deadline, last_words);
        loop {
            tokio::select! {
                e = events.recv() => match e {
                    Ok(s) => {
                        // An end said again is not another turn's, nor is each that of one that is waited for.
                        if s.event.session == id && s.turn_began_ms.is_some() && s.ended().is_some()
                            && let (Some(now), _) = stands().await?
                        {
                            return Ok((after, Waited::For(now)));
                        }
                        // The last word of an end, unless it goes on since.
                        if s.event.session == id
                            && s.facts().any(|b| matches!(b, v2::fact::Body::State(v2::State { ended_ms: Some(_), .. })))
                            && let (Some(now), _) = stands().await?
                        {
                            return Ok((after, Waited::For(now)));
                        }
                    }
                    // Behind: the record has whatever was missed.
                    Err(RecvError::Lagged(_)) => {
                        if let (Some(now), _) = stands().await? {
                            return Ok((after, Waited::For(now)));
                        }
                    }
                    Err(RecvError::Closed) => return Err(Status::unavailable("the hub is stopping")),
                },
                u = updates.recv(), if over.is_none() => {
                    let Ok(News::Is(update)) = u else { continue };
                    match update.body {
                        // A session that ends without its SessionEnd hook, as a process that dies.
                        Some(update::Body::Session(s)) if s.id == id => {
                            if let Some(ended_ms) = s.ended_ms {
                                over = Some(ended_ms);
                                last_words.as_mut().reset(tokio::time::Instant::now() + LINE_WAIT);
                            }
                        }
                        Some(update::Body::Pending(p)) if or_asked => {
                            if let Some(p) = p.request.filter(|p| p.session_id == id) {
                                return Ok((after, Waited::Asked(p)));
                            }
                        }
                        _ => {}
                    }
                }
                _ = &mut last_words, if over.is_some() => return Ok((after, Waited::For(ended(over.unwrap_or_default())))),
                _ = &mut deadline => return Ok((after, Waited::Not)),
            }
        }
    }
}

/// An event as a client of the conversation of `agent`, or with none of the session's own, is sent it, with what
/// is new of the session's agents; `None` when it says nothing there.
fn in_thread(mut e: Event, agent: &str, new: &[v2::Agent]) -> Option<Event> {
    use v2::fact::Body;
    let empty = e.facts.is_empty();
    e.facts.retain(|f| match &f.body {
        Some(Body::Item(i)) => i.parent == agent,
        Some(Body::Agent(_) | Body::AtWork(_)) => false,
        _ => agent.is_empty(),
    });
    let new = new.iter().filter(|a| agent.is_empty() || a.id == agent);
    e.facts.extend(new.map(|a| v2::Fact { body: Some(Body::Agent(a.clone())) }));
    (empty || !e.facts.is_empty()).then_some(e)
}
