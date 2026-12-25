//! `compare <v1> <v2>`: session by session, what the hub's own queries and the core's own conversation say of the v1
//! record against what the facts in v2 say. Prints counts, and for a difference its kind, never a text.

use std::collections::{BTreeMap, HashMap, HashSet};

use anyhow::Result;
use prost::Message;
use saarthi_core::conversation::{self, Conversation, Role as Was};
use saarthi_hub::db::{Db, turn_end};
use saarthi_proto::event::v1::EventSource;
use sqlx::sqlite::{SqliteConnectOptions, SqliteConnection};
use sqlx::{Connection, Row};

use crate::fact::*;
use crate::migrate::id;

/// An item as today's core gives it, in fields that can be compared.
type Shown = (&'static str, i64, String, String, Option<String>, Option<String>, bool);

fn was(i: conversation::Item) -> Shown {
    let role = match i.role {
        Was::User => "user",
        Was::Assistant => "assistant",
        Was::Thinking => "thinking",
        Was::Tool => "tool",
        Was::ToolResult => "result",
        Was::System => "system",
        Was::Compaction => "compaction",
        Was::Daemon => "daemon",
        Was::Turn => "turn",
    };
    (role, i.time_ms, i.tool, i.text, i.detail, i.diff, i.error)
}

/// The same, from a fact.
fn is(f: &Fact, i: Item) -> Shown {
    let plain = |role| (role, f.time_ms, String::new(), i.text.clone(), None, None, false);
    match (i.role(), i.tool.clone()) {
        (Role::Tool, Some(t)) if t.status() == Status::Running => {
            ("tool", f.time_ms, t.name, t.input, t.detail, None, false)
        }
        (Role::Tool, t) => {
            let t = t.unwrap_or_default();
            (
                "result",
                f.time_ms,
                String::new(),
                t.output.clone().unwrap_or_default(),
                None,
                t.diff.clone(),
                t.status() == Status::Failed,
            )
        }
        (Role::User, _) => plain("user"),
        (Role::Assistant, _) => plain("assistant"),
        (Role::Thinking, _) => plain("thinking"),
        (Role::Notice, _) => plain("system"),
        (Role::Summary, _) => plain("compaction"),
        (Role::Output, _) => plain("result"),
    }
}

#[derive(Default)]
struct Tally(BTreeMap<String, u64>);

impl Tally {
    fn add(&mut self, what: impl Into<String>, n: u64) {
        *self.0.entry(what.into()).or_default() += n;
    }
}

type Tokens = [u64; 5];

pub async fn run(from: &str, to: &str) -> Result<()> {
    let db = Db::open(std::path::Path::new(from)).await?;
    let mut old = SqliteConnection::connect_with(&SqliteConnectOptions::new().filename(from).read_only(true)).await?;
    let mut new = SqliteConnection::connect_with(&SqliteConnectOptions::new().filename(to).read_only(true)).await?;
    let mut t = Tally::default();
    let mut wrong: BTreeMap<&str, u64> = BTreeMap::new();
    let mut kinds = Tally::default();
    // Every message's usage as each session's facts have it, to find the one session the hub counts it for.
    let mut messages: HashMap<String, Vec<(i64, i64, Usage)>> = HashMap::new();
    let sessions =
        sqlx::query("SELECT n, node_id, id, ended_ms, title_typed, last_reply, usage FROM sessions ORDER BY n")
            .fetch_all(&mut new)
            .await?;
    let mut key_of: HashMap<(String, String), i64> = HashMap::new();
    for s in &sessions {
        let (n, node, sid): (i64, String, String) = (s.get(0), s.get(1), s.get(2));
        let ended: Option<i64> = s.get(3);
        key_of.insert((node.clone(), sid.clone()), n);
        let mut differs = |what: &'static str, yes: bool| {
            if yes {
                *wrong.entry(what).or_default() += 1;
            }
        };

        // The core's own conversation over what the hub would stream.
        let events = db.session_events(&node, &sid, 0, i64::MAX).await?;
        let mut talk = Conversation::default();
        let (mut before, mut durations, mut daemon) = (Vec::new(), Vec::new(), 0u64);
        let (mut total, mut at_turn) = (Tokens::default(), Tokens::default());
        let mut turn_tokens = Vec::new();
        for e in &events {
            if e.source() == EventSource::Daemon && e.kind == "usage" {
                total = conversation::totals(&e.payload_json).iter().fold(Tokens::default(), |mut a, m| {
                    // The node counts a line claude writes itself (`<synthetic>`, no tokens) as a message; the hub does not.
                    let messages = if m.model.starts_with('<') { 0 } else { m.messages };
                    for (x, y) in a.iter_mut().zip([
                        messages,
                        m.input_tokens,
                        m.output_tokens,
                        m.cache_read_tokens,
                        m.cache_write_tokens,
                    ]) {
                        *x += y;
                    }
                    a
                });
            }
            for i in talk.push(e) {
                match i.role {
                    Was::Turn => {
                        let v: serde_json::Value = serde_json::from_str(&e.payload_json)?;
                        durations.push(v["durationMs"].as_u64().unwrap_or(0));
                        let mut spent = Tokens::default();
                        for k in 0..5 {
                            spent[k] = total[k].saturating_sub(at_turn[k]);
                        }
                        at_turn = total;
                        turn_tokens.push(spent);
                    }
                    Was::Daemon => daemon += 1,
                    _ => before.push(was(i)),
                }
            }
        }

        // What the facts say.
        let rows = sqlx::query("SELECT id, body FROM events WHERE id > ?1 AND id < ?2 ORDER BY id")
            .bind(id(n, 0))
            .bind(id(n + 1, 0))
            .fetch_all(&mut new)
            .await?;
        let mut facts = Vec::with_capacity(rows.len());
        for r in &rows {
            facts.push(Fact::decode(r.get::<&[u8], _>(1))?);
        }
        let (mut after, mut turns, mut requests, mut closed) = (Vec::new(), Vec::new(), Vec::new(), HashMap::new());
        let (mut spent, mut new_tokens, mut sum) = (Tokens::default(), Vec::new(), Tokens::default());
        for (k, f) in facts.into_iter().enumerate() {
            match f.body.clone().expect("a body") {
                Body::Item(i) => after.push(is(&f, i)),
                Body::Turn(turn) => {
                    if turn.ended != 0 && turn.duration_ms.is_some() {
                        new_tokens.push(std::mem::take(&mut spent));
                    }
                    turns.push((k, f, turn));
                }
                Body::Usage(u) => {
                    let one = [1, u.input, u.output, u.cache_read, u.cache_write];
                    for x in 0..5 {
                        spent[x] += one[x];
                        sum[x] += one[x];
                    }
                    messages.entry(u.message.clone()).or_default().push((n, f.time_ms, u));
                }
                Body::Request(r) => requests.push((f.time_ms, r)),
                Body::Closed(c) => {
                    closed.insert(c.id.clone(), (f.time_ms, c));
                }
                Body::State(s) => t.add(format!("daemon facts kept, {}", s.kind), 1),
            }
        }

        t.add("sessions", 1);
        t.add("sessions with lines", events.iter().any(|e| e.source() == EventSource::Transcript) as u64);
        t.add("items today", before.len() as u64);
        t.add("items after", after.len() as u64);
        differs("items", before != after);
        for (a, b) in before.iter().zip(&after).filter(|(a, b)| a != b) {
            let fields: Vec<&str> = [
                ("role", a.0 != b.0),
                ("time", a.1 != b.1),
                ("tool", a.2 != b.2),
                ("text", a.3 != b.3),
                ("detail", a.4 != b.4),
                ("diff", a.5 != b.5),
                ("error", a.6 != b.6),
            ]
            .into_iter()
            .filter(|x| x.1)
            .map(|x| x.0)
            .collect();
            kinds.add(format!("item {}: {}", a.0, fields.join(" ")), 1);
        }

        // Each prompt: what AwaitTurn answers today, by the hub's own queries, and the first end after its turn began.
        let hooks: HashMap<u64, u64> = record_numbers(&mut new, n).await?;
        let mut unlike = false;
        let ends: Vec<&(usize, Fact, Turn)> = turns.iter().filter(|x| x.2.ended != 0).collect();
        for (p, e) in
            events.iter().filter(|e| e.source() == EventSource::Hook && e.kind == "UserPromptSubmit").enumerate()
        {
            let today = match db.turn_end_after(&node, &sid, e.seq).await? {
                Some(end) => {
                    let reply = if turn_end(&end) == Some("stopped") {
                        let v: serde_json::Value = serde_json::from_str(&end.payload_json).unwrap_or_default();
                        v["last_assistant_message"].as_str().unwrap_or_default().to_string()
                    } else {
                        String::new()
                    };
                    Some((turn_end(&end).unwrap_or_default(), reply))
                }
                None => ended.map(|_| ("ended", String::new())),
            };
            let record = hooks.get(&(p as u64)).copied().unwrap_or(0);
            let started = turns.iter().find(|x| x.2.ended == 0 && x.2.prompts.contains(&record));
            let now = started.and_then(|s| ends.iter().find(|x| x.0 > s.0)).map(|x| {
                let how = match x.2.ended() {
                    Reason::Done => "stopped",
                    Reason::Interrupted => "interrupted",
                    Reason::Killed => "killed",
                    Reason::Ended => "ended",
                    Reason::Error => "error",
                    Reason::Running => "running",
                };
                (how, x.2.reply.clone(), x.2.from_lines, x.2.why.clone())
            });
            t.add("prompts asked after", 1);
            let same = match (&today, &now) {
                (Some(a), Some(b)) => a.0 == b.0 && a.1 == b.1,
                (None, None) => true,
                _ => false,
            };
            if same {
                t.add("  answered the same", 1);
                continue;
            }
            unlike = true;
            let today = today.map_or("nothing yet", |x| x.0);
            kinds.add(
                match (&started, &now) {
                    (None, _) => "a prompt no turn holds".to_string(),
                    (_, None) => format!("turn end: today {today}, after nothing"),
                    (_, Some(b)) if b.2 => format!(
                        "turn end: today {today}, which is a later turn's or the session's; after `{}`: {}",
                        b.0, b.3
                    ),
                    (_, Some(b)) => format!(
                        "turn end: today {today}, after {}{}",
                        b.0,
                        if today == b.0 { " with another reply" } else { "" }
                    ),
                },
                1,
            );
        }
        differs("turn ends", unlike);
        // Every end the hub holds is there after, in order; a kill or an end with nothing running is the session's own.
        let v1_stops: Vec<String> = events
            .iter()
            .filter(|e| turn_end(e) == Some("stopped"))
            .map(|e| {
                let v: serde_json::Value = serde_json::from_str(&e.payload_json).unwrap_or_default();
                v["last_assistant_message"].as_str().unwrap_or_default().to_string()
            })
            .collect();
        let v2_stops: Vec<String> =
            ends.iter().filter(|x| x.2.ended() == Reason::Done && !x.2.from_lines).map(|x| x.2.reply.clone()).collect();
        t.add("Stops today", v1_stops.len() as u64);
        differs("Stops and their replies, in order", v1_stops != v2_stops);
        t.add("ends the lines alone say", ends.iter().filter(|x| x.2.from_lines).count() as u64);
        t.add("interrupts and kills shown", daemon);
        let mut after_durations: Vec<u64> = ends.iter().filter_map(|x| x.2.duration_ms).collect();
        t.add("turn_duration lines", durations.len() as u64);
        t.add("  taken by a turn", after_durations.len() as u64);
        let same_durations = durations == after_durations;
        differs("turn durations, in order", !same_durations);
        if same_durations {
            for (a, b) in turn_tokens.iter().zip(&new_tokens) {
                t.add("turns whose tokens are compared", 1);
                let off: Vec<&str> = ["messages", "input", "output", "cache read", "cache write"]
                    .into_iter()
                    .enumerate()
                    .filter(|(k, _)| a[*k] != b[*k])
                    .map(|x| x.1)
                    .collect();
                if !off.is_empty() {
                    kinds.add(format!("a turn's tokens: {}", off.join(", ")), 1);
                }
            }
        }
        after_durations.clear();

        // Requests, and how each closed.
        let pending = sqlx::query("SELECT id, kind, tool_name, tool_input, created_ms, closed_ms, reason, resolution FROM pending WHERE node_id = ?1 AND session_id = ?2 ORDER BY created_ms, rowid").bind(&node).bind(&sid).fetch_all(&mut old).await?;
        let mut same = pending.len() == requests.len();
        for (p, (made, r)) in pending.iter().zip(&requests) {
            let c = closed.get(&r.id);
            same &= (r.id.as_str(), r.kind.as_str(), r.tool.as_str(), r.input.as_str(), *made)
                == (p.get(0), p.get(1), p.get(2), p.get(3), p.get::<i64, _>(4))
                && c.map(|c| c.0) == p.get::<Option<i64>, _>(5)
                && c.and_then(|c| c.1.reason.clone()) == p.get::<Option<String>, _>(6)
                && c.and_then(|c| c.1.resolution.clone()) == p.get::<Option<String>, _>(7);
        }
        t.add("requests", pending.len() as u64);
        differs("requests", !same);

        // History's row.
        let opening = db.opening(&node, &sid, 8, 16 * 1024).await?;
        let title: String = opening
            .iter()
            .flat_map(conversation::items)
            .find(|i| i.role == Was::User)
            .map(|i| i.text.chars().take(300).collect())
            .unwrap_or_default();
        differs("History's title", title != s.get::<String, _>(4));
        if title.is_empty() && !s.get::<String, _>(4).is_empty() {
            kinds.add("title: none today, one after", 1);
        }
        differs("the last reply", db.last_reply_text(&node, &sid).await? != s.get::<String, _>(5));
        let off: Vec<&str> = ["messages", "input", "output", "cache read", "cache write"]
            .into_iter()
            .enumerate()
            .filter(|(k, _)| total[*k] != sum[*k])
            .map(|x| x.1)
            .collect();
        differs("History's usage", db.last_usage(&node, &sid).await?.unwrap_or_default() != s.get::<String, _>(6));
        differs("History's usage, added up from the facts", !off.is_empty());
        if !off.is_empty() {
            kinds.add(format!("a session's usage: {}", off.join(", ")), 1);
        }
    }

    // Usage: each row the hub counts is some session's fact, the same in every column.
    let mut usage_wrong: HashSet<(String, String)> = HashSet::new();
    let mut counted = HashSet::new();
    for r in sqlx::query("SELECT node_id, session_id, message_id, time_ms, model, effort, sidechain, input, output, cache_read, cache_write, tool_uses, request_id FROM usage_messages").fetch_all(&mut old).await? {
        let (node, sid, m): (String, String, String) = (r.get(0), r.get(1), r.get(2));
        let n = key_of.get(&(node.clone(), sid.clone())).copied().unwrap_or(-1);
        t.add("  of those with no request id today", r.get::<String, _>(12).is_empty() as u64);
        let list = messages.get(&m).map(Vec::as_slice).unwrap_or(&[]);
        t.add("messages the hub counts", 1);
        let one = list.iter().find(|x| x.0 == n);
        let fields: Vec<&str> = match one {
            None => vec!["no fact"],
            Some((_, time, u)) => [
                ("time", *time != r.get::<i64, _>(3)), ("model", u.model != r.get::<String, _>(4)), ("effort", u.effort != r.get::<String, _>(5)), ("subagent", u.subagent != (r.get::<i64, _>(6) != 0)),
                ("input", u.input != r.get::<i64, _>(7) as u64), ("output", u.output != r.get::<i64, _>(8) as u64), ("cache read", u.cache_read != r.get::<i64, _>(9) as u64),
                ("cache write", u.cache_write != r.get::<i64, _>(10) as u64), ("tool uses", u.tool_uses != r.get::<i64, _>(11) as u64), ("request", !r.get::<String, _>(12).is_empty() && u.request != r.get::<String, _>(12)),
            ].into_iter().filter(|x| x.1).map(|x| x.0).collect(),
        };
        if !fields.is_empty() {
            kinds.add(format!("a counted message: {}", fields.join(" ")), 1);
            usage_wrong.insert((node, sid));
        }
        if list.len() > 1 && list.iter().map(|x| x.0).min() != Some(n) {
            t.add("  of those in several sessions, not counted for the first", 1);
        }
        counted.insert(m);
    }
    t.add(
        "messages with a fact and not counted by the hub",
        messages.keys().filter(|m| !counted.contains(*m)).count() as u64,
    );
    wrong.insert("usage counted", usage_wrong.len() as u64);

    // Prompts, by the hub's rule and by the facts.
    let of = |rows: Vec<sqlx::sqlite::SqliteRow>| {
        rows.iter().map(|r| (r.get::<i64, _>(0), r.get::<String, _>(1), r.get::<i64, _>(2))).collect::<HashSet<_>>()
    };
    let mut held = HashSet::new();
    for r in
        sqlx::query("SELECT node_id, session_id, line_id, time_ms FROM session_prompts").fetch_all(&mut old).await?
    {
        held.insert((
            key_of.get(&(r.get(0), r.get(1))).copied().unwrap_or(-1),
            r.get::<String, _>(2),
            r.get::<i64, _>(3),
        ));
    }
    let made = of(sqlx::query("SELECT session, line_id, time_ms FROM made_prompts").fetch_all(&mut new).await?);
    t.add("prompts the hub counts", held.len() as u64);
    wrong.insert("prompts counted", held.symmetric_difference(&made).map(|x| x.0).collect::<HashSet<_>>().len() as u64);
    let lines: HashSet<&String> = held.iter().map(|x| &x.1).collect();
    t.add("  of those, a copy in another session (defect 18)", (held.len() - lines.len()) as u64);
    // As facts would count them: an item of the person's own, by its record's line.
    let user: HashSet<(i64, String)> = sqlx::query("SELECT id >> 32, key, body FROM events WHERE kind = 0")
        .fetch_all(&mut new)
        .await?
        .iter()
        .filter_map(|r| {
            let Some(Body::Item(i)) = Fact::decode(r.get::<&[u8], _>(2)).ok()?.body else { return None };
            (i.role() == Role::User && i.parent.is_empty())
                .then(|| (r.get::<i64, _>(0), i.id.split('#').next().unwrap_or_default().to_string()))
        })
        .collect();
    let held: HashSet<(i64, String)> = held.into_iter().map(|x| (x.0, x.1)).collect();
    t.add("prompts by the facts: a person's own items", user.len() as u64);
    for (label, list) in
        [("hub only", held.difference(&user).collect::<Vec<_>>()), ("facts only", user.difference(&held).collect())]
    {
        for (n, line) in list {
            let row = sqlx::query("SELECT bytes FROM records WHERE id >> 32 = ?1 AND line = ?2")
                .bind(n)
                .bind(line)
                .fetch_optional(&mut new)
                .await?;
            let Some(bytes) = row.map(|r| r.get::<String, _>(0)) else {
                kinds.add(format!("a prompt counted by the {label}: its line was dropped"), 1);
                continue;
            };
            let v: serde_json::Value = serde_json::from_str(&bytes)?;
            let c = &v["message"]["content"];
            let first = c.as_str().or(c[0]["text"].as_str()).unwrap_or_default();
            let what = match () {
                _ if v["isCompactSummary"] == true => "a compaction's summary".to_string(),
                _ if first.starts_with('<') => format!(
                    "starts {}",
                    first.split('>').next().unwrap_or_default().split(' ').next().unwrap_or_default()
                ),
                _ if c.is_array() => format!(
                    "blocks: {}",
                    c.as_array()
                        .into_iter()
                        .flatten()
                        .filter_map(|b| b["type"].as_str())
                        .collect::<std::collections::BTreeSet<_>>()
                        .into_iter()
                        .collect::<Vec<_>>()
                        .join(" ")
                ),
                _ => "a plain string".to_string(),
            };
            kinds.add(format!("a prompt counted by the {label}: {what}"), 1);
        }
    }

    println!("== counts");
    t.0.iter().for_each(|(k, n)| println!("  {k}: {n}"));
    println!("== sessions that differ, of {}", sessions.len());
    for k in [
        "items",
        "turn ends",
        "Stops and their replies, in order",
        "turn durations, in order",
        "usage counted",
        "prompts counted",
        "requests",
        "History's title",
        "the last reply",
        "History's usage",
        "History's usage, added up from the facts",
    ] {
        println!("  {k}: {}", wrong.get(k).copied().unwrap_or(0));
    }
    println!("== the differences, by kind");
    kinds.0.iter().for_each(|(k, n)| println!("  {k}: {n}"));
    Ok(())
}

/// The records of a session's prompt hooks, by their order.
async fn record_numbers(new: &mut SqliteConnection, n: i64) -> Result<HashMap<u64, u64>> {
    let rows = sqlx::query("SELECT id & 0xffffffff FROM records WHERE id > ?1 AND id < ?2 AND source = 1 AND kind = 'UserPromptSubmit' ORDER BY id").bind(id(n, 0)).bind(id(n + 1, 0)).fetch_all(new).await?;
    Ok(rows.iter().enumerate().map(|(k, r)| (k as u64, r.get::<i64, _>(0) as u64)).collect())
}
