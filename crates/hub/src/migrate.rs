//! `saarthi-hub migrate-v1`: the record from before events v2 (ADR-0101) read once into a new file of
//! today's. A harness's lines and hooks become records with the facts read from them, by the code that
//! stores a node's; the node's own reports become facts with no record; a session's turns are found with
//! the whole of it in view ([`past`]). The old file is only read: it is the way back.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use anyhow::{Context as _, Result, bail};
use saarthi_harness::claude::past::{self, Past, PastTurn};
use saarthi_harness::claude::{Claude, stream};
use saarthi_harness::fact::{Body as Said, Ended as SaidEnded, Turn as SaidTurn};
use saarthi_harness::{NoFiles, Observer, ParseState, wire};
use saarthi_proto::event::v1::Launch;
use saarthi_proto::event::v2::{
    CloseReason, Context, Event, Fact, Queue, Queued, Record, RecordKind, Request, RequestClosed, RequestKind, State,
    Title, fact::Body,
};
use saarthi_proto::prost::Message;
use serde_json::Value;
use sqlx::sqlite::{SqliteConnectOptions, SqliteConnection, SqliteJournalMode, SqlitePoolOptions, SqliteSynchronous};
use sqlx::{AssertSqlSafe, Connection, Row, SqlitePool};
use tokio::sync::mpsc;
use tokio::task::JoinHandle;

use crate::db::new_session_id;
use crate::keep::{HEALTH_DAYS, inherit};
use crate::record::{Arrival, Batch, line_along};
use crate::reindex::line;

/// Tables whose rows are the same in both, as far as both have a column.
const SAME: [&str; 15] = [
    "nodes",
    "label_rules",
    "answer_accounts",
    "usage_alerts",
    "people",
    "tokens",
    "passkeys",
    "enrolments",
    "admin_sessions",
    "policies",
    "refusals",
    "activity",
    "calls",
    "push_endpoints",
    "drafts",
];

/// How many sessions are read and parsed at a time beside the one being written.
const AHEAD: usize = 2;

/// What became of the record, in counts.
#[derive(Debug, Default)]
pub struct Report(Vec<(&'static str, i64)>);

impl Report {
    fn add(&mut self, what: &'static str, n: usize) {
        self.set(what, n as i64);
    }

    fn set(&mut self, what: &'static str, n: i64) {
        match self.0.iter_mut().find(|(w, _)| *w == what) {
            Some((_, sum)) => *sum += n,
            None => self.0.push((what, n)),
        }
    }

    pub fn get(&self, what: &str) -> i64 {
        self.0.iter().find(|(w, _)| *w == what).map_or(0, |(_, n)| *n)
    }
}

impl std::fmt::Display for Report {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.0.iter().filter(|(_, n)| *n != 0).try_for_each(|(what, n)| writeln!(f, "{n:>10}  {what}"))
    }
}

/// Reads the record at `from` into a new file `to`, which is there once it is whole: until then it is
/// `to` with `.part` after it, left behind by a run that failed and begun again by the next.
pub async fn run(from: &Path, to: &Path) -> Result<Report> {
    if to.exists() {
        bail!("{} is there already: name a file that is not", to.display());
    }
    if !from.is_file() {
        bail!("there is no database at {}", from.display());
    }
    let part = beside(to, ".part");
    for left in ["", "-wal", "-shm", "-journal"] {
        let _ = std::fs::remove_file(beside(&part, left));
    }
    let old = SqlitePoolOptions::new()
        .max_connections(AHEAD as u32 + 1)
        .connect_with(SqliteConnectOptions::new().filename(from).read_only(true))
        .await
        .with_context(|| format!("opening {}", from.display()))?;
    let v1: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM pragma_table_info('events') WHERE name = 'payload')
         AND EXISTS (SELECT 1 FROM pragma_table_info('usage_messages'))",
    )
    .fetch_one(&old)
    .await?;
    if !v1 {
        bail!("{} is not a database of a hub from 0.28.8 to 0.29", from.display());
    }
    // What ran under it would be taken for a session of the machine's own login.
    let local: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM claude_tokens WHERE name = ?1) OR EXISTS (SELECT 1 FROM claude_secrets WHERE name = ?1)",
    )
    .bind(crate::accounts::LOCAL)
    .fetch_one(&old)
    .await?;
    if local {
        bail!(
            "an account there is called local, which is what a machine's own login is called now: give it another name \
             first, as the guide's page on the new record says (Names that changed)"
        );
    }
    let mut watch = old.acquire().await?;
    let version = "PRAGMA data_version";
    let before: i64 = sqlx::query_scalar(version).fetch_one(&mut *watch).await?;

    // A new file, whole or thrown away: no journal, and one sync at its end.
    let options = SqliteConnectOptions::new()
        .filename(&part)
        .create_if_missing(true)
        .journal_mode(SqliteJournalMode::Off)
        .synchronous(SqliteSynchronous::Off)
        .pragma("cache_size", "-200000");
    let mut new = SqliteConnection::connect_with(&options).await?;
    sqlx::migrate!("./migrations").run(&mut new).await?;
    let quoted = from.to_string_lossy().replace('%', "%25").replace('?', "%3f").replace('#', "%23");
    sqlx::query("ATTACH ?1 AS v1").bind(format!("file:{quoted}?mode=ro")).execute(&mut new).await?;

    let mut report = Report::default();
    let sessions = begin(&mut new, &mut report).await?;
    write_sessions(&old, &mut new, sessions, &mut report).await?;
    finish(&mut new, &mut report).await?;
    // The rules and labels came after the migration that says whose they are.
    let labels = include_str!("../migrations/0009_labels.sql");
    let (_, there) = labels.split_once("-- What is there:").expect("its second part");
    sqlx::raw_sql(there.split_once('\n').expect("its lines").1).execute(&mut new).await?;
    let after: i64 = sqlx::query_scalar(version).fetch_one(&mut *watch).await?;
    if before != after {
        bail!("something wrote to {} meanwhile: stop the hub, then run this again", from.display());
    }
    sqlx::query("DETACH v1").execute(&mut new).await?;
    new.close().await?;
    drop(watch);
    old.close().await;
    std::fs::File::open(&part)?.sync_all()?;
    std::fs::rename(&part, to)?;
    if let Some(dir) = to.parent().filter(|d| !d.as_os_str().is_empty()) {
        std::fs::File::open(dir)?.sync_all()?;
    }
    Ok(report)
}

