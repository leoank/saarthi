//! Usage and time by project, machine, account, model, directory or launcher (ADR-0088,
//! [[EXP-20261214-rkr6pb]]), from the rows the hub keeps as transcript lines arrive: one per
//! API message (its usage counted once, subagents' included) and one per prompt a person
//! typed. A turn runs from a prompt to the last answer before the next, how long the agent
//! worked on its own; the time spent is the turns' together, since first to last answer is
//! mostly idle. Each answer counts under the account that served its session then
//! (`session_accounts`, ADR-0086), as the transcript names none.

use std::collections::{BTreeMap, HashMap, HashSet};

use anyhow::Result;
use saarthi_proto::control::v1::{StatsGroup, StatsResponse, StatsSplit, TokenCounts};
use saarthi_proto::event::v1::Session;
use sqlx::Row;

use crate::db::Db;

/// What a statistics query covers.
#[derive(Clone, Debug, Default)]
pub struct Scope {
    pub since_ms: i64,
    /// Exclusive; `i64::MAX` for now.
    pub until_ms: i64,
    pub node_id: String,
    pub labels: HashMap<String, String>,
    /// One session of `node_id`'s; empty for all.
    pub session_id: String,
}

/// How answers are grouped.
#[derive(Clone, Debug, PartialEq)]
pub enum GroupBy {
    Label(String),
    Node,
    Account,
    Model,
    Directory,
    Launcher,
}

impl GroupBy {
    pub fn parse(s: &str) -> Option<Self> {
        Some(match s {
            "" => GroupBy::Label("project".into()),
            "node" => GroupBy::Node,
            "account" => GroupBy::Account,
            "model" => GroupBy::Model,
            "directory" => GroupBy::Directory,
            "launcher" => GroupBy::Launcher,
            other => GroupBy::Label(other.strip_prefix("label:").filter(|k| !k.is_empty())?.to_string()),
        })
    }

    pub fn name(&self) -> String {
        match self {
            GroupBy::Label(k) => format!("label:{k}"),
            GroupBy::Node => "node".into(),
            GroupBy::Account => "account".into(),
            GroupBy::Model => "model".into(),
            GroupBy::Directory => "directory".into(),
            GroupBy::Launcher => "launcher".into(),
        }
    }
}

/// One API answer, as `usage_messages` keeps it.
#[derive(Clone, Debug, Default)]
pub struct Message {
    pub time_ms: i64,
    pub model: String,
    pub effort: String,
    pub sidechain: bool,
    pub tokens: [u64; 4],
    pub tool_uses: u64,
    /// The API's id of the request it answered, from its transcript lines; empty if none.
    pub request_id: String,
}

/// What a statistics query reads, per session `(node, id)`.
#[derive(Default)]
pub struct Rows {
    pub sessions: Vec<Session>,
    pub messages: HashMap<(String, String), Vec<Message>>,
    pub prompts: HashMap<(String, String), Vec<i64>>,
    pub accounts: HashMap<(String, String), Vec<(String, i64)>>,
    /// The account the hub's relay recorded serving each answer, by request id (item 22).
    pub served: HashMap<String, String>,
    pub node_names: HashMap<String, String>,
}

