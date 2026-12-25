//! `migrate <v1> <v2>`: a new file with the record as records and facts. Readers parse a session each, one
//! connection writes. A session is numbered by when v1 first had it, and a row's id is its session's number and its own.

use std::collections::HashMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use anyhow::Result;
use prost::Message;
use serde_json::Value;
use sqlx::sqlite::{SqliteConnectOptions, SqliteConnection};
use sqlx::{Connection, Row};

use crate::fact::*;
use crate::facts;
use crate::turns::{self, Mark};

pub fn id(session: i64, n: usize) -> i64 {
    session << 32 | n as i64
}

pub struct Record {
    pub id: Option<String>,
    pub source: i64,
    pub kind: String,
    pub time_ms: i64,
    pub bytes: String,
}

pub struct Session {
    pub n: i64,
    pub records: Vec<Record>,
    pub facts: Vec<Fact>,
    pub prompts: Vec<(String, i64)>,
    pub title: String,
    pub last_reply: String,
    /// The daemon's last totals: a session retention thinned has no lines left to add them up from.
    pub usage: String,
    pub odd: turns::Odd,
}

struct Row1 {
    time_ms: i64,
    source: String,
    kind: String,
    payload: String,
    line_id: Option<String>,
}

fn n(v: &Value) -> u64 {
    v.as_u64().unwrap_or(0)
}

fn s(v: &Value) -> String {
    v.as_str().unwrap_or_default().to_string()
}

/// What a line or a hook means to the session's turns.
fn mark(e: &Row1, v: &Value) -> Option<Mark> {
    match (e.source.as_str(), e.kind.as_str()) {
        ("EVENT_SOURCE_HOOK", "UserPromptSubmit") => Some(Mark::Prompt(s(&v["prompt_id"]))),
        ("EVENT_SOURCE_HOOK", "Stop") => {
            Some(Mark::End { reason: Reason::Done, reply: s(&v["last_assistant_message"]), prompt: s(&v["prompt_id"]) })
        }
        ("EVENT_SOURCE_HOOK", "SessionEnd") => {
            Some(Mark::End { reason: Reason::Ended, reply: String::new(), prompt: String::new() })
        }
        ("EVENT_SOURCE_DAEMON", "interrupted") => {
            Some(Mark::End { reason: Reason::Interrupted, reply: String::new(), prompt: String::new() })
        }
        ("EVENT_SOURCE_DAEMON", "killed") => {
            Some(Mark::End { reason: Reason::Killed, reply: String::new(), prompt: String::new() })
        }
        ("EVENT_SOURCE_TRANSCRIPT", kind) if v["isSidechain"] != true => {
            let c = &v["message"]["content"];
            let blocks = |t: &str| c.as_array().into_iter().flatten().any(|b| b["type"] == t);
            let text = match c {
                Value::String(t) => t.clone(),
                _ => c
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(|b| b["text"].as_str())
                    .collect::<Vec<_>>()
                    .join("\n\n"),
            };
            match kind {
                "assistant" if v["isApiErrorMessage"] == true => Some(Mark::Refused(text)),
                "assistant" => Some(Mark::Answer {
                    text,
                    finished: matches!(v["message"]["stop_reason"].as_str(), Some("end_turn" | "stop_sequence")),
                }),
                // The marker can come in the line of the result it cut.
                "user"
                    if text.contains("[Request interrupted by user")
                        && (blocks("tool_result") || text.starts_with('[')) =>
                {
                    Some(Mark::Marker)
                }
                "user" if blocks("tool_result") => Some(Mark::Answer { text: String::new(), finished: false }),
                "user" if v["isCompactSummary"] == true => None,
                "user" if ["<command-name>", "<local-command", "<bash-stdout"].iter().any(|t| text.starts_with(t)) => {
                    None
                }
                "user" => Some(Mark::Asked {
                    prompt: s(&v["promptId"]),
                    own: v["isMeta"] != true && !text.starts_with("<bash-input"),
                    parent: s(&v["parentUuid"]),
                }),
                "system" => match v["subtype"].as_str() {
                    Some("turn_duration") => Some(Mark::Duration(n(&v["durationMs"]))),
                    Some("stop_hook_summary") => Some(Mark::HooksDone),
                    _ => None,
                },
                _ => None,
            }
        }
        _ => None,
    }
}

