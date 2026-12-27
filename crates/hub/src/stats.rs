//! Usage and time by project, machine, account, model, directory or launcher (ADR-0088,
//! [[EXP-20261214-rkr6pb]]), from the rows the hub keeps as events arrive: one per
//! API message (its usage counted once, subagents' included) and one per prompt a person
//! asked, those another session sent apart. A turn runs from a prompt to the last answer before the next, how long the agent
//! worked on its own; the time spent is the turns' together, since first to last answer is
//! mostly idle. Each answer counts under the account that served its session then
//! (`session_accounts`, ADR-0086), as the transcript names none.

use std::collections::{BTreeMap, HashMap, HashSet};

use anyhow::Result;
use saarthi_proto::control::v2::{Group, Split, StatsResponse, Tokens as Counts, Turns};
use saarthi_proto::event::v1::Session;
use saarthi_proto::prices::{self, Tokens};
use sqlx::Row;

use crate::db::{Db, Filter};

/// The account of answers under the machine's own login.
pub const OWN_LOGIN: &str = "own login";

/// What a statistics query covers.
#[derive(Clone, Debug, Default)]
pub struct Scope {
    pub since_ms: i64,
    /// Exclusive; `i64::MAX` for now.
    pub until_ms: i64,
    pub filter: Filter,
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
    pub tokens: Tokens,
    pub tool_uses: u64,
    /// The API's id of the request it answered, from its transcript lines; empty if none.
    pub request_id: String,
}

/// What a statistics query reads, per session `(node, id)`.
#[derive(Default)]
pub struct Rows {
    pub sessions: Vec<Session>,
    pub messages: HashMap<(String, String), Vec<Message>>,
    /// When each prompt came, and whether another session sent it.
    pub prompts: HashMap<(String, String), Vec<(i64, bool)>>,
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
                "SELECT DISTINCT node_id, session_id FROM usage_messages WHERE copy = 0 AND time_ms >= ?1 AND time_ms < ?2 AND (?3 = '' OR node_id = ?3) AND (?4 = '' OR session_id = ?4)"
            };
        }
        let sessions: Vec<Session> =
            sqlx::query(concat!("SELECT * FROM sessions WHERE (node_id, id) IN (", in_scope!(), ")"))
                .bind(scope.since_ms)
                .bind(scope.until_ms)
                .bind(&scope.filter.node)
                .bind(&scope.filter.session)
                .fetch_all(&self.pool)
                .await?
                .iter()
                .map(|r| {
                    let mut s = crate::db::session_from(r);
                    s.node_id = r.get("node_id");
                    s
                })
                .filter(|s| scope.filter.matches(s))
                .collect();
        let mut rows = Rows { sessions, ..Default::default() };
        let kept: HashSet<(String, String)> = rows.sessions.iter().map(|s| (s.node_id.clone(), s.id.clone())).collect();
        let key = |r: &sqlx::sqlite::SqliteRow| (r.get::<String, _>("node_id"), r.get::<String, _>("session_id"));
        for r in sqlx::query(
            "SELECT node_id, session_id, time_ms, model, effort, agent <> '' AS sidechain, input, output, cache_read, cache_write, cache_write_1h, tool_uses, request_id
             FROM usage_messages WHERE copy = 0 AND time_ms >= ?1 AND time_ms < ?2 AND (?3 = '' OR node_id = ?3) AND (?4 = '' OR session_id = ?4) ORDER BY time_ms",
        )
        .bind(scope.since_ms)
        .bind(scope.until_ms)
        .bind(&scope.filter.node)
        .bind(&scope.filter.session)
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
                tokens: [n("input"), n("output"), n("cache_read"), n("cache_write"), n("cache_write_1h")],
                tool_uses: n("tool_uses"),
                request_id: r.get("request_id"),
            });
        }
        for r in sqlx::query(concat!(
            "SELECT node_id, session_id, time_ms, peer FROM session_prompts WHERE time_ms < ?2 AND (node_id, session_id) IN (",
            in_scope!(),
            ") ORDER BY time_ms"
        ))
        .bind(scope.since_ms)
        .bind(scope.until_ms)
        .bind(&scope.filter.node)
        .bind(&scope.filter.session)
        .fetch_all(&self.pool)
        .await?
        {
            rows.prompts.entry(key(&r)).or_default().push((r.get("time_ms"), r.get("peer")));
        }
        for r in sqlx::query(concat!(
            "SELECT node_id, session_id, account, from_ms FROM session_accounts WHERE (node_id, session_id) IN (",
            in_scope!(),
            ") ORDER BY from_ms, rowid"
        ))
        .bind(scope.since_ms)
        .bind(scope.until_ms)
        .bind(&scope.filter.node)
        .bind(&scope.filter.session)
        .fetch_all(&self.pool)
        .await?
        {
            rows.accounts.entry(key(&r)).or_default().push((r.get("account"), r.get("from_ms")));
        }
        // The account the relay saw serve each answer (item 22), for the answers in scope.
        for r in sqlx::query(
            "SELECT u.request_id, coalesce(u.account, a.account) AS account
             FROM usage_messages u LEFT JOIN answer_accounts a ON a.request_id = u.request_id
             WHERE coalesce(u.account, a.account) IS NOT NULL AND u.request_id <> '' AND u.time_ms >= ?1 AND u.time_ms < ?2 AND (?3 = '' OR u.node_id = ?3) AND (?4 = '' OR u.session_id = ?4)",
        )
        .bind(scope.since_ms)
        .bind(scope.until_ms)
        .bind(&scope.filter.node)
        .bind(&scope.filter.session)
        .fetch_all(&self.pool)
        .await?
        {
            rows.served.insert(r.get("request_id"), r.get("account"));
        }
        for r in sqlx::query("SELECT id, name FROM nodes").fetch_all(&self.pool).await? {
            rows.node_names.insert(r.get("id"), r.get("name"));
        }
        Ok(rows)
    }
}

