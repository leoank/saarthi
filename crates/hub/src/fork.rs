//! Forks (ADR-0099): where one is cut, what it reads of its parent, written down before its node is asked
//! for it, and where each line it reads was written, which is where a restore moves its paths from.

use std::collections::HashMap;
use std::time::{Duration, Instant};

use anyhow::Result;
use saarthi_harness::Harness;
use saarthi_proto::control::v1::{ForkRequest, Lineage};
use saarthi_proto::control::v2::{Away, Cursor, Failure, Unsupported, failure::Why};
use saarthi_proto::event::v1::{Session, SessionStatus};
use saarthi_proto::event::v2::{Event, RecordKind, Role, fact::Body};
use saarthi_proto::failure::fail;
use saarthi_proto::node::v2::{self as node, CommandResult, ReadMemory, Standing, command};
use saarthi_proto::prost::Message;
use sqlx::{Row, SqliteConnection};
use tonic::Status;

use crate::authz::{account_context, spawn_context};
use crate::control::{
    Attempt, Begun, Beside, LINE_WAIT, as_a_start_names, goes_on_in, in_its_mode, internal, made_before,
    switches_nothing,
};
use crate::db::{Db, Held};
use crate::labels::Setter;
use crate::live::CARRY_TIMEOUT;
use crate::node_service::{Hub, now_ms};
use crate::record::{Chain, add_up, find, place};
use crate::who::Who;
use saarthi_harness::wire::{REPLY_CHARS, opening};

/// How much of a prompt names its turn.
const NAMED_CHARS: usize = 60;

/// Where a fork is cut.
#[derive(Debug, PartialEq)]
pub struct Point {
    /// The seq up to which it reads what its parent has.
    pub upto: u64,
    /// The last line of the session's own thread by then.
    pub line: String,
    /// What of a turn it lacks, for the person.
    pub note: Option<String>,
}

/// A session that wrote some of the lines another reads, and where it ran.
#[derive(Debug, Clone, PartialEq, sqlx::FromRow)]
pub struct Author {
    pub node_id: String,
    pub harness_session: String,
    pub cwd: String,
    pub transcript_path: String,
}

/// The label by which `saarthi mcp` knows the sessions that an agent started with it.
const OF_AN_AGENT: &str = "mcp";

/// A fork about to be made.
pub struct Child<'a> {
    pub id: &'a str,
    pub node_id: &'a str,
    /// Who forked, `client:<name>`.
    pub by: &'a str,
    pub upto: u64,
    /// Beside its parent's, and in place of those of the same key.
    pub labels: &'a HashMap<String, String>,
    /// The one of its parent's that it does not get.
    pub without: Option<&'a str>,
    /// Whether who forks decides on labels for everybody.
    pub decides: bool,
    pub held: &'a Held,
    /// The account, profile and mode it is to run under.
    pub begun: &'a Session,
}

/// The seqs an event of session `n` at `at` may have, for a query.
fn within(n: i64, from: u64, to: u64) -> (i64, i64) {
    (place(n, from), place(n, to))
}

