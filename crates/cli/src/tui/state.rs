//! What the dashboard shows and where the cursor is: the hub's nodes, live sessions, held
//! requests and Claude accounts, kept current from `Watch`, the session open full screen,
//! and the mode the keyboard is in. No I/O here; keys become [`Action`]s the event loop
//! carries out.

use std::cell::Cell;
use std::collections::{BTreeSet, HashMap, HashSet};

use saarthi_core::lists::SessionsFilter;
use saarthi_core::models::{ModelChoice, ModelInfo};
use saarthi_core::{HealthPoint, HistoryItem, SearchHit};
use saarthi_proto::control::v1::{ClaudeToken, Node, update};
use saarthi_proto::event::v1::{BackgroundTask, PendingKind, PendingRequest, Session, SessionStatus};
use saarthi_proto::event::v2::Caps;

/// Permission modes offered: claude's `--permission-mode` values, empty for the user's.
pub const MODES: [(&str, &str); 5] =
    [("ask", ""), ("accept edits", "acceptEdits"), ("plan", "plan"), ("auto", "auto"), ("bypass", "bypassPermissions")];

/// What Shift+Tab cycles through in Claude Code's terminal, in order (EXP-20261209-m72qhj).
pub const MODE_CYCLE: [&str; 4] = ["acceptEdits", "plan", "auto", "default"];

/// A permission mode as Claude Code's terminal says it, with its mark.
pub fn mode_label(mode: &str) -> Option<(&'static str, &'static str)> {
    Some(match mode {
        "default" => ("⏵", "ask before edits"),
        "acceptEdits" => ("⏵⏵", "accept edits on"),
        "plan" => ("⏸", "plan mode on"),
        "auto" => ("⏵⏵", "auto mode on"),
        "bypassPermissions" => ("⏵⏵", "bypass permissions on"),
        _ => return None,
    })
}

/// The app's places, as tabs along the top: the agents (home), the history of ended
/// sessions, the machines and the Claude accounts.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Tab {
    #[default]
    Agents,
    History,
    Machines,
    Accounts,
    Stats,
}

impl Tab {
    pub const ALL: [Tab; 5] = [Tab::Agents, Tab::History, Tab::Machines, Tab::Accounts, Tab::Stats];

    pub fn label(self) -> &'static str {
        match self {
            Tab::Agents => "Agents",
            Tab::History => "History",
            Tab::Machines => "Machines",
            Tab::Accounts => "Accounts",
            Tab::Stats => "Stats",
        }
    }
}

/// A line of the agents list: a section's heading, a request waiting for the person, or a
/// live session.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Row {
    /// "waiting for you", "working", "ready", and how many are under it.
    Section(&'static str, usize),
    Waiting(String, String),
    Session(String, String),
}

/// One question of an AskUserQuestion, as the core reads it (phase item 6).
pub use saarthi_core::Question;

#[derive(Clone, Debug, PartialEq)]
pub struct NewForm {
    pub node: usize,
    pub cwd: String,
    pub prompt: String,
    pub model: usize,
    pub mode: usize,
    /// 0 the node's default, then each account, then the node's own login; for a fork,
    /// [`State::resume_choices`].
    pub account: usize,
    pub field: usize,
    /// The session this forks (ADR-0087); None for a new session.
    pub fork: Option<ForkOf>,
}

/// The session a form forks: its node, id and directory.
#[derive(Clone, Debug, PartialEq)]
pub struct ForkOf {
    pub node: String,
    pub session: String,
    pub cwd: String,
}

pub const FORM_FIELDS: usize = 6;

#[derive(Clone, Debug, PartialEq)]
pub enum Mode {
    Normal,
    /// Every key, the screen's first (phase PHS-20261214-rk9bm8 item 6), scrolled `scroll`
    /// lines down.
    Help {
        scroll: u16,
    },
    /// A line of text for `purpose`.
    Input {
        purpose: Purpose,
        text: String,
    },
    /// Kill a session, once confirmed.
    ConfirmKill {
        node: String,
        session: String,
    },
    Answer {
        node: String,
        pending: String,
        questions: Vec<Question>,
        at: usize,
        /// On an option, or one past the last: the person's own answer.
        cursor: usize,
        picks: Vec<BTreeSet<usize>>,
        /// What the person typed as their own answer to each question.
        own: Vec<String>,
    },
    New(NewForm),
    /// The model an open session replies with, picked from [`State::session_choices`], and
    /// its thinking effort from the efforts that model takes (item 29, ADR-0093).
    Model {
        node: String,
        session: String,
        at: usize,
        effort: usize,
    },
    /// The hub's account an open session runs under, picked from its tokens (ADR-0086).
    Account {
        node: String,
        session: String,
        at: usize,
    },
    /// Resume an ended session (phase item 9): under one of `resume_choices`, with a prompt or
    /// idle.
    Resume {
        node: String,
        session: String,
        account: usize,
        prompt: String,
    },
    /// The Agents tab's filter, or with `history` the History tab's, a field of
    /// [`FILTER_FIELDS`] under the cursor; with `pick`, its values listed to pick one from
    /// (item 14). Each change applies at once.
    Filter {
        field: usize,
        history: bool,
        pick: Option<Pick>,
    },
    /// A machine's default account, picked from `default_choices` (phase item 10).
    DefaultAccount {
        node: String,
        at: usize,
    },
    /// An account's default model, from [`State::model_choices`] (ADR-0093).
    AccountModel {
        name: String,
        at: usize,
    },
    /// Delete an ended session from the hub, once confirmed.
    ConfirmDelete {
        node: String,
        session: String,
    },
    /// The open session's background shells, one under the cursor (phase item 17).
    Tasks {
        node: String,
        session: String,
        at: usize,
    },
    /// What a background shell wrote, its end; `back` lines scrolled up from the end.
    Output {
        node: String,
        session: String,
        task: String,
        text: String,
        truncated: bool,
        back: usize,
    },
    /// Lines being selected to copy (item 13): a snapshot of what was in view as plain text,
    /// from `anchor` to the cursor `at`; `back` is where Esc or the copy returns.
    Select {
        title: String,
        lines: Vec<String>,
        anchor: usize,
        at: usize,
        back: Box<Mode>,
    },
}

/// A filter field's values, narrowed by what is typed (item 14): stepping through them with
/// ←→ was fine for three machines and hopeless for forty repositories.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Pick {
    pub query: String,
    /// Among the values the query keeps.
    pub at: usize,
}

/// A filter value as the picker lists it: what it sets, what it shows, and on the Agents tab
/// how many sessions it keeps.
pub type FilterChoice = (String, String, Option<usize>);

/// A session's tokens by the accounts that served it: the account, tokens in (the cache
/// included) and out.
pub type AccountUsage = Vec<(String, u64, u64)>;

/// A session open full screen (ADR-0083): its conversation comes from the core's view,
/// which the event loop holds; this is where the person is in it.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Screen {
    pub node: String,
    pub session: String,
    /// How many rows the view had at its last change.
    pub rows: usize,
    /// The row the cursor is on.
    pub cursor: usize,
    /// At the end, following what arrives.
    pub follow: bool,
    /// Rows shown whole, by key: a tool's output and detail, thinking, a compaction's summary.
    pub expanded: HashSet<String>,
    /// Where the drawing starts: a row and a line within it, so a row taller than the window
    /// scrolls line by line. The drawing keeps them, moving them to keep the cursor in sight.
    pub top_row: Cell<usize>,
    pub top_line: Cell<usize>,
    /// Lines to scroll at the next drawing, through the row under the cursor.
    pub scroll: Cell<isize>,
    /// Whether the cursor's row goes on above the window's top, or below its bottom, as last
    /// drawn: then ↑ or ↓ scroll through it before moving to the next row.
    pub above: Cell<bool>,
    pub below: Cell<bool>,
    /// A question Claude asked that its transcript shows unanswered (item 26), whether or not
    /// the hub holds its hook: shown in the box, and answered from here for a session under
    /// `saarthi run` by typing into Claude Code's dialog (item 27).
    pub open_question: Option<Vec<Question>>,
    /// The prompt being typed, in the box at the bottom (as in Claude Code).
    pub draft: String,
    /// When the box was last typed in here, and what the hub was last told it holds (item 7).
    pub draft_edited_ms: i64,
    pub draft_saved: String,
    /// In a request's box: 0 allow (or answer), 1 deny.
    pub choice: usize,
    /// What the session's stream last said: the model and effort it replies with, how full
    /// its context is (used, window), what it has cost, and the prompts the node holds for it.
    pub model: Option<(String, String)>,
    pub context: Option<(u64, u64)>,
    pub cost: f64,
    pub queued: Vec<(String, String)>,
}

/// Rows a page key moves.
pub const PAGE_ROWS: usize = 10;

#[derive(Clone, Debug, PartialEq)]
pub enum Purpose {
    Prompt {
        node: String,
        session: String,
    },
    Deny {
        node: String,
        pending: String,
    },
    /// Words to search every session's transcript for.
    Search,
    /// When an account's token expires: `YYYY-MM-DD`, or `clear` for a year after first seen.
    Expiry {
        name: String,
    },
    /// A session's labels (ADR-0088): `key=value` to set, `-key` to take off.
    Labels {
        node: String,
        session: String,
    },
}

/// What the Stats tab groups by, and over how long (ADR-0088).
pub const STATS_BY: [&str; 6] = ["label:project", "account", "model", "node", "directory", "launcher"];
pub const STATS_RANGE: [(&str, i64); 4] = [("7 days", 7), ("30 days", 30), ("90 days", 90), ("all time", 0)];

/// The Stats tab: the hub's answer, and the grouping and period it was asked for.
#[derive(Clone, Debug, Default)]
pub struct StatsView {
    pub data: Option<saarthi_core::StatsInfo>,
    pub by: usize,
    /// Into [`STATS_RANGE`]; 30 days at first.
    pub range: usize,
    pub loading: bool,
    pub error: Option<String>,
    pub asked: bool,
    pub row: usize,
    /// The latest load asked for; an older answer is dropped.
    pub asked_gen: u64,
}

/// Labels to set, and keys to remove.
pub type LabelChanges = (Vec<(String, String)>, Vec<String>);

/// Now, in milliseconds since the epoch.
fn now_ms() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as i64).unwrap_or(0)
}

/// `key=value` words to set and `-key` words to remove; an error names a word that is
/// neither.
pub fn parse_labels(text: &str) -> Result<LabelChanges, String> {
    let (mut set, mut remove) = (Vec::new(), Vec::new());
    for w in text.split_whitespace() {
        if let Some(k) = w.strip_prefix('-') {
            remove.push(k.to_string());
        } else if let Some((k, v)) = w.split_once('=') {
            set.push((k.to_string(), v.to_string()));
        } else {
            return Err(format!("{w:?}: key=value to set, -key to remove"));
        }
    }
    Ok((set, remove))
}

/// What the event loop is asked to do.
#[derive(Clone, Debug, PartialEq)]
pub enum Action {
    Quit,
    Reload,
    Allow {
        node: String,
        pending: String,
    },
    Deny {
        node: String,
        pending: String,
        message: String,
    },
    Answer {
        node: String,
        pending: String,
        answers: Vec<(String, Vec<String>)>,
    },
    Prompt {
        node: String,
        session: String,
        text: String,
    },
    Interrupt {
        node: String,
        session: String,
    },
    Kill {
        node: String,
        session: String,
    },
    Spawn {
        node: String,
        cwd: String,
        prompt: String,
        model: String,
        mode: String,
        token: Option<String>,
    },
    /// Open a session full screen, and close it.
    Open {
        node: String,
        session: String,
    },
    Close,
    /// Enter on a row of the open session: a header folds or opens its turn, another row is
    /// shown whole or folded again.
    Activate {
        row: usize,
    },
    /// The page before what the open session holds.
    Older,
    /// The open session's previous or next prompt of the person's.
    JumpPrompt {
        forward: bool,
    },
    /// A queued prompt delivered now, or dropped.
    Unqueue {
        node: String,
        session: String,
        id: String,
        send: bool,
    },
    SetModel {
        node: String,
        session: String,
        model: String,
        effort: String,
    },
    SetPermissionMode {
        node: String,
        session: String,
        mode: String,
    },
    /// Moves a session to another of the hub's accounts (ADR-0086).
    SwitchAccount {
        node: String,
        session: String,
        account: String,
    },
    /// Sets and removes a session's labels (ADR-0088).
    SetLabels {
        node: String,
        session: String,
        set: Vec<(String, String)>,
        remove: Vec<String>,
    },
    /// The Stats tab's numbers, as it is set.
    StatsLoad,
    /// The open session's prompt, edited in `$EDITOR` (item 7).
    EditDraft,
    /// Forks a session onto node `to`, in `cwd` there (ADR-0087).
    Fork {
        node: String,
        session: String,
        to: String,
        cwd: String,
        prompt: String,
        model: String,
        token: Option<String>,
    },
    /// The history's first page (again), or with `more` the next older one.
    HistoryLoad {
        more: bool,
    },
    Search {
        query: String,
    },
    /// `account` as the core's resume takes it: None for the one it last ran under.
    Resume {
        node: String,
        session: String,
        prompt: String,
        account: Option<String>,
    },
    DeleteSession {
        node: String,
        session: String,
    },
    /// The filter changed: kept for the next run.
    FilterChanged,
    /// A machine's health of the last hour.
    Health {
        node: String,
    },
    SetKeepAwake {
        node: String,
        on: bool,
    },
    /// `name` empty for the machine's own login.
    SetDefaultAccount {
        node: String,
        name: String,
    },
    /// `expires_ms` 0 goes back to a year after the token was first seen.
    SetExpiry {
        name: String,
        expires_ms: i64,
    },
    SetAccountModel {
        name: String,
        model: String,
    },
    /// Fetch what a background shell wrote, and show it.
    TaskOutput {
        node: String,
        session: String,
        task: String,
    },
    /// The open session's question answered, held or not (item 27).
    AnswerQuestion {
        node: String,
        session: String,
        answers: Vec<(String, Vec<String>)>,
    },
    /// Text to the clipboard, by OSC 52 (item 13); `what` says what it was.
    Copy {
        text: String,
        what: String,
    },
    /// The previewed session's latest reply copied, or its conversation selected from.
    CopyPreview,
    SelectPreview,
    /// The open session's row copied, or its conversation selected from that row.
    CopyRow {
        row: usize,
    },
    SelectFrom {
        row: usize,
    },
    StopTask {
        node: String,
        session: String,
        task: String,
    },
}

#[derive(Default)]
pub struct State {
    /// Each account's models as the hub lists them (ADR-0093), by account; empty until they
    /// come, and then the pickers offer the aliases only.
    pub models: std::collections::BTreeMap<String, Vec<ModelInfo>>,
    pub hub: String,
    pub linked: bool,
    pub nodes: HashMap<String, Node>,
    pub sessions: HashMap<(String, String), Session>,
    pub pending: Vec<(String, PendingRequest)>,
    pub tokens: Vec<ClaudeToken>,
    pub tab: Tab,
    pub row: usize,
    pub waiting: usize,
    pub mode: Option<Mode>,
    /// The last outcome, and whether it was an error, and when it was said.
    pub status: Option<(String, bool)>,
    pub status_ms: i64,
    pub screen: Option<Screen>,
    pub history: History,
    /// The machine and the account under the cursor on their tabs (phase item 10).
    pub machine_row: usize,
    /// What the Agents tab shows (phase item 11), as the app's Home filters; this client's
    /// own launcher name, as the hub said it, for "by you".
    pub filter: SessionsFilter,
    pub you: String,
    pub account_row: usize,
    /// Each machine's health samples of the last hour, as last fetched.
    pub health: HashMap<String, Vec<HealthPoint>>,
    /// Where the person is, east of UTC in seconds, for the history's days.
    pub offset_s: i32,
    pub stats: StatsView,
    /// The Agents tab's preview pane hidden (`v`, phase PHS-20261214-rk9bm8 item 5).
    pub no_preview: bool,
    /// The preview has the keys (Tab, item 12): ↑↓ scroll it; lines scrolled up from its
    /// end, 0 following it; and the furthest it scrolls, as last drawn.
    pub preview_focus: bool,
    pub preview_back: Cell<usize>,
    pub preview_max: Cell<usize>,
    /// Whether the window had room for the preview, as last drawn: none is followed, and Tab
    /// gives it no keys, when it is not shown (pre-review T13).
    pub preview_shown: Cell<bool>,
    /// The previewed session's tokens by the accounts that served it, in and out (item 21).
    pub preview_usage: Option<((String, String), AccountUsage)>,
    /// When a shell's output shown in full was last fetched.
    pub output_fetched_ms: i64,
    /// The shell whose output is being fetched, off the event loop (item 10): its answer opens
    /// or moves the output only while the person still waits for it; one fetch at a time.
    pub output_asked: Option<(String, String, String)>,
    /// Background shells' commands shown whole rather than folded (`e`, item 11).
    pub shell_whole: bool,
    /// When `r` asked for everything again, until it came (a spinner on the status line).
    pub reloading_since: Option<i64>,
    /// What the shell under the sheet's cursor wrote, shown in its detail pane (item 28): the
    /// shell, its output's end, when it was fetched, and the shell being fetched now.
    pub sheet_output: Option<((String, String, String), String)>,
    pub sheet_fetched_ms: i64,
    pub sheet_asked: Option<(String, String, String)>,
    /// The shells sheet's detail pane has the keys (→ or l), scrolled this many lines.
    pub sheet_focus: bool,
    pub sheet_scroll: Cell<usize>,
    /// The furthest the keys window scrolls, as last drawn: a scroll is kept within it, so
    /// ↑ answers at once after End or PgDn past the bottom (pre-review T11).
    pub help_max: Cell<u16>,
    /// The new-session form's draft prompt as the hub keeps it for this person (item 7), what
    /// it was last told, and when the form's prompt was last typed in here.
    pub new_draft: String,
    pub new_draft_saved: String,
    pub new_draft_edited_ms: i64,
}

