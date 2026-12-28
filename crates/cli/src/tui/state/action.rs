//! What the event loop is asked to do.

use saarthi_core::RefusedTurn;

use super::drafts::DraftKey;
use super::trust::Place;

impl Action {
    /// The prompt it sends, and whose draft that is; a fork's is under the session it forks.
    pub fn prompt(&self) -> Option<(DraftKey, &str)> {
        match self {
            Action::Prompt { node, session, text } => Some(((node.clone(), session.clone()), text)),
            Action::Resume { node, session, prompt, .. } | Action::Fork { node, session, prompt, .. } => {
                Some(((node.clone(), session.clone()), prompt))
            }
            Action::Spawn { prompt, .. } => Some((DraftKey::default(), prompt)),
            _ => None,
        }
    }

    /// What it answers: the request, or the session whose question no request holds.
    pub fn answers(&self) -> Option<String> {
        match self {
            Action::Answer { pending, .. } | Action::Deny { pending, .. } => Some(pending.clone()),
            Action::AnswerQuestion { session, .. } => Some(session.clone()),
            _ => None,
        }
    }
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
        /// The launch profile; empty for the node's own user.
        profile: String,
        node: String,
        cwd: String,
        prompt: String,
        model: String,
        mode: String,
        token: Option<String>,
        project: String,
        /// The agent, by its harness's name; empty for the machine's first.
        harness: String,
    },
    /// Open a session full screen, and close it.
    Open {
        node: String,
        session: String,
    },
    Close,
    /// Opens the conversation of one of the open session's agents.
    OpenAgent {
        id: String,
    },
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
    /// The prompt of a turn that was refused at a quota again: once that is raised to `most`, or under another account.
    SendAgain {
        session: String,
        refused: RefusedTurn,
        text: String,
        most: Option<f64>,
        account: Option<String>,
    },
    /// What a folder would have a session run; and to trust it as it was seen, or with nothing seen no more.
    LookAtFolder {
        at: Place,
    },
    TrustFolder {
        at: Place,
        seen: String,
    },
    RaiseQuota {
        quota: String,
        most: f64,
    },
    /// Sets and removes a session's labels (ADR-0088).
    SetLabels {
        node: String,
        session: String,
        set: Vec<(String, String)>,
        remove: Vec<String>,
    },
    /// Files sessions under a project; an empty one takes it off.
    SetProject {
        sessions: Vec<(String, String)>,
        project: String,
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
    /// The prompt is drawn another way from now on.
    PromptWay,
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