impl Db {
    /// Where a fork of session `id` is cut: at the item `at`, or where the turn begins that `working` says
    /// it is at, or at its end. The error says why it cannot be.
    pub async fn fork_point(
        &self,
        harness: &dyn Harness,
        id: &str,
        at: Option<&str>,
        working: bool,
    ) -> Result<Result<Point, &'static str>> {
        let mut c = self.pool.acquire().await?;
        let chain = self.chain_of(&mut c, id).await?.unwrap_or_default();
        let Some(&(n, _)) = chain.first() else { return Ok(Err("the hub has no such session")) };
        let (upto, note) = match at {
            Some(at) => {
                let Some(seq) = item_seq(&mut c, &chain, at).await? else {
                    return Ok(Err("the session has no such item to fork at"));
                };
                (seq, cut_turn(&mut c, harness, &chain, seq).await?)
            }
            None => {
                let end: i64 = sqlx::query_scalar("SELECT max(last_seq, upto) FROM sessions WHERE n = ?1")
                    .bind(n)
                    .fetch_one(&mut *c)
                    .await?;
                match open_turn(&mut c, n).await? {
                    Some(began) if working => {
                        let what = asked(&mut c, n, began).await?.map(|p| format!(", {p:?},")).unwrap_or_default();
                        (began - 1, Some(format!("the turn the session was working on{what} is left out")))
                    }
                    _ if working => (end as u64, Some("the turn the session was working on is left out".into())),
                    _ => (end as u64, None),
                }
            }
        };
        let Some(line) = line_before(&mut c, harness, &chain, upto).await? else {
            return Ok(Err(match note {
                Some(_) => "the session has finished no turn yet: name an item of the one it works on to fork at",
                None => "the hub holds no conversation of that session to fork",
            }));
        };
        Ok(Ok(Point { upto, line, note }))
    }

    /// Writes a fork of `parent` down, with whom it reads its conversation through and how it was made, before
    /// its node is asked for it: no event of its own may come first.
    pub async fn begin_fork(&self, parent: &Session, child: &Child<'_>) -> Result<()> {
        let mut tx = self.pool.begin_with("BEGIN IMMEDIATE").await?;
        let now = now_ms();
        // With no harness it is no session yet; its node's first word of it makes it one.
        let n: i64 = sqlx::query_scalar(
            "INSERT INTO sessions (id, node_id, harness, harness_session, cwd, transcript_path, launch, pid,
                 account_label, status, started_ms, ended_ms, launched_by, labels, title, title_source, model, effort, forked_at, forked_from, bounds, lent,
                 account, profile, permission_mode)
             SELECT ?1, ?2, '', '', '', '', '', 0, '', '', ?3, ?3, ?4, json_patch(?13, ?7), title, title_source, model, effort, ?5, node_id, ?8, ?9, ?10, ?11, ?12
             FROM sessions WHERE id = ?6 RETURNING n",
        )
        .bind(child.id)
        .bind(child.node_id)
        .bind(now)
        .bind(child.by)
        .bind(child.upto as i64)
        .bind(&parent.id)
        .bind(serde_json::to_string(child.labels)?)
        .bind(child.held.bounds.encode_to_vec())
        .bind(serde_json::to_string(&child.held.lent)?)
        .bind(&child.begun.account)
        .bind(&child.begun.profile)
        .bind(&child.begun.permission_mode)
        .bind(serde_json::to_string(&parent.labels)?)
        .fetch_one(&mut *tx)
        .await?;
        crate::keep::inherit(&mut tx, child.id, &parent.id, child.upto).await?;
        let by = Setter::launcher(child.by);
        Self::inherit_labels(&mut tx, child, &parent.id, &by).await?;
        let chain = self.chain_of(&mut tx, child.id).await?.expect("just written");
        add_up(&mut tx, n, &chain).await?;
        if let Some(reply) = last_reply(&mut tx, &chain).await? {
            sqlx::query("UPDATE sessions SET last_reply = ?2 WHERE n = ?1")
                .bind(n)
                .bind(reply)
                .execute(&mut *tx)
                .await?;
        }
        tx.commit().await?;
        Ok(())
    }

    /// How a session was forked, when the hub made it.
    pub async fn lineage(&self, id: &str) -> Result<Option<Lineage>> {
        let row: Option<(String, String, i64)> =
            sqlx::query_as("SELECT parent_id, forked_from, forked_at FROM sessions WHERE id = ?1 AND forked_at > 0")
                .bind(id)
                .fetch_optional(&self.pool)
                .await?;
        Ok(row.map(|(parent_id, node_id, seq)| Lineage { parent_id, node_id, seq: seq as u64 }))
    }

    /// Who wrote the lines a session reads, in their order, each with the last seq that is theirs.
    pub async fn authors(&self, id: &str) -> Result<Vec<(u64, Author)>> {
        let mut c = self.pool.acquire().await?;
        let mut out: Vec<(u64, Author)> = Vec::new();
        for (n, upto) in self.chain_of(&mut c, id).await?.unwrap_or_default().into_iter().rev() {
            // What it was given is another's, up to where that goes; after it come its own.
            let given =
                sqlx::query("SELECT * FROM given WHERE session = ?1 ORDER BY upto").bind(n).fetch_all(&mut *c).await?;
            for r in &given {
                if out.last().is_none_or(|(last, _)| *last < upto) {
                    out.push((upto.min(r.get::<i64, _>("upto") as u64), sqlx::FromRow::from_row(r)?));
                }
            }
            if out.last().is_none_or(|(last, _)| *last < upto) {
                let own = "SELECT node_id, harness_session, cwd, transcript_path FROM sessions WHERE n = ?1";
                out.push((upto, sqlx::query_as(own).bind(n).fetch_one(&mut *c).await?));
            }
        }
        Ok(out)
    }
}