/// The History tab (phase item 9): the sessions the hub pages out, newest first, by day, or a
/// search's hits; on one machine or all.
#[derive(Clone, Debug, Default)]
pub struct History {
    pub items: Vec<HistoryItem>,
    /// A full page came back, so an older one may follow.
    pub more: bool,
    pub loading: bool,
    /// Asked for at least once.
    pub asked: bool,
    pub error: Option<String>,
    /// What it shows (phase PHS-20261214-rk9bm8 item 9): the machine, launcher and label go
    /// to the hub with each page, the repository is kept here.
    pub filter: SessionsFilter,
    /// The pages by day as listed, worked out when they change, not at each key and frame.
    pub days: Vec<saarthi_core::lists::HistoryDay>,
    /// The latest load or search asked for; an answer to an older one is dropped.
    pub asked_gen: u64,
    /// What was searched for; empty for the pages.
    pub query: String,
    pub hits: Vec<SearchHit>,
    /// The session under the cursor, among those listed.
    pub row: usize,
}

/// A session the History tab lists, as the cursor moves over them.
#[derive(Clone, Debug, PartialEq)]
pub struct Listed {
    pub node: String,
    pub session: String,
    pub ended: bool,
    pub cwd: String,
    /// Whether it can be resumed, and forked, from here.
    pub resume: bool,
    pub fork: bool,
}

impl State {
    pub fn new(hub: &str) -> Self {
        Self { hub: hub.to_string(), mode: Some(Mode::Normal), ..Default::default() }
    }

    pub fn mode(&self) -> &Mode {
        self.mode.as_ref().unwrap_or(&Mode::Normal)
    }

    /// Everything at once, after (re)connecting.
    pub fn load(
        &mut self,
        nodes: Vec<Node>,
        sessions: Vec<Session>,
        pending: Vec<(String, PendingRequest)>,
        tokens: Vec<ClaudeToken>,
    ) {
        self.nodes = nodes.into_iter().map(|n| (n.id.clone(), n)).collect();
        self.sessions = sessions
            .into_iter()
            .filter(|s| s.ended_ms.is_none())
            .map(|s| ((s.node_id.clone(), s.id.clone()), s))
            .collect();
        self.pending = pending;
        self.tokens = tokens;
        self.linked = true;
        self.clamp();
    }

    pub fn apply(&mut self, body: update::Body) {
        match body {
            update::Body::Node(n) => {
                self.nodes.insert(n.id.clone(), n);
            }
            update::Body::Draft(d) => self.apply_draft(d, now_ms()),
            update::Body::Session(s) => {
                let key = (s.node_id.clone(), s.id.clone());
                if s.ended_ms.is_some() {
                    self.sessions.remove(&key);
                } else {
                    self.sessions.insert(key, s);
                }
            }
            update::Body::Pending(p) => {
                if let Some(r) = p.request {
                    self.pending.retain(|(n, q)| !(n == &p.node_id && q.id == r.id));
                    self.pending.push((p.node_id, r));
                }
            }
            update::Body::PendingClosed(c) => {
                if let Some(closed) = c.closed {
                    self.pending.retain(|(n, q)| !(n == &c.node_id && q.id == closed.pending_id));
                    // An answer screen for a request that went away has nothing to answer.
                    if let Mode::Answer { node, pending, .. } = self.mode()
                        && node == &c.node_id
                        && pending == &closed.pending_id
                    {
                        self.mode = Some(Mode::Normal);
                        self.say("answered elsewhere", false);
                    }
                }
            }
        }
        self.clamp();
    }

    /// Nodes, connected first then by name.
    pub fn sorted_nodes(&self) -> Vec<&Node> {
        let mut nodes: Vec<&Node> = self.nodes.values().collect();
        nodes.sort_by(|a, b| b.connected.cmp(&a.connected).then(a.name.cmp(&b.name)));
        nodes
    }

    /// A node's live sessions, newest first.
    pub fn sessions_of(&self, node: &str) -> Vec<&Session> {
        let mut s: Vec<&Session> = self.sessions.values().filter(|s| s.node_id == node).collect();
        s.sort_by(|a, b| b.started_ms.cmp(&a.started_ms).then(a.id.cmp(&b.id)));
        s
    }

    /// The agents list, as the app's home: what waits for the person first, then the live
    /// sessions at work, then those ready for a prompt, each newest first.
    pub fn rows(&self) -> Vec<Row> {
        let mut rows = Vec::new();
        let waiting: Vec<_> = self
            .waiting()
            .into_iter()
            .filter(|(n, p)| self.shown(n, self.sessions.get(&(n.clone(), p.session_id.clone()))))
            .collect();
        if !waiting.is_empty() {
            rows.push(Row::Section("waiting for you", waiting.len()));
            rows.extend(waiting.iter().map(|(n, p)| Row::Waiting(n.clone(), p.id.clone())));
        }
        let mut live: Vec<&Session> = self.sessions.values().filter(|s| self.shown(&s.node_id, Some(s))).collect();
        live.sort_by(|a, b| b.started_ms.cmp(&a.started_ms).then(a.id.cmp(&b.id)));
        for (label, working) in [("working", true), ("ready", false)] {
            let these: Vec<&&Session> = live.iter().filter(|s| at_work(s) == working).collect();
            if !these.is_empty() {
                rows.push(Row::Section(label, these.len()));
                rows.extend(these.iter().map(|s| Row::Session(s.node_id.clone(), s.id.clone())));
            }
        }
        rows
    }

    /// Whether the filter keeps a session, or a request whose session this client does not
    /// know (None: kept unless the filter needs the session to say), as the app's Home does.
    pub fn shown(&self, node: &str, s: Option<&Session>) -> bool {
        let f = &self.filter;
        if !f.node_id.is_empty() && node != f.node_id {
            return false;
        }
        match s {
            None => f.repo.is_empty() && f.launcher.is_empty() && f.labels.is_empty(),
            Some(s) => {
                saarthi_core::lists::filter_matches(f, &saarthi_core::session_info(s.clone()), self.you.clone(), true)
            }
        }
    }

    /// Each filter field's values, with how many live sessions each would keep: `(value,
    /// label, kept)`; the first of each is "any".
    pub fn filter_choices(&self, field: usize) -> Vec<(String, String, usize)> {
        let live: Vec<&Session> = self.sessions.values().collect();
        let infos: Vec<saarthi_core::SessionInfo> =
            live.iter().map(|s| saarthi_core::session_info((*s).clone())).collect();
        let mut values: Vec<(String, String)> = vec![(String::new(), "any".into())];
        match field {
            0 => values.extend(self.sorted_nodes().iter().map(|n| (n.id.clone(), n.name.clone()))),
            1 => {
                values.extend([
                    (saarthi_core::lists::YOU.to_string(), "you".to_string()),
                    ("node:".into(), "by hand".into()),
                    ("client:".into(), "clients".into()),
                ]);
                let mut by: Vec<String> =
                    infos.iter().map(|s| s.launched_by.clone()).filter(|l| !l.is_empty()).collect();
                by.sort();
                by.dedup();
                values.extend(by.into_iter().map(|l| (l.clone(), saarthi_core::lists::launcher_label(&l, &self.you))));
            }
            2 => {
                let mut repos: Vec<String> = infos
                    .iter()
                    .map(|s| saarthi_core::lists::session_repo(&s.cwd, &s.git_branch))
                    .filter(|r| !r.is_empty())
                    .collect();
                repos.sort();
                repos.dedup();
                values.extend(repos.into_iter().map(|r| (r.clone(), r)));
            }
            _ => {
                let mut labels: Vec<String> =
                    infos.iter().flat_map(|s| s.labels.iter().map(|(k, v)| format!("{k}={v}"))).collect();
                labels.sort();
                labels.dedup();
                values.extend(labels.into_iter().map(|l| (l.clone(), l)));
            }
        }
        values
            .into_iter()
            .map(|(value, label)| {
                let f = with_field(&self.filter, field, &value);
                let kept =
                    infos.iter().filter(|s| saarthi_core::lists::filter_matches(&f, s, self.you.clone(), true)).count();
                (value, label, kept)
            })
            .collect()
    }

    /// The value a filter field has now.
    pub fn filter_value(&self, field: usize) -> String {
        let f = &self.filter;
        match field {
            0 => f.node_id.clone(),
            1 => f.launcher.clone(),
            2 => f.repo.clone(),
            _ => f.labels.iter().next().map(|(k, v)| format!("{k}={v}")).unwrap_or_default(),
        }
    }

    /// Held requests, oldest first: the one waiting longest is on top.
    pub fn waiting(&self) -> Vec<&(String, PendingRequest)> {
        let mut w: Vec<&(String, PendingRequest)> = self.pending.iter().collect();
        w.sort_by_key(|(_, p)| p.created_ms);
        w
    }

    pub fn waiting_for(&self, node: &str, session: &str) -> usize {
        self.pending.iter().filter(|(n, p)| n == node && p.session_id == session).count()
    }

    /// Keeps the cursor on a row it can be on: not a section's heading.
    fn clamp(&mut self) {
        let rows = self.rows();
        self.row = self.row.min(rows.len().saturating_sub(1));
        if matches!(rows.get(self.row), Some(Row::Section(..))) {
            self.row = (self.row + 1..rows.len())
                .find(|i| !matches!(rows[*i], Row::Section(..)))
                .or_else(|| (0..self.row).rev().find(|i| !matches!(rows[*i], Row::Section(..))))
                .unwrap_or(0);
        }
        self.waiting = self.waiting.min(self.pending.len().saturating_sub(1));
    }

    /// Moves the cursor a row, over sections' headings.
    fn step(&mut self, down: bool) {
        let rows = self.rows();
        let next = if down {
            (self.row + 1..rows.len()).find(|i| !matches!(rows[*i], Row::Section(..)))
        } else {
            (0..self.row).rev().find(|i| !matches!(rows[*i], Row::Section(..)))
        };
        if let Some(i) = next {
            self.row = i;
        }
    }

    /// A machine's default account: the hub's accounts, or its own login.
    pub fn default_choices(&self) -> Vec<(String, String)> {
        let mut out: Vec<(String, String)> = self.tokens.iter().map(|t| (t.name.clone(), t.name.clone())).collect();
        out.push(("its own login".into(), String::new()));
        out
    }

    /// The latest value of each of a machine's metrics over the samples fetched: a sample
    /// carries only some (the usage poller's, keep-awake's own).
    pub fn latest_health(&self, node: &str) -> HashMap<String, f64> {
        let mut out = HashMap::new();
        for p in self.health.get(node).into_iter().flatten() {
            for m in &p.metrics {
                out.insert(m.name.clone(), m.value);
            }
        }
        out
    }

    fn machine_key(&mut self, key: Key) -> (Mode, Option<Action>) {
        let nodes: Vec<String> = self.sorted_nodes().iter().map(|n| n.id.clone()).collect();
        let row = self.machine_row.min(nodes.len().saturating_sub(1));
        let moved = match key {
            Key::Up | Key::Char('k') => Some(row.saturating_sub(1)),
            Key::Down | Key::Char('j') => Some((row + 1).min(nodes.len().saturating_sub(1))),
            _ => None,
        };
        if let Some(to) = moved {
            self.machine_row = to;
            // Its health, the first time the cursor comes to it.
            return (
                Mode::Normal,
                nodes.get(to).filter(|n| !self.health.contains_key(*n)).map(|n| Action::Health { node: n.clone() }),
            );
        }
        let Some(node) = nodes.get(row).cloned() else { return (Mode::Normal, None) };
        match key {
            Key::Enter => (Mode::Normal, Some(Action::Health { node })),
            Key::Char('w') => {
                let on = self.latest_health(&node).get("node.keep_awake_enabled") != Some(&1.0);
                (Mode::Normal, Some(Action::SetKeepAwake { node, on }))
            }
            Key::Char('a') => {
                let now = self.nodes.get(&node).map(|n| n.default_claude_token.clone()).unwrap_or_default();
                let at = self.default_choices().iter().position(|c| c.1 == now).unwrap_or(0);
                (Mode::DefaultAccount { node, at }, None)
            }
            _ => (Mode::Normal, None),
        }
    }

    fn account_key(&mut self, key: Key) -> (Mode, Option<Action>) {
        let row = self.account_row.min(self.tokens.len().saturating_sub(1));
        match key {
            Key::Up | Key::Char('k') => self.account_row = row.saturating_sub(1),
            Key::Down | Key::Char('j') => self.account_row = (row + 1).min(self.tokens.len().saturating_sub(1)),
            _ => {}
        }
        let Some(t) = self.tokens.get(row) else { return (Mode::Normal, None) };
        match key {
            Key::Char('e') => {
                let text = if t.expiry_set { day(t.expires_ms) } else { String::new() };
                (Mode::Input { purpose: Purpose::Expiry { name: t.name.clone() }, text }, None)
            }
            Key::Char('m') => {
                let at = self.model_choices(&t.name).iter().position(|c| c.value == t.default_model).unwrap_or(0);
                (Mode::AccountModel { name: t.name.clone(), at }, None)
            }
            _ => (Mode::Normal, None),
        }
    }

    /// The history's first page, or the statistics, the first time their tab shows.
    fn first_history(&mut self) -> Option<Action> {
        if self.tab == Tab::Stats && !self.stats.asked {
            self.stats.asked = true;
            if self.stats.range == 0 && self.stats.by == 0 {
                self.stats.range = 1;
            }
            return Some(Action::StatsLoad);
        }
        (self.tab == Tab::History && !self.history.asked).then(|| {
            self.history.asked = true;
            Action::HistoryLoad { more: false }
        })
    }

    /// The Stats tab: `g` the next grouping, `t` the next period, ↑↓ a group.
    fn stats_key(&mut self, key: Key) -> (Mode, Option<Action>) {
        let st = &mut self.stats;
        let n = st.data.as_ref().map(|d| d.groups.len()).unwrap_or(0);
        match key {
            Key::Up | Key::Char('k') => st.row = st.row.saturating_sub(1),
            Key::Down | Key::Char('j') => st.row = (st.row + 1).min(n.saturating_sub(1)),
            Key::Char('g') => {
                st.by = (st.by + 1) % STATS_BY.len();
                st.row = 0;
                return (Mode::Normal, Some(Action::StatsLoad));
            }
            Key::Char('t') => {
                st.range = (st.range + 1) % STATS_RANGE.len();
                st.row = 0;
                return (Mode::Normal, Some(Action::StatsLoad));
            }
            _ => {}
        }
        (Mode::Normal, None)
    }

    /// A session's labels, as `key=value` words, from the live list or the history.
    pub fn labels_of(&self, node: &str, session: &str) -> String {
        let from_history = || {
            let listed =
                self.history.items.iter().map(|h| &h.session).chain(self.history.hits.iter().map(|h| &h.session));
            listed.into_iter().find(|s| s.node_id == node && s.id == session).map(|s| s.labels.clone())
        };
        let labels = self
            .sessions
            .get(&(node.to_string(), session.to_string()))
            .map(|s| s.labels.clone())
            .or_else(from_history)
            .unwrap_or_default();
        let sorted: std::collections::BTreeMap<_, _> = labels.into_iter().collect();
        sorted.iter().map(|(k, v)| format!("{k}={v}")).collect::<Vec<_>>().join(" ")
    }

    /// Asks for a session's labels to change; the box shows what it has.
    fn labels_input(&self, node: String, session: String) -> Mode {
        Mode::Input { purpose: Purpose::Labels { node, session }, text: String::new() }
    }

    /// The sessions the History tab lists, in its order: a search's hits, else the pages by
    /// day with each copy under what it continues.
    pub fn listed(&self) -> Vec<Listed> {
        let it = |s: &saarthi_core::SessionInfo| Listed {
            node: s.node_id.clone(),
            session: s.id.clone(),
            ended: s.ended_ms.is_some(),
            cwd: s.cwd.clone(),
            resume: s.caps.resume,
            fork: s.caps.fork,
        };
        if !self.history.query.is_empty() {
            return self.history.hits.iter().map(|h| it(&h.session)).collect();
        }
        self.history
            .days
            .iter()
            .flat_map(|d| &d.groups)
            .flat_map(|g| std::iter::once(&g.item).chain(&g.continued))
            .map(|h| it(&h.session))
            .collect()
    }

    fn history_key(&mut self, key: Key) -> (Mode, Option<Action>) {
        let listed = self.listed();
        let h = &mut self.history;
        let at = listed.get(h.row.min(listed.len().saturating_sub(1))).cloned();
        match key {
            Key::Up | Key::Char('k') => h.row = h.row.saturating_sub(1),
            Key::Down | Key::Char('j') => {
                if h.row + 1 < listed.len() {
                    h.row += 1;
                } else if h.query.is_empty() && h.more && !h.loading {
                    return (Mode::Normal, Some(Action::HistoryLoad { more: true }));
                }
            }
            Key::PageUp => h.row = h.row.saturating_sub(PAGE_ROWS),
            Key::PageDown => h.row = (h.row + PAGE_ROWS).min(listed.len().saturating_sub(1)),
            Key::Char('/') => return (Mode::Input { purpose: Purpose::Search, text: h.query.clone() }, None),
            Key::Esc if !h.query.is_empty() => {
                h.query.clear();
                h.hits.clear();
                h.row = 0;
            }
            // The next machine, then all of them again.
            Key::Char('m') => {
                let nodes: Vec<String> = self.sorted_nodes().iter().map(|n| n.id.clone()).collect();
                let i = nodes.iter().position(|n| *n == self.history.filter.node_id).map_or(0, |i| i + 1);
                let to = with_field(&self.history.filter, 0, nodes.get(i).map(String::as_str).unwrap_or_default());
                return (Mode::Normal, self.set_history_filter(to));
            }
            Key::Char('f') => return (Mode::Filter { field: 0, history: true, pick: None }, None),
            Key::Enter => {
                if let Some(l) = at {
                    return (Mode::Normal, Some(Action::Open { node: l.node, session: l.session }));
                }
            }
            Key::Char('R') => match at {
                Some(l) if l.ended && !l.resume => self.say("it cannot be resumed from here", true),
                Some(l) if l.ended => {
                    return (
                        Mode::Resume { node: l.node, session: l.session, account: 0, prompt: String::new() },
                        None,
                    );
                }
                Some(_) => self.say("it is running: open it to prompt it", false),
                None => {}
            },
            // Onto a machine, this or another (ADR-0087).
            Key::Char('F') => match at {
                Some(l) if l.fork => return (self.open_fork(l.node, l.session, l.cwd), None),
                Some(_) => self.say("it cannot be forked from here", true),
                None => {}
            },
            Key::Char('L') => {
                if let Some(l) = at {
                    return (self.labels_input(l.node, l.session), None);
                }
            }
            Key::Char('D') => match at {
                Some(l) if l.ended => return (Mode::ConfirmDelete { node: l.node, session: l.session }, None),
                Some(_) => self.say("only an ended session is deleted: end it first", false),
                None => {}
            },
            _ => {}
        }
        (Mode::Normal, None)
    }

