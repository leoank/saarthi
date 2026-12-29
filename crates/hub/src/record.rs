//! What sessions did, as their nodes said it (ADR-0101): the facts of each event, the harness's own
//! records beside them, and what is kept of both as they arrive, so that no query reads a payload. An
//! event is stored once: by its node's numbering on the link, by its record's name along the
//! session's line of descent (ADR-0099), and a fact with no record by a key of its own.

use std::collections::{HashMap, HashSet};

use anyhow::Result;
use saarthi_harness::wire::{PROMPT_CHARS, REPLY_CHARS, opening, shortly};
use saarthi_proto::control::v2::LastTurn;
use saarthi_proto::event::v2::{
    Agent, AgentState, AtWork, Before, CloseReason, Ended, Event, Fact, From, Item, Reason, Record, RecordKind,
    Request, RequestClosed, Role, Spent, State, Turn, Usage, Windows, fact::Body,
};
use saarthi_proto::ids::is_id;
use saarthi_proto::node::v2::Arrival as NodeArrival;
use saarthi_proto::prices::LONG;
use saarthi_proto::prost::Message;
use saarthi_proto::repository;
use sqlx::sqlite::SqliteRow;
use sqlx::{Row, SqliteConnection};

use crate::agents;
use crate::db::Db;
use crate::finished::{self, Work};
use crate::labels::Place;
use crate::node_service::now_ms;
use crate::quotas::refused_at;

/// How long after it was sent a prompt may arrive: one queued waits for its session to be idle.
const SENT_MS: i64 = 86_400_000;
/// Within how many events all the lines of one message come: a few by itself, more when subagents write
/// between them.
const MESSAGE_LINES: u64 = 100;
/// The longest that a model is told not to have answered, as a node's clock may have been set in between.
const DAY_MS: i64 = 24 * 60 * 60 * 1000;

/// How far a node's clock may be behind the hub's.
const CLOCKS_MS: i64 = 60_000;

/// An event as it came over a node's link.
#[derive(Debug, Clone, Default)]
pub struct Arrival {
    /// The link's own number, 0 for what the hub says itself.
    pub link_seq: u64,
    pub event: Event,
    pub record: Option<Record>,
}

/// An event that could not be stored.
#[derive(Debug, sqlx::FromRow)]
pub struct SetAside {
    pub node: String,
    pub session: String,
    pub time_ms: i64,
    pub why: String,
    pub bytes: i64,
}

/// Whether it is known of an error that what was to be stored brought it, and would bring it every time. Any other is
/// the hub's own trouble, which passes or is ended by a person or by a release: a disk that is full or fails, a
/// database that is busy or damaged, a connection that is not to be had or is in no state to be used, and what
/// nobody thought of. For that nothing is given up.
pub(crate) fn is_its_own_fault(e: &anyhow::Error) -> bool {
    use sqlx::Error::*;
    // The hub's code gave up on it.
    if let Some(broke) = e.downcast_ref::<tokio::task::JoinError>() {
        return broke.is_panic();
    }
    match e.downcast_ref::<sqlx::Error>() {
        // SQLite's own numbers: TOOBIG, CONSTRAINT, MISMATCH, RANGE. ERROR is anything, JSON that is none among it.
        Some(Database(d)) => {
            let code = d.code().and_then(|c| c.parse::<u32>().ok()).unwrap_or(0);
            matches!(code & 0xff, 18 | 19 | 20 | 25) || d.message().contains("JSON")
        }
        Some(Encode(_) | Decode(_) | ColumnDecode { .. } | RowNotFound) => true,
        Some(_) => false,
        // No error of the database's: something that cannot be read, or written down.
        None => e.downcast_ref::<std::io::Error>().is_none(),
    }
}

/// An event the hub did not have, as it stored it.
#[derive(Debug, Clone, Default)]
pub struct Stored {
    pub node_id: String,
    pub event: Event,
    /// A turn ended with it, said for the first time: when it began, 0 when nothing said so.
    pub turn_began_ms: Option<i64>,
    /// What a list shows of the session changed with it.
    pub shown: bool,
    /// The session's agents of which something is new, whole.
    pub agents: Vec<Agent>,
}

impl Stored {
    pub fn facts(&self) -> impl Iterator<Item = &Body> {
        self.event.facts.iter().filter_map(|f| f.body.as_ref())
    }

    pub fn ended(&self) -> Option<&Ended> {
        self.facts().find_map(|b| if let Body::Turn(Turn { ended: Some(e), .. }) = b { Some(e) } else { None })
    }

    /// The requests that it says are over.
    pub fn closed(&self) -> impl Iterator<Item = &RequestClosed> {
        self.facts().filter_map(|b| if let Body::Closed(c) = b { Some(c) } else { None })
    }

    pub fn windows(&self) -> Option<&Windows> {
        self.facts().find_map(|b| if let Body::State(s) = b { s.windows.as_ref() } else { None })
    }
}

/// An event's place in its table: its session's number and its own seq.
pub(crate) fn place(n: i64, seq: u64) -> i64 {
    n << 32 | seq.min(u32::MAX.into()) as i64
}

fn seq_of(place: i64) -> u64 {
    (place & 0xffff_ffff) as u64
}

/// Whom a session reads its events and records from, itself first: each ancestor up to the least
/// point on the way.
pub(crate) type Chain = Vec<(i64, u64)>;

async fn chain(c: &mut SqliteConnection, n: i64) -> Result<Chain> {
    let mut out = vec![(n, u32::MAX.into())];
    loop {
        let (at, upto): (i64, u64) = *out.last().expect("not empty");
        let from: Option<(Option<i64>, i64)> =
            sqlx::query_as("SELECT inherits, upto FROM sessions WHERE n = ?1").bind(at).fetch_optional(&mut *c).await?;
        match from {
            Some((Some(from), point)) if !out.iter().any(|(n, _)| *n == from) => {
                out.push((from, upto.min(point as u64)));
            }
            _ => return Ok(out),
        }
    }
}

/// A session some events of a batch are of.
pub(crate) struct Open {
    n: i64,
    id: String,
    pub(crate) chain: Chain,
    last_seq: u64,
    lines: i64,
    title: (String, String),
    branch: String,
    parent: String,
    /// The hub made it as a fork: its parent, and its title until it has one, are what the hub wrote.
    forked: bool,
    thinned_ms: i64,
    /// Up to where its events were another session's, which their prompts count for. Only reading again meets
    /// those.
    pub(crate) given: u64,
    pub(crate) first_prompt: String,
    pub(crate) last_reply: String,
    model: String,
    effort: String,
    last_turn: Option<LastTurn>,
    state: State,
    /// Its usage rows changed.
    pub(crate) counted: bool,
    agents: Touched,
    /// What it works on that somebody waits for, and whether that changed.
    work: Work,
    worked: bool,
    /// It ended, as its node says.
    over: bool,
}

impl Open {
    fn runs_on(&mut self, model: Option<&String>, effort: Option<&String>) {
        model.inspect(|m| self.model.clone_from(m));
        effort.inspect(|e| self.effort.clone_from(e));
    }
}

/// The agents of a session that a batch has said something of.
#[derive(Default)]
struct Touched {
    /// Those at work before it.
    was: Option<agents::Busy>,
    ids: HashSet<String>,
}

/// One batch, one transaction.
pub(crate) struct Batch<'a> {
    pub(crate) c: &'a mut SqliteConnection,
    node_id: &'a str,
    /// Since when the hub hears the node, and whether what is stored is news: of a move from another database, or
    /// of a second reading, nobody is told.
    hears_ms: Option<i64>,
    news: bool,
    /// Who puts the request that comes, and until when it stays, when an app does and no agent.
    asker: Option<(&'a str, i64)>,
    /// By id; `None` for one deleted.
    open: HashMap<String, Option<Open>>,
}

impl Db {
    /// Stores what a node sent, in its order and in one transaction, and gives back what is new. Once
    /// this returns the node may be told that the hub has all of it.
    pub async fn ingest(&self, node_id: &str, arrivals: Vec<Arrival>) -> Result<Vec<Stored>> {
        self.ingest_of(node_id, arrivals, None).await
    }

    async fn ingest_of(
        &self,
        node_id: &str,
        arrivals: Vec<Arrival>,
        asker: Option<(&str, i64)>,
    ) -> Result<Vec<Stored>> {
        // Not deferred: a read that turns into a write fails at once where another wrote in between.
        let mut tx = self.pool.begin_with("BEGIN IMMEDIATE").await?;
        let had: i64 = sqlx::query_scalar("SELECT last_seq FROM nodes WHERE id = ?1")
            .bind(node_id)
            .fetch_optional(&mut *tx)
            .await?
            .unwrap_or(0);
        let mut last = had as u64;
        let mut batch = Batch::new(&mut tx, node_id);
        (batch.hears_ms, batch.news, batch.asker) = (self.hears_since(node_id), true, asker);
        let mut out = Vec::new();
        for a in arrivals {
            if a.link_seq > 0 {
                if a.link_seq <= last {
                    continue;
                }
                last = a.link_seq;
            }
            if self.is_deleted(node_id, &a.event.session) {
                continue;
            }
            // What was said while the hub did not hear the node moves on since when it does.
            self.heard(node_id, a.event.time_ms, now_ms());
            batch.hears_ms = self.hears_since(node_id);
            out.extend(batch.take(a).await?);
        }
        batch.agents(&mut out).await?;
        batch.close().await?;
        sqlx::query("UPDATE nodes SET last_seq = ?2 WHERE id = ?1")
            .bind(node_id)
            .bind(last as i64)
            .execute(&mut *tx)
            .await?;
        tx.commit().await?;
        Ok(out)
    }

    /// Takes what a node sent, and gives back what is new and the link's number up to which all of it is the
    /// hub's now. An event that by its own fault cannot be stored is set aside: it would be sent again on every link, and
    /// nothing after it would ever come. For any other reason it waits at its node, and all that follows it.
    pub(crate) async fn take_in(&self, node_id: &str, arrivals: Vec<Arrival>) -> Result<(Vec<Stored>, u64)> {
        let mut upto = arrivals.last().map_or(0, |a| a.link_seq);
        if let Ok(stored) = self.try_ingest(node_id, arrivals.clone()).await {
            return Ok((stored, upto));
        }
        // Which of them it is, and why; those before it are stored.
        let mut out = Vec::new();
        for a in arrivals {
            let done = match self.try_ingest(node_id, vec![a.clone()]).await {
                Err(e) if is_its_own_fault(&e) => self.set_one_aside(node_id, &a, &e).await,
                done => done,
            };
            match done {
                Ok(stored) => out.extend(stored),
                Err(e) => {
                    let e = e.context(format!("an event of {} waits, with all after it", a.event.session));
                    if out.is_empty() {
                        return Err(e);
                    }
                    // What is stored is told of; the rest is sent again.
                    tracing::warn!(error = %format!("{e:#}"), "events of a node wait to be stored");
                    return Ok((out, upto));
                }
            }
            upto = a.link_seq;
        }
        Ok((out, upto))
    }

