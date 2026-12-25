//! A turn's result without following the stream (phase PHS-20261126-f3e51h item 13), end to
//! end on loopback with hooks posted as Claude Code posts them: `AwaitTurn` waits for the
//! first turn end after a seq and answers with Claude's last reply from the Stop hook, an
//! interrupt the daemon records, or the session's end; 0 is the turn after the latest
//! prompt; a timeout answers not done.

mod common;

use std::time::Duration;

use common::{HubProc, own_id, post_hook, req, start_node, start_spawning_node};
use saarthi_harness::fact::{Body, Mark, Reason};
use saarthi_harness::wire;
use saarthi_node::transcript::Read;
use saarthi_proto::control::v1::control_service_client::ControlServiceClient;
use saarthi_proto::control::v1::*;
use saarthi_proto::event::v1::Session;
use saarthi_proto::event::v2::{self, Ended, State, Turn, fact::Body as Fact};
use serde_json::json;
use tonic::transport::Channel;

fn hook(kind: &str, extra: serde_json::Value) -> String {
    let mut v = json!({"hook_event_name": kind, "session_id": "s1", "cwd": "/w"});
    v.as_object_mut().unwrap().extend(extra.as_object().unwrap().clone());
    v.to_string()
}

async fn node_id(c: &mut ControlServiceClient<Channel>) -> String {
    for _ in 0..250 {
        let nodes = c.list_nodes(req(ListNodesRequest {})).await.unwrap().into_inner().nodes;
        if let Some(n) = nodes.into_iter().find(|n| n.connected) {
            return n.id;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    panic!("no node connected");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_turn_s_end_and_reply_are_awaited_without_the_stream() {
    let dir = tempfile::tempdir().unwrap();
    let (hub, addr) = HubProc::start(&dir.path().join("hub.db"), "127.0.0.1:0");
    let node = start_node(&addr, "t-node", dir.path(), Duration::from_millis(300)).await;
    let mut c = ControlServiceClient::connect(format!("http://{addr}")).await.unwrap();
    let node_id = node_id(&mut c).await;
    let waiter = c.clone();
    let wait = |after_seq: u64, timeout_s: u32| {
        let (mut c, node_id) = (waiter.clone(), node_id.clone());
        tokio::spawn(async move {
            let r = AwaitTurnRequest { node_id, session_id: "s1".into(), after_seq, timeout_s };
            c.await_turn(req(r)).await.unwrap().into_inner()
        })
    };
    post_hook(node.hooks, hook("UserPromptSubmit", json!({"prompt": "one"}))).await;
    loop {
        let sessions = c.list_sessions(req(ListSessionsRequest::default())).await.unwrap().into_inner().sessions;
        if sessions.iter().any(|s| s.id == "s1") {
            break;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }

    // Asked while the turn runs, answered when it stops, with the reply whole.
    let first = wait(0, 0);
    tokio::time::sleep(Duration::from_millis(200)).await;
    assert!(!first.is_finished());
    let reply = "Done.\n\nThe tests pass.";
    post_hook(node.hooks, hook("Stop", json!({"last_assistant_message": reply}))).await;
    let first = tokio::time::timeout(Duration::from_secs(10), first).await.unwrap().unwrap();
    assert_eq!((first.done, first.end.as_str(), first.reply.as_str()), (true, "stopped", reply));

    // Asked again after it, the turn's end is there at once.
    let again = tokio::time::timeout(Duration::from_secs(5), wait(0, 0)).await.unwrap().unwrap();
    assert_eq!((again.end.as_str(), again.seq), ("stopped", first.seq));

    // The next turn, chained by seq: not done when the timeout passes, then interrupted.
    post_hook(node.hooks, hook("UserPromptSubmit", json!({"prompt": "two"}))).await;
    let timed_out = tokio::time::timeout(Duration::from_secs(5), wait(first.seq, 1)).await.unwrap().unwrap();
    assert_eq!((timed_out.done, timed_out.seq), (false, first.seq));
    let second = wait(first.seq, 0);
    tokio::time::sleep(Duration::from_millis(200)).await;
    let cut = Mark::End { reason: Reason::Interrupted, reply: None, duration_ms: None };
    node.sessions.tell("s1", vec![Body::Mark(cut)], Read::After).await;
    let second = tokio::time::timeout(Duration::from_secs(10), second).await.unwrap().unwrap();
    assert_eq!((second.end.as_str(), second.reply.as_str()), ("interrupted", ""));
    assert!(second.seq > first.seq);

    // One the API refused, which no Stop tells.
    let refused = wait(second.seq, 0);
    post_hook(node.hooks, hook("UserPromptSubmit", json!({"prompt": "three", "prompt_id": "p3"}))).await;
    post_hook(node.hooks, hook("StopFailure", json!({}))).await;
    let refused = tokio::time::timeout(Duration::from_secs(10), refused).await.unwrap().unwrap();
    assert_eq!((refused.done, refused.end.as_str()), (true, "error"));

    // The session's end ends the wait for a turn.
    let third = wait(refused.seq, 0);
    tokio::time::sleep(Duration::from_millis(200)).await;
    post_hook(node.hooks, hook("SessionEnd", json!({"reason": "other"}))).await;
    let third = tokio::time::timeout(Duration::from_secs(10), third).await.unwrap().unwrap();
    assert_eq!(third.end, "ended");
    hub.stop();
}

/// Whoever waited for a turn finds the whole of it: its Stop hook comes before its last lines are read,
/// and the session is said to have ended ahead of them too.
#[tokio::test(flavor = "multi_thread")]
async fn a_turn_s_end_is_not_answered_before_its_reply_is_stored() {
    use std::io::Write;
    const TURNS: usize = 12;
    let dir = tempfile::tempdir().unwrap();
    let db_path = dir.path().join("hub.db");
    let (hub, addr) = HubProc::start(&db_path, "127.0.0.1:0");
    let node = start_node(&addr, "t-node", dir.path(), Duration::from_millis(300)).await;
    let mut c = ControlServiceClient::connect(format!("http://{addr}")).await.unwrap();
    let node_id = node_id(&mut c).await;
    let db = saarthi_hub::db::Db::open(&db_path).await.unwrap();
    let transcript = dir.path().join("s1.jsonl");
    let hook = |kind: &str, extra: serde_json::Value| {
        let mut v: serde_json::Value = serde_json::from_str(&hook(kind, extra)).unwrap();
        v["transcript_path"] = transcript.to_string_lossy().into();
        v.to_string()
    };
    post_hook(node.hooks, hook("SessionStart", json!({}))).await;
    own_id(&mut c, "s1").await;
    let mut file = std::fs::OpenOptions::new().create(true).append(true).open(&transcript).unwrap();
    let mut after_seq = 0;
    for turn in 0..TURNS {
        let id = format!("p{turn}");
        post_hook(node.hooks, hook("UserPromptSubmit", json!({"prompt_id": id}))).await;
        writeln!(
            file,
            "{}",
            json!({"type": "user", "uuid": format!("u{turn}"), "promptId": id, "message": {"content": "go"}})
        )
        .unwrap();
        let wait = tokio::spawn({
            let (mut c, r) = (
                c.clone(),
                AwaitTurnRequest { node_id: node_id.clone(), session_id: "s1".into(), after_seq, timeout_s: 20 },
            );
            async move { c.await_turn(req(r)).await.unwrap().into_inner() }
        });
        let say = |file: &mut std::fs::File| {
            let reply = json!({"type": "assistant", "uuid": format!("a{turn}"), "message": {"id": format!("m{turn}"),
                "stop_reason": "end_turn", "content": [{"type": "text", "text": format!("reply {turn}")}]}});
            writeln!(file, "{reply}").unwrap();
        };
        let last = turn + 1 == TURNS;
        if last {
            // Its process ends with the lines just written.
            say(&mut file);
            post_hook(node.hooks, hook("SessionEnd", json!({}))).await;
        } else {
            post_hook(node.hooks, hook("Stop", json!({"last_assistant_message": format!("reply {turn}")}))).await;
            tokio::time::sleep(Duration::from_millis(turn as u64 * 15)).await;
            say(&mut file);
            tokio::time::sleep(Duration::from_millis(turn as u64 * 5)).await;
            writeln!(
                file,
                "{}",
                json!({"type": "system", "subtype": "turn_duration", "uuid": format!("d{turn}"), "durationMs": 7})
            )
            .unwrap();
        }
        let end = wait.await.unwrap();
        // At once: nothing of the turn is still to come.
        let events = db.session_events("s1", after_seq, 1000).await.unwrap();
        assert_eq!((end.end.as_str(), end.reply.as_str()), ("stopped", format!("reply {turn}").as_str()));
        let of = |id: &str| events.iter().find(|(e, _)| e.from_record == id).map(|(e, _)| e.seq);
        assert!(of(&format!("a{turn}")).is_some_and(|seq| seq < end.seq), "turn {turn}: {end:?} of {events:?}");
        after_seq = end.seq;
    }
    hub.stop();
}

/// A session's state goes ahead of its events, so its end can come before anything of its last turn: who
/// waits is told of the turn all the same, and of an end with no turn as soon as nothing more is to come.
#[tokio::test(flavor = "multi_thread")]
async fn a_session_s_end_ahead_of_its_whole_last_turn_does_not_answer_for_it() {
    let dir = tempfile::tempdir().unwrap();
    let (hub, addr) = HubProc::start(&dir.path().join("hub.db"), "127.0.0.1:0");
    let node = start_node(&addr, "t-node", dir.path(), Duration::from_millis(300)).await;
    let mut c = ControlServiceClient::connect(format!("http://{addr}")).await.unwrap();
    let node_id = node_id(&mut c).await;
    let ended = async |c: &mut ControlServiceClient<Channel>, ended_ms: i64| {
        let (harness_session, harness) = ("s1".into(), "claude-code".into());
        let s = Session { harness_session, harness, cwd: "/w".into(), ended_ms: Some(ended_ms), ..Default::default() };
        node.outbox.session(s).await;
        let all = ListSessionsRequest { include_ended: true, ..Default::default() };
        let stored = async |c: &mut ControlServiceClient<Channel>| {
            let sessions = c.list_sessions(req(all.clone())).await.unwrap().into_inner().sessions;
            sessions.iter().any(|s| s.id == "s1" && s.ended_ms == Some(ended_ms))
        };
        while !stored(c).await {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    };
    let wait = |c: &ControlServiceClient<Channel>, after_seq| {
        let (mut c, node_id) = (c.clone(), node_id.clone());
        tokio::spawn(async move {
            let r = AwaitTurnRequest { node_id, session_id: "s1".into(), after_seq, timeout_s: 20 };
            c.await_turn(req(r)).await.unwrap().into_inner()
        })
    };
    let turn = |ended| wire::fact(Fact::Turn(Turn { id: "p".into(), ended }));
    let over = |ms| wire::fact(Fact::State(State { ended_ms: Some(ms), ..Default::default() }));

    let first = saarthi_node::outbox::now_ms();
    ended(&mut c, first).await;
    let waits = wait(&c, 0);
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert!(!waits.is_finished(), "answered with its turn still on its way");
    node.outbox.said("s1", vec![turn(None)]).await;
    let done = Ended { reason: v2::Reason::Done.into(), reply: "all of it".into(), ..Default::default() };
    node.outbox.said("s1", vec![turn(Some(done))]).await;
    node.outbox.said("s1", vec![over(first)]).await;
    let end = waits.await.unwrap();
    assert_eq!((end.end.as_str(), end.reply.as_str()), ("stopped", "all of it"));

    // It went on, and ended with no turn: the word for the end before is not for this one.
    let second = saarthi_node::outbox::now_ms();
    ended(&mut c, second).await;
    let waits = wait(&c, end.seq);
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert!(!waits.is_finished());
    let said = std::time::Instant::now();
    node.outbox.said("s1", vec![over(second)]).await;
    assert_eq!(waits.await.unwrap().end, "ended");
    assert!(said.elapsed() < Duration::from_secs(3), "waited {:?} though nothing more was to come", said.elapsed());
    hub.stop();
}

/// Interrupts a turn of its own, as claude does: a line in its transcript, then the turn's `result`.
const FAKE: &str = r#"#!/bin/sh
f=DIR/projects/$(pwd | sed 's/[^a-zA-Z0-9]/-/g')
mkdir -p "$f"
while IFS= read -r line; do case "$line" in
  *'"type":"user"'*) echo '{"type":"user","uuid":"u","promptId":"p","message":{"content":"go"}}' >> "$f/$8.jsonl" ;;
  *'"interrupt"'*)
    echo '{"type":"user","uuid":"m","message":{"content":[{"type":"text","text":"[Request interrupted by user]"}]}}' >> "$f/$8.jsonl"
    echo '{"type":"result","subtype":"error_during_execution","is_error":true}' ;;
esac; done
"#;

/// No hook tells of an interrupt, so the wait for a spawned session's turn went on to its timeout.
#[tokio::test(flavor = "multi_thread")]
async fn a_client_s_interrupt_of_a_spawned_session_ends_the_wait() {
    use std::os::unix::fs::PermissionsExt;
    let dir = tempfile::tempdir().unwrap();
    let base = dir.path().canonicalize().unwrap();
    let (root, claude, fake) = (base.join("work"), base.join(".claude"), base.join("claude"));
    std::fs::create_dir_all(&root).unwrap();
    std::fs::write(&fake, FAKE.replace("DIR", &claude.to_string_lossy())).unwrap();
    std::fs::set_permissions(&fake, std::fs::Permissions::from_mode(0o755)).unwrap();
    let (hub, addr) = HubProc::start(&base.join("hub.db"), "127.0.0.1:0");
    let (hold, roots) = (Duration::from_secs(30), std::slice::from_ref(&root));
    let _node =
        start_spawning_node(&addr, "t-node", &claude, hold, &fake.to_string_lossy(), roots, Default::default()).await;
    let mut c = ControlServiceClient::connect(format!("http://{addr}")).await.unwrap();
    let node_id = node_id(&mut c).await;
    let cwd = root.to_string_lossy().into_owned();
    let spawn = SpawnRequest { node_id: node_id.clone(), cwd, prompt: "go".into(), ..Default::default() };
    let session_id = c.spawn(req(spawn)).await.unwrap().into_inner().session_id;
    let await_turn =
        AwaitTurnRequest { node_id: node_id.clone(), session_id: session_id.clone(), after_seq: 0, timeout_s: 20 };
    let wait = {
        let mut c = c.clone();
        tokio::spawn(async move { c.await_turn(req(await_turn)).await.unwrap().into_inner() })
    };
    let r = c.interrupt(req(InterruptRequest { node_id, session_id, then_prompt: None })).await.unwrap().into_inner();
    assert!(r.ok, "{}", r.error);
    let end = wait.await.unwrap();
    assert_eq!((end.done, end.end.as_str()), (true, "interrupted"));
    hub.stop();
}