    /// A page of history as the hub sent it: the first replaces what was loaded.
    pub fn history_page(&mut self, page: Vec<HistoryItem>, more: bool) {
        let h = &mut self.history;
        h.loading = false;
        h.error = None;
        if !more {
            h.items.clear();
            h.row = 0;
        }
        h.more = saarthi_core::lists::history_has_more(page.len() as u32);
        h.items.extend(page);
        self.refresh_days();
        if more {
            let n = self.listed().len();
            self.history.row = (self.history.row + 1).min(n.saturating_sub(1));
        }
    }

    /// The History tab's days, from its pages and the repository it keeps to.
    pub fn refresh_days(&mut self) {
        let h = &self.history;
        let items: Vec<HistoryItem> = h
            .items
            .iter()
            .filter(|i| {
                h.filter.repo.is_empty()
                    || saarthi_core::lists::session_repo(&i.session.cwd, &i.session.git_branch) == h.filter.repo
            })
            .cloned()
            .collect();
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_millis() as i64)
            .unwrap_or(0);
        self.history.days = saarthi_core::lists::history_days(items, now, self.offset_s);
        let n = self.listed().len();
        self.history.row = self.history.row.min(n.saturating_sub(1));
    }

    /// Sets the History tab's filter: the repository applies at once to what is loaded, the
    /// rest asks the hub again (or searches again).
    fn set_history_filter(&mut self, to: SessionsFilter) -> Option<Action> {
        let h = &mut self.history;
        let asks = (to.node_id.as_str(), to.launcher.as_str(), &to.labels)
            != (h.filter.node_id.as_str(), h.filter.launcher.as_str(), &h.filter.labels);
        h.filter = to;
        h.row = 0;
        self.refresh_days();
        let h = &self.history;
        match (asks, h.query.is_empty()) {
            (false, _) => None,
            (true, true) => Some(Action::HistoryLoad { more: false }),
            (true, false) => Some(Action::Search { query: h.query.clone() }),
        }
    }

    /// The History filter's choices for a field: every machine; the launchers, repositories
    /// and labels of what is loaded and live, with the usual launcher kinds.
    pub fn history_filter_choices(&self, field: usize) -> Vec<(String, String)> {
        let mut infos: Vec<saarthi_core::SessionInfo> = self.history.items.iter().map(|i| i.session.clone()).collect();
        infos.extend(self.sessions.values().map(|s| saarthi_core::session_info(s.clone())));
        let mut values: Vec<(String, String)> = vec![(String::new(), "any".into())];
        let uniq = |mut v: Vec<String>| {
            v.retain(|x| !x.is_empty());
            v.sort();
            v.dedup();
            v
        };
        match field {
            0 => values.extend(self.sorted_nodes().iter().map(|n| (n.id.clone(), n.name.clone()))),
            1 => {
                values.extend([
                    (saarthi_core::lists::YOU.to_string(), "you".to_string()),
                    ("node:".into(), "by hand".into()),
                    ("client:".into(), "clients".into()),
                ]);
                let by = uniq(infos.iter().map(|s| s.launched_by.clone()).collect());
                values.extend(by.into_iter().map(|l| (l.clone(), saarthi_core::lists::launcher_label(&l, &self.you))));
            }
            2 => values.extend(
                uniq(infos.iter().map(|s| saarthi_core::lists::session_repo(&s.cwd, &s.git_branch)).collect())
                    .into_iter()
                    .map(|r| (r.clone(), r)),
            ),
            _ => values.extend(
                uniq(infos.iter().flat_map(|s| s.labels.iter().map(|(k, v)| format!("{k}={v}"))).collect())
                    .into_iter()
                    .map(|l| (l.clone(), l)),
            ),
        }
        // What is set stays a choice even when nothing loaded has it.
        let now = self.history_filter_value(field);
        if !values.iter().any(|v| v.0 == now) {
            values.push((now.clone(), now));
        }
        values
    }

    pub fn history_filter_value(&self, field: usize) -> String {
        let f = &self.history.filter;
        match field {
            0 => f.node_id.clone(),
            1 => f.launcher.clone(),
            2 => f.repo.clone(),
            _ => f.labels.iter().next().map(|(k, v)| format!("{k}={v}")).unwrap_or_default(),
        }
    }

    /// A filter field's value now, on the Agents tab or with `history` the History tab.
    pub fn filter_field(&self, field: usize, history: bool) -> String {
        if history { self.history_filter_value(field) } else { self.filter_value(field) }
    }

    /// A field's values the query keeps (item 14): "any" first, then those whose name or value
    /// holds every word typed, in any case.
    pub fn picked(&self, field: usize, history: bool, query: &str) -> Vec<FilterChoice> {
        let all: Vec<FilterChoice> = if history {
            self.history_filter_choices(field).into_iter().map(|(v, l)| (v, l, None)).collect()
        } else {
            self.filter_choices(field).into_iter().map(|(v, l, n)| (v, l, Some(n))).collect()
        };
        let words: Vec<String> = query.split_whitespace().map(str::to_lowercase).collect();
        all.into_iter()
            .filter(|(v, l, _)| {
                let hay = format!("{} {}", l.to_lowercase(), v.to_lowercase());
                words.iter().all(|w| hay.contains(w.as_str()))
            })
            .collect()
    }

    /// Sets one field of a tab's filter; what to do next, as the tab needs it.
    fn set_filter_field(&mut self, field: usize, history: bool, value: &str) -> Option<Action> {
        if history {
            let to = with_field(&self.history.filter, field, value);
            return self.set_history_filter(to);
        }
        self.filter = with_field(&self.filter, field, value);
        self.row = 0;
        self.clamp();
        Some(Action::FilterChanged)
    }

    /// The accounts an ended session can be resumed under: as it last ran first.
    pub fn resume_choices(&self) -> Vec<(String, Option<String>)> {
        let mut out = vec![("as it last ran".to_string(), None)];
        out.extend(self.tokens.iter().map(|t| (t.name.clone(), Some(t.name.clone()))));
        out.push(("the machine's own login".into(), Some(String::new())));
        out
    }

    /// A session's background shells, as the hub last said.
    /// A session's background shells: the running first, then the latest started (item 8).
    pub fn tasks(&self, node: &str, session: &str) -> Vec<BackgroundTask> {
        let mut tasks = self
            .sessions
            .get(&(node.to_string(), session.to_string()))
            .map(|s| s.background_tasks.clone())
            .unwrap_or_default();
        tasks.sort_by_key(|t| (t.status != "running", std::cmp::Reverse(t.started_ms)));
        tasks
    }

    /// Shows what a background shell wrote, from its end, as the hub answered; fetched again
    /// for the shell already shown, where it was scrolled to stays.
    /// Lines to select from over what is shown now (item 13), the cursor on `at`.
    pub fn select(&mut self, title: &str, lines: Vec<String>, at: usize) {
        if lines.is_empty() {
            return self.say("nothing to select yet", true);
        }
        let at = at.min(lines.len() - 1);
        let back = Box::new(self.mode.take().unwrap_or(Mode::Normal));
        self.mode = Some(Mode::Select { title: title.to_string(), lines, anchor: at, at, back });
    }

    /// The shell under the sheet's cursor, when its output is to be fetched for the detail pane
    /// (item 28): it is not the one shown, or it runs and three seconds have passed; one fetch
    /// at a time. Taken as asked.
    pub fn due_sheet(&mut self, now_ms: i64) -> Option<(String, String, String)> {
        let Mode::Tasks { node, session, at } = self.mode() else { return None };
        let (node, session, at) = (node.clone(), session.clone(), *at);
        let t = self.tasks(&node, &session).into_iter().nth(at)?;
        let key = (node, session, t.id.clone());
        if self.sheet_asked.is_some() {
            return None;
        }
        let shown = self.sheet_output.as_ref().is_some_and(|(k, _)| *k == key);
        if shown && (t.status != "running" || now_ms - self.sheet_fetched_ms < 3_000) {
            return None;
        }
        self.sheet_asked = Some(key.clone());
        self.sheet_fetched_ms = now_ms;
        Some(key)
    }

    /// A detail fetch's answer: kept for the pane, an error said in its place.
    pub fn sheet_arrived(&mut self, key: (String, String, String), got: Result<(String, bool), String>) {
        if self.sheet_asked.as_ref() == Some(&key) {
            self.sheet_asked = None;
        }
        let text = got.map(|(t, _)| t).unwrap_or_else(|e| format!("its output could not be read: {e}"));
        self.sheet_output = Some((key, text));
    }

    /// A shell's output is being fetched in the background.
    pub fn asked_output(&mut self, node: &str, session: &str, task: &str) {
        self.output_asked = Some((node.to_string(), session.to_string(), task.to_string()));
        self.output_fetched_ms = now_ms();
    }

    /// A background fetch's answer: shown when its output is still open, or when its sheet is
    /// still where it was asked from; otherwise dropped, so Esc before it arrives stays put.
    pub fn output_arrived(&mut self, node: String, session: String, task: String, got: Result<(String, bool), String>) {
        if self.output_asked.as_ref() != Some(&(node.clone(), session.clone(), task.clone())) {
            return;
        }
        self.output_asked = None;
        let waiting = match self.mode() {
            Mode::Output { node: n, session: s, task: t, .. } => n == &node && s == &session && t == &task,
            Mode::Tasks { node: n, session: s, .. } => n == &node && s == &session,
            _ => false,
        };
        if !waiting {
            return;
        }
        match got {
            Ok((text, truncated)) => self.show_output(node, session, task, text, truncated),
            Err(e) => self.say(e, true),
        }
    }

    pub fn show_output(&mut self, node: String, session: String, task: String, text: String, truncated: bool) {
        let back = match self.mode() {
            Mode::Output { task: shown, back, .. } if *shown == task => *back,
            _ => 0,
        };
        self.mode = Some(Mode::Output { node, session, task, text, truncated, back });
        self.output_fetched_ms = now_ms();
    }

    /// What a running shell shown in full wrote, asked again every few seconds, so its
    /// output moves as a terminal's would (item 8).
    pub fn due_output(&mut self, now_ms: i64) -> Option<Action> {
        let Mode::Output { node, session, task, .. } = self.mode() else { return None };
        let (node, session, task) = (node.clone(), session.clone(), task.clone());
        let running = self.tasks(&node, &session).iter().any(|t| t.id == task && t.status == "running");
        if !running || self.output_asked.is_some() || now_ms - self.output_fetched_ms < 3_000 {
            return None;
        }
        self.output_fetched_ms = now_ms;
        Some(Action::TaskOutput { node, session, task })
    }

    /// The last outcome while it is fresh: six seconds, an error twelve; then the keys show
    /// again in its place.
    pub fn fresh_status(&self, now_ms: i64) -> Option<(&str, bool)> {
        let (text, error) = self.status.as_ref()?;
        let keep = if *error { 12_000 } else { 6_000 };
        (now_ms - self.status_ms < keep).then_some((text.as_str(), *error))
    }

    /// Something asked of the hub is on its way: a reload, a page of history, the numbers.
    pub fn loading(&self) -> bool {
        self.reloading_since.is_some() || self.history.loading || self.stats.loading
    }

    pub fn say(&mut self, text: impl Into<String>, error: bool) {
        self.status = Some((text.into(), error));
        self.status_ms = now_ms();
    }

    /// The session under the cursor: a session's row, or the session a request is from.
    pub fn selected_session(&self) -> Option<(String, String)> {
        match self.rows().get(self.row)? {
            Row::Session(n, s) => Some((n.clone(), s.clone())),
            Row::Waiting(n, id) => self
                .pending
                .iter()
                .find(|(pn, p)| pn == n && &p.id == id)
                .map(|(n, p)| (n.clone(), p.session_id.clone())),
            Row::Section(..) => None,
        }
    }

    fn selected_pending(&self) -> Option<(String, PendingRequest)> {
        self.waiting().get(self.waiting).map(|(n, p)| (n.clone(), p.clone()))
    }

    /// Nodes a session can be started on.
    pub fn spawnable(&self) -> Vec<&Node> {
        self.sorted_nodes().into_iter().filter(|n| n.connected && !n.spawn_roots.is_empty()).collect()
    }

    /// A key in the current mode; Some when the event loop has work to do.
    pub fn key(&mut self, key: Key) -> Option<Action> {
        // What is typed is remembered as typed, for the drafts the hub keeps (item 7).
        let box_before = self.screen.as_ref().map(|sc| sc.draft.clone());
        let form_before = match self.mode() {
            Mode::New(f) if f.fork.is_none() => Some(f.prompt.clone()),
            _ => None,
        };
        let action = match self.key_inner(key) {
            // An answer to the question the transcript shows open, not one the hub holds.
            Some(Action::Answer { node, pending, answers }) if pending.is_empty() => {
                let session = self.screen.as_ref().map(|sc| sc.session.clone()).unwrap_or_default();
                Some(Action::AnswerQuestion { node, session, answers })
            }
            a => a,
        };
        let now = now_ms();
        if let (Some(before), Some(sc)) = (box_before, self.screen.as_mut())
            && sc.draft != before
        {
            sc.draft_edited_ms = now;
        }
        if let (Some(before), Mode::New(f)) = (form_before, self.mode())
            && f.prompt != before
        {
            self.new_draft = f.prompt.clone();
            self.new_draft_edited_ms = now;
        }
        action
    }

    /// A scroll of the keys window kept within what was last drawn; as asked before any
    /// drawing, which then keeps it within the window.
    fn help_within(&self, scroll: u16) -> u16 {
        match self.help_max.get() {
            0 => scroll,
            max => scroll.min(max),
        }
    }

    /// A draft to keep on the hub now (item 7): the open session's box, or the new-session
    /// form's prompt, once typing in it paused for a moment; (node, session, text).
    pub fn draft_to_save(&mut self, now_ms: i64) -> Option<(String, String, String)> {
        if let Some(sc) = self.screen.as_mut()
            && sc.draft != sc.draft_saved
            && now_ms - sc.draft_edited_ms >= 600
        {
            sc.draft_saved = sc.draft.clone();
            return Some((sc.node.clone(), sc.session.clone(), sc.draft.clone()));
        }
        if self.new_draft != self.new_draft_saved && now_ms - self.new_draft_edited_ms >= 600 {
            self.new_draft_saved = self.new_draft.clone();
            return Some((String::new(), String::new(), self.new_draft.clone()));
        }
        None
    }

    /// The open session's draft when it is not yet on the hub, taken as kept: the session
    /// is closing, so it cannot wait for typing to pause.
    pub fn draft_on_leaving(&mut self) -> Option<(String, String, String)> {
        let sc = self.screen.as_mut()?;
        if sc.draft == sc.draft_saved {
            return None;
        }
        sc.draft_saved = sc.draft.clone();
        Some((sc.node.clone(), sc.session.clone(), sc.draft.clone()))
    }

    /// A draft as the hub has it: a change made elsewhere, or the one the hub kept when a
    /// session opens (item 7). It replaces the box unless this one was typed in just now.
    pub fn apply_draft(&mut self, d: saarthi_proto::control::v1::Draft, now_ms: i64) {
        if d.node_id.is_empty() && d.session_id.is_empty() {
            if saarthi_core::draft_replaces(&d.text, &self.new_draft, self.new_draft_edited_ms, now_ms) {
                self.new_draft = d.text.clone();
                if let Some(Mode::New(f)) = self.mode.as_mut()
                    && f.fork.is_none()
                {
                    f.prompt = d.text.clone();
                }
            }
            self.new_draft_saved = d.text;
            return;
        }
        if let Some(sc) = self.screen.as_mut()
            && sc.node == d.node_id
            && sc.session == d.session_id
        {
            if saarthi_core::draft_replaces(&d.text, &sc.draft, sc.draft_edited_ms, now_ms) {
                sc.draft = d.text.clone();
            }
            sc.draft_saved = d.text;
        }
    }

    fn key_inner(&mut self, key: Key) -> Option<Action> {
        let mode = self.mode.take().unwrap_or(Mode::Normal);
        let (mode, action) = match mode {
            Mode::Normal if self.screen.is_some() => self.screen_key(key),
            Mode::Normal => self.normal(key),
            Mode::Help { scroll } => match key {
                Key::Up | Key::Char('k') => (Mode::Help { scroll: scroll.saturating_sub(1) }, None),
                Key::Down | Key::Char('j') => (Mode::Help { scroll: self.help_within(scroll.saturating_add(1)) }, None),
                Key::PageUp => (Mode::Help { scroll: scroll.saturating_sub(PAGE_ROWS as u16) }, None),
                Key::PageDown | Key::Char(' ') => {
                    (Mode::Help { scroll: self.help_within(scroll.saturating_add(PAGE_ROWS as u16)) }, None)
                }
                Key::Home => (Mode::Help { scroll: 0 }, None),
                Key::End => (Mode::Help { scroll: self.help_within(u16::MAX) }, None),
                Key::Esc | Key::Enter | Key::Char('q' | '?') => (Mode::Normal, None),
                _ => (Mode::Help { scroll }, None),
            },
            Mode::Input { purpose, text } => input(purpose, text, key),
            Mode::ConfirmKill { node, session } => match key {
                Key::Char('y') => (Mode::Normal, Some(Action::Kill { node, session })),
                _ => (Mode::Normal, None),
            },
            Mode::Answer { node, pending, questions, at, cursor, picks, own } => {
                answer(node, pending, questions, at, cursor, picks, own, key)
            }
            Mode::New(form) => self.new_form(form, key),
            Mode::Model { node, session, at, effort } => {
                let choices = self.session_choices(&node, &session);
                let efforts = |at: usize| choices.get(at).map_or(0, |c| c.efforts.len());
                match key {
                    Key::Up | Key::Char('k') => {
                        let at = at.saturating_sub(1);
                        (Mode::Model { node, session, at, effort: effort.min(efforts(at).saturating_sub(1)) }, None)
                    }
                    Key::Down | Key::Char('j') => {
                        let at = (at + 1).min(choices.len().saturating_sub(1));
                        (Mode::Model { node, session, at, effort: effort.min(efforts(at).saturating_sub(1)) }, None)
                    }
                    Key::Left | Key::Char('h') => {
                        (Mode::Model { node, session, at, effort: effort.saturating_sub(1) }, None)
                    }
                    Key::Right | Key::Char('l') => (
                        Mode::Model { node, session, at, effort: (effort + 1).min(efforts(at).saturating_sub(1)) },
                        None,
                    ),
                    Key::Enter => match choices.get(at) {
                        Some(c) => {
                            let effort = c.efforts.get(effort).cloned().unwrap_or_default();
                            (Mode::Normal, Some(Action::SetModel { node, session, model: c.value.clone(), effort }))
                        }
                        None => (Mode::Normal, None),
                    },
                    _ => (Mode::Normal, None),
                }
            }
            Mode::Account { node, session, at } => match key {
                Key::Up | Key::Char('k') => (Mode::Account { node, session, at: at.saturating_sub(1) }, None),
                Key::Down | Key::Char('j') => {
                    (Mode::Account { node, session, at: (at + 1).min(self.tokens.len().saturating_sub(1)) }, None)
                }
                Key::Enter => match self.tokens.get(at) {
                    Some(t) => (Mode::Normal, Some(Action::SwitchAccount { node, session, account: t.name.clone() })),
                    None => (Mode::Normal, None),
                },
                _ => (Mode::Normal, None),
            },
            Mode::Resume { node, session, mut account, mut prompt } => {
                let n = self.resume_choices().len();
                match key {
                    Key::Esc => (Mode::Normal, None),
                    Key::Left => {
                        account = (account + n - 1) % n;
                        (Mode::Resume { node, session, account, prompt }, None)
                    }
                    Key::Right | Key::Tab => {
                        account = (account + 1) % n;
                        (Mode::Resume { node, session, account, prompt }, None)
                    }
                    Key::Enter => {
                        let account = self.resume_choices().get(account).and_then(|c| c.1.clone());
                        (
                            Mode::Normal,
                            Some(Action::Resume { node, session, prompt: prompt.trim().to_string(), account }),
                        )
                    }
                    Key::Backspace => {
                        prompt.pop();
                        (Mode::Resume { node, session, account, prompt }, None)
                    }
                    Key::Ctrl('j') => {
                        prompt.push('\n');
                        (Mode::Resume { node, session, account, prompt }, None)
                    }
                    Key::Char(c) => {
                        prompt.push(c);
                        (Mode::Resume { node, session, account, prompt }, None)
                    }
                    _ => (Mode::Resume { node, session, account, prompt }, None),
                }
            }
            Mode::Filter { field, history, pick: Some(mut pick) } => {
                let choices = self.picked(field, history, &pick.query);
                match key {
                    Key::Esc => (Mode::Filter { field, history, pick: None }, None),
                    Key::Up => {
                        pick.at = pick.at.saturating_sub(1);
                        (Mode::Filter { field, history, pick: Some(pick) }, None)
                    }
                    Key::Down => {
                        pick.at = (pick.at + 1).min(choices.len().saturating_sub(1));
                        (Mode::Filter { field, history, pick: Some(pick) }, None)
                    }
                    Key::PageUp => {
                        pick.at = pick.at.saturating_sub(PICK_ROWS);
                        (Mode::Filter { field, history, pick: Some(pick) }, None)
                    }
                    Key::PageDown => {
                        pick.at = (pick.at + PICK_ROWS).min(choices.len().saturating_sub(1));
                        (Mode::Filter { field, history, pick: Some(pick) }, None)
                    }
                    Key::Enter => {
                        let value = match choices.get(pick.at) {
                            Some(c) => Some(c.0.clone()),
                            // A repository or label nothing loaded has yet, as typed.
                            None if typed_value_fits(field, &pick.query) => Some(pick.query.trim().to_string()),
                            None => None,
                        };
                        match value {
                            Some(v) => {
                                (Mode::Filter { field, history, pick: None }, self.set_filter_field(field, history, &v))
                            }
                            None => (Mode::Filter { field, history, pick: Some(pick) }, None),
                        }
                    }
                    Key::Backspace => {
                        pick.query.pop();
                        pick.at = 0;
                        (Mode::Filter { field, history, pick: Some(pick) }, None)
                    }
                    Key::Ctrl('w') | Key::Ctrl('l') => {
                        (Mode::Filter { field, history, pick: Some(Pick::default()) }, None)
                    }
                    Key::Char(c) => {
                        pick.query.push(c);
                        pick.at = 0;
                        (Mode::Filter { field, history, pick: Some(pick) }, None)
                    }
                    _ => (Mode::Filter { field, history, pick: Some(pick) }, None),
                }
            }
            Mode::Filter { field, history, pick: None } => match key {
                Key::Up | Key::BackTab | Key::Char('k') => {
                    (Mode::Filter { field: field.saturating_sub(1), history, pick: None }, None)
                }
                Key::Down | Key::Tab | Key::Char('j') => {
                    (Mode::Filter { field: (field + 1).min(FILTER_FIELDS.len() - 1), history, pick: None }, None)
                }
                // Its values, the one set under the cursor.
                Key::Enter | Key::Right | Key::Char(' ') => {
                    let now = self.filter_field(field, history);
                    let at = self.picked(field, history, "").iter().position(|c| c.0 == now).unwrap_or(0);
                    (Mode::Filter { field, history, pick: Some(Pick { query: String::new(), at }) }, None)
                }
                Key::Backspace | Key::Left => {
                    (Mode::Filter { field, history, pick: None }, self.set_filter_field(field, history, ""))
                }
                Key::Char('c') => {
                    let action = if history {
                        self.set_history_filter(SessionsFilter::default())
                    } else {
                        self.filter = SessionsFilter::default();
                        self.row = 0;
                        self.clamp();
                        Some(Action::FilterChanged)
                    };
                    (Mode::Filter { field, history, pick: None }, action)
                }
                _ => (Mode::Normal, None),
            },
            Mode::DefaultAccount { node, at } => {
                let choices = self.default_choices();
                match key {
                    Key::Up | Key::Char('k') => (Mode::DefaultAccount { node, at: at.saturating_sub(1) }, None),
                    Key::Down | Key::Char('j') => {
                        (Mode::DefaultAccount { node, at: (at + 1).min(choices.len().saturating_sub(1)) }, None)
                    }
                    Key::Enter => {
                        (Mode::Normal, choices.get(at).map(|c| Action::SetDefaultAccount { node, name: c.1.clone() }))
                    }
                    _ => (Mode::Normal, None),
                }
            }
            Mode::AccountModel { name, at } => {
                let choices = self.model_choices(&name);
                match key {
                    Key::Up | Key::Char('k') => (Mode::AccountModel { name, at: at.saturating_sub(1) }, None),
                    Key::Down | Key::Char('j') => {
                        (Mode::AccountModel { name, at: (at + 1).min(choices.len().saturating_sub(1)) }, None)
                    }
                    Key::Enter => {
                        let model = choices.get(at).map(|c| c.value.clone()).unwrap_or_default();
                        (Mode::Normal, Some(Action::SetAccountModel { name, model }))
                    }
                    _ => (Mode::Normal, None),
                }
            }
            Mode::ConfirmDelete { node, session } => match key {
                Key::Char('y') => (Mode::Normal, Some(Action::DeleteSession { node, session })),
                _ => (Mode::Normal, None),
            },
            Mode::Tasks { node, session, at } => {
                let tasks = self.tasks(&node, &session);
                let task = tasks.get(at).map(|t| t.id.clone());
                // The detail pane, with the keys: ↑↓ PgUp PgDn scroll it, ← h Esc back to the list.
                let in_detail = self.sheet_focus
                    && matches!(
                        key,
                        Key::Up
                            | Key::Down
                            | Key::Char('k' | 'j' | 'h')
                            | Key::PageUp
                            | Key::PageDown
                            | Key::Left
                            | Key::Esc
                    );
                if in_detail {
                    // lines up from the output's end, which the drawing keeps within it
                    match key {
                        Key::Up | Key::Char('k') => self.sheet_scroll.set(self.sheet_scroll.get() + 1),
                        Key::Down | Key::Char('j') => self.sheet_scroll.set(self.sheet_scroll.get().saturating_sub(1)),
                        Key::PageUp => self.sheet_scroll.set(self.sheet_scroll.get() + PAGE_ROWS),
                        Key::PageDown => self.sheet_scroll.set(self.sheet_scroll.get().saturating_sub(PAGE_ROWS)),
                        _ => self.sheet_focus = false,
                    }
                    (Mode::Tasks { node, session, at }, None)
                } else {
                    match (key, task) {
                        (Key::Right | Key::Char('l'), Some(_)) => {
                            self.sheet_focus = true;
                            (Mode::Tasks { node, session, at }, None)
                        }
                        (Key::Char('y'), Some(_)) => {
                            let t = &tasks[at];
                            let text = if t.command.is_empty() { t.description.clone() } else { t.command.clone() };
                            (
                                Mode::Tasks { node: node.clone(), session: session.clone(), at },
                                Some(Action::Copy { text, what: "its command".into() }),
                            )
                        }
                        (Key::Char('V'), Some(_)) => {
                            let t = &tasks[at];
                            let mut lines: Vec<String> = Vec::new();
                            if !t.description.is_empty() && t.description != t.command {
                                lines.push(t.description.clone());
                                lines.push(String::new());
                            }
                            lines.extend(t.command.lines().map(str::to_string));
                            lines.push(String::new());
                            lines.push(format!("{} {}", t.kind, t.id));
                            // on the command's first line
                            let first = if !t.description.is_empty() && t.description != t.command { 2 } else { 0 };
                            let back = Box::new(Mode::Tasks { node, session, at });
                            (Mode::Select { title: "the shell".into(), lines, anchor: first, at: first, back }, None)
                        }
                        (Key::Up | Key::Char('k'), _) => {
                            self.sheet_scroll.set(0);
                            (Mode::Tasks { node, session, at: at.saturating_sub(1) }, None)
                        }
                        (Key::Down | Key::Char('j'), _) => {
                            self.sheet_scroll.set(0);
                            (Mode::Tasks { at: (at + 1).min(tasks.len().saturating_sub(1)), node, session }, None)
                        }
                        (Key::Enter, Some(task)) => (
                            Mode::Tasks { node: node.clone(), session: session.clone(), at },
                            Some(Action::TaskOutput { node, session, task }),
                        ),
                        (Key::Char('s'), Some(task)) if tasks[at].status == "running" => (
                            Mode::Tasks { node: node.clone(), session: session.clone(), at },
                            Some(Action::StopTask { node, session, task }),
                        ),
                        (Key::Esc | Key::Ctrl('b') | Key::Char('q'), _) => {
                            self.sheet_scroll.set(0);
                            self.sheet_focus = false;
                            (Mode::Normal, None)
                        }
                        (Key::Char('e'), _) => {
                            self.shell_whole = !self.shell_whole;
                            (Mode::Tasks { node, session, at }, None)
                        }
                        _ => (Mode::Tasks { node, session, at }, None),
                    }
                }
            }
            Mode::Select { title, lines, anchor, at, back } => {
                let last = lines.len().saturating_sub(1);
                let moved = match key {
                    Key::Up | Key::Char('k') => Some(at.saturating_sub(1)),
                    Key::Down | Key::Char('j') => Some((at + 1).min(last)),
                    Key::PageUp => Some(at.saturating_sub(PAGE_ROWS)),
                    Key::PageDown => Some((at + PAGE_ROWS).min(last)),
                    Key::Home | Key::Char('g') => Some(0),
                    Key::End | Key::Char('G') => Some(last),
                    Key::Char('y') | Key::Enter | Key::Esc | Key::Char('q') => None,
                    _ => Some(at),
                };
                match moved {
                    Some(at) => (Mode::Select { title, lines, anchor, at, back }, None),
                    None if matches!(key, Key::Esc | Key::Char('q')) => (*back, None),
                    None => {
                        let (from, end) = (anchor.min(at), anchor.max(at));
                        let text = lines.get(from..=end).map(|l| l.join("\n")).unwrap_or_default();
                        let n = end + 1 - from;
                        let what = if n == 1 { "a line".to_string() } else { format!("{n} lines") };
                        (*back, Some(Action::Copy { text, what }))
                    }
                }
            }
            Mode::Output { node, session, task, text, truncated, back } => match key {
                Key::Up | Key::Char('k') => {
                    (Mode::Output { node, session, task, text, truncated, back: back + 1 }, None)
                }
                Key::PageUp => (Mode::Output { node, session, task, text, truncated, back: back + PAGE_ROWS }, None),
                Key::Down | Key::Char('j') => {
                    (Mode::Output { node, session, task, text, truncated, back: back.saturating_sub(1) }, None)
                }
                Key::PageDown => {
                    (Mode::Output { node, session, task, text, truncated, back: back.saturating_sub(PAGE_ROWS) }, None)
                }
                Key::Home => (Mode::Output { node, session, task, back: text.lines().count(), text, truncated }, None),
                Key::End => (Mode::Output { node, session, task, text, truncated, back: 0 }, None),
                Key::Char('r') => (
                    Mode::Output {
                        node: node.clone(),
                        session: session.clone(),
                        task: task.clone(),
                        text,
                        truncated,
                        back,
                    },
                    Some(Action::TaskOutput { node, session, task }),
                ),
                Key::Char('s') => (
                    Mode::Output {
                        node: node.clone(),
                        session: session.clone(),
                        task: task.clone(),
                        text,
                        truncated,
                        back,
                    },
                    Some(Action::StopTask { node, session, task }),
                ),
                Key::Char('e') => {
                    self.shell_whole = !self.shell_whole;
                    (Mode::Output { node, session, task, text, truncated, back }, None)
                }
                Key::Char('y') => {
                    let copy = Action::Copy { text: text.clone(), what: "its output".into() };
                    (Mode::Output { node, session, task, text, truncated, back }, Some(copy))
                }
                Key::Char('V') => {
                    let lines: Vec<String> = text.lines().map(str::to_string).collect();
                    let at = lines.len().saturating_sub(1 + back);
                    let back_to = Box::new(Mode::Output { node, session, task, text, truncated, back });
                    (Mode::Select { title: "its output".into(), lines, anchor: at, at, back: back_to }, None)
                }
                _ => {
                    let at = self.tasks(&node, &session).iter().position(|t| t.id == task).unwrap_or(0);
                    (Mode::Tasks { node, session, at }, None)
                }
            },
        };
        self.mode = Some(mode);
        action
    }

    /// The hub's accounts to move a running session to (ADR-0086), the one it runs under on
    /// the cursor; or why it cannot be moved. Ctrl-T in an open session, `t` on the Agents tab.
    fn account_mode(&mut self, node: String, session: String) -> (Mode, Option<Action>) {
        let now = self.sessions.get(&(node.clone(), session.clone())).map(|s| s.claude_token.clone());
        match now {
            None => {
                self.say("it has ended: resume it under another account", false);
                (Mode::Normal, None)
            }
            Some(now) if now.is_empty() => {
                self.say(
                    "it runs under the machine's own login, which cannot be switched: resume it under an account",
                    true,
                );
                (Mode::Normal, None)
            }
            Some(_) if self.tokens.is_empty() => {
                self.say("the hub holds no accounts", true);
                (Mode::Normal, None)
            }
            Some(now) => {
                let at = self.tokens.iter().position(|t| t.name == now).unwrap_or(0);
                (Mode::Account { node, session, at }, None)
            }
        }
    }

    /// Whether something can be done with a session from here (`Session.caps`). One that is not among the
    /// live ones is asked for all the same, and its node says.
    fn can(&self, node: &str, session: &str, what: impl Fn(&Caps) -> bool) -> bool {
        let s = self.sessions.get(&(node.to_string(), session.to_string()));
        s.is_none_or(|s| s.caps.as_ref().is_some_and(what))
    }

    fn interrupt(&mut self, node: String, session: String) -> Option<Action> {
        if self.can(&node, &session, |c| c.interrupt) {
            return Some(Action::Interrupt { node, session });
        }
        self.say("it can only be interrupted at its terminal", true);
        None
    }

    /// The session the Agents tab previews, when the preview shows: its conversation is
    /// followed while the cursor rests on it (item 12).
    pub fn preview_wanted(&self) -> Option<(String, String)> {
        if self.tab != Tab::Agents || self.screen.is_some() || self.no_preview || !self.preview_shown.get() {
            return None;
        }
        self.selected_session()
    }

    /// Keys while the preview has them (item 12); None leaves the key to the dashboard.
    fn preview_key(&mut self, key: Key) -> Option<(Mode, Option<Action>)> {
        let max = self.preview_max.get();
        // kept within what was last drawn before any step, so nothing overflows (T12)
        let back = self.preview_back.get().min(max);
        let to = match key {
            Key::Esc | Key::Left | Key::Char('h') => {
                self.preview_focus = false;
                back
            }
            Key::Up | Key::Char('k') => (back + 1).min(max),
            Key::Down | Key::Char('j') => back.saturating_sub(1),
            Key::PageUp => (back + PAGE_ROWS).min(max),
            Key::PageDown => back.saturating_sub(PAGE_ROWS),
            // its very top, however far that is; the drawing stops it there
            Key::Home | Key::Char('g') => usize::MAX,
            Key::End | Key::Char('G') => 0,
            Key::Char('y') => return Some((Mode::Normal, Some(Action::CopyPreview))),
            Key::Char('V') => return Some((Mode::Normal, Some(Action::SelectPreview))),
            _ => return None,
        };
        self.preview_back.set(to);
        Some((Mode::Normal, None))
    }

    fn normal(&mut self, key: Key) -> (Mode, Option<Action>) {
        if self.tab == Tab::Agents && self.preview_focus {
            if self.preview_wanted().is_none() {
                self.preview_focus = false;
            } else if let Some(done) = self.preview_key(key) {
                return done;
            }
        }
        // → or l gives the preview the keys, when there is one (item 12; the owner's choice of
        // 2026-12-16, so Tab changes tabs again).
        if self.tab == Tab::Agents
            && matches!(key, Key::Right | Key::Char('l'))
            && !self.preview_focus
            && self.preview_wanted().is_some()
        {
            self.preview_focus = true;
            return (Mode::Normal, None);
        }
        match key {
            Key::Char('q') | Key::Ctrl('c') | Key::Ctrl('q') => return (Mode::Normal, Some(Action::Quit)),
            Key::Char('?') => return (Mode::Help { scroll: 0 }, None),
            Key::Char('r') if self.tab == Tab::Stats => return (Mode::Normal, Some(Action::StatsLoad)),
            Key::Char('r') => return (Mode::Normal, Some(Action::Reload)),
            Key::Char(c @ '1'..='5') => {
                self.tab = Tab::ALL[c as usize - '1' as usize];
                self.preview_focus = false;
                return (Mode::Normal, self.first_history());
            }
            Key::Tab | Key::BackTab => {
                self.preview_focus = false;
                let i = Tab::ALL.iter().position(|t| *t == self.tab).unwrap_or(0);
                let n = Tab::ALL.len();
                self.tab = Tab::ALL[if key == Key::Tab { (i + 1) % n } else { (i + n - 1) % n }];
                return (Mode::Normal, self.first_history());
            }
            Key::Char('n') => {
                if self.spawnable().is_empty() {
                    self.say("no connected machine allows starting sessions", true);
                    return (Mode::Normal, None);
                }
                return (Mode::New(self.form(0)), None);
            }
            _ => {}
        }
        match self.tab {
            Tab::History => return self.history_key(key),
            Tab::Machines => return self.machine_key(key),
            Tab::Accounts => return self.account_key(key),
            Tab::Stats => return self.stats_key(key),
            Tab::Agents => {}
        }
        if self.tab != Tab::Agents {
            return (Mode::Normal, None);
        }
        match key {
            Key::Up | Key::Char('k') => {
                self.step(false);
                self.preview_back.set(0);
            }
            Key::Down | Key::Char('j') => {
                self.step(true);
                self.preview_back.set(0);
            }
            Key::Char('f') => return (Mode::Filter { field: 0, history: false, pick: None }, None),
            Key::Char('v') => {
                self.no_preview = !self.no_preview;
                return (Mode::Normal, None);
            }
            _ => {}
        }
        let action = match self.rows().get(self.row).cloned() {
            Some(Row::Waiting(node, id)) => self.request_key(node, id, key),
            Some(Row::Session(node, session)) => self.session_key(node, session, key),
            _ => (Mode::Normal, None),
        };
        self.clamp();
        action
    }

    /// A request under the cursor: Enter opens its session, where the box asks it (or asks
    /// it here when its session is not listed); `a` allows or answers it, `d` denies it.
    fn request_key(&mut self, node: String, id: String, key: Key) -> (Mode, Option<Action>) {
        self.waiting = self.waiting().iter().position(|(n, p)| n == &node && p.id == id).unwrap_or(0);
        match key {
            Key::Enter => match self.selected_session() {
                Some((node, session)) if self.sessions.contains_key(&(node.clone(), session.clone())) => {
                    (Mode::Normal, Some(Action::Open { node, session }))
                }
                _ => self.waiting_key(Key::Enter),
            },
            Key::Char('a') => self.waiting_key(Key::Enter),
            Key::Char('d') => self.waiting_key(Key::Char('d')),
            _ => (Mode::Normal, None),
        }
    }

    fn session_key(&mut self, node: String, session: String, key: Key) -> (Mode, Option<Action>) {
        match key {
            Key::Enter => (Mode::Normal, Some(Action::Open { node, session })),
            Key::Char('t') => self.account_mode(node, session),
            Key::Char('p') => (Mode::Input { purpose: Purpose::Prompt { node, session }, text: String::new() }, None),
            Key::Char('i') => (Mode::Normal, self.interrupt(node, session)),
            Key::Char('x') => (Mode::ConfirmKill { node, session }, None),
            Key::Char('L') => (self.labels_input(node, session), None),
            Key::Char('a') | Key::Char('d') => {
                let first = self
                    .waiting()
                    .iter()
                    .find(|(n, p)| n == &node && p.session_id == session)
                    .map(|(_, p)| p.id.clone());
                match first {
                    Some(id) => self.request_key(node, id, key),
                    None => (Mode::Normal, None),
                }
            }
            _ => (Mode::Normal, None),
        }
    }

    /// Opens the session's screen at its end, following what arrives.
    pub fn open(&mut self, node: &str, session: &str, rows: usize) {
        self.screen = Some(Screen {
            node: node.into(),
            session: session.into(),
            rows,
            cursor: rows.saturating_sub(1),
            follow: true,
            ..Default::default()
        });
    }

    /// The open session's view changed to `rows` rows; `older` more came in above.
    pub fn rows_changed(&mut self, rows: usize, older: usize) {
        if let Some(sc) = &mut self.screen {
            sc.rows = rows;
            if sc.follow {
                sc.cursor = rows.saturating_sub(1);
            } else {
                // Older rows above keep the cursor on the row it was on.
                sc.cursor = (sc.cursor + older).min(rows.saturating_sub(1));
                sc.top_row.set(sc.top_row.get() + older);
            }
        }
    }

    /// Puts the cursor on `row` of the open session.
    pub fn jump(&mut self, row: usize) {
        if let Some(sc) = &mut self.screen {
            sc.cursor = row.min(sc.rows.saturating_sub(1));
            sc.follow = sc.cursor + 1 >= sc.rows;
        }
    }

    /// Keys in an open session, as in Claude Code: what is typed goes into the prompt box,
    /// Enter sends it (or, with the box empty, folds or opens the row under the cursor), the
    /// arrows move and scroll, and the rest are control keys. While a request of the session
    /// waits, the box asks it instead: ↑↓ or 1 and 2 choose, Enter decides.
    fn screen_key(&mut self, key: Key) -> (Mode, Option<Action>) {
        let Some(sc) = self.screen.as_ref() else {
            return (Mode::Normal, None);
        };
        let (node, session) = (sc.node.clone(), sc.session.clone());
        let asked =
            self.waiting().into_iter().find(|(n, p)| n == &node && p.session_id == session).map(|(_, p)| p.id.clone());
        let question = asked
            .as_ref()
            .is_some_and(|id| self.pending.iter().any(|(_, p)| &p.id == id && p.kind() == PendingKind::Question));
        if let Some(id) = asked.clone()
            && question
            && !matches!(key, Key::Esc | Key::Ctrl(_) | Key::PageUp | Key::PageDown | Key::Home | Key::End)
        {
            // The question in the box, as Claude Code asks it: the key goes to its answer.
            self.waiting = self.waiting().iter().position(|(_, p)| p.id == id).unwrap_or(0);
            let (mode, _) = self.waiting_key(Key::Enter);
            return match mode {
                Mode::Answer { node, pending, questions, at, cursor, picks, own } => {
                    answer(node, pending, questions, at, cursor, picks, own, key)
                }
                other => (other, None),
            };
        }
        // A question the transcript shows open and the hub does not hold (item 26): the key
        // goes to its answer too, typed into the terminal's dialog (item 27); a session not
        // under saarthi run is answered at its terminal.
        let open = self.screen.as_ref().and_then(|sc| sc.open_question.clone());
        if asked.is_none()
            && let Some(questions) = open
            && !matches!(key, Key::Esc | Key::Ctrl(_) | Key::PageUp | Key::PageDown | Key::Home | Key::End)
        {
            if !self.can(&node, &session, |c| c.dialogs) {
                self.say(
                    "its question waits at its terminal: only a session under saarthi run is answered from here",
                    true,
                );
                return (Mode::Normal, None);
            }
            let n = questions.len();
            return answer(node, String::new(), questions, 0, 0, vec![BTreeSet::new(); n], vec![String::new(); n], key);
        }
        if let Some(id) = asked
            && matches!(key, Key::Up | Key::Down | Key::Enter | Key::Char('1' | '2' | 'y' | 'n'))
        {
            let sc = self.screen.as_mut().unwrap();
            let choice = match key {
                Key::Up | Key::Down => {
                    sc.choice = 1 - sc.choice.min(1);
                    return (Mode::Normal, None);
                }
                Key::Char('1' | 'y') => 0,
                Key::Char('2' | 'n') => 1,
                _ => sc.choice.min(1),
            };
            sc.choice = 0;
            self.waiting = self.waiting().iter().position(|(_, p)| p.id == id).unwrap_or(0);
            return self.waiting_key(if choice == 0 { Key::Enter } else { Key::Char('d') });
        }
        let suggestion = self
            .sessions
            .get(&(node.clone(), session.clone()))
            .map(|s| s.prompt_suggestion.clone())
            .unwrap_or_default();
        let live = self.sessions.contains_key(&(node.clone(), session.clone()));
        let models = self.can(&node, &session, |c| c.models);
        let sc = self.screen.as_mut().unwrap();
        let last = sc.rows.saturating_sub(1);
        let action = match key {
            Key::Ctrl('q') => Some(Action::Quit),
            // Back to the dashboard, what is typed kept as the session's draft; Ctrl-L clears it.
            Key::Esc => Some(Action::Close),
            Key::Ctrl('l') => {
                sc.draft.clear();
                None
            }
            // The keys, as Claude Code shows them, when the box is empty.
            Key::Char('?') if sc.draft.is_empty() => return (Mode::Help { scroll: 0 }, None),
            Key::Ctrl('c') => return (Mode::Normal, self.interrupt(node, session)),
            Key::Ctrl('x') => return (Mode::ConfirmKill { node, session }, None),
            Key::Ctrl('o') if !models => {
                self.say("its model can only be changed at its terminal", true);
                return (Mode::Normal, None);
            }
            Key::Ctrl('o') => {
                // the model it replies with ("Opus 5.6"), else its line's alias
                let current = sc.model.clone();
                let choices = self.session_choices(&node, &session);
                let label = current.as_ref().map(|(l, _)| l.clone()).unwrap_or_default();
                let at = choices
                    .iter()
                    .position(|c| c.label == label)
                    .or_else(|| {
                        choices.iter().position(|c| !label.is_empty() && label.to_lowercase().starts_with(&c.value))
                    })
                    .unwrap_or(0);
                // the effort it replies with, else Claude Code's default, medium
                let efforts = choices.get(at).map(|c| c.efforts.clone()).unwrap_or_default();
                let effort = current
                    .as_ref()
                    .and_then(|(_, e)| efforts.iter().position(|x| x == e))
                    .or_else(|| efforts.iter().position(|x| x == "medium"))
                    .unwrap_or(0);
                return (Mode::Model { node, session, at, effort }, None);
            }
            // The prompt in $EDITOR (item 7).
            Key::Ctrl('e') => Some(Action::EditDraft),
            // Letters go into the box, so copying takes Ctrl (item 13).
            Key::Ctrl('y') => Some(Action::CopyRow { row: sc.cursor }),
            Key::Ctrl('v') => Some(Action::SelectFrom { row: sc.cursor }),
            // Onto a machine, this or another (ADR-0087).
            Key::Ctrl('f') => {
                let cwd =
                    self.sessions.get(&(node.clone(), session.clone())).map(|s| s.cwd.clone()).unwrap_or_default();
                return (self.open_fork(node, session, cwd), None);
            }
            // Another of the hub's accounts, from its next API request (ADR-0086).
            Key::Ctrl('t') => return self.account_mode(node, session),
            // Its background shells, as Claude Code lists them.
            Key::Ctrl('b') => {
                if self.tasks(&node, &session).is_empty() {
                    self.say("Claude runs no shells in the background for it", false);
                    return (Mode::Normal, None);
                }
                self.sheet_focus = false;
                self.sheet_scroll.set(0);
                return (Mode::Tasks { node, session, at: 0 }, None);
            }
            Key::Ctrl('u') | Key::Ctrl('k') => match sc.queued.first() {
                Some((id, _)) => Some(Action::Unqueue { node, session, id: id.clone(), send: key == Key::Ctrl('u') }),
                None => {
                    self.say("nothing is queued", false);
                    None
                }
            },
            // As in Claude Code: the next permission mode in its cycle.
            Key::BackTab => {
                let s = self.sessions.get(&(node.clone(), session.clone()));
                let now = s.map(|s| s.permission_mode.clone()).unwrap_or_default();
                let caps = s.and_then(|s| s.caps.clone()).unwrap_or_default();
                let cycle: Vec<&str> = MODE_CYCLE.into_iter().filter(|m| caps.modes.iter().any(|c| c == m)).collect();
                match cycle.iter().position(|m| *m == now) {
                    _ if cycle.is_empty() => {
                        self.say("its mode can only be changed at its terminal", true);
                        None
                    }
                    Some(i) => {
                        let mode = cycle[(i + 1) % cycle.len()].into();
                        Some(Action::SetPermissionMode { node, session, mode })
                    }
                    None if now.is_empty() => {
                        self.say("its mode is not known yet: the node learns it at its next prompt", false);
                        None
                    }
                    None => {
                        self.say(format!("from {now}, Shift+Tab does not cycle; change it at its terminal"), true);
                        None
                    }
                }
            }
            Key::Ctrl('p') => Some(Action::JumpPrompt { forward: false }),
            Key::Ctrl('n') => Some(Action::JumpPrompt { forward: true }),
            Key::Ctrl('j') => {
                sc.draft.push('\n');
                None
            }
            Key::Backspace => {
                sc.draft.pop();
                None
            }
            Key::Ctrl('w') => {
                let keep = sc.draft.trim_end().rfind(char::is_whitespace).map_or(0, |i| i + 1);
                sc.draft.truncate(keep);
                None
            }
            Key::Char(c) => {
                sc.draft.push(c);
                None
            }
            // An ended session goes on where it stopped, with the prompt (phase item 9).
            Key::Enter if !sc.draft.trim().is_empty() && !live => {
                let prompt = std::mem::take(&mut sc.draft).trim().to_string();
                sc.follow = true;
                sc.cursor = last;
                Some(Action::Resume { node, session, prompt, account: None })
            }
            Key::Enter if !sc.draft.trim().is_empty() => {
                let text = std::mem::take(&mut sc.draft).trim().to_string();
                sc.follow = true;
                sc.cursor = last;
                Some(Action::Prompt { node, session, text })
            }
            // As in Claude Code: Tab takes the suggested next prompt into the empty box.
            Key::Tab if sc.draft.is_empty() && !suggestion.is_empty() => {
                sc.draft = suggestion;
                None
            }
            Key::Enter | Key::Tab => Some(Action::Activate { row: sc.cursor }),
            Key::Up => {
                if sc.above.get() {
                    sc.follow = false;
                    sc.scroll.set(sc.scroll.get() - 1);
                    None
                } else if sc.cursor == 0 {
                    Some(Action::Older)
                } else {
                    sc.cursor -= 1;
                    sc.follow = false;
                    None
                }
            }
            Key::Down => {
                if sc.below.get() {
                    sc.scroll.set(sc.scroll.get() + 1);
                } else if sc.cursor < last {
                    sc.cursor += 1;
                } else {
                    sc.follow = true;
                }
                None
            }
            Key::PageUp => {
                sc.cursor = sc.cursor.saturating_sub(PAGE_ROWS);
                sc.follow = false;
                (sc.cursor == 0).then_some(Action::Older)
            }
            Key::PageDown => {
                sc.cursor = (sc.cursor + PAGE_ROWS).min(last);
                sc.follow = sc.cursor == last;
                None
            }
            Key::Home => {
                sc.cursor = 0;
                sc.follow = false;
                Some(Action::Older)
            }
            Key::End => {
                sc.cursor = last;
                sc.follow = true;
                None
            }
            _ => None,
        };
        (Mode::Normal, action)
    }

    fn waiting_key(&mut self, key: Key) -> (Mode, Option<Action>) {
        let Some((node, p)) = self.selected_pending() else {
            return (Mode::Normal, None);
        };
        let question = p.kind() == PendingKind::Question;
        match key {
            Key::Char('a') if !question => (Mode::Normal, Some(Action::Allow { node, pending: p.id })),
            Key::Char('d') => {
                (Mode::Input { purpose: Purpose::Deny { node, pending: p.id }, text: String::new() }, None)
            }
            Key::Enter if question => {
                let questions = saarthi_core::lists::questions_of(&p.tool_input_json);
                if questions.is_empty() {
                    self.say("the question could not be read; deny it with d", true);
                    return (Mode::Normal, None);
                }
                let picks = vec![BTreeSet::new(); questions.len()];
                let own = vec![String::new(); questions.len()];
                (Mode::Answer { node, pending: p.id, questions, at: 0, cursor: 0, picks, own }, None)
            }
            Key::Enter => (Mode::Normal, Some(Action::Allow { node, pending: p.id })),
            _ => (Mode::Normal, None),
        }
    }

    /// A new-session form for the `index`th spawnable node, its first spawn root filled in.
    fn form(&self, index: usize) -> NewForm {
        let nodes = self.spawnable();
        let node = nodes[index.min(nodes.len() - 1)];
        NewForm {
            node: index,
            cwd: node.spawn_roots.first().cloned().unwrap_or_default(),
            // What was typed here or on another client and not sent (item 7).
            prompt: self.new_draft.clone(),
            model: 0,
            mode: 0,
            account: 0,
            field: 1,
            fork: None,
        }
    }

    /// The form forking `of` onto the spawnable node at `index`: in the session's own
    /// directory on its own node, else in a directory of the same name under the node's first
    /// spawn root.
    fn fork_form(&self, index: usize, of: ForkOf) -> NewForm {
        let nodes = self.spawnable();
        let node = nodes[index.min(nodes.len() - 1)];
        let cwd = if node.id == of.node {
            of.cwd.clone()
        } else {
            let name = of.cwd.trim_end_matches('/').rsplit('/').next().unwrap_or_default();
            let root = node.spawn_roots.first().cloned().unwrap_or_default();
            format!("{}/{name}", root.trim_end_matches('/'))
        };
        NewForm { node: index, cwd, prompt: String::new(), model: 0, mode: 0, account: 0, field: 0, fork: Some(of) }
    }

    /// Opens the fork form for a session, onto its own node when that one can start sessions.
    fn open_fork(&mut self, node: String, session: String, cwd: String) -> Mode {
        if !self.can(&node, &session, |c| c.fork) {
            self.say("it cannot be forked from here", true);
            return Mode::Normal;
        }
        let nodes = self.spawnable();
        if nodes.is_empty() {
            self.say("no machine here starts sessions", true);
            return Mode::Normal;
        }
        let index = nodes.iter().position(|n| n.id == node).unwrap_or(0);
        Mode::New(self.fork_form(index, ForkOf { node, session, cwd }))
    }

    /// The account choices on the form: the node's default, each account, its own login.
    /// A model picker's lines for sessions under `account` (ADR-0093): Claude Code's default,
    /// the aliases and that account's models, else any account's, else the aliases alone.
    pub fn model_choices(&self, account: &str) -> Vec<ModelChoice> {
        let list =
            self.models.get(account).filter(|l| !l.is_empty()).or_else(|| self.models.values().find(|l| !l.is_empty()));
        saarthi_core::models::model_choices(list.cloned().unwrap_or_default())
    }

    /// The models an open session can be switched to: its account's, without Claude Code's
    /// default, which a running session cannot be sent back to.
    pub fn session_choices(&self, node: &str, session: &str) -> Vec<ModelChoice> {
        let account = self.sessions.get(&(node.to_string(), session.to_string())).map(|s| s.claude_token.clone());
        let mut c = self.model_choices(&account.unwrap_or_default());
        c.remove(0);
        c
    }

    pub fn account_choices(&self, node: &Node) -> Vec<(String, Option<String>)> {
        let default = if node.default_claude_token.is_empty() {
            "node default (own login)".to_string()
        } else {
            format!("node default ({})", node.default_claude_token)
        };
        let mut out = vec![(default, None)];
        out.extend(self.tokens.iter().map(|t| (t.name.clone(), Some(t.name.clone()))));
        if !node.default_claude_token.is_empty() {
            out.push(("own login".into(), Some(String::new())));
        }
        out
    }

    fn new_form(&mut self, mut f: NewForm, key: Key) -> (Mode, Option<Action>) {
        let nodes = self.spawnable();
        if nodes.is_empty() {
            self.say("the node went away", true);
            return (Mode::Normal, None);
        }
        let node = nodes[f.node.min(nodes.len() - 1)].clone();
        let accounts = if f.fork.is_some() { self.resume_choices() } else { self.account_choices(&node) };
        let cycle = |i: usize, n: usize, forward: bool| {
            if forward { (i + 1) % n } else { (i + n - 1) % n }
        };
        match key {
            Key::Esc => return (Mode::Normal, None),
            Key::Tab | Key::Down => f.field = (f.field + 1) % FORM_FIELDS,
            Key::BackTab | Key::Up => f.field = (f.field + FORM_FIELDS - 1) % FORM_FIELDS,
            Key::Left | Key::Right => {
                let fwd = key == Key::Right;
                match f.field {
                    0 => {
                        let i = cycle(f.node, nodes.len(), fwd);
                        let field = f.field;
                        f = match f.fork.take() {
                            Some(of) => self.fork_form(i, of),
                            None => self.form(i),
                        };
                        f.field = field;
                    }
                    3 => {
                        f.model =
                            cycle(f.model, self.model_choices(&form_account(&node, &accounts, f.account)).len(), fwd)
                    }
                    // A fork runs as its session ran.
                    4 if f.fork.is_some() => {}
                    4 => f.mode = cycle(f.mode, MODES.len(), fwd),
                    5 => f.account = cycle(f.account, accounts.len(), fwd),
                    _ => {}
                }
            }
            Key::Backspace => match f.field {
                1 => drop(f.cwd.pop()),
                2 => drop(f.prompt.pop()),
                _ => {}
            },
            Key::Char(c) => match f.field {
                1 => f.cwd.push(c),
                2 => f.prompt.push(c),
                _ => {}
            },
            Key::Enter => {
                if f.cwd.trim().is_empty() {
                    self.say("a directory is needed", true);
                    return (Mode::New(f), None);
                }
                let token = accounts.get(f.account).and_then(|(_, t)| t.clone());
                let model = self
                    .model_choices(&form_account(&node, &accounts, f.account))
                    .get(f.model)
                    .map(|c| c.value.clone())
                    .unwrap_or_default();
                // Started: the new-session draft is used up (item 7).
                if f.fork.is_none() {
                    self.new_draft.clear();
                    self.new_draft_edited_ms = now_ms();
                }
                if let Some(of) = f.fork {
                    return (
                        Mode::Normal,
                        Some(Action::Fork {
                            node: of.node,
                            session: of.session,
                            to: node.id.clone(),
                            cwd: f.cwd.trim().to_string(),
                            prompt: f.prompt.trim().to_string(),
                            model: model.clone(),
                            token,
                        }),
                    );
                }
                return (
                    Mode::Normal,
                    Some(Action::Spawn {
                        node: node.id.clone(),
                        cwd: f.cwd.trim().to_string(),
                        prompt: f.prompt.trim().to_string(),
                        model: model.clone(),
                        mode: MODES[f.mode].1.to_string(),
                        token,
                    }),
                );
            }
            _ => {}
        }
        (Mode::New(f), None)
    }
}

