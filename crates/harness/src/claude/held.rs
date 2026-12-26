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

/// The variables by which a session's requests, and the credential with them, go elsewhere than they would. Those that pick
/// another provider are not among them: they bring the conversation there and not this credential.
const WAY: [&str; 9] = [
    "ANTHROPIC_BASE_URL",
    "HTTPS_PROXY",
    "https_proxy",
    "HTTP_PROXY",
    "http_proxy",
    "ALL_PROXY",
    "all_proxy",
    "NODE_EXTRA_CA_CERTS",
    "NODE_TLS_REJECT_UNAUTHORIZED",
];

/// Has the requests of a session go by the way that its person set, in their own settings or in the environment `env`, whatever
/// the project names. What the person did not set is said to be empty, which is the usual way.
pub fn keeps_its_way(args: &mut Vec<String>, person: &str, env: &dyn Fn(&str) -> Option<String>) {
    let theirs = object(person).remove("env").unwrap_or_default();
    let set = |name: &str| theirs.get(name).and_then(Value::as_str).map(str::to_string).or_else(|| env(name));
    say(args, WAY.iter().map(|name| (name.to_string(), set(name).unwrap_or_default())));
}

/// Adds variables to those that `--settings` among `args` says, which go before a project's.
pub fn say(args: &mut Vec<String>, variables: impl IntoIterator<Item = (String, String)>) {
    let at = args.iter().position(|a| a == "--settings").map(|i| i + 1).filter(|i| *i < args.len());
    let at = at.unwrap_or_else(|| {
        args.extend(["--settings".to_string(), "{}".to_string()]);
        args.len() - 1
    });
    let mut all = object(&args[at]);
    let env = all.entry("env").or_insert_with(|| json!({}));
    for (name, value) in variables {
        env[name] = json!(value);
    }
    args[at] = Value::Object(all).to_string();
}

/// Whether Claude Code's own `state` has one of these directories as trusted by the person.
pub fn is_trusted(state: &str, dirs: &[std::path::PathBuf]) -> bool {
    let known = object(state).remove("projects").unwrap_or_default();
    dirs.iter().any(|d| known[&*d.to_string_lossy()]["hasTrustDialogAccepted"] == json!(true))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_way_of_the_requests_is_the_persons() {
        let person = r#"{"env":{"ANTHROPIC_BASE_URL":"https://their.gateway","OTHER":"x"}}"#;
        let env = |name: &str| (name == "HTTPS_PROXY").then(|| "http://their.proxy".to_string());
        let mut args = ["-p", "--settings", r#"{"hooks":{}}"#, "--verbose"].map(String::from).to_vec();
        keeps_its_way(&mut args, person, &env);
        let said = object(&args[2]);
        assert_eq!(said["env"].as_object().unwrap().len(), WAY.len());
        assert_eq!(said["env"]["ANTHROPIC_BASE_URL"], "https://their.gateway");
        assert_eq!(
            (&said["env"]["HTTPS_PROXY"], &said["env"]["https_proxy"]),
            (&json!("http://their.proxy"), &json!(""))
        );
        assert!(said.contains_key("hooks") && args[3] == "--verbose");
        let mut bare = vec!["-p".to_string()];
        say(&mut bare, [("A".to_string(), "b".to_string())]);
        assert_eq!(bare, ["-p", "--settings", r#"{"env":{"A":"b"}}"#]);
    }

    #[test]
    fn a_directory_is_trusted_that_its_person_said_so_of() {
        let state = r#"{"projects":{"/w/a":{"hasTrustDialogAccepted":true},"/w/b":{"hasTrustDialogAccepted":false}}}"#;
        let is = |dirs: &[&str]| is_trusted(state, &dirs.iter().map(Into::into).collect::<Vec<_>>());
        assert!(is(&["/w/a"]) && is(&["/w/x", "/w/a"]) && !is(&["/w/b"]) && !is(&["/w"]) && !is(&["/w/a/below"]));
        assert!(!is_trusted("", &["/w/a".into()]) && !is_trusted("[]", &["/w/a".into()]));
    }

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