impl Db {
    /// The rows for `scope`: the sessions with an answer in it, their answers in it, all
    /// their prompts before its end, their accounts over time, and the nodes' names.
    pub async fn stats_rows(&self, scope: &Scope) -> Result<Rows> {
        // The sessions with an answer in the scope, its bounds bound to ?1, ?2 and ?3.
        macro_rules! in_scope {
            () => {
                "SELECT DISTINCT node_id, session_id FROM usage_messages WHERE time_ms >= ?1 AND time_ms < ?2 AND (?3 = '' OR node_id = ?3) AND (?4 = '' OR session_id = ?4)"
            };
        }
        let sessions: Vec<Session> =
            sqlx::query(concat!("SELECT * FROM sessions WHERE (node_id, id) IN (", in_scope!(), ")"))
                .bind(scope.since_ms)
                .bind(scope.until_ms)
                .bind(&scope.node_id)
                .bind(&scope.session_id)
                .fetch_all(&self.pool)
                .await?
                .iter()
                .map(|r| {
                    let mut s = crate::db::session_from(r);
                    s.node_id = r.get("node_id");
                    s
                })
                .filter(|s| scope.labels.iter().all(|(k, v)| s.labels.get(k) == Some(v)))
                .collect();
        let mut rows = Rows { sessions, ..Default::default() };
        let kept: HashSet<(String, String)> = rows.sessions.iter().map(|s| (s.node_id.clone(), s.id.clone())).collect();
        let key = |r: &sqlx::sqlite::SqliteRow| (r.get::<String, _>("node_id"), r.get::<String, _>("session_id"));
        for r in sqlx::query(
            "SELECT node_id, session_id, time_ms, model, effort, sidechain, input, output, cache_read, cache_write, tool_uses, request_id
             FROM usage_messages WHERE time_ms >= ?1 AND time_ms < ?2 AND (?3 = '' OR node_id = ?3) AND (?4 = '' OR session_id = ?4) ORDER BY time_ms",
        )
        .bind(scope.since_ms)
        .bind(scope.until_ms)
        .bind(&scope.node_id)
        .bind(&scope.session_id)
        .fetch_all(&self.pool)
        .await?
        {
            let k = key(&r);
            if !kept.contains(&k) {
                continue;
            }
            let n = |c: &str| r.get::<i64, _>(c).max(0) as u64;
            rows.messages.entry(k).or_default().push(Message {
                time_ms: r.get("time_ms"),
                model: r.get("model"),
                effort: r.get("effort"),
                sidechain: r.get::<i64, _>("sidechain") != 0,
                tokens: [n("input"), n("output"), n("cache_read"), n("cache_write")],
                tool_uses: n("tool_uses"),
                request_id: r.get("request_id"),
            });
        }
        for r in sqlx::query(concat!(
            "SELECT node_id, session_id, time_ms FROM session_prompts WHERE time_ms < ?2 AND (node_id, session_id) IN (",
            in_scope!(),
            ") ORDER BY time_ms"
        ))
        .bind(scope.since_ms)
        .bind(scope.until_ms)
        .bind(&scope.node_id)
        .bind(&scope.session_id)
        .fetch_all(&self.pool)
        .await?
        {
            rows.prompts.entry(key(&r)).or_default().push(r.get("time_ms"));
        }
        for r in sqlx::query(concat!(
            "SELECT node_id, session_id, claude_token, from_ms FROM session_accounts WHERE (node_id, session_id) IN (",
            in_scope!(),
            ") ORDER BY from_ms, rowid"
        ))
        .bind(scope.since_ms)
        .bind(scope.until_ms)
        .bind(&scope.node_id)
        .bind(&scope.session_id)
        .fetch_all(&self.pool)
        .await?
        {
            rows.accounts.entry(key(&r)).or_default().push((r.get("claude_token"), r.get("from_ms")));
        }
        // The account the relay saw serve each answer (item 22), for the answers in scope.
        for r in sqlx::query(
            "SELECT a.request_id, a.claude_token FROM answer_accounts a JOIN usage_messages u ON u.request_id = a.request_id
             WHERE u.time_ms >= ?1 AND u.time_ms < ?2 AND (?3 = '' OR u.node_id = ?3) AND (?4 = '' OR u.session_id = ?4)",
        )
        .bind(scope.since_ms)
        .bind(scope.until_ms)
        .bind(&scope.node_id)
        .bind(&scope.session_id)
        .fetch_all(&self.pool)
        .await?
        {
            rows.served.insert(r.get("request_id"), r.get("claude_token"));
        }
        for r in sqlx::query("SELECT id, name FROM nodes").fetch_all(&self.pool).await? {
            rows.node_names.insert(r.get("id"), r.get("name"));
        }
        Ok(rows)
    }
}

