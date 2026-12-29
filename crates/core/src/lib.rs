//! The saarthi client core: everything a client does against the hub's control service, in
//! Rust, exposed to Kotlin (and later Swift) through UniFFI (ADR-0009). The app keeps the
//! hub's address and its token itself; the core holds the connection, keeps lists and
//! streams typed, and turns events into a conversation.

pub mod agents;
pub mod asked;
pub mod code;
pub mod commands;
pub mod conversation;
mod demo;
pub mod draft;
mod error;
pub mod folders;
pub mod format;
pub mod harnesses;
mod hub;
pub mod join;
pub mod lists;
pub mod live;
pub mod markdown;
pub mod models;
pub mod opened;
pub mod projects;
pub mod quotas;
pub mod rows;
pub mod sharing;
mod shell;
mod streams;
pub mod tailnet;
mod types;
pub mod vocabulary;
pub mod written;

pub use agents::{Agent, AgentState};
pub use asked::{AskedKind, AskedLine, CallInput};
pub use conversation::{
    ContextUsage, Conversation, Item, Message, ModelInUse, ModelTotals, QueuedPrompt, Role, Sender, ToolKind,
    ToolResult, model_label,
};
pub use demo::{Demo, demo};
pub use error::CoreError;
pub use folders::{
    FolderInfo, FolderLine, FolderLineKind, FolderProgram, FolderRuns, FolderTrust, Loud, RunsKind, Trusted,
    Unfollowed, Unread,
};
pub use harnesses::{HarnessInfo, runs_under};
pub use hub::Hub;
pub use join::{InviteInfo, JoinError, JoinKind, JoinLink, JoinedHub};
pub use live::{Change, HubState, Live, StateListener};
pub use quotas::{QuotaInfo, QuotaLine, QuotaPeriod, QuotaState, RefusedTurn, TurnWait, Unanswered};
pub use sharing::{OwnPart, PersonWeek, Sharing, WeekInfo};
pub use streams::{NotificationListener, ServiceResponse, Subscription, TerminalHandle, TerminalListener};
pub use tailnet::TailnetLogin;
pub use types::{
    BackgroundTask, Caps, ClaudeTokenInfo, DraftInfo, HeaderInfo, HealthPoint, HistoryItem, HistoryPage, LabelCounts,
    LabelValue, MetricValue, NodeInfo, NotebookInfo, PendingInfo, Photo, ProfileInfo, PromptSent, Question, Resumed,
    SearchHit, SendWhen, SessionAbout, SessionCounts, SessionFilter, SessionInfo, ShellInfo, StatsGroupInfo, StatsInfo,
    StatsSplitInfo, TaskOutput,
};
pub use types::{ForkWith, StartWith};

uniffi::setup_scaffolding!();

/// This library's version, the workspace's: the app shows it at start.
#[uniffi::export]
pub fn core_version() -> String {
    env!("CARGO_PKG_VERSION").to_string()
}

/// A model id as people say it: "Opus 5.5" for `claude-opus-5-5`.
#[uniffi::export]
pub fn model_name(id: String) -> String {
    model_label(&id)
}