    /// [`Self::ingest`], a fault of the hub's own code taken for an error too.
    async fn try_ingest(&self, node_id: &str, arrivals: Vec<Arrival>) -> Result<Vec<Stored>> {
        let (db, node_id) = (self.clone(), node_id.to_string());
        tokio::spawn(async move { db.ingest(&node_id, arrivals).await }).await?
    }

    /// Keeps an event that cannot be stored where a person can find it, and says so in its session.
    async fn set_one_aside(&self, node_id: &str, a: &Arrival, why: &anyhow::Error) -> Result<Vec<Stored>> {
        let (session, why) = (&a.event.session, format!("{why:#}"));
        let whole =
            NodeArrival { seq: a.link_seq, event: Some(a.event.clone()), record: a.record.clone(), begun: None };
        let mut tx = self.pool.begin_with("BEGIN IMMEDIATE").await?;
        sqlx::query("INSERT INTO set_aside (node_id, session_id, time_ms, why, body) VALUES (?1, ?2, ?3, ?4, ?5)")
            .bind(node_id)
            .bind(session)
            .bind(crate::node_service::now_ms())
            .bind(&why)
            .bind(whole.encode_to_vec())
            .execute(&mut *tx)
            .await?;
        sqlx::query("UPDATE nodes SET last_seq = max(last_seq, ?2) WHERE id = ?1")
            .bind(node_id)
            .bind(a.link_seq as i64)
            .execute(&mut *tx)
            .await?;
        tx.commit().await?;
        tracing::error!(%session, error = %why, "an event could not be stored and is set aside: `saarthi-hub set-aside <database>` lists it");
        let notice = Item {
            id: format!("set-aside-{}", a.link_seq),
            role: Role::Notice.into(),
            text: format!("Something of this session could not be stored, and the hub set it aside: {why}"),
            ..Default::default()
        };
        // It may be the session that nothing can be stored of.
        Ok(self
            .said(node_id, session, a.event.time_ms, vec![Fact { body: Some(Body::Item(notice)) }])
            .await
            .unwrap_or_default())
    }

    /// Tries again to store what was set aside, oldest first: how much of it went in, at the end of its sessions, and
    /// how much is left.
    pub async fn take_in_again(&self) -> Result<(usize, usize)> {
        let all: Vec<(i64, String, Vec<u8>)> =
            sqlx::query_as("SELECT id, node_id, body FROM set_aside ORDER BY id").fetch_all(&self.pool).await?;
        let (mut taken, mut left) = (0, 0);
        for (id, node_id, body) in all {
            let whole = NodeArrival::decode(body.as_slice())?;
            // Under no number of the link's: that is past it.
            let again = Arrival { link_seq: 0, event: whole.event.unwrap_or_default(), record: whole.record };
            match self.try_ingest(&node_id, vec![again]).await {
                Ok(_) => {
                    sqlx::query("DELETE FROM set_aside WHERE id = ?1").bind(id).execute(&self.pool).await?;
                    taken += 1;
                }
                Err(e) if is_its_own_fault(&e) => left += 1,
                Err(e) => return Err(e),
            }
        }
        Ok((taken, left))
    }

    /// What could not be stored, oldest first.
    pub async fn set_aside(&self) -> Result<Vec<SetAside>> {
        Ok(sqlx::query_as(
            "SELECT n.name AS node, a.session_id AS session, a.time_ms, a.why, length(a.body) AS bytes
             FROM set_aside a JOIN nodes n ON n.id = a.node_id ORDER BY a.id",
        )
        .fetch_all(&self.pool)
        .await?)
    }

    /// The number of the session called `id`, and whom it reads from.
    pub(crate) async fn chain_of(&self, c: &mut SqliteConnection, id: &str) -> Result<Option<Chain>> {
        let n: Option<i64> =
            sqlx::query_scalar("SELECT n FROM sessions WHERE id = ?1").bind(id).fetch_optional(&mut *c).await?;
        Ok(match n {
            Some(n) => Some(chain(c, n).await?),
            None => None,
        })
    }

    /// A session's events after a seq, oldest first, at most `limit`, each with its record.
    pub async fn session_events(&self, id: &str, after: u64, limit: usize) -> Result<Vec<(Event, Option<Record>)>> {
        self.events_of(id, "", after, limit).await
    }

    /// The same, or only those in the conversation of `agent` when it is named.
    pub async fn events_of(
        &self,
        id: &str,
        agent: &str,
        after: u64,
        limit: usize,
    ) -> Result<Vec<(Event, Option<Record>)>> {
        let mut c = self.pool.acquire().await?;
        let mut out = Vec::new();
        // By way of whom it was forked from, or given to it when that one went.
        let inherited: Option<i64> = sqlx::query_scalar(
            "SELECT max(upto, coalesce((SELECT max(g.upto) FROM given g WHERE g.session = n), 0)) FROM sessions WHERE id = ?1",
        )
        .bind(id)
        .fetch_optional(&mut *c)
        .await?;
        let inherited = inherited.unwrap_or(0) as u64;
        for (n, upto) in self.chain_of(&mut c, id).await?.unwrap_or_default().into_iter().rev() {
            let rows = sqlx::query(
                "SELECT e.id, e.body, r.kind, r.name, r.body AS record FROM events e LEFT JOIN records r ON r.id = e.id
                 WHERE e.id > ?1 AND e.id <= ?2 AND (?4 = '' OR e.agent = ?4) ORDER BY e.id LIMIT ?3",
            )
            .bind(place(n, after))
            .bind(place(n, upto))
            .bind((limit - out.len()) as i64)
            .bind(agent)
            .fetch_all(&mut *c)
            .await?;
            for r in rows {
                let mut event = Event {
                    session: id.to_string(),
                    seq: seq_of(r.get("id")),
                    ..Event::decode(r.get::<&[u8], _>("body"))?
                };
                if event.seq <= inherited {
                    event.facts.retain_mut(|f| f.body.as_mut().is_some_and(is_inherited));
                }
                let record = r.get::<Option<i32>, _>("kind").map(|kind| Record {
                    kind,
                    id: r.get("name"),
                    body: r.get("record"),
                });
                out.push((event, record));
            }
            if out.len() >= limit {
                break;
            }
        }
        Ok(out)
    }

    /// Where a page of a session starts that ends before `before` (0: at its end) and holds `lines` of
    /// its harness's lines, those of the session's own conversation or of `agent`'s: the seq of the first of
    /// them, or 0 when there are no more than that.
    pub async fn page_start(&self, id: &str, agent: &str, before: u64, lines: u32) -> Result<u64> {
        let mut c = self.pool.acquire().await?;
        let mut left = i64::from(lines.max(1));
        let last = if before == 0 { u64::MAX } else { before - 1 };
        for (n, upto) in self.chain_of(&mut c, id).await?.unwrap_or_default() {
            let ids: Vec<i64> = sqlx::query_scalar(
                "SELECT r.id FROM records r JOIN events e ON e.id = r.id AND e.agent = ?5
                 WHERE r.id > ?1 AND r.id <= ?2 AND r.kind = ?3 ORDER BY r.id DESC LIMIT ?4",
            )
            .bind(place(n, 0))
            .bind(place(n, upto.min(last)))
            .bind(RecordKind::Line as i32)
            .bind(left)
            .bind(agent)
            .fetch_all(&mut *c)
            .await?;
            left -= ids.len() as i64;
            if left == 0 {
                return Ok(ids.last().map_or(0, |id| seq_of(*id)));
            }
        }
        Ok(0)
    }

    /// A page of the lines a session's harness wrote, after a seq, in order: each with its seq, to ask
    /// for the next page from.
    pub async fn transcript(&self, id: &str, after: u64, limit: usize) -> Result<Vec<(u64, String)>> {
        let mut c = self.pool.acquire().await?;
        let mut out = Vec::new();
        for (n, upto) in self.chain_of(&mut c, id).await?.unwrap_or_default().into_iter().rev() {
            let rows: Vec<(i64, Vec<u8>)> = sqlx::query_as(
                "SELECT id, body FROM records WHERE id > ?1 AND id <= ?2 AND kind = ?3 ORDER BY id LIMIT ?4",
            )
            .bind(place(n, after))
            .bind(place(n, upto))
            .bind(RecordKind::Line as i32)
            .bind((limit - out.len()) as i64)
            .fetch_all(&mut *c)
            .await?;
            out.extend(rows.into_iter().map(|(id, b)| (seq_of(id), String::from_utf8_lossy(&b).into_owned())));
            if out.len() >= limit {
                break;
            }
        }
        Ok(out)
    }

    /// The name of the last line the hub holds of a session, empty when none.
    pub async fn last_line_id(&self, id: &str) -> Result<String> {
        let mut c = self.pool.acquire().await?;
        for (n, upto) in self.chain_of(&mut c, id).await?.unwrap_or_default() {
            let name: Option<String> = sqlx::query_scalar(
                "SELECT name FROM records WHERE id > ?1 AND id <= ?2 AND kind = ?3 ORDER BY id DESC LIMIT 1",
            )
            .bind(place(n, 0))
            .bind(place(n, upto))
            .bind(RecordKind::Line as i32)
            .fetch_optional(&mut *c)
            .await?;
            if let Some(name) = name {
                return Ok(name);
            }
        }
        Ok(String::new())
    }

    /// Whether the hub holds the line `name` of a session.
    pub async fn has_line(&self, id: &str, name: &str) -> Result<bool> {
        let mut c = self.pool.acquire().await?;
        let chain = self.chain_of(&mut c, id).await?.unwrap_or_default();
        known(&mut c, &chain, RecordKind::Line as i32, name).await
    }

    /// How much the hub holds of a session itself: events, their records' bytes, its harness's lines,
    /// and the times of the first and last.
    pub async fn session_about(&self, id: &str) -> Result<(u64, u64, u64, i64, i64)> {
        let r = sqlx::query(
            "SELECT count(*) AS n, coalesce(sum(length(r.body)), 0) AS bytes, coalesce(sum(r.kind = ?2), 0) AS lines,
                    coalesce(min(e.time_ms), 0) AS first, coalesce(max(e.time_ms), 0) AS last
             FROM sessions s JOIN events e ON e.id > s.n << 32 AND e.id < s.n + 1 << 32 LEFT JOIN records r ON r.id = e.id
             WHERE s.id = ?1",
        )
        .bind(id)
        .bind(RecordKind::Line as i32)
        .fetch_one(&self.pool)
        .await?;
        let n = |c: &str| r.get::<i64, _>(c) as u64;
        Ok((n("n"), n("bytes"), n("lines"), r.get("first"), r.get("last")))
    }

    /// The state a session's patches add up to.
    pub async fn session_state(&self, id: &str) -> Result<State> {
        let state: Option<Vec<u8>> =
            sqlx::query_scalar("SELECT state FROM sessions WHERE id = ?1").bind(id).fetch_optional(&self.pool).await?;
        Ok(State::decode(state.unwrap_or_default().as_slice())?)
    }

