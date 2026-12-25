//! What the phone reads besides lists and pending requests: a session's events, stored
//! ones first and then live, health history, and notifications to an ntfy topic and to a
//! registered UnifiedPush endpoint, each only where the policies let it be heard.

mod common;

use std::sync::{Arc, Mutex};
use std::time::Duration;

use common::{HubProc, post_hook, req, start_node};
use saarthi_proto::control::v1::control_service_client::ControlServiceClient;
use saarthi_proto::control::v1::*;
use saarthi_proto::event::v1::{HealthSample, Metric};
use saarthi_proto::event::v2::{Event, Turn, fact::Body};
use serde_json::json;

type Got = Arc<Mutex<Vec<(String, String)>>>;

/// An ntfy stand-in: `/saarthi` is the topic and keeps each POST's Title header and body;
/// `/up` is a UnifiedPush endpoint and keeps each body (title "up").
async fn fake_ntfy() -> (String, Got) {
    use axum::http::HeaderMap;
    let got: Got = Arc::new(Mutex::new(Vec::new()));
    let (keep, keep_up) = (got.clone(), got.clone());
    let app = axum::Router::new()
        .route(
            "/saarthi",
            axum::routing::post(move |headers: HeaderMap, body: String| {
                let keep = keep.clone();
                async move {
                    let title = headers["title"].to_str().unwrap().to_string();
                    keep.lock().unwrap().push((title, body));
                }
            }),
        )
        .route(
            "/up",
            axum::routing::post(move |body: String| {
                let keep = keep_up.clone();
                async move { keep.lock().unwrap().push(("up".into(), body)) }
            }),
        );
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}/saarthi", listener.local_addr().unwrap());
    tokio::spawn(async move { axum::serve(listener, app).await });
    (url, got)
}