fn input(purpose: Purpose, mut text: String, key: Key) -> (Mode, Option<Action>) {
    match key {
        Key::Esc => (Mode::Normal, None),
        Key::Enter => {
            let action = match purpose {
                Purpose::Prompt { node, session } => {
                    if text.trim().is_empty() {
                        return (Mode::Normal, None);
                    }
                    Action::Prompt { node, session, text: text.trim().to_string() }
                }
                Purpose::Deny { node, pending } => Action::Deny { node, pending, message: text.trim().to_string() },
                Purpose::Search => Action::Search { query: text.trim().to_string() },
                Purpose::Expiry { name } => match expiry_ms(text.trim()) {
                    Some(expires_ms) => Action::SetExpiry { name, expires_ms },
                    None => return (Mode::Input { purpose: Purpose::Expiry { name }, text }, None),
                },
                Purpose::Labels { node, session } => match parse_labels(&text) {
                    Ok((set, remove)) if !set.is_empty() || !remove.is_empty() => {
                        Action::SetLabels { node, session, set, remove }
                    }
                    Ok(_) => return (Mode::Normal, None),
                    Err(_) => return (Mode::Input { purpose: Purpose::Labels { node, session }, text }, None),
                },
            };
            (Mode::Normal, Some(action))
        }
        Key::Backspace => {
            text.pop();
            (Mode::Input { purpose, text }, None)
        }
        Key::Ctrl('j') => {
            text.push('\n');
            (Mode::Input { purpose, text }, None)
        }
        Key::Char(c) => {
            text.push(c);
            (Mode::Input { purpose, text }, None)
        }
        _ => (Mode::Input { purpose, text }, None),
    }
}