/// The seq an item was read at along what a session reads, the last when several events told of it, as of a
/// call and its result. A line's own id stands for its last item.
async fn item_seq(c: &mut SqliteConnection, chain: &Chain, at: &str) -> Result<Option<u64>> {
    let record = at.split('#').next().unwrap_or(at);
    for kind in [RecordKind::Line, RecordKind::Hook] {
        if let Some(seq) = find(c, chain, kind as i32, record).await? {
            return Ok(Some(seq));
        }
    }
    for (n, upto) in chain {
        let (from, to) = within(*n, 0, *upto);
        // Every event of the session is looked at, for its bytes alone.
        let rows = sqlx::query(
            "SELECT id, body FROM events WHERE id > ?1 AND id <= ?2 AND instr(body, CAST(?3 AS BLOB)) ORDER BY id DESC",
        )
        .bind(from)
        .bind(to)
        .bind(at)
        .fetch_all(&mut *c)
        .await?;
        for r in rows {
            let e = Event::decode(r.get::<&[u8], _>("body"))?;
            let of = |b: &Body| matches!(b, Body::Item(i) if i.id == at);
            if !e.from_record.is_empty() && e.facts.iter().filter_map(|f| f.body.as_ref()).any(of) {
                return Ok(Some((r.get::<i64, _>("id") - from) as u64));
            }
        }
    }
    Ok(None)
}

/// Where the last turn of session `n` began, when nobody said that it ended.
async fn open_turn(c: &mut SqliteConnection, n: i64) -> Result<Option<u64>> {
    let last: Option<(String, i64, bool)> =
        sqlx::query_as("SELECT id, started, ended IS NULL FROM turns WHERE session = ?1 ORDER BY started DESC LIMIT 1")
            .bind(n)
            .fetch_optional(&mut *c)
            .await?;
    let Some((id, started, true)) = last else { return Ok(None) };
    // One that an answer began, with nothing asked, is named after that answer's line and told of after it.
    let line = find(c, &vec![(n, u32::MAX.into())], RecordKind::Line as i32, &id).await?;
    Ok(Some(line.map_or(started as u64, |seq| seq.min(started as u64))))
}

/// The opening of what was asked in the turn of session `n` that began at `began`.
async fn asked(c: &mut SqliteConnection, n: i64, began: u64) -> Result<Option<String>> {
    let (from, to) = within(n, began, u32::MAX.into());
    let next: Vec<Vec<u8>> =
        sqlx::query_scalar("SELECT body FROM events WHERE id >= ?1 AND id <= ?2 ORDER BY id LIMIT 20")
            .bind(from)
            .bind(to)
            .fetch_all(&mut *c)
            .await?;
    for body in next {
        for f in Event::decode(body.as_slice())?.facts {
            if let Some(Body::Item(i)) = f.body
                && i.role() == Role::User
                && i.parent.is_empty()
            {
                return Ok(Some(opening(&i.text, NAMED_CHARS)));
            }
        }
    }
    Ok(None)
}

