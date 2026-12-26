//! The agents within a session (ADR-0104), put together from what records say of each: the lines of whoever
//! started it, its own, and a small file beside those, which are read one beside the other and arrive in any
//! order. So a row keeps the latest of each kind of word, and what the agent is follows from the row: the
//! same facts give the same agent, whichever came first.

use std::collections::{BTreeMap, HashMap, HashSet};

use anyhow::Result;
use saarthi_harness::fact::{SILENT_IN_CALL_MS, SILENT_MS};
use saarthi_proto::event::v1::Session;
use saarthi_proto::event::v2::{Agent, AgentState, From, Item, Role, Tool};
use saarthi_proto::prost::Message;
use sqlx::SqliteConnection;

use crate::db::Db;
use crate::node_service::now_ms;
use saarthi_harness::wire::{REPLY_CHARS, opening};

/// How the row of a call is named until a record has both the call and the agent it started.
const CALL: &str = "call:";

#[derive(Debug, Clone, Default, PartialEq, sqlx::FromRow)]
pub(crate) struct Row {
    id: String,
    call: String,
    name: String,
    kind: String,
    model: String,
    parent: String,
    /// The first and the last that was heard of it at work.
    started_ms: i64,
    active_ms: i64,
    /// When it was last started or woken.
    woke_ms: i64,
    waiting_ms: i64,
    /// Its last end, as whoever started it was told.
    end_ms: i64,
    end_state: i32,
    /// The last error in its own lines, which that need not say.
    failed_ms: i64,
    failed_state: i32,
    error: String,
    /// Something of its own was read here, and not only the lines that started it, which a fork has too.
    seen: bool,
    last_ms: i64,
    last: Vec<u8>,
    /// Its latest report.
    report_ms: i64,
    report: String,
    /// Since when the hub calls it silent, unless it was heard of since.
    silent_ms: i64,
}

/// An agent as it stands, and from when on it is not waited for, while it is at work.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Standing {
    pub agent: Agent,
    pub silent_ms: i64,
}

impl std::ops::Deref for Standing {
    type Target = Agent;
    fn deref(&self) -> &Agent {
        &self.agent
    }
}

/// What ends the work of agents that nobody says anything of.
#[derive(Debug, Clone, Default)]
struct Around {
    /// When the session last ended, and its agents with it.
    gone_ms: i64,
    /// Which worked when they were last listed.
    listed_ms: i64,
    listed: HashSet<String>,
}

/// Of two words for the same the fuller, whichever came first: a model's id rather than its alias.
fn better(a: &mut String, b: String) {
    let full = |s: &String| (s.starts_with("claude-"), s.clone());
    if full(&b) > full(a) {
        *a = b;
    }
}

impl Row {
    /// What a record says of an agent; `beside`, the file about it.
    fn said(a: &Agent, beside: bool) -> Self {
        let mut row = Self {
            seen: beside,
            id: a.id.clone(),
            call: a.call.clone(),
            name: a.name.clone(),
            kind: a.r#type.clone(),
            model: a.model.clone(),
            parent: a.parent.clone(),
            ..Default::default()
        };
        let at = a.since_ms;
        match a.state() {
            AgentState::Unspecified => {}
            AgentState::Working => (row.started_ms, row.active_ms, row.woke_ms) = (at, at, at),
            AgentState::Waiting => row.waiting_ms = at,
            _ if !a.error.is_empty() || a.state() == AgentState::Limit => {
                (row.failed_ms, row.failed_state, row.error) = (at, a.state, a.error.clone())
            }
            _ => (row.end_ms, row.end_state) = (at, a.state),
        }
        if !a.report.is_empty() {
            (row.report_ms, row.report) = (at, opening(&a.report, REPLY_CHARS));
        }
        row
    }

    /// Its report, in the conversation of whoever started it.
    fn reports(i: &Item, at: i64) -> Option<Self> {
        let m = i.message.as_ref().filter(|m| m.report && m.from() == From::Agent && !m.agent.is_empty())?;
        let report = opening(&i.text, REPLY_CHARS);
        Some(Self { id: m.agent.clone(), report_ms: at, report, ..Default::default() })
    }

    /// What one of its own items says.
    fn did(i: &Item, at: i64) -> Option<Self> {
        // A call's result, and what is only told to it, are no work of its own.
        if i.role() == Role::Notice || i.tool.as_ref().is_some_and(|t| t.name.is_empty()) {
            return None;
        }
        let mut row = Self { id: i.parent.clone(), started_ms: at, active_ms: at, seen: true, ..Default::default() };
        if let Some(t) = &i.tool {
            let last = Tool { kind: t.kind, name: t.name.clone(), input: t.input.clone(), ..Default::default() };
            (row.last_ms, row.last) = (at, last.encode_to_vec());
        }
        Some(row)
    }