#[tokio::test(flavor = "multi_thread")]
async fn a_client_streams_a_session_reads_health_and_is_notified() {
    let dir = tempfile::tempdir().unwrap();
    let (ntfy_url, pushed) = fake_ntfy().await;
    let (hub, addr) = HubProc::start_with(&dir.path().join("hub.db"), "127.0.0.1:0", Some(ntfy_url.clone()));
    let node = start_node(&addr, "t-node", dir.path(), Duration::from_millis(500)).await;
    let mut c = ControlServiceClient::connect(format!("http://{addr}")).await.unwrap();

    let hook = |kind: &str, extra: serde_json::Value| {
        let mut v = json!({"hook_event_name": kind, "session_id": "s1", "cwd": "/w/saarthi"});
        v.as_object_mut().unwrap().extend(extra.as_object().unwrap().clone());
        v.to_string()
    };
    post_hook(node.hooks, hook("UserPromptSubmit", json!({"prompt": "one"}))).await;
    post_hook(node.hooks, hook("Stop", json!({}))).await;
    let node_id = loop {
        let nodes = c.list_nodes(req(ListNodesRequest {})).await.unwrap().into_inner().nodes;
        if let Some(n) = nodes.into_iter().find(|n| n.connected) {
            break n.id;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    };
    // The node is linked before what it buffered is stored, and a client opens what is listed.
    let start = std::time::Instant::now();
    while c.list_sessions(req(ListSessionsRequest::default())).await.unwrap().into_inner().sessions.is_empty() {
        assert!(start.elapsed() < Duration::from_secs(10), "the session is not listed");
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    // Over plain TCP the hub names no tailnet for the call (ADR-0076).
    let listed = c.list_nodes(req(ListNodesRequest {})).await.unwrap().into_inner();
    assert_eq!(listed.tailnet, "");

    // Stored events first, then live ones as they are stored.
    let mut stream = c
        .stream_session(req(StreamSessionRequest {
            node_id: node_id.clone(),
            session_id: "s1".into(),
            after_seq: 0,
            ..Default::default()
        }))
        .await
        .unwrap()
        .into_inner();
    let begins = stream.message().await.unwrap().unwrap();
    assert!(begins.seq == 0 && matches!(begins.facts[0].body, Some(Body::Before(_))), "{begins:?}");
    // A turn's end, for want of a line that says so, comes two seconds after the Stop.
    let ended = async |stream: &mut tonic::Streaming<Event>| loop {
        let e = stream.message().await.unwrap().unwrap();
        if e.facts.iter().any(|f| matches!(&f.body, Some(Body::Turn(Turn { ended: Some(_), .. })))) {
            return e.seq;
        }
    };
    ended(&mut stream).await;
    post_hook(node.hooks, hook("UserPromptSubmit", json!({"prompt": "two"}))).await;
    let live = stream.message().await.unwrap().unwrap();
    // A stream that starts after a seq gets only what follows it.
    let mut later = c
        .stream_session(req(StreamSessionRequest {
            node_id: node_id.clone(),
            session_id: "s1".into(),
            after_seq: live.seq - 1,
            ..Default::default()
        }))
        .await
        .unwrap()
        .into_inner();
    assert_eq!(later.message().await.unwrap().unwrap().seq, live.seq - 1, "where it begins");
    assert_eq!(later.message().await.unwrap().unwrap().seq, live.seq);
    // One that has what an earlier reading of the records said is sent the last page anew.
    let other = StreamSessionRequest {
        node_id: node_id.clone(),
        session_id: "s1".into(),
        after_seq: live.seq,
        tail: 300,
        reading: Some(9),
        ..Default::default()
    };
    let mut anew = c.stream_session(req(other)).await.unwrap().into_inner();
    assert_eq!(anew.message().await.unwrap().unwrap().seq, 0);

    // Health history.
    let sample = HealthSample {
        time_ms: 1_000,
        metrics: vec![
            Metric { name: "cpu.util_pct".into(), value: 12.5 },
            Metric { name: "mem.used_bytes".into(), value: 2e9 },
        ],
    };
    node.outbox.health(sample.clone()).await;
    let samples = loop {
        let req_ = GetHealthRequest { node_id: node_id.clone(), since_ms: 0 };
        let s = c.get_health(req(req_)).await.unwrap().into_inner().samples;
        if !s.is_empty() {
            break s;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    };
    assert_eq!(samples, [sample]);

    // A phone registers its UnifiedPush endpoint; a bad one is refused.
    let up = ntfy_url.replace("/saarthi", "/up");
    let bad = RegisterPushRequest { endpoint: "not a url".into(), unregister: false };
    assert!(c.register_push(req(bad)).await.is_err());
    let register = RegisterPushRequest { endpoint: up.clone(), unregister: false };
    c.register_push(req(register)).await.unwrap();

    // A held request and the finished turn went to the topic, and the request to the phone.
    let held = json!({"hook_event_name": "PermissionRequest", "session_id": "s1",
                      "tool_name": "Bash", "tool_input": {"command": "make deploy"}});
    assert_eq!(post_hook(node.hooks, held.to_string()).await, "{}");
    let start = std::time::Instant::now();
    // Each push is on its way by itself, so in no order: the turn's may come to the phone too, or first.
    let to_phone = loop {
        assert!(start.elapsed() < Duration::from_secs(10), "{:?}", pushed.lock().unwrap());
        let got = pushed.lock().unwrap().clone();
        let phone = got.iter().filter(|(t, _)| t == "up").map(|(_, b)| serde_json::from_str(b).unwrap());
        let request = phone.into_iter().find(|p: &serde_json::Value| p["kind"] == "permission");
        let topic = [("test-node: turn finished", "/w/saarthi"), ("test-node: allow Bash?", "make deploy")];
        if let Some(request) = request
            && topic.iter().all(|(t, b)| got.contains(&(t.to_string(), b.to_string())))
        {
            break request;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    };
    assert_eq!((&to_phone["tool"], &to_phone["node_id"]), (&json!("Bash"), &json!(node_id)));

    // Holding the notifications stream (ADR-0075), the phone gets the request there and
    // nothing at its endpoint; let go, the endpoint gets them again.
    let mut stream = c.notifications(req(NotificationsRequest {})).await.unwrap().into_inner();
    tokio::time::sleep(Duration::from_millis(100)).await;
    pushed.lock().unwrap().clear();
    post_hook(node.hooks, held.to_string()).await;
    let first = loop {
        let n = tokio::time::timeout(Duration::from_secs(10), stream.message()).await.unwrap().unwrap().unwrap();
        if !n.push_json.is_empty() {
            break n;
        }
    };
    let on_stream: serde_json::Value = serde_json::from_str(&first.push_json).unwrap();
    assert_eq!((&on_stream["kind"], &on_stream["tool"]), (&json!("permission"), &json!("Bash")));
    tokio::time::sleep(Duration::from_millis(500)).await;
    assert!(pushed.lock().unwrap().iter().all(|(t, _)| t != "up"), "{:?}", pushed.lock().unwrap());
    drop(stream);
    tokio::time::sleep(Duration::from_millis(200)).await;
    pushed.lock().unwrap().clear();
    post_hook(node.hooks, held.to_string()).await;
    let start = std::time::Instant::now();
    while !pushed.lock().unwrap().iter().any(|(t, _)| t == "up") {
        assert!(start.elapsed() < Duration::from_secs(10), "{:?}", pushed.lock().unwrap());
        tokio::time::sleep(Duration::from_millis(20)).await;
    }

    // Unregistered, the phone gets nothing more.
    let unregister = RegisterPushRequest { endpoint: up, unregister: true };
    c.register_push(req(unregister)).await.unwrap();
    pushed.lock().unwrap().clear();
    post_hook(node.hooks, held.to_string()).await;
    tokio::time::sleep(Duration::from_millis(500)).await;
    assert!(pushed.lock().unwrap().iter().all(|(t, _)| t != "up"));
    hub.stop();
}

/// A held request reaches a client's endpoint and stream, and the ntfy topic as the owner,
/// only where the policies give `Notify` on its session (phase PHS-20261126-f3e51h item 10).
#[tokio::test(flavor = "multi_thread")]
async fn a_notification_goes_only_where_the_policies_let_it_be_heard() {
    let dir = tempfile::tempdir().unwrap();
    let (ntfy_url, pushed) = fake_ntfy().await;
    let (hub, addr) = HubProc::start_with(&dir.path().join("hub.db"), "127.0.0.1:0", Some(ntfy_url.clone()));
    let node = start_node(&addr, "t-node", dir.path(), Duration::from_millis(300)).await;
    let mut c = ControlServiceClient::connect(format!("http://{addr}")).await.unwrap();
    let start = json!({"hook_event_name": "UserPromptSubmit", "session_id": "s1", "cwd": "/w", "prompt": "go"});
    post_hook(node.hooks, start.to_string()).await;
    loop {
        let sessions = c.list_sessions(req(ListSessionsRequest::default())).await.unwrap().into_inner().sessions;
        if sessions.iter().any(|s| s.id == "s1") {
            break;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    let up = ntfy_url.replace("/saarthi", "/up");
    c.register_push(req(RegisterPushRequest { endpoint: up, unregister: false })).await.unwrap();
    let held = json!({"hook_event_name": "PermissionRequest", "session_id": "s1",
                      "tool_name": "Bash", "tool_input": {"command": "make deploy"}})
    .to_string();
    // Where the held request went: the topic, the phone's endpoint.
    let sent = |pushed: &Got| {
        let got = pushed.lock().unwrap();
        (
            got.iter().any(|(t, _)| t == "test-node: allow Bash?"),
            got.iter().any(|(t, b)| t == "up" && b.contains("make deploy")),
        )
    };
    let policies = c.clone();
    let only = async |id: &str, policy: &str| {
        let mut c = policies.clone();
        let listed = c.list_policies(req(ListPoliciesRequest {})).await.unwrap().into_inner();
        for p in listed.stored {
            c.delete_policy(req(DeletePolicyRequest { id: p.id })).await.unwrap();
        }
        c.set_policy(req(SetPolicyRequest { id: id.into(), text: policy.into() })).await.unwrap();
        pushed.lock().unwrap().clear();
        post_hook(node.hooks, held.clone()).await;
        tokio::time::sleep(Duration::from_millis(500)).await;
        sent(&pushed)
    };

    // The phone silenced: the owner's topic still has it.
    let phone =
        r#"forbid (principal == Saarthi::Client::"test-client", action == Saarthi::Action::"Notify", resource);"#;
    assert_eq!(only("quiet-phone", phone).await, (true, false));
    // The topic silenced: the phone still has it.
    let topic = r#"forbid (principal == Saarthi::Person::"owner", action == Saarthi::Action::"Notify", resource);"#;
    assert_eq!(only("quiet-topic", topic).await, (false, true));

    // Holding the stream, the phone gets nothing it may not hear, only the heartbeat.
    let mut stream = c.notifications(req(NotificationsRequest {})).await.unwrap().into_inner();
    assert_eq!(only("quiet-phone", phone).await, (true, false));
    let next = tokio::time::timeout(Duration::from_millis(300), stream.message()).await;
    assert!(next.is_err() || next.unwrap().unwrap().unwrap().push_json.is_empty());
    hub.stop();
}