pub(crate) fn beside(path: &Path, more: &str) -> PathBuf {
    let mut name = path.as_os_str().to_owned();
    name.push(more);
    name.into()
}

/// A session of the old record.
#[derive(Clone)]
struct Old {
    n: i64,
    node_id: String,
    own: String,
    id: String,
    ended: bool,
}

/// Copies what is no session's, and gives each session its id; the sessions, parents first.
async fn begin(new: &mut SqliteConnection, report: &mut Report) -> Result<Vec<Old>> {
    for table in SAME {
        let columns: Vec<(String, String)> = sqlx::query_as(AssertSqlSafe(format!(
            "SELECT o.name, n.name FROM pragma_table_info('{table}', 'v1') o JOIN pragma_table_info('{table}', 'main') n
             ON o.name = CASE n.name WHEN 'account' THEN 'claude_token' WHEN 'default_account' THEN 'default_claude_token' ELSE n.name END"
        )))
        .fetch_all(&mut *new)
        .await?;
        if columns.is_empty() {
            report.add("tables the old file lacks", 1);
            continue;
        }
        let (from, to): (Vec<String>, Vec<String>) = columns.into_iter().unzip();
        let copy = format!("INSERT INTO main.{table} ({}) SELECT {} FROM v1.{table}", to.join(", "), from.join(", "));
        sqlx::raw_sql(AssertSqlSafe(copy)).execute(&mut *new).await?;
    }
    // An account was two rows: what the hub knew of its token, and one more when it was added on the admin page
    // or revoked there. A revocation is of the token it had then.
    let done = sqlx::query(
        "INSERT INTO main.accounts (name, person, fingerprint, first_seen_ms, expires_ms, reminded_ms, default_model,
             windows_ms, five_hour_pct, five_hour_resets_s, seven_day_pct, seven_day_resets_s, nonce, sealed,
             added_ms, added_by, revoked_ms, revoked_by)
         SELECT name, iif(s.bootstrap = 0, s.person, ''), coalesce(t.fingerprint, s.fingerprint),
             coalesce(t.first_seen_ms, s.created_ms), t.expires_ms, t.reminded_ms, coalesce(t.default_model, ''),
             t.usage_ms, t.five_hour_pct, t.five_hour_resets_s, t.seven_day_pct, t.seven_day_resets_s,
             iif(s.revoked_ms IS NULL, s.nonce, NULL), iif(s.revoked_ms IS NULL, s.sealed, NULL),
             iif(s.bootstrap = 0, s.created_ms, NULL), iif(s.bootstrap = 0, s.created_by, NULL),
             iif(s.fingerprint = coalesce(t.fingerprint, s.fingerprint), s.revoked_ms, NULL),
             iif(s.fingerprint = coalesce(t.fingerprint, s.fingerprint), s.revoked_by, NULL)
         FROM v1.claude_tokens t FULL JOIN v1.claude_secrets s USING (name)",
    )
    .execute(&mut *new)
    .await?;
    report.add("accounts", done.rows_affected() as usize);
    // Where each node's numbering stands, so that what it sends again is known.
    sqlx::raw_sql(
        "UPDATE main.nodes SET last_seq = coalesce((SELECT max(seq) FROM v1.events e WHERE e.node_id = nodes.id), 0);
         CREATE TEMP TABLE reported (id TEXT PRIMARY KEY, totals TEXT) WITHOUT ROWID;
         CREATE TEMP TABLE ids (node_id TEXT, own TEXT, id TEXT, PRIMARY KEY (node_id, own)) WITHOUT ROWID;",
    )
    .execute(&mut *new)
    .await?;
    let mut sessions = Vec::new();
    let mut parents = HashMap::new();
    for r in sqlx::query("SELECT rowid AS n, node_id, id, parent_id, ended_ms FROM v1.sessions ORDER BY rowid")
        .fetch_all(&mut *new)
        .await?
    {
        let ended = r.get::<Option<i64>, _>("ended_ms").is_some();
        let s = Old { n: r.get("n"), node_id: r.get("node_id"), own: r.get("id"), id: new_session_id(), ended };
        parents.insert(s.own.clone(), r.get::<String, _>("parent_id"));
        sessions.push(s);
    }
    let deleted: Vec<(String, String)> =
        sqlx::query_as("SELECT node_id, session_id FROM v1.deleted_sessions").fetch_all(&mut *new).await?;
    report.add("sessions deleted, their names kept", deleted.len());
    let deleted = deleted.into_iter().map(|(node, own)| (node, own, new_session_id()));
    let ids = sessions.iter().map(|s| (s.node_id.clone(), s.own.clone(), s.id.clone()));
    for (node, own, id) in ids.chain(deleted) {
        sqlx::query("INSERT OR IGNORE INTO ids VALUES (?1, ?2, ?3)")
            .bind(node)
            .bind(own)
            .bind(id)
            .execute(&mut *new)
            .await?;
    }
    sqlx::raw_sql(
        "INSERT INTO main.deleted_sessions (node_id, session_id, deleted_ms, harness_session)
           SELECT d.node_id, i.id, d.deleted_ms, d.session_id FROM v1.deleted_sessions d
           JOIN ids i ON i.node_id = d.node_id AND i.own = d.session_id;
         INSERT INTO main.session_accounts (node_id, session_id, account, from_ms)
           SELECT a.node_id, i.id, a.claude_token, a.from_ms FROM v1.session_accounts a
           JOIN ids i ON i.node_id = a.node_id AND i.own = a.session_id ORDER BY a.rowid;
         UPDATE main.drafts SET session_id = i.id FROM ids i WHERE i.node_id = drafts.node_id AND i.own = drafts.session_id;",
    )
    .execute(&mut *new)
    .await?;
    // A policy names a session by its node and id, and some things by names they had.
    let policies: Vec<(String, String)> =
        sqlx::query_as("SELECT id, text FROM main.policies").fetch_all(&mut *new).await?;
    for (id, text) in policies {
        let named = |text: String, s: &Old| {
            text.replace(&format!("{}/{}", s.node_id, s.own), &format!("{}/{}", s.node_id, s.id))
        };
        let now = crate::authz::by_todays_names(&sessions.iter().fold(text.clone(), named));
        if now != text {
            report.add("policies that name a session or an account's rights, now by their new names", 1);
            sqlx::query("UPDATE main.policies SET text = ?2 WHERE id = ?1")
                .bind(id)
                .bind(now)
                .execute(&mut *new)
                .await?;
        }
    }
    let depth = |own: &str| {
        let mut seen = HashSet::new();
        let mut at = own.to_string();
        while seen.insert(at.clone()) {
            match parents.get(&at) {
                Some(p) if !p.is_empty() => at.clone_from(p),
                _ => break,
            }
        }
        seen.len()
    };
    sessions.sort_by_cached_key(|s| (depth(&s.own), s.n));
    Ok(sessions)
}