/// What to say of a cut at `seq` when it is inside a turn: there is more of that turn's own thread than what
/// closes it.
async fn cut_turn(c: &mut SqliteConnection, harness: &dyn Harness, chain: &Chain, seq: u64) -> Result<Option<String>> {
    for (n, _) in chain.iter().filter(|(_, upto)| seq <= *upto) {
        let turn: Option<(i64, Option<i64>)> = sqlx::query_as(
            "SELECT started, ended FROM turns WHERE session = ?1 AND started <= ?2
             AND EXISTS (SELECT 1 FROM events WHERE id = ?3) ORDER BY started DESC LIMIT 1",
        )
        .bind(n)
        .bind(seq as i64)
        .bind(place(*n, seq))
        .fetch_optional(&mut *c)
        .await?;
        let Some((started, ended)) = turn else { continue };
        if ended.is_some_and(|ended| ended as u64 <= seq) {
            return Ok(None);
        }
        let (from, to) = within(*n, seq, ended.map_or(u32::MAX.into(), |e| e as u64));
        let after: Vec<Vec<u8>> = sqlx::query_scalar(
            "SELECT body FROM records WHERE id > ?1 AND id < ?2 AND kind = ?3 ORDER BY id LIMIT 200",
        )
        .bind(from)
        .bind(to)
        .bind(RecordKind::Line as i32)
        .fetch_all(&mut *c)
        .await?;
        let goes_on = |raw: &[u8]| {
            let raw = String::from_utf8_lossy(raw);
            harness.records().and_then(|r| r.read(&raw, true)).is_some_and(|r| r.main && r.spoken)
        };
        if ended.is_some() && !after.iter().any(|raw| goes_on(raw)) {
            return Ok(None);
        }
        let what = asked(c, *n, started as u64).await?.map(|p| format!(", {p:?}")).unwrap_or_default();
        return Ok(Some(format!(
            "it ends inside a turn{what}, with any tool call still running there marked as interrupted"
        )));
    }
    Ok(None)
}

/// The last line of the session's own thread at or before `upto`.
async fn line_before(
    c: &mut SqliteConnection,
    harness: &dyn Harness,
    chain: &Chain,
    upto: u64,
) -> Result<Option<String>> {
    let Some(records) = harness.records() else { return Ok(None) };
    for (n, end) in chain {
        let (from, mut to) = within(*n, 0, upto.min(*end));
        loop {
            let rows: Vec<(i64, String, Vec<u8>)> = sqlx::query_as(
                "SELECT id, name, body FROM records WHERE id > ?1 AND id <= ?2 AND kind = ?3 ORDER BY id DESC LIMIT 50",
            )
            .bind(from)
            .bind(to)
            .bind(RecordKind::Line as i32)
            .fetch_all(&mut *c)
            .await?;
            for (_, name, body) in &rows {
                if records.read(&String::from_utf8_lossy(body), true).is_some_and(|r| r.main) {
                    return Ok(Some(name.clone()));
                }
            }
            match rows.last() {
                Some((id, ..)) => to = id - 1,
                None => break,
            }
        }
    }
    Ok(None)
}

/// The opening of the last reply along what a session reads.
async fn last_reply(c: &mut SqliteConnection, chain: &Chain) -> Result<Option<String>> {
    for (n, upto) in chain {
        let (from, mut to) = within(*n, 0, *upto);
        loop {
            let rows: Vec<(i64, Vec<u8>)> =
                sqlx::query_as("SELECT id, body FROM events WHERE id > ?1 AND id <= ?2 ORDER BY id DESC LIMIT 100")
                    .bind(from)
                    .bind(to)
                    .fetch_all(&mut *c)
                    .await?;
            for (_, body) in &rows {
                let said = Event::decode(body.as_slice())?.facts.into_iter().filter_map(|f| match f.body {
                    Some(Body::Item(i)) if i.role() == Role::Assistant && i.parent.is_empty() => Some(i.text),
                    _ => None,
                });
                let said = said.filter(|t| !t.is_empty()).collect::<Vec<_>>().join("\n\n");
                if !said.is_empty() {
                    return Ok(Some(opening(&said, REPLY_CHARS)));
                }
            }
            match rows.last() {
                Some((id, _)) => to = id - 1,
                None => break,
            }
        }
    }
    Ok(None)
}

