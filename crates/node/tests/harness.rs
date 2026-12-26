//! The node on a harness: what its turns come to as events, and a second, made harness shaped as ACP and
//! Codex's app-server are (a handshake, an agent that names the session and asks in its stream, no records,
//! no hooks, no terminal) through the same spawner and the same holds.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use saarthi_harness::claude::Claude;
use saarthi_harness::fact::{Body, Item, Mark, Reason, Role, Status};
use saarthi_harness::{
    Caps, Control, Decision, Driver, Gate, Harness, Invocation, Launch, Needs, Observer, Origin, Records, Sent, Signal,
    Terminal,
};
use saarthi_node::control::Controls;
use saarthi_node::outbox::Outbox;
use saarthi_node::pending::Pending;
use saarthi_node::sessions::Sessions;
use saarthi_node::spawner::{Contained, Spawner};
use saarthi_node::wrapper::Wrappers;
use saarthi_proto::event::v1::{ReleaseReason, Resolution, SessionStatus, resolution};
use saarthi_proto::event::v2::{self as event, RecordKind};
use saarthi_proto::node::v2::{NodeMessage, node_message};
use serde_json::{Value, json};
use tokio::sync::mpsc;

struct Node {
    dir: tempfile::TempDir,
    root: PathBuf,
    controls: Controls,
    pending: Arc<Pending>,
    out: mpsc::Receiver<NodeMessage>,
}

/// A node's parts on `harness`, whose agent is the shell script `agent`.
fn node(harness: Arc<dyn Harness>, agent: &str) -> Node {
    use std::os::unix::fs::PermissionsExt;
    let dir = tempfile::tempdir().unwrap();
    let base = dir.path().canonicalize().unwrap();
    let (root, program) = (base.join("work"), base.join("agent"));
    std::fs::create_dir_all(&root).unwrap();
    std::fs::write(&program, agent.replace("DIR", &base.to_string_lossy())).unwrap();
    std::fs::set_permissions(&program, std::fs::Permissions::from_mode(0o755)).unwrap();
    let (outbox, out) = Outbox::new(1024);
    // A poll far apart, so nothing below comes right by chance.
    let poll = Duration::from_secs(30);
    let sessions = Arc::new(Sessions::new(base.join("config"), outbox.clone(), poll, Vec::new()).with_harness(harness));
    let pending = Pending::new(outbox.clone());
    let wrappers = Wrappers::new(sessions.clone(), pending.clone(), None);
    let program = program.to_string_lossy().into_owned();
    let roots = std::slice::from_ref(&root);
    let spawner = Spawner::new(program, "/bin/sh".into(), roots, None, Contained::default(), sessions.clone(), None);
    spawner.hold_gates(pending.clone(), Duration::from_secs(20));
    Node { dir, root, controls: Controls { sessions, spawner, wrappers }, pending, out }
}

/// By when what is typed at a terminal is to begin.
fn soon() -> tokio::time::Instant {
    tokio::time::Instant::now() + Duration::from_secs(9)
}

impl Node {
    async fn next(&mut self) -> node_message::Body {
        let next = tokio::time::timeout(Duration::from_secs(10), self.out.recv()).await;
        next.expect("nothing more came").unwrap().body.unwrap()
    }

    /// The lines and the turns said, up to an end for the reason `last`.
    async fn events(&mut self, last: event::Reason) -> Vec<String> {
        let mut out = Vec::new();
        loop {
            let node_message::Body::Event(a) = self.next().await else { continue };
            out.extend(a.record.iter().filter(|r| r.kind() == RecordKind::Line).map(|r| r.id.clone()));
            for f in a.event.unwrap().facts {
                let Some(event::fact::Body::Turn(t)) = f.body else { continue };
                let Some(end) = t.ended else {
                    out.push(format!("{} begins", t.id));
                    continue;
                };
                out.push(format!("{} {:?} after {}", t.id, end.reason(), end.last_record));
                if end.reason() == last {
                    return out;
                }
            }
        }
    }