impl Rows {
    /// The account the relay saw serve an answer, else the one its session was on at its time.
    fn account(&self, s: &Session, spans: &[(String, i64)], m: &Message) -> String {
        if let Some(name) = self.served.get(&m.request_id).filter(|_| !m.request_id.is_empty()) {
            return name.clone();
        }
        let t = m.time_ms;
        let name = spans.iter().rev().find(|(_, from)| *from <= t).or(spans.first()).map(|(n, _)| n.clone());
        let name = name.unwrap_or_else(|| s.account.clone());
        if name.is_empty() { OWN_LOGIN.into() } else { name }
    }

    /// The answers that an account served, each with its session.
    pub fn answers_of(&self, account: &str) -> Vec<(String, Message)> {
        let mut out = Vec::new();
        for s in &self.sessions {
            let k = (s.node_id.clone(), s.id.clone());
            let spans = self.accounts.get(&k).map(Vec::as_slice).unwrap_or(&[]);
            let its = self.messages.get(&k).into_iter().flatten().filter(|m| self.account(s, spans, m) == account);
            out.extend(its.map(|m| (s.id.clone(), m.clone())));
        }
        out
    }

    /// A session's turns, each prompt to the last answer before the next, with its first answer and whether another
    /// session began it; answers before the first prompt (a spawn's own) make a turn from the first of them.
    fn turns<'a>(&self, k: &(String, String), messages: &'a [Message]) -> Vec<(&'a Message, bool, Turn)> {
        let mut starts = self.prompts.get(k).cloned().unwrap_or_default();
        if messages.first().is_some_and(|m| starts.first().is_none_or(|p| m.time_ms < p.0)) {
            starts.insert(0, (messages[0].time_ms, false));
        }
        let turn = |(i, (start, peer)): (usize, &(i64, bool))| {
            let end = starts.get(i + 1).map_or(i64::MAX, |s| s.0);
            let inside: Vec<&Message> = messages.iter().filter(|m| m.time_ms >= *start && m.time_ms < end).collect();
            let turn = Turn {
                ms: inside.iter().map(|m| m.time_ms).max().unwrap_or(*start) - start,
                messages: inside.len() as u32,
                tool_uses: inside.iter().map(|m| m.tool_uses as u32).sum(),
                output: inside.iter().map(|m| m.tokens[1]).sum(),
            };
            Some((*inside.first()?, *peer, turn))
        };
        starts.iter().enumerate().filter_map(turn).collect()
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
        let account = |m: &Message| rows.account(s, spans, m);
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
        for (first, peer, turn) in rows.turns(&k, messages) {
            for g in [groups.entry(key_of(first)).or_default(), &mut total] {
                if peer {
                    g.peer_turns += 1;
                    g.peer_ms += turn.ms;
                } else {
                    g.turns.push(turn);
                }
            }
        }
        // Wall time, per session, to the group of its first answer.
        let wall = messages.last().map(|m| m.time_ms).unwrap_or(0) - messages.first().map(|m| m.time_ms).unwrap_or(0);
        for g in [groups.entry(key_of(&messages[0])).or_default(), &mut total] {
            g.wall_ms += wall;
        }
    }
    let mut out: Vec<Group> = groups.into_iter().map(|(key, acc)| acc.group(key)).collect();
    out.sort_by(|a, b| {
        let o = |g: &Group| g.tokens.as_ref().map(|t| t.output).unwrap_or(0);
        o(b).cmp(&o(a)).then(a.key.cmp(&b.key))
    });
    StatsResponse { groups: out, total: Some(total.group(String::new())) }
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
    tokens: Tokens,
    subagents: Tokens,
    tool_uses: u64,
    by_account: BTreeMap<String, (u64, Tokens)>,
    by_model: BTreeMap<String, (u64, Tokens)>,
    by_effort: BTreeMap<String, (u64, Tokens)>,
    turns: Vec<Turn>,
    /// Those another session's message began, and how long the agent worked on them.
    peer_turns: u32,
    peer_ms: i64,
    wall_ms: i64,
    first_ms: i64,
    last_ms: i64,
}