/// What a session's part of the record becomes, in order.
struct Built {
    steps: Vec<Step>,
    /// The node's last word on its tokens by model, for a session whose lines are gone.
    totals: String,
    counts: Report,
}

struct Step {
    arrival: Arrival,
    /// Who closed a request and how, which the hub knew.
    decided: Option<(String, String)>,
}

async fn write_sessions(
    old: &SqlitePool,
    new: &mut SqliteConnection,
    sessions: Vec<Old>,
    report: &mut Report,
) -> Result<()> {
    // Read and parsed side by side, taken in order.
    let (tx, mut building) = mpsc::channel::<(Old, JoinHandle<Result<Built>>)>(AHEAD - 1);
    let old = old.clone();
    let feeder = tokio::spawn(async move {
        for s in sessions {
            let (old, of) = (old.clone(), s.clone());
            let built = tokio::spawn(async move { load(&old, &of).await });
            if tx.send((s, built)).await.is_err() {
                return;
            }
        }
    });
    while let Some((s, built)) = building.recv().await {
        let built = built.await??;
        let mut tx = new.begin().await?;
        write_session(&mut tx, &s, built, report).await.with_context(|| format!("session {}", s.own))?;
        tx.commit().await?;
        report.add("sessions", 1);
    }
    feeder.await?;
    Ok(())
}

