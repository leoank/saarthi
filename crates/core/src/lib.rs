//! The saarthi client core: everything a client does against the hub's control service, in
//! Rust, exposed to Kotlin (and later Swift) through UniFFI (ADR-0009). The app keeps the
//! hub's address and its token itself; the core holds the connection, keeps lists and
//! streams typed, and turns events into a conversation.

pub mod agents;
pub mod conversation;
mod demo;
mod error;
pub mod format;
mod hub;
pub mod lists;
pub mod markdown;
pub mod models;
pub mod opened;
pub mod projects;
pub mod rows;
mod streams;
mod tailnet;
mod types;
pub mod vocabulary;

pub use agents::{Agent, AgentState};
pub use conversation::{
    ContextUsage, Conversation, Item, Message, ModelInUse, ModelTotals, QueuedPrompt, Role, Sender, ToolKind,
    ToolResult, model_label,
};
pub use demo::{Demo, demo};
pub use error::CoreError;
pub use hub::Hub;
pub use streams::{
    EventListener, NotificationListener, ServiceResponse, Subscription, TerminalHandle, TerminalListener, WatchListener,
};
pub use tailnet::TailnetLogin;
pub use types::{
    BackgroundTask, Caps, Change, ClaudeTokenInfo, DraftInfo, HeaderInfo, HealthPoint, HistoryItem, MetricValue,
    NodeInfo, NotebookInfo, OlderPage, PendingInfo, Photo, ProfileInfo, PromptSent, Question, Resumed, SearchHit,
    SessionAbout, SessionFilter, SessionInfo, ShellInfo, StatsGroupInfo, StatsInfo, StatsSplitInfo, TaskOutput,
    session_info,
};

uniffi::setup_scaffolding!();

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

/// A model id as people say it: "Opus 5.5" for `claude-opus-5-5`.
#[uniffi::export]
pub fn model_name(id: String) -> String {
    model_label(&id)
}