    /// Whether an interrupt is said in what is left.
    fn interrupted(&mut self) -> bool {
        let mut left = std::iter::from_fn(|| self.out.try_recv().ok());
        left.any(|m| {
            let Some(node_message::Body::Event(a)) = m.body else { return false };
            a.event.unwrap().facts.iter().any(|f| {
                matches!(&f.body, Some(event::fact::Body::Turn(t))
                    if t.ended.as_ref().is_some_and(|e| e.reason() == event::Reason::Interrupted))
            })
        })
    }
}

fn line(kind: &str, id: &str, rest: Value) -> String {
    let now = jiff::Timestamp::now().to_string();
    let mut v = json!({"type": kind, "uuid": id, "sessionId": "s", "timestamp": now});
    v.as_object_mut().unwrap().extend(rest.as_object().unwrap().clone());
    format!("{v}\n")
}

/// An interrupt typed by the person, which no hook tells: known by its line, said after it, and not for
/// one that was there before the node.
#[tokio::test]
async fn a_turn_interrupted_at_its_terminal_is_said_so_once_and_after_its_lines() {
    let mut n = node(Arc::new(Claude), "");
    let file = n.dir.path().join("s.jsonl");
    let hook = |name: &str| json!({"hook_event_name": name, "session_id": "s", "cwd": "/w", "transcript_path": file, "prompt_id": "p2"});
    let marker = |id: &str, rest: Value| {
        let content = json!([{"type": "text", "text": "[Request interrupted by user]"}]);
        let mut v = json!({"message": {"content": content}});
        v.as_object_mut().unwrap().extend(rest.as_object().unwrap().clone());
        line("user", id, v)
    };
    let old = json!({"promptId": "p1", "timestamp": "2026-12-24T10:00:00Z", "message": {"content": "one"}});
    let mut text = line("user", "u1", old) + &marker("m1", json!({"timestamp": "2026-12-24T10:00:01Z"}));
    std::fs::write(&file, &text).unwrap();
    let sessions = n.controls.sessions.clone();
    sessions.apply_hook(&hook("UserPromptSubmit")).await;
    text += &line("user", "u2", json!({"promptId": "p2", "message": {"content": "two"}}));
    std::fs::write(&file, text.clone() + &marker("m2", json!({}))).unwrap();
    // Any hook that has the lines read at once: nothing ends by it.
    sessions.apply_hook(&hook("Stop")).await;
    assert_eq!(
        n.events(event::Reason::Interrupted).await,
        ["u1", "m1", "p2 begins", "u2", "m2", "p2 Interrupted after m2"]
    );
    sessions.apply_hook(&hook("SessionEnd")).await;
    while !matches!(n.next().await, node_message::Body::Session(s) if s.ended_ms.is_some()) {}
    tokio::time::sleep(Duration::from_millis(100)).await;
    assert!(!n.interrupted(), "said twice");
}

/// One the node drives says so with its `result`, when the lines are written and not yet read.
#[tokio::test]
async fn a_driven_turn_interrupted_is_said_so_after_the_lines_its_result_follows() {
    let agent = r#"#!/bin/sh
f=DIR/config/projects/$(pwd | sed 's/[^a-zA-Z0-9]/-/g')
mkdir -p "$f"
while IFS= read -r line; do case "$line" in
  *'"type":"user"'*) echo '{"type":"user","uuid":"u","promptId":"p","message":{"content":"go"}}' >> "$f/$8.jsonl" ;;
  *'"interrupt"'*)
    echo '{"type":"user","uuid":"m","message":{"content":[{"type":"text","text":"[Request interrupted by user]"}]}}' >> "$f/$8.jsonl"
    echo '{"type":"result","subtype":"error_during_execution","is_error":true}' ;;