/// The hub's rule for a prompt a person typed (`session_prompt_from_line`), and its time.
fn counted_prompt(e: &Row1, v: &Value) -> Option<(String, i64)> {
    let typed = e.kind == "user"
        && v["isMeta"] != true
        && v["isSidechain"] != true
        && v["message"]["content"].as_str().is_some_and(|t| !t.starts_with('<'));
    typed.then(|| (e.line_id.clone().unwrap_or_default(), facts::written(v).unwrap_or(e.time_ms)))
}

/// A request's row in v1's `pending`.
pub struct Pending {
    pub id: String,
    pub kind: String,
    pub tool: String,
    pub input: String,
    pub created: i64,
    pub closed: Option<i64>,
    pub reason: Option<String>,
    pub resolution: Option<String>,
}

pub const TOOL_HOOKS: [&str; 2] = ["PreToolUse", "PostToolUse"];

fn build(num: i64, ended: bool, rows: Vec<Row1>, pending: Vec<Pending>, keep_tool_hooks: bool) -> Session {
    let mut out = Session {
        n: num,
        records: Vec::new(),
        facts: Vec::new(),
        prompts: Vec::new(),
        title: String::new(),
        last_reply: String::new(),
        usage: String::new(),
        odd: Default::default(),
    };
    let mut marks = Vec::new();
    let mut per: Vec<Vec<Fact>> = Vec::with_capacity(rows.len());
    let mut record_of = vec![0u64; rows.len()];
    let times: Vec<i64> = rows.iter().map(|r| r.time_ms).collect();
    // One usage fact per message, at its first line and with what its later lines add.
    let mut usage: HashMap<String, (usize, usize)> = HashMap::new();
    for (i, e) in rows.into_iter().enumerate() {
        let v: Value = serde_json::from_str(&e.payload).unwrap_or_default();
        let mut facts_here: Vec<Fact> = Vec::new();
        if let Some(m) = mark(&e, &v) {
            marks.push((i, m));
        }
        let mut record = 0;
        let hook = e.source == "EVENT_SOURCE_HOOK";
        if (hook && (keep_tool_hooks || !TOOL_HOOKS.contains(&e.kind.as_str())))
            || e.source == "EVENT_SOURCE_TRANSCRIPT"
        {
            record = out.records.len() as u64 + 1;
        }
        record_of[i] = record;
        match e.source.as_str() {
            "EVENT_SOURCE_TRANSCRIPT" => {
                let time_ms = facts::written(&v).unwrap_or(e.time_ms);
                for item in facts::items(&e.kind, e.line_id.as_deref().unwrap_or_default(), &v) {
                    if out.title.is_empty() && item.role() == Role::User && e.payload.len() <= 16 * 1024 {
                        out.title = item.text.chars().take(300).collect();
                    }
                    facts_here.push(Fact { time_ms, record, body: Some(Body::Item(item)) });
                }
                let m = &v["message"];
                if e.kind == "assistant" {
                    let said = m["content"]
                        .as_array()
                        .into_iter()
                        .flatten()
                        .filter(|b| b["type"] == "text")
                        .filter_map(|b| b["text"].as_str())
                        .collect::<Vec<_>>();
                    if !said.is_empty() {
                        out.last_reply = said.join("\n\n");
                    }
                    let model = m["model"].as_str().unwrap_or_default();
                    if let (Some(id), true, false) = (m["id"].as_str(), m["usage"].is_object(), model.starts_with('<'))
                    {
                        let u = &m["usage"];
                        let tools =
                            m["content"].as_array().into_iter().flatten().filter(|b| b["type"] == "tool_use").count()
                                as u64;
                        let output = n(&u["output_tokens"]);
                        match usage.get(id) {
                            Some(&(at, k)) => {
                                let list: &mut Vec<Fact> = if at == i { &mut facts_here } else { &mut per[at] };
                                if let Some(Body::Usage(seen)) = &mut list[k].body {
                                    seen.tool_uses += tools;
                                    seen.output = seen.output.max(output);
                                    if seen.request.is_empty() {
                                        seen.request = s(&v["requestId"]);
                                    }
                                }
                            }
                            None => {
                                usage.insert(id.to_string(), (i, facts_here.len()));
                                let body = Usage {
                                    message: id.to_string(),
                                    model: model.to_string(),
                                    effort: s(&v["effort"]),
                                    subagent: v["isSidechain"] == true,
                                    input: n(&u["input_tokens"]),
                                    output,
                                    cache_read: n(&u["cache_read_input_tokens"]),
                                    cache_write: n(&u["cache_creation_input_tokens"]),
                                    tool_uses: tools,
                                    request: s(&v["requestId"]),
                                };
                                facts_here.push(Fact { time_ms, record, body: Some(Body::Usage(body)) });
                            }
                        }
                    }
                }
                out.prompts.extend(counted_prompt(&e, &v));
            }
            "EVENT_SOURCE_HOOK" if e.kind == "Notification" => {
                let routine = matches!(v["notification_type"].as_str(), Some("permission_prompt" | "idle_prompt"));
                if let Some(m) = v["message"].as_str().filter(|_| !routine) {
                    let item = Item {
                        id: format!("hook-{i}"),
                        role: Role::Notice.into(),
                        text: m.to_string(),
                        ..Default::default()
                    };
                    facts_here.push(Fact {
                        time_ms: facts::written(&v).unwrap_or(e.time_ms),
                        record,
                        body: Some(Body::Item(item)),
                    });
                }
            }
            "EVENT_SOURCE_DAEMON" if e.kind == "usage" => out.usage.clone_from(&e.payload),
            "EVENT_SOURCE_DAEMON" if !matches!(e.kind.as_str(), "interrupted" | "killed") => {
                facts_here.push(Fact {
                    time_ms: e.time_ms,
                    record: 0,
                    body: Some(Body::State(State { kind: e.kind.clone(), json: e.payload.clone() })),
                });
            }
            _ => {}
        }
        per.push(facts_here);
        if record > 0 {
            out.records.push(Record {
                id: e.line_id,
                source: hook as i64,
                kind: e.kind,
                time_ms: e.time_ms,
                bytes: e.payload,
            });
        }
    }
    let (turns, odd) = turns::turns(&marks, ended);
    out.odd = odd;
    // The requests go in where the record stood when each was made and closed.
    let mut held: Vec<(usize, Fact)> = Vec::new();
    for p in pending {
        let at = |t: i64| times.partition_point(|x| *x <= t);
        held.push((
            at(p.created),
            Fact {
                time_ms: p.created,
                record: 0,
                body: Some(Body::Request(Request { id: p.id.clone(), kind: p.kind, tool: p.tool, input: p.input })),
            },
        ));
        if let Some(t) = p.closed {
            held.push((
                at(t),
                Fact {
                    time_ms: t,
                    record: 0,
                    body: Some(Body::Closed(Closed { id: p.id, reason: p.reason, resolution: p.resolution })),
                },
            ));
        }
    }
    held.sort_by_key(|h| h.0);
    let mut held = held.into_iter().peekable();
    let (mut starts, mut ends) = (turns.iter().peekable(), turns.iter().filter(|t| t.end.is_some()).peekable());
    for (i, facts_here) in per.into_iter().enumerate() {
        while let Some(t) = starts.next_if(|t| t.start <= i) {
            let prompts = t.prompts.iter().map(|p| record_of[*p]).collect();
            let body = Turn { id: t.id.clone(), prompts, ..Default::default() };
            out.facts.push(Fact {
                time_ms: times[t.start.min(times.len() - 1)],
                record: record_of[t.start],
                body: Some(Body::Turn(body)),
            });
        }
        out.facts.extend(facts_here);
        while let Some((_, f)) = held.next_if(|h| h.0 <= i + 1) {
            out.facts.push(f);
        }
        while let Some(t) = ends.next_if(|t| t.end.is_some_and(|e| e <= i)) {
            let by = t.by.unwrap_or(i);
            let body = Turn {
                id: t.id.clone(),
                ended: t.reason,
                reply: t.reply.clone(),
                duration_ms: t.duration_ms,
                prompts: Vec::new(),
                from_lines: t.from_lines,
                why: t.why.to_string(),
            };
            out.facts.push(Fact { time_ms: times[by], record: record_of[by], body: Some(Body::Turn(body)) });
        }
    }
    out.facts.extend(held.map(|h| h.1));
    out
}

