//! Claude Code.

use std::path::{Path, PathBuf};

use serde_json::json;

use own::Kind;
use saarthi_proto::written::unseen;

use crate::{
    AskTool, Caps, Driver, Harness, Invocation, Launch, Needs, Observer, Origin, Records, Server, Switch, Terminal,
};

mod agents;
mod commands;
mod defaults;
pub mod facts;
mod follows;
pub mod held;
pub mod hooks;
mod keys;
mod own;
pub mod past;
mod records;
pub mod registry;
pub mod restore;
pub mod stream;
mod tasks;

pub use records::project_name;

pub use tasks::at_its_end;

pub struct Claude;

/// What `CLAUDE_CODE_OAUTH_TOKEN` holds in a session whose requests the node sends on: never a credential.
pub const DUMMY_TOKEN: &str = "saarthi-proxied";
/// What `ANTHROPIC_BASE_URL` holds: plain HTTP over the socket, the TLS done outside.
pub const BASE_URL: &str = "http://api.anthropic.com";

/// The variables that send its requests to the node ([`Harness::api_env`]).
pub const TOKEN: &str = "CLAUDE_CODE_OAUTH_TOKEN";
const API_SOCKET: &str = "ANTHROPIC_UNIX_SOCKET";
const API_BASE: &str = "ANTHROPIC_BASE_URL";

/// The name of a session's proxy socket, told apart by `id`.
pub fn proxy_name(id: &str) -> String {
    format!("claude-api-{id}.sock")
}

fn is_proxy(socket: &Path) -> bool {
    let name = socket.file_name().and_then(|n| n.to_str()).unwrap_or_default();
    name.starts_with("claude-api-") && name.ends_with(".sock")
}

/// The permission modes it takes (EXP-20261209-m72qhj).
pub const MODES: [&str; 5] = ["default", "acceptEdits", "plan", "auto", "bypassPermissions"];
/// Those it can be started in: `manual` is what a running session calls `default`.
pub const LAUNCH_MODES: [&str; 6] = ["acceptEdits", "auto", "bypassPermissions", "manual", "dontAsk", "plan"];
pub const EFFORTS: [&str; 5] = ["low", "medium", "high", "xhigh", "max"];

/// Other sessions' messaging sockets: a sandboxed session must not prompt them.
pub const CC_SOCKS: &str = "/private/tmp/cc-socks";

/// Whether a command of Claude Code's own is one that we looked at.
pub fn knows(command: &str) -> bool {
    own::is(command).is_some()
}