fn add(a: &mut Tokens, b: &Tokens) {
    a.iter_mut().zip(b).for_each(|(a, b)| *a += b);
}

fn counts(messages: u64, [input, output, cache_read, cache_write, cache_write_1h]: Tokens) -> Counts {
    Counts { messages, input, output, cache_read, cache_write, cache_write_1h }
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
        add(&mut self.tokens, &m.tokens);
        if m.sidechain {
            add(&mut self.subagents, &m.tokens);
        }
        self.tool_uses += m.tool_uses;
        for (map, k) in [
            (&mut self.by_account, account),
            (&mut self.by_model, m.model.as_str()),
            (&mut self.by_effort, m.effort.as_str()),
        ] {
            let e = map.entry(k.to_string()).or_default();
            e.0 += 1;
            add(&mut e.1, &m.tokens);
        }
        self.first_ms = if self.first_ms == 0 { m.time_ms } else { self.first_ms.min(m.time_ms) };
        self.last_ms = self.last_ms.max(m.time_ms);
    }

    fn group(self, key: String) -> Group {
        let splits = |map: BTreeMap<String, (u64, Tokens)>| -> Vec<Split> {
            let mut v: Vec<Split> =
                map.into_iter().map(|(key, (messages, t))| Split { key, tokens: Some(counts(messages, t)) }).collect();
            v.sort_by_key(|s| std::cmp::Reverse(s.tokens.as_ref().map(|t| t.output).unwrap_or(0)));
            v
        };
        let ms: Vec<i64> = self.turns.iter().map(|t| t.ms).collect();
        let turns = Turns {
            count: self.turns.len() as u32,
            of_peers: self.peer_turns,
            active_ms: ms.iter().sum::<i64>() + self.peer_ms,
            ms_p50: quantile(ms.clone(), 0.5),
            ms_p90: quantile(ms.clone(), 0.9),
            ms_max: ms.iter().copied().max().unwrap_or(0),
            messages_p90: quantile(self.turns.iter().map(|t| t.messages).collect(), 0.9),
            tool_uses_p90: quantile(self.turns.iter().map(|t| t.tool_uses).collect(), 0.9),
            output_p90: quantile(self.turns.iter().map(|t| t.output).collect(), 0.9),
        };
        Group {
            key,
            sessions: self.sessions.len() as u32,
            tokens: Some(counts(self.messages, self.tokens)),
            // How many of the messages were theirs is not counted.
            subagents: Some(counts(0, self.subagents)),
            by_account: splits(self.by_account),
            by_model: splits(self.by_model),
            by_effort: splits(self.by_effort),
            turns: Some(turns),
            wall_ms: self.wall_ms,
            tool_uses: self.tool_uses,
            first_ms: self.first_ms,
            last_ms: self.last_ms,
        }
    }
}

