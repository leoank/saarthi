//! What the hub says, as the clients hold it, and how it is made from the wire's messages.

use std::collections::HashMap;

use crate::agents::Agent;
use crate::asked::{self, CallInput};
use crate::conversation::{ModelTotals, ToolKind, by_model, key_input};
use crate::folders::Unfollowed;
use crate::harnesses::HarnessInfo;
use crate::lists;
use crate::quotas::{RefusedTurn, TurnWait, Unanswered};
use crate::vocabulary::network_word;
use saarthi_client::v2;
use saarthi_proto::event::v2::{self as facts, RequestKind};
use serde_json::Value;

use super::error::CoreError;

#[derive(Debug, Clone, Default, PartialEq, uniffi::Record)]
pub struct NodeInfo {
    pub id: String,
    pub name: String,
    pub version: String,
    pub connected: bool,
    pub last_seen_ms: i64,
    /// Directories a session may be spawned under; empty when the node does not allow it
    /// or is offline.
    pub spawn_roots: Vec<String>,
    /// The launch profiles a spawn may name besides the host (ADR-0038); empty when the
    /// node has none or is offline.
    pub profiles: Vec<ProfileInfo>,
    /// The Claude token its spawned sessions run under when none is picked; empty for the
    /// node's own login (ADR-0039).
    pub default_claude_token: String,
    /// The local services a client may reach through the hub (ADR-0052), `yajna` for
    /// the machine's notebooks; empty when the node has none or is offline.
    pub services: Vec<String>,
    /// Whether it offers a shell (ADR-0054).
    pub terminal: bool,
    /// Whether this person may see what a folder there would run, and trust it (ADR-0114).
    pub may_trust: bool,
    /// The tailnet its link last came over, by the hub's name for it; empty for plain TCP
    /// (ADR-0048).
    pub tailnet: String,
    /// The app it is embedded in, `client:<name>`, as the hub records it (phase item 16);
    /// empty for a person's machine.
    pub app: String,
    /// Its way in to the hub is over: it is not away, and not among the machines that there are.
    pub over: bool,
    /// The agents that it can start, the first when none is named; empty from an older hub or node.
    pub harnesses: Vec<HarnessInfo>,
}

/// A shell a node's holder keeps (ADR-0078), to attach to again.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct ShellInfo {
    pub id: String,
    pub started_ms: i64,
    /// Clients attached now.
    pub clients: u32,
    pub cols: u32,
    pub rows: u32,
    /// The window title the shell or its program last set; empty if none.
    pub title: String,
}

/// A notebook a node's `yajna serve` answers for (yajna's ADR-0036).
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct NotebookInfo {
    pub node_id: String,
    /// The name it is linked by, `[[ns/ID]]`.
    pub namespace: String,
    /// `lab` or `project`.
    pub shape: String,
    /// Where it lives on the node.
    pub path: String,
    /// Its pages under the service, `/n/<namespace>/`.
    pub url: String,
}

/// One HTTP header of a service request or answer; a value that is not UTF-8 is passed
/// with its invalid bytes replaced.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct HeaderInfo {
    pub name: String,
    pub value: String,
}

/// A named Claude token the hub holds (ADR-0039): its name, dates and the account's latest
/// usage seen under it (ADR-0042); never its value.
#[derive(Debug, Clone, Default, PartialEq, uniffi::Record)]
pub struct ClaudeTokenInfo {
    pub name: String,
    /// Whose it is.
    pub person: String,
    pub first_seen_ms: i64,
    /// Set by hand, else a year after first seen; 0 for a key, which has no end that anybody said.
    pub expires_ms: i64,
    pub expiry_set: bool,
    /// When a session under it last reported the account's windows; 0 for never.
    pub usage_ms: i64,
    pub five_hour_pct: Option<f64>,
    pub five_hour_resets_s: Option<i64>,
    pub seven_day_pct: Option<f64>,
    pub seven_day_resets_s: Option<i64>,
    /// What a session under it starts on when none is picked (ADR-0079); empty for Claude
    /// Code's own default.
    pub default_model: String,
    /// Whether it is this client's person's own; of another's they may use it, and nothing of it is theirs to change.
    pub yours: bool,
    /// Whether this client may change its date and model.
    pub can_set: bool,
    /// The people beside its owner who may use it (ADR-0113), as the owner and an admin are told.
    pub shared_with: Vec<String>,
    /// `anthropic`, or a server of the hub's owner's own by its name (ADR-0108).
    pub provider: String,
    /// The agents that run under it; none said by a hub before 0.32 ([`runs_under`](crate::runs_under)).
    pub harnesses: Vec<String>,
}

