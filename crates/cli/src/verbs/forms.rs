//! The JSON that the verbs and `saarthi mcp` print. Its keys are written down in the guide (`reference/json.md`), and the test
//! below reads them there. Every key is there each time, `null` where there is nothing to say; a key may be added, and none is
//! renamed, given another type or taken away.

use std::collections::BTreeMap;

use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use prost::Message;
use saarthi_client::facts::{self, Reason};
use saarthi_client::{Failure, Turn, v2};
use serde::{Deserialize, Serialize};

macro_rules! forms {
    ($($(#[$doc:meta])* $Name:ident { $($(#[$of:meta])* $key:ident: $T:ty,)* })*) => {
        $($(#[$doc])*
        #[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
        #[serde(deny_unknown_fields)]
        pub struct $Name { $($(#[$of])* pub $key: $T,)* })*
    };
}

type Said = Option<String>;

/// As it is printed. JSON itself leaves the controls from U+007F on as they are, and a terminal obeys some of them.
pub fn json(form: &impl Serialize) -> String {
    let text = serde_json::to_string(form).expect("it has text for keys");
    if !text.contains(|c| matches!(c, '\u{7f}'..='\u{9f}')) {
        return text;
    }
    // They stand in strings alone.
    let each = |c| match c {
        '\u{7f}'..='\u{9f}' => format!("\\u{:04x}", c as u32),
        c => String::from(c),
    };
    text.chars().map(each).collect()
}

/// The mode by the one word that a start takes too: a session that runs calls `manual` `default`.
pub fn mode(of: &str) -> String {
    if of == "default" { "manual".into() } else { of.into() }
}

forms! {
    Started { session: String, note: Said, memory_added: Vec<String>, memory_kept: Vec<String>, cursor: Said, }
    Sent { session: String, queued: Said, note: Said, cursor: Said, }
    TurnEnd { session: String, turn: Said, end: Said, reply: Said, error: Said, agents: u32, cursor: Said, }
    Asked { session: String, request: Request, cursor: Said, }
    Request {
        id: String, session: String, kind: Said, tool: Said, input: Said, arguments: serde_json::Value, diff: Said,
        questions: Vec<Question>, sandbox_off: Option<bool>, asked_by: Said, person: Said, created_ms: Option<i64>, can_resolve: bool,
    }
    Question { text: String, header: Said, multi: bool, options: Vec<Choice>, }
    Choice { label: String, description: Said, }
    Session {
        id: String, node: String, node_id: String, harness: Said, harness_session: Said, cwd: String, branch: Said,
        remote: Said, origin: Said, state: Said, started_ms: Option<i64>, ended_ms: Option<i64>, title: Said,
        first_prompt: Said, last_reply: Said, last_turn: Option<LastTurn>, account: Said, model: Said, effort: Said,
        mode: Said, profile: Said, bounds: Option<Bounds>, launched_by: Said, person: Said, parent: Said,
        labels: BTreeMap<String, String>, labels_by: BTreeMap<String, SetBy>, tasks: Vec<Task>, agents: Vec<Agent>, waits: Option<Waits>, suggestion: Said,
        unfollowed: Option<Unfollowed>, unanswered: Option<Unanswered>,
        can: Vec<String>,
    }
    /// Who set a label: a rule by its id, where it is one that this client may see, or a client.
    SetBy { set: Said, by: Said, }
    LastTurn { end: Said, error: Said, ended_ms: Option<i64>, }
    Bounds { system_prompt: Said, allowed_tools: Vec<String>, forbidden_tools: Vec<String>, }
    /// It goes by its person's settings alone, as nobody trusts the folder.
    Unfollowed { folder: String, changed: bool, lacks: Vec<String>, }
    /// Its model does not answer.
    Unanswered { since_ms: Option<i64>, why: Said, }
    /// It waits for its turn at a quota.
    Waits { quota: String, account: String, since_ms: Option<i64>, }
    Task {
        id: String, kind: Said, state: Said, description: Said, command: Said, started_ms: Option<i64>,
        ended_ms: Option<i64>, exit_code: Option<i32>, wrote_ms: Option<i64>, last_line: Said, first_error: Said,
    }
    Agent { id: String, name: Said, kind: Said, model: Said, parent: Said, state: Said, error: Said, started_ms: Option<i64>, }
    About { session: Session, pid: Option<u32>, transcript: Said, held: Option<Held>, forked_from: Option<Parent>, }
    Held { events: u64, bytes: u64, lines: u64, first_ms: Option<i64>, last_ms: Option<i64>, }
    Parent { session: String, node_id: Said, }
    Item {
        id: String, time_ms: Option<i64>, role: Said, text: Said, tool: Option<Tool>, agent: Said, from: Said, joined: bool,
        cursor: Said,
    }
    Tool {
        kind: Said, name: String, input: Said, detail: Said, questions: Vec<Question>, diff: Said, status: Said,
        output: Said,
    }
    Output { task: String, output: String, truncated: bool, }
    Done { done: bool, note: Said, }
    Labelled { session: String, labels: BTreeMap<String, String>, labels_by: BTreeMap<String, SetBy>, }
    Draft { session: String, text: String, updated_ms: Option<i64>, by: Said, }
    Answers { request: Said, answers: BTreeMap<String, Vec<String>>, }
    Node {
        id: String, name: String, version: Said, connected: bool, over: bool, last_seen_ms: Option<i64>, spawn_roots: Vec<String>,
        profiles: Vec<Profile>, harnesses: Vec<Harness>, services: Vec<String>, account: Said, tailnet: Said, app: Said,
        can: Vec<String>,
    }
    Profile { name: String, description: Said, sandboxed: bool, network: Said, nix: bool, audit: bool, }
    Harness { name: String, modes: Vec<String>, }
    Sample { time_ms: i64, metrics: BTreeMap<String, f64>, }
    Shell { id: String, started_ms: Option<i64>, clients: u32, title: Said, }
    Folder {
        folder: String, trust: Said, by: Said, trusted_ms: Option<i64>, runs: Vec<Runs>, lacks: Vec<String>,
        programs: Vec<Program>, seen: Said,
    }
    Runs { kind: Said, name: Said, what: Said, file: String, changed: bool, programs: Vec<String>, }
    Program { path: String, text: Said, lines: u32, bytes: u64, unread: Said, changed: bool, }
    Closed { id: String, reason: Said, by: Said, decision: Said, }
    Whoami { launcher: Said, person: Said, node_id: Said, tailnet: Said, hub: Said, revision: u32, saarthi: String, way: String, hub_away: bool, hub_refuses: bool, }
    Account {
        name: String, provider: Said, kind: Said, person: Said, expires_ms: Option<i64>, default_model: Said,
        windows: Vec<Window>, windows_ms: Option<i64>, shared_with: Vec<String>,
    }
    Window { name: String, used_percent: Option<f64>, resets_ms: Option<i64>, }
    Model { id: String, name: Said, line: Said, efforts: Vec<String>, context: Option<u64>, created_ms: Option<i64>, }
    Quota {
        id: String, account: String, label: Said, value: Said, client: Said, person: Said, period: Said, most: f64, used: f64, yours: f64,
        zone: Said, only_warns: bool, until_ms: Option<i64>, set_by: Said, set_ms: Option<i64>, words: Said,
    }
    Value { value: String, sessions: u32, last_ms: Option<i64>, }
    Rule {
        id: String, dir: Said, remote: Said, node_id: Said, labels: BTreeMap<String, String>, person: Said,
        everyone: bool, set_by: Said, set_ms: Option<i64>,
    }
    Filed { rule: String, gain: Option<u32>, lose: u32, dry_run: bool, }
    Group {
        key: Said, total: bool, sessions: u32, tokens: Tokens, by_account: Vec<Split>, by_model: Vec<Split>, turns: u32,
        active_ms: i64, turn_ms_p50: i64, turn_ms_p90: i64,
    }
    Tokens { input: u64, output: u64, cache_read: u64, cache_write: u64, }
    Split { key: Said, tokens: Tokens, }
    /// What the tools of `saarthi mcp` give beside those above.
    AtWork { session: String, at_work: bool, cursor: Said, }
    Items { items: Vec<Item>, }
    Sessions { sessions: Vec<Session>, more: bool, }
    Nodes { nodes: Vec<Node>, }
    Requests { requests: Vec<Request>, }
    Failed { error: Why, }
    Why {
        kind: String, message: String, action: Said, resource: Said, what: Said, state: Said, node: Said,
        request_id: Said, until_ms: Option<i64>, session: Said, cursor: Said,
    }
}

/// What changed: the one key says what.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[allow(clippy::large_enum_variant)] // each is printed at once
pub enum Change {
    Node(Node),
    /// Out of this client's sight, by its id.
    NodeLeft(String),
    Session(Session),
    Left(String),
    Request(Request),
    Closed(Closed),
    Draft(Draft),
    /// All that there is has been told.
    Ready(bool),
    /// The hub is not heard, and why.
    Away(String),
}

pub fn some(s: &str) -> Said {
    (!s.is_empty()).then(|| s.to_string())
}

fn when(ms: i64) -> Option<i64> {
    (ms > 0).then_some(ms)
}

/// `STATE_IDLE` as `idle`; none for what says nothing.
fn word(name: &str, of: &str) -> Said {
    Some(name.strip_prefix(of).unwrap_or(name).to_ascii_lowercase()).filter(|w| w != "unspecified")
}

/// A place in a session, to hand back unread.
pub fn cursor(at: Option<&v2::Cursor>) -> Said {
    at.map(|c| format!("c{}", URL_SAFE_NO_PAD.encode(c.encode_to_vec())))
}

pub fn place(cursor: &str) -> Result<v2::Cursor, Failure> {
    let bytes = cursor.strip_prefix('c').and_then(|c| URL_SAFE_NO_PAD.decode(c).ok());
    bytes
        .and_then(|b| v2::Cursor::decode(&*b).ok())
        .ok_or_else(|| Failure::Invalid { message: format!("{cursor:?} is no cursor: give one that --json printed") })
}

pub fn turn(session: &saarthi_client::Session, t: Turn) -> TurnEnd {
    TurnEnd {
        session: session.id().into(),
        turn: some(&t.id),
        end: word(t.end.as_str_name(), "REASON_"),
        // An empty reply is one all the same.
        reply: (t.end == Reason::Done).then_some(t.reply),
        error: some(&t.error),
        agents: t.agents,
        cursor: cursor(session.place()),
    }
}

pub fn started(s: &saarthi_client::Session) -> Started {
    Started {
        session: s.id().into(),
        note: some(s.note()),
        memory_added: s.made().memory_added.clone(),
        memory_kept: s.made().memory_kept.clone(),
        cursor: cursor(s.place()),
    }
}

pub fn done(note: &str) -> Done {
    Done { done: true, note: some(note) }
}

fn question(q: facts::Question) -> Question {
    let option = |o: facts::Option| Choice { label: o.label, description: some(&o.description) };
    Question {
        text: q.text,
        header: some(&q.header),
        multi: q.multi,
        options: q.options.into_iter().map(option).collect(),
    }
}

impl From<v2::OpenRequest> for Request {
    fn from(r: v2::OpenRequest) -> Self {
        let kind = word(r.kind().as_str_name(), "REQUEST_KIND_");
        let tool = r.tool.unwrap_or_default();
        Self {
            id: r.id,
            session: r.session,
            kind,
            // A hub of 0.30 has the short one alone.
            tool: some(&r.tool_name).or_else(|| some(&tool.name)),
            input: some(&tool.input),
            arguments: serde_json::from_str(&r.input_json).unwrap_or_default(),
            diff: tool.diff,
            questions: tool.questions.into_iter().map(question).collect(),
            sandbox_off: r.call.map(|c| c.sandbox_off),
            asked_by: some(&r.asked_by),
            person: some(&r.person),
            created_ms: when(r.created_ms),
            can_resolve: r.can_resolve,
        }
    }
}

impl Request {
    /// All that a person decides by: the command or the file, whole, and under it each other argument by its name.
    pub fn whole(&self) -> String {
        let text = |v: &serde_json::Value| v.as_str().map_or_else(|| v.to_string(), str::to_string);
        let Some(all) = self.arguments.as_object().filter(|a| !a.is_empty()) else {
            return self.input.clone().unwrap_or_default();
        };
        let first =
            ["command", "file_path", "url", "pattern"].into_iter().find(|k| all.get(*k).is_some_and(|v| v.is_string()));
        let rest = all.iter().filter(|(k, _)| Some(k.as_str()) != first).map(|(k, v)| format!("{k}: {}", text(v)));
        first.map(|k| text(&all[k])).into_iter().chain(rest).collect::<Vec<_>>().join("\n")
    }
}

type Labels = (BTreeMap<String, String>, BTreeMap<String, SetBy>);

fn labels(all: impl IntoIterator<Item = (String, v2::Label)>) -> Labels {
    let by = |l: &v2::Label| SetBy { set: word(l.set().as_str_name(), "SETTER_"), by: some(&l.by) };
    all.into_iter().map(|(k, l)| ((k.clone(), l.value.clone()), (k, by(&l)))).unzip()
}

impl From<v2::Task> for Task {
    fn from(t: v2::Task) -> Self {
        Self {
            state: word(t.state().as_str_name(), "TASK_STATE_"),
            id: t.id,
            kind: some(&t.kind),
            description: some(&t.description),
            command: some(&t.command),
            started_ms: when(t.started_ms),
            ended_ms: when(t.ended_ms),
            exit_code: t.exit_code,
            wrote_ms: when(t.wrote_ms),
            last_line: some(&t.last_line),
            first_error: some(&t.first_error),
        }
    }
}

impl From<facts::Agent> for Agent {
    fn from(a: facts::Agent) -> Self {
        Self {
            state: word(a.state().as_str_name(), "AGENT_STATE_"),
            id: a.id,
            name: some(&a.name),
            kind: some(&a.r#type),
            model: some(&a.model),
            parent: some(&a.parent),
            error: some(&a.error),
            started_ms: when(a.started_ms),
        }
    }
}

/// `node` is its name, or its id for one that this client may not see.
pub fn session(mut s: v2::Session, node: Option<&str>) -> Session {
    let last_turn = s.last_turn.as_ref().map(|t| LastTurn {
        end: word(t.reason().as_str_name(), "REASON_"),
        error: some(&t.error),
        ended_ms: when(t.ended_ms),
    });
    let (labels, labels_by) = labels(std::mem::take(&mut s.labels));
    Session {
        node: node.unwrap_or(&s.node).to_string(),
        origin: word(s.origin().as_str_name(), "ORIGIN_"),
        state: word(s.state().as_str_name(), "STATE_"),
        can: s.can().filter_map(|a| word(a.as_str_name(), "ACT_")).collect(),
        last_turn,
        id: s.id,
        node_id: s.node,
        harness: some(&s.harness),
        harness_session: some(&s.harness_session),
        cwd: s.cwd,
        branch: some(&s.branch),
        remote: some(&s.remote),
        started_ms: when(s.started_ms),
        ended_ms: when(s.ended_ms),
        title: some(&s.title),
        first_prompt: some(&s.first_prompt),
        last_reply: some(&s.last_reply),
        account: some(&s.account),
        model: some(&s.model),
        effort: some(&s.effort),
        mode: some(&mode(&s.mode)),
        profile: some(&s.profile),
        bounds: s.bounds.map(|b| Bounds {
            system_prompt: some(&b.system_prompt),
            allowed_tools: b.allowed_tools,
            forbidden_tools: b.disallowed_tools,
        }),
        launched_by: some(&s.launched_by),
        person: some(&s.person),
        parent: some(&s.parent),
        labels,
        labels_by,
        tasks: s.tasks.into_iter().map(Into::into).collect(),
        agents: s.agents.into_iter().map(Into::into).collect(),
        waits: s.waits.map(|w| Waits { quota: w.quota, account: w.account, since_ms: when(w.since_ms) }),
        suggestion: some(&s.suggestion),
        unfollowed: s.unfollowed.map(|u| Unfollowed { folder: u.folder, changed: u.changed, lacks: u.lacks }),
        unanswered: s.unanswered.map(|u| Unanswered { since_ms: when(u.since_ms), why: some(&u.why) }),
    }
}

pub fn about(r: v2::GetResponse, node: Option<&str>) -> About {
    About {
        session: session(r.session.unwrap_or_default(), node),
        pid: (r.pid > 0).then_some(r.pid),
        transcript: some(&r.transcript),
        held: r.held.map(|h| Held {
            events: h.events,
            bytes: h.bytes,
            lines: h.lines,
            first_ms: when(h.first_ms),
            last_ms: when(h.last_ms),
        }),
        forked_from: r.lineage.map(|l| Parent { session: l.parent, node_id: some(&l.node) }),
    }
}

/// One item of an event that came at `time_ms`, after which `at` stands.
pub fn item(i: facts::Item, time_ms: i64, at: &v2::Cursor) -> Item {
    let role = word(i.role().as_str_name(), "ROLE_");
    let from = i.message.as_ref().and_then(|m| word(m.from().as_str_name(), "FROM_"));
    Item {
        role,
        from,
        id: i.id,
        time_ms: when(time_ms),
        text: some(&i.text),
        tool: i.tool.map(|t| Tool {
            kind: word(t.kind().as_str_name(), "TOOL_KIND_"),
            status: word(t.status().as_str_name(), "TOOL_STATUS_"),
            name: t.name,
            input: some(&t.input),
            detail: t.detail,
            questions: t.questions.into_iter().map(question).collect(),
            diff: t.diff,
            output: t.output,
        }),
        agent: some(&i.parent).or_else(|| i.message.and_then(|m| some(&m.agent))),
        joined: i.joined,
        cursor: cursor(Some(at)),
    }
}

impl From<v2::Draft> for Draft {
    fn from(d: v2::Draft) -> Self {
        Self { session: d.session, text: d.text, updated_ms: when(d.updated_ms), by: some(&d.by) }
    }
}

impl From<v2::Node> for Node {
    fn from(n: v2::Node) -> Self {
        Self {
            can: n.can().filter_map(|a| word(a.as_str_name(), "NODE_ACT_")).collect(),
            id: n.id,
            name: n.name,
            version: some(&n.version),
            connected: n.connected,
            over: n.over,
            last_seen_ms: when(n.last_seen_ms),
            spawn_roots: n.spawn_roots,
            profiles: n
                .profiles
                .into_iter()
                .map(|p| Profile {
                    name: p.name,
                    description: some(&p.description),
                    sandboxed: p.sandboxed,
                    network: some(&p.network),
                    nix: p.nix,
                    audit: p.audit,
                })
                .collect(),
            harnesses: n.harnesses.into_iter().map(|h| Harness { name: h.name, modes: h.modes }).collect(),
            services: n.services,
            account: some(&n.account),
            tailnet: some(&n.tailnet),
            app: some(&n.app),
        }
    }
}

pub fn labelled(l: v2::set_labels_response::Labelled) -> Labelled {
    let (labels, labels_by) = labels(l.labels);
    Labelled { session: l.session, labels, labels_by }
}

impl From<facts::RequestClosed> for Closed {
    fn from(c: facts::RequestClosed) -> Self {
        let reason = word(c.reason().as_str_name(), "CLOSE_REASON_");
        Self { id: c.id, reason, by: some(&c.by), decision: some(&c.decision) }
    }
}

impl From<v2::Account> for Account {
    fn from(a: v2::Account) -> Self {
        let window = |w: facts::Window| Window {
            name: w.name,
            used_percent: w.used_pct,
            resets_ms: w.resets_s.map(|s| s * 1000),
        };
        Self {
            kind: word(a.kind().as_str_name(), "KIND_"),
            name: a.name,
            provider: some(&a.provider),
            person: some(&a.person),
            expires_ms: when(a.expires_ms),
            default_model: some(&a.default_model),
            windows: a.windows.unwrap_or_default().windows.into_iter().map(window).collect(),
            windows_ms: when(a.windows_ms),
            shared_with: a.shared_with,
        }
    }
}

impl From<v2::Model> for Model {
    fn from(m: v2::Model) -> Self {
        Self {
            id: m.id,
            name: some(&m.name),
            line: some(&m.line),
            efforts: m.efforts,
            context: Some(m.context).filter(|n| *n > 0),
            created_ms: when(m.created_ms),
        }
    }
}

impl From<v2::Quota> for Quota {
    fn from(q: v2::Quota) -> Self {
        use v2::quota::Whom;
        let period = word(q.period().as_str_name(), "PERIOD_");
        let (label, value, client, person) = match q.whom {
            Some(Whom::Label(l)) => (Some(l.key), l.value, None, None),
            Some(Whom::Client(c)) => (None, None, Some(c), None),
            Some(Whom::Person(p)) => (None, None, None, Some(p)),
            None => (None, None, None, None),
        };
        Self {
            id: q.id,
            account: q.account,
            label,
            value,
            client,
            person,
            period,
            most: q.most,
            used: q.used,
            yours: q.yours,
            zone: some(&q.zone),
            only_warns: q.only_warns,
            until_ms: when(q.until_ms),
            set_by: some(&q.set_by),
            set_ms: when(q.set_ms),
            words: some(&q.words),
        }
    }
}

impl From<v2::values_response::Value> for Value {
    fn from(v: v2::values_response::Value) -> Self {
        Self { value: v.value, sessions: v.sessions, last_ms: when(v.last_ms) }
    }
}

impl From<v2::Rule> for Rule {
    fn from(r: v2::Rule) -> Self {
        Self {
            id: r.id,
            dir: some(&r.cwd),
            remote: some(&r.remote),
            node_id: some(&r.node),
            labels: r.labels.into_iter().collect(),
            person: some(&r.person),
            everyone: r.everyone,
            set_by: some(&r.set_by),
            set_ms: when(r.set_ms),
        }
    }
}

impl From<v2::Shell> for Shell {
    fn from(s: v2::Shell) -> Self {
        Self { id: s.id, started_ms: when(s.started_ms), clients: s.clients, title: some(&s.title) }
    }
}

impl From<v2::Folder> for Folder {
    fn from(f: v2::Folder) -> Self {
        let runs = |r: v2::Runs| Runs {
            kind: word(r.kind().as_str_name(), "RUNS_KIND_"),
            name: some(&r.name),
            what: some(&r.what),
            file: r.file,
            changed: r.new,
            programs: r.programs,
        };
        let program = |p: v2::Program| Program {
            unread: word(p.unread().as_str_name(), "UNREAD_"),
            path: p.path,
            text: some(&p.text),
            lines: p.lines,
            bytes: p.bytes,
            changed: p.changed,
        };
        Self {
            trust: word(f.trust().as_str_name(), "FOLDER_TRUST_"),
            folder: f.folder,
            by: some(&f.by),
            trusted_ms: when(f.at_ms),
            runs: f.runs.into_iter().map(runs).collect(),
            lacks: f.lacks,
            programs: f.programs.into_iter().map(program).collect(),
            seen: some(&f.seen),
        }
    }
}

pub fn group(g: v2::Group, total: bool) -> Group {
    let tokens = |t: Option<v2::Tokens>| {
        let t = t.unwrap_or_default();
        Tokens { input: t.input, output: t.output, cache_read: t.cache_read, cache_write: t.cache_write }
    };
    let split =
        |all: Vec<v2::Split>| all.into_iter().map(|s| Split { key: some(&s.key), tokens: tokens(s.tokens) }).collect();
    let turns = g.turns.unwrap_or_default();
    Group {
        key: some(&g.key),
        total,
        sessions: g.sessions,
        tokens: tokens(g.tokens),
        by_account: split(g.by_account),
        by_model: split(g.by_model),
        turns: turns.count,
        active_ms: turns.active_ms,
        turn_ms_p50: turns.ms_p50,
        turn_ms_p90: turns.ms_p90,
    }
}

impl From<&Failure> for Why {
    fn from(f: &Failure) -> Self {
        let mut why = Self { message: f.to_string(), ..Default::default() };
        why.kind = match f {
            Failure::Refused { action, resource, .. } => {
                (why.action, why.resource) = (some(action), some(resource));
                "refused"
            }
            Failure::Unsupported { what, .. } => {
                why.what = some(what);
                "unsupported"
            }
            Failure::WrongState { is, .. } => {
                why.state = word(is.as_str_name(), "STATE_");
                "wrong_state"
            }
            Failure::Closed { .. } => "closed",
            Failure::Away { node, .. } => {
                why.node = some(node);
                "away"
            }
            Failure::Unreached { .. } => "unreached",
            Failure::Unsure { request_id, .. } => {
                why.request_id.clone_from(request_id);
                "unsure"
            }
            Failure::Unauthenticated { .. } => "unauthenticated",
            Failure::NotFound { .. } => "not_found",
            Failure::Spent { until_ms, .. } => {
                why.until_ms = when(*until_ms);
                "spent"
            }
            Failure::Invalid { .. } => "invalid",
            Failure::Outdated { .. } => "outdated",
            _ => "other",
        }
        .into();
        why
    }
}

#[cfg(test)]
mod tests {
    use serde_json::Value as Json;

    use super::*;

    const GUIDE: &str = include_str!("../../../../docs/guide/src/reference/json.md");

    /// What is read as `T` and written again.
    fn again<T: serde::de::DeserializeOwned + Serialize>(v: &Json) -> Result<Json, serde_json::Error> {
        Ok(serde_json::to_value(serde_json::from_value::<T>(v.clone())?).unwrap())
    }

    /// The guide has an example of each form with every key that it has, and none that it has not.
    #[test]
    fn the_guide_has_every_key_of_every_form() {
        let mut seen = Vec::new();
        for block in GUIDE.split("\n**").skip(1) {
            let (name, rest) = block.split_once("**").unwrap();
            let Some((_, rest)) = rest.split_once("```json\n") else { continue };
            let text = rest.split_once("```").unwrap().0;
            let v: Json = serde_json::from_str(text).unwrap_or_else(|e| panic!("{name}: {e}"));
            let of = match name {
                "started" => again::<Started>,
                "sent" => again::<Sent>,
                "turn" => again::<TurnEnd>,
                "asked" => again::<Asked>,
                "request" => again::<Request>,
                "session" => again::<Session>,
                "about" => again::<About>,
                "item" => again::<Item>,
                "task" => again::<Task>,
                "output" => again::<Output>,
                "done" => again::<Done>,
                "labels" => again::<Labelled>,
                "draft" => again::<Draft>,
                "answers" => again::<Answers>,
                "node" => again::<Node>,
                "sample" => again::<Sample>,
                "shell" => again::<Shell>,
                "folder" => again::<Folder>,
                "closed" => again::<Closed>,
                "whoami" => again::<Whoami>,
                "account" => again::<Account>,
                "model" => again::<Model>,
                "quota" => again::<Quota>,
                "value" => again::<Value>,
                "rule" => again::<Rule>,
                "filed" => again::<Filed>,
                "group" => again::<Group>,
                "at_work" => again::<AtWork>,
                "items" => again::<Items>,
                "sessions" => again::<Sessions>,
                "nodes" => again::<Nodes>,
                "requests" => again::<Requests>,
                "error" => again::<Failed>,
                other => panic!("the guide has a form called {other}"),
            };
            assert_eq!(of(&v).unwrap_or_else(|e| panic!("{name}: {e}")), v, "{name}");
            seen.push(name);
        }
        assert_eq!(seen.len(), 33, "{seen:?}");
    }

    /// Each word that a key can have is in the guide's table.
    #[test]
    fn the_guide_has_every_word() {
        macro_rules! words {
            ($($key:literal: $E:ty, $of:literal;)*) => { $({
                let all: Vec<String> = (0..99).filter_map(|n| <$E>::try_from(n).ok()).filter_map(|e| word(e.as_str_name(), $of)).collect();
                let line = format!("| {} | `{}` |", $key, all.join("` `"));
                assert!(GUIDE.contains(&line), "{line}");
            })* };
        }
        words! {
            "`state`": v2::State, "STATE_";
            "`end`": Reason, "REASON_";
            "`origin`": v2::Origin, "ORIGIN_";
            "`set` of a label": v2::Setter, "SETTER_";
            "`can` of a session": v2::Act, "ACT_";
            "`can` of a node": v2::NodeAct, "NODE_ACT_";
            "`trust`": v2::FolderTrust, "FOLDER_TRUST_";
            "`kind` of what a folder runs": v2::RunsKind, "RUNS_KIND_";
            "`unread`": v2::Unread, "UNREAD_";
            "`role`": facts::Role, "ROLE_";
            "`from`": facts::From, "FROM_";
            "`kind` of a tool": facts::ToolKind, "TOOL_KIND_";
            "`status`": facts::ToolStatus, "TOOL_STATUS_";
            "`kind` of a request": facts::RequestKind, "REQUEST_KIND_";
            "`reason`": facts::CloseReason, "CLOSE_REASON_";
            "`state` of a task": v2::TaskState, "TASK_STATE_";
            "`state` of an agent": facts::AgentState, "AGENT_STATE_";
            "`period`": v2::quota::Period, "PERIOD_";
        }
    }

    #[test]
    fn a_cursor_comes_back_as_it_went() {
        let at = v2::Cursor { seq: 812, turn: "t_1".into(), ..Default::default() };
        assert_eq!(place(&cursor(Some(&at)).unwrap()).unwrap(), at);
        assert!(["812", "", "no cursor"].iter().all(|c| place(c).is_err()));
        // Before the first turn of a session, which is not the same as none.
        assert_eq!(place(&cursor(Some(&Default::default())).unwrap()).unwrap(), Default::default());
        assert_eq!(cursor(None), None);
    }
}