    /// How often the hub has read a session's records again and found that they say something else, those
    /// a fork reads of its parent's too.
    pub async fn reading(&self, id: &str) -> Result<u32> {
        let mut c = self.pool.acquire().await?;
        let chain = self.chain_of(&mut c, id).await?.unwrap_or_default();
        Ok(sqlx::query_scalar(
            "SELECT coalesce(sum(reading), 0) FROM json_each(?1) c JOIN sessions ON n = c.value ->> 0",
        )
        .bind(serde_json::to_string(&chain)?)
        .fetch_one(&mut *c)
        .await?)
    }

    /// What a stream begins with that goes on from the seq `after`: what the messages up to there cost,
    /// and with `now` the state the session is in.
    pub async fn before(&self, id: &str, after: u64, now: bool) -> Result<Event> {
        let reading = self.reading(id).await?;
        // Before a connection is held: many that begin at once would each hold one and wait for another.
        let state = if now { Some(self.session_state(id).await?) } else { None };
        let mut c = self.pool.acquire().await?;
        let chain = serde_json::to_string(&self.chain_of(&mut c, id).await?.unwrap_or_default())?;
        // A message is written as several lines, the last with its last count. One that may go on after
        // `after` is said by itself, so that a line of it there is known for the same.
        let latest = after.saturating_sub(MESSAGE_LINES) as i64;
        let spent = sqlx::query(
            "SELECT model, long, count(*) n, sum(i) i, sum(o) o, sum(r) r, sum(w) w, sum(h) h FROM (
               SELECT u.model, max(u.input) i, max(u.output) o, max(u.cache_read) r, max(u.cache_write) w,
                      max(u.cache_write_1h) h, max(u.input + u.cache_read + u.cache_write) > ?3 AS long
               FROM json_each(?1) c JOIN sessions a ON a.n = c.value ->> 0
               JOIN usage_messages u ON u.session_id = a.id AND u.seq <= c.value ->> 1 AND u.seq <= ?2
               GROUP BY u.message_id) GROUP BY model, long",
        )
        .bind(&chain)
        .bind(latest)
        .bind(LONG as i64)
        .fetch_all(&mut *c)
        .await?;
        let n = |r: &SqliteRow, c: &str| r.get::<i64, _>(c) as u64;
        let spent = spent.iter().map(|r| Spent {
            model: r.get("model"),
            messages: n(r, "n"),
            input: n(r, "i"),
            output: n(r, "o"),
            cache_read: n(r, "r"),
            cache_write: n(r, "w"),
            cache_write_1h: n(r, "h"),
            long: r.get("long"),
        });
        let mut said = vec![Body::Before(Before { spent: spent.collect(), reading })];
        said.extend(state.map(Body::State));
        let rows = sqlx::query(
            "SELECT u.* FROM json_each(?1) c JOIN sessions a ON a.n = c.value ->> 0
             JOIN usage_messages u ON u.session_id = a.id AND u.seq <= c.value ->> 1 AND u.seq > ?2 AND u.seq <= ?3
             ORDER BY u.seq",
        )
        .bind(&chain)
        .bind(latest)
        .bind(after.min(i64::MAX as u64) as i64)
        .fetch_all(&mut *c)
        .await?;
        said.extend(rows.iter().map(|r| {
            Body::Usage(Usage {
                message: r.get("message_id"),
                model: r.get("model"),
                effort: r.get("effort"),
                agent: r.get("agent"),
                input: n(r, "input"),
                output: n(r, "output"),
                cache_read: n(r, "cache_read"),
                cache_write: n(r, "cache_write"),
                cache_write_1h: n(r, "cache_write_1h"),
                ..Default::default()
            })
        }));
        let facts = said.into_iter().map(|body| Fact { body: Some(body) }).collect();
        Ok(Event { session: id.into(), seq: after, facts, ..Default::default() })
    }

    /// The seq a session's latest turn began at, 0 if it has had none.
    pub async fn latest_turn(&self, id: &str) -> Result<u64> {
        let seq: Option<i64> =
            sqlx::query_scalar("SELECT max(started) FROM turns WHERE session = (SELECT n FROM sessions WHERE id = ?1)")
                .bind(id)
                .fetch_one(&self.pool)
                .await?;
        Ok(seq.unwrap_or(0) as u64)
    }

    /// The seq of the event that has the facts of a record, among those the session reads.
    pub async fn seq_of_record(&self, id: &str, record: &str) -> Result<Option<u64>> {
        let mut c = self.pool.acquire().await?;
        let chain = self.chain_of(&mut c, id).await?.unwrap_or_default();
        for kind in [RecordKind::Line, RecordKind::Hook, RecordKind::Before, RecordKind::Agent] {
            if let Some(seq) = find(&mut c, &chain, kind as i32, record).await? {
                return Ok(Some(seq));
            }
        }
        Ok(None)
    }

    /// Whether a turn of the session that began at `since` or later runs, as far as the hub was told.
    pub async fn in_a_turn(&self, id: &str, since: u64) -> Result<bool> {
        Ok(sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM turns WHERE session = (SELECT n FROM sessions WHERE id = ?1)
             AND started >= ?2 AND ended IS NULL)",
        )
        .bind(id)
        .bind(since as i64)
        .fetch_one(&self.pool)
        .await?)
    }

    /// The turn that began last, and with `over` the last of those that ended; empty for none.
    pub async fn last_turn(&self, id: &str, over: bool) -> Result<String> {
        let turn: Option<String> = sqlx::query_scalar(
            "SELECT id FROM turns WHERE session = (SELECT n FROM sessions WHERE id = ?1) AND (ended IS NOT NULL OR NOT ?2)
             ORDER BY started DESC LIMIT 1",
        )
        .bind(id)
        .bind(over)
        .fetch_optional(&self.pool)
        .await?;
        Ok(turn.unwrap_or_default())
    }

    /// The first turn that began after `turn`, or of all when that is empty.
    pub async fn turn_after(&self, id: &str, turn: &str) -> Result<Option<String>> {
        Ok(sqlx::query_scalar(
            "SELECT id FROM turns t WHERE session = (SELECT n FROM sessions WHERE id = ?1) AND started > coalesce(
             (SELECT started FROM turns WHERE session = t.session AND id = ?2), -1) ORDER BY started LIMIT 1",
        )
        .bind(id)
        .bind(turn)
        .fetch_optional(&self.pool)
        .await?)
    }

    /// The turn that began before the latest, by which that one is waited for; empty for none.
    pub async fn turn_before_the_last(&self, id: &str) -> Result<String> {
        let turn: Option<String> = sqlx::query_scalar(
            "SELECT id FROM turns WHERE session = (SELECT n FROM sessions WHERE id = ?1)
             ORDER BY started DESC LIMIT 1 OFFSET 1",
        )
        .bind(id)
        .fetch_optional(&self.pool)
        .await?;
        Ok(turn.unwrap_or_default())
    }

    pub async fn has_turn(&self, id: &str, turn: &str) -> Result<bool> {
        Ok(sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM turns WHERE session = (SELECT n FROM sessions WHERE id = ?1) AND id = ?2)",
        )
        .bind(id)
        .bind(turn)
        .fetch_one(&self.pool)
        .await?)
    }

    /// The event that ended the first turn that did so and that began after `turn`, or, that being empty, the first
    /// after the seq `after`.
    pub async fn turn_end_after(&self, id: &str, after: u64, turn: &str) -> Result<Option<(Event, Ended)>> {
        let body: Option<(i64, Vec<u8>)> = sqlx::query_as(
            "SELECT id, body FROM events WHERE id = (SELECT t.session << 32 | t.ended FROM turns t
             WHERE t.session = (SELECT n FROM sessions WHERE id = ?1) AND CASE ?3 WHEN '' THEN t.ended > ?2 ELSE
             t.ended > 0 AND t.started > (SELECT started FROM turns WHERE session = t.session AND id = ?3) END
             ORDER BY t.ended LIMIT 1)",
        )
        .bind(id)
        .bind(after as i64)
        .bind(turn)
        .fetch_optional(&self.pool)
        .await?;
        let Some((at, body)) = body else { return Ok(None) };
        let event = Event { session: id.into(), seq: seq_of(at), ..Event::decode(body.as_slice())? };
        let ended = event.facts.iter().find_map(|f| match &f.body {
            Some(Body::Turn(Turn { ended: Some(e), .. })) => Some(e.clone()),
            _ => None,
        });
        Ok(ended.map(|e| (event, e)))
    }

    /// Ends the turns a session still runs as far as the hub was told, for one its node no longer has:
    /// nobody else will.
    pub async fn end_turns(&self, node_id: &str, id: &str, now_ms: i64) -> Result<Vec<Stored>> {
        let open: Vec<String> = sqlx::query_scalar(
            "SELECT id FROM turns WHERE session = (SELECT n FROM sessions WHERE id = ?1) AND ended IS NULL",
        )
        .bind(id)
        .fetch_all(&self.pool)
        .await?;
        let ended = Ended { reason: Reason::Ended.into(), ..Default::default() };
        let end = |turn| Fact { body: Some(Body::Turn(Turn { id: turn, ended: Some(ended.clone()) })) };
        let facts: Vec<Fact> = open.into_iter().map(end).collect();
        if facts.is_empty() {
            return Ok(Vec::new());
        }
        self.said(node_id, id, now_ms, facts).await
    }

    /// Stores what the hub itself, or a node beside its events, says of a session.
    pub async fn said(&self, node_id: &str, id: &str, time_ms: i64, facts: Vec<Fact>) -> Result<Vec<Stored>> {
        let event = Event { session: id.into(), time_ms, facts, ..Default::default() };
        self.ingest(node_id, vec![Arrival { event, ..Default::default() }]).await
    }

    /// Stores a request that an app puts, with who it is and until when it stays: whoever sees it can answer it.
    pub async fn asked_by(
        &self,
        node_id: &str,
        id: &str,
        now_ms: i64,
        r: Request,
        by: (&str, i64),
    ) -> Result<Vec<Stored>> {
        let facts = vec![Fact { body: Some(Body::Request(r)) }];
        let event = Event { session: id.into(), time_ms: now_ms, facts, ..Default::default() };
        self.ingest_of(node_id, vec![Arrival { event, ..Default::default() }], Some(by)).await
    }

    /// A prompt that was sent to a session which takes it as another session's message: when it
    /// arrives it is what the person asked.
    pub async fn note_sent(&self, id: &str, text: &str, photos: bool, now_ms: i64) -> Result<i64> {
        let done = sqlx::query("INSERT INTO sent_prompts (session_id, text, time_ms, photos) VALUES (?1, ?2, ?3, ?4)")
            .bind(id)
            .bind(text.trim())
            .bind(now_ms)
            .bind(photos)
            .execute(&self.pool)
            .await?;
        Ok(done.last_insert_rowid())
    }

    pub async fn forget_sent(&self, note: i64) -> Result<()> {
        sqlx::query("DELETE FROM sent_prompts WHERE rowid = ?1").bind(note).execute(&self.pool).await?;
        Ok(())
    }
}