/// One slice of a group's usage (ADR-0088): an account, a model or an effort.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct StatsSplitInfo {
    pub key: String,
    pub messages: u64,
    pub input: u64,
    pub output: u64,
}

/// Usage and time of one group over a period (ADR-0088): a project's, a machine's, ...
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct StatsGroupInfo {
    /// The label's value, the machine's name, ...; empty for sessions without one.
    pub key: String,
    pub sessions: u32,
    pub messages: u64,
    pub input: u64,
    pub output: u64,
    pub cache_read: u64,
    pub cache_write: u64,
    pub subagent_output: u64,
    pub by_account: Vec<StatsSplitInfo>,
    pub by_model: Vec<StatsSplitInfo>,
    pub by_effort: Vec<StatsSplitInfo>,
    /// Prompt to last answer: how long the agent worked on its own.
    pub turns: u32,
    pub active_ms: i64,
    pub wall_ms: i64,
    pub turn_ms_p50: i64,
    pub turn_ms_p90: i64,
    pub turn_ms_max: i64,
    pub turn_messages_p90: u32,
    pub turn_tool_uses_p90: u32,
    pub turn_output_p90: u64,
    pub tool_uses: u64,
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct StatsInfo {
    /// Most output first.
    pub groups: Vec<StatsGroupInfo>,
    pub total: StatsGroupInfo,
    pub group_by: String,
}

/// What `group_by` asks the hub for; `label:<key>` for the values of a label.
pub(super) fn grouping(group_by: &str) -> (v2::GroupBy, String) {
    let by = match group_by {
        "node" => v2::GroupBy::Node,
        "account" => v2::GroupBy::Account,
        "model" => v2::GroupBy::Model,
        "directory" => v2::GroupBy::Directory,
        "launcher" => v2::GroupBy::Launcher,
        _ => v2::GroupBy::Unspecified,
    };
    (by, group_by.strip_prefix("label:").unwrap_or_default().to_string())
}

pub(super) fn stats(r: v2::StatsResponse, group_by: String) -> StatsInfo {
    // The machine's own account goes by words here, as it is read.
    let own = |key: String| if key == LOCAL { "own login".into() } else { key };
    let mut groups: Vec<StatsGroupInfo> = r.groups.into_iter().map(stats_group).collect();
    let mut total = stats_group(r.total.unwrap_or_default());
    for g in groups.iter_mut().chain([&mut total]) {
        if group_by == "account" {
            g.key = own(std::mem::take(&mut g.key));
        }
        g.by_account.iter_mut().for_each(|s| s.key = own(std::mem::take(&mut s.key)));
    }
    StatsInfo { groups, total, group_by }
}

fn stats_group(g: v2::Group) -> StatsGroupInfo {
    let (t, turns) = (g.tokens.unwrap_or_default(), g.turns.unwrap_or_default());
    let splits = |all: Vec<v2::Split>| -> Vec<StatsSplitInfo> {
        let split = |s: v2::Split| {
            let t = s.tokens.unwrap_or_default();
            StatsSplitInfo { key: s.key, messages: t.messages, input: t.input + t.cache_write, output: t.output }
        };
        all.into_iter().map(split).collect()
    };
    StatsGroupInfo {
        key: g.key,
        sessions: g.sessions,
        messages: t.messages,
        input: t.input,
        output: t.output,
        cache_read: t.cache_read,
        cache_write: t.cache_write,
        subagent_output: g.subagents.map(|s| s.output).unwrap_or(0),
        by_account: splits(g.by_account),
        by_model: splits(g.by_model),
        by_effort: splits(g.by_effort),
        turns: turns.count,
        active_ms: turns.active_ms,
        wall_ms: g.wall_ms,
        turn_ms_p50: turns.ms_p50,
        turn_ms_p90: turns.ms_p90,
        turn_ms_max: turns.ms_max,
        turn_messages_p90: turns.messages_p90,
        turn_tool_uses_p90: turns.tool_uses_p90,
        turn_output_p90: turns.output_p90,
        tool_uses: g.tool_uses,
    }
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct ProfileInfo {
    pub name: String,
    /// One line from the node's profiles file, for the chooser.
    pub description: String,
    /// Runs confined rather than as the node's user.
    pub sandboxed: bool,
    /// What its sandbox has of the network, in a few words, when that is not all of it.
    pub reaches: String,
}

#[derive(Debug, Clone, Default, PartialEq, uniffi::Record)]
pub struct SessionInfo {
    pub node_id: String,
    pub id: String,
    pub cwd: String,
    /// On a turn, or in the middle of one that waits for a person.
    pub busy: bool,
    /// At a terminal under `saarthi run`, or started headless by its node (ADR-0034). Said to the person;
    /// what can be done with it is in `caps`.
    pub wrapped: bool,
    pub spawned: bool,
    pub caps: Caps,
    pub started_ms: i64,
    pub ended_ms: Option<i64>,
    /// The launch profile it runs under; empty for the host.
    pub profile: String,
    /// The named Claude token it last ran under; empty for the node's own login.
    pub claude_token: String,
    /// What it is about: a name given to it, else Claude Code's generated title, else its
    /// summary; empty until the node reports one (phase PHS-20261117-f22kxe item 3).
    pub title: String,
    /// The git branch its transcript names; empty outside a repository.
    pub git_branch: String,
    /// The repository that it began in, `github.com/some/app`; empty where the hub or the machine does not say.
    pub remote: String,
    /// The opening of Claude's latest reply, for a preview in a list.
    pub last_reply: String,
    /// The session this one continues (resumed or forked from); empty for none.
    pub parent_id: String,
    /// Claude's own id for it, as `claude --resume` takes it at a terminal.
    pub harness_session: String,
    /// The harness that it is of, `claude-code` or another: [`crate::harnesses::runs_with`] says it.
    pub harness: String,
    /// Who launched it, as the hub stamped it (ADR-0082): `client:<name>` for a client's
    /// spawn, `node:<name>` for one started at its machine.
    pub launched_by: String,
    /// What the session is called that started it, as the hub last said; empty where none did, or that one is deleted or not to
    /// be seen.
    pub launcher_title: String,
    /// Who launched the first of its line: itself launched by this one, or a session that was, and so on.
    pub launched_first: String,
    /// It goes without its folder's settings, as nobody trusted them; none where it follows all that there is.
    pub unfollowed: Option<Unfollowed>,
    /// Whose it is: to be said when that is not whoever looks.
    pub person: String,
    /// Its labels (`job` = `1234`, `project` = `saarthi`): a launcher's, a directory rule's or set later (ADR-0088).
    pub labels: HashMap<String, String>,
    /// The permission mode in force: `default`, `acceptEdits`, `plan`, `auto` or
    /// `bypassPermissions`; empty until the node has heard one (EXP-20261209-m72qhj).
    pub permission_mode: String,
    /// The next prompt Claude Code suggests after its turn, to offer dim in the prompt box
    /// (EXP-20261209-krtvaq); empty when none.
    pub prompt_suggestion: String,
    /// The shells Claude runs in the background for it: the running ones and the latest that
    /// ended, oldest first (EXP-20261209-m72qv9).
    pub background_tasks: Vec<BackgroundTask>,
    /// The agents at work in it (ADR-0104): with its turn over, it goes on when they are done.
    pub agents: Vec<Agent>,
    /// A request of its waits for its turn at a quota (ADR-0111). It is busy then.
    pub waits: Option<TurnWait>,
    /// Its model does not answer now: [`crate::quotas::unanswered_says`] has the words. It is busy then.
    pub unanswered: Option<Unanswered>,
    /// Its last turn was refused at a quota, or as its account may not be used any more.
    pub refused: Option<RefusedTurn>,
}

/// What a client may offer for a session (ADR-0100): by its harness, and how it was started.
#[derive(Debug, Clone, Default, PartialEq, uniffi::Record)]
pub struct Caps {
    pub interrupt: bool,
    /// The permission modes it can be switched to while it runs; none for not at all.
    pub modes: Vec<String>,
    /// Its model and effort can be switched.
    pub models: bool,
    pub resume: bool,
    pub fork: bool,
    /// A question can be answered at its terminal, once the node holds it no longer.
    pub dialogs: bool,
    /// It may have agents at work, and tells of them.
    pub agents: bool,
}

/// A shell Claude Code runs in the background for a session (phase PHS-20261209-gmam6v item 17).
#[derive(Debug, Clone, Default, PartialEq, uniffi::Record)]
pub struct BackgroundTask {
    /// Claude Code's own id for it.
    pub id: String,
    /// `shell`, or another kind Claude Code names.
    pub kind: String,
    /// `running`; `completed`, `failed` or `stopped` once it ended, or `ended` when
    /// its end was not reported.
    pub status: String,
    /// Claude's few words for it.
    pub description: String,
    /// What it runs; empty until the node has heard it.
    pub command: String,
    pub started_ms: i64,
    /// 0 while it runs, or when its end was not reported.
    pub ended_ms: i64,
    /// As its agent says it; none where nobody said one, and of one that was stopped.
    pub exit_code: Option<i32>,
    /// When it last wrote, its last line, and of one that failed the first line that begins as an error: from
    /// [`Hub::tasks`](crate::Hub::tasks) alone, and 0 or empty where that is not known.
    pub wrote_ms: i64,
    pub last_line: String,
    pub first_error: String,
}

impl BackgroundTask {
    pub fn running(&self) -> bool {
        self.status == "running"
    }
}

/// The end of what a background shell has written.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct TaskOutput {
    pub output: String,
    /// More came before it, or since the place that was asked from.
    pub truncated: bool,
    /// The place to ask from next; empty where a machine before 0.32 gives the whole end each time.
    pub next: String,
    /// It was begun anew, so that this is all that there is now, and what came before is no more.
    pub anew: bool,
}

/// What a session is started with. One record, as a call into the core takes eight arguments at most: JNA's libffi keeps too
/// little room on arm64 for more, and one of them lies over another (`android/build-core.sh` holds it).
#[derive(Debug, Clone, Default, PartialEq, uniffi::Record)]
pub struct StartWith {
    pub node_id: String,
    pub cwd: String,
    /// Empty starts it idle.
    #[uniffi(default = "")]
    pub prompt: String,
    #[uniffi(default = "")]
    pub model: String,
    #[uniffi(default = false)]
    pub create: bool,
    #[uniffi(default = "")]
    pub permission_mode: String,
    #[uniffi(default = "")]
    pub profile: String,
    #[uniffi(default = None)]
    pub claude_token: Option<String>,
    #[uniffi(default)]
    pub labels: HashMap<String, String>,
    #[uniffi(default = "")]
    pub harness: String,
    #[uniffi(default = "")]
    pub request_id: String,
}

/// What a session is forked with, in one record as [`StartWith`].
#[derive(Debug, Clone, Default, PartialEq, uniffi::Record)]
pub struct ForkWith {
    pub session_id: String,
    pub to_node_id: String,
    pub cwd: String,
    #[uniffi(default = false)]
    pub create: bool,
    #[uniffi(default = "")]
    pub prompt: String,
    #[uniffi(default = "")]
    pub model: String,
    #[uniffi(default = None)]
    pub claude_token: Option<String>,
    #[uniffi(default)]
    pub labels: HashMap<String, String>,
}

/// Which sessions the history or a search returns (phase PHS-20261126-f3e51h item 6): those
/// `launched_by` names exactly, or, ending in `:`, every launcher of that kind (`node:`,
/// `client:`); empty for any. And those with every one of `labels`.
#[derive(Debug, Clone, Default, PartialEq, uniffi::Record)]
pub struct SessionFilter {
    pub launched_by: String,
    pub labels: HashMap<String, String>,
    /// Those with none of these labels, by their keys.
    #[uniffi(default)]
    pub without: Vec<String>,
    /// Whose, by name; one's own, `me`.
    #[uniffi(default = "")]
    pub person: String,
    /// In this repository, `github.com/some/app`. A hub before 0.32 refuses it.
    #[uniffi(default = "")]
    pub remote: String,
    /// Those that run, or those that ended; none for both.
    #[uniffi(default)]
    pub live: Option<bool>,
}

/// How many sessions there are for a filter, and how many there would be with another choice in it: each list is
/// counted without its own part of the filter and with all the others. The most first; what is not there has none.
#[derive(Debug, Clone, Default, PartialEq, uniffi::Record)]
pub struct SessionCounts {
    pub total: u32,
    /// By id.
    pub nodes: Vec<LabelValue>,
    /// As a session has it; [`counted_by`](crate::counted_by) says it of a kind.
    pub launchers: Vec<LabelValue>,
    pub persons: Vec<LabelValue>,
    pub remotes: Vec<LabelValue>,
    pub live: u32,
    pub ended: u32,
    pub labels: Vec<LabelCounts>,
}

/// The values of one label, and how many sessions have none.
#[derive(Debug, Clone, Default, PartialEq, uniffi::Record)]
pub struct LabelCounts {
    pub key: String,
    pub values: Vec<LabelValue>,
    pub without: u32,
}

/// What a label, or another part of a filter, is set to, on how many sessions.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct LabelValue {
    pub value: String,
    pub sessions: u32,
}

