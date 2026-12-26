//! The words and signs the clients say things in, each written once. A state's word and its sign in a
//! terminal are the design's (`docs/design/README.md`); its colour is each client's.

use crate::SessionInfo;
use crate::conversation::ToolKind;
use crate::lists::session_working;

/// How a session stands, at a glance.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum SessionState {
    /// It waits for a person.
    NeedsYou,
    /// On a turn, or with agents or shells still at work after it.
    Working,
    /// A request of its waits for its turn at a quota (ADR-0111); it goes on by itself.
    Waits,
    Ready,
    Ended,
}

/// How a session stands, with `waiting` of its requests open.
#[uniffi::export]
pub fn session_state(session: &SessionInfo, waiting: u32) -> SessionState {
    match session {
        s if s.ended_ms.is_some() => SessionState::Ended,
        _ if waiting > 0 => SessionState::NeedsYou,
        s if session_working(s) => SessionState::Working,
        _ => SessionState::Ready,
    }
}

#[uniffi::export]
pub fn state_word(state: SessionState) -> String {
    match state {
        SessionState::NeedsYou => "needs you",
        SessionState::Working => "working",
        SessionState::Waits => "waits for its turn",
        SessionState::Ready => "ready",
        SessionState::Ended => "ended",
    }
    .into()
}

/// A state's sign where it is a character and not drawn.
#[uniffi::export]
pub fn state_sign(state: SessionState) -> String {
    match state {
        SessionState::NeedsYou => "▸",
        SessionState::Working => "⊕",
        SessionState::Waits => "≡",
        SessionState::Ready => "▹",
        SessionState::Ended => "○",
    }
    .into()
}

/// A background shell's sign, by its status: at work as a session is, failed as the design has it.
#[uniffi::export]
pub fn task_sign(status: &str) -> String {
    match status {
        "running" => "⊕",
        "completed" => "✓",
        "failed" => "×",
        "killed" | "stopped" => "■",
        _ => "○",
    }
    .into()
}

/// A permission mode.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PermissionMode {
    /// As Claude Code calls it.
    pub value: &'static str,
    /// In a word or two, to pick it by.
    pub word: &'static str,
    /// As its terminal says it, with its mark there.
    pub sign: &'static str,
    pub said: &'static str,
}

/// The permission modes, in the order they are offered.
pub const MODES: [PermissionMode; 5] = [
    PermissionMode { value: "default", word: "ask", sign: "⏵", said: "ask before edits" },
    PermissionMode { value: "acceptEdits", word: "accept edits", sign: "⏵⏵", said: "accept edits on" },
    PermissionMode { value: "plan", word: "plan", sign: "⏸", said: "plan mode on" },
    PermissionMode { value: "auto", word: "auto", sign: "⏵⏵", said: "auto mode on" },
    PermissionMode { value: "bypassPermissions", word: "bypass", sign: "⏵⏵", said: "bypass permissions on" },
];

/// What Shift+Tab cycles through in Claude Code's terminal, in order (EXP-20261209-m72qhj).
pub const MODE_CYCLE: [&str; 4] = ["acceptEdits", "plan", "auto", "default"];

pub fn mode(value: &str) -> Option<&'static PermissionMode> {
    MODES.iter().find(|m| m.value == value)
}

/// A mode in a word or two; one that is not known as it is called.
#[uniffi::export]
pub fn mode_word(value: &str) -> String {
    mode(value).map_or(value, |m| m.word).into()
}

/// What a launch profile's sandbox has of the network when that is not all of it, from what its node says; else empty.
pub fn network_word(network: &str, nix: bool, audit: bool) -> String {
    let has = match network {
        "none" => "no network",
        "allowlist" if audit => return "a list of hosts, not held to it yet".into(),
        "allowlist" => "a list of hosts",
        _ => return String::new(),
    };
    format!("{has}{}", if nix { ", but what the Nix daemon fetches" } else { "" })
}

/// A tool call as what it did, `Read`, `Edited`, `Ran`, by its kind; one of no kind by its name, an MCP
/// tool as its server and tool: `mcp__saarthi__ask_user_question` as "saarthi · ask_user_question".
#[uniffi::export]
pub fn verb(kind: ToolKind, name: &str) -> String {
    match kind {
        ToolKind::Shell => "Ran",
        ToolKind::Read => "Read",
        ToolKind::Edit => "Edited",
        ToolKind::Write => "Wrote",
        ToolKind::Search => "Searched",
        ToolKind::Fetch => "Fetched",
        ToolKind::Agent => "Agent",
        ToolKind::Todo => "Updated todos",
        ToolKind::Ask => "Asked",
        ToolKind::Other => {
            return name.strip_prefix("mcp__").map_or_else(|| name.to_string(), |rest| rest.replace("__", " · "));
        }
    }
    .into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_session_stands_as_it_ended_waits_works_or_is_ready() {
        let at =
            |ended_ms, busy, waiting| session_state(&SessionInfo { ended_ms, busy, ..Default::default() }, waiting);
        use SessionState::*;
        assert_eq!(
            [at(Some(1), true, 1), at(None, true, 1), at(None, true, 0), at(None, false, 0)],
            [Ended, NeedsYou, Working, Ready]
        );
    }

    #[test]
    fn a_call_is_said_by_its_kind_and_one_of_none_by_its_name() {
        assert_eq!(verb(ToolKind::Edit, "NotebookEdit"), "Edited");
        assert_eq!(verb(ToolKind::Other, "mcp__a__b_c"), "a · b_c");
        assert_eq!(verb(ToolKind::Other, "Skill"), "Skill");
    }

    #[test]
    fn the_cycle_is_of_modes_there_are() {
        assert!(MODE_CYCLE.iter().all(|m| mode(m).is_some()));
        assert_eq!([mode_word("acceptEdits"), mode_word("dontAsk")], ["accept edits", "dontAsk"]);
    }
}