async fn load(old: &SqlitePool, s: &Old) -> Result<Built> {
    let rows = sqlx::query(
        "SELECT seq, time_ms, source, kind, payload, line_id FROM events WHERE node_id = ?1 AND session_id = ?2 ORDER BY seq",
    )
    .bind(&s.node_id)
    .bind(&s.own)
    .fetch_all(old)
    .await?;
    let held = sqlx::query(
        "SELECT id, kind, tool_name, tool_input, created_ms, closed_ms, reason, resolution FROM pending
         WHERE node_id = ?1 AND session_id = ?2 ORDER BY created_ms, rowid",
    )
    .bind(&s.node_id)
    .bind(&s.own)
    .fetch_all(old)
    .await?;
    let rows = rows.into_iter().map(|r| Row1 {
        seq: r.get("seq"),
        time_ms: r.get("time_ms"),
        source: r.get("source"),
        kind: r.get("kind"),
        payload: r.get("payload"),
        line_id: r.get::<Option<String>, _>("line_id").unwrap_or_default(),
    });
    let held = held.iter().map(|r| Held {
        id: r.get("id"),
        kind: r.get("kind"),
        tool: r.get("tool_name"),
        input: r.get("tool_input"),
        created_ms: r.get("created_ms"),
        closed_ms: r.get("closed_ms"),
        reason: r.get::<Option<String>, _>("reason").unwrap_or_default(),
        resolution: r.get::<Option<String>, _>("resolution").unwrap_or_default(),
    });
    let (rows, held, ended) = (rows.collect(), held.collect(), s.ended);
    Ok(tokio::task::spawn_blocking(move || build(rows, held, ended)).await?)
}

struct Row1 {
    seq: i64,
    time_ms: i64,
    source: String,
    kind: String,
    payload: String,
    line_id: String,
}

struct Held {
    id: String,
    kind: String,
    tool: String,
    input: String,
    created_ms: i64,
    closed_ms: Option<i64>,
    reason: String,
    resolution: String,
}

fn step(time_ms: i64, facts: Vec<Fact>, record: Option<Record>) -> Step {
    let event = Event { time_ms, facts, ..Default::default() };
    Step { arrival: Arrival { link_seq: 0, event, record }, decided: None }
}