/// How much the hub holds of a session: its events, their bytes, its transcript lines, and
/// when the first and last arrived (0 when none).
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct SessionAbout {
    pub events: u64,
    pub bytes: u64,
    pub transcript_lines: u64,
    pub first_ms: i64,
    pub last_ms: i64,
}

/// What a resume did: the node's note, and the new session it forked into when the node's
/// copy and the hub's had diverged (ADR-0066), empty when it resumed in place.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct Resumed {
    pub note: String,
    pub session_id: String,
}

/// A session a search found: the words around its best match (empty when its title
/// matched) and that line's seq (0 then).
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct SearchHit {
    pub session: SessionInfo,
    pub snippet: String,
    pub seq: u64,
}

/// Sessions, newest first.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct HistoryPage {
    pub items: Vec<HistoryItem>,
    /// What the page after it is asked for by; empty when there is none.
    pub next: String,
}

/// A session as a history list shows it (ADR-0036).
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct HistoryItem {
    pub session: SessionInfo,
    /// The first thing the person typed, or empty when nothing was.
    pub title: String,
    pub input_tokens: u64,
    pub output_tokens: u64,
    /// An estimate from list prices, as the session screen's.
    pub cost_usd: f64,
    /// Claude's messages in it, subagents' included, as the usage totals count them.
    pub messages: u64,
}

