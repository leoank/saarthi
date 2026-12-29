//! The commands of a session, as `initialize` answers with them at any time ([[EXP-20261229-3jbtdk]]).

use std::path::Path;

use serde_json::{Value, json};

use super::{Claude, TOKEN};
use crate::{Beside, Command, Invocation, Whose};

/// Some of its own that only answer that they are for elsewhere, or colour a prompt that nobody sees, by 2.1.354.
const NOT_HERE: [&str; 7] =
    ["__remote-workflow", "workflow-launch-exec", "agents", "auto-mode-setup", "color", "fast", "focus"];

/// The same at a terminal, where some of those work. `/usage` opens a panel there that keeps prompts out until somebody closes it,
/// and `/heapdump` is not in the menu ([[EXP-20261229-7p3mmd]]).
const NOT_AT_A_TERMINAL: [&str; 6] =
    ["__remote-workflow", "workflow-launch-exec", "agents", "auto-mode-setup", "heapdump", "usage"];

/// What a terminal alone takes and is of use from afar, with what it says of them itself.
const AT_A_TERMINAL: [(&str, &str, &str); 2] = [
    ("plan", "Turn on plan mode or view the plan", "[what to plan]"),
    ("subtask", "Send a subagent off with your full context", "<task>"),
];

pub(super) fn read(body: &Value) -> Vec<Command> {
    but(body, &NOT_HERE)
}