/// How many days [`uses`] goes back, and the last of them that it also adds up apart.
pub const DAYS: usize = 30;
const WEEK: usize = 7;
const DAY_MS: i64 = 86_400_000;

/// What was used, added up.
#[derive(Default)]
struct Sum {
    sessions: HashSet<usize>,
    turns: u32,
    active_ms: i64,
    tokens: Tokens,
    cost: f64,
}

/// What one account, person, machine or client used.
#[derive(Default, serde::Serialize)]
pub struct Use {
    week: Sum,
    month: Sum,
    /// Dollars at list prices, a day.
    days: Vec<f64>,
    /// By what it used and what used it, dollars in the week and in the month.
    by: BTreeMap<&'static str, BTreeMap<String, [f64; 2]>>,
}

impl serde::Serialize for Sum {
    fn serialize<S: serde::Serializer>(&self, to: S) -> Result<S::Ok, S::Error> {
        serde_json::json!({
            "sessions": self.sessions.len(), "turns": self.turns, "active_ms": self.active_ms,
            "input": self.tokens[0], "output": self.tokens[1], "cache_read": self.tokens[2],
            "cache_write": self.tokens[3], "cost": self.cost,
        })
        .serialize(to)
    }
}

/// What was used in the [`DAYS`] before `now_ms`, by each account, person, machine and client, and in all. `rows` begin
/// there; days are of 24 hours, ending now, so that nobody's midnight is in them. `person` says whose a session is.
pub fn uses(
    rows: &Rows,
    now_ms: i64,
    person: impl Fn(&Session) -> String,
) -> BTreeMap<&'static str, BTreeMap<String, Use>> {
    let since = now_ms - DAYS as i64 * DAY_MS;
    let mut out: BTreeMap<&'static str, BTreeMap<String, Use>> = BTreeMap::new();
    for (n, s) in rows.sessions.iter().enumerate() {
        let k = (s.node_id.clone(), s.id.clone());
        let Some(messages) = rows.messages.get(&k) else { continue };
        let spans = rows.accounts.get(&k).map(Vec::as_slice).unwrap_or(&[]);
        let person = person(s);
        let node = rows.node_names.get(&s.node_id).cloned().unwrap_or_else(|| s.node_id.clone());
        let project = s.labels.get("project").cloned().unwrap_or_default();
        let client = crate::who::counted(&s.launched_by);
        // Each of those that an answer is counted for, to be added to.
        let mut each = |account: &str, add: &mut dyn FnMut(&mut Use)| {
            let of =
                [("account", account), ("person", &person), ("node", &node), ("client", client), ("project", &project)];
            for (kind, key) in of {
                // Without a project is as much an answer as with one.
                if !key.is_empty() || kind == "project" {
                    let of = out.entry(kind).or_default();
                    if !of.contains_key(key) {
                        of.insert(key.to_string(), Use::default());
                    }
                    add(of.get_mut(key).expect("just put there"));
                }
            }
            add(out.entry("all").or_default().entry(String::new()).or_default());
        };
        let day = |m: &Message| ((m.time_ms - since) / DAY_MS).clamp(0, DAYS as i64 - 1) as usize;
        for m in messages {
            let (day, cost) = (day(m), prices::cost(&m.model, m.tokens, prices::long(m.tokens)));
            let account = rows.account(s, spans, m);
            each(&account, &mut |u: &mut Use| {
                let late = day >= DAYS - WEEK;
                for (sum, counts) in [(&mut u.month, true), (&mut u.week, late)] {
                    if counts {
                        sum.sessions.insert(n);
                        add(&mut sum.tokens, &m.tokens);
                        sum.cost += cost;
                    }
                }
                u.days.resize(DAYS, 0.0);
                u.days[day] += cost;
                for (by, key) in [
                    ("model", &*m.model),
                    ("account", &account),
                    ("person", &person),
                    ("node", &node),
                    ("project", &project),
                ] {
                    let of = u.by.entry(by).or_default();
                    if !of.contains_key(key) {
                        of.insert(key.to_string(), [0.0; 2]);
                    }
                    let of = of.get_mut(key).expect("just put there");
                    of[1] += cost;
                    of[0] += if late { cost } else { 0.0 };
                }
            });
        }
        for (first, peer, turn) in rows.turns(&k, messages) {
            each(&rows.account(s, spans, first), &mut |u: &mut Use| {
                for (sum, counts) in [(&mut u.month, true), (&mut u.week, day(first) >= DAYS - WEEK)] {
                    if counts {
                        sum.turns += u32::from(!peer);
                        sum.active_ms += turn.ms;
                    }
                }
            });
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::record::testing::put;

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
            "usage": {"input_tokens": 10, "output_tokens": out, "cache_read_input_tokens": 1000, "cache_creation_input_tokens": 100,
                      "cache_creation": {"ephemeral_5m_input_tokens": 60, "ephemeral_1h_input_tokens": 40}}}})
    }

    /// Whoever changes the table says so where it is read.
    #[test]
    fn the_page_says_of_when_the_prices_are() {
        assert!(include_str!("admin/page.html").contains(&format!("at list prices of {}", prices::READ)));
    }

    fn messages(t: Option<Counts>) -> u64 {
        t.unwrap().messages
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
            account: "work".into(),
            ..Default::default()
        };
        db.store_session(&node, &s).await.unwrap();
        // two answers in the session's time under work; the relay saw `personal` serve the second
        let with_request = |mut v: serde_json::Value, rid: &str| {
            v["requestId"] = rid.into();
            v
        };
        for (line_id, v) in [
            ("l1", with_request(assistant("m1", 10, "claude-opus-5-5", 100, 0, false), "req_a")),
            ("l2", with_request(assistant("m2", 20, "claude-opus-5-5", 50, 0, false), "req_b")),
        ] {
            put(&db, &node, "s1", line_id, v).await;
        }
        db.record_answer_account("req_b", &node, "", "personal", 0).await.unwrap();
        let filter = Filter { session: "s1".into(), ..Default::default() };
        let scope = Scope { until_ms: i64::MAX, filter, ..Default::default() };
        let r = compute(&db.stats_rows(&scope).await.unwrap(), &GroupBy::Account);
        let by: Vec<(&str, u64)> = r.groups.iter().map(|g| (g.key.as_str(), messages(g.tokens))).collect();
        assert_eq!(by, [("work", 1), ("personal", 1)], "req_a by the switch times, req_b as the relay saw");
    }

    #[tokio::test]
    async fn usage_and_turns_are_counted_once_per_message_by_project_and_account() {
        let dir = tempfile::tempdir().unwrap();
        let db = Db::open(&dir.path().join("hub.db")).await.unwrap();
        let (node, _) = db.register_node("mac", "0.1.0", 1).await.unwrap();
        let s = |id: &str, project: &str, token: &str| Session {
            id: id.into(),
            harness: "h".into(),
            cwd: format!("/w/{project}"),
            started_ms: 1_800_000_000_000,
            account: token.into(),
            labels: [("project".to_string(), project.to_string())].into(),
            ..Default::default()
        };
        for (id, project, token) in [("a1", "app", "work"), ("a2", "app", ""), ("w1", "web", "work")] {
            let s = s(id, project, token);
            db.store_session(&node, &s).await.unwrap();
            db.set_labels(&[id], &s.labels, &[], &Default::default(), true).await.unwrap();
        }
        let lines = [
            // a1: a turn of 60 s with one message over two lines and a subagent's answer
            ("a1", "p1", prompt(0, "fix it")),
            ("a1", "l1", assistant("m1", 10, "claude-opus-5-5", 100, 1, false)),
            ("a1", "l2", assistant("m1", 11, "claude-opus-5-5", 120, 2, false)),
            (
                "a1",
                "r1",
                serde_json::json!({"type": "user", "timestamp": at(20), "message": {"role": "user", "content": [{"type": "tool_result"}]}}),
            ),
            (
                "a1",
                "meta",
                serde_json::json!({"type": "user", "isMeta": true, "timestamp": at(21), "message": {"content": "skill"}}),
            ),
            ("a1", "l3", assistant("m2", 40, "claude-haiku-5-5", 50, 0, true)),
            ("a1", "l4", assistant("m3", 60, "claude-opus-5-5", 30, 0, false)),
            // a1: a second turn of 10 s
            ("a1", "p2", prompt(1000, "and test it")),
            ("a1", "l5", assistant("m4", 1010, "claude-opus-5-5", 40, 3, false)),
            // a2: its own login
            ("a2", "p3", prompt(0, "hello")),
            ("a2", "l6", assistant("m5", 5, "claude-sonnet-5-5", 10, 0, false)),
            // a synthetic notice is not an answer
            (
                "a2",
                "l7",
                serde_json::json!({"type": "assistant", "timestamp": at(6), "message": {"id": "s1", "model": "<synthetic>", "usage": {"output_tokens": 0}}}),
            ),
            ("w1", "p4", prompt(0, "style it")),
            ("w1", "l8", assistant("m6", 30, "claude-opus-5-5", 500, 0, false)),
        ];
        for (session, id, line) in lines {
            put(&db, &node, session, id, line).await;
        }
        // a1 moved to personal before its second turn
        db.set_session_account(&node, "a1", "personal").await.unwrap();
        sqlx::query("UPDATE session_accounts SET from_ms = ?1 WHERE session_id = 'a1' AND account = 'personal'")
            .bind(1_800_000_000_000i64 + 500_000)
            .execute(&db.pool)
            .await
            .unwrap();

        let scope = Scope { until_ms: i64::MAX, ..Default::default() };
        let r = compute(&db.stats_rows(&scope).await.unwrap(), &GroupBy::parse("").unwrap());
        assert_eq!(r.groups.iter().map(|g| g.key.as_str()).collect::<Vec<_>>(), ["web", "app"]);
        let app = &r.groups[1];
        assert_eq!((app.sessions, messages(app.tokens)), (2, 5));
        let t = app.tokens.unwrap();
        assert_eq!(
            (t.input, t.output, t.cache_read, t.cache_write, t.cache_write_1h),
            (50, 120 + 50 + 30 + 40 + 10, 5000, 500, 200)
        );
        assert_eq!(app.subagents.unwrap().output, 50);
        assert_eq!(app.tool_uses, 6, "both lines' tool calls, once each");
        // three turns: 60 s, 10 s, 5 s
        let t = app.turns.unwrap();
        assert_eq!((t.count, t.active_ms, t.ms_max, t.ms_p50), (3, 75_000, 60_000, 10_000));
        let acct: Vec<(&str, u64)> = app.by_account.iter().map(|s| (s.key.as_str(), messages(s.tokens))).collect();
        assert_eq!(acct, [("work", 3), ("personal", 1), ("own login", 1)]);
        assert_eq!(app.by_model[0].key, "claude-opus-5-5");
        assert_eq!(r.total.as_ref().unwrap().sessions, 3);

        // By account; only web; a period.
        let r = compute(&db.stats_rows(&scope).await.unwrap(), &GroupBy::Account);
        assert_eq!(
            r.groups.iter().map(|g| (g.key.as_str(), messages(g.tokens))).collect::<Vec<_>>(),
            [("work", 4), ("personal", 1), ("own login", 1)]
        );
        let of_web = Filter { labels: [("project".to_string(), "web".to_string())].into(), ..Default::default() };
        let web = Scope { filter: of_web, ..scope.clone() };
        assert_eq!(compute(&db.stats_rows(&web).await.unwrap(), &GroupBy::Node).groups[0].key, "mac");
        // One session, by account (item 21): a1 moved from work to personal midway.
        let of_one = Filter { node: node.clone(), session: "a1".into(), ..Default::default() };
        let one = Scope { filter: of_one, ..scope.clone() };
        let r = compute(&db.stats_rows(&one).await.unwrap(), &GroupBy::Account);
        assert_eq!(r.total.as_ref().unwrap().sessions, 1);
        assert_eq!(
            r.groups.iter().map(|g| (g.key.as_str(), messages(g.tokens))).collect::<Vec<_>>(),
            [("work", 3), ("personal", 1)]
        );
        let late = Scope { since_ms: 1_800_000_000_000 + 500_000, ..scope };
        let r = compute(&db.stats_rows(&late).await.unwrap(), &GroupBy::parse("").unwrap());
        assert_eq!((r.groups.len(), messages(r.groups[0].tokens), r.groups[0].turns.unwrap().count), (1, 1, 1));
        assert!(GroupBy::parse("label:").is_none() && GroupBy::parse("colour").is_none());

        // A fork's copy of a1's first answer, under another session, adds nothing here and counts in that
        // session's own total; a compaction's summary is no prompt, and another session's is told apart.
        db.store_session(&node, &s("f1", "app", "work")).await.unwrap();
        put(&db, &node, "f1", "l1", assistant("m1", 10, "claude-opus-5-5", 100, 1, false)).await;
        let mut summary = prompt(2000, "This session is being continued");
        summary["isCompactSummary"] = true.into();
        put(&db, &node, "a1", "sum", summary).await;
        put(&db, &node, "a1", "peer", prompt(3000, "Another Claude session sent a message:\nand lint")).await;
        put(&db, &node, "a1", "l9", assistant("m7", 3004, "claude-opus-5-5", 1, 0, false)).await;
        let r =
            compute(&db.stats_rows(&Scope { until_ms: i64::MAX, ..Default::default() }).await.unwrap(), &GroupBy::Node);
        let all = r.total.unwrap();
        let turns = all.turns.unwrap();
        assert_eq!((all.sessions, messages(all.tokens), turns.count, turns.of_peers), (3, 7, 4, 1));
        assert_eq!(turns.active_ms, 75_000 + 30_000 + 4_000);

        // The page's numbers are of the same answers and turns: in all, by account and by whose a session is, with a week
        // apart from the month and each day at its place.
        let rows = db.stats_rows(&Scope { until_ms: i64::MAX, ..Default::default() }).await.unwrap();
        let day = 86_400_000;
        let last = 1_800_000_000_000 + 3_004_000;
        let whose = |s: &Session| if s.id == "w1" { "ana" } else { "maya" }.to_string();
        let used = uses(&rows, last + 1, whose);
        let (whole, sum) = (&used["all"][""], all.tokens.unwrap());
        assert_eq!(whole.month.tokens, [sum.input, sum.output, sum.cache_read, sum.cache_write, 40 * 7]);
        assert_eq!((whole.month.sessions.len(), whole.month.turns, whole.month.active_ms), (3, 4, turns.active_ms));
        assert_eq!((whole.days.len(), whole.days[..29].iter().sum::<f64>()), (30, 0.0));
        assert!((whole.days[29] - whole.month.cost).abs() < 1e-9 && whole.month.cost > 0.0);
        assert_eq!(used["person"].keys().collect::<Vec<_>>(), ["ana", "maya"]);
        assert_eq!(used["account"].keys().collect::<Vec<_>>(), ["own login", "personal", "work"]);
        let parts: f64 = used["account"].values().map(|u| u.month.cost).sum();
        assert!((parts - whole.month.cost).abs() < 1e-9);
        assert_eq!(used["person"]["ana"].by["project"].keys().collect::<Vec<_>>(), ["web"]);
        // Ten days later it is still of the month, and of the week no more.
        let used = uses(&rows, last + 10 * day, whose);
        assert_eq!((used["all"][""].week.turns, used["all"][""].month.turns), (0, 4));
        assert!(used["all"][""].days[20] > 0.0 || used["all"][""].days[19] > 0.0);

        let (_, _, usage) =
            db.history(i64::MAX, 9, &Default::default()).await.unwrap().into_iter().find(|h| h.0.id == "f1").unwrap();
        assert_eq!((usage[0].model.as_str(), usage[0].output), ("claude-opus-5-5", 100));
    }
}
