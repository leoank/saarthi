//! Session by session: what the old hub's queries and the core's conversation say of the old record,
//! against what the new hub's store and the core of today say of the new one. What the core said is in `was`'s output.

use std::collections::{BTreeMap, HashMap, HashSet};

use anyhow::Result;
use saarthi_core::rows::ConversationView;
use saarthi_core::{Conversation, Role as Is};
use saarthi_hub::db::Db;
use saarthi_proto::event::v2::{Event, Item, Reason, Role, ToolStatus, Turn, fact::Body};
use saarthi_proto::prost::Message;
use serde_json::Value;
use sqlx::sqlite::{SqliteConnectOptions, SqliteConnection, SqliteRow};
use sqlx::{Connection, Row};

/// Role, time, failed, and the hashes of the tool's name, the text, the detail and the diff.
type Fields = (String, i64, bool, [u64; 4]);

fn hash(s: &str) -> u64 {
    s.bytes().fold(0xcbf29ce484222325, |h, b| (h ^ b as u64).wrapping_mul(0x100000001b3))
}

fn fields(role: &str, time_ms: i64, failed: bool, tool: &str, text: &str, detail: Option<&str>, diff: Option<&str>) -> Fields {
    (role.into(), time_ms, failed, [hash(tool), hash(text), detail.map_or(0, hash), diff.map_or(0, hash)])
}

#[derive(Clone, Copy, PartialEq)]
enum EventSource {
    Hook,
    Transcript,
    Daemon,
}

struct Old {
    seq: u64,
    source: EventSource,
    kind: String,
    payload_json: String,
    line_id: String,
}

impl Old {
    fn source(&self) -> EventSource {
        self.source
    }
}

/// What `was` says each session showed.
fn was(path: &str) -> Result<HashMap<(String, String), Vec<Fields>>> {
    let text = std::fs::read_to_string(path)?;
    let mut all: Vec<((String, String), Vec<Fields>)> = Vec::new();
    for l in text.lines() {
        let w: Vec<&str> = l.split(' ').collect();
        if w[0] == "S" {
            all.push(((w[1].into(), w[2].into()), Vec::new()));
            continue;
        }
        let h = |i: usize| w[i].parse::<u64>().unwrap();
        all.last_mut().unwrap().1.push((w[0].into(), w[1].parse()?, w[2] == "1", [h(3), h(4), h(5), h(6)]));
    }
    Ok(all.into_iter().collect())
}

/// The same, from a fact; nothing for what only a hook knew of a call.
fn is(time_ms: i64, i: &Item) -> Option<Fields> {
    let plain = |role| Some(fields(role, time_ms, false, "", &i.text, None, None));
    let t = i.tool.clone().unwrap_or_default();
    match i.role() {
        Role::Tool if t.made.is_some() => None,
        Role::Tool if t.status() == ToolStatus::Unspecified => {
            let role = if t.questions.is_empty() { "tool" } else { "ask" };
            Some(fields(role, time_ms, false, &t.name, &t.input, t.detail.as_deref(), None))
        }
        Role::Tool => Some(fields("result", time_ms, t.status() == ToolStatus::Failed, "", t.output.as_deref().unwrap_or_default(), None, t.diff.as_deref())),
        Role::User => plain("user"),
        Role::Assistant => plain("assistant"),
        Role::Thinking => plain("thinking"),
        Role::Notice | Role::Unspecified => plain("system"),
        Role::Summary => plain("compaction"),
        Role::Output => plain("result"),
    }
}

/// What was an item and is said by its turn's end now, or moved: left out of the comparison and counted.
fn meant(was: Vec<Fields>, t: &mut Tally) -> Vec<Fields> {
    was.into_iter()
        .filter_map(|mut f| match f.0.as_str() {
            "marker" => {
                t.add("items gone as meant: the interrupt's marker", 1);
                None
            }
            "refused" => {
                t.add("items gone as meant: the API's error", 1);
                None
            }
            "ask" => {
                t.add("questions whose options left the detail", 1);
                f.3[2] = 0;
                Some(f)
            }
            _ => Some(f),
        })
        .collect()
}