/// As Claude Code asks: ↑↓ move over the options and, after them, the person's own answer;
/// a number picks its option; space ticks one of a multi-select; on the own answer, typing
/// writes it. Enter takes the option under the cursor (or the ticked ones, or what was
/// typed) and moves to the next question; after the last it sends every answer.
#[allow(clippy::too_many_arguments)]
fn answer(
    node: String,
    pending: String,
    questions: Vec<Question>,
    mut at: usize,
    mut cursor: usize,
    mut picks: Vec<BTreeSet<usize>>,
    mut own: Vec<String>,
    key: Key,
) -> (Mode, Option<Action>) {
    let q = &questions[at];
    let typing = cursor == q.options.len();
    let mut take = false;
    match key {
        Key::Esc => return (Mode::Normal, None),
        Key::Up => cursor = cursor.saturating_sub(1),
        Key::Down => cursor = (cursor + 1).min(q.options.len()),
        Key::Backspace if typing => drop(own[at].pop()),
        Key::Char(c) if typing => own[at].push(c),
        Key::Char(' ') if q.multi_select => {
            if !picks[at].remove(&cursor) {
                picks[at].insert(cursor);
            }
        }
        Key::Char(c @ '1'..='9') => {
            let i = c as usize - '1' as usize;
            if i < q.options.len() {
                cursor = i;
                if q.multi_select {
                    if !picks[at].remove(&i) {
                        picks[at].insert(i);
                    }
                } else {
                    take = true;
                }
            }
        }
        Key::Enter => take = !typing || !own[at].trim().is_empty(),
        _ => {}
    }
    if take {
        if typing {
            picks[at].clear();
        } else if !q.multi_select || picks[at].is_empty() {
            picks[at] = BTreeSet::from([cursor]);
        }
        if at + 1 < questions.len() {
            at += 1;
            cursor = 0;
        } else {
            let answers = questions
                .iter()
                .zip(picks.iter().zip(&own))
                .map(|(q, (p, own))| {
                    let labels = if own.trim().is_empty() {
                        p.iter().filter_map(|i| q.options.get(*i)).cloned().collect()
                    } else {
                        vec![own.trim().to_string()]
                    };
                    (q.question.clone(), labels)
                })
                .collect();
            return (Mode::Normal, Some(Action::Answer { node, pending, answers }));
        }
    }
    (Mode::Answer { node, pending, questions, at, cursor, picks, own }, None)
}