    fn join(&mut self, o: Self) {
        self.seen |= o.seen;
        better(&mut self.name, o.name);
        better(&mut self.kind, o.kind);
        better(&mut self.model, o.model);
        better(&mut self.parent, o.parent);
        better(&mut self.call, o.call);
        if self.started_ms == 0 || o.started_ms > 0 && o.started_ms < self.started_ms {
            self.started_ms = o.started_ms;
        }
        self.active_ms = self.active_ms.max(o.active_ms);
        self.woke_ms = self.woke_ms.max(o.woke_ms);
        self.waiting_ms = self.waiting_ms.max(o.waiting_ms);
        if (o.end_ms, o.end_state) > (self.end_ms, self.end_state) {
            (self.end_ms, self.end_state) = (o.end_ms, o.end_state);
        }
        if (o.failed_ms, o.failed_state, &o.error) > (self.failed_ms, self.failed_state, &self.error) {
            (self.failed_ms, self.failed_state, self.error) = (o.failed_ms, o.failed_state, o.error);
        }
        // Of two calls in one line the later; its own lines come in their order.
        if o.last_ms > 0 && o.last_ms >= self.last_ms {
            (self.last_ms, self.last) = (o.last_ms, o.last);
        }
        if (o.report_ms, &o.report) > (self.report_ms, &self.report) {
            (self.report_ms, self.report) = (o.report_ms, o.report);
        }
    }

    /// What it came to and since when.
    fn state(&self, around: &Around) -> (AgentState, i64) {
        let last = self.active_ms.max(self.waiting_ms);
        let failed = (self.failed_ms > 0 && self.failed_ms >= self.active_ms)
            .then(|| AgentState::try_from(self.failed_state).unwrap_or(AgentState::Failed));
        if self.end_ms > 0 && self.end_ms >= last {
            let end = AgentState::try_from(self.end_state).unwrap_or(AgentState::Done);
            return (failed.filter(|_| end == AgentState::Failed).unwrap_or(end), self.end_ms);
        }
        if let Some(state) = failed {
            return (state, self.failed_ms);
        }
        if around.gone_ms > last {
            return (AgentState::Lost, around.gone_ms);
        }
        // Its report is on the way.
        if around.listed_ms > last && !around.listed.contains(&self.id) {
            return (AgentState::Done, around.listed_ms);
        }
        if self.waiting_ms > self.active_ms {
            return (AgentState::Waiting, self.waiting_ms);
        }
        (AgentState::Working, if self.woke_ms > 0 { self.woke_ms } else { self.started_ms })
    }

    /// From when on it is not waited for. What it did last is a call that may run still, unless it spoke since.
    fn silent_ms(&self, state: AgentState, around: &Around, hears_ms: Option<i64>) -> i64 {
        // A hook that lists it is a word of it.
        let listed_ms = if around.listed.contains(&self.id) { around.listed_ms } else { 0 };
        let word_ms = self.active_ms.max(self.waiting_ms).max(listed_ms);
        // What the hub does not hear afterwards takes nothing back.
        if self.silent_ms >= word_ms + SILENT_MS {
            return self.silent_ms;
        }
        let Some(hears_ms) = hears_ms else { return i64::MAX };
        let in_call = state == AgentState::Waiting || self.last_ms > 0 && self.last_ms >= self.active_ms;
        word_ms.max(hears_ms) + if in_call { SILENT_IN_CALL_MS } else { SILENT_MS }
    }

    fn agent(self, around: &Around, (steps, tokens): (i64, i64)) -> Agent {
        let (state, since_ms) = self.state(around);
        let failed = matches!(state, AgentState::Failed | AgentState::Limit) && self.failed_ms >= self.active_ms;
        Agent {
            state: state.into(),
            since_ms,
            error: if failed { self.error } else { String::new() },
            id: self.id,
            name: self.name,
            r#type: self.kind,
            model: self.model,
            parent: self.parent,
            call: self.call,
            started_ms: self.started_ms,
            last: Tool::decode(self.last.as_slice()).ok().filter(|t| !t.name.is_empty()),
            steps: steps as u32,
            tokens: tokens as u64,
            silent: false,
            at_quota: None,
            // Not one from before it was woken.
            report: if self.report_ms >= self.woke_ms { self.report } else { String::new() },
        }
    }
}

fn works(state: AgentState) -> bool {
    matches!(state, AgentState::Working | AgentState::Waiting)
}

pub fn at_work(a: &Agent) -> bool {
    works(a.state())
}

/// Whether it is at work and was heard of lately.
pub fn is_waited_for(a: &Agent) -> bool {
    at_work(a) && !a.silent
}

