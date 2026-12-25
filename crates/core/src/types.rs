//! What the hub says, as the clients hold it, and how it is made from the wire's messages.

use std::collections::HashMap;

use crate::agents::Agent;
use crate::conversation::{Item, ModelTotals, by_model, key_input};
use crate::lists;
use saarthi_proto::control::v1::*;
use saarthi_proto::event::v1 as ev;
use saarthi_proto::event::v2;
use serde_json::Value;

use super::error::CoreError;

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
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
    /// The tailnet its link last came over, by the hub's name for it; empty for plain TCP
    /// (ADR-0048).
    pub tailnet: String,
    /// The app it is embedded in, `client:<name>`, as the hub records it (phase item 16);
    /// empty for a person's machine.
    pub app: String,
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
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct ClaudeTokenInfo {
    pub name: String,
    pub first_seen_ms: i64,
    /// Set by hand, else a year after first seen.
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

pub(super) fn stats_group(g: StatsGroup) -> StatsGroupInfo {
    let t = g.tokens.unwrap_or_default();
    let splits = |v: Vec<StatsSplit>| -> Vec<StatsSplitInfo> {
        v.into_iter()
            .map(|s| {
                let t = s.tokens.unwrap_or_default();
                StatsSplitInfo { key: s.key, messages: s.messages, input: t.input + t.cache_write, output: t.output }
            })
            .collect()
    };
    StatsGroupInfo {
        key: g.key,
        sessions: g.sessions,
        messages: g.messages,
        input: t.input,
        output: t.output,
        cache_read: t.cache_read,
        cache_write: t.cache_write,
        subagent_output: g.subagents.map(|s| s.output).unwrap_or(0),
        by_account: splits(g.by_account),
        by_model: splits(g.by_model),
        by_effort: splits(g.by_effort),
        turns: g.turns,
        active_ms: g.active_ms,
        wall_ms: g.wall_ms,
        turn_ms_p50: g.turn_ms_p50,
        turn_ms_p90: g.turn_ms_p90,
        turn_ms_max: g.turn_ms_max,
        turn_messages_p90: g.turn_messages_p90,
        turn_tool_uses_p90: g.turn_tool_uses_p90,
        turn_output_p90: g.turn_output_p90,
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
}

#[derive(Debug, Clone, Default, PartialEq, uniffi::Record)]
pub struct SessionInfo {
    pub node_id: String,
    pub id: String,
    pub cwd: String,
    pub pid: u32,
    /// Busy or idle, as its harness says.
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
    /// Where the title came from: `name`, `ai-title` or `summary`.
    pub title_source: String,
    /// The git branch its transcript names; empty outside a repository.
    pub git_branch: String,
    /// The opening of Claude's latest reply, for a preview in a list.
    pub last_reply: String,
    /// The session this one continues (resumed or forked from); empty for none.
    pub parent_id: String,
    /// Claude's own id for it, as `claude --resume` takes it at a terminal.
    pub harness_session: String,
    /// Who launched it, as the hub stamped it (ADR-0082): `client:<name>` for a client's
    /// spawn, `node:<name>` for one started at its machine.
    pub launched_by: String,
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
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct BackgroundTask {
    /// Claude Code's own id for it.
    pub id: String,
    /// `shell`, or another kind Claude Code names.
    pub kind: String,
    /// `running`; `completed`, `failed`, `killed` or `stopped` once it ended, or `ended` when
    /// its end was not reported.
    pub status: String,
    /// Claude's few words for it.
    pub description: String,
    /// What it runs; empty until the node has heard it.
    pub command: String,
    pub started_ms: i64,
    /// 0 while it runs, or when its end was not reported.
    pub ended_ms: i64,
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
    /// More came before it.
    pub truncated: bool,
}

/// Which sessions the history or a search returns (phase PHS-20261126-f3e51h item 6): those
/// `launched_by` names exactly, or, ending in `:`, every launcher of that kind (`node:`,
/// `client:`); empty for any. And those with every one of `labels`.
#[derive(Debug, Clone, Default, PartialEq, uniffi::Record)]
pub struct SessionFilter {
    pub launched_by: String,
    pub labels: HashMap<String, String>,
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

/// A page of older conversation: its items, oldest first, and the seq they come after, 0 when there is
/// nothing before.
#[derive(Debug, Clone, PartialEq)]
pub struct OlderPage {
    pub items: Vec<Item>,
    pub after: u64,
}

/// A session a search found: the words around its best match (empty when its title
/// matched) and that line's seq (0 then).
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct SearchHit {
    pub session: SessionInfo,
    pub snippet: String,
    pub seq: u64,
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

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct PendingInfo {
    pub node_id: String,
    pub id: String,
    pub session_id: String,
    pub tool_name: String,
    /// The one input a person decides on: the command, the path, the question.
    pub summary: String,
    pub tool_input_json: String,
    /// The questions of an AskUserQuestion; empty for a permission request.
    pub questions: Vec<Question>,
    pub created_ms: i64,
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

// The bindings take no box, and one is sent at a time.
#[allow(clippy::large_enum_variant)]
#[derive(Debug, Clone, PartialEq, uniffi::Enum)]
pub enum Change {
    Node {
        node: NodeInfo,
    },
    Session {
        session: SessionInfo,
    },
    PendingOpened {
        pending: PendingInfo,
    },
    PendingClosed {
        node_id: String,
        pending_id: String,
        reason: String,
    },
    /// A session's draft prompt changed, here or on another client (phase PHS-20261214-rk9bm8
    /// item 7); empty node and session for the new-session form.
    Draft {
        draft: DraftInfo,
    },
}

/// What is typed in a session's prompt box and not sent yet, as the hub keeps it (item 7).
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct DraftInfo {
    pub node_id: String,
    pub session_id: String,
    pub text: String,
    pub updated_ms: i64,
    /// The client that wrote it.
    pub by: String,
}

pub(super) fn draft(d: Draft) -> DraftInfo {
    DraftInfo { node_id: d.node_id, session_id: d.session_id, text: d.text, updated_ms: d.updated_ms, by: d.by }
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
    let bad =
        |why: &str| CoreError::Refused { reason: format!("yajna's notebook list is not what this app reads: {why}") };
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

pub(super) fn node(n: Node) -> NodeInfo {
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
            .map(|p| ProfileInfo { name: p.name, description: p.description, sandboxed: p.sandboxed })
            .collect(),
        default_claude_token: n.default_claude_token,
        services: n.services,
        terminal: n.terminal,
        tailnet: n.tailnet,
        app: n.app,
    }
}

pub(super) fn claude_token(t: ClaudeToken) -> ClaudeTokenInfo {
    ClaudeTokenInfo {
        name: t.name,
        first_seen_ms: t.first_seen_ms,
        expires_ms: t.expires_ms,
        expiry_set: t.expiry_set,
        usage_ms: t.usage_ms,
        five_hour_pct: t.five_hour_pct,
        five_hour_resets_s: t.five_hour_resets_s,
        seven_day_pct: t.seven_day_pct,
        seven_day_resets_s: t.seven_day_resets_s,
        default_model: t.default_model,
    }
}

pub(super) fn history_item(h: SessionHistory) -> HistoryItem {
    let totals: Vec<ModelTotals> = by_model(&h.spent).into_values().collect();
    HistoryItem {
        session: session(h.session.unwrap_or_default()),
        title: h.first_prompt,
        input_tokens: totals.iter().map(|t| t.input_tokens).sum(),
        output_tokens: totals.iter().map(|t| t.output_tokens).sum(),
        cost_usd: totals.iter().map(|t| t.cost_usd).sum(),
        messages: totals.iter().map(|t| t.messages).sum(),
    }
}

/// A session as the hub sends it, as the clients' lists take it (the TUI holds the hub's).
pub fn session_info(s: ev::Session) -> SessionInfo {
    session(s)
}

pub(super) fn session(s: ev::Session) -> SessionInfo {
    SessionInfo {
        busy: s.status() == ev::SessionStatus::Busy,
        wrapped: s.launch() == ev::Launch::Wrapper,
        spawned: s.launch() == ev::Launch::Spawned,
        caps: s.caps.clone().map(caps).unwrap_or_default(),
        node_id: s.node_id,
        id: s.id,
        cwd: s.cwd,
        pid: s.pid,
        started_ms: s.started_ms,
        ended_ms: s.ended_ms,
        profile: s.profile,
        claude_token: s.account,
        title: s.title,
        title_source: s.title_source,
        git_branch: s.git_branch,
        last_reply: s.last_reply,
        parent_id: s.parent_id,
        harness_session: s.harness_session,
        launched_by: s.launched_by,
        labels: s.labels,
        permission_mode: s.permission_mode,
        prompt_suggestion: s.prompt_suggestion,
        background_tasks: s
            .background_tasks
            .into_iter()
            .map(|t| BackgroundTask {
                id: t.id,
                kind: t.kind,
                status: t.status,
                description: t.description,
                command: t.command,
                started_ms: t.started_ms,
                ended_ms: t.ended_ms,
            })
            .collect(),
        agents: s.agents.into_iter().map(Agent::from).collect(),
    }
}

pub(super) fn caps(c: v2::Caps) -> Caps {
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

pub(super) fn pending(node_id: String, p: ev::PendingRequest) -> PendingInfo {
    let input: Value = serde_json::from_str(&p.tool_input_json).unwrap_or_default();
    let questions = lists::questions(&input);
    PendingInfo {
        summary: key_input(&input).unwrap_or_default(),
        node_id,
        id: p.id,
        session_id: p.session_id,
        tool_name: p.tool_name,
        tool_input_json: p.tool_input_json,
        questions,
        created_ms: p.created_ms,
    }
}

pub(super) fn change(body: update::Body) -> Option<Change> {
    Some(match body {
        update::Body::Node(n) => Change::Node { node: node(n) },
        update::Body::Session(s) => Change::Session { session: session(s) },
        update::Body::Pending(p) => Change::PendingOpened { pending: pending(p.node_id, p.request?) },
        update::Body::Draft(d) => Change::Draft { draft: draft(d) },
        update::Body::PendingClosed(c) => {
            let closed = c.closed?;
            Change::PendingClosed {
                node_id: c.node_id,
                reason: closed.reason().as_str_name().to_string(),
                pending_id: closed.pending_id,
            }
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn yajnas_notebook_list_is_read_and_a_broken_entry_left_out() {
        let body = br#"{"notebooks":[
            {"namespace":"lab","path":"/w/lab","shape":"lab","url":"/n/lab/"},
            {"namespace":"","path":"/w/x","shape":"project","url":"/n/x/"}]}"#;
        let n = notebooks("node", body).unwrap();
        assert_eq!(n.len(), 1);
        assert_eq!((n[0].node_id.as_str(), n[0].namespace.as_str(), n[0].url.as_str()), ("node", "lab", "/n/lab/"));
        assert!(matches!(notebooks("node", b"<html>"), Err(CoreError::Refused { .. })));
    }

    #[test]
    fn a_history_row_takes_the_first_prompt_and_sums_the_usage() {
        let spent = |model: &str, input, output| v2::Spent { model: model.into(), input, output, ..Default::default() };
        let h = SessionHistory {
            session: Some(ev::Session { id: "s1".into(), ..Default::default() }),
            first_prompt: "fix the flaky test\nin crates/hub".into(),
            spent: vec![spent("claude-haiku-4-5", 1000, 200), spent("claude-sonnet-4-5", 10, 5)],
        };
        let item = history_item(h);
        assert_eq!(item.title, "fix the flaky test\nin crates/hub");
        assert_eq!((item.input_tokens, item.output_tokens), (1010, 205));
        assert!(item.cost_usd > 0.0);

        let empty = history_item(SessionHistory::default());
        assert_eq!((empty.title.as_str(), empty.cost_usd), ("", 0.0));
    }
}