/// A request in one line, `Bash  ls -la`, as the core puts it.
pub fn summary(p: &PendingRequest) -> String {
    saarthi_core::lists::pending_line(&p.tool_name, &p.tool_input_json)
}

/// Values a filter's picker shows at once; PgUp and PgDn move by as many.
pub const PICK_ROWS: usize = 12;

/// Whether a value typed in a picker can be set though nothing listed has it: a repository,
/// or a label as `key=value` (the hub may hold sessions the client has not loaded).
fn typed_value_fits(field: usize, typed: &str) -> bool {
    let t = typed.trim();
    match field {
        2 => !t.is_empty(),
        3 => t.split_once('=').is_some_and(|(k, v)| !k.trim().is_empty() && !v.trim().is_empty()),
        _ => false,
    }
}

/// The Agents tab's filter fields, in the form's order.
pub const FILTER_FIELDS: [&str; 4] = ["Machine", "Launched by", "Repository", "Label"];

/// The filter with one field set to `value` (a label as `key=value`; empty clears it).
fn with_field(f: &SessionsFilter, field: usize, value: &str) -> SessionsFilter {
    let mut f = f.clone();
    match field {
        0 => f.node_id = value.to_string(),
        1 => f.launcher = value.to_string(),
        2 => f.repo = value.to_string(),
        _ => {
            f.labels.clear();
            if let Some((k, v)) = value.split_once('=') {
                f.labels.insert(k.to_string(), v.to_string());
            }
        }
    }
    f
}

/// A day typed for a token's expiry, `YYYY-MM-DD` from its start in UTC as `saarthi ctl`
/// takes it, or `clear` (0).
pub fn expiry_ms(text: &str) -> Option<i64> {
    if text == "clear" {
        return Some(0);
    }
    let d: jiff::civil::Date = text.parse().ok()?;
    Some(d.to_zoned(jiff::tz::TimeZone::UTC).ok()?.timestamp().as_millisecond())
}

/// A time as the day it falls on in UTC, `YYYY-MM-DD`.
fn day(ms: i64) -> String {
    jiff::Timestamp::from_millisecond(ms)
        .map(|t| t.to_zoned(jiff::tz::TimeZone::UTC).date().to_string())
        .unwrap_or_default()
}

/// Working, as the core counts it: on a turn, or with shells running in the background.
pub fn at_work(s: &Session) -> bool {
    saarthi_core::lists::session_working(&saarthi_core::session_info(s.clone()))
}

/// How many shells Claude runs in the background for a session now.
pub fn running_shells(s: &Session) -> usize {
    s.background_tasks.iter().filter(|t| t.status == "running").count()
}

/// `1 shell`, `3 shells`.
pub fn shells(n: usize) -> String {
    if n == 1 { "1 shell".into() } else { format!("{n} shells") }
}

pub fn busy(s: &Session) -> bool {
    s.status() == SessionStatus::Busy
}

/// The keys the dashboard reads, independent of the terminal library.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Key {
    Char(char),
    Ctrl(char),
    Enter,
    Esc,
    Tab,
    BackTab,
    Backspace,
    Up,
    Down,
    Left,
    Right,
    PageUp,
    PageDown,
    Home,
    End,
}

