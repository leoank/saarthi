//! A turn's result without following the stream (phase PHS-20261126-f3e51h item 13), end to
//! end on loopback with hooks posted as Claude Code posts them: `AwaitTurn` waits for the
//! first turn end after a seq and answers with Claude's last reply from the Stop hook, an
//! interrupt the daemon records, or the session's end; 0 is the turn after the latest
//! prompt; a timeout answers not done.

mod common;

use std::time::Duration;

use common::{HubProc, post_hook, start_node};
use saarthi_proto::control::v1::control_service_client::ControlServiceClient;
use saarthi_proto::control::v1::*;
use serde_json::json;
use tonic::transport::Channel;

fn req<T>(body: T) -> tonic::Request<T> {
    let mut r = tonic::Request::new(body);
    r.metadata_mut().insert("authorization", "Bearer t-client".parse().unwrap());
    r
}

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
    node.sessions.daemon_event("s1", "interrupted", "{}".into()).await;
    let second = tokio::time::timeout(Duration::from_secs(10), second).await.unwrap().unwrap();
    assert_eq!((second.end.as_str(), second.reply.as_str()), ("interrupted", ""));
    assert!(second.seq > first.seq);

    // The session's end ends the wait for a turn.
    let third = wait(second.seq, 0);
    tokio::time::sleep(Duration::from_millis(200)).await;
    post_hook(node.hooks, hook("SessionEnd", json!({"reason": "other"}))).await;
    let third = tokio::time::timeout(Duration::from_secs(10), third).await.unwrap().unwrap();
    assert_eq!(third.end, "ended");
    hub.stop();
}
