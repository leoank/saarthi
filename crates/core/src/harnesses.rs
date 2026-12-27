//! The agents that a machine can start (ADR-0100), as every client says and offers them. The hub calls each by its harness's
//! name; what is not known here is shown by that name and offered like any other.

use saarthi_client::v2;

use crate::types::{NodeInfo, SessionInfo};
use crate::vocabulary::{MODES, PermissionMode};

/// The one that a session is of when nothing says so: from before there were others.
const CLAUDE: &str = "claude-code";

/// An agent that a machine can start.
#[derive(Debug, Clone, Default, PartialEq, uniffi::Record)]
pub struct HarnessInfo {
    pub name: String,
    /// The modes that it can be started in, as sessions say theirs; none where the hub does not say.
    pub modes: Vec<String>,
    /// It runs on the machine's own login or key, and under no account of the hub's.
    pub own_login: bool,
}

impl From<v2::Harness> for HarnessInfo {
    fn from(h: v2::Harness) -> Self {
        // What asks first is `manual` where one is started, and `default` in a session that runs.
        let modes = h.modes.into_iter().map(|m| if m == "manual" { "default".into() } else { m });
        Self { modes: modes.collect(), name: h.name, own_login: h.own_login }
    }
}

/// An agent as people call it: `claude`, `pi`.
#[uniffi::export]
pub fn harness_word(harness: &str) -> String {
    match harness {
        "" | CLAUDE => "claude".into(),
        other => other.to_lowercase(),
    }
}

/// Those to choose from on a machine: all that it says it has, and none where that is Claude alone, as there is nothing to say.
#[uniffi::export]
pub fn agents_offered(node: &NodeInfo) -> Vec<HarnessInfo> {
    match node.harnesses.as_slice() {
        [one] if one.name == CLAUDE => Vec::new(),
        all => all.to_vec(),
    }
}

/// What is to be known of an agent before one starts it in a mode; empty where it does as Claude does.
#[uniffi::export]
pub fn harness_note(harness: &str, mode: &str) -> String {
    match (harness, mode) {
        ("pi", "bypassPermissions") => "Your own Pi extensions are not there.",
        ("pi", "acceptEdits") => {
            "It writes in its folder by itself, and asks you before every command. Your own Pi extensions are not there."
        }
        ("pi", _) => {
            "It asks you before every command and every change. Your own Pi extensions are not there."
        }
        _ => "",
    }
    .into()
}

/// What a session runs with, for its row: its account; and of another agent than Claude its name, with the account where it has
/// one.
#[uniffi::export]
pub fn runs_with(session: &SessionInfo) -> String {
    let account = session.claude_token.as_str();
    match (session.harness.as_str(), account.is_empty()) {
        ("" | CLAUDE, true) => "own login".into(),
        ("" | CLAUDE, false) => account.into(),
        (other, true) => harness_word(other),
        (other, false) => format!("{}, {account}", harness_word(other)),
    }
}

/// The modes that an agent can be started in, in the order that they are always in; all where it does not say.
pub fn start_modes(harness: Option<&HarnessInfo>) -> Vec<&'static PermissionMode> {
    let has = |m: &&PermissionMode| harness.is_none_or(|h| h.modes.is_empty() || h.modes.iter().any(|x| x == m.value));
    MODES.iter().filter(has).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn harness(name: &str, modes: &[&str], own_login: bool) -> HarnessInfo {
        let modes = modes.iter().map(|m| m.to_string()).collect();
        v2::Harness { name: name.into(), modes, own_login, ..Default::default() }.into()
    }

    #[test]
    fn a_machine_offers_what_it_has_and_claude_alone_is_no_choice() {
        let claude = harness(CLAUDE, &["manual", "acceptEdits", "plan", "auto", "bypassPermissions", "dontAsk"], false);
        let pi = harness("pi", &["manual", "acceptEdits", "bypassPermissions"], true);
        // One that nobody here has heard of is offered by its name.
        let new = harness("codex", &[], true);
        let node = |harnesses: &[&HarnessInfo]| NodeInfo {
            harnesses: harnesses.iter().map(|h| (*h).clone()).collect(),
            ..Default::default()
        };
        let offered = |n: &NodeInfo| agents_offered(n).iter().map(|h| harness_word(&h.name)).collect::<Vec<_>>();
        assert_eq!(offered(&node(&[&claude])), [""; 0]);
        assert_eq!(offered(&node(&[])), [""; 0], "a node or a hub that does not say");
        assert_eq!(offered(&node(&[&claude, &pi, &new])), ["claude", "pi", "codex"]);
        assert_eq!(offered(&node(&[&pi])), ["pi"], "alone it is said");

        let modes = |h: Option<&HarnessInfo>| start_modes(h).iter().map(|m| m.value).collect::<Vec<_>>();
        assert_eq!(modes(Some(&pi)), ["default", "acceptEdits", "bypassPermissions"]);
        assert_eq!(modes(Some(&claude)).len(), MODES.len());
        assert_eq!(modes(Some(&new)).len(), MODES.len(), "it does not say, so the hub does");
        assert!(harness_note("pi", "").contains("every command") && harness_note(CLAUDE, "").is_empty());
    }

    #[test]
    fn a_row_says_which_agent_it_is_only_when_it_is_not_claude() {
        let s = |harness: &str, account: &str| {
            runs_with(&SessionInfo { harness: harness.into(), claude_token: account.into(), ..Default::default() })
        };
        assert_eq!([s(CLAUDE, "work"), s(CLAUDE, ""), s("", "work")], ["work", "own login", "work"]);
        assert_eq!([s("pi", ""), s("codex", "openai")], ["pi", "codex, openai"]);
    }
}