/// The account a new session's form starts it under, for its model list: the picked
/// token, the node's default for "node default", none for the machine's own login.
pub fn form_account(node: &Node, accounts: &[(String, Option<String>)], at: usize) -> String {
    match accounts.get(at) {
        Some((_, Some(name))) => name.clone(),
        Some((_, None)) => node.default_claude_token.clone(),
        None => String::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use saarthi_harness::{Harness, Origin};
    use saarthi_proto::control::v1::{PendingClosedOnNode, PendingOnNode};
    use saarthi_proto::event::v1::PendingClosed;

    fn node(id: &str, connected: bool) -> Node {
        Node {
            id: id.into(),
            name: format!("{id}-name"),
            connected,
            spawn_roots: vec!["/w".into()],
            ..Default::default()
        }
    }

    fn session(node: &str, id: &str, started_ms: i64) -> Session {
        Session {
            id: id.into(),
            node_id: node.into(),
            cwd: format!("/w/{id}"),
            started_ms,
            caps: Some(caps(Origin::Wrapped)),
            ..Default::default()
        }
    }

    fn caps(origin: Origin) -> Caps {
        saarthi_harness::wire::caps(&saarthi_harness::claude::Claude.caps(origin))
    }

    fn pending(id: &str, kind: PendingKind, input: &str) -> PendingRequest {
        PendingRequest {
            id: id.into(),
            session_id: "s1".into(),
            kind: kind.into(),
            tool_name: "Bash".into(),
            tool_input_json: input.into(),
            created_ms: 1,
        }
    }

    fn state() -> State {
        let mut s = State::new("http://hub");
        s.load(
            vec![node("a", true), node("b", false)],
            vec![session("a", "s1", 1), session("a", "s2", 2), session("b", "s3", 3)],
            vec![],
            vec![],
        );
        s
    }

    #[test]
    fn the_agents_list_has_what_waits_first_then_working_then_ready_and_tabs_switch() {
        let mut s = state();
        let mut working = session("a", "s1", 1);
        working.status = SessionStatus::Busy.into();
        s.apply(update::Body::Session(working));
        assert_eq!(
            s.rows(),
            [
                Row::Section("working", 1),
                Row::Session("a".into(), "s1".into()),
                Row::Section("ready", 2),
                Row::Session("b".into(), "s3".into()),
                Row::Session("a".into(), "s2".into()),
            ]
        );
        assert_eq!(s.row, 1, "never on a heading");
        s.key(Key::Down);
        assert_eq!(s.row, 3, "over the heading");
        s.apply(update::Body::Pending(PendingOnNode {
            node_id: "a".into(),
            request: Some(pending("p1", PendingKind::Permission, r#"{"command":"ls"}"#)),
        }));
        assert_eq!(s.rows()[..2], [Row::Section("waiting for you", 1), Row::Waiting("a".into(), "p1".into())]);
        s.row = 1;
        assert_eq!(
            s.key(Key::Enter),
            Some(Action::Open { node: "a".into(), session: "s1".into() }),
            "a request opens its session"
        );
        s.key(Key::Char('3'));
        assert_eq!(s.tab, Tab::Machines);
        s.key(Key::Tab);
        assert_eq!(s.tab, Tab::Accounts);
        s.key(Key::Tab);
        assert_eq!(s.tab, Tab::Stats);
        s.key(Key::Tab);
        assert_eq!(s.tab, Tab::Agents);
    }

    #[test]
    fn updates_add_end_and_close() {
        let mut s = state();
        let mut ended = session("a", "s1", 1);
        ended.ended_ms = Some(5);
        s.apply(update::Body::Session(ended));
        assert!(!s.sessions.contains_key(&("a".into(), "s1".into())));
        s.apply(update::Body::Pending(PendingOnNode {
            node_id: "a".into(),
            request: Some(pending("p1", PendingKind::Permission, r#"{"command":"ls -la\nmore"}"#)),
        }));
        assert_eq!(s.waiting_for("a", "s1"), 1);
        assert_eq!(summary(&s.pending[0].1), "Bash  ls -la");
        s.apply(update::Body::PendingClosed(PendingClosedOnNode {
            node_id: "a".into(),
            closed: Some(PendingClosed { pending_id: "p1".into(), ..Default::default() }),
        }));
        assert!(s.pending.is_empty());
    }

    #[test]
    fn a_session_takes_a_prompt_an_interrupt_and_a_confirmed_kill() {
        let mut s = state();
        s.key(Key::Down);
        assert_eq!(s.key(Key::Enter), Some(Action::Open { node: "a".into(), session: "s2".into() }));
        assert_eq!(s.key(Key::Char('p')), None);
        for c in "go on".chars() {
            s.key(Key::Char(c));
        }
        assert_eq!(
            s.key(Key::Enter),
            Some(Action::Prompt { node: "a".into(), session: "s2".into(), text: "go on".into() })
        );
        assert_eq!(s.key(Key::Char('i')), Some(Action::Interrupt { node: "a".into(), session: "s2".into() }));
        assert_eq!(s.key(Key::Char('x')), None);
        assert_eq!(s.key(Key::Char('n')), None, "anything but y cancels");
        assert_eq!(s.mode(), &Mode::Normal);
        s.key(Key::Char('x'));
        assert_eq!(s.key(Key::Char('y')), Some(Action::Kill { node: "a".into(), session: "s2".into() }));
    }

    #[test]
    fn an_open_session_follows_its_end_scrolls_back_and_keeps_its_row_as_older_rows_come() {
        let mut s = state();
        s.open("a", "s2", 30);
        assert_eq!(s.screen.as_ref().map(|sc| (sc.cursor, sc.follow)), Some((29, true)));
        s.rows_changed(32, 0);
        assert_eq!(s.screen.as_ref().unwrap().cursor, 31, "following the end");
        s.key(Key::Up);
        s.key(Key::PageUp);
        let sc = s.screen.as_ref().unwrap();
        assert_eq!((sc.cursor, sc.follow), (20, false));
        // a row taller than the window scrolls line by line before the cursor moves on
        sc.below.set(true);
        s.key(Key::Down);
        let sc = s.screen.as_ref().unwrap();
        assert_eq!((sc.cursor, sc.scroll.get()), (20, 1));
        sc.below.set(false);
        sc.above.set(true);
        s.key(Key::Up);
        assert_eq!(s.screen.as_ref().unwrap().scroll.get(), 0);
        s.screen.as_ref().unwrap().above.set(false);
        // older rows come in above: the cursor stays on its row
        s.rows_changed(42, 10);
        assert_eq!(s.screen.as_ref().unwrap().cursor, 30);
        // with the box empty Enter folds or opens the row; typed, it sends
        assert_eq!(s.key(Key::Enter), Some(Action::Activate { row: 30 }));
        assert_eq!(s.key(Key::Ctrl('n')), Some(Action::JumpPrompt { forward: true }));
        assert_eq!(s.key(Key::Home), Some(Action::Older));
        // drafts (item 7): what is typed is kept on the hub once typing pauses; a change made
        // elsewhere replaces the box, but not just after typing here; ctrl-e edits in $EDITOR
        s.key(Key::Char('d'));
        let edited = s.screen.as_ref().unwrap().draft_edited_ms;
        assert!(edited > 0);
        assert_eq!(s.draft_to_save(edited + 100), None, "still typing");
        assert_eq!(s.draft_to_save(edited + 600), Some(("a".into(), "s2".into(), "d".into())));
        assert_eq!(s.draft_to_save(edited + 5_000), None, "kept already");
        let elsewhere = |text: &str| saarthi_proto::control::v1::Draft {
            node_id: "a".into(),
            session_id: "s2".into(),
            text: text.into(),
            updated_ms: 1,
            by: "phone".into(),
        };
        s.apply_draft(elsewhere("from the phone"), edited + 500);
        assert_eq!(s.screen.as_ref().unwrap().draft, "d", "typed here just now");
        s.apply_draft(elsewhere("from the phone"), edited + 3_000);
        assert_eq!(s.screen.as_ref().unwrap().draft, "from the phone");
        assert_eq!(s.draft_to_save(edited + 10_000), None, "what the hub has");
        assert_eq!(s.key(Key::Ctrl('e')), Some(Action::EditDraft));
        // copying takes ctrl here: letters go into the box (item 13)
        let row = s.screen.as_ref().unwrap().cursor;
        assert_eq!(s.key(Key::Ctrl('y')), Some(Action::CopyRow { row }));
        assert_eq!(s.key(Key::Ctrl('v')), Some(Action::SelectFrom { row }));
        s.key(Key::Ctrl('l'));
        assert!(s.screen.as_ref().unwrap().draft.is_empty());
        let cleared = s.screen.as_ref().unwrap().draft_edited_ms;
        assert_eq!(s.draft_to_save(cleared + 600), Some(("a".into(), "s2".into(), String::new())));
        // ? with the box empty shows the keys (item 6); scrolls; esc closes
        assert_eq!(s.key(Key::Char('?')), None);
        assert_eq!(s.mode(), &Mode::Help { scroll: 0 });
        s.key(Key::Down);
        s.key(Key::PageDown);
        assert_eq!(s.mode(), &Mode::Help { scroll: 1 + PAGE_ROWS as u16 });
        s.key(Key::Esc);
        assert_eq!(s.mode(), &Mode::Normal);
        for k in [Key::Char('h'), Key::Char('i'), Key::Ctrl('j'), Key::Char('x')] {
            assert_eq!(s.key(k), None, "typing");
        }
        // with text in the box, ? is typed
        s.key(Key::Char('?'));
        assert_eq!(s.mode(), &Mode::Normal);
        s.key(Key::Backspace);
        assert_eq!(s.screen.as_ref().unwrap().draft, "hi\nx");
        assert_eq!(
            s.key(Key::Enter),
            Some(Action::Prompt { node: "a".into(), session: "s2".into(), text: "hi\nx".into() })
        );
        assert!(s.screen.as_ref().unwrap().follow, "sending goes back to the end");
        // the model, picked from a list starting at the one in use
        s.screen.as_mut().unwrap().model = Some(("Sonnet 5.5".into(), "high".into()));
        s.key(Key::Ctrl('o'));
        assert_eq!(s.mode(), &Mode::Model { node: "a".into(), session: "s2".into(), at: 2, effort: 2 });
        s.key(Key::Up);
        // and its effort, ←→ (item 29)
        s.key(Key::Right);
        assert_eq!(
            s.key(Key::Enter),
            Some(Action::SetModel {
                node: "a".into(),
                session: "s2".into(),
                model: "opus".into(),
                effort: "xhigh".into()
            })
        );
        // with the account's list from the hub (ADR-0093): the aliases, then each model,
        // starting at the one in use, and only the efforts it takes
        let m = |id: &str, name: &str, line: &str, efforts: &[&str]| saarthi_core::models::ModelInfo {
            id: id.into(),
            display_name: name.into(),
            line: line.into(),
            efforts: efforts.iter().map(|e| e.to_string()).collect(),
        };
        let all = ["low", "medium", "high", "xhigh", "max"];
        s.models.insert(
            String::new(),
            vec![
                m("claude-opus-5-6", "Claude Opus 5.6", "opus", &all),
                m("claude-sonnet-5-6", "Claude Sonnet 5.6", "sonnet", &all),
                m("claude-sonnet-4-6", "Claude Sonnet 4.6", "sonnet", &["low", "medium", "high", "max"]),
            ],
        );
        s.screen.as_mut().unwrap().model = Some(("Sonnet 5.6".into(), "max".into()));
        s.key(Key::Ctrl('o'));
        // opus, sonnet, then Opus 5.6, Sonnet 5.6, Sonnet 4.6
        assert_eq!(s.mode(), &Mode::Model { node: "a".into(), session: "s2".into(), at: 3, effort: 4 });
        s.key(Key::Down);
        assert_eq!(
            s.mode(),
            &Mode::Model { node: "a".into(), session: "s2".into(), at: 4, effort: 3 },
            "the effort within those it takes"
        );
        assert_eq!(
            s.key(Key::Enter),
            Some(Action::SetModel {
                node: "a".into(),
                session: "s2".into(),
                model: "claude-sonnet-4-6".into(),
                effort: "max".into()
            })
        );
        s.models.clear();
        // another of the hub's accounts, starting at the one it runs under (ADR-0086)
        assert_eq!(s.key(Key::Ctrl('t')), None);
        assert!(s.status.as_ref().unwrap().0.contains("own login"), "{:?}", s.status);
        s.sessions.get_mut(&("a".to_string(), "s2".to_string())).unwrap().claude_token = "work".into();
        s.tokens = ["personal", "work"].map(|n| ClaudeToken { name: n.into(), ..Default::default() }).to_vec();
        s.key(Key::Ctrl('t'));
        assert_eq!(s.mode(), &Mode::Account { node: "a".into(), session: "s2".into(), at: 1 });
        s.key(Key::Up);
        assert_eq!(
            s.key(Key::Enter),
            Some(Action::SwitchAccount { node: "a".into(), session: "s2".into(), account: "personal".into() })
        );
        // a queued prompt sent now or dropped
        assert_eq!(s.key(Key::Ctrl('u')), None, "nothing queued");
        s.screen.as_mut().unwrap().queued = vec![("q1".into(), "later".into())];
        assert_eq!(
            s.key(Key::Ctrl('k')),
            Some(Action::Unqueue { node: "a".into(), session: "s2".into(), id: "q1".into(), send: false })
        );
        assert_eq!(s.key(Key::Ctrl('c')), Some(Action::Interrupt { node: "a".into(), session: "s2".into() }));
        // Tab takes the suggested next prompt into the empty box
        s.sessions.get_mut(&("a".into(), "s2".into())).unwrap().prompt_suggestion = "commit this".into();
        assert_eq!(s.key(Key::Tab), None);
        assert_eq!(s.screen.as_ref().unwrap().draft, "commit this");
        s.key(Key::Esc);
        // Shift+Tab: the next mode in Claude Code's cycle, once the session's mode is known
        assert_eq!(s.key(Key::BackTab), None, "not known yet");
        s.sessions.get_mut(&("a".into(), "s2".into())).unwrap().permission_mode = "plan".into();
        assert_eq!(
            s.key(Key::BackTab),
            Some(Action::SetPermissionMode { node: "a".into(), session: "s2".into(), mode: "auto".into() })
        );
        // ctrl-b: its background shells, one's output fetched and shown, a running one stopped
        assert_eq!(s.key(Key::Ctrl('b')), None, "none");
        assert_eq!(s.mode(), &Mode::Normal);
        let shell = |id: &str, status: &str| BackgroundTask {
            id: id.into(),
            status: status.into(),
            kind: "shell".into(),
            ..Default::default()
        };
        s.sessions.get_mut(&("a".into(), "s2".into())).unwrap().background_tasks =
            vec![shell("b1", "completed"), shell("b2", "running")];
        s.key(Key::Ctrl('b'));
        // the running one first (item 8)
        let (a, s2, b2) = ("a".to_string(), "s2".to_string(), "b2".to_string());
        assert_eq!(
            s.key(Key::Char('s')),
            Some(Action::StopTask { node: a.clone(), session: s2.clone(), task: b2.clone() })
        );
        s.key(Key::Down);
        assert_eq!(s.key(Key::Char('s')), None, "an ended one is not stopped");
        s.key(Key::Up);
        // what the shell under the cursor wrote, for the detail pane (item 28): asked once it
        // is reached, one at a time, again after three seconds while it runs
        let key = (a.clone(), s2.clone(), b2.clone());
        assert_eq!(s.due_sheet(1_000), Some(key.clone()));
        assert_eq!(s.due_sheet(9_000), None, "one in flight");
        s.sheet_arrived(key.clone(), Ok(("tick 1".into(), false)));
        assert_eq!(s.due_sheet(2_000), None, "just fetched");
        assert_eq!(s.due_sheet(4_000), Some(key), "it runs: followed");
        s.sheet_arrived((a.clone(), s2.clone(), b2.clone()), Ok(("tick 2".into(), false)));
        // its detail pane: → gives it the keys, ← takes them back; y copies the command and V
        // selects from the detail, anywhere in the sheet
        s.sessions.get_mut(&("a".into(), "s2".into())).unwrap().background_tasks[1].command = "make all".into();
        s.key(Key::Right);
        assert!(s.sheet_focus);
        s.key(Key::Down);
        assert!(matches!(s.mode(), Mode::Tasks { at: 0, .. }), "↓ scrolls the detail, not the list");
        assert_eq!(s.key(Key::Char('y')), Some(Action::Copy { text: "make all".into(), what: "its command".into() }));
        s.key(Key::Left);
        assert!(!s.sheet_focus);
        assert_eq!(s.key(Key::Char('V')), None);
        assert!(matches!(s.mode(), Mode::Select { lines, at: 0, .. } if lines[0] == "make all"), "{:?}", s.mode());
        s.key(Key::Esc);
        assert!(matches!(s.mode(), Mode::Tasks { .. }));
        assert_eq!(
            s.key(Key::Enter),
            Some(Action::TaskOutput { node: a.clone(), session: s2.clone(), task: b2.clone() })
        );
        s.show_output(a.clone(), s2.clone(), b2.clone(), "tick 1\ntick 2\n".into(), false);
        s.key(Key::Up);
        assert!(matches!(s.mode(), Mode::Output { back: 1, .. }));
        assert_eq!(
            s.key(Key::Char('r')),
            Some(Action::TaskOutput { node: a.clone(), session: s2.clone(), task: b2.clone() })
        );
        // it follows a running shell: asked again after three seconds, its scroll kept
        let fetched = s.output_fetched_ms;
        assert_eq!(s.due_output(fetched + 1_000), None);
        assert_eq!(
            s.due_output(fetched + 3_000),
            Some(Action::TaskOutput { node: a.clone(), session: s2.clone(), task: b2.clone() })
        );
        // fetched in the background (item 10): one at a time, its answer moving the output
        s.asked_output(&a, &s2, &b2);
        assert_eq!(s.due_output(s.output_fetched_ms + 10_000), None, "one in flight");
        s.output_arrived(a.clone(), s2.clone(), b2.clone(), Ok(("tick 1\ntick 2\ntick 3\n".into(), false)));
        assert!(matches!(s.mode(), Mode::Output { back: 1, text, .. } if text.ends_with("tick 3\n")));
        s.key(Key::Esc);
        assert_eq!(s.mode(), &Mode::Tasks { node: a.clone(), session: s2.clone(), at: 0 });
        // copied (item 13): all of it with y; V selects lines, ↑ extends, y copies them
        assert_eq!(
            s.key(Key::Enter),
            Some(Action::TaskOutput { node: a.clone(), session: s2.clone(), task: b2.clone() })
        );
        s.show_output(a.clone(), s2.clone(), b2.clone(), "one\ntwo\nthree".into(), false);
        assert_eq!(
            s.key(Key::Char('y')),
            Some(Action::Copy { text: "one\ntwo\nthree".into(), what: "its output".into() })
        );
        assert_eq!(s.key(Key::Char('V')), None);
        assert!(matches!(s.mode(), Mode::Select { at: 2, anchor: 2, .. }), "{:?}", s.mode());
        s.key(Key::Up);
        assert_eq!(s.key(Key::Char('y')), Some(Action::Copy { text: "two\nthree".into(), what: "2 lines".into() }));
        assert!(matches!(s.mode(), Mode::Output { .. }), "back over the output");
        s.key(Key::Char('V'));
        s.key(Key::Esc);
        assert!(matches!(s.mode(), Mode::Output { .. }), "esc cancels the selection");
        s.key(Key::Esc);
        // the latest asked for wins: an earlier answer still on its way is dropped (T15)
        s.asked_output(&a, &s2, "b1");
        s.asked_output(&a, &s2, &b2);
        s.output_arrived(a.clone(), s2.clone(), "b1".into(), Ok(("old".into(), false)));
        assert!(matches!(s.mode(), Mode::Tasks { .. }), "not b1's");
        s.output_arrived(a.clone(), s2.clone(), b2.clone(), Ok(("new".into(), false)));
        assert!(matches!(s.mode(), Mode::Output { task, .. } if task == &b2));
        s.key(Key::Esc);
        // an answer that comes after esc left the sheet opens nothing
        s.asked_output(&a, &s2, &b2);
        s.key(Key::Esc);
        s.output_arrived(a.clone(), s2.clone(), b2.clone(), Ok(("late".into(), false)));
        assert_eq!(s.mode(), &Mode::Normal);
        assert_eq!(s.output_asked, None);
        s.key(Key::Ctrl('b'));
        assert_eq!(s.mode(), &Mode::Tasks { node: a, session: s2, at: 0 });
        s.key(Key::Esc);
        // ctrl-l clears what is typed; esc goes back with it kept, sent to the hub at once
        s.key(Key::Char('z'));
        assert_eq!(s.key(Key::Ctrl('l')), None);
        assert!(s.screen.as_ref().unwrap().draft.is_empty());
        s.key(Key::Char('y'));
        assert_eq!(s.key(Key::Esc), Some(Action::Close));
        assert_eq!(s.screen.as_ref().unwrap().draft, "y");
        let (_, _, kept) = s.draft_on_leaving().expect("not yet on the hub");
        assert_eq!(kept, "y");
        assert_eq!(s.draft_on_leaving(), None, "once");
    }

    #[test]
    fn stats_load_on_first_showing_and_change_grouping_and_period_and_labels_are_typed() {
        let mut s = state();
        assert_eq!(s.key(Key::Char('5')), Some(Action::StatsLoad));
        assert_eq!((s.stats.by, s.stats.range), (0, 1), "by project over 30 days");
        assert_eq!(s.key(Key::Char('4')), None);
        assert_eq!(s.key(Key::Char('5')), None, "asked once");
        assert_eq!(s.key(Key::Char('g')), Some(Action::StatsLoad));
        assert_eq!(s.key(Key::Char('t')), Some(Action::StatsLoad));
        assert_eq!((STATS_BY[s.stats.by], STATS_RANGE[s.stats.range].0), ("account", "90 days"));
        assert_eq!(s.key(Key::Char('r')), Some(Action::StatsLoad));
        // labels on a session of the Agents tab
        s.key(Key::Char('1'));
        let (at, session) = s.selected_session().unwrap();
        assert_eq!(s.key(Key::Char('L')), None);
        for c in "project=app -job".chars() {
            s.key(Key::Char(c));
        }
        assert_eq!(
            s.key(Key::Enter),
            Some(Action::SetLabels {
                node: at,
                session,
                set: vec![("project".into(), "app".into())],
                remove: vec!["job".into()]
            })
        );
        assert!(parse_labels("oops").is_err());
        // the new-session form starts from this person's draft, and keeps what is typed
        s.nodes.insert("a".into(), node("a", true));
        s.apply_draft(
            saarthi_proto::control::v1::Draft { text: "plan the release".into(), ..Default::default() },
            now_ms(),
        );
        s.key(Key::Char('n'));
        let Mode::New(f) = s.mode() else { panic!("{:?}", s.mode()) };
        assert_eq!(f.prompt, "plan the release");
        s.key(Key::Down);
        s.key(Key::Char('!'));
        assert_eq!(s.new_draft, "plan the release!");
        let t = s.new_draft_edited_ms;
        assert_eq!(s.draft_to_save(t + 600), Some((String::new(), String::new(), "plan the release!".into())));
        s.key(Key::Esc);
        // v hides the preview pane, and shows it again (item 5)
        assert!(!s.no_preview);
        assert_eq!(s.key(Key::Char('v')), None);
        assert!(s.no_preview);
        s.key(Key::Char('v'));
        assert!(!s.no_preview);
    }

    #[test]
    fn history_lists_by_day_searches_pages_and_resumes_or_deletes_an_ended_session() {
        let mut s = state();
        assert_eq!(s.key(Key::Char('2')), Some(Action::HistoryLoad { more: false }));
        assert_eq!(s.key(Key::Char('1')), None);
        assert_eq!(s.key(Key::Char('2')), None, "asked once");
        let item = |id: &str, ended: bool, at: i64| {
            let session = saarthi_core::SessionInfo {
                node_id: "a".into(),
                id: id.into(),
                cwd: "/w/repo".into(),
                started_ms: at,
                ended_ms: ended.then_some(at + 1),
                caps: saarthi_core::Caps { resume: true, fork: true, ..Default::default() },
                ..Default::default()
            };
            HistoryItem { session, title: String::new(), input_tokens: 0, output_tokens: 0, cost_usd: 0.0, messages: 0 }
        };
        s.history_page((0..50).map(|i| item(&format!("s{i}"), i > 0, 1_000_000 - i)).collect(), false);
        assert!(s.history.more);
        assert_eq!(
            s.listed()[0],
            Listed {
                node: "a".into(),
                session: "s0".into(),
                ended: false,
                cwd: "/w/repo".into(),
                resume: true,
                fork: true
            }
        );
        // the running one is neither resumed nor deleted
        assert_eq!(s.key(Key::Char('R')), None);
        assert_eq!(s.key(Key::Char('D')), None);
        s.key(Key::Down);
        assert_eq!(s.key(Key::Char('R')), None);
        assert!(matches!(s.mode(), Mode::Resume { session, .. } if session == "s1"));
        s.key(Key::Right);
        s.key(Key::Char('g'));
        s.key(Key::Char('o'));
        s.tokens = vec![ClaudeToken { name: "work".into(), ..Default::default() }];
        assert_eq!(
            s.key(Key::Enter),
            Some(Action::Resume {
                node: "a".into(),
                session: "s1".into(),
                prompt: "go".into(),
                account: Some("work".into())
            })
        );
        assert_eq!(s.key(Key::Char('D')), None);
        assert_eq!(s.key(Key::Char('y')), Some(Action::DeleteSession { node: "a".into(), session: "s1".into() }));
        assert_eq!(s.key(Key::Enter), Some(Action::Open { node: "a".into(), session: "s1".into() }));
        // F forks it (ADR-0087): onto its own machine in its own directory, or onto another in a
        // directory of the same name under that machine's root; it runs as it ran
        s.nodes.insert("a".into(), node("a", true));
        s.nodes.insert("b".into(), Node { spawn_roots: vec!["/home/b".into()], ..node("b", true) });
        assert_eq!(s.key(Key::Char('F')), None);
        let Mode::New(f) = s.mode() else { panic!("{:?}", s.mode()) };
        assert_eq!((f.cwd.as_str(), f.fork.as_ref().map(|o| o.session.as_str())), ("/w/repo", Some("s1")));
        s.key(Key::Right);
        let Mode::New(f) = s.mode() else { panic!("{:?}", s.mode()) };
        assert_eq!(f.cwd, "/home/b/repo");
        for k in [Key::Tab, Key::Tab, Key::Char('h'), Key::Char('i')] {
            s.key(k);
        }
        assert_eq!(
            s.key(Key::Enter),
            Some(Action::Fork {
                node: "a".into(),
                session: "s1".into(),
                to: "b".into(),
                cwd: "/home/b/repo".into(),
                prompt: "hi".into(),
                model: String::new(),
                token: None
            })
        );
        // the History filter (item 9): a machine asks the hub again; a repository keeps to
        // what is loaded, at once
        assert_eq!(s.key(Key::Char('f')), None);
        assert_eq!(s.mode(), &Mode::Filter { field: 0, history: true, pick: None });
        s.key(Key::Enter);
        s.key(Key::Down);
        assert_eq!(s.key(Key::Enter), Some(Action::HistoryLoad { more: false }));
        assert_eq!(s.history.filter.node_id, "a");
        let before = s.listed().len();
        s.key(Key::Down);
        s.key(Key::Down);
        s.key(Key::Enter);
        s.key(Key::Down);
        assert_eq!(s.key(Key::Enter), None, "the repository asks nothing");
        assert!(!s.history.filter.repo.is_empty());
        assert!(s.listed().len() <= before);
        assert_eq!(s.key(Key::Char('c')), Some(Action::HistoryLoad { more: false }));
        assert_eq!(s.history.filter, SessionsFilter::default());
        assert_eq!(s.listed().len(), before);
        s.key(Key::Esc);
        // at the end, ↓ asks for the next page
        s.key(Key::End);
        for _ in 0..60 {
            s.key(Key::Down);
        }
        assert_eq!(s.history.row, 49);
        assert_eq!(s.key(Key::Down), Some(Action::HistoryLoad { more: true }));
        // a search, and esc back to the pages
        assert_eq!(s.key(Key::Char('/')), None);
        for c in "fix".chars() {
            s.key(Key::Char(c));
        }
        assert_eq!(s.key(Key::Enter), Some(Action::Search { query: "fix".into() }));
        s.history.query = "fix".into();
        s.key(Key::Esc);
        assert!(s.history.query.is_empty());
        // a prompt typed in an open ended session resumes it
        s.open("a", "s3", 4);
        for c in "more".chars() {
            s.key(Key::Char(c));
        }
        assert_eq!(
            s.key(Key::Enter),
            Some(Action::Resume { node: "a".into(), session: "s3".into(), prompt: "more".into(), account: None })
        );
    }

    #[test]
    fn machines_show_health_switch_keep_awake_and_take_a_default_account_and_accounts_change() {
        let mut s = state();
        s.tokens = vec![ClaudeToken { name: "work".into(), default_model: "opus".into(), ..Default::default() }];
        s.key(Key::Char('3'));
        assert_eq!(s.key(Key::Enter), Some(Action::Health { node: "a".into() }));
        assert_eq!(s.key(Key::Down), Some(Action::Health { node: "b".into() }), "its health the first time");
        s.health.insert(
            "b".into(),
            vec![HealthPoint {
                time_ms: 1,
                metrics: vec![saarthi_core::MetricValue { name: "node.keep_awake_enabled".into(), value: 1.0 }],
            }],
        );
        assert_eq!(s.key(Key::Char('w')), Some(Action::SetKeepAwake { node: "b".into(), on: false }));
        s.key(Key::Char('a'));
        s.key(Key::Down);
        assert_eq!(s.key(Key::Enter), Some(Action::SetDefaultAccount { node: "b".into(), name: String::new() }));
        s.key(Key::Char('4'));
        s.key(Key::Char('m'));
        assert_eq!(s.mode(), &Mode::AccountModel { name: "work".into(), at: 2 });
        s.key(Key::Up);
        s.key(Key::Up);
        assert_eq!(s.key(Key::Enter), Some(Action::SetAccountModel { name: "work".into(), model: String::new() }));
        s.key(Key::Char('e'));
        for c in "2027-01-31".chars() {
            s.key(Key::Char(c));
        }
        assert_eq!(s.key(Key::Enter), Some(Action::SetExpiry { name: "work".into(), expires_ms: 1_801_353_600_000 }));
        s.key(Key::Char('e'));
        s.key(Key::Char('x'));
        assert_eq!(s.key(Key::Enter), None, "not a day: it stays open");
    }

    #[test]
    fn the_agents_tab_is_filtered_by_machine_launcher_repository_and_label() {
        let mut s = state();
        s.you = "client:ctl".into();
        s.sessions.get_mut(&("a".into(), "s1".into())).unwrap().launched_by = "client:ctl".into();
        s.sessions.get_mut(&("a".into(), "s2".into())).unwrap().labels.insert("job".into(), "7".into());
        let shown = |s: &State| {
            s.rows()
                .iter()
                .filter_map(|r| if let Row::Session(_, id) = r { Some(id.clone()) } else { None })
                .collect::<Vec<_>>()
        };
        assert_eq!(shown(&s).len(), 3);
        assert_eq!(s.key(Key::Char('f')), None);
        // the machine, picked from its list (item 14): "any" first, then a and b
        s.key(Key::Enter);
        assert!(matches!(s.mode(), Mode::Filter { pick: Some(_), .. }));
        s.key(Key::Down);
        assert_eq!(s.key(Key::Enter), Some(Action::FilterChanged));
        assert_eq!(shown(&s), ["s2", "s1"]);
        assert_eq!(s.filter_choices(0)[1].2, 2, "a keeps two");
        assert_eq!(s.mode(), &Mode::Filter { field: 0, history: false, pick: None });
        s.key(Key::Backspace);
        assert_eq!(s.filter.node_id, "");
        // launched by you, found by typing
        s.key(Key::Down);
        s.key(Key::Enter);
        for c in "YO".chars() {
            s.key(Key::Char(c));
        }
        assert_eq!(
            s.picked(1, false, "YO")[0].0,
            saarthi_core::lists::YOU,
            "you first, then this client's own launcher"
        );
        s.key(Key::Enter);
        assert_eq!(s.filter.launcher, "you");
        assert_eq!(shown(&s), ["s1"]);
        s.key(Key::Char('c'));
        // a label: a typed one nothing has keeps nothing; a listed one keeps s2
        s.key(Key::Down);
        s.key(Key::Down);
        s.key(Key::Enter);
        for c in "nope".chars() {
            s.key(Key::Char(c));
        }
        assert_eq!(s.key(Key::Enter), None, "not key=value: stays open");
        assert!(matches!(s.mode(), Mode::Filter { pick: Some(_), .. }));
        s.key(Key::Ctrl('l'));
        for c in "job".chars() {
            s.key(Key::Char(c));
        }
        s.key(Key::Enter);
        assert_eq!(shown(&s), ["s2"]);
        assert_eq!(s.key(Key::Esc), None);
        assert_eq!(s.mode(), &Mode::Normal);
    }

    /// A question the transcript shows open and the hub does not hold (items 26 and 27): its
    /// keys answer it in the box, the answer going as `AnswerQuestion` for a session under
    /// saarthi run; one not under it is the terminal's.
    #[test]
    fn an_open_question_without_a_hold_is_answered_from_the_box() {
        let mut s = state();
        s.open("a", "s2", 5);
        let qs = saarthi_core::lists::questions_of(
            r#"{"questions":[{"question":"Fruit?","options":[{"label":"Apple"},{"label":"Banana"}]}]}"#,
        );
        s.screen.as_mut().unwrap().open_question = Some(qs.clone());
        s.sessions.get_mut(&("a".into(), "s2".into())).unwrap().caps = Some(caps(Origin::Bare));
        // not under saarthi run: said, nothing typed
        assert_eq!(s.key(Key::Char('2')), None);
        assert!(s.status.as_ref().is_some_and(|(t, e)| *e && t.contains("at its terminal")), "{:?}", s.status);
        assert_eq!(s.screen.as_ref().unwrap().draft, "", "not typed into the box either");
        // under saarthi run: 2 picks Banana and sends it
        s.sessions.get_mut(&("a".into(), "s2".into())).unwrap().caps = Some(caps(Origin::Wrapped));
        assert_eq!(
            s.key(Key::Char('2')),
            Some(Action::AnswerQuestion {
                node: "a".into(),
                session: "s2".into(),
                answers: vec![("Fruit?".into(), vec!["Banana".into()])]
            })
        );
    }

    #[test]
    fn a_request_is_allowed_denied_with_a_message_or_answered() {
        let mut s = state();
        let q = r#"{"questions":[{"question":"Which?","multiSelect":false,"options":[{"label":"A"},{"label":"B"}]},
                                 {"question":"Also?","multiSelect":true,"options":[{"label":"X"},{"label":"Y"},{"label":"Z"}]}]}"#;
        s.apply(update::Body::Pending(PendingOnNode {
            node_id: "a".into(),
            request: Some(pending("p1", PendingKind::Permission, r#"{"command":"ls"}"#)),
        }));
        s.row = 1;
        assert_eq!(s.key(Key::Char('a')), Some(Action::Allow { node: "a".into(), pending: "p1".into() }));
        s.key(Key::Char('d'));
        for c in "not that".chars() {
            s.key(Key::Char(c));
        }
        assert_eq!(
            s.key(Key::Enter),
            Some(Action::Deny { node: "a".into(), pending: "p1".into(), message: "not that".into() })
        );

        let mut question = pending("p2", PendingKind::Question, q);
        question.created_ms = 0;
        s.apply(update::Body::Pending(PendingOnNode { node_id: "a".into(), request: Some(question) }));
        s.row = 1;
        assert_eq!(s.key(Key::Char('a')), None, "a question is answered, not allowed");
        assert!(matches!(s.mode(), Mode::Answer { .. }));
        s.key(Key::Down);
        s.key(Key::Enter); // B
        s.key(Key::Char(' ')); // X
        s.key(Key::Down);
        s.key(Key::Down);
        s.key(Key::Char(' ')); // Z
        assert_eq!(
            s.key(Key::Enter),
            Some(Action::Answer {
                node: "a".into(),
                pending: "p2".into(),
                answers: vec![("Which?".into(), vec!["B".into()]), ("Also?".into(), vec!["X".into(), "Z".into()]),]
            })
        );
    }

    #[test]
    fn a_question_takes_a_number_or_the_persons_own_answer_and_is_asked_in_an_open_sessions_box() {
        let mut s = state();
        let q = r#"{"questions":[{"question":"Which?","multiSelect":false,"options":[{"label":"A","description":"the first"},{"label":"B"}]},
                                 {"question":"Why?","multiSelect":false,"options":[{"label":"X"}]}]}"#;
        s.apply(update::Body::Pending(PendingOnNode {
            node_id: "a".into(),
            request: Some(pending("p3", PendingKind::Question, q)),
        }));
        s.open("a", "s1", 3);
        // in the session's box: a number picks, then the own answer is typed
        assert_eq!(s.key(Key::Char('2')), None);
        assert!(matches!(s.mode(), Mode::Answer { at: 1, .. }), "{:?}", s.mode());
        s.key(Key::Down);
        for c in "because".chars() {
            s.key(Key::Char(c));
        }
        assert_eq!(
            s.key(Key::Enter),
            Some(Action::Answer {
                node: "a".into(),
                pending: "p3".into(),
                answers: vec![("Which?".into(), vec!["B".into()]), ("Why?".into(), vec!["because".into()])],
            })
        );
    }

    #[test]
    fn the_new_session_form_starts_on_a_spawnable_node_under_a_chosen_account() {
        let mut s = state();
        s.tokens = vec![ClaudeToken { name: "work".into(), ..Default::default() }];
        s.key(Key::Char('n'));
        let Mode::New(f) = s.mode() else { panic!("{:?}", s.mode()) };
        assert_eq!((f.cwd.as_str(), f.field), ("/w", 1));
        for c in "/x".chars() {
            s.key(Key::Char(c));
        }
        s.key(Key::Tab);
        for c in "fix it".chars() {
            s.key(Key::Char(c));
        }
        s.key(Key::Tab);
        s.key(Key::Right); // fable
        s.key(Key::Right); // opus
        s.key(Key::Tab);
        s.key(Key::Left); // bypass
        s.key(Key::Tab);
        s.key(Key::Right); // work
        assert_eq!(
            s.key(Key::Enter),
            Some(Action::Spawn {
                node: "a".into(),
                cwd: "/w/x".into(),
                prompt: "fix it".into(),
                model: "opus".into(),
                mode: "bypassPermissions".into(),
                token: Some("work".into()),
            })
        );
    }
}
