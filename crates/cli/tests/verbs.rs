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
"#;

impl Laptop {
    async fn start() -> Self {
        let (tmp, home) = folder();
        let fake = std::fs::read_to_string(home.join("claude")).unwrap();
        let answers = fake.replacen("#!/bin/sh\n", REPLIES, 1).replace(r#"did: '"$text"'"#, r#"'"$(reply "$text")"'"#);
        assert!(answers.contains(r#"$(reply "$text")"#));
        std::fs::write(home.join("claude"), answers).unwrap();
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
        use saarthi_node::node::{Hub as At, Node, Options};
        let opts = Options {
            hub: Some(At::direct(format!("http://{addr}"), "t-node".to_string())),
            claude: home.join("claude").to_string_lossy().into_owned(),
            shell: "/bin/sh".into(),
            spawn_roots: vec![home.join("workspace")],
            user_claude: home.join("nobody's"),
            transcript_poll: Duration::from_millis(20),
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