/// Adds what is said of an agent to its row in session `n`, and gives the id it is under.
async fn add(c: &mut SqliteConnection, n: i64, mut said: Row) -> Result<Option<String>> {
    let by_call = format!("{CALL}{}", said.call);
    if said.id.is_empty() {
        if said.call.is_empty() {
            return Ok(None);
        }
        let known: Option<String> = sqlx::query_scalar(
            "SELECT id FROM agents WHERE session = ?1 AND call = ?2 ORDER BY id LIKE 'call:%' LIMIT 1",
        )
        .bind(n)
        .bind(&said.call)
        .fetch_optional(&mut *c)
        .await?;
        said.id = known.unwrap_or(by_call);
    } else if !said.call.is_empty() {
        // What was said of the call is said of the agent.
        let of_call: Option<Row> = sqlx::query_as("DELETE FROM agents WHERE session = ?1 AND id = ?2 RETURNING *")
            .bind(n)
            .bind(by_call)
            .fetch_optional(&mut *c)
            .await?;
        if let Some(of_call) = of_call {
            said.join(of_call);
        }
    }
    let id = said.id.clone();
    let mut row: Row = sqlx::query_as("SELECT * FROM agents WHERE session = ?1 AND id = ?2")
        .bind(n)
        .bind(&id)
        .fetch_optional(&mut *c)
        .await?
        .unwrap_or_else(|| Row { id: id.clone(), ..Default::default() });
    let was = row.clone();
    row.join(said);
    if row == was {
        return Ok(Some(id));
    }
    sqlx::query(
        "INSERT OR REPLACE INTO agents (session, id, call, name, kind, model, parent, started_ms, active_ms, woke_ms, waiting_ms,
             end_ms, end_state, failed_ms, failed_state, error, last_ms, last, seen, silent_ms, report_ms, report)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17, ?18, ?19, ?20, ?21, ?22)",
    )
    .bind(n)
    .bind(&row.id)
    .bind(&row.call)
    .bind(&row.name)
    .bind(&row.kind)
    .bind(&row.model)
    .bind(&row.parent)
    .bind(row.started_ms)
    .bind(row.active_ms)
    .bind(row.woke_ms)
    .bind(row.waiting_ms)
    .bind(row.end_ms)
    .bind(row.end_state)
    .bind(row.failed_ms)
    .bind(row.failed_state)
    .bind(&row.error)
    .bind(row.last_ms)
    .bind(&row.last)
    .bind(row.seen)
    .bind(row.silent_ms)
    .bind(row.report_ms)
    .bind(&row.report)
    .execute(&mut *c)
    .await?;
    Ok(Some(id))
}

pub(crate) async fn said(c: &mut SqliteConnection, n: i64, a: &Agent, beside: bool) -> Result<Option<String>> {
    add(c, n, Row::said(a, beside)).await
}

pub(crate) async fn did(c: &mut SqliteConnection, n: i64, i: &Item, at: i64) -> Result<Option<String>> {
    match Row::did(i, at) {
        Some(row) => add(c, n, row).await,
        None => Ok(None),
    }
}

pub(crate) async fn reports(c: &mut SqliteConnection, n: i64, i: &Item, at: i64) -> Result<Option<String>> {
    match Row::reports(i, at) {
        Some(row) => add(c, n, row).await,
        None => Ok(None),
    }
}

/// Which agents of session `n` worked at `at`, all of them.
pub(crate) async fn listed(c: &mut SqliteConnection, n: i64, agents: &[String], at: i64) -> Result<()> {
    sqlx::query(
        "UPDATE sessions SET agents_listed_ms = ?2, agents_listed = ?3 WHERE n = ?1 AND agents_listed_ms <= ?2",
    )
    .bind(n)
    .bind(at)
    .bind(serde_json::to_string(agents)?)
    .execute(c)
    .await?;
    Ok(())
}

/// The session ended at `at`, and its agents with it.
pub(crate) async fn gone(c: &mut SqliteConnection, n: i64, at: i64) -> Result<()> {
    sqlx::query("UPDATE sessions SET agents_gone_ms = max(agents_gone_ms, ?2) WHERE n = ?1")
        .bind(n)
        .bind(at)
        .execute(c)
        .await?;
    Ok(())
}

/// Forgets what was read of a session's agents, to read it again.
pub(crate) async fn forget(c: &mut SqliteConnection, n: i64) -> Result<()> {
    sqlx::query("DELETE FROM agents WHERE session = ?1").bind(n).execute(&mut *c).await?;
    sqlx::query("UPDATE sessions SET agents_listed_ms = 0, agents_listed = '[]', agents_gone_ms = 0 WHERE n = ?1")
        .bind(n)
        .execute(c)
        .await?;
    Ok(())
}

/// What an agent did and spent. The index has the rows of agents alone, and is used only when that is said.
const SPENT: &str =
    "SELECT coalesce(sum(tool_uses), 0), coalesce(sum(input + output + cache_write), 0) FROM usage_messages
     WHERE session_id = ?1 AND agent = ?2 AND agent <> ''";

/// What is kept of the agents of session `n`, in the order they were started, and how each stands: its state,
/// since when, and from when on it is not waited for. Those of another session, whose lines a fork has, are not
/// among them. `hears_ms` is since when the hub hears the node ([`Db::hears_since`]): before, nobody is silent.
pub(crate) struct Kept {
    rows: Vec<(Row, i64)>,
    around: Around,
}

