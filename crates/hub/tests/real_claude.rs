//! A real claude on a node, end to end on loopback: what the stand-ins of the other tests take on trust. Ignored,
//! as it needs an account, which on a machine without a login of its own only `saarthi run` gives, and costs
//! about six short turns on Haiku:
//!
//! `cargo test -p saarthi-hub --test real_claude --no-run`, then
//! `saarthi run --command <the test's binary> -- --ignored --nocapture`

mod common;

use std::os::unix::fs::PermissionsExt;
use std::time::{Duration, Instant};

use common::{HubProc, req, start_spawning_node};
use saarthi_proto::control::v1::control_service_client::ControlServiceClient;
use saarthi_proto::control::v1::*;
use saarthi_proto::event::v1::{Session, SessionStatus};
use saarthi_proto::event::v2::{Reason, RecordKind, Turn, fact::Body};
use tonic::transport::Channel;

struct Drive {
    c: ControlServiceClient<Channel>,
    node_id: String,
    session_id: String,
}

impl Drive {
    async fn session(&mut self) -> Session {
        let all = ListSessionsRequest { include_ended: true, ..Default::default() };
        let all = self.c.list_sessions(req(all)).await.unwrap().into_inner().sessions;
        all.into_iter().find(|s| s.id == self.session_id).expect("listed")
    }

