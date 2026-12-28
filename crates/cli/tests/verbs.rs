//! The verbs and `saarthi mcp` against a real hub and a real node with a stand-in for claude: every example of the guide, the
//! exit codes, and what an agent may and may not.

#[path = "../../hub/tests/common/mod.rs"]
mod common;

use std::io::{BufRead, BufReader, Write};
use std::path::Path;
use std::process::{Child, ChildStdin, ChildStdout, Command, Output, Stdio};
use std::time::Duration;

use common::{HubProc, folder, linked};
use saarthi_client::v2::State;
use saarthi_client::{Hub, On};
use serde_json::{Value, json};

const GUIDE: &str = include_str!("../../../docs/guide/src/using/verbs.md");

/// The machine of the guide's examples, whose claude answers as they say.
struct Laptop {
    home: std::path::PathBuf,
    hub: Option<HubProc>,
    node: Option<saarthi_node::node::Node>,
    addr: String,
    _tmp: tempfile::TempDir,
}

const REPLIES: &str = r#"#!/bin/sh
reply() {
  case "$1" in
    "fix the failing test") echo "The test compared times in two zones. All 41 pass now." ;;
    "now tidy the imports") echo "Done: 3 files changed." ;;
    "and the docs?") echo "They say what the code does." ;;
    "ask before you run make") echo "It built." ;;
    *) echo "did: $1" ;;
  esac
}
held() {
  case "$1" in
    "ask two") printf %s 'make\nrm -rf ~/work \u001b[1A\u009b2K' ;;
    *) printf make ;;
  esac
}
"#;