pub(crate) async fn kept(c: &mut SqliteConnection, n: i64, hears_ms: Option<i64>) -> Result<Kept> {
    let rows: Vec<Row> = sqlx::query_as(
        "SELECT * FROM agents WHERE session = ?1 AND id NOT LIKE 'call:%' AND started_ms > 0 ORDER BY started_ms, id",
    )
    .bind(n)
    .fetch_all(&mut *c)
    .await?;
    if rows.is_empty() {
        return Ok(Kept { rows: Vec::new(), around: Around::default() });
    }
    let around: (i64, i64, String) = sqlx::query_as(
        "SELECT max(agents_gone_ms, coalesce(ended_ms, 0)), agents_listed_ms, agents_listed FROM sessions WHERE n = ?1",
    )
    .bind(n)
    .fetch_one(&mut *c)
    .await?;
    let around = Around { gone_ms: around.0, listed_ms: around.1, listed: serde_json::from_str(&around.2)? };
    let own = rows.into_iter().filter(|r| r.seen || around.listed.contains(&r.id));
    let mut rows: Vec<(Row, i64)> = own
        .map(|r| {
            let state = r.state(&around).0;
            let silent_ms = if works(state) { r.silent_ms(state, &around, hears_ms) } else { 0 };
            (r, silent_ms)
        })
        .collect();
    // One that waits for an agent it started says nothing meanwhile: it is as silent as that one is. The latest
    // first, so that each has heard of its own before it is asked.
    for k in (0..rows.len()).rev() {
        let (parent, silent_ms) = (rows[k].0.parent.clone(), rows[k].1);
        if let Some(p) = rows.iter_mut().find(|(r, silent)| r.id == parent && *silent > 0) {
            p.1 = p.1.max(silent_ms);
        }
    }
    Ok(Kept { rows, around })
}

impl Kept {
    /// Those at work, by id, each with its state and whether it is silent, to see whether that changes.
    pub(crate) fn busy(&self, now_ms: i64) -> Busy {
        let works = self.rows.iter().filter(|(_, silent_ms)| *silent_ms > 0);
        works.map(|(r, silent_ms)| (r.id.clone(), (r.state(&self.around).0.into(), *silent_ms <= now_ms))).collect()
    }

    /// Whether one is at work that was heard of lately; and when the last of them was done or fell silent. One
    /// that its session took with it came to nothing by itself.
    pub(crate) fn left(&self, now_ms: i64) -> (bool, i64) {
        let at_work = self.rows.iter().any(|(_, silent_ms)| *silent_ms > now_ms);
        let left = self.rows.iter().map(|(r, silent_ms)| match r.state(&self.around) {
            (AgentState::Lost, _) => 0,
            (state, _) if works(state) => *silent_ms,
            (_, since_ms) => since_ms,
        });
        (at_work, left.filter(|at| *at <= now_ms).max().unwrap_or(0))
    }

    /// The agents whole, `only` those named if any are.
    pub(crate) async fn whole(
        self,
        c: &mut SqliteConnection,
        n: i64,
        only: Option<&HashSet<String>>,
        now_ms: i64,
    ) -> Result<Vec<Standing>> {
        let rows = self.rows.into_iter().filter(|(r, _)| only.is_none_or(|ids| ids.contains(&r.id)));
        let rows: Vec<_> = rows.collect();
        if rows.is_empty() {
            return Ok(Vec::new());
        }
        let id: String = sqlx::query_scalar("SELECT id FROM sessions WHERE n = ?1").bind(n).fetch_one(&mut *c).await?;
        let mut out = Vec::with_capacity(rows.len());
        for (row, silent_ms) in rows {
            let spent: (i64, i64) = sqlx::query_as(SPENT).bind(&id).bind(&row.id).fetch_one(&mut *c).await?;
            let silent = silent_ms > 0 && silent_ms <= now_ms;
            let mut agent = Agent { silent, ..row.agent(&self.around, spent) };
            agent.at_quota = crate::quotas::refused_at(c, &id, &agent.error).await?;
            out.push(Standing { agent, silent_ms });
        }
        Ok(out)
    }
}

/// See [`Kept::busy`].
pub type Busy = BTreeMap<String, (i32, bool)>;

impl Db {
    /// Keeps of each agent at work that it has been silent for long, once it has: its next word alone takes that
    /// back. Gives the sessions that run and have agents at work, each with its node and those.
    pub async fn fall_silent(&self, now_ms: i64) -> Result<Vec<(String, String, Busy)>> {
        let (mut out, mut c) = (Vec::new(), self.pool.acquire().await?);
        let have: Vec<(i64, String, String)> = sqlx::query_as(
            "SELECT DISTINCT s.n, s.node_id, s.id FROM sessions s JOIN agents a ON a.session = s.n
             WHERE s.ended_ms IS NULL AND a.end_ms < max(a.active_ms, a.waiting_ms)",
        )
        .fetch_all(&mut *c)
        .await?;
        for (n, node_id, id) in have {
            let kept = kept(&mut c, n, self.hears_since(&node_id)).await?;
            for (r, at) in kept.rows.iter().filter(|(r, at)| (1..=now_ms).contains(at) && r.silent_ms != *at) {
                sqlx::query("UPDATE agents SET silent_ms = ?3 WHERE session = ?1 AND id = ?2")
                    .bind(n)
                    .bind(&r.id)
                    .bind(at)
                    .execute(&mut *c)
                    .await?;
            }
            out.push((node_id, id, kept.busy(now_ms)));
        }
        Ok(out)
    }