#[derive(Debug, Clone, Default, PartialEq, serde::Serialize, serde::Deserialize, uniffi::Record)]
pub struct Question {
    pub question: String,
    pub header: String,
    pub multi_select: bool,
    /// The options' labels, which an answer names.
    pub options: Vec<String>,
    /// What each option means, as Claude described it, one per option; empty where none.
    pub descriptions: Vec<String>,
}

#[derive(Debug, Clone, Default, PartialEq, uniffi::Record)]
pub struct PendingInfo {
    pub node_id: String,
    pub id: String,
    pub session_id: String,
    pub tool_name: String,
    /// The one input a person decides on: the command, the path, the question.
    pub summary: String,
    pub tool_input_json: String,
    pub kind: ToolKind,
    /// What else the call is given, by the harness's names.
    pub inputs: Vec<CallInput>,
    /// What it would change or write, whole: a line each, behind "- " or "+ ".
    pub change: Option<String>,
    /// The agent's own words of it, and nothing that runs.
    pub about: String,
    /// It is made outside the agent's own sandbox.
    pub sandbox_off: bool,
    /// It asks something, and does not wait for a permission.
    pub question: bool,
    /// What it asks; empty for a permission request.
    pub questions: Vec<Question>,
    pub created_ms: i64,
    /// Whose session it is.
    pub person: String,
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct MetricValue {
    pub name: String,
    pub value: f64,
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct HealthPoint {
    pub time_ms: i64,
    pub metrics: Vec<MetricValue>,
}

/// What is typed in a session's prompt box and not sent yet, as the hub keeps it (item 7).
#[derive(Debug, Clone, Default, PartialEq, uniffi::Record)]
pub struct DraftInfo {
    pub node_id: String,
    pub session_id: String,
    pub text: String,
    pub updated_ms: i64,
    /// The client that wrote it.
    pub by: String,
}

/// A draft of a session on the node called so.
pub(super) fn draft(node_id: String, d: v2::Draft) -> DraftInfo {
    DraftInfo { node_id, session_id: d.session, text: d.text, updated_ms: d.updated_ms, by: d.by }
}

/// When a prompt reaches the session.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum SendWhen {
    /// At once: one at work takes it at its next step.
    Now,
    /// Once it is idle.
    Queued,
    /// In place of what it does now.
    AfterInterrupt,
}

/// A photo sent with a prompt: its file name and its bytes, already shrunk by the app.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct Photo {
    pub name: String,
    pub data: Vec<u8>,
}

