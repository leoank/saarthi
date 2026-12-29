//! Pi (`pi --mode rpc`, 1.11), of which [[EXP-20261225-eza01j]] has what each part here rests on.
//!
//! It has no permission modes and no word on who may decide: what stands between it and its tools is an extension of ours
//! ([`GATE`]), written anew at each start and told apart by a word that nobody could know before. No prompt goes to it before the
//! extension has said that word, and Pi itself does not start when it cannot load it.

use std::path::{Path, PathBuf};

use serde_json::{Value, json};

use crate::{
    COMPLETIONS, Caps, Driver, Harness, Invocation, Launch, Needs, Observer, Origin, Records, ServedModel, Server,
    Switch, Terminal, fact,
};

mod commands;
mod facts;
mod lacks;
mod lists;
mod records;
mod stream;

pub struct Pi;

/// The extension, below a line that has what the session is given.
const GATE: &str = include_str!("gate.js");

/// The modes that the extension makes, by the names that everybody has for them: `manual` asks before all but reading in the
/// session's directory.
pub const MODES: [&str; 3] = ["manual", "acceptEdits", "bypassPermissions"];
/// The same as a session that runs calls them, as one of Claude Code's does.
const RUNS_IN: [&str; 3] = ["default", MODES[1], MODES[2]];

fn started(mode: &str) -> &str {
    if mode == RUNS_IN[0] { MODES[0] } else { mode }
}

fn runs_in(mode: &str) -> &str {
    if mode == MODES[0] { RUNS_IN[0] } else { mode }
}

pub const EFFORTS: [&str; 7] = ["off", "minimal", "low", "medium", "high", "xhigh", "max"];

/// The first version whose stream and session files are the ones read here.
pub const SINCE: (u32, u32) = (1, 11);

const CONFIG: &str = "PI_CODING_AGENT_DIR";
/// Where the extension sends the requests of a session under an account of the hub's.
const API: &str = "SAARTHI_PI_API";

/// A server's model as Pi is told one. Nobody has a price for it.
fn served(m: &ServedModel) -> Value {
    let levels = EFFORTS.map(|e| (e.to_string(), json!(m.efforts.get(e))));
    json!({
        "id": m.id, "name": m.id, "reasoning": !m.efforts.is_empty(), "thinkingLevelMap": serde_json::Map::from_iter(levels),
        "input": if m.images { vec!["text", "image"] } else { vec!["text"] },
        "contextWindow": m.context, "maxTokens": m.output,
        "cost": {"input": 0, "output": 0, "cacheRead": 0, "cacheWrite": 0},
    })
}

