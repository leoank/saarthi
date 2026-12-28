//! Codex (`codex app-server`, 0.180), of which [[EXP-20261227-47majk]] has what each part here rests on, and ADR-0116 why it is
//! this and not the Agent Client Protocol.
//!
//! It asks by its own rules, and is told to ask about everything: the directory is said to be untrusted and the policy is
//! `untrusted`, under which no command is safe enough to go unasked. What else would go unasked is off. Its own sandbox is off too,
//! as it cannot start inside ours, and so it is run in ours alone.

use std::path::{Path, PathBuf};

use serde_json::{Value, json};

use crate::{Caps, Driver, Harness, Invocation, Launch, Needs, Observer, Origin, Records, Terminal, fact};

mod records;
mod stream;

pub struct Codex;

/// `manual` asks before every command and every change. There is none between the two: a change may go by a link to where the
/// person's own git runs what it finds, and only the disk says where a path leads.
pub const MODES: [&str; 2] = ["manual", "bypassPermissions"];
/// The same as a session that runs calls them.
const RUNS_IN: [&str; 2] = ["default", MODES[1]];
/// By which rules Codex asks in each.
const POLICIES: [&str; 2] = ["untrusted", "never"];
pub const EFFORTS: [&str; 6] = ["low", "medium", "high", "xhigh", "max", "ultra"];

/// The version that all of this was tried with, and the first that is started. Of another one it is not known.
pub const TRIED: &str = "0.180.0";
pub const SINCE: (u32, u32) = (0, 180);

const CONFIG: &str = "CODEX_HOME";

/// What of it is of no use here, or does something that nobody is asked about: input to a program that was allowed goes by a
/// terminal, and a picture may be any file.
const OFF: [&str; 11] = [
    "unified_exec_tty",
    "view_image",
    "apps",
    "plugins",
    "browser_use",
    "computer_use",
    "image_generation",
    "memories",
    "tool_suggest",
    "goals",
    "hooks",
];