/// What became of a prompt: the node's note, and whether it was queued rather than sent.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct PromptSent {
    pub note: String,
    pub queued: bool,
}

/// yajna's `/api/notebooks` answer: `{"notebooks": [{namespace, path, shape, url}]}`.
pub(super) fn notebooks(node_id: &str, body: &[u8]) -> Result<Vec<NotebookInfo>, CoreError> {
    let bad = |why: &str| CoreError::Hub { reason: format!("yajna's notebook list is not what this app reads: {why}") };
    let v: Value = serde_json::from_slice(body).map_err(|e| bad(&e.to_string()))?;
    let list = v["notebooks"].as_array().ok_or_else(|| bad("no notebooks"))?;
    let text = |n: &Value, k: &str| n[k].as_str().unwrap_or_default().to_string();
    Ok(list
        .iter()
        .map(|n| NotebookInfo {
            node_id: node_id.into(),
            namespace: text(n, "namespace"),
            shape: text(n, "shape"),
            path: text(n, "path"),
            url: text(n, "url"),
        })
        .filter(|n| !n.namespace.is_empty() && n.url.starts_with('/'))
        .collect())
}

/// The machine's own login or token, as an account; here that has an empty name.
pub(crate) const LOCAL: &str = "local";

/// An account as the hub calls it.
pub(super) fn named(account: String) -> String {
    if account.is_empty() { LOCAL.into() } else { account }
}

pub(crate) fn unless(own: &str, name: String) -> String {
    if name == own { String::new() } else { name }
}