pub(crate) async fn decided(c: &mut SqliteConnection, id: &str, by: &str, decision: &str) -> Result<()> {
    sqlx::query("UPDATE requests SET by = ?2, decision = ?3 WHERE id = ?1")
        .bind(id)
        .bind(by)
        .bind(decision)
        .execute(c)
        .await?;
    Ok(())
}

/// Whether a fork has a fact of its parent's too: the conversation, and not what the parent waited for, had
/// queued or was called.
fn is_inherited(body: &mut Body) -> bool {
    match body {
        Body::Item(_) | Body::Usage(_) | Body::Turn(_) => true,
        Body::State(s) => {
            *s = State { context: s.context, model: s.model.take(), effort: s.effort.take(), ..Default::default() };
            *s != State::default()
        }
        // Its parent's agents do not work in it.
        Body::Agent(_) | Body::AtWork(_) => false,
        Body::Request(_) | Body::Closed(_) | Body::Before(_) => false,
    }
}

/// Whether an agent's end is told to whoever started it: its own lines say an error with its words.
fn is_told_end(a: &Agent) -> bool {
    a.error.is_empty() && !matches!(a.state(), AgentState::Unspecified | AgentState::Working | AgentState::Limit)
}

/// Whether an item came over the messaging socket or from another session, as far as its harness can tell.
pub(crate) fn is_posted(i: &Item) -> bool {
    i.message.as_ref().is_some_and(|m| m.from() == From::Session)
}

/// Takes a message for a prompt of the person's.
pub(crate) fn make_prompt(i: &mut Item) {
    (i.role, i.message) = (Role::User.into(), None);
}

/// The agent in whose conversation an event is; empty for the session's own.
pub(crate) fn thread(e: &Event) -> String {
    let whose = |f: &Fact| match &f.body {
        Some(Body::Item(i)) => Some(i.parent.clone()),
        Some(Body::Usage(u)) => Some(u.agent.clone()),
        _ => None,
    };
    e.facts.iter().filter_map(whose).find(|a| !a.is_empty()).unwrap_or_default()
}

/// Where the line `name` is in what session `n` reads.
pub(crate) async fn line_along(c: &mut SqliteConnection, n: i64, name: &str) -> Result<Option<u64>> {
    let chain = chain(c, n).await?;
    find(c, &chain, RecordKind::Line as i32, name).await
}

/// Whether a record is held along a line of descent, at or before each point.
async fn known(c: &mut SqliteConnection, chain: &Chain, kind: i32, name: &str) -> Result<bool> {
    Ok(find(c, chain, kind, name).await?.is_some())
}

pub(crate) async fn find(c: &mut SqliteConnection, chain: &Chain, kind: i32, name: &str) -> Result<Option<u64>> {
    for (n, upto) in chain {
        let at: Option<i64> =
            sqlx::query_scalar("SELECT id FROM records WHERE id >> 32 = ?1 AND kind = ?2 AND name = ?3")
                .bind(n)
                .bind(kind)
                .bind(name)
                .fetch_optional(&mut *c)
                .await?;
        if let Some(seq) = at.map(seq_of).filter(|seq| seq <= upto) {
            return Ok(Some(seq));
        }
    }
    Ok(None)
}

/// What of an event is searched: its prompts and replies.
pub(crate) fn words_of(e: &Event) -> Vec<&str> {
    let bodies = e.facts.iter().filter_map(|f| f.body.as_ref());
    let said = bodies.filter_map(|b| if let Body::Item(i) = b { Some(i) } else { None });
    let words = said.filter(|i| matches!(i.role(), Role::User | Role::Assistant)).map(|i| i.text.as_str());
    words.filter(|t| !t.is_empty()).collect()
}

impl<'a> Batch<'a> {
    pub(crate) fn new(c: &'a mut SqliteConnection, node_id: &'a str) -> Self {
        Self { c, node_id, hears_ms: None, news: false, asker: None, open: HashMap::new() }
    }

    /// A session changed by who opened it, to be written with the rest.
    pub(crate) fn put(&mut self, s: Open) {
        self.open.insert(s.id.clone(), Some(s));
    }

    /// Who decided a request and how, for the fact that closes it.
    pub(crate) async fn decided(&mut self, id: &str, by: &str, decision: &str) -> Result<()> {
        decided(self.c, id, by, decision).await
    }

    pub(crate) async fn take(&mut self, a: Arrival) -> Result<Option<Stored>> {
        let id = a.event.session.clone();
        if !self.open.contains_key(&id) {
            let open = self.open(&id, a.event.time_ms).await?;
            self.open.insert(id.clone(), open);
        }
        let Some(mut s) = self.open.get_mut(&id).and_then(Option::take) else { return Ok(None) };
        let stored = self.store(&mut s, a).await;
        self.open.insert(id, Some(s));
        stored
    }