/// Builds the response: a group per key, most output first, and their total.
pub fn compute(rows: &Rows, by: &GroupBy) -> StatsResponse {
    let mut groups: BTreeMap<String, Acc> = BTreeMap::new();
    let mut total = Acc::default();
    for s in &rows.sessions {
        let k = (s.node_id.clone(), s.id.clone());
        let Some(messages) = rows.messages.get(&k) else { continue };
        let spans = rows.accounts.get(&k).map(Vec::as_slice).unwrap_or(&[]);
        // The account the relay saw serve it, else the one the session was on at its time.
        let account = |m: &Message| -> String {
            if let Some(name) = rows.served.get(&m.request_id).filter(|_| !m.request_id.is_empty()) {
                return name.clone();
            }
            let t = m.time_ms;
            let name = spans.iter().rev().find(|(_, from)| *from <= t).or(spans.first()).map(|(n, _)| n.clone());
            let name = name.unwrap_or_else(|| s.claude_token.clone());
            if name.is_empty() { "own login".into() } else { name }
        };
        let key_of = |m: &Message| -> String {
            match by {
                GroupBy::Label(l) => s.labels.get(l).cloned().unwrap_or_default(),
                GroupBy::Node => rows.node_names.get(&s.node_id).cloned().unwrap_or_else(|| s.node_id.clone()),
                GroupBy::Account => account(m),
                GroupBy::Model => m.model.clone(),
                GroupBy::Directory => s.cwd.clone(),
                GroupBy::Launcher => s.launched_by.clone(),
            }
        };
        // The answers, each to its group.
        for m in messages {
            let acc = [account(m)];
            for g in [groups.entry(key_of(m)).or_default(), &mut total] {
                g.add(&k, m, &acc[0]);
            }
        }
        // Turns: each prompt to the last answer before the next; answers before the first
        // prompt (a spawn's own) make a turn from the first of them.
        let prompts = rows.prompts.get(&k).map(Vec::as_slice).unwrap_or(&[]);
        let mut starts: Vec<i64> = prompts.to_vec();
        if messages.first().is_some_and(|m| prompts.first().is_none_or(|p| m.time_ms < *p)) {
            starts.insert(0, messages[0].time_ms);
        }
        for (i, start) in starts.iter().enumerate() {
            let end = starts.get(i + 1).copied().unwrap_or(i64::MAX);
            let inside: Vec<&Message> = messages.iter().filter(|m| m.time_ms >= *start && m.time_ms < end).collect();
            let Some(first) = inside.first() else { continue };
            let turn = Turn {
                ms: inside.iter().map(|m| m.time_ms).max().unwrap_or(*start) - start,
                messages: inside.len() as u32,
                tool_uses: inside.iter().map(|m| m.tool_uses as u32).sum(),
                output: inside.iter().map(|m| m.tokens[1]).sum(),
            };
            for g in [groups.entry(key_of(first)).or_default(), &mut total] {
                g.turns.push(turn);
            }
        }
        // Wall time, per session, to the group of its first answer.
        let wall = messages.last().map(|m| m.time_ms).unwrap_or(0) - messages.first().map(|m| m.time_ms).unwrap_or(0);
        for g in [groups.entry(key_of(&messages[0])).or_default(), &mut total] {
            g.wall_ms += wall;
        }
    }
    let mut out: Vec<StatsGroup> = groups.into_iter().map(|(key, acc)| acc.group(key)).collect();
    out.sort_by(|a, b| {
        let o = |g: &StatsGroup| g.tokens.as_ref().map(|t| t.output).unwrap_or(0);
        o(b).cmp(&o(a)).then(a.key.cmp(&b.key))
    });
    StatsResponse { groups: out, total: Some(total.group(String::new())), group_by: by.name() }
}

#[derive(Clone, Copy, Default)]
struct Turn {
    ms: i64,
    messages: u32,
    tool_uses: u32,
    output: u64,
}

#[derive(Default)]
struct Acc {
    sessions: HashSet<(String, String)>,
    messages: u64,
    tokens: [u64; 4],
    subagents: [u64; 4],
    tool_uses: u64,
    by_account: BTreeMap<String, (u64, [u64; 4])>,
    by_model: BTreeMap<String, (u64, [u64; 4])>,
    by_effort: BTreeMap<String, (u64, [u64; 4])>,
    turns: Vec<Turn>,
    wall_ms: i64,
    first_ms: i64,
    last_ms: i64,
}