impl Harness for Pi {
    fn id(&self) -> &'static str {
        "pi"
    }

    fn config(&self, home: &Path) -> PathBuf {
        home.join(".pi/agent")
    }

    fn caps(&self, origin: Origin) -> Caps {
        if origin != Origin::Spawned {
            // One that was read from its file, of ours: over, and to go on from.
            return Caps { resume: true, fork: true, ..Default::default() };
        }
        Caps {
            interrupt: true,
            steer: true,
            gate: true,
            questions: true,
            models: true,
            modes: RUNS_IN.map(String::from).into(),
            efforts: EFFORTS.map(String::from).into(),
            resume: true,
            fork: true,
            ..Default::default()
        }
    }

    fn says_commands(&self) -> bool {
        true
    }

    fn starts_in(&self) -> &'static [&'static str] {
        &MODES
    }

    fn start_of<'a>(&self, mode: &'a str) -> &'a str {
        started(mode)
    }

    fn usual_mode(&self) -> &'static str {
        RUNS_IN[0]
    }

    /// Those at a server of one's own. The keys of Anthropic, OpenAI and Google wait for one to try them with (ADR-0108).
    fn takes(&self, speaks: &str, kind: &str) -> bool {
        speaks == COMPLETIONS && kind == "api-key"
    }

    fn shown(&self, tool: &str, input: &Value) -> fact::Tool {
        facts::shown(tool, input)
    }

    fn added(&self, l: &Launch) -> String {
        let ask = l.ask.as_ref().map(|a| {
            format!(
                "The person running this session is on another device. What you would ask them, ask with the tool \
                 mcp__{}__{}: it returns their answer, which can take a while.",
                a.server, a.tool
            )
        });
        ask.into_iter().chain(Some(l.prompt.to_string()).filter(|p| !p.is_empty())).collect::<Vec<_>>().join("\n\n")
    }

    fn asks(&self, tool: &str, input: &Value) -> fact::Call {
        facts::asks(tool, input)
    }

    /// A tool by its whole name: Pi knows no rules on what a call says.
    fn is_rule(&self, rule: &str) -> bool {
        rule.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
    }

    fn accepts(&self, model: &str, effort: &str) -> bool {
        let model = !model.starts_with('-') && model.chars().all(|c| c.is_ascii_graphic());
        model && (effort.is_empty() || EFFORTS.contains(&effort))
    }

    fn switches(&self, prompt: &str, _: Origin) -> Vec<Switch> {
        match prompt.split_whitespace().next() {
            Some("/model" | "/thinking") => vec![Switch::Model],
            _ => Vec::new(),
        }
    }

    /// Its accounts have no windows that it tells of.
    fn probe_model(&self) -> Option<&'static str> {
        None
    }

    fn invocation(&self, l: &Launch) -> Invocation {
        let gate = Path::new(l.beside).with_extension("gate.js");
        let text = |p: &Path| p.to_string_lossy().into_owned();
        let mut args: Vec<String> = ["--mode", "rpc"].map(String::from).into();
        let mut add = |more: &[&str]| args.extend(more.iter().map(|a| a.to_string()));
        add(&["--session", l.records]);
        // Ours, and its own for MCP: no other of the person's, of the project's or of what a session wrote there, as one that is
        // loaded beside ours changes a call after it was allowed. `.pi` of the project is not read at all.
        add(&["--no-extensions", "--extension", &text(&gate), "--extension", "builtin:mcp", "--no-approve"]);
        // Off by themselves, and the ones that need no leave.
        add(&["--tools", "+grep,+find,+ls"]);
        match &l.server {
            // One that it has not was refused before this.
            Some(s) => add(&["--model", &format!("{}/{}", s.name, s.model(l.model).unwrap_or(l.model))]),
            None if !l.model.is_empty() => add(&["--model", l.model]),
            None => {}
        }
        let added = self.added(l);
        if !added.is_empty() {
            add(&["--append-system-prompt", &added]);
        }
        let server = |s: &Server| match s {
            Server::Program { command, args, env } => json!({"command": command, "args": args, "env": env}),
            Server::Http { url, headers } => json!({"url": url, "headers": headers}),
        };
        let given = json!({
            "word": l.word,
            "mode": if l.mode.is_empty() { MODES[0] } else { l.mode },
            "allowed": l.allowed,
            "forbidden": l.disallowed,
            "ask": l.ask.as_ref().map(|a| json!({
                "server": a.server, "tool": a.tool, "url": a.url, "bearer": a.bearer, "timeout": a.hold.as_secs(),
            })),
            "account": l.server.map(|s| json!({"provider": s.name, "models": s.models.iter().map(served).collect::<Vec<_>>()})),
            "servers": l.servers.iter().map(|(name, s)| (name.clone(), server(s))).collect::<serde_json::Map<_, _>>(),
        });
        let header = json!({"type": "session", "version": 3, "id": l.id, "timestamp": l.now, "cwd": l.cwd});
        Invocation {
            args,
            env: vec![
                ("PI_OFFLINE".into(), "1".into()),
                // What it made of our extension before would lie where a session can write.
                ("JITI_FS_CACHE".into(), "false".into()),
            ],
            files: vec![(gate, format!("const GIVEN = {given};\n{GATE}"))],
            // With this it is the session that we say, in the file that we say, new or not.
            begins: Some((l.records.into(), format!("{header}\n"))),
        }
    }

    fn failed_to_start(&self, said: &str, l: &Launch) -> Option<String> {
        lacks::told(said, l.boxed.map(Into::into).as_ref())
    }

    fn stop_task_prompt(&self, _: &str) -> Option<String> {
        None
    }

    fn api_env(&self, socket: &Path) -> Vec<(String, String)> {
        vec![(API.into(), socket.to_string_lossy().into_owned())]
    }

    /// What a `claude` that it runs would take for its own.
    fn proxied(&self, env: &dyn Fn(&str) -> Option<String>) -> Vec<&'static str> {
        crate::claude::Claude.proxied(env)
    }

    fn config_env(&self, config: &Path) -> (String, String) {
        (CONFIG.into(), config.to_string_lossy().into_owned())
    }

    /// Its keys are in the environment of whoever starts it, and are the person's to lend or not.
    fn owns(&self, variable: &str) -> bool {
        variable == CONFIG || matches!(variable, "HOME" | "USER" | "LOGNAME") || variable.starts_with("XDG_")
    }

    fn marks_child(&self, variable: &str) -> bool {
        matches!(variable, "PI_CODING_AGENT" | "PI_PROVIDER" | "PI_MODEL" | "PI_REASONING_LEVEL" | "AI_AGENT")
            || variable.starts_with("PI_SESSION_")
    }

    fn programs(&self) -> &'static [&'static str] {
        &["pi"]
    }

    fn needs(&self, state: &Path) -> Needs {
        Needs { env: vec![self.config_env(&state.join(self.folder()))], denied: Vec::new() }
    }

    fn driver(&self, launch: &Launch) -> Box<dyn Driver> {
        Box::new(stream::Rpc::new([launch.word, launch.secret], launch.server, launch.boxed.map(Into::into)))
    }

    fn lists(&self) -> Option<&dyn crate::Lists> {
        Some(self)
    }

    fn records(&self) -> Option<&dyn Records> {
        Some(self)
    }

    /// One that somebody started by hand is not seen: that takes an extension of ours in their `~/.pi`.
    fn observer(&self) -> Option<&dyn Observer> {
        None
    }

    fn terminal(&self) -> Option<&dyn Terminal> {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_server_that_it_does_not_know_is_told_to_it_with_its_models() {
        let models = ["m", "qwen/m2"].map(|id| ServedModel {
            id: id.into(),
            context: 9,
            output: 5,
            efforts: [("high".to_string(), "max".to_string())].into(),
            ..Default::default()
        });
        let server = crate::Served { name: "qwen", models: &models };
        for (said, is) in [("", "m"), ("m", "m"), ("qwen/m", "m"), ("qwen/m2", "qwen/m2"), ("qwen/qwen/m2", "qwen/m2")]
        {
            let i = Pi.invocation(&Launch { model: said, server: Some(server), ..Default::default() });
            assert!(i.args.join(" ").contains(&format!("--model qwen/{is}")), "{said}: {:?}", i.args);
            let given = i.files[0].1.lines().next().unwrap().to_string();
            let given: Value =
                serde_json::from_str(given.trim_start_matches("const GIVEN = ").trim_end_matches(';')).unwrap();
            let first = &given["account"]["models"][0];
            assert_eq!((&given["account"]["provider"], &first["id"]), (&json!("qwen"), &json!("m")));
            assert_eq!(
                (&first["thinkingLevelMap"]["high"], &first["thinkingLevelMap"]["low"]),
                (&json!("max"), &Value::Null)
            );
        }
        assert!(server.model("x").unwrap_err().contains("m, qwen/m2"));
        assert!(Pi.takes(COMPLETIONS, "api-key") && !Pi.takes(crate::MESSAGES, "oauth-token"));
    }

    #[test]
    fn it_is_started_with_our_extension_alone_and_a_file_that_is_there() {
        let l = Launch {
            id: "u-1",
            cwd: "/w",
            word: "w0rd",
            now: "2026-12-26T00:00:00Z",
            beside: "/lent/u-1",
            records: "/c/sessions/--w--/u-1.jsonl",
            model: "openai/gpt-x",
            disallowed: &["bash".into()],
            ..Default::default()
        };
        let i = Pi.invocation(&l);
        let said = i.args.join(" ");
        assert_eq!(
            said,
            "--mode rpc --session /c/sessions/--w--/u-1.jsonl --no-extensions --extension /lent/u-1.gate.js --extension \
             builtin:mcp --no-approve --tools +grep,+find,+ls --model openai/gpt-x"
        );
        let (file, text) = &i.files[0];
        assert_eq!(file, Path::new("/lent/u-1.gate.js"));
        let given: Value = serde_json::from_str(
            text.lines().next().unwrap().trim_start_matches("const GIVEN = ").trim_end_matches(';'),
        )
        .unwrap();
        assert_eq!(
            (&given["word"], &given["mode"], &given["forbidden"][0]),
            (&json!("w0rd"), &json!("manual"), &json!("bash"))
        );
        let (file, header) = i.begins.unwrap();
        assert_eq!(file, Path::new("/c/sessions/--w--/u-1.jsonl"));
        assert_eq!(serde_json::from_str::<Value>(&header).unwrap()["id"], "u-1");
        assert!(Pi.is_rule("mcp__x__y") && !Pi.is_rule("bash(git *)") && !Pi.is_rule("mcp__*"));
        assert!(Pi.accepts("anthropic/claude-x", "xhigh") && !Pi.accepts("--api-key", "") && !Pi.accepts("a b", ""));
    }
}