    /// All the agents of a session.
    pub async fn agents(&self, id: &str) -> Result<Vec<Agent>> {
        let mut c = self.pool.acquire().await?;
        let row: Option<(i64, String)> =
            sqlx::query_as("SELECT n, node_id FROM sessions WHERE id = ?1").bind(id).fetch_optional(&mut *c).await?;
        match row {
            Some((n, node_id)) => {
                let all = kept(&mut c, n, self.hears_since(&node_id)).await?.whole(&mut c, n, None, now_ms()).await?;
                Ok(all.into_iter().map(|s| s.agent).collect())
            }
            None => Ok(Vec::new()),
        }
    }

    /// Puts on each session that runs the agents at work in it.
    pub(crate) async fn with_agents(&self, sessions: &mut [Session]) -> Result<()> {
        let live: Vec<&str> = sessions.iter().filter(|s| s.ended_ms.is_none()).map(|s| s.id.as_str()).collect();
        if live.is_empty() {
            return Ok(());
        }
        let mut c = self.pool.acquire().await?;
        let have: Vec<(String, i64, String)> = sqlx::query_as(
            "SELECT DISTINCT s.id, s.n, s.node_id FROM json_each(?1) l JOIN sessions s ON s.id = l.value JOIN agents a ON a.session = s.n
             AND a.end_ms < max(a.active_ms, a.waiting_ms)",
        )
        .bind(serde_json::to_string(&live)?)
        .fetch_all(&mut *c)
        .await?;
        let mut by_id = HashMap::new();
        for (id, n, node_id) in have {
            let kept = kept(&mut c, n, self.hears_since(&node_id)).await?;
            let works: HashSet<String> = kept.busy(0).into_keys().collect();
            let agents = kept.whole(&mut c, n, Some(&works), now_ms()).await?;
            by_id.insert(id, agents.into_iter().map(|s| s.agent).collect::<Vec<_>>());
        }
        for s in sessions {
            s.agents = by_id.remove(&s.id).unwrap_or_default();
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::record::Arrival;
    use saarthi_harness::{Harness, ParseState, claude::Claude, wire};
    use saarthi_proto::event::v2::{AtWork, Event, Fact, Record, RecordKind, State, fact::Body};
    use serde_json::{Value, json};

    const ONE: &str = "a0000000000000001";
    const TWO: &str = "a0000000000000002";
    /// 2026-12-25T00:00:00Z
    const DAY: i64 = 1_798_156_800_000;

    fn at(s: i64) -> String {
        jiff::Timestamp::from_millisecond(DAY + s * 1000).unwrap().to_string()
    }

    fn call(s: i64, name: &str, id: &str, input: Value) -> Value {
        json!({"type": "assistant", "timestamp": at(s), "message": {"id": format!("m{s}"), "model": "claude-opus-5-5",
            "usage": {"input_tokens": 1, "output_tokens": 10, "cache_read_input_tokens": 1000},
            "content": [{"type": "tool_use", "id": id, "name": name, "input": input}]}})
    }

    fn result(s: i64, id: &str, more: Value) -> Value {
        json!({"type": "user", "timestamp": at(s), "toolUseResult": more,
            "message": {"content": [{"type": "tool_result", "tool_use_id": id, "content": "ok"}]}})
    }

    fn note(s: i64, id: &str, status: &str) -> Value {
        json!({"type": "user", "timestamp": at(s), "origin": {"kind": "task-notification"}, "message": {"content": format!(
            "<task-notification><task-id>{id}</task-id><status>{status}</status><summary>x</summary><result>So.\n\nIt is there.</result></task-notification>")}})
    }

    fn of_agent(id: &str, mut line: Value) -> Value {
        (line["isSidechain"], line["agentId"]) = (true.into(), id.into());
        line
    }

    fn meta(id: &str, name: &str, call: &str, parent: &str) -> (String, Value) {
        let said = json!({"description": name, "agentType": "Explore", "model": "opus", "toolUseId": call, "parentAgentId": parent});
        (id.into(), said)
    }

    /// One who writes: the session, an agent, or claude of an agent beside its lines. Each is read in its order.
    enum Source {
        Lines(Vec<Value>),
        Beside((String, Value)),
        Said(Vec<(i64, Body)>),
    }

    /// What a node makes of them when it reads `order`, by the source each comes from.
    fn arrivals(session: &str, sources: &[Source], order: &[usize]) -> Vec<Arrival> {
        let (records, mut st) = (Claude.records().unwrap(), ParseState::default());
        let mut read = vec![0; sources.len()];
        let next = |&i: &usize| {
            let k = read[i];
            read[i] += 1;
            let (time_ms, facts, record) = match &sources[i] {
                Source::Lines(lines) => {
                    let mut line = lines[k].clone();
                    line["uuid"] = format!("{i}-{k}").into();
                    let raw = line.to_string();
                    let (facts, _, written) = crate::reindex::line(&Claude, &raw, &mut st);
                    let record = Record { kind: RecordKind::Line.into(), id: format!("{i}-{k}"), body: raw.into() };
                    (written.unwrap(), facts, Some(record))
                }
                Source::Beside((id, said)) => {
                    let fact = records.agent(id, &said.to_string()).unwrap();
                    let record =
                        Record { kind: RecordKind::Agent.into(), id: id.clone(), body: said.to_string().into() };
                    (DAY + 9_000_000, wire::of_agent(&fact).into_iter().collect(), Some(record))
                }
                Source::Said(said) => (said[k].0, vec![Fact { body: Some(said[k].1.clone()) }], None),
            };
            let event = Event { session: session.into(), time_ms, facts, ..Default::default() };
            Arrival { event, record, ..Default::default() }
        };
        order.iter().map(next).collect()
    }

    async fn hub() -> (tempfile::TempDir, Db, String) {
        let dir = tempfile::tempdir().unwrap();
        let db = Db::open(&dir.path().join("hub.db")).await.unwrap();
        let (node, _) = db.register_node("n", "0", 1).await.unwrap();
        (dir, db, node)
    }

    async fn session(db: &Db, node: &str, id: &str, ended_ms: Option<i64>) {
        let s = Session { id: id.into(), harness: "claude-code".into(), started_ms: 1, ended_ms, ..Default::default() };
        db.store_session(node, &s).await.unwrap();
    }

    /// An agent that starts another in the foreground, reports, is woken and meets a limit: what its file, its
    /// parent's, the small ones beside them and a hook say, read in many orders, comes to the same two agents,
    /// live and when the record is read again.
    #[tokio::test]
    async fn whatever_the_order_their_files_are_read_in_the_agents_are_the_same() {
        let (_dir, db, node) = hub().await;
        let limit = json!({"type": "assistant", "timestamp": at(62), "isApiErrorMessage": true, "error": "rate_limit",
            "message": {"model": "<synthetic>", "content": [{"type": "text", "text": "You've hit your limit"}]}});
        let sources = [
            Source::Lines(vec![
                call(
                    1,
                    "Agent",
                    "t1",
                    json!({"description": "Who calls push", "subagent_type": "Explore", "prompt": "Find"}),
                ),
                result(
                    2,
                    "t1",
                    json!({"status": "async_launched", "agentId": ONE, "resolvedModel": "claude-opus-5-5"}),
                ),
                note(30, ONE, "completed"),
                call(40, "SendMessage", "t2", json!({"to": ONE, "message": "And now?"})),
                result(41, "t2", json!({"resumedAgentId": ONE})),
                note(70, ONE, "failed"),
            ]),
            Source::Lines(vec![
                of_agent(ONE, call(3, "Agent", "t9", json!({"description": "inner"}))),
                of_agent(ONE, result(20, "t9", Value::Null)),
                of_agent(ONE, call(25, "Read", "t10", json!({"file_path": "a.rs"}))),
                of_agent(ONE, limit),
            ]),
            Source::Lines(vec![of_agent(TWO, call(10, "Bash", "t11", json!({"command": "ls"})))]),
            Source::Beside(meta(ONE, "Who calls push", "t1", "")),
            Source::Beside(meta(TWO, "inner", "t9", ONE)),
            Source::Said(vec![(DAY + 35_000, Body::AtWork(AtWork::default()))]),
        ];
        let mut left: Vec<usize> = Vec::new();
        for (i, s) in sources.iter().enumerate() {
            left.extend(std::iter::repeat_n(i, if let Source::Lines(l) = s { l.len() } else { 1 }));
        }
        let mut wanted: Option<Vec<Agent>> = None;
        let mut random: u64 = 1;
        for n in 0..300 {
            let mut order = left.clone();
            // As they stand, the other way round, and then in any.
            match n {
                0 => {}
                1 => order.reverse(),
                _ => {
                    for i in (1..order.len()).rev() {
                        random = random.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
                        order.swap(i, (random >> 33) as usize % (i + 1));
                    }
                }
            }
            let id = format!("s{n}");
            session(&db, &node, &id, None).await;
            let all = arrivals(&id, &sources, &order);
            // In one go, or one by one.
            if n % 2 == 0 {
                db.ingest(&node, all).await.unwrap();
            } else {
                for a in all {
                    db.ingest(&node, vec![a]).await.unwrap();
                }
            }
            let agents = db.agents(&id).await.unwrap();
            let wanted = wanted.get_or_insert_with(|| agents.clone());
            assert_eq!(&agents, wanted, "read in the order {order:?}");
        }
        let wanted = wanted.unwrap();
        let [one, two] = &wanted[..] else { panic!("{wanted:#?}") };
        assert_eq!((one.id.as_str(), one.state(), one.since_ms), (ONE, AgentState::Limit, DAY + 70_000));
        assert_eq!((one.error.as_str(), one.model.as_str()), ("You've hit your limit", "claude-opus-5-5"));
        assert_eq!((one.steps, one.tokens, one.started_ms), (2, 22, DAY + 2_000));
        assert_eq!(one.last.as_ref().map(|t| (t.name.as_str(), t.input.as_str())), Some(("Read", "a.rs")));
        assert_eq!(
            (two.id.as_str(), two.name.as_str(), two.parent.as_str(), two.call.as_str()),
            (TWO, "inner", ONE, "t9")
        );
        assert_eq!((two.state(), two.since_ms), (AgentState::Done, DAY + 20_000));
        assert_eq!((one.report.as_str(), two.report.as_str()), ("So. It is there.", "ok"));

        assert_eq!(crate::reindex::run(&db, None).await.unwrap(), (300, 0));
        for n in 0..300 {
            assert_eq!(db.agents(&format!("s{n}")).await.unwrap(), wanted);
        }
    }

    /// A fork made at a terminal has its parent's lines, each under the fork's own name, and none of the agents'
    /// files ([[RUN-20261225-ba4n8y]]): the agents those lines start are its parent's.
    #[tokio::test]
    async fn an_agent_of_which_nothing_is_beside_a_session_s_lines_is_another_s() {
        let (_dir, db, node) = hub().await;
        let lines = || {
            Source::Lines(vec![
                call(1, "Agent", "t1", json!({"description": "one"})),
                result(2, "t1", json!({"status": "async_launched", "agentId": ONE})),
            ])
        };
        for id in ["fork", "own", "listed"] {
            session(&db, &node, id, None).await;
        }
        db.ingest(&node, arrivals("fork", &[lines()], &[0, 0])).await.unwrap();
        assert!(db.agents("fork").await.unwrap().is_empty());
        let beside = Source::Beside(meta(ONE, "one", "t1", ""));
        db.ingest(&node, arrivals("own", &[lines(), beside], &[0, 0, 1])).await.unwrap();
        assert_eq!(db.agents("own").await.unwrap().len(), 1);
        // One that a hook lists works here.
        let listed = Source::Said(vec![(DAY + 3_000, Body::AtWork(AtWork { agents: vec![ONE.into()] }))]);
        db.ingest(&node, arrivals("listed", &[lines(), listed], &[0, 0, 1])).await.unwrap();
        assert_eq!(db.agents("listed").await.unwrap().len(), 1);
    }

    /// What an agent spent is read of its own rows alone: a session's can be ten thousand.
    #[tokio::test]
    async fn what_an_agent_spent_is_found_by_its_index() {
        let (_dir, db, _) = hub().await;
        let plan: Vec<(i64, i64, i64, String)> =
            sqlx::query_as(sqlx::AssertSqlSafe(format!("EXPLAIN QUERY PLAN {SPENT}")))
                .bind("s")
                .bind(ONE)
                .fetch_all(&db.pool)
                .await
                .unwrap();
        assert!(plan.iter().any(|p| p.3.contains("usage_messages_by_agent")), "{plan:?}");
    }

    /// Between two calls an agent is silent for minutes, in one it may be for an hour; and one that waits for
    /// another is as silent as that is.
    #[tokio::test]
    async fn an_agent_is_waited_for_as_long_as_one_that_works_can_be_silent() {
        let (_dir, db, node) = hub().await;
        session(&db, &node, "s", None).await;
        let sources = [
            Source::Lines(vec![
                call(1, "Agent", "t1", json!({"description": "one"})),
                result(2, "t1", json!({"status": "async_launched", "agentId": ONE})),
            ]),
            Source::Lines(vec![of_agent(ONE, call(100, "Agent", "t2", json!({"description": "two"})))]),
            Source::Beside(meta(TWO, "two", "t2", ONE)),
            Source::Lines(vec![of_agent(TWO, call(9_000, "Bash", "t3", json!({"command": "make"})))]),
            Source::Lines(vec![of_agent(
                TWO,
                json!({"type": "assistant", "timestamp": at(9_100), "message": {"content": [{"type": "text", "text": "Made."}]}}),
            )]),
            Source::Beside(meta(ONE, "one", "t1", "")),
        ];
        let mut silent = Vec::new();
        for a in arrivals("s", &sources, &[5, 0, 0, 1, 2, 3, 4]) {
            db.ingest(&node, vec![a]).await.unwrap();
            let mut c = db.pool.acquire().await.unwrap();
            let all = kept(&mut c, 1, Some(0)).await.unwrap().whole(&mut c, 1, None, 0).await.unwrap();
            silent.push(all.iter().map(|a| (a.silent_ms - DAY) / 1000).collect::<Vec<_>>());
            for a in &all {
                for (now_ms, waited_for) in [(a.silent_ms - 1, true), (a.silent_ms, false)] {
                    let all = kept(&mut c, 1, Some(0)).await.unwrap().whole(&mut c, 1, None, now_ms).await.unwrap();
                    assert_eq!(is_waited_for(all.iter().find(|b| b.id == a.id).unwrap()), waited_for);
                }
            }
        }
        let (short, long) = (SILENT_MS / 1000, SILENT_IN_CALL_MS / 1000);
        // The small file alone says nothing of when: that comes with the first line.
        assert_eq!(silent[..4], [vec![], vec![], vec![2 + short], vec![100 + long]]);
        assert_eq!(silent[5..], [vec![9_000 + long, 9_000 + long], vec![100 + long.max(9_000 + short), 9_100 + short]]);
    }

    /// A session's stream has no item of its agents', and a page of it is of its own lines; theirs are asked for
    /// by the agent. What is new of one comes whole with the event it came by, and changes the session's card
    /// when another number of them is at work.
    #[tokio::test]
    async fn an_agent_works_until_it_is_said_to_be_done_or_its_session_ends() {
        let (_dir, db, node) = hub().await;
        session(&db, &node, "s", None).await;
        let lines = Source::Lines(vec![
            call(1, "Agent", "t1", json!({"description": "one"})),
            result(2, "t1", json!({"status": "async_launched", "agentId": ONE})),
            call(3, "Agent", "t2", json!({"description": "two"})),
            result(4, "t2", json!({"status": "async_launched", "agentId": TWO})),
            note(9, ONE, "completed"),
        ]);
        let own = Source::Lines(vec![of_agent(TWO, call(5, "Bash", "t3", json!({"command": "ls"})))]);
        let (one, two) = (Source::Beside(meta(ONE, "one", "t1", "")), Source::Beside(meta(TWO, "two", "t2", "")));
        let all = arrivals("s", &[lines, own, one, two], &[2, 3, 0, 0, 0, 0, 1, 0]);
        let (mut told, mut reports) = (Vec::new(), Vec::new());
        for a in all {
            let s = db.ingest(&node, vec![a]).await.unwrap().pop().unwrap();
            told.push((s.agents.iter().map(|a| (a.name.clone(), a.state())).collect::<Vec<_>>(), s.shown));
            reports.push(s.agents.iter().map(|a| a.report.clone()).collect::<String>());
        }
        assert_eq!(reports[7], "So. It is there.", "told of with its end, on one line");
        let said = |name: &str, state| vec![(name.to_string(), state)];
        assert_eq!(
            told[2..],
            [
                // The session's first answer, by which its card has a model.
                (Vec::new(), true),
                (said("one", AgentState::Working), true),
                (Vec::new(), false),
                (said("two", AgentState::Working), true),
                (said("two", AgentState::Working), false),
                (said("one", AgentState::Done), true),
            ]
        );
        let names = async || {
            let s = db.session(&node, "s").await.unwrap().unwrap();
            s.agents.into_iter().map(|a| a.name).collect::<Vec<_>>()
        };
        assert_eq!(names().await, ["two"]);
        // Its report, which the line before had not said, is the notification's.
        let last = db.session_events("s", 7, 9).await.unwrap().pop().unwrap().0;
        let Some(Body::Item(i)) = &last.facts[1].body else { panic!("{last:?}") };
        let m = i.message.as_ref().unwrap();
        assert_eq!(
            (i.text.as_str(), m.from(), m.agent.as_str(), m.report),
            ("So.\n\nIt is there.", From::Agent, ONE, true)
        );

        assert_eq!(db.events_of("s", TWO, 0, 9).await.unwrap().len(), 1);
        assert_eq!((db.page_start("s", "", 0, 2).await.unwrap(), db.page_start("s", TWO, 0, 1).await.unwrap()), (6, 7));

        let over = State { ended_ms: Some(DAY + 60_000), ..Default::default() };
        let over = db.said(&node, "s", DAY + 60_000, vec![Fact { body: Some(Body::State(over)) }]).await.unwrap();
        assert_eq!(
            over[0].agents.iter().map(|a| (a.name.as_str(), a.state())).collect::<Vec<_>>(),
            [("two", AgentState::Lost)]
        );
        assert!(names().await.is_empty());
        // Woken, it has yet to report on that.
        let woken =
            Agent { id: ONE.into(), state: AgentState::Working.into(), since_ms: DAY + 70_000, ..Default::default() };
        let woken = vec![Fact { body: Some(Body::Agent(woken)) }];
        assert_eq!(db.said(&node, "s", DAY + 70_000, woken).await.unwrap()[0].agents[0].report, "");
    }
}