#[derive(Default)]
struct Tally(BTreeMap<String, i64>);

impl Tally {
    fn add(&mut self, what: impl Into<String>, n: i64) {
        *self.0.entry(what.into()).or_default() += n;
    }
}

fn old_event(r: &SqliteRow) -> Old {
    Old {
        seq: r.get::<i64, _>("seq") as u64,
        source: match r.get("source") {
            "EVENT_SOURCE_HOOK" => EventSource::Hook,
            "EVENT_SOURCE_TRANSCRIPT" => EventSource::Transcript,
            _ => EventSource::Daemon,
        },
        kind: r.get("kind"),
        payload_json: r.get("payload"),
        line_id: r.get::<Option<String>, _>("line_id").unwrap_or_default(),
    }
}

fn json(s: &str) -> Value {
    serde_json::from_str(s).unwrap_or_default()
}

/// How the old hub said a turn ended.
fn old_end(e: &Old) -> Option<&'static str> {
    match (e.source(), e.kind.as_str()) {
        (EventSource::Hook, "Stop") => Some("stopped"),
        (EventSource::Hook, "SessionEnd") => Some("ended"),
        (EventSource::Daemon, "interrupted") => Some("interrupted"),
        (EventSource::Daemon, "killed") => Some("killed"),
        _ => None,
    }
}

fn new_end(r: Reason) -> &'static str {
    match r {
        Reason::Done | Reason::Unspecified => "stopped",
        Reason::Interrupted => "interrupted",
        Reason::Killed => "killed",
        Reason::Ended => "ended",
        Reason::Error => "error",
    }
}

/// The old indexer's rule, and what a line it took is when no fact is a prompt or a reply of it.
fn searched(e: &Old, v: &Value) -> Option<String> {
    if e.source() != EventSource::Transcript || !["user", "assistant"].contains(&e.kind.as_str()) || v["isMeta"] == true || v["isCompactSummary"] == true {
        return None;
    }
    let text = match &v["message"]["content"] {
        Value::String(s) => s.clone(),
        Value::Array(b) => b.iter().filter(|b| b["type"] == "text").filter_map(|b| b["text"].as_str()).collect::<Vec<_>>().join("\n"),
        _ => return None,
    };
    Some(text.trim().to_string()).filter(|t| !t.is_empty())
}

fn opens(text: &str) -> String {
    match text.trim_start() {
        t if t.starts_with('<') => format!("{}>", t.split(['>', ' ', '\n']).next().unwrap_or_default()),
        t if t.starts_with("[Request interrupted") => "the interrupt's marker".into(),
        _ => "plain text".into(),
    }
}

fn subsequence<T: PartialEq>(of: &[T], all: &[T]) -> bool {
    let mut all = all.iter();
    of.iter().all(|x| all.any(|y| y == x))
}

type Tokens = [i64; 5];

fn tokens(usage_json: &str) -> Tokens {
    let v = json(usage_json);
    v.as_object().into_iter().flatten().filter(|(m, _)| !m.starts_with('<')).fold([0; 5], |mut a, (_, m)| {
        for (x, k) in a.iter_mut().zip(["messages", "input_tokens", "output_tokens", "cache_read_input_tokens", "cache_creation_input_tokens"]) {
            *x += m[k].as_i64().unwrap_or(0);
        }
        a
    })
}

