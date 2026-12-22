//! The saarthi client core: everything a client does against the hub's control service, in
//! Rust, exposed to Kotlin (and later Swift) through UniFFI (ADR-0009). The app keeps the
//! hub's address and its token itself; the core holds the connection, keeps lists and
//! streams typed, and turns events into a conversation.

pub mod conversation;
pub mod lists;
pub mod markdown;
pub mod models;
pub mod opened;
pub mod rows;
mod tailnet;

use std::collections::HashMap;
use std::sync::Arc;

use saarthi_proto::control::v1::*;
use saarthi_proto::event::v1 as ev;
use saarthi_proto::event::v1::resolution::Decision;
use serde_json::Value;
use tokio::sync::watch;

pub use conversation::{ContextUsage, Conversation, Item, ModelInUse, ModelTotals, QueuedPrompt, Role, model_label};
pub use tailnet::TailnetLogin;

uniffi::setup_scaffolding!();

#[derive(Debug, thiserror::Error, uniffi::Error)]
pub enum CoreError {
    /// The hub could not be reached or the connection broke.
    #[error("{reason}")]
    Connection { reason: String },
    /// The hub turned the request away: a wrong token, an unknown request, a node offline.
    #[error("{reason}")]
    Hub { reason: String },
    /// The node refused the command, with its reason, shown to the person as is.
    #[error("{reason}")]
    Refused { reason: String },
}

impl From<tonic::Status> for CoreError {
    fn from(s: tonic::Status) -> Self {
        match s.code() {
            tonic::Code::Unavailable | tonic::Code::Unknown => CoreError::Connection {
                reason: s.message().to_string(),
            },
            // An older hub answers a call it lacks with no message at all.
            tonic::Code::Unimplemented => CoreError::Hub {
                reason: "the hub is older than this app and cannot do this yet; update the hub".into(),
            },
            _ => CoreError::Hub {
                reason: s.message().to_string(),
            },
        }
    }
}

/// An error with its causes, which a transport error keeps out of its own message.
fn error_chain(e: &dyn std::error::Error) -> String {
    let mut out = e.to_string();
    let mut cause = e.source();
    while let Some(c) = cause {
        out.push_str(": ");
        out.push_str(&c.to_string());
        cause = c.source();
    }
    out
}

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

/// A node service's answer (ADR-0052): its status and headers at once, its body read
/// piece by piece as the service writes it.
#[derive(uniffi::Object)]
pub struct ServiceResponse {
    status: u32,
    headers: Vec<HeaderInfo>,
    body: tokio::sync::Mutex<Option<tonic::Streaming<ServiceResponsePart>>>,
    stop: watch::Sender<bool>,
}

#[uniffi::export(async_runtime = "tokio")]
impl ServiceResponse {
    pub fn status(&self) -> u32 {
        self.status
    }

    pub fn headers(&self) -> Vec<HeaderInfo> {
        self.headers.clone()
    }

    /// The next piece of the body, as it arrives; `None` at its end or once cancelled.
    pub async fn read(&self) -> Result<Option<Vec<u8>>, CoreError> {
        let mut stopped = self.stop.subscribe();
        let mut body = self.body.lock().await;
        loop {
            if *stopped.borrow_and_update() {
                *body = None;
                return Ok(None);
            }
            let Some(stream) = body.as_mut() else {
                return Ok(None);
            };
            tokio::select! {
                _ = stopped.changed() => continue,
                m = stream.message() => match m {
                    Ok(Some(p)) if p.body.is_empty() => continue,
                    Ok(Some(p)) => return Ok(Some(p.body)),
                    Ok(None) => {
                        *body = None;
                        return Ok(None);
                    }
                    Err(s) => {
                        *body = None;
                        return Err(s.into());
                    }
                },
            }
        }
    }