fn but(body: &Value, left_out: &[&str]) -> Vec<Command> {
    let all = body["commands"].as_array().into_iter().flatten();
    all.filter_map(|c| {
        let own = c["builtin"] == true;
        let name = c["name"].as_str().filter(|n| !own || !left_out.contains(n))?;
        // A server's prompt is listed as `notes:recall (MCP)`, that of a plugin's as `plugin:its:server:recall (MCP)`, or as it is
        // called, by how its server is named.
        let prompt = name.strip_suffix(" (MCP)").and_then(|n| n.rsplit_once(':'));
        let called = |server: &str| server.replace(|c: char| !c.is_ascii_alphanumeric() && c != '_' && c != '-', "_");
        let name = prompt.map_or_else(|| name.to_string(), |(server, name)| format!("mcp__{}__{name}", called(server)));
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

/// How the ids of the second ones begin, by which the node leaves them out of the registry; the rest is the number of the first's
/// wrapper, so that no two are the same.
const BESIDE: &str = "00000000-5aa2-4000-8000-";

pub(super) fn is_beside(session: &str) -> bool {
    session.starts_with(BESIDE)
}

/// Those of the first one's arguments that say which commands there are. What else is there may be a secret, and is not repeated.
const ALONE: [&str; 4] = ["--disable-slash-commands", "--bare", "--safe-mode", "--restricted"];
const WITH_ONE: [&str; 2] = ["--plugin-dir", "--setting-sources"];
const WITH_SOME: &str = "--add-dir";
type Takes = fn(&Value) -> bool;
/// Of the settings, each with whether a value of it is one that Claude Code takes, as by one that is not it drops ours too.
const OF_SETTINGS: [(&str, Takes); 2] = [
    ("skillOverrides", |v| {
        v.as_str().is_some_and(|word| ["on", "name-only", "user-invocable-only", "off"].contains(&word))
    }),
    ("enabledPlugins", Value::is_boolean),
];
/// What has Claude Code start helpers of the person's or the project's, or send to somebody.
const OFF: [&str; 7] = [
    "ENABLE_TELEMETRY",
    "USE_BEDROCK",
    "USE_VERTEX",
    "USE_FOUNDRY",
    "USE_ANTHROPIC_AWS",
    "USE_ANTHROPIC_GOOGLE_CLOUD",
    "USE_MANTLE",
];

impl Beside for Claude {
    fn invocation(&self, first: &[String], n: u32, tmp: &Path, read: &dyn Fn(&str) -> Option<String>) -> Invocation {
        let mut args: Vec<String> = Vec::new();
        let mut theirs = Value::Null;
        let mut rest = first.iter().take_while(|a| *a != "--").peekable();
        while let Some(arg) = rest.next() {
            let (name, inline) = arg.split_once('=').map_or((arg.as_str(), None), |(n, v)| (n, Some(v.to_string())));
            if ALONE.contains(&name) {
                args.push(arg.clone());
            } else if WITH_ONE.contains(&name) {
                if let Some(value) = inline.or_else(|| rest.next().cloned()) {
                    args.extend([name.to_string(), value]);
                }
            } else if name == WITH_SOME {
                args.push(name.into());
                args.extend(inline);
                args.extend(std::iter::from_fn(|| rest.next_if(|a| !a.starts_with('-')).cloned()));
            } else if name == "--settings" {
                let said = inline.or_else(|| rest.next().cloned()).unwrap_or_default();
                let text = if said.trim_start().starts_with('{') { Some(said) } else { read(&said) };
                theirs = text.and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default();
            }
        }
        // It takes all of this or, without a word, nothing: `reads` sees to that.
        let off: serde_json::Map<_, _> = OFF.iter().map(|k| (format!("CLAUDE_CODE_{k}"), json!("0"))).collect();
        let mut settings = json!({"disableAllHooks": true, "apiKeyHelper": "", "env": off});
        for (key, takes) in OF_SETTINGS {
            let theirs = theirs[key].as_object().into_iter().flatten().filter(|(_, value)| takes(value));
            let theirs: serde_json::Map<_, _> = theirs.map(|(k, v)| (k.clone(), v.clone())).collect();
            if !theirs.is_empty() {
                settings[key] = theirs.into();
            }
        }
        let ours = ["-p", "--input-format", "stream-json", "--output-format", "stream-json", "--verbose"];
        args.extend(ours.into_iter().chain(["--no-session-persistence", "--strict-mcp-config"]).map(String::from));
        args.extend(["--session-id".into(), format!("{BESIDE}{n:012}"), "--settings".into(), settings.to_string()]);
        let env = [
            // A login of the person's that has run out would be used up for a new one.
            (TOKEN, "none".to_string()),
            ("CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC", "1".into()),
            ("CLAUDE_CODE_TMPDIR", tmp.to_string_lossy().into_owned()),
        ];
        Invocation { args, env: env.map(|(k, v)| (k.to_string(), v)).into(), ..Default::default() }
    }

    fn asks(&self) -> String {
        json!({"type": "control_request", "request_id": "commands", "request": {"subtype": "initialize"}}).to_string()
    }

    fn reads(&self, line: &str, first: &[String]) -> Option<Result<Value, String>> {
        let said: Value = serde_json::from_str(line).ok()?;
        match (said["type"].as_str()?, said["subtype"].as_str()) {
            ("system", Some(hook)) if hook.starts_with("hook_") => {
                let theirs = first.iter().any(|a| a == "--settings" || a.starts_with("--settings="));
                let theirs = if theirs { ", or does not take what the session was given by --settings" } else { "" };
                Some(Err(format!("this version of Claude Code would run hooks to say which commands it takes{theirs}")))
            }
            ("control_response", _) => match &said["response"]["response"] {
                body if body["commands"].is_array() => Some(Ok(json!({"commands": body["commands"]}))),
                _ => Some(Err("this version of Claude Code does not say which commands it takes".into())),
            },
            _ => None,
        }
    }

    fn commands(&self, said: &Value) -> Vec<Command> {
        let mut all = but(said, &NOT_AT_A_TERMINAL);
        // With `--disable-slash-commands` there is none at all.
        if all.iter().any(|c| c.whose == Whose::Agent) {
            for (name, description, hint) in AT_A_TERMINAL {
                if all.iter().all(|c| c.name != name) {
                    all.push(Command {
                        name: name.into(),
                        description: description.into(),
                        hint: hint.into(),
                        whose: Whose::Agent,
                    });
                }
            }
        }
        all
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn beside(first: &[&str]) -> Invocation {
        let first: Vec<String> = first.iter().map(|a| a.to_string()).collect();
        let read = |path: &str| {
            (path == "s.json")
                .then(|| r#"{"skillOverrides": {"a": "off"}, "env": {"KEY": "secret"}, "hooks": {"Stop": []}}"#.into())
        };
        Beside::invocation(&Claude, &first, 7, Path::new("/t"), &read)
    }

    #[test]
    fn a_second_one_has_what_says_which_commands_there_are_and_nothing_else_of_the_first() {
        let theirs = |first: &[&str]| {
            let args = beside(first).args;
            args[..args.iter().position(|a| a == "-p").unwrap()].join(" ")
        };
        let first = [
            "--model",
            "opus",
            "--add-dir",
            "a",
            "../b",
            "--resume",
            "id",
            "--plugin-dir",
            "p",
            "--plugin-dir=q",
            "--bare",
        ];
        assert_eq!(theirs(&first), "--add-dir a ../b --plugin-dir p --plugin-dir q --bare");
        assert_eq!(
            theirs(&["--setting-sources", "user", "--append-system-prompt", "x", "--", "--bare"]),
            "--setting-sources user"
        );
        assert_eq!(theirs(&["--mcp-config", "m.json", "do this", "--session-id", "x", "--continue"]), "");
    }

    #[test]
    fn a_second_one_runs_nothing_and_repeats_no_secret() {
        for first in [
            vec![],
            vec!["--settings", "s.json"],
            vec![r#"--settings={"skillOverrides":{"a":"off"},"apiKeyHelper":"x"}"#],
        ] {
            let made = beside(&first);
            assert!(!format!("{made:?}").contains("secret"), "{made:?}");
            assert!(made.args.iter().any(|a| a == "--strict-mcp-config"), "{made:?}");
            assert_eq!(made.args.iter().filter(|a| *a == "--settings").count(), 1, "the last counts alone");
            let settings: Value = serde_json::from_str(made.args.last().unwrap()).unwrap();
            assert_eq!((&settings["disableAllHooks"], &settings["apiKeyHelper"]), (&json!(true), &json!("")));
            assert_eq!(settings["env"]["CLAUDE_CODE_USE_BEDROCK"], "0");
            assert_eq!(settings["skillOverrides"]["a"] == "off", !first.is_empty());
            assert!(settings.get("hooks").is_none());
        }
        let id = "00000000-5aa2-4000-8000-000000000007";
        assert!(beside(&[]).args.iter().any(|a| a == id) && is_beside(id));
    }

    #[test]
    fn a_second_one_is_given_no_setting_that_it_would_not_take() {
        for (theirs, given) in [
            (r#"{"enabledPlugins":"x","skillOverrides":["a"]}"#, json!([null, null])),
            (r#"{"enabledPlugins":{"a@b":"yes"},"skillOverrides":{"a":"nonsense","b":false}}"#, json!([null, null])),
            (
                r#"{"enabledPlugins":{"a@b":"yes","c@d":false},"skillOverrides":{"a":0,"b":"name-only"}}"#,
                json!([{"c@d": false}, {"b": "name-only"}]),
            ),
            ("{", json!([null, null])),
        ] {
            let settings: Value = serde_json::from_str(beside(&["--settings", theirs]).args.last().unwrap()).unwrap();
            assert_eq!(json!([settings["enabledPlugins"], settings["skillOverrides"]]), given, "{theirs}");
            assert_eq!(settings["disableAllHooks"], true);
        }
    }

    #[test]
    fn a_second_one_that_runs_a_hook_all_the_same_is_not_heard_out() {
        let reads = |line: &str| Claude.reads(line, &[]);
        assert_eq!(reads(r#"{"type":"system","subtype":"init"}"#), None);
        assert_eq!(reads("no json"), None);
        assert!(reads(r#"{"type":"system","subtype":"hook_started"}"#).unwrap().is_err());
        let first = ["--settings=s.json".to_string()];
        let why = Claude.reads(r#"{"type":"system","subtype":"hook_started"}"#, &first).unwrap().unwrap_err();
        assert!(why.contains("--settings"), "{why}");
        assert!(reads(r#"{"type":"control_response","response":{"subtype":"error"}}"#).unwrap().is_err());
        let line = r#"{"type":"control_response","response":{"response":{"commands":[],"account":{"email":"a@b"}}}}"#;
        assert_eq!(reads(line), Some(Ok(json!({"commands": []}))), "nothing else that it says is passed on");
    }

    #[test]
    fn a_terminal_has_what_works_there() {
        let own = |name: &str| json!({"name": name, "builtin": true});
        let names = |said: Value| Claude.commands(&said).into_iter().map(|c| c.name).collect::<Vec<_>>();
        let said = json!({"commands": [own("color"), own("usage"), own("agents"), {"name": "plan", "source": "user"}]});
        assert_eq!(names(said), ["color", "plan", "subtask"]);
        assert!(names(json!({"commands": []})).is_empty());
    }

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
            {"name": "plugin:my.inst:srv-inst:recall (MCP)", "description": "Recalls a note"},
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
                ("mcp__plugin_my_inst_srv-inst__recall", "Recalls a note", "", Whose::Server),
                ("mcp__my_notes_of-x__recall", "Recalls a note", "", Whose::Server),
                ("yajna:project", "(yajna) Bootstrap", "", Whose::Extension),
            ]
        );
        assert!(read(&Value::Null).is_empty());
    }
}