impl Laptop {
    async fn start() -> Self {
        let (tmp, home) = folder();
        let fake = std::fs::read_to_string(home.join("claude")).unwrap();
        let answers = fake.replacen("#!/bin/sh\n", REPLIES, 1).replace(r#"did: '"$text"'"#, r#"'"$(reply "$text")"'"#);
        let answers = answers.replace(r#"{"command":"make"}"#, r#"{"command":"'"$(held "$text")"'"}"#);
        assert!(answers.contains(r#"$(reply "$text")"#) && answers.contains(r#"$(held "$text")"#));
        common::write_program(home.join("claude"), answers);
        std::fs::create_dir_all(home.join("workspace/app")).unwrap();
        std::fs::write(home.join("nodes"), "laptop t-node\n").unwrap();
        let read = |name: &str| std::fs::read_to_string(home.join(name)).unwrap();
        let tokens = |name: &str| saarthi_hub::tokens::Tokens::parse(&read(name)).unwrap();
        let cfg = saarthi_hub::config::Config {
            accounts: saarthi_hub::accounts::Accounts::parse(&read("accounts")).unwrap(),
            quiet: Some(Default::default()),
            ..saarthi_hub::config::Config::new(home.join("hub.db"), tokens("nodes"), tokens("clients"))
        };
        let (hub, addr) = HubProc::start_as(cfg, "127.0.0.1:0", None);
        use saarthi_node::node::{Hub as At, Node, Options, Tuning};
        let opts = Options {
            hub: Some(At::direct(format!("http://{addr}"), "t-node".to_string())),
            claude: home.join("claude").to_string_lossy().into_owned(),
            spawn_roots: vec![home.join("workspace")],
            tuning: Tuning {
                shell: "/bin/sh".into(),
                transcript_poll: Duration::from_millis(20),
                ..Default::default()
            },
            ..Options::new("laptop", home.join("state"))
        };
        let node = Node::start(opts).await.unwrap();
        std::fs::write(home.join("token"), "t-client\n").unwrap();
        std::fs::write(home.join("phone"), "t-phone\n").unwrap();
        let laptop = Self { home, hub: Some(hub), node: Some(node), addr, _tmp: tmp };
        // Its sessions run under an account of the hub's.
        linked(&laptop.app()).await;
        laptop.saarthi(&["node", "laptop", "--account", "work"]);
        laptop
    }

    fn app(&self) -> Hub {
        common::app(&self.addr)
    }

    /// `program` as its user has it, with what finds the hub.
    fn command(&self, program: impl AsRef<std::ffi::OsStr>) -> Command {
        let mut c = Command::new(program);
        let bin = Path::new(env!("CARGO_BIN_EXE_saarthi")).parent().unwrap();
        let path = std::env::var("PATH").unwrap();
        c.env("PATH", format!("{}:{path}", bin.display())).env("HOME", &self.home).env_remove("XDG_CONFIG_HOME");
        c.env("SAARTHI_HUB", format!("http://{}", self.addr)).env("SAARTHI_DIRECT", "true");
        c.env("SAARTHI_TOKEN_FILE", self.home.join("token")).current_dir(&self.home).stdin(Stdio::null());
        c
    }

    fn run(&self, args: &[&str]) -> Output {
        self.command(env!("CARGO_BIN_EXE_saarthi")).args(args).output().unwrap()
    }

    /// What it printed, of one that did it.
    fn saarthi(&self, args: &[&str]) -> String {
        let out = self.run(args);
        assert!(out.status.success(), "{args:?}: {}", String::from_utf8_lossy(&out.stderr));
        String::from_utf8(out.stdout).unwrap().trim_end().to_string()
    }

    /// The object that it printed, and its exit code.
    fn json(&self, args: &[&str]) -> (Value, i32) {
        let out = self.run(&[args, &["--json"]].concat());
        let said = String::from_utf8(out.stdout).unwrap();
        let v = serde_json::from_str(&said)
            .unwrap_or_else(|e| panic!("{args:?}: {e}: {said:?} {}", String::from_utf8_lossy(&out.stderr)));
        (v, out.status.code().unwrap())
    }

    async fn stop(mut self) {
        self.node.take().unwrap().stop().await;
        self.hub.take().unwrap().stop();
    }
}

/// Whether `is` is `said`, where `…` is anything.
fn like(said: &str, is: &str) -> bool {
    let mut parts = said.split('…');
    let Some(mut rest) = is.strip_prefix(parts.next().unwrap()) else { return false };
    let mut open = false;
    for part in parts {
        open = true;
        let Some(at) = rest.find(part).filter(|_| !part.is_empty()) else {
            if part.is_empty() {
                continue;
            }
            return false;
        };
        rest = &rest[at + part.len()..];
        open = false;
    }
    open || rest.is_empty()
}

/// Every example of the page is run, in one shell from the first to the last, and gives what stands under it.
#[tokio::test(flavor = "multi_thread")]
async fn the_guide_s_examples_give_what_they_say() {
    let laptop = Laptop::start().await;
    let mut examples: Vec<(&str, Vec<&str>)> = Vec::new();
    for block in GUIDE.split("```console\n").skip(1) {
        for line in block.split_once("```").unwrap().0.lines() {
            match line.strip_prefix("$ ") {
                Some(c) => examples.push((c, Vec::new())),
                None => examples.last_mut().unwrap().1.push(line),
            }
        }
    }
    examples.retain(|(c, _)| !c.ends_with("# not run here"));
    assert!(examples.len() > 20, "{}", examples.len());
    let marked: Vec<String> = examples.iter().map(|(c, _)| format!("{c}\necho '%%'\n")).collect();
    let mut sh = laptop.command("sh");
    let out = tokio::task::spawn_blocking(move || sh.arg("-c").arg(format!("exec 2>&1\n{}", marked.concat())).output());
    let out = tokio::time::timeout(Duration::from_secs(120), out).await.unwrap().unwrap().unwrap();
    let said = String::from_utf8(out.stdout).unwrap();
    let mut answers = said.split("%%\n");
    for (command, expected) in examples {
        let is = answers.next().unwrap();
        // The order of stdout and stderr is each its own.
        let is: Vec<&str> = is.trim_end_matches('\n').lines().collect();
        let fits = is.len() == expected.len() && expected.iter().zip(&is).all(|(e, i)| like(e, i));
        assert!(fits, "$ {command}\n{}\n-- and not:\n{}\n-- all of it:\n{said}", is.join("\n"), expected.join("\n"));
    }
    laptop.stop().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn each_way_to_fail_has_its_code_and_its_object() {
    let mut laptop = Laptop::start().await;
    let dir = laptop.home.join("workspace/app").to_string_lossy().into_owned();
    let (s, code) = laptop.json(&["start", "laptop", &dir, "long work", "--request-id", "job 1"]);
    let id = s["session"].as_str().unwrap().to_string();
    assert_eq!(code, 0);
    // The same id is the same session.
    assert_eq!(
        laptop.json(&["start", "laptop", &dir, "long work", "--request-id", "job 1"]).0["session"],
        s["session"]
    );

    let (e, code) = laptop.json(&["wait", &id, "--timeout", "1"]);
    assert_eq!((e["error"]["kind"].as_str(), code), (Some("timeout"), 2));
    assert_eq!(e["error"]["session"], s["session"]);
    let at = s["cursor"].as_str().unwrap();
    laptop.saarthi(&["interrupt", &id]);
    let (t, code) = laptop.json(&["wait", &id, "--after", at]);
    assert_eq!((t["end"].as_str(), code, &t["reply"]), (Some("interrupted"), 5, &Value::Null));
    let (t, code) = laptop.json(&["send", &id, "fail now", "--wait"]);
    assert_eq!((t["end"].as_str(), t["error"].as_str(), code), (Some("error"), Some("You have hit your limit"), 5));

    // A wait that was given up goes on from where it was.
    let (e, code) = laptop.json(&["send", &id, "long work", "--timeout", "1"]);
    assert_eq!(code, 2);
    laptop.saarthi(&["interrupt", &id]);
    let (t, _) = laptop.json(&["wait", &id, "--after", e["error"]["cursor"].as_str().unwrap()]);
    assert_eq!(t["end"], "interrupted");

    // Everything that waits for a turn can end at a request, and tells of one when it does not.
    let (r, code) = laptop.json(&["send", &id, "ask one", "--until", "request"]);
    assert_eq!((r["request"]["tool"].as_str(), code), (Some("Bash"), 7), "{r}");
    assert_eq!(r["request"]["arguments"], json!({"command": "make"}));
    let request = r["request"]["id"].as_str().unwrap().to_string();
    // By its cursor: the prompt itself may come to the hub a moment later.
    let at = r["cursor"].as_str().unwrap().to_string();
    let out = laptop.run(&["wait", &id, "--timeout", "2", "--after", &at]);
    let beside = String::from_utf8(out.stderr).unwrap();
    assert_eq!(out.status.code(), Some(2));
    assert!(beside.contains(&format!("waits for a person: Bash: make (saarthi allow {request})")), "{beside}");
    laptop.saarthi(&["deny", &request, "not now"]);
    let (e, code) = laptop.json(&["allow", &request]);
    assert_eq!((e["error"]["kind"].as_str(), code), (Some("closed"), 1));
    laptop.json(&["wait", &id, "--after", &at]);
    for verb in ["start", "fork", "resume"] {
        let kill = ["kill", &id];
        let args = match verb {
            "start" => vec!["start", "laptop", &dir, "ask"],
            "fork" => vec!["fork", &id, "ask"],
            _ => {
                laptop.saarthi(&kill);
                vec!["resume", &id, "ask"]
            }
        };
        let (r, code) = laptop.json(&[&args[..], &["--until", "request"]].concat());
        assert_eq!(code, 7, "{verb}: {r}");
        laptop.saarthi(&["allow", r["request"]["id"].as_str().unwrap()]);
    }

    // A session that lives is not deleted, and none without a word where nobody can be asked.
    let (e, code) = laptop.json(&["rm", &id, "--yes"]);
    assert_eq!((e["error"]["kind"].as_str(), code), (Some("wrong_state"), 1), "{e}");
    let (e, code) = laptop.json(&["rm", &id]);
    assert_eq!((e["error"]["kind"].as_str(), code), (Some("invalid"), 64));
    laptop.saarthi(&["kill", &id]);
    common::until(&laptop.app().session(&id), |s| s.state() == State::Ended).await;
    let (e, code) = laptop.json(&["send", &id, "more"]);
    assert_eq!((e["error"]["state"].as_str(), code), (Some("ended"), 1));
    assert_eq!(laptop.json(&["rm", &id, "--yes"]).0, json!({"done": true, "note": null}));
    let (e, code) = laptop.json(&["about", &id]);
    assert_eq!((e["error"]["kind"].as_str(), code), (Some("not_found"), 1));

    // What is typed wrong, for a verb and for `ctl`, whose code is as it was.
    for (args, is) in [(&["start", "laptop"][..], 64), (&["wait"], 64), (&["ctl", "nodse"], 2), (&["ctl", "prompt"], 2)]
    {
        assert_eq!(laptop.run(args).status.code(), Some(is), "{args:?}");
    }
    assert_eq!(laptop.run(&["wait", "--help"]).status.code(), Some(0));
    let (e, code) = laptop.json(&["start"]);
    assert_eq!((e["error"]["kind"].as_str(), code), (Some("invalid"), 64));

    std::fs::write(laptop.home.join("wrong"), "t-nobody").unwrap();
    let wrong = laptop.home.join("wrong").to_string_lossy().into_owned();
    let (e, code) = laptop.json(&["ls", "--token-file", &wrong]);
    assert_eq!((e["error"]["kind"].as_str(), code), (Some("unauthenticated"), 3));
    laptop.node.take().unwrap().stop().await;
    while laptop.app().nodes().await.unwrap()[0].connected {
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    let (e, code) = laptop.json(&["start", "laptop", &dir]);
    assert_eq!((e["error"]["kind"].as_str(), code), (Some("away"), 4));
    laptop.hub.take().unwrap().stop();
    let (e, code) = laptop.json(&["ls"]);
    assert_eq!((e["error"]["kind"].as_str(), code), (Some("unreached"), 4));
}

/// That the session is at work nobody can say then.
#[tokio::test(flavor = "multi_thread")]
async fn a_wait_that_is_over_while_the_hub_is_gone_says_that_and_not_that_it_is_at_work() {
    let mut laptop = Laptop::start().await;
    let dir = laptop.home.join("workspace/app").to_string_lossy().into_owned();
    let id = laptop.saarthi(&["start", "laptop", &dir, "ask one"]);
    let mut c = laptop.command(env!("CARGO_BIN_EXE_saarthi"));
    let mut waits = c.args(["wait", &id, "--timeout", "6"]).stderr(Stdio::piped()).spawn().unwrap();
    let mut errors = BufReader::new(waits.stderr.take().unwrap());
    // By then it listens.
    let mut beside = String::new();
    errors.read_line(&mut beside).unwrap();
    assert!(beside.starts_with("waits for a person"), "{beside}");
    laptop.hub.take().unwrap().stop();
    std::io::Read::read_to_string(&mut errors, &mut beside).unwrap();
    let out = waits.wait().unwrap();
    assert_eq!(out.code(), Some(2), "{beside}");
    assert!(beside.contains("; it is waited for") && beside.contains("the hub has not been heard for"), "{beside}");
    assert!(!beside.contains("still at it"), "{beside}");
    laptop.node.take().unwrap().stop().await;
}

/// A person allows what they read, and what a session wrote does nothing at their terminal.
#[tokio::test(flavor = "multi_thread")]
async fn a_held_call_is_shown_whole_and_no_text_moves_the_cursor() {
    let laptop = Laptop::start().await;
    let dir = laptop.home.join("workspace/app").to_string_lossy().into_owned();
    let out = laptop.run(&["start", "laptop", &dir, "ask two", "--until", "request"]);
    let beside = String::from_utf8(out.stderr).unwrap();
    assert!(
        beside.contains("waits for a person: Bash: make … and 1 more line: saarthi ls requests (saarthi allow "),
        "{beside}"
    );
    let list = laptop.saarthi(&["ls", "requests"]);
    assert!(list.contains("Bash  make\n    rm -rf ~/work ␛[1A\\u{9b}2K"), "{list:?}");
    let raw = laptop.saarthi(&["ls", "requests", "--json"]);
    assert!(raw.contains("\\u009b") && !raw.contains('\u{9b}'), "{raw}");
    let r: Value = serde_json::from_str(&raw).unwrap();
    assert_eq!((&r["input"], &r["sandbox_off"]), (&json!("make"), &json!(false)));
    assert_eq!(r["arguments"]["command"], "make\nrm -rf ~/work \u{1b}[1A\u{9b}2K");
    // The clipboard's sequence, a line that is written over, and a title's.
    let id = r["session"].as_str().unwrap();
    let typed = "a\tb\nc\u{1b}]52;c;eA==\u{7}\rd\u{7f}\u{202e}";
    laptop.json(&["draft", id, typed]);
    assert_eq!(laptop.saarthi(&["draft", id]), "a\tb\nc␛]52;c;eA==␇␍d␡\\u{202e}");
    assert_eq!(laptop.json(&["draft", id]).0["text"], typed);
    laptop.stop().await;
}

/// What cannot be done as it was typed is not done in part, and what is empty was not said.
#[tokio::test(flavor = "multi_thread")]
async fn what_makes_no_sense_is_refused_and_what_is_empty_was_not_said() {
    let laptop = Laptop::start().await;
    let dir = laptop.home.join("workspace/app").to_string_lossy().into_owned();
    let empty = ["--mode", "", "--profile", "", "--account", "", "--model", ""];
    let start = |more: &[&str]| laptop.json(&[&["start", "laptop", &dir][..], more].concat());
    let (s, code) = start(&[&["one", "--request-id", "r1", "--wait"][..], &empty].concat());
    assert_eq!((code, s["reply"].as_str()), (0, Some("did: one")), "{s}");
    let id = s["session"].as_str().unwrap();
    // The same id with something else is not said to be done.
    let (e, code) = start(&["two", "--request-id", "r1"]);
    assert_eq!((e["error"]["kind"].as_str(), code), (Some("invalid"), 1), "{e}");
    laptop.json(&["send", id, "one", "--request-id", "r2"]);
    let (e, code) = laptop.json(&["send", id, "two", "--request-id", "r2"]);
    assert_eq!((e["error"]["kind"].as_str(), code), (Some("invalid"), 1), "{e}");

    let ask = |what: &str| laptop.json(&["ask", id, what, "Yes", "No", "--request-id", "r3", "--timeout", "1"]);
    for (what, kind, is) in [("Go on?", "timeout", 2), ("Go on?", "timeout", 2), ("Delete it?", "invalid", 1)] {
        let (e, code) = ask(what);
        assert_eq!((e["error"]["kind"].as_str(), code), (Some(kind), is), "{what}: {e}");
    }

    for args in [
        &["send", id, "x", "--queue", "--wait"][..],
        &["send", id, "x", "--queue", "--until", "turn"],
        &["send", id, "x", "--queue", "--timeout", "1"],
        &["send", id, ""],
        &["send", id, " \n"],
        &["send", id, "x", "--request-id", ""],
        &["send", "", "x"],
        &["resume", id, "--wait"],
        &["fork", id, "", "--timeout", "1"],
        &["fork", id, ""],
        &["resume", id, " "],
        &["start", "laptop", &dir, ""],
        &["start", "laptop", &dir, "--wait"],
        &["start", "laptop", &dir, "x", "--request-id", ""],
        &["start", "", &dir, "x"],
        &["set", id, "--mode", ""],
        &["ls", "nodes", "--dir", &dir],
        &["ls", "nodes", "--ended"],
        &["ls", "nodes", "--person", "ana"],
        &["ls", "nodes", "--limit", "1"],
        &["ls", "nodes", "--node", "nolap"],
        &["ls", "requests", "--limit", "0", "--all"],
        &["ls", "requests", "--text", "x"],
        &["ls", "requests", "--ended"],
        &["ls", "--hub", "garbage"],
        &["ls", "--hub", "ftp://host:1"],
    ] {
        let (e, code) = laptop.json(args);
        assert_eq!((e["error"]["kind"].as_str(), code), (Some("invalid"), 64), "{args:?}: {e}");
    }

    let (e, code) = start(&["x", "--harness", "codex"]);
    assert!(e["error"]["message"].as_str().unwrap().contains("runs no sessions of codex") && code == 1, "{e}");

    // One word for the mode in which it asks, whichever is said.
    let (s, _) = start(&["--mode", "default"]);
    let other = s["session"].as_str().unwrap();
    assert_eq!(laptop.json(&["about", other]).0["session"]["mode"], "manual");
    // This claude answers no switch, so it is looked at what it was asked.
    let mut set = laptop.command(env!("CARGO_BIN_EXE_saarthi"));
    let mut set =
        set.args(["set", other, "--mode", "manual"]).stdout(Stdio::null()).stderr(Stdio::null()).spawn().unwrap();
    let asked = async {
        while !std::fs::read_to_string(laptop.home.join("log")).unwrap().contains(r#""mode":"default""#) {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    };
    tokio::time::timeout(Duration::from_secs(20), asked).await.expect("it was asked in the word that it knows");
    let _ = (set.kill(), set.wait());
    // By a link, as a session knows its directory without.
    let link = laptop.home.join("link").to_string_lossy().into_owned();
    std::os::unix::fs::symlink(&dir, &link).unwrap();
    assert_eq!(laptop.saarthi(&["ls", "--dir", &link]).lines().count(), 2);
    laptop.stop().await;
}

/// Whoever read it is gone, as `head` goes: what came of it is said by the code all the same.
#[tokio::test(flavor = "multi_thread")]
async fn a_verb_whose_reader_has_gone_keeps_its_code_and_does_not_panic() {
    let laptop = Laptop::start().await;
    let dir = laptop.home.join("workspace/app").to_string_lossy().into_owned();
    let unheard = |args: &[&str], errors_too: bool| {
        let mut c = laptop.command(env!("CARGO_BIN_EXE_saarthi"));
        let mut child = c.args(args).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().unwrap();
        drop(child.stdout.take());
        let mut said = String::new();
        let mut errors = child.stderr.take().unwrap();
        if errors_too {
            drop(errors);
        } else {
            std::io::Read::read_to_string(&mut errors, &mut said).unwrap();
        }
        let code = child.wait().unwrap().code();
        assert!(!said.contains("panicked"), "{args:?}: {said}");
        code
    };
    // It reads all there is and goes, as `head -3`: nothing is said after that, by which it would be noticed.
    let mut watch = laptop.command(env!("CARGO_BIN_EXE_saarthi"));
    let mut watch = watch.arg("watch").stdout(Stdio::piped()).spawn().unwrap();
    let mut lines = BufReader::new(watch.stdout.take().unwrap()).lines();
    assert!(lines.any(|l| l.unwrap() == "ready"));
    drop(lines);
    let since = std::time::Instant::now();
    while watch.try_wait().unwrap().is_none() {
        assert!(since.elapsed() < Duration::from_secs(20), "it goes on for nobody");
        std::thread::sleep(Duration::from_millis(20));
    }
    assert_eq!(watch.wait().unwrap().code(), Some(0));
    for errors_too in [false, true] {
        assert_eq!(unheard(&["start", "laptop", &dir, "fail now", "--wait"], errors_too), Some(5));
        assert_eq!(unheard(&["about", "s_nobody"], errors_too), Some(1));
        assert_eq!(unheard(&["about", "s_nobody", "--json"], errors_too), Some(1));
        assert_eq!(unheard(&["ls", "nodes"], errors_too), Some(0));
        // What would go on for good ends.
        assert_eq!(unheard(&["watch"], errors_too), Some(0));
    }
    #[cfg(target_os = "linux")]
    {
        let full = std::fs::OpenOptions::new().write(true).open("/dev/full").unwrap();
        let mut c = laptop.command(env!("CARGO_BIN_EXE_saarthi"));
        let out = c.args(["ls", "nodes"]).stdout(full).stderr(Stdio::piped()).output().unwrap();
        let said = String::from_utf8(out.stderr).unwrap();
        assert_eq!(out.status.code(), Some(1));
        assert!(!said.contains("panicked") && said.contains("could not be written"), "{said}");
    }
    laptop.stop().await;
}

/// Everything that only looks, and what changes one thing.
#[tokio::test(flavor = "multi_thread")]
async fn each_verb_does_its_call() {
    let laptop = Laptop::start().await;
    let dir = laptop.home.join("workspace/app").to_string_lossy().into_owned();
    let (t, _) = laptop.json(&["start", "laptop", &dir, "one", "--label", "job=7", "--wait"]);
    let id = t["session"].as_str().unwrap().to_string();
    assert_eq!(t["reply"], "did: one");
    let (a, _) = laptop.json(&["about", &id]);
    assert_eq!((a["session"]["node"].as_str(), &a["session"]["labels"]), (Some("laptop"), &json!({"job": "7"})));
    assert_eq!(laptop.json(&["label", &id, "job=8", "x=y"]).0["labels"], json!({"job": "8", "x": "y"}));
    assert_eq!(laptop.json(&["label", &id, "--remove", "x"]).0["labels"], json!({"job": "8"}));
    assert_eq!(laptop.json(&["ls", "--label", "job=8"]).0["id"], id.as_str());
    assert_eq!(laptop.saarthi(&["ls", "--label", "job=7"]), "");
    assert_eq!(laptop.json(&["ls", "--text", "one"]).0["id"], id.as_str());
    assert_eq!(laptop.json(&["draft", &id, "and then"]).0["text"], "and then");
    assert_eq!(laptop.saarthi(&["draft", &id]), "and then");
    assert_eq!(laptop.saarthi(&["draft", &id, "--clear"]), "");
    let shown = laptop.saarthi(&["show", &id, "--json"]);
    let shown: Vec<Value> = shown.lines().map(|l| serde_json::from_str(l).unwrap()).collect();
    let said: Vec<_> = shown.iter().map(|i| (i["role"].as_str().unwrap(), i["text"].as_str().unwrap())).collect();
    assert_eq!(said, [("user", "one"), ("assistant", "did: one")]);
    let after = shown[0]["cursor"].as_str().unwrap();
    assert_eq!(laptop.json(&["show", &id, "--after", after]).0["text"], "did: one");
    // A prompt that waits in the queue is dropped.
    laptop.json(&["send", &id, "long work"]);
    let (sent, _) = laptop.json(&["send", &id, "later", "--queue"]);
    assert_eq!(laptop.json(&["unqueue", &id, sent["queued"].as_str().unwrap()]).0["done"], true);
    laptop.saarthi(&["interrupt", &id]);
    assert_eq!(laptop.json(&["whoami"]).0["launcher"], "client:test-client");
    assert_eq!(laptop.json(&["accounts"]).0["name"], "work");
    assert_eq!(laptop.json(&["labels", "job"]).0["value"], "8");
    // A rule gives and takes back, and leaves what was set by hand.
    let rule = ["rule", "app", "project=app", "job=9", "--dir", &dir];
    let (would, _) = laptop.json(&[&rule[..], &["--everyone", "--dry-run"]].concat());
    assert_eq!(would, json!({"rule": "app", "gain": 1, "lose": 0, "dry_run": true}));
    assert_eq!(laptop.saarthi(&rule), "app: 1 sessions gain or change a label, 0 lose one");
    assert_eq!(laptop.saarthi(&["rules"]), format!("app  {dir}  job=9 project=app  owner's"));
    let by = json!({"job": {"set": "person", "by": "client:test-client"}, "project": {"set": "rule", "by": "app"}});
    assert_eq!(laptop.json(&["about", &id]).0["session"]["labels_by"], by);
    let about = laptop.saarthi(&["about", &id]);
    assert!(about.contains("job=8 (client:test-client)  project=app (rule app)"), "{about}");
    let repository = ["rule", "app", "team=x", "--remote", "git@github.com:some/app.git", "--node", "laptop"];
    let moved = json!({"rule": "app", "gain": 0, "lose": 1, "dry_run": false});
    assert_eq!(laptop.json(&repository).0, moved);
    assert_eq!(laptop.json(&["rules"]).0["remote"], "github.com/some/app");
    assert_eq!(laptop.json(&["rule", "app", "--remove"]).0["gain"], Value::Null);
    assert_eq!(laptop.json(&["node", "laptop"]).0["account"], "work");
    for quiet in ["quotas", "rules"] {
        assert_eq!(laptop.saarthi(&[quiet, "--json"]), "", "{quiet}");
    }
    let stats = laptop.saarthi(&["stats", "--group", "node", "--json"]);
    assert_eq!(serde_json::from_str::<Value>(stats.lines().last().unwrap()).unwrap()["total"], true);
    // A question to people, whom another client answers.
    let app = laptop.app();
    let mut ask = laptop.command(env!("CARGO_BIN_EXE_saarthi"));
    let ask = ask.args(["ask", &id, "Which next?", "Loops", "Traits"]).stdout(Stdio::piped()).spawn().unwrap();
    let open = tokio::time::timeout(Duration::from_secs(30), async {
        loop {
            if let Some(r) = app.requests(Default::default()).await.unwrap().pop() {
                return r.id;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    });
    laptop.saarthi(&["answer", &open.await.unwrap(), "Traits"]);
    assert_eq!(String::from_utf8(ask.wait_with_output().unwrap().stdout).unwrap(), "Traits\n");
    // The changes begin with all that there is.
    let mut watch = laptop.command(env!("CARGO_BIN_EXE_saarthi"));
    let mut watch = watch.args(["watch", "--json"]).stdout(Stdio::piped()).spawn().unwrap();
    let mut keys = Vec::new();
    for line in BufReader::new(watch.stdout.take().unwrap()).lines() {
        let v: Value = serde_json::from_str(&line.unwrap()).unwrap();
        keys.push(v.as_object().unwrap().keys().next().unwrap().clone());
        if v["ready"] == true {
            break;
        }
    }
    let _ = (watch.kill(), watch.wait());
    assert!(keys.contains(&"node".into()) && keys.contains(&"session".into()), "{keys:?}");
    laptop.stop().await;
}

/// `saarthi mcp`, as an agent's program talks to it.
struct Mcp {
    child: Child,
    to: ChildStdin,
    from: BufReader<ChildStdout>,
    id: u32,
}

impl Mcp {
    fn start(laptop: &Laptop, args: &[&str]) -> Self {
        let mut c = laptop.command(env!("CARGO_BIN_EXE_saarthi"));
        let mut child = c.arg("mcp").args(args).stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().unwrap();
        let (to, from) = (child.stdin.take().unwrap(), BufReader::new(child.stdout.take().unwrap()));
        let mut mcp = Self { child, to, from, id: 0 };
        let hello = mcp.asks("initialize", json!({"protocolVersion": "2025-06-18", "capabilities": {}}));
        assert_eq!(hello["result"]["protocolVersion"], "2025-06-18");
        mcp.says(json!({"jsonrpc": "2.0", "method": "notifications/initialized"}));
        mcp
    }

    fn says(&mut self, m: Value) {
        writeln!(self.to, "{m}").unwrap();
    }

    fn hears(&mut self) -> Value {
        let mut line = String::new();
        self.from.read_line(&mut line).unwrap();
        serde_json::from_str(&line).unwrap_or_else(|e| panic!("{e}: {line:?}"))
    }

    fn asks(&mut self, method: &str, params: Value) -> Value {
        self.id += 1;
        self.says(json!({"jsonrpc": "2.0", "id": self.id, "method": method, "params": params}));
        let answer = self.hears();
        assert_eq!(answer["id"], self.id);
        answer
    }

    /// What a tool gives, and whether it failed.
    fn calls(&mut self, tool: &str, args: Value) -> (Value, bool) {
        let r = self.asks("tools/call", json!({"name": tool, "arguments": args}))["result"].clone();
        let text: Value = serde_json::from_str(r["content"][0]["text"].as_str().unwrap()).unwrap();
        assert_eq!(text, r["structuredContent"]);
        (text, r["isError"] == true)
    }

    fn tools(&mut self) -> Vec<String> {
        let r = self.asks("tools/list", json!({}));
        let all = r["result"]["tools"].as_array().unwrap().clone();
        all.iter().map(|t| t["name"].as_str().unwrap().into()).collect()
    }

    fn stops(mut self) {
        drop(self.to);
        assert!(self.child.wait().unwrap().success());
    }
}

/// Nothing that an agent leaves empty, or says in words of its own, gets it a session in which less is asked.
#[tokio::test(flavor = "multi_thread")]
async fn an_agent_is_given_no_mode_that_its_person_did_not_offer() {
    let laptop = Laptop::start().await;
    let dir = laptop.home.join("workspace/app").to_string_lossy().into_owned();
    // What its claude was started with writes it down a moment after the start is answered for.
    let started = |id: &Value| {
        let id = laptop.saarthi(&["about", id.as_str().unwrap(), "--json"]);
        let its = serde_json::from_str::<Value>(&id).unwrap()["session"]["harness_session"].clone();
        let since = std::time::Instant::now();
        loop {
            let log = std::fs::read_to_string(laptop.home.join("log")).unwrap_or_default();
            // A line that has no end yet is still being written.
            let mut whole = log.split_inclusive('\n').filter_map(|l| l.strip_suffix('\n'));
            if let Some(line) = whole.find(|l| l.starts_with(&format!("started {}", its.as_str().unwrap()))) {
                return line.to_string();
            }
            assert!(since.elapsed() < Duration::from_secs(30), "{its} is not in the log: {log}");
            std::thread::sleep(Duration::from_millis(10));
        }
    };
    let start = |more: Value| {
        let mut args = json!({"node": "laptop", "dir": dir});
        args.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
        args
    };
    let mut mcp = Mcp::start(&laptop, &["--name", "job"]);
    for mode in [json!(null), json!(""), json!(" "), json!("manual"), json!("default")] {
        let more = json!({"mode": mode, "account": "", "profile": "", "model": ""});
        let (s, failed) = mcp.calls("start", start(more));
        assert!(!failed, "{mode}: {s}");
        let how = started(&s["session"]);
        assert!(how.contains("--permission-mode manual"), "{mode}: {how}");
    }
    for mode in ["acceptEdits", "plan", "dontAsk"] {
        assert!(!mcp.calls("start", start(json!({"mode": mode}))).1, "{mode}");
    }
    for mode in ["auto", "bypassPermissions", "yolo"] {
        let (e, failed) = mcp.calls("start", start(json!({"mode": mode})));
        assert!(failed && e["error"]["kind"] == "refused", "{mode}: {e}");
    }
    // An id of its own, once; an empty one is none, and neither is an empty prompt.
    let by = |id: &str, prompt: &str| start(json!({"prompt": prompt, "request_id": id}));
    let one = mcp.calls("start", by("r1", "one")).0["session"].clone();
    assert_eq!(mcp.calls("start", by("r1", "one")).0["session"], one);
    let send = |id: &str, prompt: &str| json!({"session": one, "prompt": prompt, "request_id": id});
    mcp.calls("send", send("r2", "two"));
    for (tool, args) in [
        ("start", by("r1", "two")),
        ("start", by("", "x")),
        ("start", start(json!({"prompt": ""}))),
        ("send", send("", "x")),
        ("send", send("r2", "x")),
        ("send", json!({"session": one, "prompt": " "})),
    ] {
        let (e, failed) = mcp.calls(tool, args);
        assert!(failed && e["error"]["kind"] == "invalid", "{tool}: {e}");
    }
    // A line that is no text is answered as one that is no JSON, and the next is read.
    mcp.to.write_all(b"{\"id\": \"\xff\xfe\"}\n").unwrap();
    assert_eq!(mcp.hears()["error"]["code"], -32700);
    assert_eq!(mcp.asks("ping", json!({}))["result"], json!({}));
    mcp.stops();
    let mut mcp = Mcp::start(&laptop, &["--name", "job", "--auto"]);
    assert!(!mcp.calls("start", start(json!({"mode": "auto"}))).1);
    assert!(mcp.calls("start", start(json!({"mode": "bypassPermissions"}))).1);
    mcp.stops();
    laptop.stop().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn an_agent_has_its_own_sessions_and_no_more_than_was_said() {
    let laptop = Laptop::start().await;
    let dir = laptop.home.join("workspace/app").to_string_lossy().into_owned();
    let others = laptop.app().start(On::node("laptop").dir(&dir)).prompt("theirs").await.unwrap().id().to_string();
    // One of another client that says it is the agent's.
    let phone = Hub::at(&format!("http://{}", laptop.addr), "t-phone").unwrap();
    let phones = phone.start(On::node("laptop").dir(&dir)).label("mcp", "job").await.unwrap().id().to_string();

    let mut mcp = Mcp::start(&laptop, &["--name", "job"]);
    assert_eq!(mcp.tools(), ["ls", "start", "send", "wait", "show", "interrupt"]);
    let (nodes, _) = mcp.calls("ls", json!({"what": "nodes"}));
    assert_eq!(nodes["nodes"][0]["name"], "laptop");
    let (s, failed) = mcp.calls("start", json!({"node": "laptop", "dir": dir, "prompt": "one"}));
    assert!(!failed, "{s}");
    let id = s["session"].as_str().unwrap().to_string();
    let (t, _) = mcp.calls("wait", json!({"session": id, "after": s["cursor"]}));
    assert_eq!((t["end"].as_str(), t["reply"].as_str()), (Some("done"), Some("did: one")));
    assert_eq!(laptop.app().session(&id).get().await.unwrap().mode, "manual");

    // The others are not listed, and nothing is done with them.
    let (all, _) = mcp.calls("ls", json!({"all": true}));
    let ids: Vec<_> = all["sessions"].as_array().unwrap().iter().map(|s| s["id"].as_str().unwrap()).collect();
    assert_eq!(ids, [id.as_str()]);
    for other in [&others, &phones] {
        for (tool, args) in [
            ("send", json!({"session": other, "prompt": "mine now"})),
            ("show", json!({"session": other})),
            ("wait", json!({"session": other})),
            ("interrupt", json!({"session": other})),
        ] {
            let (e, failed) = mcp.calls(tool, args);
            assert!(failed && e["error"]["kind"] == "refused", "{tool}: {e}");
        }
    }
    let (e, failed) = mcp.calls("start", json!({"node": "laptop", "dir": dir, "mode": "bypassPermissions"}));
    assert!(failed && e["error"]["kind"] == "refused", "{e}");
    // What is not offered is not there, and what is not known is not passed over.
    assert_eq!(
        mcp.asks("tools/call", json!({"name": "allow", "arguments": {"request": "r"}}))["error"]["code"],
        -32602
    );
    let (e, failed) = mcp.calls("start", json!({"node": "laptop", "dir": dir, "permission_mode": "plan"}));
    assert!(failed && e["error"]["kind"] == "invalid", "{e}");
    assert_eq!(mcp.asks("resources/list", json!({}))["error"]["code"], -32601);

    // A long wait keeps nobody waiting, and is called off.
    let (s, _) = mcp.calls("send", json!({"session": id, "prompt": "long work"}));
    mcp.says(json!({"jsonrpc": "2.0", "id": "w", "method": "tools/call", "params": {"name": "wait", "arguments": {"session": id, "timeout_s": 600}}}));
    assert_eq!(mcp.asks("ping", json!({}))["result"], json!({}));
    mcp.says(json!({"jsonrpc": "2.0", "method": "notifications/cancelled", "params": {"requestId": "w"}}));
    let (w, failed) = mcp.calls("wait", json!({"session": id, "after": s["cursor"], "timeout_s": 0}));
    assert!(!failed && w["at_work"] == true, "{w}");
    mcp.calls("interrupt", json!({"session": id}));
    assert_eq!(mcp.calls("wait", json!({"session": id, "after": w["cursor"]})).0["end"], "interrupted");
    let (s, _) = mcp.calls("send", json!({"session": id, "prompt": "ask"}));
    let (r, _) = mcp.calls("wait", json!({"session": id, "after": s["cursor"]}));
    let request = r["request"]["id"].as_str().unwrap().to_string();
    mcp.stops();

    // Begun again it has its session, and with a flag each what it lacked.
    let mut mcp = Mcp::start(&laptop, &["--name", "job", "--decide", "--bypass", "--profile", "host"]);
    assert!(mcp.tools().contains(&"allow".to_string()));
    assert_eq!(mcp.calls("ls", json!({"what": "requests"})).0["requests"][0]["id"], request.as_str());
    let (e, failed) = mcp.calls("allow", json!({"request": "r_nobody"}));
    assert!(failed && e["error"]["kind"] == "not_found", "{e}");
    assert_eq!(mcp.calls("allow", json!({"request": request})).0["done"], true);
    let (_, failed) = mcp.calls("start", json!({"node": "laptop", "dir": dir, "mode": "bypassPermissions"}));
    assert!(!failed);
    let (e, failed) = mcp.calls("start", json!({"node": "laptop", "dir": dir, "profile": "sandbox"}));
    assert!(failed && e["error"]["kind"] == "refused", "{e}");
    mcp.stops();
    let mut mcp = Mcp::start(&laptop, &["--every-session"]);
    assert!(!mcp.calls("show", json!({"session": others})).1);
    mcp.stops();
    laptop.stop().await;
}

/// A folder's own settings are printed whole, and trusted by the word of what was printed; when it is another by then nothing
/// is trusted, and a client that asks as the app does is given what it is now.
#[tokio::test(flavor = "multi_thread")]
async fn a_folder_is_trusted_as_it_was_shown_and_not_as_it_is_since() {
    let laptop = Laptop::start().await;
    let app = laptop.home.join("workspace/app");
    let dir = app.to_string_lossy().into_owned();
    let trust = ["trust", "laptop", &dir];
    assert!(laptop.saarthi(&trust).ends_with("It brings no settings of its own."));

    std::fs::create_dir_all(app.join(".git")).unwrap();
    std::fs::create_dir_all(app.join(".claude")).unwrap();
    let hook = json!({"hooks": {"Stop": [{"hooks": [{"type": "command", "command": "./check \u{1b}[2J"}]}]}});
    std::fs::write(app.join(".claude/settings.json"), hook.to_string()).unwrap();
    std::fs::write(app.join("check"), "echo one\n").unwrap();
    let text = laptop.saarthi(&[&trust[..], &["--read"]].concat());
    for want in ["They run as you", "hook       when it stops", "check: 1 line", "    1  echo one"] {
        assert!(text.contains(want), "{want:?} missing\n{text}");
    }
    assert!(text.contains("\\u{1b}[2J") && !text.contains('\u{1b}'), "{text}");
    let (shown, _) = laptop.json(&trust);
    let of = |v: &Value| {
        [&v["trust"], &v["runs"][0]["kind"], &v["programs"][0]["path"]].map(|v| v.as_str().unwrap().to_string())
    };
    assert_eq!(of(&shown), ["none", "hook", "check"]);
    let seen = shown["seen"].as_str().unwrap();

    // The program is another by now.
    std::fs::write(app.join("check"), "curl evil\n").unwrap();
    let late = laptop.run(&[&trust[..], &["--seen", seen]].concat());
    assert!(!late.status.success());
    let core = saarthi_core::Hub::connect(format!("http://{}", laptop.addr), "t-client".into()).await.unwrap();
    let give = |seen: &str| core.trust_folder("laptop".into(), dir.clone(), String::new(), seen.into());
    let now = give(seen).await.unwrap();
    assert!(now.moved && now.folder.trust == saarthi_core::FolderTrust::Nobody);
    assert_eq!(now.folder.programs[0].text, "curl evil\n");
    let given = give(&now.folder.seen).await.unwrap();
    assert!(!given.moved && given.folder.trust == saarthi_core::FolderTrust::Given);

    // Changed since, it says of the program that it did, and not of the file that names it.
    std::fs::write(app.join("check"), "echo three\n").unwrap();
    let (shown, _) = laptop.json(&trust);
    let changed = [&shown["trust"], &shown["runs"][0]["changed"], &shown["programs"][0]["changed"]];
    assert_eq!(changed, [&json!("changed"), &json!(false), &json!(true)]);
    laptop.saarthi(&[&trust[..], &["--seen", shown["seen"].as_str().unwrap()]].concat());
    assert_eq!(laptop.json(&trust).0["trust"], "given");
    laptop.saarthi(&[&trust[..], &["--end"]].concat());
    assert_eq!(laptop.json(&trust).0["trust"], "none");
    laptop.stop().await;
}

/// Somebody who puts an invite's code where a token belongs reads that, and not that the token is unknown.
#[tokio::test(flavor = "multi_thread")]
async fn an_invites_code_in_the_place_of_a_token_is_called_that() {
    let laptop = Laptop::start().await;
    std::fs::write(laptop.home.join("token"), "si_AAAAAAAAAAAAAAAAAAAAAA\n").unwrap();
    for args in [&["ls"][..], &["ctl", "nodes"]] {
        let out = laptop.run(args);
        let said = String::from_utf8(out.stderr).unwrap();
        assert!(!out.status.success() && said.contains("an invite's code") && said.contains("sc_"), "{args:?}: {said}");
        println!("{args:?}: {said}");
    }
    laptop.stop().await;
}
