//! The agents within a session (ADR-0104), as the hub tells of them, and the words clients say them in.

use saarthi_proto::event::v2;

use crate::conversation::ToolKind;

/// How an agent stands.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, uniffi::Enum)]
pub enum AgentState {
    #[default]
    Working,
    /// On work of its own in the background.
    Waiting,
    Done,
    Failed,
    /// Its account's limit ended it; it can be woken.
    Limit,
    Stopped,
    /// Its session ended first.
    Lost,
}

/// An agent of a session's, which has a conversation of its own.
#[derive(Debug, Clone, Default, PartialEq, uniffi::Record)]
pub struct Agent {
    pub id: String,
    /// What it was asked for, in a few words.
    pub name: String,
    /// As its harness calls it: `Explore`.
    pub kind: String,
    pub model: String,
    /// The agent that started it; empty for the session.
    pub parent: String,
    /// The item that started it.
    pub call: String,
    pub state: AgentState,
    /// The API's words, for one that failed.
    pub error: String,
    pub since_ms: i64,
    pub started_ms: i64,
    /// What it did last: "reads src/main.rs".
    pub doing: String,
    pub steps: u32,
    /// Sent and written anew, not what was cached.
    pub tokens: u64,
    /// At work, from when on it has been silent for longer than one that works is ([`agent_silent`]).
    pub silent_ms: i64,
}

impl From<v2::Agent> for Agent {
    fn from(a: v2::Agent) -> Self {
        let state = match a.state() {
            v2::AgentState::Working | v2::AgentState::Unspecified => AgentState::Working,
            v2::AgentState::Waiting => AgentState::Waiting,
            v2::AgentState::Done => AgentState::Done,
            v2::AgentState::Failed => AgentState::Failed,
            v2::AgentState::Limit => AgentState::Limit,
            v2::AgentState::Stopped => AgentState::Stopped,
            v2::AgentState::Lost => AgentState::Lost,
        };
        let last = a.last.as_ref().map(|t| doing(crate::conversation::kind(t.kind()), &t.name, &t.input));
        Self {
            state,
            doing: last.unwrap_or_default(),
            id: a.id,
            name: a.name,
            kind: a.r#type,
            model: a.model,
            parent: a.parent,
            call: a.call,
            error: a.error,
            since_ms: a.since_ms,
            started_ms: a.started_ms,
            steps: a.steps,
            tokens: a.tokens,
            silent_ms: a.silent_ms,
        }
    }
}

/// A call as what is being done.
fn doing(kind: ToolKind, name: &str, input: &str) -> String {
    let verb = match kind {
        ToolKind::Shell => "runs",
        ToolKind::Read => "reads",
        ToolKind::Edit => "edits",
        ToolKind::Write => "writes",
        ToolKind::Search => "searches",
        ToolKind::Fetch => "fetches",
        ToolKind::Agent => "starts an agent:",
        ToolKind::Todo => return "writes its list".into(),
        ToolKind::Ask => "asks",
        ToolKind::Other => return crate::vocabulary::verb(kind, name),
    };
    format!("{verb} {input}").trim_end().into()
}

/// Whether an agent is at work.
#[uniffi::export]
pub fn agent_works(state: AgentState) -> bool {
    matches!(state, AgentState::Working | AgentState::Waiting)
}

/// Whether one that is said to be at work has not been heard of for so long that its end may have been lost.
#[uniffi::export]
pub fn agent_silent(agent: &Agent, now_ms: i64) -> bool {
    agent_works(agent.state) && agent.silent_ms > 0 && agent.silent_ms <= now_ms
}

/// What a session's agents are doing, in a few words: "2 agents at work", or when all of those have been silent
/// for long "1 agent not heard of"; empty for none.
#[uniffi::export]
pub fn agents_said(agents: &[Agent], now_ms: i64) -> String {
    let works = agents.iter().filter(|a| agent_works(a.state));
    let (silent, heard): (Vec<_>, Vec<_>) = works.partition(|a| agent_silent(a, now_ms));
    match (heard.len(), silent.len()) {
        (0, 0) => String::new(),
        (0, 1) => "1 agent not heard of".into(),
        (0, n) => format!("{n} agents not heard of"),
        (n, _) => agents_at_work(n as u32),
    }
}