impl From<v2::CountResponse> for SessionCounts {
    fn from(c: v2::CountResponse) -> Self {
        let list = |all: Vec<v2::Count>| {
            all.into_iter().map(|c| LabelValue { value: c.value, sessions: c.sessions }).collect::<Vec<_>>()
        };
        let label = |l: v2::LabelCount| LabelCounts { key: l.key, values: list(l.values), without: l.without };
        Self {
            total: c.total,
            nodes: list(c.nodes),
            launchers: list(c.launchers),
            persons: list(c.persons),
            remotes: list(c.remotes),
            live: c.live,
            ended: c.ended,
            labels: c.labels.into_iter().map(label).collect(),
        }
    }
}

impl SessionFilter {
    /// The hub's filter, on one node or (empty) every one.
    pub(super) fn on(self, node: String) -> v2::Filter {
        let Self { launched_by, labels, without, person, remote, live } = self;
        let life = match live {
            None => v2::Life::Both,
            Some(true) => v2::Life::Live,
            Some(false) => v2::Life::Ended,
        };
        v2::Filter { node, launched_by, labels, without, person, remote, life: life.into(), ..Default::default() }
    }
}

pub(super) fn node(n: v2::Node) -> NodeInfo {
    let terminal = n.can().any(|a| a == v2::NodeAct::Shell);
    let may_trust = n.can().any(|a| a == v2::NodeAct::Trust);
    NodeInfo {
        id: n.id,
        name: n.name,
        version: n.version,
        connected: n.connected,
        last_seen_ms: n.last_seen_ms,
        spawn_roots: n.spawn_roots,
        profiles: n
            .profiles
            .into_iter()
            .map(|p| ProfileInfo {
                reaches: network_word(&p.network, p.nix, p.audit),
                name: p.name,
                description: p.description,
                sandboxed: p.sandboxed,
            })
            .collect(),
        default_claude_token: unless(LOCAL, n.account),
        services: n.services,
        terminal,
        may_trust,
        tailnet: n.tailnet,
        app: n.app,
        harnesses: n.harnesses.into_iter().map(Into::into).collect(),
        over: n.over,
    }
}

/// `me` is whom this client is of.
pub(super) fn account(a: v2::Account, me: &str) -> ClaudeTokenInfo {
    let windows = a.windows.unwrap_or_default().windows;
    let window = |name: &str| windows.iter().find(|w| w.name == name);
    let (five, seven) = (window("five_hour"), window("seven_day"));
    ClaudeTokenInfo {
        yours: a.person == me,
        can_set: a.can_set,
        shared_with: a.shared_with,
        provider: a.provider,
        harnesses: a.harnesses,
        person: a.person,
        first_seen_ms: a.first_seen_ms,
        expires_ms: a.expires_ms,
        expiry_set: a.expiry_set,
        usage_ms: a.windows_ms,
        five_hour_pct: five.and_then(|w| w.used_pct),
        five_hour_resets_s: five.and_then(|w| w.resets_s),
        seven_day_pct: seven.and_then(|w| w.used_pct),
        seven_day_resets_s: seven.and_then(|w| w.resets_s),
        default_model: a.default_model,
        name: a.name,
    }
}

pub(super) fn history_item(f: v2::Found) -> HistoryItem {
    let totals: Vec<ModelTotals> = by_model(&f.spent).into_values().collect();
    let s = f.session.unwrap_or_default();
    HistoryItem {
        title: s.first_prompt.clone(),
        session: session(s),
        input_tokens: totals.iter().map(|t| t.input_tokens).sum(),
        output_tokens: totals.iter().map(|t| t.output_tokens).sum(),
        cost_usd: totals.iter().map(|t| t.cost_usd).sum(),
        messages: totals.iter().map(|t| t.messages).sum(),
    }
}

/// Whether a session is on a turn. One that waits for a person is, but for one with nothing open but an app's question,
/// which its agent knows nothing of: that has nothing to interrupt.
fn busy(s: &v2::Session) -> bool {
    match s.state() {
        v2::State::Busy => true,
        v2::State::Waiting => !s.caps.as_ref().is_some_and(|c| c.interrupt) || s.can().any(|a| a == v2::Act::Interrupt),
        _ => false,
    }
}

pub(super) fn task(t: v2::Task) -> BackgroundTask {
    let status = match t.state() {
        v2::TaskState::Running => "running",
        v2::TaskState::Completed => "completed",
        v2::TaskState::Failed => "failed",
        v2::TaskState::Stopped => "stopped",
        v2::TaskState::Unspecified => "ended",
    };
    BackgroundTask {
        id: t.id,
        kind: t.kind,
        status: status.into(),
        description: t.description,
        command: t.command,
        started_ms: t.started_ms,
        ended_ms: t.ended_ms,
        exit_code: t.exit_code,
        wrote_ms: t.wrote_ms,
        last_line: t.last_line,
        first_error: t.first_error,
    }
}