/// The least a key says of a fact, to find the latest of an item, a turn or a request.
fn key(f: &Fact) -> (i64, Option<&str>) {
    match f.body.as_ref().expect("a body") {
        Body::Item(i) => (0, Some(&i.id)),
        Body::Turn(t) => (1, Some(&t.id)),
        Body::Usage(u) => (2, Some(&u.message)),
        Body::State(s) => (3, Some(&s.kind)),
        Body::Request(r) => (4, Some(&r.id)),
        Body::Closed(c) => (5, Some(&c.id)),
    }
}

/// Carried over as they are; `sessions` gets columns of its own, `health` its retention.
const SAME: [&str; 18] = [
    "nodes",
    "pending",
    "usage_alerts",
    "deleted_sessions",
    "launches",
    "policies",
    "refusals",
    "activity",
    "calls",
    "people",
    "session_accounts",
    "usage_messages",
    "session_prompts",
    "label_rules",
    "drafts",
    "answer_accounts",
    "search_state",
    "_sqlx_migrations",
];

async fn open(path: &str) -> Result<SqliteConnection> {
    Ok(SqliteConnection::connect_with(
        &SqliteConnectOptions::new().filename(path).read_only(true).pragma("mmap_size", "0"),
    )
    .await?)
}

pub async fn run(from: &str, to: &str, readers: usize, health_days: i64, keep_tool_hooks: bool) -> Result<()> {
    let start = Instant::now();
    let _ = std::fs::remove_file(to);
    // A new file, whole or nothing: no journal, and one sync at its end.
    let options = SqliteConnectOptions::new()
        .filename(to)
        .create_if_missing(true)
        .journal_mode(sqlx::sqlite::SqliteJournalMode::Off)
        .synchronous(sqlx::sqlite::SqliteSynchronous::Off)
        .pragma("cache_size", "-1000000");
    let mut w = SqliteConnection::connect_with(&options).await?;
    sqlx::raw_sql(
        "CREATE TABLE records (id INTEGER PRIMARY KEY, line TEXT, source INTEGER NOT NULL, kind TEXT NOT NULL, time_ms INTEGER NOT NULL, bytes TEXT NOT NULL);
         CREATE TABLE events (id INTEGER PRIMARY KEY, time_ms INTEGER NOT NULL, kind INTEGER NOT NULL, key TEXT, body BLOB NOT NULL);
         CREATE TABLE made_prompts (session INTEGER NOT NULL, line_id TEXT NOT NULL, time_ms INTEGER NOT NULL);
         CREATE VIRTUAL TABLE search_text USING fts5(body, content = '', contentless_delete = 1, tokenize = 'unicode61 remove_diacritics 2');",
    )
    .execute(&mut w)
    .await?;
    sqlx::query("ATTACH ?1 AS v1").bind(from).execute(&mut w).await?;

    let t = Instant::now();
    for table in SAME {
        let sql = format!("CREATE TABLE {table} AS SELECT * FROM v1.{table}");
        sqlx::raw_sql(sqlx::AssertSqlSafe(sql)).execute(&mut w).await?;
    }
    sqlx::raw_sql(
        "CREATE TABLE sessions AS SELECT rowid AS n, '' AS title_typed, '' AS last_reply, '' AS usage, 0 AS facts, 0 AS records, * FROM v1.sessions;
         CREATE UNIQUE INDEX sessions_n ON sessions (n);
         CREATE INDEX usage_messages_by_time ON usage_messages (time_ms);
         CREATE UNIQUE INDEX usage_messages_key ON usage_messages (node_id, session_id, message_id);
         CREATE INDEX usage_messages_by_message ON usage_messages (message_id);
         CREATE INDEX usage_messages_by_request ON usage_messages (request_id);
         CREATE UNIQUE INDEX session_prompts_key ON session_prompts (node_id, session_id, line_id);",
    )
    .execute(&mut w)
    .await?;
    let carried = t.elapsed();

    let t = Instant::now();
    let health = sqlx::raw_sql(sqlx::AssertSqlSafe(format!(
        "CREATE TABLE health AS SELECT * FROM v1.health WHERE time_ms >= (SELECT max(time_ms) FROM v1.health) - {health_days} * 86400000;
         CREATE INDEX health_by_node ON health (node_id, time_ms);"
    )))
    .execute(&mut w)
    .await?
    .rows_affected();
    let health_took = t.elapsed();

    let t = Instant::now();
    let mut r = open(from).await?;
    let list: Vec<(i64, String, String, Option<i64>)> =
        sqlx::query_as("SELECT rowid, node_id, id, ended_ms FROM sessions ORDER BY rowid").fetch_all(&mut r).await?;
    let list = Arc::new(list);
    let next = Arc::new(AtomicUsize::new(0));
    let (reading, building) = (Arc::new(AtomicU64::new(0)), Arc::new(AtomicU64::new(0)));
    let (tx, mut rx) = tokio::sync::mpsc::channel::<Session>(2);
    let mut tasks = Vec::new();
    for _ in 0..readers {
        let (list, next, tx, reading, building) =
            (list.clone(), next.clone(), tx.clone(), reading.clone(), building.clone());
        let mut r = open(from).await?;
        tasks.push(tokio::spawn(async move {
            while let Some((num, node, sid, ended)) = list.get(next.fetch_add(1, Ordering::Relaxed)).cloned() {
                let t = Instant::now();
                let rows = sqlx::query("SELECT time_ms, source, kind, payload, line_id FROM events WHERE node_id = ?1 AND session_id = ?2 ORDER BY seq").bind(&node).bind(&sid).fetch_all(&mut r).await?;
                let rows: Vec<Row1> = rows.into_iter().map(|r| Row1 { time_ms: r.get(0), source: r.get(1), kind: r.get(2), payload: r.get(3), line_id: r.get(4) }).collect();
                let pending = sqlx::query("SELECT id, kind, tool_name, tool_input, created_ms, closed_ms, reason, resolution FROM pending WHERE node_id = ?1 AND session_id = ?2 ORDER BY created_ms").bind(&node).bind(&sid).fetch_all(&mut r).await?;
                let pending = pending.iter().map(|r| Pending { id: r.get(0), kind: r.get(1), tool: r.get(2), input: r.get(3), created: r.get(4), closed: r.get(5), reason: r.get(6), resolution: r.get(7) }).collect();
                reading.fetch_add(t.elapsed().as_micros() as u64, Ordering::Relaxed);
                let t = Instant::now();
                let session = tokio::task::spawn_blocking(move || build(num, ended.is_some(), rows, pending, keep_tool_hooks)).await?;
                building.fetch_add(t.elapsed().as_micros() as u64, Ordering::Relaxed);
                if tx.send(session).await.is_err() {
                    break;
                }
            }
            anyhow::Ok(())
        }));
    }
    drop(tx);
    let (mut records, mut facts, mut writing, mut indexed, mut searching) =
        (0u64, 0u64, Duration::ZERO, 0u64, Duration::ZERO);
    let mut odd = turns::Odd::default();
    while let Some(session) = rx.recv().await {
        let t = Instant::now();
        let mut tx = w.begin().await?;
        for (k, r) in session.records.iter().enumerate() {
            sqlx::query("INSERT INTO records VALUES (?1, ?2, ?3, ?4, ?5, ?6)")
                .bind(id(session.n, k + 1))
                .bind(&r.id)
                .bind(r.source)
                .bind(&r.kind)
                .bind(r.time_ms)
                .bind(&r.bytes)
                .execute(&mut *tx)
                .await?;
        }
        for (k, f) in session.facts.iter().enumerate() {
            let (kind, key) = key(f);
            sqlx::query("INSERT INTO events VALUES (?1, ?2, ?3, ?4, ?5)")
                .bind(id(session.n, k + 1))
                .bind(f.time_ms)
                .bind(kind)
                .bind(key)
                .bind(f.encode_to_vec())
                .execute(&mut *tx)
                .await?;
        }
        for (line, time) in &session.prompts {
            sqlx::query("INSERT INTO made_prompts VALUES (?1, ?2, ?3)")
                .bind(session.n)
                .bind(line)
                .bind(time)
                .execute(&mut *tx)
                .await?;
        }
        sqlx::query(
            "UPDATE sessions SET title_typed = ?2, last_reply = ?3, facts = ?4, records = ?5, usage = ?6 WHERE n = ?1",
        )
        .bind(session.n)
        .bind(&session.title)
        .bind(&session.last_reply)
        .bind(session.facts.len() as i64)
        .bind(session.records.len() as i64)
        .bind(&session.usage)
        .execute(&mut *tx)
        .await?;
        let s = Instant::now();
        for (k, f) in session.facts.iter().enumerate() {
            if let Some(Body::Item(i)) = &f.body
                && matches!(i.role(), Role::User | Role::Assistant)
            {
                sqlx::query("INSERT INTO search_text (rowid, body) VALUES (?1, ?2)")
                    .bind(id(session.n, k + 1))
                    .bind(&i.text)
                    .execute(&mut *tx)
                    .await?;
                indexed += 1;
            }
        }
        tx.commit().await?;
        searching += s.elapsed();
        writing += t.elapsed();
        records += session.records.len() as u64;
        facts += session.facts.len() as u64;
        odd.durations_unclaimed += session.odd.durations_unclaimed;
        odd.overlapping += session.odd.overlapping;
        odd.items_after_end += session.odd.items_after_end;
        odd.unasked += session.odd.unasked;
    }
    for t in tasks {
        t.await??;
    }
    let sessions_took = t.elapsed();

    let t = Instant::now();
    sqlx::raw_sql(
        "CREATE UNIQUE INDEX records_by_line ON records (id >> 32, line) WHERE line IS NOT NULL;
         CREATE INDEX events_by_key ON events (id >> 32, kind, key);",
    )
    .execute(&mut w)
    .await?;
    let index_took = t.elapsed();
    let t = Instant::now();
    sqlx::query("DETACH v1").execute(&mut w).await?;
    w.close().await?;
    std::fs::File::open(to)?.sync_all()?;
    let s = |d: Duration| format!("{:.1} s", d.as_secs_f64());
    println!(
        "records {records}, facts {facts}, lines searched {indexed}, health rows {health}; tool hooks kept: {keep_tool_hooks}"
    );
    println!("odd: {odd:?}");
    println!(
        "carried tables {}, health {}, sessions {}, indexes {}, sync {}; in all {}",
        s(carried),
        s(health_took),
        s(sessions_took),
        s(index_took),
        s(t.elapsed()),
        s(start.elapsed())
    );
    println!(
        "of the sessions' time: {readers} readers reading {}, building {}; the writer writing {}, {} of it the search index",
        s(Duration::from_micros(reading.load(Ordering::Relaxed))),
        s(Duration::from_micros(building.load(Ordering::Relaxed))),
        s(writing),
        s(searching)
    );
    let (a, b) = (std::fs::metadata(from)?.len(), std::fs::metadata(to)?.len());
    println!("size {:.1} MB, was {:.1} MB: {:.2} times", b as f64 / 1e6, a as f64 / 1e6, b as f64 / a as f64);
    Ok(())
}