fn add4(a: &mut [u64; 4], b: &[u64; 4]) {
    for i in 0..4 {
        a[i] += b[i];
    }
}

fn counts(t: &[u64; 4]) -> TokenCounts {
    TokenCounts { input: t[0], output: t[1], cache_read: t[2], cache_write: t[3] }
}

/// The value at quantile `q` of `xs`, nearest rank.
fn quantile<T: Copy + Ord + Default>(mut xs: Vec<T>, q: f64) -> T {
    if xs.is_empty() {
        return T::default();
    }
    xs.sort();
    let i = ((q * xs.len() as f64).ceil() as usize).clamp(1, xs.len()) - 1;
    xs[i]
}

impl Acc {
    fn add(&mut self, session: &(String, String), m: &Message, account: &str) {
        self.sessions.insert(session.clone());
        self.messages += 1;
        add4(&mut self.tokens, &m.tokens);
        if m.sidechain {
            add4(&mut self.subagents, &m.tokens);
        }
        self.tool_uses += m.tool_uses;
        for (map, k) in [
            (&mut self.by_account, account),
            (&mut self.by_model, m.model.as_str()),
            (&mut self.by_effort, m.effort.as_str()),
        ] {
            let e = map.entry(k.to_string()).or_default();
            e.0 += 1;
            add4(&mut e.1, &m.tokens);
        }
        self.first_ms = if self.first_ms == 0 { m.time_ms } else { self.first_ms.min(m.time_ms) };
        self.last_ms = self.last_ms.max(m.time_ms);
    }