/// The hub's own words where Claude Code gives its refusal as the reply: `API Error: 402 saarthi: the project …`.
fn refusal(reply: &str) -> Option<&str> {
    let (code, words) = reply.strip_prefix("API Error: ")?.split_once(" saarthi: ")?;
    code.parse::<u16>().ok().map(|_| words)
}

pub(super) fn session(s: v2::Session) -> SessionInfo {
    SessionInfo {
        busy: busy(&s),
        wrapped: s.origin() == v2::Origin::Wrapped,
        spawned: s.origin() == v2::Origin::Spawned,
        ended_ms: (s.state() == v2::State::Ended).then_some(s.ended_ms),
        caps: s.caps.map(caps).unwrap_or_default(),
        node_id: s.node,
        id: s.id,
        cwd: s.cwd,
        started_ms: s.started_ms,
        profile: unless("host", s.profile),
        claude_token: unless(LOCAL, s.account),
        title: s.title,
        git_branch: s.branch,
        remote: s.remote,
        last_reply: refusal(&s.last_reply).map_or(s.last_reply.clone(), str::to_string),
        parent_id: s.parent,
        harness_session: s.harness_session,
        harness: s.harness,
        launched_by: s.launched_by,
        launcher_title: s.launcher_title,
        launched_first: s.launched_first,
        unfollowed: s.unfollowed.map(Into::into),
        person: s.person,
        labels: s.labels.into_iter().map(|(k, l)| (k, l.value)).collect(),
        permission_mode: s.mode,
        prompt_suggestion: s.suggestion,
        background_tasks: s.tasks.into_iter().map(task).collect(),
        agents: s.agents.into_iter().map(Agent::from).collect(),
        waits: s.waits.map(|w| TurnWait { quota: w.quota, account: w.account, since_ms: w.since_ms }),
        unanswered: s.unanswered.map(|u| Unanswered { since_ms: u.since_ms, why: u.why }),
        refused: s.last_turn.and_then(|t| {
            let at = t.at_quota?;
            Some(RefusedTurn { quota: at.quota, account: at.account, ended_ms: t.ended_ms })
        }),
    }
}

pub(super) fn caps(c: facts::Caps) -> Caps {
    Caps {
        interrupt: c.interrupt,
        modes: c.modes,
        models: c.models,
        resume: c.resume,
        fork: c.fork,
        dialogs: c.dialogs,
        agents: c.agents,
    }
}

/// A request of a session on the node called so.
/// The tools of Claude Code's own that are of no kind. For a hub of before revision 2 alone.
const OWN_TOOLS: [&str; 30] = [
    "Artifact",
    "BashOutput",
    "CronCreate",
    "CronDelete",
    "CronList",
    "EnterPlanMode",
    "EnterWorktree",
    "ExitPlanMode",
    "ExitWorktree",
    "KillShell",
    "LSP",
    "ListMcpResourcesTool",
    "Monitor",
    "PowerShell",
    "PushNotification",
    "ReadMcpResourceTool",
    "RemoteTrigger",
    "SendMessage",
    "Skill",
    "SlashCommand",
    "TaskCreate",
    "TaskGet",
    "TaskList",
    "TaskOutput",
    "TaskStop",
    "TaskUpdate",
    "TeamCreate",
    "TeamDelete",
    "WaitForMcpServers",
    "Workflow",
];

/// The tool that a permission is asked for, by its whole name. An older hub says that of an MCP tool without its
/// server, and as a person allows by whose it is, that is said.
fn whose_tool(whole: String, shown: &saarthi_proto::event::v2::Tool) -> String {
    use saarthi_proto::event::v2::ToolKind;
    match (whole.is_empty(), shown.name.as_str()) {
        (false, _) => whole,
        (_, "") => "a tool that this hub does not name".into(),
        (_, name) if shown.kind() != ToolKind::Unspecified || OWN_TOOLS.contains(&name) => name.into(),
        (_, name) => format!("{name}, of a server that this hub does not name"),
    }
}

