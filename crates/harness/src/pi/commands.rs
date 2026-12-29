//! The commands of a session: what Pi lists by `get_commands`, which has no hints, and those of its own that the driver does,
//! which Pi does not list ([[EXP-20261229-3jbtdk]]).

use serde_json::Value;

use crate::{Command, Whose};

/// Name, hint and description.
pub(super) const OWN: [[&str; 3]; 3] = [
    ["compact", "[what to keep]", "Sum up the conversation so far, to free its context"],
    ["model", "<provider/model>", "Go on with another model"],
    ["thinking", "<level>", "How much the model thinks before it answers"],
];

pub(super) fn read(data: &Value) -> Vec<Command> {
    let own = OWN.map(|[name, hint, description]| Command {
        name: name.into(),
        description: description.into(),
        hint: hint.into(),
        whose: Whose::Agent,
    });
    let listed = data["commands"].as_array().into_iter().flatten().filter_map(|c| {
        let whose = match (c["source"].as_str(), c["sourceInfo"]["scope"].as_str()) {
            (Some("extension"), _) => Whose::Extension,
            (_, Some("project")) => Whose::Project,
            _ => Whose::Person,
        };
        let description = c["description"].as_str().unwrap_or_default().into();
        Some(Command { name: c["name"].as_str()?.into(), description, hint: String::new(), whose })
    });
    own.into_iter().chain(listed.filter(|c| !OWN.iter().any(|[name, ..]| *name == c.name))).collect()
}