    /// Stops the answer: a read waiting returns `None`, and the stream to the node closes.
    pub fn cancel(&self) {
        let _ = self.stop.send(true);
    }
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

fn stats_group(g: StatsGroup) -> StatsGroupInfo {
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

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct SessionInfo {
    pub node_id: String,
    pub id: String,
    pub cwd: String,
    pub pid: u32,
    /// Busy or idle, as Claude Code's registry says.
    pub busy: bool,
    /// Under `saarthi run`, so it can be interrupted.
    pub wrapped: bool,
    /// Started headless by its node (ADR-0034), so it can be interrupted.
    pub spawned: bool,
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

/// A page of older conversation: its items, oldest first, and whether more may come before.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct OlderPage {
    pub items: Vec<Item>,
    /// Where the page starts: the next older page ends before it.
    pub first_seq: u64,
    pub more: bool,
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

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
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

fn draft(d: Draft) -> DraftInfo {
    DraftInfo { node_id: d.node_id, session_id: d.session_id, text: d.text, updated_ms: d.updated_ms, by: d.by }
}

/// Whether a draft that came from the hub replaces what this client's box holds (item 7):
/// the last write wins, but not over typing of the last two seconds here, and not when it
/// is what the box holds already (this client's own write coming back).
#[uniffi::export]
pub fn draft_replaces(incoming: &str, local: &str, local_edited_ms: i64, now_ms: i64) -> bool {
    incoming != local && now_ms - local_edited_ms >= 2_000
}

/// This library's version, the workspace's: the app shows it at start.
#[uniffi::export]
pub fn core_version() -> String {
    env!("CARGO_PKG_VERSION").to_string()
}

/// How events become conversation items ([`conversation::ITEMS_VERSION`]): the app drops a
/// session's cached items converted under another.
#[uniffi::export]
pub fn items_version() -> u32 {
    conversation::ITEMS_VERSION
}

/// Receives the hub's changes to nodes, sessions and pending requests.
#[uniffi::export(with_foreign)]
pub trait WatchListener: Send + Sync {
    fn on_change(&self, change: Change);
    /// The stream ended; list again and watch again.
    fn on_error(&self, message: String);
}

/// Receives the hub's notifications on a held stream (ADR-0075).
#[uniffi::export(with_foreign)]
pub trait NotificationListener: Send + Sync {
    /// One notification, as the JSON a UnifiedPush endpoint would get.
    fn on_notification(&self, push_json: String);
    /// The hub's keep-alive: the stream is still open.
    fn on_beat(&self);
    /// The stream ended; open it again.
    fn on_error(&self, message: String);
}

/// Receives a session's conversation, stored items first, then live ones.
#[uniffi::export(with_foreign)]
pub trait SessionListener: Send + Sync {
    /// Items in order; `last_seq` is where to resume after an error.
    fn on_items(&self, items: Vec<Item>, last_seq: u64);
    /// The session's token totals by model, whenever they change.
    fn on_usage(&self, totals: Vec<ModelTotals>);
    /// How full a spawned session's context is, after each of its turns.
    fn on_context(&self, context: ContextUsage);
    /// The prompts the node holds for the session, the whole list, whenever it changes.
    fn on_queue(&self, queued: Vec<QueuedPrompt>);
    /// The model and effort the session replies with, whenever they change.
    fn on_model(&self, model: ModelInUse);
    fn on_error(&self, message: String);
}

/// Receives a terminal's output (ADR-0054, ADR-0078): first the shell it attached to, then
/// the shell's screen as it is and its bytes as they come; then once either why the shell
/// ended, or that the stream was lost while the shell may well go on, to attach to again.
#[uniffi::export(with_foreign)]
pub trait TerminalListener: Send + Sync {
    /// The shell attached to, by the id its node's holder gives it; a node older than 0.22
    /// sends none.
    fn on_attached(&self, shell_id: String);
    fn on_output(&self, bytes: Vec<u8>);
    /// The shell ended, or could not start or be found: nothing to attach to again.
    fn on_ended(&self, reason: String);
    /// The stream went (the connection, the hub, the node), not the shell.
    fn on_dropped(&self, reason: String);
}

/// An open terminal on a node: what is typed goes in, in order; closing it, or dropping it,
/// ends the shell.
#[derive(uniffi::Object)]
pub struct TerminalHandle {
    up: std::sync::Mutex<Option<tokio::sync::mpsc::UnboundedSender<TerminalUp>>>,
}

#[uniffi::export]
impl TerminalHandle {
    /// Bytes for the shell: typed text, or a key's sequence.
    pub fn input(&self, bytes: Vec<u8>) {
        self.send(saarthi_proto::node::v1::TerminalIn { input: bytes, ..Default::default() });
    }

    /// The window's new size in cells, and in pixels for programs that draw images (0 if
    /// unknown).
    pub fn resize(&self, cols: u32, rows: u32, width_px: u32, height_px: u32) {
        if cols > 0 && rows > 0 {
            self.send(saarthi_proto::node::v1::TerminalIn { cols, rows, width_px, height_px, ..Default::default() });
        }
    }

    /// Detaches from the shell, which goes on in its holder (ADR-0078). (Not `close`: UniFFI
    /// gives every object a `close` that frees it.)
    pub fn hang_up(&self) {
        if let Ok(mut up) = self.up.lock() {
            up.take();
        }
    }
}

impl TerminalHandle {
    fn send(&self, m: saarthi_proto::node::v1::TerminalIn) {
        if let Ok(up) = self.up.lock()
            && let Some(up) = up.as_ref()
        {
            let _ = up.send(TerminalUp { node_id: String::new(), r#in: Some(m), shell_id: String::new() });
        }
    }
}

/// A running watch or session stream; dropping it or calling `cancel` stops it.
#[derive(uniffi::Object)]
pub struct Subscription {
    stop: watch::Sender<bool>,
}

#[uniffi::export]
impl Subscription {
    pub fn cancel(&self) {
        let _ = self.stop.send(true);
    }
}

impl Drop for Subscription {
    fn drop(&mut self) {
        let _ = self.stop.send(true);
    }
}

#[derive(uniffi::Object)]
pub struct Hub {
    /// The control service with this client's token on every call (phase item 14).
    client: saarthi_client::Client,
    /// The tailnet the last node list came over, by the hub's name for it.
    tailnet: std::sync::Mutex<String>,
    /// This client as a launcher, from the last node list.
    you: std::sync::Mutex<String>,
}

impl Hub {
    /// A hub over a channel made otherwise, as `saarthi`'s commands reach it through their
    /// agent's tailnet identity (ADR-0085); the token is checked at once, as `connect` does.
    pub async fn over(channel: tonic::transport::Channel, token: String) -> Result<Arc<Self>, CoreError> {
        Self::ready(channel, token).await
    }

    async fn open(
        address: String,
        token: String,
        tailnet: Option<Arc<saarthi_tailnet::Tailnet>>,
    ) -> Result<Arc<Self>, CoreError> {
        // Trim whitespace a paste or an on-screen keyboard may add: a trailing
        // newline or stray space in the token otherwise fails to parse as a
        // header value, and in the address breaks the endpoint URL.
        let address = address.trim().to_string();
        // A phone's link dies silently (sleep, a network change, the tailnet relay
        // moving): the client's endpoint pings it, so the streams end with an error the app
        // reconnects on, and a connect attempt gives up in seconds rather than hanging.
        let endpoint = saarthi_client::endpoint(&address).map_err(|e| CoreError::Connection {
            reason: e.to_string(),
        })?;
        let channel = match tailnet {
            None => endpoint.connect().await,
            Some(t) => tailnet::connect(&endpoint, &t).await,
        }
        .map_err(|e| CoreError::Connection {
            reason: format!("{address}: {}", error_chain(&e)),
        })?;
        Self::ready(channel, token).await
    }

    /// The hub over `channel`, its token checked.
    async fn ready(channel: tonic::transport::Channel, token: String) -> Result<Arc<Self>, CoreError> {
        let client = saarthi_client::Client::with_channel(channel, &token).map_err(|e| CoreError::Hub {
            reason: e.to_string(),
        })?;
        let hub = Self {
            client,
            tailnet: std::sync::Mutex::new(String::new()),
            you: std::sync::Mutex::new(String::new()),
        };
        // Fail now on a wrong token rather than at the first screen.
        hub.nodes().await?;
        Ok(Arc::new(hub))
    }
}

#[uniffi::export(async_runtime = "tokio")]
impl Hub {
    /// Connects to the hub's control service, `http://host:port`, with a client token,
    /// over the phone's own network.
    #[uniffi::constructor]
    pub async fn connect(address: String, token: String) -> Result<Arc<Self>, CoreError> {
        Self::open(address, token, None).await
    }

    /// Connects as [`Hub::connect`] does, through the app's own identity on the hub's
    /// tailnet (ADR-0016), started on the first call and kept for the life of the process.
    #[uniffi::constructor]
    pub async fn connect_via_tailnet(
        address: String,
        token: String,
        tailnet: TailnetLogin,
    ) -> Result<Arc<Self>, CoreError> {
        let tailnet = tailnet::identity(tailnet).await?;
        Self::open(address, token, Some(tailnet)).await
    }

    pub async fn nodes(&self) -> Result<Vec<NodeInfo>, CoreError> {
        let r = self
            .client
            .clone()
            .list_nodes(ListNodesRequest {})
            .await?
            .into_inner();
        *self.tailnet.lock().unwrap() = r.tailnet;
        *self.you.lock().unwrap() = r.you;
        Ok(r.nodes.into_iter().map(node).collect())
    }

    /// This client as a launcher, `client:<name>` as a session's `launched_by` names it, as
    /// of the last node list; empty from a hub older than 0.24.
    pub fn you(&self) -> String {
        self.you.lock().unwrap().clone()
    }

    /// The tailnet this connection reaches the hub over, by the hub's name for it, as of
    /// the last node list; empty for plain TCP or a hub older than 0.22.
    pub fn tailnet(&self) -> String {
        self.tailnet.lock().unwrap().clone()
    }

    /// Live sessions, or every session with `include_ended`.
    pub async fn sessions(&self, include_ended: bool) -> Result<Vec<SessionInfo>, CoreError> {
        let req = ListSessionsRequest {
            node_id: String::new(),
            include_ended,
            labels: Default::default(),
            launched_by: String::new(),
        };
        let r = self.client.clone().list_sessions(req).await?;
        Ok(r.into_inner().sessions.into_iter().map(session).collect())
    }

    pub async fn pending(&self) -> Result<Vec<PendingInfo>, CoreError> {
        let r = self
            .client
            .clone()
            .list_pending(ListPendingRequest {})
            .await?;
        Ok(r.into_inner()
            .pending
            .into_iter()
            .filter_map(|p| Some(pending(p.node_id, p.request?)))
            .collect())
    }

    /// Health samples of a node since a time.
    pub async fn health(
        &self,
        node_id: String,
        since_ms: i64,
    ) -> Result<Vec<HealthPoint>, CoreError> {
        let req = GetHealthRequest { node_id, since_ms };
        let r = self.client.clone().get_health(req).await?;
        Ok(r.into_inner()
            .samples
            .into_iter()
            .map(|s| HealthPoint {
                time_ms: s.time_ms,
                metrics: s
                    .metrics
                    .into_iter()
                    .map(|m| MetricValue {
                        name: m.name,
                        value: m.value,
                    })
                    .collect(),
            })
            .collect())
    }

    /// Allows a held permission request. Returns the node's note, if any.
    pub async fn allow(&self, node_id: String, pending_id: String) -> Result<String, CoreError> {
        self.resolve(node_id, pending_id, Decision::Allow(ev::Allow {}))
            .await
    }

    /// Denies a held permission request; Claude sees the message.
    pub async fn deny(
        &self,
        node_id: String,
        pending_id: String,
        message: String,
    ) -> Result<String, CoreError> {
        self.resolve(node_id, pending_id, Decision::Deny(ev::Deny { message }))
            .await
    }

    /// Answers a held question: for each question text, the chosen labels or one free-text
    /// answer.
    /// Answers a session's open question, whether the node still holds it or not (phase
    /// PHS-20261214-rk9bm8 item 27): through the hold, else by typing into Claude Code's dialog
    /// for a session under `saarthi run`; refused for another.
    pub async fn answer_question(&self, node_id: String, session_id: String, answers: HashMap<String, Vec<String>>) -> Result<String, CoreError> {
        let answers = ev::Answers { answers: answers.into_iter().map(|(q, values)| (q, ev::AnswerValue { values })).collect() };
        let req = AnswerQuestionRequest { node_id, session_id, answers: Some(answers) };
        outcome(self.client.clone().answer_question(req).await?.into_inner())
    }

    pub async fn answer(
        &self,
        node_id: String,
        pending_id: String,
        answers: HashMap<String, Vec<String>>,
    ) -> Result<String, CoreError> {
        let answers = ev::Answers {
            answers: answers
                .into_iter()
                .map(|(q, values)| (q, ev::AnswerValue { values }))
                .collect(),
        };
        self.resolve(node_id, pending_id, Decision::Answers(answers))
            .await
    }

    /// Sends a prompt; with `queue`, the node holds it while the session works and it shows
    /// in the session's queue instead (`on_queue`). `photos` are saved on the node and their
    /// paths added to the text (ADR-0071).
    pub async fn prompt(
        &self,
        node_id: String,
        session_id: String,
        text: String,
        queue: bool,
        photos: Vec<Photo>,
    ) -> Result<PromptSent, CoreError> {
        let req = PromptRequest {
            node_id,
            session_id,
            text,
            queue,
            attachments: photos
                .into_iter()
                .map(|p| saarthi_proto::node::v1::Attachment { name: p.name, data: p.data })
                .collect(),
        };
        let r = self.client.clone().prompt(req).await?.into_inner();
        let queued = r.queued;
        Ok(PromptSent { note: outcome(r)?, queued })
    }

    /// What the hub holds of a session (phase PHS-20261117-f22kxe item 19).
    pub async fn session_about(&self, node_id: String, session_id: String) -> Result<SessionAbout, CoreError> {
        let req = SessionAboutRequest { node_id, session_id };
        let r = self.client.clone().session_about(req).await?.into_inner();
        Ok(SessionAbout { events: r.events, bytes: r.bytes, transcript_lines: r.transcript_lines, first_ms: r.first_ms, last_ms: r.last_ms })
    }

    /// What a background shell of a session has written: its end (phase PHS-20261209-gmam6v
    /// item 17).
    pub async fn task_output(&self, node_id: String, session_id: String, task_id: String) -> Result<TaskOutput, CoreError> {
        let req = TaskOutputRequest { node_id, session_id, task_id };
        let r = self.client.clone().task_output(req).await?.into_inner();
        Ok(TaskOutput { output: r.output, truncated: r.truncated })
    }

    /// Stops a background shell of a session: a spawned session's at once, another's by asking
    /// Claude to in a prompt.
    pub async fn stop_task(&self, node_id: String, session_id: String, task_id: String) -> Result<String, CoreError> {
        let req = StopTaskRequest { node_id, session_id, task_id };
        outcome(self.client.clone().stop_task(req).await?.into_inner())
    }

    /// Switches a session's permission mode (phase PHS-20261209-gmam6v item 18): a spawned
    /// session at once, one under `saarthi run` by Shift+Tab at its terminal (the next prompt
    /// confirms it), refused for others; bypass only for a session started in it.
    pub async fn set_permission_mode(&self, node_id: String, session_id: String, mode: String) -> Result<String, CoreError> {
        let req = SetPermissionModeRequest { node_id, session_id, mode };
        outcome(self.client.clone().set_permission_mode(req).await?.into_inner())
    }

    /// Moves a session to another of the hub's Claude tokens (ADR-0086): a running one from its
    /// next API request, with no restart; an ended one from its next resume. The note says
    /// which.
    pub async fn switch_account(&self, node_id: String, session_id: String, claude_token: String) -> Result<String, CoreError> {
        let req = SwitchAccountRequest { node_id, session_id, claude_token };
        outcome(self.client.clone().switch_account(req).await?.into_inner())
    }

    /// Switches a session's model and effort (phase PHS-20261117-f22kxe item 18); empty
    /// leaves one as it is.
    pub async fn set_model(&self, node_id: String, session_id: String, model: String, effort: String) -> Result<String, CoreError> {
        let req = SetModelRequest { node_id, session_id, model, effort };
        outcome(self.client.clone().set_model(req).await?.into_inner())
    }

    /// A session's draft prompt as the hub keeps it; empty ids for the new-session form
    /// (item 7).
    pub async fn get_draft(&self, node_id: String, session_id: String) -> Result<DraftInfo, CoreError> {
        Ok(draft(self.client.clone().get_draft(GetDraftRequest { node_id, session_id }).await?.into_inner()))
    }

    /// Keeps what is typed in a session's box on the hub, for every client; empty forgets it.
    pub async fn set_draft(&self, node_id: String, session_id: String, text: String) -> Result<DraftInfo, CoreError> {
        Ok(draft(self.client.clone().set_draft(SetDraftRequest { node_id, session_id, text }).await?.into_inner()))
    }

    /// Sets and removes labels on a session, any session (ADR-0088); its labels after, as
    /// `key=value` words.
    pub async fn set_labels(&self, node_id: String, session_id: String, set: HashMap<String, String>, remove: Vec<String>) -> Result<String, CoreError> {
        let req = SetLabelsRequest { node_id, session_id, set, remove };
        outcome(self.client.clone().set_labels(req).await?.into_inner())
    }

    /// Usage and time since `since_ms` (0: all), grouped by `group_by` (`label:project`,
    /// `node`, `account`, `model`, `directory`, `launcher`), of the sessions with every one of
    /// `labels` (ADR-0088).
    pub async fn stats(&self, since_ms: i64, group_by: String, labels: HashMap<String, String>) -> Result<StatsInfo, CoreError> {
        let req = StatsRequest { since_ms, until_ms: 0, group_by, labels, node_id: String::new(), session_id: String::new() };
        let r = self.client.clone().stats(req).await?.into_inner();
        Ok(StatsInfo {
            groups: r.groups.into_iter().map(stats_group).collect(),
            total: stats_group(r.total.unwrap_or_default()),
            group_by: r.group_by,
        })
    }

    /// One session's usage over its whole life, a group per account that served it (phase
    /// PHS-20261214-rk9bm8 item 21): a switch midway shows as two.
    pub async fn session_usage(&self, node_id: String, session_id: String) -> Result<StatsInfo, CoreError> {
        let req = StatsRequest { since_ms: 0, until_ms: 0, group_by: "account".into(), labels: HashMap::new(), node_id, session_id };
        let r = self.client.clone().stats(req).await?.into_inner();
        // A hub from before the session filter answers for every session of the node.
        if r.total.as_ref().is_some_and(|t| t.sessions > 1) {
            return Err(CoreError::Hub { reason: "the hub is too old to count one session".into() });
        }
        Ok(StatsInfo {
            groups: r.groups.into_iter().map(stats_group).collect(),
            total: stats_group(r.total.unwrap_or_default()),
            group_by: r.group_by,
        })
    }

    /// Deletes an ended session from the hub, for good (ADR-0065).
    pub async fn delete_session(&self, node_id: String, session_id: String) -> Result<String, CoreError> {
        let req = DeleteSessionRequest { node_id, session_id };
        outcome(self.client.clone().delete_session(req).await?.into_inner())
    }

    /// Takes a queued prompt off a session's queue: delivered now when `send`, else dropped.
    pub async fn unqueue(
        &self,
        node_id: String,
        session_id: String,
        queued_id: String,
        send: bool,
    ) -> Result<String, CoreError> {
        let req = UnqueueRequest { node_id, session_id, queued_id, send };
        outcome(self.client.clone().unqueue(req).await?.into_inner())
    }

    pub async fn interrupt(
        &self,
        node_id: String,
        session_id: String,
        then_prompt: Option<String>,
    ) -> Result<String, CoreError> {
        let req = InterruptRequest {
            node_id,
            session_id,
            then_prompt,
        };
        outcome(
            self.client
                .clone()
                .interrupt(req)
                .await?
                .into_inner(),
        )
    }

    pub async fn kill(&self, node_id: String, session_id: String) -> Result<String, CoreError> {
        let req = KillRequest {
            node_id,
            session_id,
        };
        outcome(self.client.clone().kill(req).await?.into_inner())
    }

    /// Starts a headless session on a node and returns its id (ADR-0034). An empty prompt
    /// starts it idle; an empty model is claude's default; `create` makes a missing
    /// directory under the node's spawn root; an empty `permission_mode` is the user's
    /// default, `bypassPermissions` runs every tool without asking; an empty `profile` runs
    /// it as the node's user, otherwise under that launch profile of the node (ADR-0038).
    /// `claude_token` names the Claude token to run under: None for the node's default,
    /// empty for the node's own login (ADR-0039).
    #[allow(clippy::too_many_arguments)]
    pub async fn spawn(
        &self,
        node_id: String,
        cwd: String,
        prompt: String,
        model: String,
        create: bool,
        permission_mode: String,
        profile: String,
        claude_token: Option<String>,
    ) -> Result<String, CoreError> {
        let req = SpawnRequest {
            node_id,
            cwd,
            prompt,
            model,
            create,
            permission_mode,
            profile,
            claude_token,
            labels: Default::default(),
        };
        let r = self.client.clone().spawn(req).await?.into_inner();
        let id = r.session_id.clone();
        outcome(r).map(|_| id)
    }

    /// Continues a finished session headless, in place (ADR-0036); an empty prompt resumes
    /// it idle. `claude_token` as for `spawn`, except that None is the token the session
    /// last ran under.
    pub async fn resume(
        &self,
        node_id: String,
        session_id: String,
        prompt: String,
        model: String,
        claude_token: Option<String>,
    ) -> Result<Resumed, CoreError> {
        let req = ResumeRequest {
            node_id,
            session_id,
            prompt,
            model,
            claude_token,
        };
        let r = self.client.clone().resume(req).await?.into_inner();
        let forked = r.session_id.clone();
        Ok(Resumed { note: outcome(r)?, session_id: forked })
    }

    /// Forks a session onto `to_node_id`, the same node or another, in `cwd` there (ADR-0087):
    /// a new session from the hub's copy of its conversation, with its paths moved and its
    /// project memory carried, starting with `prompt` (empty: idle). `claude_token` as for
    /// `resume`. The new session's id, and the note of what was carried.
    #[allow(clippy::too_many_arguments)]
    pub async fn fork(
        &self,
        node_id: String,
        session_id: String,
        to_node_id: String,
        cwd: String,
        create: bool,
        prompt: String,
        model: String,
        claude_token: Option<String>,
    ) -> Result<Resumed, CoreError> {
        let req = ForkRequest { node_id, session_id, to_node_id, cwd, create, prompt, model, claude_token };
        let r = self.client.clone().fork(req).await?.into_inner();
        let id = r.session_id.clone();
        Ok(Resumed { note: outcome(r)?, session_id: id })
    }

    /// Sessions newest first, live and ended, started before `before_ms` (0 for now), at
    /// most `limit`, that `filter` keeps; `node_id` empty for every node.
    pub async fn history(
        &self,
        node_id: String,
        before_ms: i64,
        limit: u32,
        filter: SessionFilter,
    ) -> Result<Vec<HistoryItem>, CoreError> {
        let req = HistoryRequest {
            node_id,
            before_ms,
            limit,
            launched_by: filter.launched_by,
            labels: filter.labels,
        };
        let r = self.client.clone().history(req).await?.into_inner();
        Ok(r.sessions.into_iter().map(history_item).collect())
    }

    /// The page of a session's conversation before `before_seq`: its last `lines` transcript
    /// lines and what they show as, and whether there may be more before it.
    pub async fn older(
        &self,
        node_id: String,
        session_id: String,
        before_seq: u64,
        lines: u32,
    ) -> Result<OlderPage, CoreError> {
        let req = StreamSessionRequest { node_id, session_id, after_seq: 0, tail: lines, before_seq };
        let mut stream = self.client.clone().stream_session(req).await?.into_inner();
        let mut conversation = Conversation::paged();
        let (mut items, mut transcript, mut first_seq) = (Vec::new(), 0u32, before_seq);
        while let Some(e) = stream.message().await? {
            if e.source() == ev::EventSource::Transcript {
                if transcript == 0 {
                    first_seq = e.seq;
                }
                transcript += 1;
            }
            items.extend(conversation.push(&e));
        }
        Ok(OlderPage { items, first_seq, more: transcript >= lines })
    }

    /// Sessions whose transcript or title match `query`, best first, on one node or (empty)
    /// every node (ADR-0063), that `filter` keeps.
    pub async fn search(&self, query: String, node_id: String, filter: SessionFilter) -> Result<Vec<SearchHit>, CoreError> {
        let req = SearchRequest { query, node_id, limit: 0, launched_by: filter.launched_by, labels: filter.labels };
        let r = self.client.clone().search(req).await?.into_inner();
        Ok(r.hits
            .into_iter()
            .map(|h| SearchHit { session: session(h.session.unwrap_or_default()), snippet: h.snippet, seq: h.seq })
            .collect())
    }

    /// Switches a node's keep-awake hold on or off (ADR-0031).
    pub async fn set_keep_awake(&self, node_id: String, on: bool) -> Result<String, CoreError> {
        let req = SetKeepAwakeRequest { node_id, on };
        outcome(
            self.client
                .clone()
                .set_keep_awake(req)
                .await?
                .into_inner(),
        )
    }

    /// The named Claude tokens the hub holds, with their dates and latest usage.
    pub async fn claude_tokens(&self) -> Result<Vec<ClaudeTokenInfo>, CoreError> {
        let r = self
            .client
            .clone()
            .list_claude_tokens(ListClaudeTokensRequest {})
            .await?;
        Ok(r.into_inner().tokens.into_iter().map(claude_token).collect())
    }

    /// Sets a token's expiry by hand, or with 0 goes back to a year after first seen;
    /// returns the tokens as they are now.
    pub async fn set_claude_token_expiry(
        &self,
        name: String,
        expires_ms: i64,
    ) -> Result<Vec<ClaudeTokenInfo>, CoreError> {
        let req = SetClaudeTokenExpiryRequest { name, expires_ms };
        let r = self
            .client
            .clone()
            .set_claude_token_expiry(req)
            .await?;
        Ok(r.into_inner().tokens.into_iter().map(claude_token).collect())
    }

    /// Sets a token's default model (ADR-0079), empty to clear; returns the tokens as they
    /// are now.
    pub async fn set_claude_token_model(&self, name: String, model: String) -> Result<Vec<ClaudeTokenInfo>, CoreError> {
        let req = SetClaudeTokenModelRequest { name, model };
        let r = self.client.clone().set_claude_token_model(req).await?;
        Ok(r.into_inner().tokens.into_iter().map(claude_token).collect())
    }

    /// The models a Claude token's account can use (ADR-0093), newest first; an empty name
    /// for the first account this client may see. Build a picker with [`models::model_choices`].
    pub async fn list_models(&self, claude_token: String) -> Result<Vec<models::ModelInfo>, CoreError> {
        let r = self.client.clone().list_models(ListModelsRequest { claude_token }).await?;
        Ok(r.into_inner().models.into_iter().map(Into::into).collect())
    }

    /// Sets the token a node's spawned sessions run under when none is picked; empty for
    /// the node's own login.
    pub async fn set_default_claude_token(&self, node_id: String, name: String) -> Result<(), CoreError> {
        let req = SetDefaultClaudeTokenRequest { node_id, name };
        self.client
            .clone()
            .set_default_claude_token(req)
            .await?;
        Ok(())
    }

    /// Has the hub post notifications to a UnifiedPush endpoint (ADR-0026).
    pub async fn register_push(&self, endpoint: String) -> Result<(), CoreError> {
        let req = RegisterPushRequest {
            endpoint,
            unregister: false,
        };
        self.client.clone().register_push(req).await?;
        Ok(())
    }

    pub async fn unregister_push(&self, endpoint: String) -> Result<(), CoreError> {
        let req = RegisterPushRequest {
            endpoint,
            unregister: true,
        };
        self.client.clone().register_push(req).await?;
        Ok(())
    }

    /// Sends an HTTP request to one of a node's local services through the hub (ADR-0052)
    /// and returns the answer once its head arrives; its body follows through
    /// [`ServiceResponse::read`]. `path` starts with `/` and carries the query. The hub
    /// drops `Host` and the hop-by-hop headers.
    pub async fn service_request(
        &self,
        node_id: String,
        service: String,
        method: String,
        path: String,
        headers: Vec<HeaderInfo>,
        body: Option<Vec<u8>>,
    ) -> Result<Arc<ServiceResponse>, CoreError> {
        let head = saarthi_proto::node::v1::ServiceRequestHead {
            service,
            method,
            path,
            headers: headers
                .into_iter()
                .map(|h| saarthi_proto::node::v1::HttpHeader {
                    name: h.name,
                    value: h.value.into_bytes(),
                })
                .collect(),
            has_body: body.is_some(),
        };
        let mut parts = vec![ServiceRequestPart {
            node_id,
            head: Some(head),
            body: Vec::new(),
        }];
        for piece in body.unwrap_or_default().chunks(SERVICE_PIECE) {
            parts.push(ServiceRequestPart {
                body: piece.to_vec(),
                ..Default::default()
            });
        }
        let mut stream = self
            .client
            .clone()
            .service_request(tokio_stream::iter(parts))
            .await?
            .into_inner();
        let head = stream
            .message()
            .await?
            .and_then(|m| m.head)
            .ok_or_else(|| CoreError::Hub {
                reason: "the service's answer came without its head".into(),
            })?;
        let (stop, _) = watch::channel(false);
        Ok(Arc::new(ServiceResponse {
            status: head.status,
            headers: head
                .headers
                .into_iter()
                .map(|h| HeaderInfo {
                    name: h.name,
                    value: String::from_utf8_lossy(&h.value).into_owned(),
                })
                .collect(),
            body: tokio::sync::Mutex::new(Some(stream)),
            stop,
        }))
    }

    /// A shell on a node (ADR-0054), `cols` by `rows`: a new one, or with `shell_id` one its
    /// holder keeps (ADR-0078). Its output goes to the listener until it ends or the stream
    /// drops; the handle takes what is typed.
    pub async fn terminal(
        &self,
        node_id: String,
        shell_id: String,
        cols: u32,
        rows: u32,
        width_px: u32,
        height_px: u32,
        listener: Arc<dyn TerminalListener>,
    ) -> Result<Arc<TerminalHandle>, CoreError> {
        let (up, up_rx) = tokio::sync::mpsc::unbounded_channel();
        let size = saarthi_proto::node::v1::TerminalIn { cols, rows, ..Default::default() };
        let _ = up.send(TerminalUp { node_id, r#in: Some(size), shell_id });
        // The hub opens the shell at the first message's cells; the pixels follow as a
        // resize, which the hub passes on as it is.
        if width_px > 0 && height_px > 0 {
            let px = saarthi_proto::node::v1::TerminalIn { cols, rows, width_px, height_px, ..Default::default() };
            let _ = up.send(TerminalUp { node_id: String::new(), r#in: Some(px), shell_id: String::new() });
        }
        let mut stream = self
            .client
            .clone()
            .terminal(tokio_stream::wrappers::UnboundedReceiverStream::new(up_rx))
            .await?
            .into_inner();
        tokio::spawn(async move {
            loop {
                match stream.message().await {
                    Ok(Some(m)) => {
                        if !m.shell_id.is_empty() {
                            listener.on_attached(m.shell_id);
                        }
                        if !m.output.is_empty() {
                            listener.on_output(m.output);
                        }
                        if !m.ended.is_empty() {
                            return listener.on_ended(m.ended);
                        }
                    }
                    Ok(None) => return listener.on_dropped("the terminal's stream closed".into()),
                    Err(s) => return listener.on_dropped(s.message().to_string()),
                }
            }
        });
        Ok(Arc::new(TerminalHandle { up: std::sync::Mutex::new(Some(up)) }))
    }

    /// The shells a node's holder keeps (ADR-0078), oldest first.
    pub async fn shells(&self, node_id: String) -> Result<Vec<ShellInfo>, CoreError> {
        let r = self.client.clone().list_shells(ListShellsRequest { node_id }).await?.into_inner();
        Ok(r.shells
            .into_iter()
            .map(|s| ShellInfo { id: s.id, started_ms: s.started_ms, clients: s.clients, cols: s.cols, rows: s.rows, title: s.title })
            .collect())
    }

    /// Ends a shell a node's holder keeps; every client attached is told.
    pub async fn kill_shell(&self, node_id: String, shell_id: String) -> Result<String, CoreError> {
        let r = self.client.clone().kill_shell(KillShellRequest { node_id, shell_id }).await?.into_inner();
        if !r.ok {
            return Err(CoreError::Refused { reason: r.error });
        }
        Ok(r.note)
    }

    /// The notebooks a node's `yajna` service answers for, from yajna's
    /// `/api/notebooks`; the node starts the service if it is not running.
    pub async fn notebooks(&self, node_id: String) -> Result<Vec<NotebookInfo>, CoreError> {
        let r = self
            .service_request(
                node_id.clone(),
                "yajna".into(),
                "GET".into(),
                "/api/notebooks".into(),
                Vec::new(),
                None,
            )
            .await?;
        let mut body = Vec::new();
        while let Some(piece) = r.read().await? {
            body.extend(piece);
        }
        if r.status != 200 {
            return Err(CoreError::Refused {
                reason: format!(
                    "yajna answered {}: {}",
                    r.status,
                    String::from_utf8_lossy(&body).trim()
                ),
            });
        }
        notebooks(&node_id, &body)
    }

    /// Calls the listener with every change to nodes, sessions and pending requests until
    /// the subscription is cancelled. List first, then watch.
    pub async fn watch(
        &self,
        listener: Arc<dyn WatchListener>,
    ) -> Result<Arc<Subscription>, CoreError> {
        let mut stream = self
            .client
            .clone()
            .watch(WatchRequest::default())
            .await?
            .into_inner();
        let (stop, mut stopped) = watch::channel(false);
        tokio::spawn(async move {
            loop {
                tokio::select! {
                    _ = stopped.changed() => return,
                    msg = stream.message() => match msg {
                        Ok(Some(u)) => {
                            if let Some(c) = u.body.and_then(change) {
                                listener.on_change(c);
                            }
                        }
                        Ok(None) => return listener.on_error("the hub closed the stream".into()),
                        Err(s) => return listener.on_error(s.message().to_string()),
                    },
                }
            }
        });
        Ok(Arc::new(Subscription { stop }))
    }

    /// Holds the hub's notifications stream (ADR-0075): while held, the hub sends this
    /// client's notifications here instead of to its UnifiedPush endpoints.
    pub async fn notifications(
        &self,
        listener: Arc<dyn NotificationListener>,
    ) -> Result<Arc<Subscription>, CoreError> {
        let mut stream = self
            .client
            .clone()
            .notifications(NotificationsRequest {})
            .await?
            .into_inner();
        let (stop, mut stopped) = watch::channel(false);
        tokio::spawn(async move {
            loop {
                tokio::select! {
                    _ = stopped.changed() => return,
                    msg = stream.message() => match msg {
                        Ok(Some(n)) if n.push_json.is_empty() => listener.on_beat(),
                        Ok(Some(n)) => listener.on_notification(n.push_json),
                        Ok(None) => return listener.on_error("the hub closed the stream".into()),
                        Err(s) => return listener.on_error(s.message().to_string()),
                    },
                }
            }
        });
        Ok(Arc::new(Subscription { stop }))
    }

    /// Calls the listener with a session's conversation after `after_seq`: what is stored,
    /// then what happens, until the subscription is cancelled. `totals` seeds the usage
    /// state when resuming after a cached part, so the next turn's line counts only its own
    /// tokens.
    ///
    /// With `after_seq` 0 and `tail` above 0 it starts with only the last `tail` transcript
    /// lines; [`Hub::older`] pages in what came before.
    pub async fn stream_session(
        &self,
        node_id: String,
        session_id: String,
        after_seq: u64,
        tail: u32,
        totals: Vec<ModelTotals>,
        listener: Arc<dyn SessionListener>,
    ) -> Result<Arc<Subscription>, CoreError> {
        let paged = after_seq == 0 && tail > 0;
        let req = StreamSessionRequest {
            node_id,
            session_id,
            after_seq,
            tail,
            before_seq: 0,
        };
        let mut stream = self
            .client
            .clone()
            .stream_session(req)
            .await?
            .into_inner();
        let (stop, mut stopped) = watch::channel(false);
        tokio::spawn(async move {
            let mut conversation = if paged { Conversation::paged() } else { Conversation::seeded(totals) };
            loop {
                tokio::select! {
                    _ = stopped.changed() => return,
                    msg = stream.message() => match msg {
                        Ok(Some(e)) => {
                            let items = conversation.push(&e);
                            if !items.is_empty() {
                                listener.on_items(items, e.seq);
                            }
                            if let Some(totals) = conversation.take_totals() {
                                listener.on_usage(totals);
                            }
                            if let Some(context) = conversation.take_context() {
                                listener.on_context(context);
                            }
                            if let Some(queued) = conversation.take_queue() {
                                listener.on_queue(queued);
                            }
                            if let Some(model) = conversation.take_model() {
                                listener.on_model(model);
                            }
                        }
                        Ok(None) => return listener.on_error("the hub closed the stream".into()),
                        Err(s) => return listener.on_error(s.message().to_string()),
                    },
                }
            }
        });
        Ok(Arc::new(Subscription { stop }))
    }
}

impl Hub {
    async fn resolve(
        &self,
        node_id: String,
        pending_id: String,
        decision: Decision,
    ) -> Result<String, CoreError> {
        let req = ResolveRequest {
            node_id,
            resolution: Some(ev::Resolution {
                pending_id,
                decision: Some(decision),
            }),
        };
        outcome(
            self.client
                .clone()
                .resolve(req)
                .await?
                .into_inner(),
        )
    }
}

/// The size of the pieces a request body is sent in.
const SERVICE_PIECE: usize = 1 << 20;

/// yajna's `/api/notebooks` answer: `{"notebooks": [{namespace, path, shape, url}]}`.
fn notebooks(node_id: &str, body: &[u8]) -> Result<Vec<NotebookInfo>, CoreError> {
    let bad = |why: &str| CoreError::Refused {
        reason: format!("yajna's notebook list is not what this app reads: {why}"),
    };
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

fn outcome(r: CommandResponse) -> Result<String, CoreError> {
    if r.ok {
        Ok(r.note)
    } else {
        Err(CoreError::Refused { reason: r.error })
    }
}

/// A model id as people say it: "Opus 5.5" for `claude-opus-5-5`.
#[uniffi::export]
pub fn model_name(id: String) -> String {
    model_label(&id)
}

/// What the app's demo shows (phase PHS-20261117-f22kxe item 13): a node, a session on it
/// and its conversation, from a recorded session.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct Demo {
    pub node: NodeInfo,
    pub session: SessionInfo,
    pub items: Vec<Item>,
    pub usage: Vec<ModelTotals>,
}

/// The demo from a recording: `{"node": name, "session": {id, cwd, title, git_branch},
/// "events": [{seq, time_ms, source, kind, payload}]}`, its events read as a stream of the
/// session would be and moved in time so it ended a few minutes before `now_ms`.
#[uniffi::export]
pub fn demo(recording: String, now_ms: i64) -> Result<Demo, CoreError> {
    let bad = |what: &str| CoreError::Hub { reason: format!("the demo recording {what}") };
    let v: Value = serde_json::from_str(&recording).map_err(|e| bad(&format!("is not JSON: {e}")))?;
    let events = v["events"].as_array().ok_or_else(|| bad("has no events"))?;
    let last = events.iter().filter_map(|e| e["time_ms"].as_i64()).max().unwrap_or(now_ms);
    let shift = now_ms - 5 * 60_000 - last;
    let mut conversation = Conversation::default();
    let mut items = Vec::new();
    let mut first = i64::MAX;
    for e in events {
        let time_ms = e["time_ms"].as_i64().unwrap_or(last) + shift;
        first = first.min(time_ms);
        let event = ev::Event {
            seq: e["seq"].as_u64().unwrap_or_default(),
            time_ms,
            source: ev::EventSource::from_str_name(e["source"].as_str().unwrap_or_default()).unwrap_or_default().into(),
            kind: e["kind"].as_str().unwrap_or_default().into(),
            payload_json: e["payload"].as_str().unwrap_or_default().into(),
            ..Default::default()
        };
        for mut item in conversation.push(&event) {
            item.time_ms += shift;
            items.push(item);
        }
    }
    let s = &v["session"];
    let text = |k: &str| s[k].as_str().unwrap_or_default().to_string();
    let session = session(ev::Session {
        node_id: "demo".into(),
        id: text("id"),
        cwd: text("cwd"),
        title: text("title"),
        title_source: "ai".into(),
        git_branch: text("git_branch"),
        launch: ev::Launch::Spawned.into(),
        status: ev::SessionStatus::Idle.into(),
        // as a session started from the app would show it
        permission_mode: "acceptEdits".into(),
        started_ms: if first == i64::MAX { now_ms } else { first },
        last_reply: items.iter().rev().find(|i| i.role == Role::Assistant).map(|i| i.text.clone()).unwrap_or_default(),
        ..Default::default()
    });
    let node = node(Node {
        id: "demo".into(),
        name: v["node"].as_str().unwrap_or("demo").into(),
        version: core_version(),
        connected: true,
        last_seen_ms: now_ms,
        ..Default::default()
    });
    let usage = conversation.take_totals().unwrap_or_default();
    Ok(Demo { node, session, items, usage })
}

fn node(n: Node) -> NodeInfo {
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
                name: p.name,
                description: p.description,
                sandboxed: p.sandboxed,
            })
            .collect(),
        default_claude_token: n.default_claude_token,
        services: n.services,
        terminal: n.terminal,
        tailnet: n.tailnet,
        app: n.app,
    }
}

fn claude_token(t: ClaudeToken) -> ClaudeTokenInfo {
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

fn history_item(h: SessionHistory) -> HistoryItem {
    const TITLE_CHARS: usize = 300;
    let title = h
        .opening
        .iter()
        .flat_map(conversation::items)
        .find(|i| i.role == Role::User)
        .map(|i| i.text.chars().take(TITLE_CHARS).collect())
        .unwrap_or_default();
    let totals = conversation::totals(&h.usage_json);
    HistoryItem {
        session: session(h.session.unwrap_or_default()),
        title,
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

fn session(s: ev::Session) -> SessionInfo {
    SessionInfo {
        busy: s.status() == ev::SessionStatus::Busy,
        wrapped: s.launch() == ev::Launch::Wrapper,
        spawned: s.launch() == ev::Launch::Spawned,
        node_id: s.node_id,
        id: s.id,
        cwd: s.cwd,
        pid: s.pid,
        started_ms: s.started_ms,
        ended_ms: s.ended_ms,
        profile: s.profile,
        claude_token: s.claude_token,
        title: s.title,
        title_source: s.title_source,
        git_branch: s.git_branch,
        last_reply: s.last_reply,
        parent_id: s.parent_id,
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
    }
}

fn pending(node_id: String, p: ev::PendingRequest) -> PendingInfo {
    let input: Value = serde_json::from_str(&p.tool_input_json).unwrap_or_default();
    let questions = lists::questions(&input);
    PendingInfo {
        summary: conversation::key_input(&input).unwrap_or_default(),
        node_id,
        id: p.id,
        session_id: p.session_id,
        tool_name: p.tool_name,
        tool_input_json: p.tool_input_json,
        questions,
        created_ms: p.created_ms,
    }
}

fn change(body: update::Body) -> Option<Change> {
    Some(match body {
        update::Body::Node(n) => Change::Node { node: node(n) },
        update::Body::Session(s) => Change::Session {
            session: session(s),
        },
        update::Body::Pending(p) => Change::PendingOpened {
            pending: pending(p.node_id, p.request?),
        },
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
    fn a_call_an_older_hub_lacks_says_so_instead_of_nothing() {
        let e = CoreError::from(tonic::Status::unimplemented(""));
        assert!(matches!(&e, CoreError::Hub { reason } if reason.contains("older than this app")), "{e:?}");
    }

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

    fn user(seq: u64, content: serde_json::Value, meta: bool) -> ev::Event {
        ev::Event {
            seq,
            source: ev::EventSource::Transcript.into(),
            kind: "user".into(),
            payload_json: serde_json::json!({"isMeta": meta, "message": {"role": "user", "content": content}})
                .to_string(),
            ..Default::default()
        }
    }

    #[test]
    fn a_history_row_takes_the_first_typed_prompt_and_sums_the_usage() {
        let h = SessionHistory {
            session: Some(ev::Session {
                id: "s1".into(),
                ..Default::default()
            }),
            opening: vec![
                user(1, "<command-name>/model</command-name>".into(), false),
                user(2, "Base directory for this skill: /x".into(), true),
                user(3, "fix the flaky test\nin crates/hub".into(), false),
                user(4, "and another".into(), false),
            ],
            usage_json: serde_json::json!({
                "claude-haiku-4-5": {"input_tokens": 1000, "output_tokens": 200},
                "claude-sonnet-4-5": {"input_tokens": 10, "output_tokens": 5},
            })
            .to_string(),
        };
        let item = history_item(h);
        assert_eq!(item.title, "fix the flaky test\nin crates/hub");
        assert_eq!((item.input_tokens, item.output_tokens), (1010, 205));
        assert!(item.cost_usd > 0.0);

        let empty = history_item(SessionHistory::default());
        assert_eq!((empty.title.as_str(), empty.cost_usd), ("", 0.0));
    }
}