    async fn until(&mut self, what: &str, mut is: impl FnMut(&Session) -> bool) -> Session {
        let start = Instant::now();
        loop {
            let s = self.session().await;
            if is(&s) {
                println!("{:6.1} s  {what}", start.elapsed().as_secs_f32());
                return s;
            }
            assert!(start.elapsed() < Duration::from_secs(90), "never {what}: {s:?}");
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    }

    async fn idle(&mut self) -> Session {
        self.until("idle", |s| s.status() == SessionStatus::Idle).await
    }

    async fn prompt(&mut self, text: &str) {
        let (node_id, session_id) = (self.node_id.clone(), self.session_id.clone());
        let r = PromptRequest { node_id, session_id, text: text.into(), ..Default::default() };
        let r = self.c.prompt(req(r)).await.unwrap().into_inner();
        assert!(r.ok, "{}", r.error);
    }
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "runs claude, under an account"]
async fn a_driven_session_is_prompted_switched_interrupted_and_killed() {
    let dir = tempfile::tempdir().unwrap();
    let base = dir.path().canonicalize().unwrap();
    // Not one the deployed node tracks, nor in its Claude directory.
    let (root, config, claude) = (base.join("target/live-work-b7"), base.join("config"), base.join("claude"));
    std::fs::create_dir_all(&root).unwrap();
    std::fs::create_dir_all(&config).unwrap();
    // The node keeps what `saarthi run` gave this process from the sessions it starts, so it is given back.
    let mut shim = String::from("#!/bin/sh\n");
    for name in ["CLAUDE_CODE_OAUTH_TOKEN", "ANTHROPIC_UNIX_SOCKET", "ANTHROPIC_BASE_URL"] {
        let value = std::env::var(name).expect("run it under `saarthi run`");
        shim += &format!("export {name}='{value}'\n");
    }
    shim += &format!("export CLAUDE_CONFIG_DIR='{}'\nexec claude \"$@\"\n", config.display());
    std::fs::write(&claude, shim).unwrap();
    std::fs::set_permissions(&claude, std::fs::Permissions::from_mode(0o700)).unwrap();

    let db = base.join("hub.db");
    let (hub, addr) = HubProc::start(&db, "127.0.0.1:0");
    let (hold, roots) = (Duration::from_secs(30), std::slice::from_ref(&root));
    let _node =
        start_spawning_node(&addr, "t-node", &config, hold, &claude.to_string_lossy(), roots, Default::default()).await;
    let mut c = ControlServiceClient::connect(format!("http://{addr}")).await.unwrap();
    let node_id = loop {
        let nodes = c.list_nodes(req(ListNodesRequest {})).await.unwrap().into_inner().nodes;
        match nodes.into_iter().find(|n| n.connected) {
            Some(n) => break n.id,
            None => tokio::time::sleep(Duration::from_millis(20)).await,
        }
    };
    let spawn = SpawnRequest {
        node_id: node_id.clone(),
        cwd: root.to_string_lossy().into_owned(),
        prompt: "Reply with just: ok".into(),
        model: "haiku".into(),
        permission_mode: "auto".into(),
        ..Default::default()
    };
    let r = c.spawn(req(spawn)).await.unwrap().into_inner();
    assert!(r.ok, "{}", r.error);
    let mut d = Drive { c, node_id: node_id.clone(), session_id: r.session_id.clone() };
    let session_id = r.session_id;
    let s = d.idle().await;
    assert_eq!(s.permission_mode, "auto");

    // A request and its reply, and one with none.
    let mode = SetPermissionModeRequest {
        node_id: node_id.clone(),
        session_id: session_id.clone(),
        mode: "acceptEdits".into(),
    };
    let r = d.c.set_permission_mode(req(mode)).await.unwrap().into_inner();
    assert!(r.ok, "{}", r.error);
    d.until("in acceptEdits", |s| s.permission_mode == "acceptEdits").await;

    // A background shell: seen as it starts, read and stopped.
    d.prompt("Run exactly `echo TICK; sleep 300` with Bash with run_in_background set to true, then reply with just: started").await;
    let running = |s: &Session| s.background_tasks.iter().find(|t| t.status == "running").map(|t| t.id.clone());
    let s = d.until("a shell runs", |s| running(s).is_some()).await;
    let task_id = running(&s).unwrap();
    d.idle().await;
    let output =
        TaskOutputRequest { node_id: node_id.clone(), session_id: session_id.clone(), task_id: task_id.clone() };
    let r = d.c.task_output(req(output)).await.unwrap().into_inner();
    assert!(r.output.contains("TICK"), "{r:?}");
    let stop = StopTaskRequest { node_id: node_id.clone(), session_id: session_id.clone(), task_id };
    let r = d.c.stop_task(req(stop)).await.unwrap().into_inner();
    assert!(r.ok, "{}", r.error);
    d.until("the shell ended", |s| running(s).is_none()).await;
    d.idle().await;

    // Cut in its text, and before it has said a word.
    for (what, wait) in [("in its text", 5_000), ("before a word", 100)] {
        d.prompt("Write a 900-word story about a lighthouse. No tools.").await;
        tokio::time::sleep(Duration::from_millis(wait)).await;
        let end = {
            let (mut c, r) = (
                d.c.clone(),
                AwaitTurnRequest {
                    node_id: node_id.clone(),
                    session_id: session_id.clone(),
                    after_seq: 0,
                    timeout_s: 20,
                },
            );
            tokio::spawn(async move { c.await_turn(req(r)).await.unwrap().into_inner() })
        };
        let start = Instant::now();
        let cut = InterruptRequest { node_id: node_id.clone(), session_id: session_id.clone(), then_prompt: None };
        assert!(d.c.interrupt(req(cut)).await.unwrap().into_inner().ok);
        let end = end.await.unwrap();
        println!("{:6.1} s  cut {what}: {}", start.elapsed().as_secs_f32(), end.end);
        d.idle().await;
    }

    d.prompt("Write a 900-word story about a river. No tools.").await;
    tokio::time::sleep(Duration::from_secs(2)).await;
    let kill = KillRequest { node_id: node_id.clone(), session_id: session_id.clone() };
    assert!(d.c.kill(req(kill)).await.unwrap().into_inner().ok);
    d.until("ended", |s| s.ended_ms.is_some()).await;
    tokio::time::sleep(Duration::from_millis(500)).await;

    // What the hub has of it: each interrupt once and after its turn's lines, none for the kill.
    let db = saarthi_hub::db::Db::open(&db).await.unwrap();
    let events = db.session_events(&session_id, 0, usize::MAX >> 1).await.unwrap();
    let mut said = Vec::new();
    let (mut usage, mut context) = (0, 0);
    for (event, record) in &events {
        if record.as_ref().is_some_and(|r| {
            r.kind() == RecordKind::Line
                && String::from_utf8_lossy(&r.body).contains("\"text\":\"[Request interrupted by user")
        }) {
            said.push("marker");
        }
        for body in event.facts.iter().filter_map(|f| f.body.as_ref()) {
            match body {
                Body::Turn(Turn { ended: Some(e), .. }) if e.reason() == Reason::Interrupted => {
                    said.push("interrupted")
                }
                Body::Usage(_) => usage += 1,
                Body::State(s) if s.context.is_some() => context += 1,
                _ => {}
            }
        }
    }
    println!("{said:?}; {} events, usage {usage}, context {context}", events.len());
    assert_eq!(said.iter().filter(|s| **s == "interrupted").count(), 2);
    assert!(said.windows(2).all(|w| w != ["interrupted", "interrupted"]), "an interrupt before its line");
    assert!(usage > 0 && context > 0);
    hub.stop();
}