    fn group(self, key: String) -> StatsGroup {
        let splits = |map: BTreeMap<String, (u64, [u64; 4])>| -> Vec<StatsSplit> {
            let mut v: Vec<StatsSplit> = map
                .into_iter()
                .map(|(key, (messages, t))| StatsSplit { key, messages, tokens: Some(counts(&t)) })
                .collect();
            v.sort_by_key(|s| std::cmp::Reverse(s.tokens.as_ref().map(|t| t.output).unwrap_or(0)));
            v
        };
        let ms: Vec<i64> = self.turns.iter().map(|t| t.ms).collect();
        StatsGroup {
            key,
            sessions: self.sessions.len() as u32,
            messages: self.messages,
            tokens: Some(counts(&self.tokens)),
            subagents: Some(counts(&self.subagents)),
            by_account: splits(self.by_account),
            by_model: splits(self.by_model),
            by_effort: splits(self.by_effort),
            turns: self.turns.len() as u32,
            active_ms: ms.iter().sum(),
            wall_ms: self.wall_ms,
            turn_ms_p50: quantile(ms.clone(), 0.5),
            turn_ms_p90: quantile(ms.clone(), 0.9),
            turn_ms_max: ms.iter().copied().max().unwrap_or(0),
            turn_messages_p90: quantile(self.turns.iter().map(|t| t.messages).collect(), 0.9),
            turn_tool_uses_p90: quantile(self.turns.iter().map(|t| t.tool_uses).collect(), 0.9),
            turn_output_p90: quantile(self.turns.iter().map(|t| t.output).collect(), 0.9),
            tool_uses: self.tool_uses,
            first_ms: self.first_ms,
            last_ms: self.last_ms,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use saarthi_proto::event::v1::{Event, EventSource};

    fn line(
        node: &str,
        seq: u64,
        session: &str,
        kind: &str,
        line_id: &str,
        json: serde_json::Value,
    ) -> (String, Event) {
        (
            node.to_string(),
            Event {
                session_id: session.into(),
                seq,
                time_ms: 0,
                source: EventSource::Transcript.into(),
                kind: kind.into(),
                payload_json: json.to_string(),
                line_id: line_id.into(),
            },
        )
    }

    /// `1_800_000_000 + s` seconds as a transcript's timestamp, `YYYY-MM-DDTHH:MM:SS.000Z`.
    fn at(s: i64) -> String {
        let t = 1_800_000_000 + s;
        let (days, secs) = (t.div_euclid(86_400), t.rem_euclid(86_400));
        // days since 1970-01-01 to a civil date (Hinnant)
        let z = days + 719_468;
        let era = z.div_euclid(146_097);
        let doe = z - era * 146_097;
        let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
        let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
        let mp = (5 * doy + 2) / 153;
        let d = doy - (153 * mp + 2) / 5 + 1;
        let m = if mp < 10 { mp + 3 } else { mp - 9 };
        let y = yoe + era * 400 + i64::from(m <= 2);
        format!("{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}.000Z", secs / 3600, secs % 3600 / 60, secs % 60)
    }

    fn assistant(id: &str, s: i64, model: &str, out: u64, tools: usize, side: bool) -> serde_json::Value {
        let mut content = vec![serde_json::json!({"type": "text", "text": "x"})];
        content.extend((0..tools).map(|_| serde_json::json!({"type": "tool_use", "name": "Bash"})));
        serde_json::json!({"type": "assistant", "timestamp": at(s), "isSidechain": side, "effort": "high",
            "message": {"id": id, "model": model, "content": content,
            "usage": {"input_tokens": 10, "output_tokens": out, "cache_read_input_tokens": 1000, "cache_creation_input_tokens": 100}}})
    }

    fn prompt(s: i64, text: &str) -> serde_json::Value {
        serde_json::json!({"type": "user", "timestamp": at(s), "message": {"role": "user", "content": text}})
    }

    /// Two sessions of project `app` and one of `web`; one moves account midway; a message
    /// spread over two lines counts once with both lines' tool calls; meta lines and tool
    /// results start no turn.
    #[tokio::test]
    async fn an_answer_is_charged_to_the_account_the_relay_saw_serve_it() {
        let dir = tempfile::tempdir().unwrap();
        let db = Db::open(&dir.path().join("hub.db")).await.unwrap();
        let (node, _) = db.register_node("mac", "0.1.0", 1).await.unwrap();
        let s = Session {
            id: "s1".into(),
            cwd: "/w/app".into(),
            started_ms: 1_800_000_000_000,
            claude_token: "work".into(),
            ..Default::default()
        };
        db.store_session(&node, &s).await.unwrap();
        // two answers in the session's time under work; the relay saw `personal` serve the second
        let with_request = |mut v: serde_json::Value, rid: &str| {
            v["requestId"] = rid.into();
            v
        };
        for (seq, (line_id, v)) in [
            ("l1", with_request(assistant("m1", 10, "claude-opus-5-5", 100, 0, false), "req_a")),
            ("l2", with_request(assistant("m2", 20, "claude-opus-5-5", 50, 0, false), "req_b")),
        ]
        .into_iter()
        .enumerate()
        {
            let (n, e) = line(&node, seq as u64 + 1, "s1", "assistant", line_id, v);
            db.store_event(&n, &e).await.unwrap();
        }
        db.record_answer_account("req_b", &node, "personal", 0).await.unwrap();
        let scope = Scope { until_ms: i64::MAX, node_id: node.clone(), session_id: "s1".into(), ..Default::default() };
        let r = compute(&db.stats_rows(&scope).await.unwrap(), &GroupBy::Account);
        let by: Vec<(&str, u64)> = r.groups.iter().map(|g| (g.key.as_str(), g.messages)).collect();
        assert_eq!(by, [("work", 1), ("personal", 1)], "req_a by the switch times, req_b as the relay saw");
    }

    #[tokio::test]
    async fn usage_and_turns_are_counted_once_per_message_by_project_and_account() {
        let dir = tempfile::tempdir().unwrap();
        let db = Db::open(&dir.path().join("hub.db")).await.unwrap();
        let (node, _) = db.register_node("mac", "0.1.0", 1).await.unwrap();
        let s = |id: &str, project: &str, token: &str| Session {
            id: id.into(),
            cwd: format!("/w/{project}"),
            started_ms: 1_800_000_000_000,
            claude_token: token.into(),
            labels: [("project".to_string(), project.to_string())].into(),
            ..Default::default()
        };
        for (id, project, token) in [("a1", "app", "work"), ("a2", "app", ""), ("w1", "web", "work")] {
            let s = s(id, project, token);
            db.store_session(&node, &s).await.unwrap();
            db.set_labels(&node, id, &s.labels, &[]).await.unwrap();
        }
        let mut seq = 0;
        let mut put = |session: &str, kind: &str, line_id: &str, json: serde_json::Value| {
            seq += 1;
            line(&node, seq, session, kind, line_id, json)
        };
        let lines = vec![
            // a1: a turn of 60 s with one message over two lines and a subagent's answer
            put("a1", "user", "p1", prompt(0, "fix it")),
            put("a1", "assistant", "l1", assistant("m1", 10, "claude-opus-5-5", 100, 1, false)),
            put("a1", "assistant", "l2", assistant("m1", 11, "claude-opus-5-5", 120, 2, false)),
            put(
                "a1",
                "user",
                "r1",
                serde_json::json!({"type": "user", "timestamp": at(20), "message": {"role": "user", "content": [{"type": "tool_result"}]}}),
            ),
            put(
                "a1",
                "user",
                "meta",
                serde_json::json!({"type": "user", "isMeta": true, "timestamp": at(21), "message": {"content": "skill"}}),
            ),
            put("a1", "assistant", "l3", assistant("m2", 40, "claude-haiku-5-5", 50, 0, true)),
            put("a1", "assistant", "l4", assistant("m3", 60, "claude-opus-5-5", 30, 0, false)),
            // a1: a second turn of 10 s
            put("a1", "user", "p2", prompt(1000, "and test it")),
            put("a1", "assistant", "l5", assistant("m4", 1010, "claude-opus-5-5", 40, 3, false)),
            // a2: its own login
            put("a2", "user", "p3", prompt(0, "hello")),
            put("a2", "assistant", "l6", assistant("m5", 5, "claude-sonnet-5-5", 10, 0, false)),
            // a synthetic notice is not an answer
            put(
                "a2",
                "assistant",
                "l7",
                serde_json::json!({"type": "assistant", "timestamp": at(6), "message": {"id": "s1", "model": "<synthetic>", "usage": {"output_tokens": 0}}}),
            ),
            put("w1", "user", "p4", prompt(0, "style it")),
            put("w1", "assistant", "l8", assistant("m6", 30, "claude-opus-5-5", 500, 0, false)),
        ];
        for (n, e) in &lines {
            db.store_event(n, e).await.unwrap();
        }
        // a1 moved to personal before its second turn
        db.set_session_claude_token(&node, "a1", "personal").await.unwrap();
        sqlx::query("UPDATE session_accounts SET from_ms = ?1 WHERE session_id = 'a1' AND claude_token = 'personal'")
            .bind(1_800_000_000_000i64 + 500_000)
            .execute(&db.pool)
            .await
            .unwrap();

        let scope = Scope { until_ms: i64::MAX, ..Default::default() };
        let r = compute(&db.stats_rows(&scope).await.unwrap(), &GroupBy::parse("").unwrap());
        assert_eq!(r.group_by, "label:project");
        assert_eq!(r.groups.iter().map(|g| g.key.as_str()).collect::<Vec<_>>(), ["web", "app"]);
        let app = &r.groups[1];
        assert_eq!((app.sessions, app.messages), (2, 5));
        let t = app.tokens.unwrap();
        assert_eq!((t.input, t.output, t.cache_read, t.cache_write), (50, 120 + 50 + 30 + 40 + 10, 5000, 500));
        assert_eq!(app.subagents.unwrap().output, 50);
        assert_eq!(app.tool_uses, 6, "both lines' tool calls, once each");
        // three turns: 60 s, 10 s, 5 s
        assert_eq!((app.turns, app.active_ms, app.turn_ms_max, app.turn_ms_p50), (3, 75_000, 60_000, 10_000));
        let acct: Vec<(&str, u64)> = app.by_account.iter().map(|s| (s.key.as_str(), s.messages)).collect();
        assert_eq!(acct, [("work", 3), ("personal", 1), ("own login", 1)]);
        assert_eq!(app.by_model[0].key, "claude-opus-5-5");
        assert_eq!(r.total.as_ref().unwrap().sessions, 3);

        // By account; only web; a period.
        let r = compute(&db.stats_rows(&scope).await.unwrap(), &GroupBy::Account);
        assert_eq!(
            r.groups.iter().map(|g| (g.key.as_str(), g.messages)).collect::<Vec<_>>(),
            [("work", 4), ("personal", 1), ("own login", 1)]
        );
        let web = Scope { labels: [("project".to_string(), "web".to_string())].into(), ..scope.clone() };
        assert_eq!(compute(&db.stats_rows(&web).await.unwrap(), &GroupBy::Node).groups[0].key, "mac");
        // One session, by account (item 21): a1 moved from work to personal midway.
        let one = Scope { node_id: node.clone(), session_id: "a1".into(), ..scope.clone() };
        let r = compute(&db.stats_rows(&one).await.unwrap(), &GroupBy::Account);
        assert_eq!(r.total.as_ref().unwrap().sessions, 1);
        assert_eq!(
            r.groups.iter().map(|g| (g.key.as_str(), g.messages)).collect::<Vec<_>>(),
            [("work", 3), ("personal", 1)]
        );
        let late = Scope { since_ms: 1_800_000_000_000 + 500_000, ..scope };
        let r = compute(&db.stats_rows(&late).await.unwrap(), &GroupBy::parse("").unwrap());
        assert_eq!((r.groups.len(), r.groups[0].messages, r.groups[0].turns), (1, 1, 1));
        assert!(GroupBy::parse("label:").is_none() && GroupBy::parse("colour").is_none());

        // The migration's backfill of the lines a hub already held gives the same rows as
        // taking them as they come.
        let rows = |db: Db| async move {
            let q = "SELECT node_id, session_id, message_id, time_ms, model, effort, sidechain, input, output, cache_read, cache_write, tool_uses
                     FROM usage_messages ORDER BY message_id";
            let m: Vec<String> = sqlx::query(q)
                .fetch_all(&db.pool)
                .await
                .unwrap()
                .iter()
                .map(|r| {
                    format!(
                        "{:?}",
                        (
                            r.get::<String, _>(2),
                            r.get::<i64, _>(3),
                            r.get::<String, _>(4),
                            r.get::<String, _>(5),
                            r.get::<i64, _>(6),
                            r.get::<i64, _>(7),
                            r.get::<i64, _>(8),
                            r.get::<i64, _>(9),
                            r.get::<i64, _>(10),
                            r.get::<i64, _>(11)
                        )
                    )
                })
                .collect();
            let p: Vec<(String, i64)> = sqlx::query_as("SELECT line_id, time_ms FROM session_prompts ORDER BY line_id")
                .fetch_all(&db.pool)
                .await
                .unwrap();
            (m, p)
        };
        // A fork's copy of a1's first answer, under another session, adds nothing.
        db.store_session(&node, &s("f1", "app", "work")).await.unwrap();
        let (n, copy) =
            line(&node, 1000, "f1", "assistant", "l1", assistant("m1", 10, "claude-opus-5-5", 100, 1, false));
        db.store_event(&n, &copy).await.unwrap();
        let live = rows(db.clone()).await;
        assert_eq!(live.0.len(), 6, "m1 to m6, once each");
        assert_eq!(live.1.iter().map(|(l, _)| l.as_str()).collect::<Vec<_>>(), ["p1", "p2", "p3", "p4"]);
        sqlx::raw_sql("DELETE FROM usage_messages; DELETE FROM session_prompts;").execute(&db.pool).await.unwrap();
        let migration = include_str!("../migrations/0026_usage_stats.sql");
        let backfill = &migration[migration.find("-- What the hub already holds").unwrap()
            ..migration.find("-- Labels given by directory").unwrap()];
        sqlx::raw_sql(sqlx::AssertSqlSafe(backfill)).execute(&db.pool).await.unwrap();
        assert_eq!(rows(db.clone()).await, live);
    }
}