esac; done
"#;
    let mut n = node(Arc::new(Claude), agent);
    let id = uuid::Uuid::new_v4().to_string();
    let cwd = n.root.to_string_lossy().into_owned();
    n.controls.spawner.spawn("", &id, &cwd, "go", "", false, "", "", None, &Default::default()).await.unwrap();
    let control = n.controls.of(&id, soon()).await;
    control.interrupt(None).await.unwrap();
    assert_eq!(n.events(event::Reason::Interrupted).await, ["p begins", "u", "m", "p Interrupted after m"]);
    // Killed in its next turn, it is not said to have been interrupted, though claude says the same.
    control.prompt("again").await.unwrap();
    control.kill().await.unwrap();
    while !matches!(n.next().await, node_message::Body::Session(s) if s.ended_ms.is_some()) {}
    tokio::time::sleep(Duration::from_millis(100)).await;
    assert!(!n.interrupted());
}

/// Made: JSON-RPC over stdio, in the shape of ACP.
struct Agent;

#[derive(Default)]
struct Rpc {
    cwd: String,
    /// The agent's own name for the session, once it gave one, and what was asked before.
    session: Option<String>,
    waiting: Vec<String>,
}

impl Rpc {
    fn prompt(&self, text: &str) -> String {
        json!({"id": 3, "method": "session/prompt", "params": {"sessionId": self.session, "prompt": text}}).to_string()
    }
}

impl Driver for Rpc {
    fn open(&mut self) -> Vec<String> {
        vec![
            json!({"id": 1, "method": "initialize"}).to_string(),
            json!({"id": 2, "method": "session/new", "params": {"cwd": self.cwd}}).to_string(),
        ]
    }

    fn encode(&mut self, control: Control) -> Result<Sent, String> {
        let lines = match control {
            Control::Prompt(text) if self.session.is_none() => {
                self.waiting.push(text.into());
                Vec::new()
            }
            Control::Prompt(text) => vec![self.prompt(text)],
            Control::Interrupt => vec![json!({"method": "session/cancel"}).to_string()],
            Control::Decide { gate, decision } => {
                let outcome = match decision {
                    Decision::Allow | Decision::Answers(_) => "allowed",
                    Decision::Deny(_) => "rejected",
                    Decision::Leave => "cancelled",
                };
                vec![json!({"id": gate.id, "result": {"outcome": outcome}}).to_string()]
            }
            _ => return Err("this agent cannot do that".into()),
        };
        Ok(Sent { lines, reply: None })
    }

    fn decode(&mut self, line: &str) -> Vec<Signal> {
        let Ok(v) = serde_json::from_str::<Value>(line) else { return Vec::new() };
        let s = |v: &Value| v.as_str().unwrap_or_default().to_string();
        let mark = |m| Signal::Fact(Body::Mark(m).into());
        if let Some(session) = v["result"]["sessionId"].as_str() {
            self.session = Some(session.into());
            let mut out = vec![Signal::Ready { session: self.session.clone(), caps: None }];
            for text in std::mem::take(&mut self.waiting) {
                out.extend([mark(Mark::Asked { id: "1".into() }), Signal::Say(self.prompt(&text))]);
            }
            return out;
        }
        match v["method"].as_str() {
            Some("session/update") => {
                let item = Item {
                    id: s(&v["params"]["id"]),
                    role: Role::Assistant,
                    text: s(&v["params"]["text"]),
                    ..Default::default()
                };
                vec![Signal::Fact(Body::Item(item).into())]
            }
            Some("session/request_permission") => {
                let (tool, input) = (s(&v["params"]["tool"]), v["params"]["input"].clone());
                vec![Signal::Gate(Gate { id: s(&v["id"]), tool, input, ..Default::default() })]
            }
            None if v["result"]["stopReason"].is_string() => {
                let end = Mark::End { reason: Reason::Done, reply: Some("ok".into()), duration_ms: None };
                vec![mark(end), Signal::Fact(Body::Status(Status::Idle).into())]
            }
            _ => Vec::new(),
        }
    }
}

