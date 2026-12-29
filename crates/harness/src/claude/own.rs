//! Claude Code's own commands and what each may do, by 2.1.354 ([[RUN-20261229-5wt4kt]], ADR-0120). A new version may bring one
//! that is not here: it goes as a prompt then. `spikes/57-commands/own.py` tells which those are, and so does
//! `cargo test -p saarthi-hub --test slash -- --ignored`, of those that a session without a terminal lists.

use Kind::*;

#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) enum Kind {
    /// It works on this conversation, or is words to the model, which has the session's mode and rules.
    Words,
    /// It switches the model or the effort.
    Model,
    /// It switches the mode to plan.
    Plan,
    /// All else, and whatever is in doubt: it writes a file or settings, signs in or out, installs or loads, tells of other
    /// sessions, reaches the person's account, or opens a menu at the terminal that is theirs to answer.
    Person,
}

/// With their other names, in the order of the alphabet.
pub(super) const OWN: [(&str, Kind); 141] = [
    ("__remote-workflow", Person),
    ("add-dir", Person),
    ("advisor", Model),
    ("agents", Words),
    ("allowed-tools", Person),
    ("android", Person),
    ("app", Person),
    ("artifacts", Person),
    ("auto-mode-setup", Person),
    ("autocompact", Person),
    ("autofix-pr", Person),
    ("background", Person),
    ("bashes", Person),
    ("batch", Words),
    ("branch", Person),
    ("brief", Person),
    ("btw", Words),
    ("buddy", Person),
    ("bug", Person),
    ("cd", Person),
    ("changelog", Person),
    ("checkpoint", Person),
    ("checkup", Words),
    ("chrome", Person),
    ("claude-api", Words),
    ("clear", Words),
    ("cloud-plugins", Person),
    ("code-review", Words),
    ("color", Words),
    ("compact", Words),
    ("config", Person),
    ("context", Words),
    ("continue", Person),
    ("copy", Person),
    ("cost", Words),
    ("dataviz", Words),
    ("debug", Person),
    ("deep-research", Words),
    ("desktop", Person),
    ("diff", Person),
    ("doctor", Words),
    ("effort", Model),
    ("exit", Person),
    ("export", Person),
    ("extra-usage", Person),
    ("fast", Model),
    ("feedback", Person),
    ("fewer-permission-prompts", Words),
    ("focus", Person),
    ("fork", Person),
    ("goal", Words),
    ("heapdump", Person),
    ("help", Person),
    ("hooks", Person),
    ("ide", Person),
    ("init", Words),
    ("insights", Person),
    ("install-github-app", Person),
    ("install-slack-app", Person),
    ("ios", Person),
    ("keybindings", Person),
    ("list-agents", Person),
    ("login", Person),
    ("logout", Person),
    ("loop", Words),
    ("marketplace", Person),
    ("mcp", Person),
    ("memory", Person),
    ("mobile", Person),
    ("model", Model),
    ("name", Words),
    ("new", Words),
    ("output-style", Person),
    ("passes", Person),
    ("peers", Person),
    ("permissions", Person),
    ("plan", Plan),
    ("plugin", Person),
    ("plugin-authoring", Words),
    ("plugins", Person),
    ("powerup", Person),
    ("privacy-settings", Person),
    ("proactive", Words),
    ("quit", Person),
    ("radio", Person),
    ("rate-limit-options", Person),
    ("rc", Person),
    ("recap", Words),
    ("release-notes", Person),
    ("reload-plugins", Person),
    ("reload-skills", Words),
    ("remote", Person),
    ("remote-control", Person),
    ("remote-env", Person),
    ("rename", Words),
    ("reset", Words),
    ("resume", Person),
    ("review", Words),
    ("rewind", Person),
    ("routines", Words),
    ("run", Words),
    ("run-skill-generator", Words),
    ("sandbox", Person),
    ("schedule", Words),
    ("scroll-speed", Person),
    ("security-review", Words),
    ("session", Person),
    ("settings", Person),
    ("setup-bedrock", Person),
    ("setup-vertex", Person),
    ("share", Person),
    ("simplify", Words),
    ("skills", Person),
    ("stats", Words),
    ("status", Person),
    ("statusline", Person),
    ("stickers", Person),
    ("stop", Person),
    ("subtask", Words),
    ("tasks", Person),
    ("team-onboarding", Person),
    ("teleport", Person),
    ("terminal-setup", Person),
    ("theme", Person),
    ("toggle-memory", Person),
    ("tp", Person),
    ("tui", Person),
    ("ultrareview", Person),
    ("undo", Person),
    ("update", Person),
    ("update-config", Words),
    ("upgrade", Person),
    ("usage", Words),
    ("usage-credits", Person),
    ("verify", Words),
    ("vim", Person),
    ("voice", Person),
    ("web-setup", Person),
    ("workflow-authoring", Words),
    ("workflow-launch-exec", Person),
    ("workflows", Person),
];

/// What the one called so is; none for a name that is somebody else's or nobody's.
pub(super) fn is(name: &str) -> Option<Kind> {
    OWN.iter().find(|(own, _)| *own == name).map(|(_, kind)| *kind)
}

/// What the menu at a terminal may make of a name that stands alone in the box as Enter comes: one that begins so, from its
/// beginning or from a part of it (`/dir` is `/add-dir`), in any case. Which one comes first there changes with use, so all count.
pub(super) fn completed(typed: &str) -> impl Iterator<Item = Kind> {
    let typed = typed.to_lowercase();
    let begins = move |own: &str| {
        own.starts_with(&typed) || own.match_indices('-').any(|(at, _)| own[at + 1..].starts_with(&typed))
    };
    OWN.iter().filter(move |(own, _)| begins(own)).map(|(_, kind)| *kind)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_is_there_once() {
        assert!(OWN.is_sorted_by(|(a, _), (b, _)| a < b));
    }
}