fn build(rows: Vec<Row1>, held: Vec<Held>, ended: bool) -> Built {
    let (mut counts, mut totals) = (Report::default(), String::new());
    let mut st = ParseState::default();
    let times: Vec<i64> = rows.iter().map(|r| r.time_ms).collect();
    let mut marks = past::Marks::default();

    // Each event, with when it was written and, of the session's own thread, its line.
    let mut per: Vec<Vec<Step>> = Vec::with_capacity(rows.len());
    let mut written = Vec::with_capacity(rows.len());
    let mut last_line = Vec::with_capacity(rows.len());
    let mut last = String::new();
    for (i, r) in rows.into_iter().enumerate() {
        let v: &Value = &serde_json::from_str(&r.payload).unwrap_or_default();
        match (r.source.as_str(), r.kind.as_str()) {
            ("EVENT_SOURCE_TRANSCRIPT", _) => marks.add(i, Past::Line(v)),
            ("EVENT_SOURCE_DAEMON", "interrupted") => marks.add(i, Past::Interrupted),
            ("EVENT_SOURCE_DAEMON", "killed") => marks.add(i, Past::Killed),
            ("EVENT_SOURCE_HOOK", _) => marks.add(i, Past::Hook(v)),
            // A report of the node's, which says nothing of a turn.
            _ => {}
        }
        let mut steps = Vec::new();
        let mut time_ms = r.time_ms;
        let before = |call: String, text: String, counts: &mut Report| {
            counts.add("files before an edit, which no line has", 1);
            step(r.time_ms, Vec::new(), Some(Record { kind: RecordKind::Before.into(), id: call, body: text.into() }))
        };
        match r.source.as_str() {
            "EVENT_SOURCE_TRANSCRIPT" => {
                let id = if r.line_id.is_empty() { format!("line-{}", r.seq) } else { r.line_id };
                let (said, facts, at) = line(&Claude, &r.payload, &mut st);
                time_ms = at.unwrap_or(time_ms);
                if past::is_main(v) {
                    last.clone_from(&id);
                }
                counts.add("lines", 1);
                let record = Record { kind: RecordKind::Line.into(), id, body: r.payload.into() };
                steps.push(step(time_ms, said, Some(record)));
                for f in facts {
                    if let Said::Before { call, text } = f.body {
                        steps.push(before(call, text, &mut counts));
                    }
                }
            }
            "EVENT_SOURCE_HOOK" => {
                let id = format!("hook-{}", r.seq);
                let hook = Claude.hook(v, &NoFiles).unwrap_or_default();
                let said = wire::of_hook(&hook.facts, &id);
                if hook.keep {
                    counts.add("hooks kept whole", 1);
                    let record = Record { kind: RecordKind::Hook.into(), id, body: r.payload.into() };
                    steps.push(step(time_ms, said, Some(record)));
                } else {
                    counts.add("hooks whose body the lines have or nothing reads", 1);
                    if !said.is_empty() {
                        steps.push(step(time_ms, said, None));
                    }
                }
                if let Some((call, text)) = hook.before
                    && let Some(f) = st.before(&call, text)
                    && let Said::Before { call, text } = f.body
                {
                    steps.push(before(call, text, &mut counts));
                }
            }
            _ if r.kind == "usage" => {
                counts.add("reports of usage, which the lines add up to", 1);
                totals.clone_from(&r.payload);
            }
            _ => match reported(&r.kind, v) {
                Some(state) => {
                    counts.add("other reports of the node's", 1);
                    steps.push(step(time_ms, vec![wire::fact(Body::State(state))], None));
                }
                None if matches!(r.kind.as_str(), "interrupted" | "killed") => {}
                None => counts.add("events of a kind nothing knows, left behind", 1),
            },
        }
        per.push(steps);
        written.push(time_ms);
        last_line.push(last.clone());
    }

    let turns = marks.turns(ended);
    counts.add("turns", turns.len());

    // The requests go in where the record stood when each was made and closed.
    let mut asked: Vec<(usize, Step)> = Vec::new();
    for h in held {
        counts.add("requests", 1);
        let at = |t: i64| times.partition_point(|x| *x <= t);
        let kind = RequestKind::from_str_name(&h.kind.replace("PENDING_KIND", "REQUEST_KIND")).unwrap_or_default();
        let request = Request { id: h.id.clone(), kind: kind.into(), tool: h.tool, input_json: h.input };
        asked.push((at(h.created_ms), step(h.created_ms, vec![wire::fact(Body::Request(request))], None)));
        if let Some(closed_ms) = h.closed_ms {
            let reason = CloseReason::from_str_name(&h.reason.replace("RELEASE_REASON", "CLOSE_REASON"));
            let closed = RequestClosed { id: h.id, reason: reason.unwrap_or_default().into(), ..Default::default() };
            let v: Value = serde_json::from_str(&h.resolution).unwrap_or_default();
            let text = |k: &str| v[k].as_str().unwrap_or_default().to_string();
            let decided = Some((text("by"), text("decision")));
            asked.push((
                at(closed_ms),
                Step { decided, ..step(closed_ms, vec![wire::fact(Body::Closed(closed))], None) },
            ));
        }
    }
    asked.sort_by_key(|h| h.0);

    let turn = |t: &PastTurn, at: usize, ended: bool| {
        let time_ms = written.get(at).copied().unwrap_or_default();
        let ended = t.reason.filter(|_| ended).map(|reason| SaidEnded {
            reason,
            reply: t.reply.clone(),
            duration_ms: t.duration_ms,
            maybe_early: false,
        });
        let last = t.end.and_then(|e| last_line.get(e)).cloned().unwrap_or_default();
        step(
            time_ms,
            vec![wire::fact(Body::Turn(wire::turn(&SaidTurn { id: t.id.clone(), at_ms: time_ms, ended }, &last)))],
            None,
        )
    };
    let (mut starts, mut ends) = (turns.iter().peekable(), turns.iter().filter(|t| t.end.is_some()).peekable());
    let mut asked = asked.into_iter().peekable();
    let mut steps = Vec::new();
    for (i, here) in per.into_iter().enumerate() {
        while let Some(t) = starts.next_if(|t| t.start <= i) {
            steps.push(turn(t, t.start, false));
        }
        steps.extend(here);
        while let Some((_, s)) = asked.next_if(|h| h.0 <= i + 1) {
            steps.push(s);
        }
        while let Some(t) = ends.next_if(|t| t.end.is_some_and(|e| e <= i)) {
            steps.push(turn(t, t.by, true));
        }
    }
    steps.extend(asked.map(|h| h.1));
    Built { steps, totals, counts }
}