impl Author {
    /// The place as the node `asks` is told of it, read from where Claude Code keeps a transcript:
    /// `<config>/projects/<name>/<id>.jsonl`, the config directory `~/.claude` unless it was given another.
    pub fn place(self, asks: &str) -> node::Author {
        let path = std::path::Path::new(&self.transcript_path);
        let up = |n: usize| path.ancestors().nth(n).unwrap_or(std::path::Path::new(""));
        let text = |p: &std::path::Path| p.to_string_lossy().into_owned();
        let config = up(3);
        node::Author {
            here: self.node_id == asks,
            project: up(1).file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default(),
            home: if config.ends_with(".claude") {
                config.parent().map(text).unwrap_or_default()
            } else {
                String::new()
            },
            config: text(config),
            harness_session: self.harness_session,
            cwd: self.cwd,
        }
    }
}

fn at_work(s: &Session) -> bool {
    s.ended_ms.is_none() && s.status() == SessionStatus::Busy
}

impl Hub {
    /// Waits up to [`LINE_WAIT`] for the record to have a session's line `line`, or, with none, for the end
    /// of its turn when it is idle or over, as it is on its way then; whether it has.
    async fn comes(&self, node: &str, id: &str, line: Option<&str>) -> Result<bool, Status> {
        let until = Instant::now() + LINE_WAIT;
        loop {
            let there = match line {
                Some(line) => self.db.has_line(id, line).await.map_err(internal)?,
                None => {
                    let turn = self.db.latest_turn(id).await.map_err(internal)?;
                    match self.db.session(node, id).await.map_err(internal)? {
                        Some(s) if s.ended_ms.is_some() => self.all_said(&s).await?,
                        Some(s) if !at_work(&s) => !self.db.in_a_turn(id, turn).await.map_err(internal)?,
                        _ => true,
                    }
                }
            };
            if there {
                return Ok(true);
            }
            if Instant::now() >= until {
                return Ok(false);
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    }

    /// Forks a session for `client`. `instead` is why it is one and no resume, when its node could not go on
    /// from its own copy: that lacks the hub's last lines for good, so they are not waited for.
    pub(crate) async fn fork_session(
        &self,
        client: &Who,
        by: &Attempt,
        r: ForkRequest,
        beside: Beside,
        instead: Option<&str>,
    ) -> Result<Begun, Status> {
        // An agent's own sessions are those that it started: a fork that somebody makes of one is theirs.
        let of_nobody = |mut parent: Session| {
            if instead.is_none() {
                parent.labels.remove(OF_AN_AGENT);
            }
            parent
        };
        let mut parent = of_nobody(self.source(&r.node_id, &r.session_id).await?);
        switches_nothing(&parent.harness, &r.prompt)?;
        let both = parent.labels.clone().into_iter().chain(beside.labels.clone()).collect();
        crate::control::check_labels(&both)?;
        let whose = "the session's last; pick another";
        let under = self.under(r.claude_token, parent.account.clone(), whose, r.model).await?;
        self.may_use_usual(client, &under)?;
        // It stays in the sandbox it is in, unless told.
        let profile = r.profile.unwrap_or_else(|| parent.profile.clone());
        // Carrying the session on, as a resume would (reading is not enough: the fork takes
        // its project's memory along), and starting one on the target as a spawn there would.
        self.may_session(client, "Resume", &r.node_id, &r.session_id, account_context(&under.name)).await?;
        let account = self.account(&under)?;
        let (mode, named) = match beside.mode.is_empty() {
            true => {
                let mode = goes_on_in(&parent.harness, &parent.permission_mode);
                let named = as_a_start_names(&parent.harness, &mode);
                (mode, named)
            }
            false => (beside.mode.clone(), beside.mode.clone()),
        };
        let context = spawn_context(&r.to_node_id, &profile, &under.name, &under.model, &named);
        let may = self.may_start(client, by, &r.to_node_id, context).await;
        let by_itself = beside.mode.is_empty() && !named.is_empty();
        let _place = may.map_err(|e| if by_itself { in_its_mode(e, client, &named) } else { e })?;
        self.goes_with(&r.to_node_id, &parent.harness, &under.name, &under.model).await?;
        // `both` are its labels, and its directory's rules give it what it has none of.
        if !by.again {
            self.has_room(&under.name, &self.spender(client, &r.to_node_id, &both, &r.cwd).await?).await?;
        }
        let was = self.held(&parent.id).await?;
        let (held, without) = beside.held(&was);
        self.may_hold(client, &r.to_node_id, &held.bounds, &was.bounds, &beside.extras)?;
        if !beside.mode.is_empty() {
            self.may_change_mode(client, &r.to_node_id, &parent, &mode)?;
        }
        let Some(harness) = saarthi_harness::named(&parent.harness) else {
            return Err(Status::failed_precondition(format!("the hub reads no records of {}", parent.harness)));
        };

        let mut notes = Vec::new();
        // The project's memory, the session's last line and how its directory stands, from its own node if
        // it is there to ask.
        let read = ReadMemory {
            cwd: parent.cwd.clone(),
            harness_session: parent.harness_session.clone(),
            skip: r.skip_memory,
        };
        let asked = self.ask(&r.node_id, &r.session_id, command::Action::ReadMemory(read)).await;
        let mut standing = Standing { directory: parent.cwd.clone(), ..Default::default() };
        // The last line that its node has; none when that is not there to say.
        let last = asked.as_ref().ok().map(|m| m.last_line_id.clone());
        let memory = match asked {
            Ok(m) if m.ok => {
                standing = m.standing.unwrap_or(standing);
                // A turn's end is reported before its last lines arrive (ADR-0096).
                let waits = r.at.is_none() && instead.is_none();
                if waits && m.last_line_id.is_empty() {
                    notes.push(
                        "its node did not say which line of the conversation is the last, so the newest may be missing"
                            .into(),
                    );
                } else if waits && !self.comes(&r.node_id, &r.session_id, Some(&m.last_line_id)).await? {
                    notes.push("the newest lines of the conversation had not reached the hub and are missing".into());
                }
                Some(m.memory)
            }
            asked => {
                let why = asked.map_or_else(|e| e.message().to_string(), |m| m.error);
                let lines =
                    if r.at.is_some() { "" } else { ", and the newest lines of the conversation may be missing" };
                notes.push(format!("its memory stayed behind{lines}: {why}"));
                None
            }
        };
        standing.machine = self.node_name(&r.node_id).await?;

        if r.at.is_none() {
            self.comes(&r.node_id, &r.session_id, None).await?;
            parent = of_nobody(self.source(&r.node_id, &r.session_id).await?);
        }
        let working = at_work(&parent);
        // The hub names the session and writes down what it is a fork of; the forker launched it, and it
        // carries on the work, under the same labels.
        let id = by.session.clone();
        let point = self.db.fork_point(harness, &parent.id, r.at.as_deref(), working).await.map_err(internal)?;
        let point = match point {
            Ok(point) => point,
            Err(why) => {
                // Its lines may be on their way, as after its node died with it: then nothing is wrong with it.
                let comes = match &last {
                    _ if working || instead.is_some() => false,
                    Some(line) => !line.is_empty() && !self.db.has_line(&parent.id, line).await.map_err(internal)?,
                    None => true,
                };
                if comes {
                    let node = standing.machine;
                    let there = if last.is_some() { "is on its way" } else { "comes when that is back" };
                    let why = format!("{why}, and what {node} has of it {there}: try again then");
                    return Err(fail(why, Why::Away(Away { hub: false, node })));
                }
                let fork = Why::Unsupported(Unsupported { what: "fork".into() });
                let failure = Some(Failure { why: Some(fork) });
                let result = CommandResult { error: why.into(), failure, ..Default::default() };
                return Ok(Begun { id, cursor: Cursor::default(), result });
            }
        };
        notes.extend(point.note);

        let launcher = client.launcher();
        let begun = Session {
            harness: parent.harness.clone(),
            cwd: r.cwd.clone(),
            profile: profile.clone(),
            account: under.name.clone(),
            permission_mode: mode.clone(),
            ..Default::default()
        };
        let child = Child {
            id: &id,
            node_id: &r.to_node_id,
            by: &launcher,
            upto: point.upto,
            labels: &beside.labels,
            without: instead.is_none().then_some(OF_AN_AGENT),
            decides: self.db.decides(client.person()),
            held: &held,
            begun: &begun,
        };
        // Written down already, when it is asked for again.
        if !by.again || self.db.lineage(&id).await.map_err(internal)?.is_none() {
            self.db.begin_fork(&parent, &child).await.map_err(internal)?;
        }
        let reading = self.db.reading(&id).await.map_err(internal)?;
        let cursor = self.place(by, Cursor { seq: point.upto, reading, ..Default::default() }).await?;
        let carried = memory.as_ref().map(Vec::len);
        let author = Author {
            node_id: r.node_id,
            harness_session: parent.harness_session.clone(),
            cwd: parent.cwd.clone(),
            transcript_path: parent.transcript_path.clone(),
        };
        let action = command::Action::Fork(node::Fork {
            harness: parent.harness.clone(),
            cwd: r.cwd,
            create: r.create,
            prompt: r.prompt,
            model: under.model,
            account,
            profile,
            last_line_id: point.line,
            source: Some(author.place(&r.to_node_id)),
            from: Some(standing),
            machine: self.node_name(&r.to_node_id).await?,
            memory: memory.unwrap_or_default(),
            permission_mode: mode,
            bounds: Some(held.bounds.clone()),
            extras: beside.extras,
        });
        let result = self.ask_by(client, by, &r.to_node_id, &id, action, CARRY_TIMEOUT).await;
        let before = result.as_ref().ok().and_then(|r| made_before(&id, r));
        // One that may have been made all the same is told of when its node is back.
        if !by.may_be_done() || before.is_some() {
            self.db.undo_fork(&id).await.map_err(internal)?;
        }
        let result = result?;
        if let Some(id) = before {
            self.lost(&r.to_node_id, &id, begun).await?;
            return Ok(Begun { id, cursor: Cursor::default(), result });
        }
        if !result.ok {
            return Ok(Begun { id, cursor, result });
        }
        self.lost(&r.to_node_id, &id, begun).await?;
        self.runs_under(&r.to_node_id, &id, &under.name).await?;
        let memory = match (carried, result.memory_added.len()) {
            _ if r.skip_memory => "forked, the project's memory left alone".to_string(),
            (None, _) => "forked".into(),
            (Some(0), _) => "forked; the old project had no memory to carry".into(),
            (Some(n), 0) => format!("forked; the project here already had the {n} memory files"),
            (Some(n), k) => format!("forked, with {k} of the old project's {n} memory files added here"),
        };
        let said =
            instead.map(str::to_string).into_iter().chain([memory, result.note.clone()]).chain(without).chain(notes);
        let note = said.filter(|n| !n.is_empty()).collect::<Vec<_>>().join("; ");
        Ok(Begun { id, cursor, result: CommandResult { note, ..result } })
    }

    /// The session to fork, which one only written down is not yet.
    async fn source(&self, node: &str, id: &str) -> Result<Session, Status> {
        let known = self.db.session(node, id).await.map_err(internal)?.filter(|s| !s.harness.is_empty());
        known.ok_or_else(|| Status::not_found("no such session on this node"))
    }
}