impl Harness for Claude {
    fn id(&self) -> &'static str {
        "claude-code"
    }

    fn shown(&self, tool: &str, input: &serde_json::Value) -> crate::fact::Tool {
        facts::shown(tool, input)
    }

    fn asks(&self, tool: &str, input: &serde_json::Value) -> crate::fact::Call {
        facts::asks(tool, input)
    }

    fn caps(&self, origin: Origin) -> Caps {
        let names = |l: &[&str]| l.iter().map(|m| m.to_string()).collect::<Vec<_>>();
        let all = Caps {
            interrupt: true,
            steer: true,
            gate: true,
            questions: true,
            modes: names(&MODES),
            models: true,
            efforts: names(&EFFORTS),
            resume: true,
            fork: true,
            tasks: true,
            stop_task: true,
            suggestions: true,
            windows: true,
            dialogs: false,
            agents: true,
        };
        match origin {
            Origin::Spawned => all,
            Origin::Wrapped => {
                Caps { modes: names(&keys::CYCLE), stop_task: false, windows: false, dialogs: true, ..all }
            }
            Origin::Bare => Caps {
                interrupt: false,
                modes: Vec::new(),
                models: false,
                efforts: Vec::new(),
                stop_task: false,
                windows: false,
                ..all
            },
        }
    }

    fn accepts(&self, model: &str, effort: &str) -> bool {
        keys::accepts(model, effort)
    }

    /// By the list of its own commands ([`own`]); any other name is a prompt. Typed at a terminal a space before a command is
    /// nothing, its menu completes one that is begun, and more of them do something. There
    /// `/config permissionMode=plan` is the mode of the person's every session from then on; headless `/plan` is not
    /// there, and `/config` leaves the mode alone ([[RUN-20261229-393mam]], [[RUN-20261229-4d9kmr]]). What comes by the
    /// mailbox of a session that was started by hand is no command at all.
    fn switches(&self, prompt: &str, origin: Origin) -> Vec<Switch> {
        if origin == Origin::Bare {
            return Vec::new();
        }
        let prompt: String = prompt.chars().filter(|c| !unseen(*c)).collect();
        let prompt = prompt.trim();
        let typed = origin == Origin::Wrapped;
        if typed && prompt.starts_with('!') {
            let does = "`!` runs what follows it in the shell at once, as whoever runs the session";
            return vec![Switch::Person(does.into())];
        }
        let (name, words) = prompt.split_once(char::is_whitespace).unwrap_or((prompt, ""));
        let Some(name) = name.strip_prefix('/') else { return Vec::new() };
        let kinds: Vec<_> = match own::is(name) {
            Some(kind) => vec![kind],
            // Behind a blank it is completed no more, and is unknown.
            None if typed && words.is_empty() => own::completed(name).collect(),
            None => Vec::new(),
        };
        let mut out = Vec::new();
        if kinds.contains(&Kind::Model) {
            out.push(Switch::Model);
        }
        if kinds.contains(&Kind::Plan) {
            out.push(Switch::Mode("plan".into()));
        }
        if ["config", "settings"].contains(&name) {
            let words = words.replace('=', " = ");
            let words: Vec<_> = words.split_whitespace().collect();
            out.extend(words.windows(3).filter_map(|w| match w {
                ["model", "=", _] => Some(Switch::Model),
                ["permissionMode", "=", mode] => Some(Switch::Mode(mode.to_string())),
                _ => None,
            }));
        }
        if kinds.contains(&Kind::Person) || typed && kinds.contains(&Kind::AtTerminal) {
            let does = match name {
                "config" | "settings" => "writes the settings of whoever runs the session",
                _ => "is or may become a command of Claude Code's that does more than work on this conversation",
            };
            out.push(Switch::Person(format!("`/{name}` {does}")));
        }
        out
    }

    fn probe_model(&self) -> Option<&'static str> {
        Some("haiku")
    }

    /// `-p` serves many turns over stream-json. Under a dummy it cannot read its account's default
    /// mode, so it runs in auto unless one is named ([[EXP-20261114-d82rcz]]).
    fn invocation(&self, l: &Launch) -> Invocation {
        let how = if l.resume { "--resume" } else { "--session-id" };
        let mut args: Vec<String> =
            ["-p", "--input-format", "stream-json", "--output-format", "stream-json", "--verbose"]
                .map(String::from)
                .into();
        // Without it nothing is said before a message is whole, and one that is long looks as one that never comes
        // ([[EXP-20261228-0230a4]]).
        args.extend([how, l.id, "--include-partial-messages"].map(String::from));
        let (mut env, mut servers, mut allowed) = (Vec::new(), serde_json::Map::new(), Vec::new());
        let mut add = |more: &[&str]| args.extend(more.iter().map(|a| a.to_string()));
        if let Some(settings) = l.settings {
            add(&["--settings", settings]);
        }
        // What the folder tells the agent is read all the same: it runs nothing ([[EXP-20261227-5gr038]]).
        if l.alone {
            add(&["--setting-sources", "user", "--add-dir", l.cwd]);
            env.push(("CLAUDE_CODE_ADDITIONAL_DIRECTORIES_CLAUDE_MD".into(), "1".into()));
        }
        match l.mode {
            "" if l.proxied => add(&["--permission-mode", "auto"]),
            "" => {}
            mode => add(&["--permission-mode", mode]),
        }
        if !l.model.is_empty() {
            add(&["--model", l.model]);
        }
        // Claude Code makes a suggestion only with the variable set as well (EXP-20261209-krtvaq).
        if l.suggest {
            add(&["--prompt-suggestions"]);
            env.push(("CLAUDE_CODE_ENABLE_PROMPT_SUGGESTION".into(), "1".into()));
        }
        // `-p` has no AskUserQuestion (EXP-20261016-rq1404): the node's tool stands in for it.
        if let Some(ask) = &l.ask {
            let server =
                json!({"type": "http", "url": ask.url, "headers": {"Authorization": format!("Bearer {}", ask.bearer)}});
            servers.insert(ask.server.into(), server);
            allowed.push(mcp_name(ask));
            let ms = ask.hold.as_millis().to_string();
            env.push(("MCP_TOOL_TIMEOUT".into(), ms.clone()));
            env.push(("CLAUDE_CODE_MCP_TOOL_IDLE_TIMEOUT".into(), ms));
        }
        for (name, server) in l.servers {
            let server = match server {
                Server::Program { command, args, env } => {
                    json!({"type": "stdio", "command": command, "args": args, "env": env})
                }
                Server::Http { url, headers } => json!({"type": "http", "url": url, "headers": headers}),
            };
            servers.insert(name.clone(), server);
        }
        let mut files = Vec::new();
        if !servers.is_empty() {
            let config = json!({"mcpServers": servers}).to_string();
            // In a file: every user of a machine can read arguments, and this has the word by which the session asks.
            let file = Path::new(l.beside).with_extension("mcp.json");
            args.extend(["--mcp-config".into(), file.to_string_lossy().into_owned()]);
            files.push((file, config));
        }
        allowed.extend_from_slice(l.allowed);
        // Each takes all that follows up to the next flag.
        for (flag, tools) in [("--allowedTools", &allowed[..]), ("--disallowedTools", l.disallowed)] {
            if !tools.is_empty() {
                args.push(flag.into());
                args.extend_from_slice(tools);
            }
        }
        let added = self.added(l);
        if !added.is_empty() {
            args.extend(["--append-system-prompt".to_string(), added]);
        }
        Invocation { args, env, files, begins: None }
    }

    /// Claude Code takes one such prompt.
    fn added(&self, l: &Launch) -> String {
        let ask = l.ask.as_ref().map(|ask| ask_prompt(&mcp_name(ask)));
        ask.into_iter().chain(Some(l.prompt.to_string()).filter(|p| !p.is_empty())).collect::<Vec<_>>().join("\n\n")
    }

    fn stop_task_prompt(&self, task: &str) -> Option<String> {
        Some(format!("Stop the background shell {task} with TaskStop, and do nothing else."))
    }

    fn api_env(&self, socket: &Path) -> Vec<(String, String)> {
        [
            (TOKEN, DUMMY_TOKEN.to_string()),
            (API_SOCKET, socket.to_string_lossy().into_owned()),
            (API_BASE, BASE_URL.to_string()),
        ]
        .map(|(k, v)| (k.to_string(), v))
        .into()
    }

    fn proxied(&self, env: &dyn Fn(&str) -> Option<String>) -> Vec<&'static str> {
        let mut names = Vec::new();
        if env(API_SOCKET).is_some_and(|s| is_proxy(Path::new(&s))) {
            names.push(API_SOCKET);
            if env(API_BASE).is_some_and(|v| v == BASE_URL) {
                names.push(API_BASE);
            }
        }
        if env(TOKEN).is_some_and(|v| v == DUMMY_TOKEN) {
            names.push(TOKEN);
        }
        names
    }

    fn config_env(&self, config: &Path) -> (String, String) {
        ("CLAUDE_CONFIG_DIR".into(), config.to_string_lossy().into_owned())
    }

    fn asking(&self, questions: &[crate::Question]) -> (String, serde_json::Value) {
        (hooks::QUESTION_TOOL.into(), hooks::asking(questions))
    }

    fn says_commands(&self) -> bool {
        true
    }

    fn beside(&self) -> Option<&dyn crate::Beside> {
        Some(self)
    }

    fn starts_in(&self) -> &'static [&'static str] {
        &LAUNCH_MODES
    }

    fn start_of<'a>(&self, mode: &'a str) -> &'a str {
        if mode == "default" { "manual" } else { mode }
    }

    fn only_plans(&self, mode: &str) -> bool {
        mode == "plan"
    }

    fn owns(&self, variable: &str) -> bool {
        // Its login and settings are in the home, or on a Mac in the keychain under the user's name, and the sockets
        // it is reached by in a directory of XDG's.
        let of_the_user = matches!(variable, "HOME" | "USER" | "LOGNAME") || variable.starts_with("XDG_");
        self.marks_child(variable) || of_the_user || variable.starts_with("ANTHROPIC") || variable.starts_with("MCP_")
    }

    fn marks_child(&self, variable: &str) -> bool {
        variable.starts_with("CLAUDE") || variable == "AI_AGENT"
    }

    /// The binary, or its Nix wrapper's target.
    fn programs(&self) -> &'static [&'static str] {
        &["claude", ".claude-wrapped"]
    }

    fn needs(&self, state: &Path) -> Needs {
        let s = |p: PathBuf| p.to_string_lossy().into_owned();
        Needs {
            env: vec![
                self.config_env(&state.join("claude")),
                // It ignores TMPDIR for its own files.
                ("CLAUDE_CODE_TMPDIR".into(), s(state.join("tmp"))),
            ],
            denied: vec![CC_SOCKS.into()],
        }
    }

    fn secrets(&self, home: &Path, config: &Path) -> Vec<PathBuf> {
        // The last two hold the keys of its MCP servers and may hold one of the API; which is in use goes by where the
        // directory is.
        vec![config.join(".credentials.json"), home.join(".claude.json"), config.join(".claude.json")]
    }

    fn driver(&self, _: &Launch) -> Box<dyn Driver> {
        Box::new(stream::Stream::default())
    }

    fn records(&self) -> Option<&dyn Records> {
        Some(self)
    }

    fn observer(&self) -> Option<&dyn Observer> {
        Some(self)
    }

    fn follows(&self) -> Option<&dyn crate::follows::Follows> {
        Some(self)
    }

    fn terminal(&self) -> Option<&dyn Terminal> {
        Some(self)
    }
}