/// What the node reported beside its harness's words.
fn reported(kind: &str, v: &Value) -> Option<State> {
    let text = |k: &str| v[k].as_str().unwrap_or_default().to_string();
    Some(match kind {
        "context" => State {
            context: Some(Context {
                used: v["total_tokens"].as_u64()?,
                max: v["max_tokens"].as_u64()?,
                percentage: v["percentage"].as_f64().unwrap_or_default(),
            }),
            ..Default::default()
        },
        "queue" => {
            let queued = |q: &Value| Queued {
                id: q["id"].as_str().unwrap_or_default().into(),
                text: q["text"].as_str().unwrap_or_default().into(),
                time_ms: q["time_ms"].as_i64().unwrap_or_default(),
            };
            let items = v["items"].as_array().into_iter().flatten().map(queued).collect();
            State { queue: Some(Queue { items }), ..Default::default() }
        }
        "meta" => State {
            title: Some(Title { text: text("title"), source: text("title_source") }),
            branch: Some(text("git_branch")),
            parent: Some(text("parent_id")).filter(|p| !p.is_empty()),
            ..Default::default()
        },
        "rate_limit" => State { windows: Some(wire::windows(&stream::windows(v))), ..Default::default() },
        _ => return None,
    })
}

async fn write_session(c: &mut SqliteConnection, s: &Old, built: Built, report: &mut Report) -> Result<()> {
    sqlx::query(
        "INSERT INTO main.sessions (n, id, node_id, harness, harness_session, cwd, transcript_path, launch, pid,
             account_label, status, started_ms, ended_ms, profile, account, permission_mode, prompt_suggestion,
             background_tasks, launched_by, labels)
         SELECT ?1, ?2, node_id, harness, id, cwd, transcript_path, launch, pid, account_label, status, started_ms,
             ended_ms, profile, claude_token, permission_mode, prompt_suggestion, background_tasks, launched_by, labels
         FROM v1.sessions WHERE rowid = ?1",
    )
    .bind(s.n)
    .bind(&s.id)
    .execute(&mut *c)
    .await?;
    // What a client may offer for it, which its node no longer says.
    let (harness, launch): (String, String) =
        sqlx::query_as("SELECT harness, launch FROM main.sessions WHERE n = ?1").bind(s.n).fetch_one(&mut *c).await?;
    if let Some(harness) = saarthi_harness::named(&harness) {
        let origin = wire::origin(Launch::from_str_name(&launch).unwrap_or_default());
        sqlx::query("UPDATE main.sessions SET caps = ?2 WHERE n = ?1")
            .bind(s.n)
            .bind(wire::caps(&harness.caps(origin)).encode_to_vec())
            .execute(&mut *c)
            .await?;
    }
    let Built { mut steps, totals, counts } = built;
    counts.0.iter().for_each(|(what, n)| report.set(what, *n));

    // A fork reads its first lines from its parent as far as that has them, in order (ADR-0099).
    let parent: Option<(String, i64)> = sqlx::query_as(
        "SELECT p.id, p.n FROM v1.sessions o JOIN main.sessions p ON p.harness_session = o.parent_id AND p.n <> o.rowid
         WHERE o.rowid = ?1 AND o.parent_id <> '' ORDER BY p.node_id <> o.node_id LIMIT 1",
    )
    .bind(s.n)
    .fetch_optional(&mut *c)
    .await?;
    if let Some((parent, n)) = parent {
        let (mut upto, mut held, mut cut) = (0, HashSet::new(), 0);
        for (i, step) in steps.iter().enumerate() {
            let Some(r) = step.arrival.record.as_ref().filter(|r| r.kind() == RecordKind::Line) else { continue };
            match line_along(c, n, &r.id).await? {
                Some(seq) if seq > upto => (upto, cut) = (seq, i + 1),
                _ => break,
            }
            held.insert(i);
        }
        if upto > 0 {
            inherit(c, &s.id, &parent, upto).await?;
            report.add("forks that now read their first lines from their parent", 1);
            report.add("lines of those, stored once now", held.len());
            let mut i = 0;
            steps.retain(|s| {
                i += 1;
                let turn = s.arrival.event.facts.iter().any(|f| matches!(f.body, Some(Body::Turn(_))));
                !held.contains(&(i - 1)) && !(turn && i <= cut)
            });
        }
    }

    let mut batch = Batch::new(c, &s.node_id);
    for Step { mut arrival, decided } in steps {
        if let (Some((by, decision)), Some(Body::Closed(closed))) =
            (decided, arrival.event.facts.first().and_then(|f| f.body.as_ref()))
        {
            batch.decided(&closed.id, &by, &decision).await?;
        }
        arrival.event.session.clone_from(&s.id);
        report.add("events", usize::from(batch.take(arrival).await?.is_some()));
    }
    batch.close().await?;
    if !totals.is_empty() {
        sqlx::query("INSERT INTO reported VALUES (?1, ?2)").bind(&s.id).bind(told(&totals)).execute(&mut *c).await?;
    }
    Ok(())
}

