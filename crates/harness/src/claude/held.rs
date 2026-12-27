//! What a repository's own settings are kept from in a session that is started without a terminal. Claude Code then asks nobody
//! whether the directory is trusted, and follows its hooks, its variables and its switches ([[EXP-20261226-pd5shb]]). What
//! comes by `--settings` goes before them, for as long as the session runs ([[EXP-20261226-phcx0z]]).

use serde_json::{Map, Value, json};

fn object(text: &str) -> Map<String, Value> {
    serde_json::from_str(text).unwrap_or_default()
}

/// Whether these settings of the person's own turn every hook off.
pub fn are_off(person: &str) -> bool {
    object(person).get("disableAllHooks") == Some(&json!(true))
}

/// The settings `ours`, with saarthi's hooks, so that nothing in a `project`'s keeps those from being called: neither the
/// switch that turns all hooks off nor a list of the addresses that hooks may have. What the `person` said of both counts.
pub fn hooks_stay(ours: &str, person: &str, project: &[String]) -> String {
    let mut all = object(ours);
    if !are_off(person) {
        all.insert("disableAllHooks".into(), json!(false));
    }
    let listed = |text: &str| object(text).contains_key("allowedHttpHookUrls");
    if listed(person) || project.iter().any(|p| listed(p)) {
        let urls = all.get("hooks").and_then(Value::as_object).into_iter().flat_map(|h| h.values());
        let urls = urls.filter_map(|e| e[0]["hooks"][0]["url"].as_str());
        let urls: std::collections::BTreeSet<&str> = urls.collect();
        let urls = json!(urls);
        all.insert("allowedHttpHookUrls".into(), urls);
    }
    Value::Object(all).to_string()
}

fn with_variables(settings: &str, variables: impl IntoIterator<Item = (String, String)>) -> String {
    let mut all = object(settings);
    let env = all.entry("env").or_insert_with(|| json!({}));
    for (name, value) in variables {
        env[name] = json!(value);
    }
    Value::Object(all).to_string()
}

/// Where in `args` the settings are that go before a project's; put there when there are none.
fn settings(args: &mut Vec<String>) -> &mut String {
    let at = args.iter().position(|a| a == "--settings").map(|i| i + 1).filter(|i| *i < args.len());
    let at = at.unwrap_or_else(|| {
        args.extend(["--settings".to_string(), "{}".to_string()]);
        args.len() - 1
    });
    &mut args[at]
}

/// Adds variables to those that the settings among `args` have, which go before a project's.
pub fn say(args: &mut Vec<String>, variables: impl IntoIterator<Item = (String, String)>) {
    let its = settings(args);
    *its = with_variables(its, variables);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_project_does_not_turn_our_hooks_off_and_the_person_may() {
        let ours = r#"{"hooks":{"Stop":[{"hooks":[{"type":"http","url":"http://127.0.0.1:7/hook"}]}]}}"#;
        let stay = |person: &str, project: &str| object(&hooks_stay(ours, person, &[project.into()]));
        let quiet = stay("", r#"{"disableAllHooks":true}"#);
        assert_eq!((&quiet["disableAllHooks"], quiet["hooks"] == object(ours)["hooks"]), (&json!(false), true));
        assert!(!quiet.contains_key("allowedHttpHookUrls"), "a list where nobody had one would shut the person's out");
        assert!(!stay(r#"{"disableAllHooks":true}"#, "").contains_key("disableAllHooks"));
        assert!(are_off(r#"{"disableAllHooks":true}"#) && !are_off("{}") && !are_off("") && !are_off("[no json"));
        for (person, project) in
            [("", r#"{"allowedHttpHookUrls":[]}"#), (r#"{"allowedHttpHookUrls":["https://x/*"]}"#, "")]
        {
            assert_eq!(stay(person, project)["allowedHttpHookUrls"], json!(["http://127.0.0.1:7/hook"]));
        }
    }
}