pub async fn run(from: &str, to: &str, before: &str) -> Result<()> {
    let open = |p: &str| SqliteConnectOptions::new().filename(p).read_only(true);
    let mut old = SqliteConnection::connect_with(&open(from)).await?;
    let mut new = SqliteConnection::connect_with(&open(to)).await?;
    let db = Db::open(std::path::Path::new(to)).await?;
    let mut before_all = was(before)?;
    let (mut t, mut kinds, mut wrong) = (Tally::default(), Tally::default(), Tally::default());
    let history: HashMap<String, (String, Tokens)> = db
        .history("", i64::MAX, 10_000, &Default::default())
        .await?
        .into_iter()
        .map(|(s, first, spent)| {
            let sum = spent.iter().filter(|m| !m.model.starts_with('<')).fold([0; 5], |a: Tokens, m| {
                let x = [m.messages, m.input, m.output, m.cache_read, m.cache_write];
                std::array::from_fn(|k| a[k] + x[k] as i64)
            });
            (s.id, (first, sum))
        })
        .collect();
    let sessions = sqlx::query("SELECT n, id, node_id, harness_session, inherits IS NOT NULL AS fork, last_reply, ended_ms FROM sessions ORDER BY n")
        .fetch_all(&mut new)
        .await?;
    let mut id_of: HashMap<(String, String), String> = HashMap::new();
    for s in &sessions {
        let (n, id, node, own, fork): (i64, String, String, String, bool) = (s.get(0), s.get(1), s.get(2), s.get(3), s.get(4));
        id_of.insert((node.clone(), own.clone()), id.clone());
        let rows = sqlx::query("SELECT seq, time_ms, source, kind, payload, line_id FROM events WHERE node_id = ?1 AND session_id = ?2 ORDER BY seq")
            .bind(&node)
            .bind(&own)
            .fetch_all(&mut old)
            .await?;
        let events: Vec<Old> = rows.iter().map(old_event).collect();
        drop(rows);
        let mut differs = |what: &str, yes: bool| wrong.add(what, yes as i64);

        let shown = meant(before_all.remove(&(node.clone(), own.clone())).unwrap_or_default(), &mut t);
        // The new: its facts, and the core over what the hub streams a client.
        let stored = db.session_events(&id, 0, usize::MAX >> 1).await?;
        let (mut facts, mut talk, mut items) = (Vec::new(), Conversation::default(), Vec::new());
        let view = ConversationView::new(true);
        let (mut named, mut answered, mut said) = (HashSet::new(), HashSet::new(), 0);
        for (e, _) in &stored {
            for b in e.facts.iter().filter_map(|f| f.body.as_ref()) {
                if let Body::Item(i) = b {
                    facts.extend(is(e.time_ms, i));
                    let tool = i.tool.as_ref();
                    if tool.is_some_and(|t| !t.name.is_empty()) {
                        named.insert(i.id.clone());
                    }
                    if tool.is_some_and(|t| t.status() != ToolStatus::Unspecified) {
                        answered.insert(i.id.clone());
                    }
                    said += i64::from(tool.is_none());
                }
            }
            items.extend(talk.push(e).items);
        }
        view.push(items);
        let items = view.last_items(u32::MAX);
        let count = |f: &dyn Fn(&saarthi_core::Item) -> bool| items.iter().filter(|i| f(i)).count() as i64;
        differs("shown: items that are no calls", count(&|i| !matches!(i.role, Is::Tool | Is::Turn | Is::Stopped)) != said);
        differs("shown: calls", count(&|i| i.role == Is::Tool && !i.tool.is_empty()) != named.len() as i64);
        differs("shown: calls with their result", count(&|i| !i.tool.is_empty() && i.result.is_some()) != named.intersection(&answered).count() as i64);
        t.add("shown: how a turn ended", count(&|i| matches!(i.role, Is::Turn | Is::Stopped)));
        t.add("sessions", 1);
        t.add("forks that inherit", fork as i64);
        t.add("items, old", shown.len() as i64);
        t.add("items, new", facts.len() as i64);
        if fork {
            // It shows its parent's subagents too, which its own copy lacked.
            t.add("items a fork shows now and did not", facts.len() as i64 - shown.len() as i64);
            differs("items: a fork that lost one", !subsequence(&shown, &facts));
        } else {
            differs("items", shown != facts);
            for (a, b) in shown.iter().zip(&facts).filter(|(a, b)| a != b).take(1) {
                let off: Vec<&str> = [("role", a.0 != b.0), ("time", a.1 != b.1), ("failed", a.2 != b.2), ("tool", a.3[0] != b.3[0]), ("text", a.3[1] != b.3[1]), ("detail", a.3[2] != b.3[2]), ("diff", a.3[3] != b.3[3])]
                    .into_iter().filter(|x| x.1).map(|x| x.0).collect();
                kinds.add(format!("an item, {} for {}: {}", b.0, a.0, off.join(", ")), 1);
            }
        }
        let ended: Option<i64> = s.get("ended_ms");

        // Each prompt: what AwaitTurn answered, and what it answers.
        let turns: Vec<(String, i64, Option<i64>)> = sqlx::query_as("SELECT id, started, ended FROM turns WHERE session = ?1 ORDER BY started").bind(n).fetch_all(&mut new).await?;
        let mut ends: HashMap<i64, Turn> = HashMap::new();
        let mut done = Vec::new();
        let mut items_after_end = 0;
        let mut open_turn = None;
        for (e, _) in &stored {
            for b in e.facts.iter().filter_map(|f| f.body.as_ref()) {
                if let Body::Turn(x) = b {
                    if let Some(end) = &x.ended {
                        if end.reason() == Reason::Done {
                            done.push(end.reply.clone());
                        }
                        ends.insert(e.seq as i64, x.clone());
                        open_turn = Some(end.last_record.clone());
                    } else {
                        open_turn = None;
                    }
                }
            }
            // The invariant: nothing of a turn's own thread after its end and before the next one.
            if open_turn.is_some() && e.facts.iter().any(|f| matches!(&f.body, Some(Body::Item(i)) if i.parent.is_empty() && i.role() == Role::Assistant)) {
                items_after_end += 1;
            }
        }
        t.add("replies after a turn's end and before the next turn", items_after_end);
        let stops: Vec<String> = events.iter().filter(|e| old_end(e) == Some("stopped"))
            .map(|e| json(&e.payload_json)["last_assistant_message"].as_str().unwrap_or_default().to_string()).collect();
        t.add("Stops, old", stops.len() as i64);
        t.add("turns finished, new", done.len() as i64);
        differs("Stops and their replies, in order", !subsequence(&stops, &done));
        let hooks: HashMap<String, i64> = sqlx::query_as::<_, (String, i64)>("SELECT name, id & 4294967295 FROM records WHERE id >> 32 = ?1 AND kind = 2").bind(n).fetch_all(&mut new).await?.into_iter().collect();
        let mut unlike = false;
        for (k, e) in events.iter().enumerate().filter(|(_, e)| e.source() == EventSource::Hook && e.kind == "UserPromptSubmit") {
            let today = events[k + 1..].iter().find_map(|e| Some((old_end(e)?, e)));
            let today = match today {
                Some(("stopped", e)) => Some(("stopped", json(&e.payload_json)["last_assistant_message"].as_str().unwrap_or_default().to_string())),
                Some((how, _)) => Some((how, String::new())),
                None => ended.map(|_| ("ended", String::new())),
            };
            let prompt = json(&e.payload_json)["prompt_id"].as_str().unwrap_or_default().to_string();
            let at = hooks.get(&format!("hook-{}", e.seq)).copied().unwrap_or(0);
            // Its own turn, else the one it was typed into.
            let its = turns.iter().find(|x| x.0 == prompt).or_else(|| turns.iter().find(|x| x.1 >= at || x.2.is_none_or(|end| end >= at)));
            let now = its.and_then(|x| ends.get(&x.2?)).and_then(|x| x.ended.clone());
            t.add("prompts asked after", 1);
            let how = now.as_ref().map(|n| new_end(n.reason()));
            if today.as_ref().map(|x| x.0) == how && today.as_ref().map(|x| x.1.as_str()).unwrap_or_default() == now.as_ref().map(|n| n.reply.as_str()).unwrap_or_default() {
                continue;
            }
            unlike = true;
            let same = today.as_ref().map(|x| x.0) == how;
            kinds.add(format!("a prompt's turn: {} before, {}{} now", today.map_or("nothing", |x| x.0), how.unwrap_or("nothing"), if same { " with another reply" } else { "" }), 1);
        }
        differs("turn ends", unlike);

        // Tokens turn by turn: the node's running totals against the facts.
        let (mut node_sum, mut fact_sum) = ([0i64; 5], [0i64; 5]);
        let mut at_line: Vec<Tokens> = Vec::new();
        for e in &events {
            if e.source() == EventSource::Daemon && e.kind == "usage" {
                node_sum = tokens(&e.payload_json);
            }
            if e.source() == EventSource::Transcript && e.kind == "system" && json(&e.payload_json)["subtype"] == "turn_duration" {
                at_line.push(node_sum);
            }
        }
        let mut seen: HashMap<String, Tokens> = HashMap::new();
        let mut off_by: Vec<Tokens> = Vec::new();
        for (e, r) in &stored {
            for b in e.facts.iter().filter_map(|f| f.body.as_ref()) {
                if let Body::Usage(u) = b {
                    let x = [1, u.input as i64, u.output as i64, u.cache_read as i64, u.cache_write as i64];
                    let m = seen.entry(u.message.clone()).or_insert([0; 5]);
                    for k in 0..5 {
                        let more = (x[k] - m[k]).max(0);
                        (m[k], fact_sum[k]) = (m[k] + more, fact_sum[k] + more);
                    }
                }
            }
            if let Some(r) = r && r.kind == 1 && json(&String::from_utf8_lossy(&r.body))["subtype"] == "turn_duration" {
                off_by.push(fact_sum);
            }
        }
        if !fork && at_line.len() == off_by.len() {
            let mut last = [0i64; 5];
            for (a, b) in at_line.iter().zip(&off_by) {
                let gap: Tokens = std::array::from_fn(|k| b[k] - a[k]);
                let step: Tokens = std::array::from_fn(|k| gap[k] - last[k]);
                last = gap;
                t.add("turns whose tokens are compared", 1);
                if step != [0; 5] {
                    let way = if step[0] > 0 { "more messages now" } else if step[0] < 0 { "fewer messages now" } else if step[2] != 0 { "the same messages, other output" } else { "the same messages, other counts" };
                    kinds.add(format!("a turn's tokens: {way} ({:+} messages); the running gap after it is {} messages", step[0], gap[0]), 1);
                }
            }
        }

        // Requests.
        let was = sqlx::query("SELECT id, kind, tool_name, tool_input, created_ms, closed_ms, reason, resolution FROM pending WHERE node_id = ?1 AND session_id = ?2 ORDER BY id").bind(&node).bind(&own).fetch_all(&mut old).await?;
        let is = sqlx::query("SELECT id, kind, tool, input, created_ms, closed_ms, reason, by, decision FROM requests WHERE session_id = ?1 ORDER BY id").bind(&id).fetch_all(&mut new).await?;
        t.add("requests", was.len() as i64);
        let last = |s: &str| s.rsplit('_').next().unwrap_or_default().to_string();
        let row = |r: &SqliteRow| (r.get::<String, _>(0), last(r.get(1)), r.get::<String, _>(2), r.get::<String, _>(3), r.get::<i64, _>(4), r.get::<Option<i64>, _>(5));
        let a: Vec<_> = was.iter().map(|r| { let v = json(&r.get::<Option<String>, _>(7).unwrap_or_default()); (row(r), last(&r.get::<Option<String>, _>(6).unwrap_or_default()), v["by"].as_str().unwrap_or_default().to_string(), v["decision"].as_str().unwrap_or_default().to_string()) }).collect();
        let b: Vec<_> = is.iter().map(|r| (row(r), last(r.get(6)), r.get::<String, _>(7), r.get::<String, _>(8))).collect();
        differs("requests, and how each closed", a != b);

        // History.
        let lines = events.iter().filter(|e| e.source() == EventSource::Transcript).count();
        t.add("sessions in History, old", (lines > 0) as i64);
        t.add("sessions in History, new", history.contains_key(&id) as i64);
        differs("History's list", (lines > 0) != history.contains_key(&id));
        let (first, usage) = history.get(&id).cloned().unwrap_or_default();
        // Whether there is one: the texts were compared before, and what reads them has not changed.
        let title = shown.iter().any(|f| f.0 == "user");
        if title == first.is_empty() {
            wrong.add("History's first prompt", 1);
            kinds.add(format!("a first prompt: {} before, {} now", if title { "one" } else { "none" }, if first.is_empty() { "none" } else { "another" }), 1);
        }
        let reply = events.iter().rev().find(|e| e.source() == EventSource::Transcript && e.kind == "assistant" && e.payload_json.contains("\"type\":\"text\""));
        let reply = reply.map(|e| json(&e.payload_json)).map(|v| {
            let parts: Vec<&str> = v["message"]["content"].as_array().into_iter().flatten().filter(|b| b["type"] == "text").filter_map(|b| b["text"].as_str()).collect();
            let side = v["isSidechain"] == true;
            (parts.join("\n\n").split_whitespace().collect::<Vec<_>>().join(" ").chars().take(280).collect::<String>(), side)
        });
        let now: String = s.get::<String, _>("last_reply").chars().take(280).collect();
        if let Some((text, side)) = reply.filter(|r| r.0 != now) {
            wrong.add("the last reply", 1);
            kinds.add(format!("a last reply: {}", if side { "a subagent's before" } else if text.is_empty() { "none before" } else if now.is_empty() { "none now" } else { "another" }), 1);
        }
        let report = events.iter().rev().find(|e| e.source() == EventSource::Daemon && e.kind == "usage").map(|e| tokens(&e.payload_json)).unwrap_or_default();
        let sum = usage;
        if report != sum {
            wrong.add("History's tokens", 1);
            let gap: Tokens = std::array::from_fn(|k| sum[k] - report[k]);
            kinds.add(format!("a session's tokens{}: {:+} messages, {:+} output", if fork { ", a fork's" } else { "" }, gap[0], gap[2]), 1);
        }

        // The search index.
        let held: HashSet<String> = stored.iter().filter(|(e, _)| e.facts.iter().any(|f| matches!(&f.body, Some(Body::Item(i)) if matches!(i.role(), Role::User | Role::Assistant) && !i.text.is_empty()))).map(|(e, _)| e.from_record.clone()).collect();
        for e in &events {
            let v = json(&e.payload_json);
            let old_has = searched(e, &v);
            t.add("lines searched, old", old_has.is_some() as i64);
            match (old_has, held.contains(&e.line_id)) {
                (Some(text), false) => kinds.add(format!("searched before and not now: {}", opens(&text)), 1),
                (None, true) => kinds.add(format!("searched now and not before: {}", if v["isMeta"] == true { "a line marked for the model alone" } else { "another" }), 1),
                _ => {}
            }
        }
        let rows: i64 = sqlx::query_scalar("SELECT count(*) FROM search_text WHERE rowid > ?1 << 32 AND rowid < ?1 + 1 << 32").bind(n).fetch_one(&mut new).await?;
        t.add("lines searched, new", rows);
    }

    // What was counted, row by row.
    let mut there: HashMap<String, SqliteRow> = HashMap::new();
    for r in sqlx::query("SELECT * FROM usage_messages WHERE copy = 0").fetch_all(&mut new).await? {
        if there.insert(r.get("message_id"), r).is_some() {
            wrong.add("a message counted for two sessions", 1);
        }
    }
    let mut unlike = HashSet::new();
    let rows = sqlx::query("SELECT * FROM usage_messages").fetch_all(&mut old).await?;
    t.add("messages counted, old", rows.len() as i64);
    t.add("messages counted, new", there.len() as i64);
    for r in &rows {
        let id = id_of.get(&(r.get("node_id"), r.get("session_id"))).cloned().unwrap_or_default();
        let n = there.get(&r.get::<String, _>("message_id"));
        let off: Vec<&str> = match n {
            None => vec!["none now"],
            Some(n) => {
                let text = |c: &str| n.get::<String, _>(c) != r.get::<String, _>(c);
                let num = |c: &str| n.get::<i64, _>(c) != r.get::<i64, _>(c);
                [("another session", n.get::<String, _>("session_id") != id), ("time", num("time_ms")), ("model", text("model")), ("effort", text("effort")), ("subagent", num("sidechain")), ("input", num("input")), ("output", num("output")),
                 ("cache read", num("cache_read")), ("cache write", num("cache_write")), ("tool uses", num("tool_uses")), ("request", !r.get::<String, _>("request_id").is_empty() && text("request_id"))]
                    .into_iter().filter(|x| x.1).map(|x| x.0).collect()
            }
        };
        if !off.is_empty() {
            kinds.add(format!("a counted message: {}", off.join(", ")), 1);
            unlike.insert(id);
        }
    }
    wrong.add("usage counted", unlike.len() as i64);
    let was: HashMap<(String, String), i64> = sqlx::query_as::<_, (String, String, String, i64)>("SELECT node_id, session_id, line_id, time_ms FROM session_prompts").fetch_all(&mut old).await?
        .into_iter().map(|(n, s, l, t)| ((id_of.get(&(n, s)).cloned().unwrap_or_default(), l), t)).collect();
    let is: HashMap<(String, String), (i64, bool)> = sqlx::query_as::<_, (String, String, i64, bool)>("SELECT session_id, line_id, time_ms, peer FROM session_prompts").fetch_all(&mut new).await?
        .into_iter().map(|(s, l, t, p)| ((s, l), (t, p))).collect();
    t.add("prompts counted, old", was.len() as i64);
    t.add("prompts counted as asked, new", is.values().filter(|x| !x.1).count() as i64);
    t.add("prompts of other sessions, new", is.values().filter(|x| x.1).count() as i64);
    let anywhere: HashSet<&String> = is.keys().map(|k| &k.1).collect();
    for (k, time) in &was {
        match is.get(k) {
            Some((now, _)) if now != time => kinds.add("a prompt: another time", 1),
            Some(_) => {}
            None => {
                let line: Option<String> = sqlx::query_scalar("SELECT payload FROM events WHERE line_id = ?1 LIMIT 1").bind(&k.1).fetch_optional(&mut old).await?;
                let v = json(&line.unwrap_or_default());
                let what = if v["isCompactSummary"] == true { "a compaction's summary" } else if anywhere.contains(&k.1) { "a fork's copy" } else { "another" };
                kinds.add(format!("a prompt no longer counted: {what}"), 1);
            }
        }
    }
    for (k, (_, peer)) in is.iter().filter(|(k, _)| !was.contains_key(*k)) {
        let line: Option<String> = sqlx::query_scalar("SELECT payload FROM events WHERE line_id = ?1 LIMIT 1").bind(&k.1).fetch_optional(&mut old).await?;
        let v = json(&line.unwrap_or_default());
        let c = &v["message"]["content"];
        let text = c.as_str().or(c[0]["text"].as_str()).unwrap_or_default();
        let what = if *peer { "another session's message".into() } else { opens(text) };
        kinds.add(format!("a prompt counted now: {what}"), 1);
    }
    for table in ["session_accounts", "answer_accounts", "calls", "activity", "usage_alerts", "nodes"] {
        let sql = |c: &str| format!("SELECT count(*) FROM {c}");
        let a: i64 = sqlx::query_scalar(sqlx::AssertSqlSafe(sql(table))).fetch_one(&mut old).await?;
        let b: i64 = sqlx::query_scalar(sqlx::AssertSqlSafe(sql(table))).fetch_one(&mut new).await?;
        wrong.add(format!("rows of {table}"), a - b);
    }

    println!("== counts");
    t.0.iter().for_each(|(k, n)| println!("  {k}: {n}"));
    println!("== differ, of {} sessions", sessions.len());
    wrong.0.iter().for_each(|(k, n)| println!("  {k}: {n}"));
    println!("== the differences, by kind");
    kinds.0.iter().for_each(|(k, n)| println!("  {k}: {n}"));
    let _ = Event::decode(&[][..]);
    Ok(())
}
