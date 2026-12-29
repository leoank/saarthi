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
    /// All else at a terminal, and whatever is in doubt there: it writes a file, signs in or out, installs or loads, reaches the
    /// person's account, or opens a menu or a panel that is theirs to answer. Without a terminal it only says that it is not
    /// there, shows something or writes a log, and the name may as well be of a project's own command.
    AtTerminal,
    /// Without a terminal too: it writes settings or a file of the person's, loads their plugins, or tells of their other
    /// sessions.
    Person,
}

/// With their other names, in the order of the alphabet.
pub(super) const OWN: [(&str, Kind); 142] = [
    ("__remote-workflow", AtTerminal),
    ("add-dir", AtTerminal),
    ("advisor", Model),
    ("agents", AtTerminal),
    ("allowed-tools", AtTerminal),
    ("android", AtTerminal),
    ("app", AtTerminal),
    ("artifacts", AtTerminal),
    ("auto-mode-setup", Person),
    ("autocompact", Person),
    ("autofix-pr", AtTerminal),
    ("background", AtTerminal),
    ("bashes", AtTerminal),
    ("batch", Words),
    ("branch", AtTerminal),
    ("brief", AtTerminal),
    ("btw", AtTerminal),
    ("buddy", AtTerminal),
    ("bug", AtTerminal),
    ("cd", AtTerminal),
    ("changelog", AtTerminal),
    ("checkpoint", AtTerminal),
    ("checkup", Words),
    ("chrome", AtTerminal),
    ("claude-api", Words),
    ("clear", Words),
    ("cloud-plugins", AtTerminal),
    ("code-review", Words),
    ("color", Words),
    ("compact", Words),
    ("config", Person),
    ("context", Words),
    ("continue", AtTerminal),
    ("copy", AtTerminal),
    ("cost", AtTerminal),
    ("dataviz", Words),
    ("debug", AtTerminal),
    ("deep-research", Words),
    ("desktop", AtTerminal),
    ("diff", AtTerminal),
    ("doctor", Words),
    ("effort", Model),
    ("exit", AtTerminal),
    ("export", AtTerminal),
    ("extra-usage", AtTerminal),
    ("fast", Model),
    ("feedback", AtTerminal),
    ("fewer-permission-prompts", Words),
    ("focus", AtTerminal),
    ("fork", AtTerminal),
    ("goal", Words),
    ("heapdump", Person),
    ("help", AtTerminal),
    ("hooks", AtTerminal),
    ("ide", AtTerminal),
    ("init", Words),
    ("insights", Person),
    ("install-github-app", AtTerminal),
    ("install-slack-app", AtTerminal),
    ("ios", AtTerminal),
    ("keybindings", AtTerminal),
    ("list-agents", Person),
    ("login", AtTerminal),
    ("logout", AtTerminal),
    ("loop", Words),
    ("marketplace", AtTerminal),
    ("mcp", AtTerminal),
    ("memory", AtTerminal),
    ("mobile", AtTerminal),
    ("model", Model),
    ("name", Words),
    ("new", Words),
    ("output-style", Person),
    ("passes", AtTerminal),
    ("peers", Person),
    ("permissions", AtTerminal),
    ("plan", Plan),
    ("plugin", AtTerminal),
    ("plugin-authoring", Words),
    ("plugins", AtTerminal),
    ("powerup", AtTerminal),
    ("privacy-settings", AtTerminal),
    ("proactive", Words),
    ("quit", AtTerminal),
    ("radio", AtTerminal),
    ("rate-limit-options", AtTerminal),
    ("rc", AtTerminal),
    ("recap", Words),
    ("release-notes", AtTerminal),
    ("reload-plugins", Person),
    ("reload-skills", Words),
    ("remote", AtTerminal),
    ("remote-control", AtTerminal),
    ("remote-env", AtTerminal),
    ("rename", Words),
    ("reset", Words),
    ("restart", AtTerminal),
    ("resume", AtTerminal),
    ("review", Words),
    ("rewind", AtTerminal),
    ("routines", Words),
    ("run", Words),
    ("run-skill-generator", Words),
    ("sandbox", AtTerminal),
    ("schedule", Words),
    ("scroll-speed", AtTerminal),
    ("security-review", Words),
    ("session", AtTerminal),
    ("settings", Person),
    ("setup-bedrock", AtTerminal),
    ("setup-vertex", AtTerminal),
    ("share", AtTerminal),
    ("simplify", Words),
    ("skills", AtTerminal),
    ("stats", AtTerminal),
    ("status", AtTerminal),
    ("statusline", AtTerminal),
    ("stickers", AtTerminal),
    ("stop", AtTerminal),
    ("subtask", Words),
    ("tasks", AtTerminal),
    ("team-onboarding", Person),
    ("teleport", AtTerminal),
    ("terminal-setup", AtTerminal),
    ("theme", AtTerminal),
    ("toggle-memory", AtTerminal),
    ("tp", AtTerminal),
    ("tui", AtTerminal),
    ("ultrareview", AtTerminal),
    ("undo", AtTerminal),
    ("update", AtTerminal),
    ("update-config", Words),
    ("upgrade", AtTerminal),
    ("usage", AtTerminal),
    ("usage-credits", AtTerminal),
    ("verify", Words),
    ("vim", AtTerminal),
    ("voice", AtTerminal),
    ("web-setup", AtTerminal),
    ("workflow-authoring", Words),
    ("workflow-launch-exec", AtTerminal),
    ("workflows", AtTerminal),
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