#[uniffi::export]
pub fn agent_word(state: AgentState) -> String {
    match state {
        AgentState::Working => "works",
        AgentState::Waiting => "waits",
        AgentState::Done => "reported",
        AgentState::Failed => "failed",
        AgentState::Limit => "limit reached",
        AgentState::Stopped => "stopped",
        AgentState::Lost => "cut off",
    }
    .into()
}

/// Its sign where that is a character and not drawn.
#[uniffi::export]
pub fn agent_sign(state: AgentState) -> String {
    match state {
        AgentState::Working | AgentState::Waiting => "⊕",
        AgentState::Done => "◦",
        AgentState::Failed | AgentState::Limit => "×",
        AgentState::Stopped | AgentState::Lost => "■",
    }
    .into()
}

/// "1 agent at work", "3 agents at work"; empty for none.
#[uniffi::export]
pub fn agents_at_work(agents: u32) -> String {
    match agents {
        0 => String::new(),
        1 => "1 agent at work".into(),
        n => format!("{n} agents at work"),
    }
}

/// In the order of a list: those at work first, then the latest to end, and each that an agent started after
/// that one. With how deep each is.
pub fn in_order(agents: &[Agent]) -> Vec<(usize, &Agent)> {
    let mut top: Vec<&Agent> = agents.iter().collect();
    top.sort_by_key(|a| if agent_works(a.state) { (0, a.started_ms) } else { (1, -a.since_ms) });
    let known = |id: &str| agents.iter().any(|a| a.id == id);
    let mut out = Vec::with_capacity(agents.len());
    let mut next: Vec<(usize, &Agent)> =
        top.iter().rev().filter(|a| !known(&a.parent) || a.parent == a.id).map(|a| (0, *a)).collect();
    while let Some((depth, a)) = next.pop() {
        out.push((depth, a));
        next.extend(top.iter().rev().filter(|b| b.parent == a.id && b.id != a.id).map(|b| (depth + 1, *b)));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_list_has_those_at_work_first_and_each_after_whoever_started_it() {
        let agent = |id: &str, parent: &str, state, at| Agent {
            id: id.into(),
            parent: parent.into(),
            state,
            started_ms: at,
            since_ms: at,
            ..Default::default()
        };
        use AgentState::*;
        let all = [
            agent("done", "", Done, 1),
            agent("works", "", Working, 2),
            agent("limit", "", Limit, 3),
            agent("inner", "done", Working, 4),
            agent("orphan", "gone", Waiting, 5),
        ];
        let listed: Vec<_> = in_order(&all).into_iter().map(|(depth, a)| (depth, a.id.as_str())).collect();
        assert_eq!(listed, [(0, "works"), (0, "orphan"), (0, "limit"), (0, "done"), (1, "inner")]);
    }

    #[test]
    fn what_an_agent_does_is_said_in_words() {
        assert_eq!(doing(ToolKind::Read, "Read", "src/a.rs"), "reads src/a.rs");
        assert_eq!(doing(ToolKind::Other, "mcp__a__b", "x"), "a · b");
        let agent = |state, silent_ms| Agent { state, silent_ms, ..Default::default() };
        let (works, silent, done) =
            (agent(AgentState::Working, 9), agent(AgentState::Waiting, 5), agent(AgentState::Done, 0));
        assert_eq!(agents_said(&[works, silent.clone(), done.clone()], 5), "1 agent at work");
        assert_eq!(agents_said(&[silent.clone(), done.clone()], 5), "1 agent not heard of");
        assert_eq!((agents_said(&[silent], 4), agents_said(&[done], 5)), ("1 agent at work".into(), String::new()));
        assert_eq!(
            [agents_at_work(0), agents_at_work(1), agents_at_work(2)],
            ["", "1 agent at work", "2 agents at work"]
        );
    }
}