impl Harness for Agent {
    fn id(&self) -> &'static str {
        "acp:made"
    }
    fn caps(&self, _: Origin) -> Caps {
        Caps { interrupt: true, gate: true, ..Default::default() }
    }
    fn accepts(&self, model: &str, effort: &str) -> bool {
        model.is_empty() && effort.is_empty()
    }
    fn probe_model(&self) -> Option<&'static str> {
        None
    }
    fn stop_task_prompt(&self, _: &str) -> Option<String> {
        None
    }
    fn invocation(&self, _: &Launch) -> Invocation {
        Invocation::default()
    }
    fn api_env(&self, _: &Path) -> Vec<(String, String)> {
        Vec::new()
    }
    fn proxied(&self, _: &dyn Fn(&str) -> Option<String>) -> Vec<&'static str> {
        Vec::new()
    }
    fn config_env(&self, config: &Path) -> (String, String) {
        ("AGENT_HOME".into(), config.to_string_lossy().into_owned())
    }
    fn marks_child(&self, _: &str) -> bool {
        false
    }
    fn programs(&self) -> &'static [&'static str] {
        &["agent"]
    }
    fn needs(&self, _: &Path) -> Needs {
        Needs::default()
    }
    fn driver(&self, launch: &Launch) -> Box<dyn Driver> {
        Box::new(Rpc { cwd: launch.cwd.into(), ..Default::default() })
    }
    fn records(&self) -> Option<&dyn Records> {
        None
    }
    fn observer(&self) -> Option<&dyn Observer> {
        None
    }
    fn terminal(&self) -> Option<&dyn Terminal> {
        None
    }
}

#[tokio::test]
async fn an_agent_that_asks_in_its_stream_is_held_and_answered_there() {
    let agent = r#"#!/bin/sh
while IFS= read -r line; do echo "$line" >> DIR/got; case "$line" in
  *session/new*) echo '{"id":2,"result":{"sessionId":"theirs"}}' ;;
  *session/prompt*)
    echo '{"id":"g1","method":"session/request_permission","params":{"tool":"shell","input":{"command":"make"}}}' ;;
  *'"outcome"'*) echo '{"id":3,"result":{"stopReason":"end_turn"}}' ;;
esac; done
"#;
    let mut n = node(Arc::new(Agent), agent);
    let id = uuid::Uuid::new_v4().to_string();
    let cwd = n.root.to_string_lossy().into_owned();
    n.controls.spawner.spawn("", &id, &cwd, "build it", "", false, "", "", None, &Default::default()).await.unwrap();
    let held = loop {
        match n.next().await {
            node_message::Body::Pending(p) => break p,
            node_message::Body::Session(s) => {
                assert_eq!((s.harness.as_str(), s.transcript_path.as_str()), ("acp:made", ""))
            }
            _ => {}
        }
    };
    assert_eq!((held.session_id.as_str(), held.tool_name.as_str()), (id.as_str(), "shell"));
    let allow = Resolution { pending_id: held.id, decision: Some(resolution::Decision::Allow(Default::default())) };
    n.pending.resolve(&allow, "phone").await.unwrap();
    while !matches!(n.next().await, node_message::Body::Session(s) if s.status() == SessionStatus::Idle) {}
    let got = std::fs::read_to_string(n.dir.path().join("got")).unwrap();
    let prompt = got.lines().find(|l| l.contains("session/prompt")).unwrap();
    assert!(prompt.contains("theirs"), "the prompt waited for the agent's name for the session: {got}");
    assert!(got.contains(r#""outcome":"allowed""#), "{got}");
    // What it cannot do is refused in the driver's own words.
    let control = n.controls.of(&id, soon()).await;
    assert_eq!(&*control.set_mode("plan").await.unwrap_err(), "this agent cannot do that");
    control.kill().await.unwrap();
}

/// A call that its stream asked about is held for as long as somebody there waits for the answer: not after the turn, nor after
/// the agent is gone. Else a phone shows it for minutes more, and an answer to it is taken and reaches nobody.
#[tokio::test]
async fn what_a_stream_asked_about_is_over_with_its_turn_and_with_its_agent() {
    let agent = r#"#!/bin/sh
while IFS= read -r line; do case "$line" in
  *session/new*) echo '{"id":2,"result":{"sessionId":"theirs"}}' ;;
  *session/prompt*leaves*) echo '{"id":"g2","method":"session/request_permission","params":{"tool":"shell","input":{}}}'
    while [ ! -e DIR/go ]; do sleep 0.02; done; exit 0 ;;
  *session/prompt*) echo '{"id":"g1","method":"session/request_permission","params":{"tool":"shell","input":{}}}' ;;
  *session/cancel*) echo '{"id":3,"result":{"stopReason":"cancelled"}}' ;;