pub(super) fn pending(node_id: String, r: v2::OpenRequest) -> PendingInfo {
    let input: Value = serde_json::from_str(&r.input_json).unwrap_or_default();
    let question = r.kind() == RequestKind::Question;
    let tool = r.tool.unwrap_or_default();
    // Of a tool that nobody here knows none of its inputs stands for all: then what it is about is empty.
    let call = asked::call_of(r.call.filter(|_| !question), &input, key_input(&input));
    PendingInfo {
        summary: call.what,
        kind: crate::conversation::kind(tool.kind()),
        inputs: call.others.into_iter().map(|i| CallInput { name: i.name, value: i.value }).collect(),
        change: call.change,
        about: call.about,
        sandbox_off: call.sandbox_off,
        question,
        questions: lists::questions(&input),
        node_id,
        id: r.id,
        session_id: r.session,
        tool_name: whose_tool(r.tool_name, &tool),
        tool_input_json: r.input_json,
        created_ms: r.created_ms,
        person: r.person,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_permission_says_whose_tool_it_is_or_that_the_hub_does_not() {
        use saarthi_proto::event::v2::{Tool, ToolKind};
        let of = |whole: &str, name: &str, kind: ToolKind| {
            let tool = Some(Tool { name: name.into(), kind: kind.into(), ..Default::default() });
            pending("n".into(), v2::OpenRequest { tool, tool_name: whole.into(), ..Default::default() }).tool_name
        };
        let none = ToolKind::Unspecified;
        assert_eq!(of("mcp__saarthi__send", "send", none), "mcp__saarthi__send");
        // As a hub of 0.30.0 has it.
        assert_eq!(of("", "send", none), "send, of a server that this hub does not name");
        assert_eq!(of("", "Bash", ToolKind::Shell), "Bash");
        assert_eq!(of("", "Skill", none), "Skill");
        assert_eq!(of("", "", none), "a tool that this hub does not name");
    }

    #[test]
    fn a_refusal_as_the_last_reply_is_in_the_hubs_words() {
        let reply = |text: &str| session(v2::Session { last_reply: text.into(), ..Default::default() }).last_reply;
        assert_eq!(
            reply("API Error: 402 saarthi: the project demo has used its 30%."),
            "the project demo has used its 30%."
        );
        assert_eq!(reply("API Error: 529 Overloaded"), "API Error: 529 Overloaded");
        assert_eq!(reply("API Error: of saarthi: no code"), "API Error: of saarthi: no code");
    }

    #[test]
    fn yajnas_notebook_list_is_read_and_a_broken_entry_left_out() {
        let body = br#"{"notebooks":[
            {"namespace":"lab","path":"/w/lab","shape":"lab","url":"/n/lab/"},
            {"namespace":"","path":"/w/x","shape":"project","url":"/n/x/"}]}"#;
        let n = notebooks("node", body).unwrap();
        assert_eq!(n.len(), 1);
        assert_eq!((n[0].node_id.as_str(), n[0].namespace.as_str(), n[0].url.as_str()), ("node", "lab", "/n/lab/"));
        assert!(matches!(notebooks("node", b"<html>"), Err(CoreError::Hub { .. })));
    }

    #[test]
    fn a_history_row_takes_the_first_prompt_and_sums_the_usage() {
        let spent =
            |model: &str, input, output| facts::Spent { model: model.into(), input, output, ..Default::default() };
        let first_prompt = "fix the flaky test\nin crates/hub".into();
        let item = history_item(v2::Found {
            session: Some(v2::Session { id: "s1".into(), first_prompt, ..Default::default() }),
            spent: vec![spent("claude-haiku-4-5", 1000, 200), spent("claude-sonnet-4-5", 10, 5)],
            ..Default::default()
        });
        assert_eq!(item.title, "fix the flaky test\nin crates/hub");
        assert_eq!((item.input_tokens, item.output_tokens), (1010, 205));
        assert!(item.cost_usd > 0.0);

        let empty = history_item(v2::Found::default());
        assert_eq!((empty.title.as_str(), empty.cost_usd), ("", 0.0));
    }

    #[test]
    fn what_v2_calls_its_own_is_as_the_clients_know_it() {
        let label = v2::Label { value: "atlas".into(), ..Default::default() };
        let told = v2::Session {
            state: v2::State::Waiting.into(),
            account: "local".into(),
            profile: "host".into(),
            labels: HashMap::from([("project".to_string(), label)]),
            caps: Some(facts::Caps { interrupt: true, ..Default::default() }),
            can: vec![v2::Act::Interrupt.into()],
            ..Default::default()
        };
        let s = session(told.clone());
        assert_eq!((s.busy, s.ended_ms, s.claude_token.as_str(), s.profile.as_str()), (true, None, "", ""));
        assert_eq!(s.labels["project"], "atlas");
        assert!(!session(v2::Session { can: vec![], ..told.clone() }).busy, "an app asks, and the agent is idle");
        assert!(!session(v2::Session { state: v2::State::Ended.into(), ended_ms: 5, ..told }).busy);
        assert_eq!((named(String::new()), named("work".into())), ("local".to_string(), "work".into()));
    }
}
