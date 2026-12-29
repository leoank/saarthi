//! The commands of a session, as `initialize` answers with them at any time ([[EXP-20261229-3jbtdk]]).

use serde_json::Value;

use crate::{Command, Whose};

/// Some of its own that only answer that they are for elsewhere, or colour a prompt that nobody sees, by 2.1.354.
const NOT_HERE: [&str; 7] =
    ["__remote-workflow", "workflow-launch-exec", "agents", "auto-mode-setup", "color", "fast", "focus"];

pub(super) fn read(body: &Value) -> Vec<Command> {
    let all = body["commands"].as_array().into_iter().flatten();
    all.filter_map(|c| {
        let own = c["builtin"] == true;
        let name = c["name"].as_str().filter(|n| !own || !NOT_HERE.contains(n))?;
        // A server's prompt is listed as `notes:recall (MCP)` or as it is called, by how its server is named.
        let prompt = name.strip_suffix(" (MCP)").and_then(|n| n.split_once(':'));
        let name = prompt.map_or_else(|| name.to_string(), |(server, name)| format!("mcp__{server}__{name}"));
        let text = |k: &str| c[k].as_str().unwrap_or_default();
        let whole = text("description").strip_suffix(text("descriptionEnding")).unwrap_or(text("description"));
        let whose = match text("source") {
            _ if own => Whose::Agent,
            "user" => Whose::Person,
            "project" => Whose::Project,
            _ if name.starts_with("mcp__") => Whose::Server,
            _ => Whose::Extension,
        };
        let description = [text("menuDescription"), whole].into_iter().find(|d| !d.is_empty()).unwrap_or_default();
        Some(Command { name, description: description.into(), hint: text("argumentHint").into(), whose })
    })
    .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn each_command_has_the_name_that_it_is_called_by_and_whose_it_is() {
        let said = json!({"commands": [
            {"name": "mine", "description": "Says mine (user)", "argumentHint": "<what>", "source": "user", "descriptionEnding": " (user)"},
            {"name": "deep:er", "description": "Two lines of it (project)", "argumentHint": "", "source": "project", "descriptionEnding": " (project)"},
            {"name": "compact", "description": "Free up context", "argumentHint": "<optional>", "builtin": true},
            {"name": "batch", "description": "Research and plan", "argumentHint": "<instruction>", "builtin": true, "menuDescription": "Plan a large change"},
            {"name": "deep-research", "description": "Harness (dynamic workflow)", "builtin": true, "source": "workflow", "descriptionEnding": " (dynamic workflow)"},
            {"name": "focus", "description": "Toggle focus view", "builtin": true},
            {"name": "focus", "description": "My own (user)", "source": "user", "descriptionEnding": " (user)"},
            {"name": "notes:recall (MCP)", "description": "Recalls a note", "argumentHint": ""},
            {"name": "mcp__my_notes_of-x__recall", "description": "Recalls a note", "argumentHint": ""},
            {"name": "yajna:project", "description": "(yajna) Bootstrap", "source": "plugin"},
            {"description": "no name"},
        ]});
        let all = read(&said);
        let is: Vec<_> =
            all.iter().map(|c| (c.name.as_str(), c.description.as_str(), c.hint.as_str(), c.whose)).collect();
        assert_eq!(
            is,
            [
                ("mine", "Says mine", "<what>", Whose::Person),
                ("deep:er", "Two lines of it", "", Whose::Project),
                ("compact", "Free up context", "<optional>", Whose::Agent),
                ("batch", "Plan a large change", "<instruction>", Whose::Agent),
                ("deep-research", "Harness", "", Whose::Agent),
                ("focus", "My own", "", Whose::Person),
                ("mcp__notes__recall", "Recalls a note", "", Whose::Server),
                ("mcp__my_notes_of-x__recall", "Recalls a note", "", Whose::Server),
                ("yajna:project", "(yajna) Bootstrap", "", Whose::Extension),
            ]
        );
        assert!(read(&Value::Null).is_empty());
    }
}