    pub(crate) async fn open(&mut self, id: &str, now_ms: i64) -> Result<Option<Open>> {
        if !crate::db::may_name(self.c, self.node_id, id).await? {
            tracing::warn!(session = %id, node = %self.node_id, "events of another node's session are left out");
            return Ok(None);
        }
        // An event may come before its session is heard of, as when the hub lost its database.
        sqlx::query(
            "INSERT INTO sessions (id, node_id, harness, harness_session, cwd, transcript_path, launch, pid,
                                   account_label, status, started_ms, ended_ms)
             VALUES (?1, ?2, '', '', '', '', '', 0, '', '', ?3, ?3) ON CONFLICT DO NOTHING",
        )
        .bind(id)
        .bind(self.node_id)
        .bind(now_ms)
        .execute(&mut *self.c)
        .await?;
        let r = sqlx::query(
            "SELECT n, last_seq, upto, lines, title, title_source, git_branch, parent_id, first_prompt,
                    last_reply, model, effort, last_turn, state, forked_at, thinned_ms, work,
                    ended_ms IS NOT NULL AND harness <> '' AS over FROM sessions WHERE id = ?1",
        )
        .bind(id)
        .fetch_one(&mut *self.c)
        .await?;
        let n = r.get("n");
        Ok(Some(Open {
            n,
            id: id.to_string(),
            chain: chain(self.c, n).await?,
            last_seq: r.get::<i64, _>("last_seq").max(r.get("upto")) as u64,
            lines: r.get("lines"),
            title: (r.get("title"), r.get("title_source")),
            branch: r.get("git_branch"),
            parent: r.get("parent_id"),
            forked: r.get::<i64, _>("forked_at") > 0,
            thinned_ms: r.get("thinned_ms"),
            given: 0,
            first_prompt: r.get("first_prompt"),
            last_reply: r.get("last_reply"),
            model: r.get("model"),
            effort: r.get("effort"),
            last_turn: Some(LastTurn::decode(r.get::<&[u8], _>("last_turn"))?).filter(|t| t.ended_ms > 0),
            state: State::decode(r.get::<&[u8], _>("state"))?,
            counted: false,
            agents: Touched::default(),
            work: Work::read(r.get("work")),
            worked: false,
            over: r.get("over"),
        }))
    }

    async fn store(&mut self, s: &mut Open, a: Arrival) -> Result<Option<Stored>> {
        let Arrival { mut event, record, .. } = a;
        if let Some(r) = &record
            && (event.time_ms <= s.thinned_ms || known(self.c, &s.chain, r.kind, &r.id).await?)
        {
            return Ok(None);
        }
        event.from_record = record.as_ref().map(|r| r.id.clone()).unwrap_or_default();
        event.seq = s.last_seq + 1;
        let mut stored = Stored { node_id: self.node_id.into(), ..Default::default() };
        let mut facts = Vec::with_capacity(event.facts.len());
        for mut f in std::mem::take(&mut event.facts) {
            let new = match &mut f.body {
                Some(Body::Item(i)) => {
                    self.origin(s, i, event.time_ms).await?;
                    true
                }
                Some(Body::Usage(_) | Body::Agent(_) | Body::AtWork(_)) => true,
                Some(Body::Turn(t)) => {
                    if let Some(end) = &mut t.ended {
                        end.at_quota = refused_at(self.c, &s.id, &end.error).await?;
                    }
                    let new = self.turn(s, t, &event, &mut stored).await?;
                    // It was of the turn before, whose node may have died with it.
                    if new && s.state.unanswered.take().is_some() {
                        stored.shown = true;
                    }
                    new
                }
                Some(Body::State(state)) => self.state(s, state, event.time_ms, &mut stored).await?,
                Some(Body::Request(r)) => self.request(s, r, event.time_ms).await?,
                Some(Body::Closed(c)) => self.closed(s, c, event.time_ms).await?,
                Some(Body::Before(_)) | None => false,
            };
            if new {
                facts.push(f);
            }
        }
        if facts.is_empty() && record.is_none() {
            return Ok(None);
        }
        event.facts = facts;
        s.last_seq = event.seq;
        let at = place(s.n, event.seq);
        let body = Event { session: String::new(), seq: 0, ..event.clone() }.encode_to_vec();
        sqlx::query("INSERT INTO events (id, time_ms, body, agent) VALUES (?1, ?2, ?3, ?4)")
            .bind(at)
            .bind(event.time_ms)
            .bind(body)
            .bind(thread(&event))
            .execute(&mut *self.c)
            .await?;
        if let Some(r) = &record {
            sqlx::query("INSERT INTO records (id, kind, name, body) VALUES (?1, ?2, ?3, ?4)")
                .bind(at)
                .bind(r.kind)
                .bind(&r.id)
                .bind(&r.body)
                .execute(&mut *self.c)
                .await?;
            s.lines += i64::from(r.kind() == RecordKind::Line);
        }
        // What a reply was is told with its turn's end, and by itself when it comes after the session's.
        let shows = |s: &Open| {
            let reply = s.over.then(|| s.last_reply.clone());
            (s.model.clone(), s.effort.clone(), s.first_prompt.clone(), s.last_turn.clone(), reply)
        };
        let shown = shows(s);
        self.derive(s, &event).await?;
        stored.shown |= shown != shows(s);
        if self.news {
            self.work(s, &event, &stored).await?;
        }
        stored.event = event;
        Ok(Some(stored))
    }

    /// A message from another session that is a prompt of the hub's own is what the person asked. Short words
    /// are said by others too, so it is one with the very words of a prompt sent to this session within the
    /// day before, and each prompt is one message. Should both come, which is which may be swapped, and as
    /// many count as asked.
    async fn origin(&mut self, s: &Open, i: &mut Item, time_ms: i64) -> Result<()> {
        if !is_posted(i) {
            return Ok(());
        }
        let sent: Option<i64> = sqlx::query_scalar(
            "SELECT rowid FROM sent_prompts WHERE session_id = ?1 AND time_ms - ?4 <= ?3 AND ?3 < time_ms + ?5
             AND (text = ?2 OR photos AND substr(?2, 1, length(text) + 1) = text || char(10)) ORDER BY rowid LIMIT 1",
        )
        .bind(&s.id)
        .bind(i.text.trim())
        .bind(time_ms)
        .bind(CLOCKS_MS)
        .bind(SENT_MS)
        .fetch_optional(&mut *self.c)
        .await?;
        if let Some(row) = sent {
            sqlx::query("DELETE FROM sent_prompts WHERE rowid = ?1").bind(row).execute(&mut *self.c).await?;
            make_prompt(i);
        }
        Ok(())
    }

    /// Whether what is said of a turn is new. One a harness gave no id has one of its place.
    async fn turn(&mut self, s: &Open, t: &mut Turn, e: &Event, stored: &mut Stored) -> Result<bool> {
        if t.id.is_empty() && t.ended.is_some() {
            let open: Option<String> = sqlx::query_scalar(
                "SELECT id FROM turns WHERE session = ?1 AND ended IS NULL ORDER BY started DESC LIMIT 1",
            )
            .bind(s.n)
            .fetch_optional(&mut *self.c)
            .await?;
            t.id = open.unwrap_or_default();
        }
        if t.id.is_empty() {
            t.id = format!("#{}", e.seq);
        }
        let row: Option<(i64, Option<i64>, bool)> =
            sqlx::query_as("SELECT started_ms, ended, early FROM turns WHERE session = ?1 AND id = ?2")
                .bind(s.n)
                .bind(&t.id)
                .fetch_optional(&mut *self.c)
                .await?;
        let Some(ended) = &t.ended else {
            if row.is_none() {
                self.write_turn(s, &t.id, e, None, false).await?;
            }
            return Ok(row.is_none());
        };
        match row {
            Some((_, Some(_), false)) => return Ok(false),
            // Where it was first said to end is what somebody waited for.
            Some((_, Some(_), true)) => self.write_turn(s, &t.id, e, None, ended.maybe_early).await?,
            row => {
                stored.turn_began_ms = Some(row.map_or(0, |r| r.0));
                stored.shown = true;
                self.write_turn(s, &t.id, e, Some(e.seq), ended.maybe_early).await?;
            }
        }
        Ok(true)
    }

    async fn write_turn(&mut self, s: &Open, id: &str, e: &Event, ended: Option<u64>, early: bool) -> Result<()> {
        sqlx::query(
            "INSERT INTO turns (session, id, started, started_ms, ended, early) VALUES (?1, ?2, ?3, ?4, ?5, ?6)
             ON CONFLICT (session, id) DO UPDATE SET ended = coalesce(ended, excluded.ended), early = excluded.early",
        )
        .bind(s.n)
        .bind(id)
        .bind(e.seq as i64)
        .bind(e.time_ms)
        .bind(ended.map(|seq| seq as i64))
        .bind(early)
        .execute(&mut *self.c)
        .await?;
        Ok(())
    }

    /// Takes off a patch what the session has already; whether something is left.
    async fn state(&mut self, s: &mut Open, p: &mut State, time_ms: i64, stored: &mut Stored) -> Result<bool> {
        let title = p.title.as_ref().map(|t| (t.text.clone(), t.source.clone()));
        match title {
            // Its lines name none, which is not to say that it has none.
            Some((text, _)) if text.is_empty() && s.forked => p.title = None,
            Some(title) if title != s.title => {
                sqlx::query("INSERT OR REPLACE INTO search_title (rowid, title, cwd) SELECT n, ?2, cwd FROM sessions WHERE n = ?1")
                    .bind(s.n)
                    .bind(&title.0)
                    .execute(&mut *self.c)
                    .await?;
                (s.title, stored.shown) = (title, true);
            }
            _ => p.title = None,
        }
        // Where it began, and that once.
        if let Some(mut at) = p.checkout.take().filter(|at| repository::is_dir(&at.top)) {
            if !repository::is_name(&at.remote) {
                at.remote.clear();
            }
            let place = Place {
                node: self.node_id.into(),
                remote: at.remote.clone(),
                top: at.top.clone(),
                ..Default::default()
            };
            if Db::began_in(self.c, &s.id, &place).await? {
                (p.checkout, stored.shown) = (Some(at), true);
            }
        }
        match &p.branch {
            Some(b) if *b != s.branch => (s.branch, stored.shown) = (b.clone(), true),
            _ => p.branch = None,
        }
        // Whom it inherits from is the hub's own record.
        if s.chain.len() > 1 || s.forked {
            p.parent = None;
        }
        // Of another node's session it is not told by what name the hub knows that.
        if let Some(own) = &p.parent {
            let known: Option<String> = sqlx::query_scalar(
                "SELECT id FROM sessions WHERE node_id = ?1 AND harness_session = ?2 AND n <> ?3 LIMIT 1",
            )
            .bind(self.node_id)
            .bind(own)
            .bind(s.n)
            .fetch_optional(&mut *self.c)
            .await?;
            let parent = known.or_else(|| Some(own.clone()).filter(|own| is_id(own))).unwrap_or_default();
            if parent == s.parent {
                p.parent = None;
            } else {
                (s.parent, stored.shown) = (parent, true);
            }
        }
        let now = &mut s.state;
        now.context = p.context.or(now.context);
        now.queue = p.queue.clone().or(now.queue.take());
        now.model = p.model.clone().or(now.model.take());
        now.effort = p.effort.clone().or(now.effort.take());
        now.ended_ms = p.ended_ms.or(now.ended_ms);
        // Said at every start, and mostly the same.
        match &p.unfollowed {
            Some(u) if *u != now.unfollowed.clone().unwrap_or_default() => {
                (now.unfollowed, stored.shown) = (Some(u.clone()), true);
            }
            _ => p.unfollowed = None,
        }
        let is = now.unanswered.clone().unwrap_or_default();
        if let Some(u) = &mut p.unanswered {
            // Its words again, as a node could be told anything; and how long it is by the node's clock, up to now by ours.
            let quiet = (time_ms - u.since_ms).clamp(0, DAY_MS);
            u.since_ms = if u.since_ms > 0 { now_ms() - quiet } else { 0 };
            u.why = shortly(&u.why);
        }
        match &p.unanswered {
            Some(u) if (u.since_ms > 0) != (is.since_ms > 0) || u.why != is.why => {
                (now.unanswered, stored.shown) = (Some(u.clone()).filter(|u| u.since_ms > 0), true);
            }
            _ => p.unanswered = None,
        }
        Ok(*p != State::default())
    }

    async fn request(&mut self, s: &Open, r: &Request, time_ms: i64) -> Result<bool> {
        if !is_id(&r.id) {
            tracing::warn!(node = %self.node_id, "a request whose id is none is left out");
            return Ok(false);
        }
        let (asked_by, closes_ms) = self.asker.unwrap_or_default();
        let done = sqlx::query(
            "INSERT INTO requests (id, node_id, session_id, kind, tool, input, created_ms, asked_by, closes_ms)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9) ON CONFLICT DO NOTHING",
        )
        .bind(&r.id)
        .bind(self.node_id)
        .bind(&s.id)
        .bind(r.kind().as_str_name())
        .bind(&r.tool)
        .bind(&r.input_json)
        .bind(time_ms)
        .bind(asked_by)
        .bind(closes_ms)
        .execute(&mut *self.c)
        .await?;
        Ok(done.rows_affected() == 1)
    }

    /// Closes a request of the session, and puts who decided it on the fact: whom the hub knows of, or its node, for
    /// one that was decided at the machine. Of one that was gone when the node came back its node says how it ended.
    async fn closed(&mut self, s: &Open, c: &mut RequestClosed, now_ms: i64) -> Result<bool> {
        let row: Option<(String, String)> = sqlx::query_as(
            "UPDATE requests SET closed_ms = ?2, reason = ?3,
               decision = CASE by WHEN '' THEN ?6 ELSE decision END, by = CASE by WHEN '' THEN ?5 ELSE by END
             WHERE id = ?1 AND session_id = ?4 AND (closed_ms IS NULL OR reason = ?7 AND ?3 <> ?7) RETURNING by, decision",
        )
        .bind(&c.id)
        .bind(now_ms)
        .bind(c.reason().as_str_name())
        .bind(&s.id)
        .bind(&c.by)
        .bind(&c.decision)
        .bind(CloseReason::Unspecified.as_str_name())
        .fetch_optional(&mut *self.c)
        .await?;
        let Some((by, decision)) = row else { return Ok(false) };
        (c.by, c.decision) = (by, decision);
        Ok(true)
    }

    /// Keeps what queries ask of an event's items and usage.
    pub(crate) async fn derive(&mut self, s: &mut Open, e: &Event) -> Result<()> {
        let (words, mut asked, mut reply) = (words_of(e), None, Vec::new());
        self.of_agents(s, e).await?;
        for body in e.facts.iter().filter_map(|f| f.body.as_ref()) {
            match body {
                Body::Usage(Usage { model, effort, agent, .. }) if agent.is_empty() && !model.starts_with('<') => {
                    s.runs_on(Some(model), Some(effort).filter(|e| !e.is_empty()));
                }
                Body::State(state) => s.runs_on(state.model.as_ref(), state.effort.as_ref()),
                Body::Turn(Turn { ended: Some(end), .. }) => {
                    let ended = LastTurn {
                        reason: end.reason,
                        error: end.error.clone(),
                        ended_ms: e.time_ms,
                        at_quota: end.at_quota.clone(),
                    };
                    s.last_turn = Some(ended);
                }
                _ => {}
            }
            match body {
                Body::Usage(u) => self.usage(s, u, e).await?,
                Body::Item(i) if i.text.is_empty() || !i.parent.is_empty() => {}
                Body::Item(i) if i.role() == Role::User => asked = Some((i, 0)),
                Body::Item(i) if i.message.as_ref().is_some_and(|m| m.from() == From::Session) => asked = Some((i, 1)),
                Body::Item(i) if i.message.as_ref().is_some_and(|m| m.from() == From::Agent) => asked = Some((i, 2)),

                Body::Item(i) if i.role() == Role::Assistant => reply.push(i.text.as_str()),
                // What a list shows of a turn the API refused.
                Body::Turn(Turn { ended: Some(end), .. }) if !end.error.is_empty() => reply.push(&end.error),
                _ => {}
            }
        }
        if !words.is_empty() {
            sqlx::query("INSERT INTO search_text (rowid, body) VALUES (?1, ?2)")
                .bind(place(s.n, e.seq))
                .bind(words.join("\n"))
                .execute(&mut *self.c)
                .await?;
        }
        if !reply.is_empty() {
            s.last_reply = opening(&reply.join("\n\n"), REPLY_CHARS);
        }
        if let Some((i, sent)) = asked {
            if s.first_prompt.is_empty() && sent == 0 {
                s.first_prompt = i.text.chars().take(PROMPT_CHARS).collect();
            }
            // One that came during a turn is part of that.
            if e.seq <= s.given || i.joined {
                return Ok(());
            }
            sqlx::query(
                "INSERT OR IGNORE INTO session_prompts (node_id, session_id, line_id, time_ms, peer)
                 VALUES (?1, ?2, ?3, ?4, ?5)",
            )
            .bind(self.node_id)
            .bind(&s.id)
            .bind(if e.from_record.is_empty() { &i.id } else { &e.from_record })
            .bind(e.time_ms)
            .bind(sent)
            .execute(&mut *self.c)
            .await?;
        }
        Ok(())
    }

    /// Moves on what the session works on by an event, whose facts are kept already.
    async fn work(&mut self, s: &mut Open, e: &Event, stored: &Stored) -> Result<()> {
        let was = s.work.clone();
        for body in e.facts.iter().filter_map(|f| f.body.as_ref()) {
            match body {
                Body::Turn(Turn { ended: None, .. }) => {
                    if s.work.waits() {
                        // What was over long before it began has no part in it.
                        let (at_work, left_ms) = agents::kept(self.c, s.n, self.hears_ms).await?.left(e.time_ms);
                        s.work.passes(e.time_ms, at_work, left_ms);
                    }
                    s.work.begins(e.time_ms);
                }
                // Its first end is the one that counts.
                Body::Turn(Turn { ended: Some(end), .. }) => {
                    let Some(began_ms) = stored.turn_began_ms else { continue };
                    let at_work = agents::kept(self.c, s.n, self.hears_ms).await?.left(e.time_ms).0;
                    s.work.ends(end.reason(), e.time_ms, &end.error, began_ms, at_work);
                }
                Body::State(State { ended_ms: Some(_), .. }) => s.work.is_gone(),
                Body::Item(i) if !i.parent.is_empty() => {}
                Body::Item(i) => {
                    let from = i.message.as_ref().map(|m| m.from());
                    let asks = i.role() == Role::User || from == Some(From::Session);
                    match i.joined {
                        true if asks => s.work.joins(e.time_ms),
                        true => {}
                        false => s.work.opens(from == Some(From::Agent)),
                    }
                }
                // An end that brings no report, as after a limit.
                Body::Agent(a) if is_told_end(a) => s.work.opens(true),
                // One that this turn started: whatever began it is past.
                Body::Agent(a) if a.state() == AgentState::Working => s.work.starts(a.since_ms),
                _ => {}
            }
        }
        if s.over {
            s.work.is_gone();
        }
        s.worked |= s.work != was;
        Ok(())
    }

    /// Keeps what an event says of the session's agents.
    async fn of_agents(&mut self, s: &mut Open, e: &Event) -> Result<()> {
        let bodies = || e.facts.iter().filter_map(|f| f.body.as_ref());
        let ended = |b: &Body| matches!(b, Body::State(State { ended_ms: Some(_), .. }));
        let reports = |b: &Body| matches!(b, Body::Item(Item { message: Some(m), .. }) if m.report);
        let tells = |b: &Body| ended(b) || reports(b) || matches!(b, Body::Agent(_) | Body::AtWork(_));
        if !bodies().any(tells) && thread(e).is_empty() {
            return Ok(());
        }
        if s.agents.was.is_none() {
            s.agents.was = Some(agents::kept(self.c, s.n, self.hears_ms).await?.busy(now_ms()));
        }
        for body in bodies() {
            if let Body::Item(i) = body {
                s.agents.ids.extend(agents::reports(self.c, s.n, i, e.time_ms).await?);
            }
            let of = match body {
                Body::Agent(a) => {
                    // The record of the file about an agent has its name.
                    let beside = !a.id.is_empty() && e.from_record == a.id;
                    agents::said(self.c, s.n, a, beside).await?
                }
                Body::Item(i) if !i.parent.is_empty() => agents::did(self.c, s.n, i, e.time_ms).await?,
                Body::Usage(u) if !u.agent.is_empty() => Some(u.agent.clone()),
                Body::AtWork(AtWork { agents }) => {
                    agents::listed(self.c, s.n, agents, e.time_ms).await?;
                    None
                }
                Body::State(State { ended_ms: Some(at), .. }) => {
                    agents::gone(self.c, s.n, *at).await?;
                    None
                }
                _ => None,
            };
            s.agents.ids.extend(of);
        }
        Ok(())
    }

    /// Puts what is new of each session's agents, whole, on the last event of it that is told of.
    async fn agents(&mut self, out: &mut [Stored]) -> Result<()> {
        for s in self.open.values_mut().flatten() {
            let Some(was) = s.agents.was.take() else { continue };
            let Some(last) = out.iter_mut().rfind(|o| o.event.session == s.id) else { continue };
            let mut ids = std::mem::take(&mut s.agents.ids);
            let kept = agents::kept(self.c, s.n, self.hears_ms).await?;
            let now = kept.busy(now_ms());
            last.shown |= now != was;
            // One that ended with its session, or was not listed, is new though nothing named it.
            ids.extend(was.into_iter().filter(|(id, state)| now.get(id) != Some(state)).map(|(id, _)| id));
            let new = kept.whole(self.c, s.n, Some(&ids), now_ms()).await?;
            last.agents = new.into_iter().map(|s| s.agent).collect();
        }
        Ok(())
    }

    async fn usage(&mut self, s: &mut Open, u: &Usage, e: &Event) -> Result<()> {
        s.counted = true;
        sqlx::query(
            "INSERT INTO usage_messages (node_id, session_id, message_id, seq, copy, time_ms, model, effort, agent,
                                         input, output, cache_read, cache_write, tool_uses, request_id, cache_write_1h)
             VALUES (?1, ?2, ?3, ?4, EXISTS (SELECT 1 FROM usage_messages WHERE message_id = ?3 AND session_id <> ?2),
                     ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15)
             ON CONFLICT (session_id, message_id) DO UPDATE SET
               tool_uses = tool_uses + excluded.tool_uses,
               -- the last line of a message has its final count
               output = max(output, excluded.output),
               request_id = CASE WHEN request_id = '' THEN excluded.request_id ELSE request_id END",
        )
        .bind(self.node_id)
        .bind(&s.id)
        .bind(&u.message)
        .bind(e.seq as i64)
        .bind(e.time_ms)
        .bind(&u.model)
        .bind(&u.effort)
        .bind(&u.agent)
        .bind(u.input as i64)
        .bind(u.output as i64)
        .bind(u.cache_read as i64)
        .bind(u.cache_write as i64)
        .bind(u.tool_uses)
        .bind(&u.request)
        .bind(u.cache_write_1h as i64)
        .execute(&mut *self.c)
        .await?;
        Ok(())
    }

    /// Writes what the batch changed of each session.
    pub(crate) async fn close(self) -> Result<()> {
        for s in self.open.into_values().flatten() {
            sqlx::query(
                "UPDATE sessions SET last_seq = ?2, lines = ?3, title = ?4, title_source = ?5, git_branch = ?6,
                                     parent_id = ?7, first_prompt = ?8, last_reply = ?9, state = ?10, model = ?11,
                                     effort = ?12, last_turn = ?13 WHERE n = ?1",
            )
            .bind(s.n)
            .bind(s.last_seq as i64)
            .bind(s.lines)
            .bind(&s.title.0)
            .bind(&s.title.1)
            .bind(&s.branch)
            .bind(&s.parent)
            .bind(&s.first_prompt)
            .bind(&s.last_reply)
            .bind(s.state.encode_to_vec())
            .bind(&s.model)
            .bind(&s.effort)
            .bind(s.last_turn.as_ref().map(Message::encode_to_vec).unwrap_or_default())
            .execute(&mut *self.c)
            .await?;
            if s.worked {
                finished::write(self.c, s.n, &s.work).await?;
            }
            if s.counted {
                add_up(self.c, s.n, &s.chain).await?;
            }
        }
        Ok(())
    }
}