/// An MCP tool's name as the session sees it.
fn mcp_name(ask: &AskTool) -> String {
    format!("mcp__{}__{}", ask.server, ask.tool)
}

/// What the session is told of it, appended to its system prompt.
fn ask_prompt(tool: &str) -> String {
    format!(
        "The person running this session is on another device and answers through saarthi. AskUserQuestion is not \
         available in this session: whenever you would ask with AskUserQuestion, call the {tool} tool instead (load it \
         with ToolSearch first if it is deferred), with the same input: one to four questions, each with a short \
         header, two to four options with a label and a description, and multiSelect. It returns the person's answers \
         when they have answered, which can take a while; do not ask in plain text what this tool can ask."
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn only_what_the_node_gave_a_session_is_kept_from_the_next() {
        let of = |vars: &[(&str, &str)]| {
            let vars: Vec<(String, String)> = vars.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect();
            Claude.proxied(&|name| vars.iter().find(|(k, _)| k == name).map(|(_, v)| v.clone()))
        };
        let ours = format!("/run/x/{}", proxy_name("0a1b"));
        assert_eq!(
            of(&[(API_SOCKET, &ours), (API_BASE, BASE_URL), (TOKEN, DUMMY_TOKEN)]),
            [API_SOCKET, API_BASE, TOKEN]
        );
        assert!(of(&[(API_SOCKET, "/their/own.sock"), (API_BASE, BASE_URL), (TOKEN, "sk-theirs")]).is_empty());
        assert!(Claude.marks_child("CLAUDECODE") && Claude.marks_child("AI_AGENT") && !Claude.marks_child("PATH"));
    }

    #[test]
    fn a_launch_becomes_arguments_and_environment() {
        let plain = Claude.invocation(&Launch { id: "s1", ..Default::default() });
        let stream = "-p --input-format stream-json --output-format stream-json --verbose";
        assert_eq!(
            (plain.args.join(" "), plain.env.len()),
            (format!("{stream} --session-id s1 --include-partial-messages"), 0)
        );
        let ask =
            AskTool { url: "http://h/mcp", bearer: "b", server: "saarthi", tool: "ask", hold: Duration::from_secs(1) };
        let all = Claude.invocation(&Launch {
            id: "s1",
            resume: true,
            model: "haiku",
            settings: Some("{}"),
            ask: Some(ask),
            proxied: true,
            suggest: true,
            ..Default::default()
        });
        let args = all.args.join(" ");
        assert!(
            args.starts_with(&format!(
                "{stream} --resume s1 --include-partial-messages --settings {{}} --permission-mode auto --model haiku"
            )),
            "{args}"
        );
        assert!(
            args.contains("--prompt-suggestions --mcp-config") && args.contains("--allowedTools mcp__saarthi__ask")
        );
        assert!(!args.contains("Bearer") && args.contains("call the mcp__saarthi__ask tool instead"), "{args}");
        assert!(all.files[0].1.contains("Bearer b"));
        assert!(all.env.contains(&("MCP_TOOL_TIMEOUT".into(), "1000".into())), "{:?}", all.env);
        assert!(all.env.contains(&("CLAUDE_CODE_ENABLE_PROMPT_SUGGESTION".into(), "1".into())));
        // What it is held to and lent. A secret is in no argument.
        let one = |k: &str, v: &str| [(k.to_string(), v.to_string())].into();
        let program = Server::Program { command: "notes".into(), args: vec!["-q".into()], env: one("KEY", "s3cret") };
        let servers = [
            ("notes".to_string(), program),
            ("web".to_string(), Server::Http { url: "http://w".into(), headers: one("Authorization", "s3cret") }),
        ];
        let held = Claude.invocation(&Launch {
            id: "s1",
            ask: Some(ask),
            prompt: "Teach.",
            allowed: &["Bash(git log:*)".to_string()],
            disallowed: &["Write".to_string(), "Bash(rm:*)".to_string()],
            servers: &servers,
            beside: "/run/x/s1",
            ..Default::default()
        });
        let at = |flag: &str| held.args.iter().position(|a| a == flag).unwrap();
        assert_eq!(held.args[at("--mcp-config") + 1], "/run/x/s1.mcp.json");
        assert_eq!(held.args[at("--allowedTools") + 1..][..2], ["mcp__saarthi__ask", "Bash(git log:*)"]);
        assert_eq!(held.args[at("--disallowedTools") + 1..][..2], ["Write", "Bash(rm:*)"]);
        assert!(held.args[at("--append-system-prompt") + 1].ends_with("can ask.\n\nTeach."));
        assert!(!held.args.join(" ").contains("s3cret") && !held.args.join(" ").contains("Bearer"));
        let config: serde_json::Value = serde_json::from_str(&held.files[0].1).unwrap();
        assert_eq!(config["mcpServers"]["notes"]["env"]["KEY"], "s3cret");
        assert_eq!(config["mcpServers"]["web"]["url"], "http://w");
        assert!(config["mcpServers"]["saarthi"]["headers"]["Authorization"].is_string());
        // Asked for, a mode is what it runs in, hub or not.
        let plan = Claude.invocation(&Launch { id: "s1", mode: "plan", proxied: true, ..Default::default() });
        assert!(plan.args.join(" ").ends_with("--permission-mode plan"));
    }

    /// By what each did at a terminal or headless ([[RUN-20261229-393mam]], [[RUN-20261229-4d9kmr]]).
    #[test]
    fn what_a_prompt_does_is_known_beforehand() {
        let does = |prompt: &str, origin| {
            let of = |s| match s {
                Switch::Model => "model".into(),
                Switch::Mode(m) => m,
                Switch::Person(_) => "person".into(),
            };
            Claude.switches(prompt, origin).into_iter().map(of).collect::<Vec<String>>().join(" ")
        };
        for (prompt, headless, typed) in [
            ("/model opus", "model", "model"),
            (" /model\topus", "model", "model"),
            ("\u{feff}/model opus", "model", "model"),
            ("/effort high", "model", "model"),
            ("/config verbose=true model=opus", "model person", "model person"),
            ("/config\u{2028}verbose=true", "person", "person"),
            ("/config permissionMode=acceptEdits", "acceptEdits person", "acceptEdits person"),
            ("/settings\u{a0}permissionMode=plan", "plan person", "plan person"),
            ("/config verbose=true", "person", "person"),
            ("/config", "person", "person"),
            ("/plan do it", "plan", "plan"),
            ("/pl\u{200b}an", "plan", "plan"),
            ("/Pla", "", "plan"),
            ("/Conf", "", "person"),
            ("/set", "", "person"),
            ("/mode", "", "model person"),
            ("/", "", "model plan person"),
            ("/logout", "", "person"),
            ("/logo", "", "person"),
            ("/export out.txt", "", "person"),
            ("/plugin marketplace add x/y", "", "person"),
            ("/changelog for 1.2", "", "person"),
            ("/restart", "", "person"),
            ("/usage", "", "person"),
            ("/autocompact 200k", "person", "person"),
            ("/output-style Concise", "person", "person"),
            ("/insights", "person", "person"),
            ("/slack", "", "person"),
            ("/STYLE", "", "person"),
            ("/logo and more", "", ""),
            ("/compact keep it", "", ""),
            ("/comp", "", ""),
            ("/review", "", ""),
            ("/deploy", "", ""),
            ("/skill-of-theirs", "", ""),
            ("!touch x", "", "person"),
            ("\t!touch x", "", "person"),
            ("/etc/hosts is wrong", "", ""),
            ("what does /model do?", "", ""),
            ("wow!", "", ""),
            ("", "", ""),
        ] {
            assert_eq!(
                (&*does(prompt, Origin::Spawned), &*does(prompt, Origin::Wrapped)),
                (headless, typed),
                "{prompt:?}"
            );
            assert_eq!(does(prompt, Origin::Bare), "", "{prompt:?}");
        }
    }
}