impl Harness for Codex {
    fn id(&self) -> &'static str {
        "codex"
    }

    fn caps(&self, origin: Origin) -> Caps {
        if origin != Origin::Spawned {
            return Caps { resume: true, fork: true, ..Default::default() };
        }
        Caps {
            interrupt: true,
            steer: true,
            gate: true,
            models: true,
            modes: RUNS_IN.map(String::from).into(),
            efforts: EFFORTS.map(String::from).into(),
            resume: true,
            fork: true,
            ..Default::default()
        }
    }

    fn starts_in(&self) -> &'static [&'static str] {
        &MODES
    }

    fn start_of<'a>(&self, mode: &'a str) -> &'a str {
        if mode == RUNS_IN[0] { MODES[0] } else { mode }
    }

    fn usual_mode(&self) -> &'static str {
        RUNS_IN[0]
    }

    /// Until the hub has accounts of its provider (ADR-0108).
    fn takes(&self, _: &str, _: &str) -> bool {
        false
    }

    fn only_boxed(&self) -> bool {
        true
    }

    /// A rule or a server that a session writes beside them would count from the next start on.
    fn lasting(&self) -> Option<&'static [&'static str]> {
        Some(&["sessions"])
    }

    fn login(&self) -> Option<&'static str> {
        Some("auth.json")
    }

    /// In a directory that is not trusted Codex reads none of its own.
    fn project_file(&self) -> Option<&'static str> {
        Some("AGENTS.md")
    }

    fn shown(&self, tool: &str, input: &Value) -> fact::Tool {
        records::shown(tool, input)
    }

    fn asks(&self, tool: &str, input: &Value) -> fact::Call {
        records::asks(tool, input)
    }

    /// It has rules for commands, which are files, and none for tools.
    fn is_rule(&self, _: &str) -> bool {
        false
    }

    fn accepts(&self, model: &str, effort: &str) -> bool {
        let model = !model.starts_with('-') && model.chars().all(|c| c.is_ascii_graphic());
        model && (effort.is_empty() || EFFORTS.contains(&effort))
    }

    fn probe_model(&self) -> Option<&'static str> {
        None
    }

    fn invocation(&self, l: &Launch) -> Invocation {
        // A string of JSON is one of TOML.
        let text = |s: &str| Value::from(s).to_string();
        let mut say = vec![
            // Said, and not left out: with nothing said it takes a directory for trusted by itself, when its sandbox is off.
            format!("projects={{{}={{trust_level=\"untrusted\"}}}}", text(l.cwd)),
            // The person's own `projects` are there beside ours. With no top of a project looked for, this directory's name is the
            // first and only one that is looked up, and the `.codex` of one above it, which the box may not let it read, is not opened.
            "project_root_markers=[]".into(),
            "cli_auth_credentials_store=\"ephemeral\"".into(),
            "web_search=\"disabled\"".into(),
            "check_for_update_on_startup=false".into(),
            "analytics.enabled=false".into(),
        ];
        say.extend(OFF.map(|f| format!("features.{f}=false")));
        let args = say.into_iter().flat_map(|s| ["-c".into(), s]);
        let header = json!({"timestamp": l.now, "type": "session_meta", "payload": {
            "id": l.id, "timestamp": l.now, "cwd": l.cwd, "originator": "saarthi", "cli_version": TRIED, "source": "vscode"}});
        Invocation {
            args: std::iter::once("app-server".into()).chain(args).collect(),
            begins: Some((l.records.into(), format!("{header}\n"))),
            ..Default::default()
        }
    }

    fn stop_task_prompt(&self, _: &str) -> Option<String> {
        None
    }

    fn api_env(&self, _: &Path) -> Vec<(String, String)> {
        Vec::new()
    }

    fn proxied(&self, env: &dyn Fn(&str) -> Option<String>) -> Vec<&'static str> {
        crate::claude::Claude.proxied(env)
    }

    fn config_env(&self, config: &Path) -> (String, String) {
        (CONFIG.into(), config.to_string_lossy().into_owned())
    }

    fn owns(&self, variable: &str) -> bool {
        variable == CONFIG || matches!(variable, "HOME" | "USER" | "LOGNAME") || variable.starts_with("XDG_")
    }

    fn marks_child(&self, variable: &str) -> bool {
        variable.starts_with("CODEX_") && variable != CONFIG
    }

    fn programs(&self) -> &'static [&'static str] {
        &["codex"]
    }

    fn needs(&self, state: &Path) -> Needs {
        Needs { env: vec![self.config_env(&state.join(self.folder()))], denied: Vec::new() }
    }

    fn secrets(&self, _: &Path, config: &Path) -> Vec<PathBuf> {
        vec![config.join("auth.json")]
    }

    fn driver(&self, launch: &Launch) -> Box<dyn Driver> {
        Box::new(stream::Server::new(launch))
    }

    fn records(&self) -> Option<&dyn Records> {
        Some(self)
    }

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
    fn it_is_told_that_the_directory_is_not_trusted_and_to_keep_no_login() {
        let l = Launch {
            id: "u-1",
            cwd: r#"/w/a "b""#,
            now: "t",
            records: "/c/sessions/x/u-1.jsonl",
            ..Default::default()
        };
        let i = Codex.invocation(&l);
        assert_eq!(i.args[0], "app-server");
        let said: Vec<_> = i.args.iter().filter(|a| *a != "-c").collect();
        assert_eq!(said[1], r#"projects={"/w/a \"b\""={trust_level="untrusted"}}"#);
        assert!(said.iter().any(|a| *a == "cli_auth_credentials_store=\"ephemeral\""));
        assert!(said.iter().any(|a| *a == "project_root_markers=[]"));
        assert!(said.iter().any(|a| *a == "features.unified_exec_tty=false"));
        let (file, header) = i.begins.unwrap();
        assert_eq!(file, Path::new("/c/sessions/x/u-1.jsonl"));
        assert_eq!(serde_json::from_str::<Value>(&header).unwrap()["payload"]["id"], "u-1");
        assert!(!Codex.is_rule("shell") && Codex.accepts("gpt-x", "ultra") && !Codex.accepts("--x", ""));
    }
}