/// The node's totals as a session's row has them, less what it counted of the messages claude writes itself.
fn told(totals: &str) -> String {
    let models: serde_json::Map<String, Value> = serde_json::from_str(totals).unwrap_or_default();
    let of = |(model, mut n): (String, Value)| {
        n["model"] = model.into();
        n
    };
    Value::Array(models.into_iter().filter(|(model, _)| !model.starts_with('<')).map(of).collect()).to_string()
}

/// What was counted of lines that are gone, and what needs every session there.
async fn finish(c: &mut SqliteConnection, report: &mut Report) -> Result<()> {
    let mut count = async |what, sql: &'static str| -> Result<()> {
        let done = sqlx::query(sql).execute(&mut *c).await?;
        report.set(what, done.rows_affected() as i64);
        Ok(())
    };
    count(
        "answers counted of lines that are gone, carried over",
        "INSERT INTO main.usage_messages (node_id, session_id, message_id, seq, copy, time_ms, model, effort, agent,
             input, output, cache_read, cache_write, tool_uses, request_id)
         SELECT o.node_id, i.id, o.message_id, 0, 0, o.time_ms, o.model, o.effort, iif(o.sidechain, '?', ''), o.input, o.output,
             o.cache_read, o.cache_write, o.tool_uses, o.request_id
         FROM v1.usage_messages o JOIN ids i ON i.node_id = o.node_id AND i.own = o.session_id
         LEFT JOIN main.sessions s ON s.id = i.id
         -- one a fork reads from its parent now is there under that
         WHERE NOT EXISTS (SELECT 1 FROM main.usage_messages u WHERE u.message_id = o.message_id
                           AND (u.session_id = i.id OR s.inherits IS NOT NULL))",
    )
    .await?;
    count(
        "sessions whose token totals are the node's last word, their lines gone",
        "UPDATE main.sessions SET usage = r.totals FROM reported r WHERE r.id = sessions.id
         AND (SELECT total(value ->> 'messages') FROM json_each(r.totals))
           > (SELECT total(value ->> 'messages') FROM json_each(iif(sessions.usage = '', '[]', sessions.usage)))",
    )
    .await?;
    count(
        "prompts counted of lines that are gone, carried over",
        "INSERT OR IGNORE INTO main.session_prompts (node_id, session_id, line_id, time_ms)
         SELECT o.node_id, i.id, o.line_id, o.time_ms FROM v1.session_prompts o
         JOIN ids i ON i.node_id = o.node_id AND i.own = o.session_id
         WHERE NOT EXISTS (SELECT 1 FROM v1.events e WHERE e.node_id = o.node_id AND e.session_id = o.session_id
                           AND e.line_id = o.line_id)",
    )
    .await?;
    // Retention kept no answer of a session it thinned: one with counts of such, and no answer from before the
    // last of them. What was dropped is not taken again, up to its end unless it went on since.
    count(
        "sessions that retention thinned",
        "UPDATE main.sessions SET thinned_ms = g.upto FROM (
           SELECT i.id, max(gone.at, iif(EXISTS (SELECT 1 FROM v1.events e WHERE e.node_id = i.node_id AND e.session_id = i.own
                                                 AND e.source = 'EVENT_SOURCE_TRANSCRIPT' AND e.time_ms > gone.at),
                                         0, coalesce(s.ended_ms, 0))) AS upto
           FROM (SELECT session_id, max(time_ms) AS at FROM (
                   SELECT session_id, time_ms FROM main.usage_messages WHERE seq = 0
                   UNION ALL SELECT p.session_id, p.time_ms FROM main.session_prompts p JOIN ids i ON i.id = p.session_id
                   WHERE NOT EXISTS (SELECT 1 FROM v1.events e WHERE e.node_id = i.node_id AND e.session_id = i.own
                                     AND e.line_id = p.line_id)) GROUP BY session_id) gone
           JOIN ids i ON i.id = gone.session_id JOIN main.sessions s ON s.id = i.id
           WHERE NOT EXISTS (SELECT 1 FROM v1.events e WHERE e.node_id = i.node_id AND e.session_id = i.own
                             AND e.source = 'EVENT_SOURCE_TRANSCRIPT' AND e.kind = 'assistant' AND e.time_ms <= gone.at)
             AND s.inherits IS NULL) g
         WHERE g.id = sessions.id",
    )
    .await?;
    // Titles as the old hub had them, though their reports are gone.
    sqlx::query(
        "UPDATE main.sessions SET title = o.title, title_source = o.title_source, git_branch = o.git_branch,
             parent_id = CASE WHEN sessions.parent_id = '' THEN o.parent ELSE sessions.parent_id END
         FROM (SELECT v.rowid AS n, v.title, v.title_source, v.git_branch, coalesce(
                 (SELECT i.id FROM ids i WHERE i.own = v.parent_id AND i.node_id = v.node_id),
                 (SELECT min(i.id) FROM ids i WHERE i.own = v.parent_id), v.parent_id) AS parent
               FROM v1.sessions v) o WHERE o.n = sessions.n",
    )
    .execute(&mut *c)
    .await?;
    // An answer in several sessions counts for the one it counted for.
    sqlx::raw_sql(
        "CREATE TEMP TABLE owners AS SELECT m.message_id, coalesce(
             (SELECT u.session_id FROM v1.usage_messages o JOIN ids i ON i.node_id = o.node_id AND i.own = o.session_id
              JOIN main.usage_messages u ON u.session_id = i.id AND u.message_id = o.message_id
              WHERE o.message_id = m.message_id),
             (SELECT u.session_id FROM main.usage_messages u JOIN main.sessions s ON s.id = u.session_id
              WHERE u.message_id = m.message_id ORDER BY s.n LIMIT 1)) AS id
           FROM (SELECT message_id FROM main.usage_messages GROUP BY message_id HAVING count(*) > 1) m;
         CREATE UNIQUE INDEX temp.owners_by_message ON owners (message_id);
         UPDATE main.usage_messages SET copy = session_id <> o.id FROM owners o
           WHERE o.message_id = usage_messages.message_id;",
    )
    .execute(&mut *c)
    .await?;
    let mut count = async |what, sql: String| -> Result<()> {
        let done = sqlx::query(AssertSqlSafe(sql)).execute(&mut *c).await?;
        report.set(what, done.rows_affected() as i64);
        Ok(())
    };
    count(
        "titles and directories to search",
        "INSERT OR REPLACE INTO main.search_title (rowid, title, cwd) SELECT n, title, cwd FROM main.sessions".into(),
    )
    .await?;
    count(
        "health samples, those of the last seven days",
        format!(
            "INSERT INTO main.health (node_id, time_ms, metric, value) SELECT node_id, time_ms, metric, value FROM v1.health
             WHERE time_ms >= (SELECT max(last_seen_ms) FROM v1.nodes) - {}",
            HEALTH_DAYS * 86_400_000
        ),
    )
    .await?;
    Ok(())
}