/// Puts what the messages a session reads cost on its row, by model and by whether their prompts were long.
pub(crate) async fn add_up(c: &mut SqliteConnection, n: i64, chain: &Chain) -> Result<()> {
    sqlx::query(
        "UPDATE sessions SET usage = (
           SELECT json_group_array(json_object('model', model, 'long', long, 'messages', n, 'input_tokens', i,
                  'output_tokens', o, 'cache_read_input_tokens', r, 'cache_creation_input_tokens', w,
                  'ephemeral_1h_input_tokens', h))
           FROM (SELECT model, long, count(*) n, sum(i) i, sum(o) o, sum(r) r, sum(w) w, sum(h) h FROM (
                 SELECT u.model, max(u.input) i, max(u.output) o, max(u.cache_read) r, max(u.cache_write) w,
                        max(u.cache_write_1h) h, max(u.input + u.cache_read + u.cache_write) > ?3 AS long
                 FROM json_each(?2) c JOIN sessions a ON a.n = c.value ->> 0
                 JOIN usage_messages u ON u.session_id = a.id AND u.seq <= c.value ->> 1
                 GROUP BY u.message_id) GROUP BY model, long)) WHERE n = ?1",
    )
    .bind(n)
    .bind(serde_json::to_string(chain)?)
    .bind(LONG as i64)
    .execute(c)
    .await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::testing::put;
    use super::*;
    use saarthi_proto::event::v1::Session;
    use saarthi_proto::event::v2::{Checkout, Context, Title, Unanswered};
    use serde_json::json;

    async fn hub() -> (tempfile::TempDir, Db, String) {
        let dir = tempfile::tempdir().unwrap();
        let db = Db::open(&dir.path().join("hub.db")).await.unwrap();
        let (node, _) = db.register_node("n", "0", 1).await.unwrap();
        let s = Session { id: "s".into(), harness: "h".into(), cwd: "/w".into(), started_ms: 1, ..Default::default() };
        db.store_session(&node, &s).await.unwrap();
        (dir, db, node)
    }

    fn turn(id: &str, ended: Option<(Reason, &str, bool)>) -> Fact {
        let ended = ended.map(|(reason, reply, maybe_early)| Ended {
            reason: reason.into(),
            reply: reply.into(),
            maybe_early,
            ..Default::default()
        });
        Fact { body: Some(Body::Turn(Turn { id: id.into(), ended })) }
    }

    fn arrival(link_seq: u64, facts: Vec<Fact>) -> Arrival {
        Arrival {
            link_seq,
            event: Event { session: "s".into(), time_ms: 5, facts, ..Default::default() },
            record: None,
        }
    }

    /// That a model does not answer is of the turn at work, by the hub's clock whatever the node's says, and in words that the
    /// hub has looked at itself.
    #[tokio::test]
    async fn that_a_model_does_not_answer_is_over_with_its_turn() {
        let (_dir, db, node) = hub().await;
        let is = async || {
            let id = db.session(&node, "s").await.unwrap().unwrap().id;
            db.sessions_of(&[id]).await.unwrap().remove(0).unanswered
        };
        // By a clock that is a year ahead, or behind: silent for three minutes as it was said.
        let quiet = |now_ms: i64, since_ms: i64, why: &str| {
            let u = Unanswered { since_ms, why: why.into() };
            let fact = Fact { body: Some(Body::State(State { unanswered: Some(u), ..Default::default() })) };
            (now_ms, vec![fact])
        };
        let say = async |(at, facts): (i64, Vec<Fact>)| db.said(&node, "s", at, facts).await.unwrap();
        for year in [365 * DAY_MS, -365 * DAY_MS] {
            say((5, vec![turn(&format!("t{year}"), None)])).await;
            let then = now_ms() + year;
            assert!(say(quiet(then, then - 180_000, "")).await.remove(0).shown);
            let since = is().await.unwrap().since_ms;
            assert!((now_ms() - since - 180_000).abs() < 5_000, "{}", now_ms() - since);
            assert!(say(quiet(then, then - 180_000, "")).await.is_empty(), "the same is no news");
        }
        say(quiet(9 * DAY_MS, 1, "x")).await;
        assert!(now_ms() - is().await.unwrap().since_ms <= DAY_MS + 5_000);
        say(quiet(180_005, 5, &format!("sk-secret {}", "long ".repeat(99)))).await;
        let why = is().await.unwrap().why;
        assert!(why.starts_with("… long") && why.chars().count() <= 121, "{why}");
        // It answers again.
        assert!(say(quiet(6, 0, "")).await.remove(0).shown);
        assert_eq!(is().await, None);
        // A node that died with it says nothing more: the turn's end takes it, and the next turn does.
        say(quiet(180_005, 5, "")).await;
        say((7, vec![turn("t2", Some((Reason::Killed, "", false)))])).await;
        assert_eq!(is().await, None);
        say(quiet(180_005, 5, "")).await;
        assert!(is().await.is_some());
        say((8, vec![turn("t3", None)])).await;
        assert_eq!(is().await, None);
    }

    /// A reply that comes after its session's end has no turn's end to be told with.
    #[tokio::test]
    async fn the_last_words_of_a_session_that_ended_are_told_of() {
        let (_dir, db, node) = hub().await;
        let says = async |id: &str, role: Role| {
            let item = Item { id: id.into(), role: role.into(), text: id.into(), ..Default::default() };
            db.said(&node, "s", 5, vec![Fact { body: Some(Body::Item(item)) }]).await.unwrap().remove(0).shown
        };
        assert!(says("ask", Role::User).await, "what it is about is new");
        assert!(!says("reply", Role::Assistant).await, "its turn's end is to come");
        let over = Session { ended_ms: Some(9), ..db.session(&node, "s").await.unwrap().unwrap() };
        db.store_session(&node, &over).await.unwrap();
        assert!(says("last", Role::Assistant).await);
    }

    /// What a client is told where its stream begins: what came before it by model, but for the messages
    /// that may go on after, which it is to know again.
    #[tokio::test]
    async fn a_stream_begins_with_what_the_messages_before_it_cost() {
        let (_dir, db, node) = hub().await;
        let usage = |message: String, output| {
            Body::Usage(Usage { message, model: "m".into(), input: 1, output, ..Default::default() })
        };
        let fact = |body| Fact { body: Some(body) };
        let mut arrivals: Vec<Arrival> =
            (1..=MESSAGE_LINES + 10).map(|n| arrival(n, vec![fact(usage(format!("m{n}"), 1))])).collect();
        // The last goes on, to its last count.
        let last = MESSAGE_LINES + 10;
        arrivals.push(arrival(last + 1, vec![fact(usage(format!("m{last}"), 7))]));
        let context = State { context: Some(Context { used: 5, max: 9, percentage: 1.0 }), ..Default::default() };
        arrivals.push(arrival(last + 2, vec![fact(Body::State(context.clone()))]));
        db.ingest(&node, arrivals).await.unwrap();

        let e = db.before("s", last, true).await.unwrap();
        assert_eq!(e.seq, last);
        let bodies: Vec<&Body> = e.facts.iter().filter_map(|f| f.body.as_ref()).collect();
        let Body::Before(b) = bodies[0] else { panic!("{bodies:?}") };
        assert_eq!((b.spent.len(), b.spent[0].messages, b.spent[0].output, b.reading), (1, 10, 10, 0));
        assert!(matches!(bodies[1], Body::State(s) if s.context == context.context), "{:?}", bodies[1]);
        assert_eq!(bodies.len() as u64, 2 + MESSAGE_LINES);
        assert!(matches!(bodies.last(), Some(Body::Usage(u)) if u.message == format!("m{last}") && u.output == 7));
        let page = db.before("s", 0, false).await.unwrap();
        assert!(matches!(&page.facts[..], [Fact { body: Some(Body::Before(b)) }] if b.spent.is_empty()));
    }

    /// Those with a long prompt are added up apart, and of what was written to the cache the hour's part.
    #[tokio::test]
    async fn what_messages_cost_is_kept_so_that_it_can_be_priced() {
        let (_dir, db, node) = hub().await;
        let usage = |n: u64, cache_read, cache_write_1h| {
            let (message, model) = (format!("m{n}"), "m".into());
            let u =
                Usage { message, model, input: 1, cache_read, cache_write: 9, cache_write_1h, ..Default::default() };
            arrival(n, vec![Fact { body: Some(Body::Usage(u)) }])
        };
        let mut arrivals = vec![usage(1, LONG - 10, 4), usage(2, LONG - 9, 5), usage(3, 0, 0)];
        arrivals.extend((4..=MESSAGE_LINES + 3).map(|n| arrival(n, vec![])));
        db.ingest(&node, arrivals).await.unwrap();
        let e = db.before("s", MESSAGE_LINES + 3, false).await.unwrap();
        let [Fact { body: Some(Body::Before(b)) }] = &e.facts[..] else { panic!("{e:?}") };
        let kept: Vec<_> = b.spent.iter().map(|s| (s.long, s.messages, s.cache_write, s.cache_write_1h)).collect();
        assert_eq!(kept, [(false, 2, 18, 4), (true, 1, 9, 5)]);
        let row = db.history(i64::MAX, 9, &Default::default()).await.unwrap();
        assert!(row.iter().all(|r| r.2 == b.spent), "{row:?}");
    }

    /// What a node sends until it is acknowledged, as its link breaks and is made again; how often it was sent.
    async fn sent_until_taken(db: &Db, node: &str, all: &[Arrival]) -> usize {
        for n in 1..40 {
            let had = db.register_node("n", "0", 1).await.map_or(0, |(_, had)| had);
            let left: Vec<Arrival> = all.iter().filter(|a| a.link_seq > had).cloned().collect();
            if left.is_empty() {
                return n;
            }
            let _ = db.take_in(node, left).await;
        }
        panic!("never taken")
    }

    fn long_lines(from: u64, many: u64) -> Vec<Arrival> {
        let one = |n: u64| {
            let record = Record { kind: RecordKind::Line.into(), id: format!("l{n}"), body: vec![b'x'; 20_000] };
            Arrival { record: Some(record), ..arrival(n, vec![]) }
        };
        (from..from + many).map(one).collect()
    }

    /// The disk is full, as SQLite says when it may take no more pages: what comes is no event's fault. Nothing is set
    /// aside or acknowledged, and with room again all of it is stored, by the hub as it runs.
    #[tokio::test]
    async fn a_full_disk_costs_no_event_and_the_hub_goes_on_once_there_is_room() {
        let (_dir, db, node) = hub().await;
        db.take_in(&node, long_lines(1, 5)).await.unwrap();
        // Each connection has a limit of its own.
        let limit = async |pages: i64| {
            let mut all = Vec::new();
            while let Some(c) = db.pool.try_acquire() {
                all.push(c);
            }
            while all.len() < 10 {
                all.push(db.pool.acquire().await.unwrap());
            }
            for c in &mut all {
                let sql = format!("PRAGMA max_page_count = {pages}");
                sqlx::raw_sql(sqlx::AssertSqlSafe(sql)).execute(&mut **c).await.unwrap();
            }
        };
        let used: i64 = sqlx::query_scalar("PRAGMA page_count").fetch_one(&db.pool).await.unwrap();
        let all = long_lines(6, 100);
        for _ in 0..3 {
            limit(used + 60).await;
            for _ in 0..8 {
                let _ = db.take_in(&node, all.clone()).await;
            }
            assert_eq!(db.set_aside().await.unwrap().len(), 0, "set aside for want of room");
        }
        limit(1 << 30).await;
        sent_until_taken(&db, &node, &all).await;
        assert_eq!(db.set_aside().await.unwrap().len(), 0);
        let lines: i64 = sqlx::query_scalar("SELECT count(*) FROM records").fetch_one(&db.pool).await.unwrap();
        assert_eq!(lines, 105);
    }

    /// An error of which it is not known that an event brings it is the hub's own: what came before the event is stored, and
    /// the event waits, with all that follows it, for a hub that can.
    #[tokio::test]
    async fn an_event_that_fails_for_a_reason_nobody_knows_waits_and_is_not_acknowledged() {
        let (_dir, db, node) = hub().await;
        let turned = arrival(3, vec![turn("t", None)]);
        let all = [long_lines(1, 2), vec![turned], long_lines(4, 2)].concat();
        sqlx::raw_sql("ALTER TABLE turns RENAME TO elsewhere").execute(&db.pool).await.unwrap();
        for _ in 0..3 {
            let _ = db.take_in(&node, all.clone()).await;
        }
        assert_eq!((db.register_node("n", "0", 1).await.unwrap().1, db.set_aside().await.unwrap().len()), (2, 0));
        sqlx::raw_sql("ALTER TABLE elsewhere RENAME TO turns").execute(&db.pool).await.unwrap();
        sent_until_taken(&db, &node, &all).await;
        assert_eq!(db.set_aside().await.unwrap().len(), 0);
    }

    /// What was set aside is stored by a hub that can, once, and what still cannot be stays where it is.
    #[tokio::test]
    async fn what_was_set_aside_is_taken_in_again() {
        let (_dir, db, node) = hub().await;
        let refuse = |name: &str| {
            format!(
                "CREATE TRIGGER no_{name} BEFORE INSERT ON records WHEN new.name = '{name}'
                 BEGIN SELECT RAISE(ABORT, 'refused for a test'); END"
            )
        };
        for name in ["l2", "l3"] {
            sqlx::raw_sql(sqlx::AssertSqlSafe(refuse(name))).execute(&db.pool).await.unwrap();
        }
        db.take_in(&node, long_lines(1, 4)).await.unwrap();
        assert_eq!(db.set_aside().await.unwrap().len(), 2);
        sqlx::raw_sql("DROP TRIGGER no_l2").execute(&db.pool).await.unwrap();
        assert_eq!(db.take_in_again().await.unwrap(), (1, 1));
        assert_eq!(db.take_in_again().await.unwrap(), (0, 1));
        assert!(db.has_line("s", "l2").await.unwrap() && !db.has_line("s", "l3").await.unwrap());
        assert_eq!(db.set_aside().await.unwrap().len(), 1);
    }

    #[tokio::test]
    async fn what_a_node_sends_again_changes_nothing() {
        let (_dir, db, node) = hub().await;
        let first =
            vec![arrival(10, vec![turn("a", None)]), arrival(11, vec![turn("a", Some((Reason::Done, "ok", false)))])];
        assert_eq!(db.ingest(&node, first.clone()).await.unwrap().len(), 2);
        assert!(db.ingest(&node, first.clone()).await.unwrap().is_empty(), "the same numbers");
        assert_eq!(db.register_node("n", "0", 2).await.unwrap().1, 11);
        // A node that starts again numbers on, and says what it finds.
        let again = first.into_iter().map(|a| Arrival { link_seq: a.link_seq + 10, ..a }).collect();
        assert!(db.ingest(&node, again).await.unwrap().is_empty(), "the same facts");
        assert_eq!(db.register_node("n", "0", 2).await.unwrap().1, 21, "and they were taken");
        let line = json!({"type": "user", "message": {"content": "hello"}});
        assert_eq!(put(&db, &node, "s", "u1", line.clone()).await.len(), 1);
        assert!(put(&db, &node, "s", "u1", line).await.is_empty(), "the same record");
        assert_eq!(db.session_about("s").await.unwrap().0, 3);
    }

    #[tokio::test]
    async fn a_turn_ends_once_for_who_waits_and_its_end_may_be_said_better() {
        let (_dir, db, node) = hub().await;
        let say = async |facts| db.ingest(&node, vec![arrival(0, facts)]).await.unwrap();
        say(vec![turn("a", None)]).await;
        assert_eq!((db.latest_turn("s").await.unwrap(), db.in_a_turn("s", 1).await.unwrap()), (1, true));
        assert_eq!(say(vec![turn("a", Some((Reason::Done, "ok", true)))]).await[0].turn_began_ms, Some(5));
        let sure = say(vec![turn("a", Some((Reason::Done, "ok", false)))]).await;
        assert!(sure.len() == 1 && sure[0].turn_began_ms.is_none(), "{sure:?}");
        assert!(say(vec![turn("a", Some((Reason::Done, "ok", false)))]).await.is_empty());
        let (e, end) = db.turn_end_after("s", 1, "").await.unwrap().unwrap();
        assert_eq!((e.seq, end.reply.as_str()), (2, "ok"));
        assert!(db.turn_end_after("s", 2, "").await.unwrap().is_none(), "the next turn's");
        // A harness that names none: each start is a turn, and an end is the open one's.
        say(vec![turn("", None)]).await;
        let end = say(vec![turn("", Some((Reason::Error, "", false)))]).await;
        assert!(matches!(&end[0].event.facts[0].body, Some(Body::Turn(t)) if t.id == "#4"), "{end:?}");
        // One nobody ends is ended with its session.
        say(vec![turn("b", None)]).await;
        assert_eq!(db.end_turns(&node, "s", 9).await.unwrap().len(), 1);
        assert_eq!(db.turn_end_after("s", 6, "").await.unwrap().unwrap().1.reason(), Reason::Ended);
        assert!(db.end_turns(&node, "s", 9).await.unwrap().is_empty());
    }

    /// Another node may be made to send anything as the name of a repository.
    #[tokio::test]
    async fn what_a_node_calls_a_repository_is_a_name_or_none() {
        let dir = tempfile::tempdir().unwrap();
        let db = Db::open(&dir.path().join("hub.db")).await.unwrap();
        let (node, _) = db.register_node("mac", "0", 1).await.unwrap();
        for (n, (remote, top, kept)) in [
            ("github.com/some/app".to_string(), "/w/app".to_string(), "github.com/some/app"),
            (format!("h/{}", "x".repeat(1_000_000)), "/w/app".into(), ""),
            ("h/\u{202e}ppa".into(), "/w/app".into(), ""),
            ("me:secret@h/x".into(), "/w/app".into(), ""),
            ("github.com/some/app".into(), format!("/{}", "x".repeat(1_000_000)), ""),
            ("github.com/some/app".into(), "w\n".into(), ""),
        ]
        .into_iter()
        .enumerate()
        {
            let id = format!("s{n}");
            let s = Session { id: id.clone(), harness: "h".into(), cwd: "/w/app".into(), ..Default::default() };
            db.store_session(&node, &s).await.unwrap();
            let state = State { checkout: Some(Checkout { remote, top }), ..Default::default() };
            let facts = vec![Fact { body: Some(Body::State(state)) }];
            let event = Event { session: id.clone(), time_ms: 1, facts, ..Default::default() };
            db.ingest(&node, vec![Arrival { link_seq: 0, event, record: None }]).await.unwrap();
            assert_eq!(db.sessions_of(&[id]).await.unwrap()[0].remote, kept, "{n}");
        }
        let most: i64 =
            sqlx::query_scalar("SELECT coalesce(max(length(body)), 0) FROM events").fetch_one(&db.pool).await.unwrap();
        assert!(most < 10_000, "{most}");
    }

    #[tokio::test]
    async fn a_patch_keeps_what_is_new_and_a_request_closes_once_with_who_decided() {
        let (_dir, db, node) = hub().await;
        let say = async |body| {
            let mut stored = db.said(&node, "s", 1, vec![Fact { body: Some(body) }]).await.unwrap();
            stored.pop().and_then(|s| s.event.facts.into_iter().next()?.body)
        };
        let title = Some(Title { text: "Parser".into(), source: "name".into() });
        let patch = State { title, branch: Some("main".into()), ..Default::default() };
        assert!(say(Body::State(patch.clone())).await.is_some());
        assert_eq!(say(Body::State(patch.clone())).await, None);
        let moved = State { branch: Some("dev".into()), ..patch };
        let only = State { branch: Some("dev".into()), ..Default::default() };
        assert_eq!(say(Body::State(moved)).await, Some(Body::State(only)));
        let context = Some(Context { used: 1, max: 2, percentage: 50.0 });
        say(Body::State(State { context, ..Default::default() })).await;
        say(Body::State(State { model: Some("opus".into()), ..Default::default() })).await;
        let state = db.session_state("s").await.unwrap();
        assert_eq!((state.context, state.model.as_deref()), (context, Some("opus")));

        let request = Request { id: "r".into(), tool: "Bash".into(), input_json: "{}".into(), ..Default::default() };
        assert!(say(Body::Request(request.clone())).await.is_some());
        assert_eq!(say(Body::Request(request)).await, None);
        db.record_resolution("r", "phone", "allow").await.unwrap();
        let close = || Body::Closed(RequestClosed { id: "r".into(), ..Default::default() });
        let Some(Body::Closed(c)) = say(close()).await else { panic!("not closed") };
        assert_eq!((c.by.as_str(), c.decision.as_str()), ("phone", "allow"));
        assert_eq!(say(close()).await, None);
    }

    /// "yes" from the phone, and from other sessions: which of them the person asked.
    #[tokio::test]
    async fn a_prompt_the_hub_sent_is_asked_though_it_comes_as_another_sessions() {
        let (_dir, db, node) = hub().await;
        let other = Session { id: "t".into(), harness: "h".into(), started_ms: 1, ..Default::default() };
        db.store_session(&node, &other).await.unwrap();
        // 2026-12-24T12:00:00Z
        const NOON: i64 = 1_798_113_600_000;
        const MINUTE: i64 = 60_000;
        let ids = std::cell::Cell::new(0);
        let comes = async |session: &str, text: &str, time_ms: i64| {
            ids.set(ids.get() + 1);
            let at = jiff::Timestamp::from_millisecond(time_ms).unwrap().to_string();
            let line = json!({"type": "user", "timestamp": at,
                "message": {"content": format!("Another Claude session sent a message:\n{text}")}});
            let stored = put(&db, &node, session, &ids.get().to_string(), line).await;
            let Some(Body::Item(i)) = &stored[0].event.facts[0].body else { panic!("{stored:?}") };
            assert_eq!((i.text.as_str(), stored[0].event.time_ms), (text, time_ms));
            i.role() == Role::User
        };
        db.note_sent("s", "yes", false, NOON).await.unwrap();
        assert!(!comes("t", "yes", NOON).await, "another session's");
        assert!(!comes("s", "yes, and push it", NOON).await, "not its words");
        assert!(!comes("s", "yes", NOON - 2 * MINUTE).await, "said before it was sent");
        assert!(comes("s", "yes", NOON - MINUTE / 2).await, "a clock a little behind");
        assert!(!comes("s", "yes", NOON).await, "once for each sent");
        // One that never came is not waited for longer than a day.
        db.note_sent("s", "continue", false, NOON).await.unwrap();
        assert!(!comes("s", "continue", NOON + 25 * 60 * MINUTE).await);
        // Two sent are two.
        db.note_sent("s", "continue", false, NOON + 26 * 60 * MINUTE).await.unwrap();
        for wanted in [true, false] {
            assert_eq!(comes("s", "continue", NOON + 26 * 60 * MINUTE).await, wanted);
        }
        db.note_sent("s", "look", true, NOON).await.unwrap();
        assert!(!comes("s", "look here", NOON).await);
        assert!(comes("s", "look\n\n/up/photo.jpg", NOON).await);
        let asked: i64 = sqlx::query_scalar("SELECT count(*) FROM session_prompts WHERE peer = 0")
            .fetch_one(&db.pool)
            .await
            .unwrap();
        assert_eq!(asked, 3);
    }

    #[tokio::test]
    async fn an_event_waits_for_no_session_and_belongs_to_one_node() {
        let (_dir, db, node) = hub().await;
        let line = json!({"type": "user", "message": {"content": "early"}});
        assert_eq!(put(&db, &node, "later", "1", line.clone()).await.len(), 1);
        assert!(
            db.sessions(&crate::db::Filter { ended: Some(false), ..Default::default() })
                .await
                .unwrap()
                .iter()
                .all(|s| s.id != "later")
        );
        assert!(db.history(i64::MAX, 9, &Default::default()).await.unwrap().is_empty());
        let s = Session { id: "later".into(), harness: "h".into(), started_ms: 3, ..Default::default() };
        db.store_session(&node, &s).await.unwrap();
        let listed = db.history(i64::MAX, 9, &Default::default()).await.unwrap().remove(0);
        assert_eq!((listed.1.as_str(), listed.0.launched_by.as_str(), listed.0.ended_ms), ("early", "node:n", None));
        let (other, _) = db.register_node("other", "0", 1).await.unwrap();
        assert!(put(&db, &other, "s", "9", line).await.is_empty(), "another node's");
    }
}

#[cfg(test)]
pub(crate) mod testing {
    use super::*;
    use saarthi_harness::{Harness, claude::Claude, wire};

    /// Stores a line of Claude Code's as its node would send it.
    pub(crate) async fn put(db: &Db, node: &str, session: &str, id: &str, mut line: serde_json::Value) -> Vec<Stored> {
        line["uuid"] = id.into();
        let (raw, records) = (line.to_string(), Claude.records().unwrap());
        let read = records.read(&raw, true).unwrap();
        let facts = records.facts(&read, &mut Default::default());
        let event = Event {
            session: session.into(),
            time_ms: facts.first().and_then(|f| f.time_ms).unwrap_or(1),
            facts: wire::of_record(&read, &facts),
            ..Default::default()
        };
        let record = Record { kind: RecordKind::Line.into(), id: id.into(), body: raw.clone().into() };
        db.ingest(node, vec![Arrival { link_seq: 0, event, record: Some(record) }]).await.unwrap()
    }
}