esac; done
"#;
    let mut n = node(Arc::new(Agent), agent);
    let id = uuid::Uuid::new_v4().to_string();
    let cwd = n.root.to_string_lossy().into_owned();
    n.controls.spawner.spawn("", &id, &cwd, "build it", "", false, "", "", None, &Default::default()).await.unwrap();
    let control = n.controls.of(&id, soon()).await;
    for turn in ["is interrupted", "leaves"] {
        let held = loop {
            if let node_message::Body::Pending(p) = n.next().await {
                break p;
            }
        };
        match turn {
            "leaves" => std::fs::write(n.dir.path().join("go"), "").unwrap(),
            _ => drop(control.interrupt(None).await.unwrap()),
        }
        let closed = loop {
            if let node_message::Body::PendingClosed(c) = n.next().await {
                break c;
            }
        };
        assert_eq!((&closed.pending_id, closed.reason()), (&held.id, ReleaseReason::SessionEnded), "{turn}");
        let allow = Resolution { pending_id: held.id, decision: Some(resolution::Decision::Allow(Default::default())) };
        assert!(n.pending.resolve(&allow, "phone").await.is_err(), "{turn}");
        if turn != "leaves" {
            control.prompt("one that leaves").await.unwrap();
        }
    }
}

/// A session is of the harness it was started with, whatever else its node runs.
#[tokio::test]
async fn a_session_is_of_the_harness_named_for_it() {
    // It is started once it has shaken hands.
    let agent = r#"#!/bin/sh
while IFS= read -r line; do case "$line" in
  *session/new*) echo '{"id":2,"result":{"sessionId":"theirs"}}' ;;
esac; done
"#;
    let n = node(Arc::new(Agent), agent);
    let (sessions, spawner) = (&n.controls.sessions, &n.controls.spawner);
    assert_eq!(sessions.harnesses(), ["acp:made", "claude-code"]);
    let cwd = n.root.to_string_lossy().into_owned();
    for (named, is) in [("", "acp:made"), ("claude-code", "claude-code")] {
        let id = uuid::Uuid::new_v4().to_string();
        spawner.spawn(named, &id, &cwd, "", "", false, "", "", None, &Default::default()).await.unwrap();
        assert_eq!(sessions.harness_of(&id).await.id(), is);
        assert_eq!(sessions.transcript_path(&id).await.is_some(), is == "claude-code");
        let listed = sessions.snapshot().await.into_iter().find(|s| s.id == id).unwrap();
        assert_eq!((listed.harness.as_str(), listed.caps.unwrap().models), (is, is == "claude-code"));
        n.controls.of(&id, soon()).await.kill().await.unwrap();
    }
    let id = uuid::Uuid::new_v4().to_string();
    let err = spawner.spawn("codex", &id, &cwd, "", "", false, "", "", None, &Default::default()).await.unwrap_err();
    assert_eq!(&*err, "this node runs no sessions of codex");
}

/// What the harness says can be done with a session is what the node does or refuses.
#[tokio::test]
async fn a_session_started_by_hand_refuses_what_its_caps_leave_out() {
    let n = node(Arc::new(Claude), "");
    let hook = json!({"hook_event_name": "UserPromptSubmit", "session_id": "s", "cwd": "/w"});
    n.controls.sessions.apply_hook(&hook).await;
    let (caps, control) = (Claude.caps(Origin::Bare), n.controls.of("s", soon()).await);
    assert_eq!(caps.interrupt, control.interrupt(None).await.is_ok());
    assert_eq!(caps.models, control.set_model("opus", "").await.is_ok());
    assert_eq!(!caps.modes.is_empty(), control.set_mode("plan").await.is_ok());
    assert!(control.answer(&Default::default()).await.unwrap_err().contains("at its terminal"));
}
