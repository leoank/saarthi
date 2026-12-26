//! Intervention end to end on loopback: a PermissionRequest posted to a real node's hook
//! endpoint is held, reaches a control client through the hub, and is answered by that
//! client's resolution; questions get their answers as `updatedInput`; an ignored request
//! falls through to the terminal; a hub restart keeps the held request open; a prompt
//! reaches the session's messaging socket; commands the node cannot carry out come back
//! refused, and an unknown client is turned away.

mod common;

use std::time::Duration;

use common::{HubProc, post_hook, req, start_node};
use saarthi_proto::control::v1::control_service_client::ControlServiceClient;
use saarthi_proto::control::v1::*;
use saarthi_proto::event::v1::{AnswerValue, Answers, PendingKind, ReleaseReason, Resolution, resolution};
use serde_json::{Value, json};
use tonic::transport::Channel;

const LONG_HOLD: Duration = Duration::from_secs(30);

async fn client(addr: &str) -> ControlServiceClient<Channel> {
    ControlServiceClient::connect(format!("http://{addr}")).await.unwrap()
}

fn permission(session: &str) -> String {
    json!({"hook_event_name": "PermissionRequest", "session_id": session, "cwd": "/w",
           "tool_name": "Bash", "tool_input": {"command": "make deploy"}})
    .to_string()
}

/// The open requests, once there are `n` of them.
async fn pending(c: &mut ControlServiceClient<Channel>, n: usize) -> Vec<PendingOnNode> {
    for _ in 0..200 {
        let p = c.list_pending(req(ListPendingRequest {})).await.unwrap().into_inner().pending;
        if p.len() == n {
            return p;
        }
        tokio::time::sleep(Duration::from_millis(25)).await;
    }
    panic!("never {n} open requests");
}

/// What a watcher is next told of a request.
async fn told(watch: &mut tonic::Streaming<Update>) -> String {
    loop {
        match watch.message().await.unwrap().unwrap().body.unwrap() {
            update::Body::Pending(p) => return format!("open {}", p.request.unwrap().id),
            update::Body::PendingClosed(c) => {
                let closed = c.closed.unwrap();
                return format!("{:?} {}", closed.reason(), closed.pending_id);
            }
            _ => {}
        }
    }
}

fn resolve(p: &PendingOnNode, decision: resolution::Decision) -> ResolveRequest {
    ResolveRequest {
        node_id: p.node_id.clone(),
        resolution: Some(Resolution { pending_id: p.request.as_ref().unwrap().id.clone(), decision: Some(decision) }),
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_client_allows_and_answers_what_the_node_holds() {
    let dir = tempfile::tempdir().unwrap();
    let (hub, addr) = HubProc::start(&dir.path().join("hub.db"), "127.0.0.1:0");
    let node = start_node(&addr, "t-node", dir.path(), LONG_HOLD).await;
    let mut c = client(&addr).await;
    let mut watch = c.watch(req(WatchRequest::default())).await.unwrap().into_inner();

    // A permission request: held until the client allows it.
    let hook = tokio::spawn(post_hook(node.hooks, permission("s1")));
    let open = pending(&mut c, 1).await;
    let request = open[0].request.clone().unwrap();
    assert_eq!((request.kind(), request.tool_name.as_str()), (PendingKind::Permission, "Bash"));
    assert!(!hook.is_finished(), "answered before the client decided");
    let allow = resolve(&open[0], resolution::Decision::Allow(Default::default()));
    let r = c.resolve(req(allow)).await.unwrap().into_inner();
    assert!(r.ok, "{}", r.error);
    let reply: Value = serde_json::from_str(&hook.await.unwrap()).unwrap();
    assert_eq!(reply["hookSpecificOutput"]["decision"], json!({"behavior": "allow"}));
    pending(&mut c, 0).await;

    // The watcher saw it open and close as resolved.
    let seen = [told(&mut watch).await, told(&mut watch).await];
    assert_eq!(seen, [format!("open {}", request.id), format!("{:?} {}", ReleaseReason::Resolved, request.id)]);

    // A question: answered with a label and a free-text answer.
    let question = json!({"hook_event_name": "PermissionRequest", "session_id": "s1",
        "tool_name": "AskUserQuestion", "tool_input": {"questions": [
            {"question": "Ship it?", "header": "Ship", "multiSelect": false,
             "options": [{"label": "yes"}, {"label": "no"}]}]}});
    let hook = tokio::spawn(post_hook(node.hooks, question.to_string()));
    let open = pending(&mut c, 1).await;
    assert_eq!(open[0].request.as_ref().unwrap().kind(), PendingKind::Question);
    let wrong = Answers { answers: [("Ship?".to_string(), AnswerValue { values: vec!["yes".into()] })].into() };
    let r = c.resolve(req(resolve(&open[0], resolution::Decision::Answers(wrong)))).await.unwrap().into_inner();
    assert!(!r.ok && r.error.contains("no answer"), "{}", r.error);
    let right =
        Answers { answers: [("Ship it?".to_string(), AnswerValue { values: vec!["after lunch".into()] })].into() };
    let r = c.resolve(req(resolve(&open[0], resolution::Decision::Answers(right)))).await.unwrap().into_inner();
    assert!(r.ok, "{}", r.error);
    let reply: Value = serde_json::from_str(&hook.await.unwrap()).unwrap();
    assert_eq!(reply["hookSpecificOutput"]["decision"]["updatedInput"]["answers"], json!({"Ship it?": "after lunch"}));

    // Commands the node cannot carry out yet are refused with a reason.
    let prompt = PromptRequest {
        node_id: open[0].node_id.clone(),
        session_id: "s1".into(),
        text: "hi".into(),
        queue: false,
        attachments: Vec::new(),
    };
    let r = c.prompt(req(prompt)).await.unwrap().into_inner();
    assert!(!r.ok && !r.error.is_empty());

    // An unknown client is turned away.
    let mut stranger = tonic::Request::new(ListPendingRequest {});
    stranger.metadata_mut().insert("authorization", "Bearer nope".parse().unwrap());
    let refused = c.list_pending(stranger).await.unwrap_err();
    assert_eq!(refused.code(), tonic::Code::Unauthenticated);
    hub.stop();
}

#[tokio::test(flavor = "multi_thread")]
async fn an_ignored_request_falls_through_and_a_held_one_survives_a_hub_restart() {
    let dir = tempfile::tempdir().unwrap();
    let db = dir.path().join("hub.db");
    let (hub, addr) = HubProc::start(&db, "127.0.0.1:0");
    let short = start_node(&addr, "t-node", dir.path(), Duration::from_millis(300)).await;
    let mut c = client(&addr).await;
    // The hold is shorter than a slow machine takes to link, and nothing would be held before.
    let linked = async {
        loop {
            let nodes = c.list_nodes(req(ListNodesRequest {})).await.unwrap().into_inner().nodes;
            if let [node] = nodes.as_slice() {
                return node.id.clone();
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    };
    let node_id = tokio::time::timeout(Duration::from_secs(10), linked).await.expect("the node links");

    // Nobody decides: the dialog is left to the terminal, and resolving it later fails.
    assert_eq!(post_hook(short.hooks, permission("s1")).await, "{}");
    let gone = pending(&mut c, 0).await;
    assert!(gone.is_empty());
    short.task.abort();

    // A request held across a hub restart is still open afterwards and can be denied.
    let node = start_node(&addr, "t-node", dir.path(), LONG_HOLD).await;
    let hook = tokio::spawn(post_hook(node.hooks, permission("s2")));
    pending(&mut c, 1).await;
    hub.stop();
    let (hub, _) = HubProc::start(&db, &addr);
    let mut c = client(&addr).await;
    let mut watch = c.watch(req(WatchRequest::default())).await.unwrap().into_inner();
    let open = pending(&mut c, 1).await;
    assert_eq!(open[0].node_id, node_id);
    let deny = resolution::Decision::Deny(saarthi_proto::event::v1::Deny { message: "use the staging target".into() });
    let mut answered = None;
    for _ in 0..100 {
        // Until the node has re-linked, the hub cannot reach it.
        match c.resolve(req(resolve(&open[0], deny.clone()))).await {
            Ok(r) => {
                answered = Some(r.into_inner());
                break;
            }
            Err(s) if s.code() == tonic::Code::Unavailable => tokio::time::sleep(Duration::from_millis(100)).await,
            Err(s) => panic!("{s}"),
        }
    }
    assert!(answered.unwrap().ok);
    let reply: Value = serde_json::from_str(&hook.await.unwrap()).unwrap();
    assert_eq!(
        reply["hookSpecificOutput"]["decision"],
        json!({"behavior": "deny", "message": "use the staging target"})
    );
    // The node said again that it holds it, which was no news.
    let id = &open[0].request.as_ref().unwrap().id;
    assert_eq!(told(&mut watch).await, format!("{:?} {id}", ReleaseReason::Resolved));
    hub.stop();
}

/// With the hub away nobody can answer but the terminal: a request held for a session there is
/// let go, and one that comes meanwhile is not held. A spawned session's waits for the hub,
/// having no terminal.
#[tokio::test(flavor = "multi_thread")]
async fn a_terminal_gets_its_dialogs_back_while_the_hub_is_away() {
    let dir = tempfile::tempdir().unwrap();
    let db = dir.path().join("hub.db");
    let (hub, addr) = HubProc::start(&db, "127.0.0.1:0");
    let node = start_node(&addr, "t-node", dir.path(), LONG_HOLD).await;
    let harness = node.sessions.harness().clone();
    node.sessions.add_spawned(harness, "spawned", std::process::id(), "/w", dir.path(), "", "", "", true).await;
    let mut c = client(&addr).await;
    let held = tokio::spawn(post_hook(node.hooks, permission("s1")));
    let spawned = tokio::spawn(post_hook(node.hooks, permission("spawned")));
    pending(&mut c, 2).await;

    hub.stop();
    let released = tokio::time::timeout(Duration::from_secs(15), held).await;
    assert_eq!(released.expect("still held with the hub away").unwrap(), "{}");
    let asked = std::time::Instant::now();
    assert_eq!(post_hook(node.hooks, permission("s1")).await, "{}");
    assert!(asked.elapsed() < Duration::from_secs(1), "held {:?} with the hub away", asked.elapsed());
    assert!(!spawned.is_finished(), "a spawned session has no terminal to answer at");

    // Back: only the spawned session's is open, and requests are held again.
    let (hub, _) = HubProc::start(&db, &addr);
    let mut c = client(&addr).await;
    let mut linked = false;
    while !linked {
        tokio::time::sleep(Duration::from_millis(50)).await;
        linked = c.list_nodes(req(ListNodesRequest {})).await.unwrap().into_inner().nodes[0].connected;
    }
    let open = pending(&mut c, 1).await;
    assert_eq!(open[0].request.as_ref().unwrap().session_id, "spawned");
    let back = std::time::Instant::now();
    // The hub lists the node as linked a moment before the node has heard so, and one asked in
    // between is let go as before: ask until one is held.
    let again = loop {
        let mut asked = tokio::spawn(post_hook(node.hooks, permission("s1")));
        if tokio::time::timeout(Duration::from_millis(200), &mut asked).await.is_err() {
            break asked;
        }
        assert!(back.elapsed() < Duration::from_secs(10), "not held with the hub back");
    };
    pending(&mut c, 2).await;
    assert!(!again.is_finished());
    hub.stop();
}

/// What was asked and answered at the machine while the hub was away is on its record once it is back, with who
/// answered and how: a request that was open when the hub went, and one that it never heard of.
#[tokio::test(flavor = "multi_thread")]
async fn what_was_answered_while_the_hub_was_away_is_on_its_record() {
    use saarthi_proto::control::v2::{EventsRequest, Filter, ListRequest, sessions_client::SessionsClient};
    use saarthi_proto::event::v2::{CloseReason, fact::Body};
    use tokio_stream::StreamExt;
    let dir = tempfile::tempdir().unwrap();
    let db = dir.path().join("hub.db");
    let (hub, addr) = HubProc::start(&db, "127.0.0.1:0");
    let node = start_node(&addr, "t-node", dir.path(), LONG_HOLD).await;
    for id in ["before", "meanwhile"] {
        let harness = node.sessions.harness().clone();
        node.sessions.add_spawned(harness, id, std::process::id(), "/w", dir.path(), "", "", "", true).await;
    }
    let mut c = client(&addr).await;
    let mut hooks = vec![tokio::spawn(post_hook(node.hooks, permission("before")))];
    pending(&mut c, 1).await;
    hub.stop();
    hooks.push(tokio::spawn(post_hook(node.hooks, permission("meanwhile"))));
    let held = async {
        loop {
            let held = node.pending.snapshot().await;
            if held.len() == 2 {
                return held;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    };
    let held = tokio::time::timeout(Duration::from_secs(10), held).await.expect("both are held");
    let asked_ms = held.iter().find(|p| p.session_id == "meanwhile").unwrap().created_ms;
    for p in held {
        let decision = match p.session_id.as_str() {
            "before" => resolution::Decision::Allow(Default::default()),
            _ => resolution::Decision::Deny(Default::default()),
        };
        node.pending.resolve(&Resolution { pending_id: p.id, decision: Some(decision) }, "rogue").await.unwrap();
    }
    for hook in hooks {
        assert!(hook.await.unwrap().contains("behavior"));
    }

    let (hub, _) = HubProc::start(&db, &addr);
    let mut c = SessionsClient::connect(format!("http://{addr}")).await.unwrap();
    for (own, decision, times) in [("before", "allow", 1), ("meanwhile", "deny", 1)] {
        let closed = async {
            loop {
                let list = ListRequest { filter: Some(Filter::default()), ..Default::default() };
                let found = c.list(req(list)).await.unwrap().into_inner().found;
                let session = found.into_iter().filter_map(|f| f.session).find(|s| s.harness_session == own);
                let (mut asked, mut last) = (Vec::new(), None);
                if let Some(s) = session {
                    let all = EventsRequest { session: s.id, ..Default::default() };
                    let mut events = c.events(req(all)).await.unwrap().into_inner();
                    while let Some(e) = events.next().await {
                        let e = e.unwrap();
                        for f in e.facts {
                            match f.body {
                                Some(Body::Request(r)) => asked.push((r.tool, e.time_ms)),
                                Some(Body::Closed(c)) => last = Some(c),
                                _ => {}
                            }
                        }
                    }
                }
                if let Some(c) = last.filter(|c| c.reason() != CloseReason::Unspecified) {
                    return (asked, c);
                }
                tokio::time::sleep(Duration::from_millis(50)).await;
            }
        };
        let (asked, last) = tokio::time::timeout(Duration::from_secs(20), closed).await.expect(own);
        assert_eq!(
            (last.reason(), last.by.as_str(), &*last.decision),
            (CloseReason::Resolved, "client:rogue", decision)
        );
        assert_eq!(asked.len(), times, "{own}: {asked:?}");
        assert!(own == "before" || asked == [("Bash".to_string(), asked_ms)], "{asked:?}");
    }
    hub.stop();
}

/// What answers at the machine itself asks the node how its hub stands: here once it is linked, away as soon as it is
/// not, and whether it is there and takes the node no more.
#[tokio::test(flavor = "multi_thread")]
async fn a_node_knows_how_its_hub_stands() {
    use saarthi_node::outbox::Hub;
    let dir = tempfile::tempdir().unwrap();
    let db = dir.path().join("hub.db");
    let (hub, addr) = HubProc::start(&db, "127.0.0.1:0");
    let node = start_node(&addr, "t-node", dir.path(), LONG_HOLD).await;
    let mut stands = node.outbox.hub();
    let soon = Duration::from_secs(10);
    tokio::time::timeout(soon, stands.wait_for(|h| *h == Hub::Here)).await.expect("it links").unwrap();
    hub.stop();
    let away = tokio::time::timeout(soon, stands.wait_for(|h| *h != Hub::Here)).await.expect("it hears of it");
    let Hub::Away { since_ms, refused: false } = *away.unwrap() else { panic!("not refused") };
    // The time of the first word stays through each attempt that fails.
    tokio::time::sleep(Duration::from_millis(1500)).await;
    assert_eq!(*stands.borrow(), Hub::Away { since_ms, refused: false });
    let (hub, _) = HubProc::start(&db, &addr);
    tokio::time::timeout(soon, stands.wait_for(|h| *h == Hub::Here)).await.expect("it is back").unwrap();

    let other = start_node(&addr, "t-nobody", dir.path(), LONG_HOLD).await;
    let mut stands = other.outbox.hub();
    let refused = |h: &Hub| matches!(h, Hub::Away { refused: true, .. });
    tokio::time::timeout(soon, stands.wait_for(refused)).await.expect("it is told").unwrap();
    hub.stop();
}

#[tokio::test(flavor = "multi_thread")]
async fn a_prompt_reaches_the_sessions_messaging_socket() {
    use tokio::io::AsyncReadExt;
    let dir = tempfile::tempdir().unwrap();
    let (hub, addr) = HubProc::start(&dir.path().join("hub.db"), "127.0.0.1:0");
    let node = start_node(&addr, "t-node", dir.path(), LONG_HOLD).await;
    let socket = dir.path().join("s.sock");
    let listener = tokio::net::UnixListener::bind(&socket).unwrap();
    let hook = json!({"hook_event_name": "UserPromptSubmit", "session_id": "s1", "cwd": "/w",
                      "permission_mode": "bypassPermissions"});
    node.sessions.apply_hook(&hook).await;
    let record = saarthi_node::registry::Record {
        pid: std::process::id(),
        session_id: "s1".into(),
        cwd: "/w".into(),
        started_at: 1,
        status: "idle".into(),
        messaging_socket_path: socket.to_string_lossy().into_owned(),
        claude_dir: None,
        profile: String::new(),
    };
    node.sessions.apply_registry(&[record]).await;

    let mut c = client(&addr).await;
    let mut nodes = Vec::new();
    while !nodes.first().is_some_and(|n: &Node| n.connected) {
        tokio::time::sleep(Duration::from_millis(20)).await;
        nodes = c.list_nodes(req(ListNodesRequest {})).await.unwrap().into_inner().nodes;
    }
    // Found after the node had begun to register, the session follows its registration.
    common::own_id(&mut c, "s1").await;
    let prompt = PromptRequest {
        node_id: nodes[0].id.clone(),
        session_id: "s1".into(),
        text: "now run the linter".into(),
        queue: false,
        attachments: Vec::new(),
    };
    let r = c.prompt(req(prompt)).await.unwrap().into_inner();
    assert!(r.ok, "{}", r.error);
    assert!(r.note.contains("approved at the terminal"), "{}", r.note);
    let (mut conn, _) = listener.accept().await.unwrap();
    let mut text = String::new();
    conn.read_to_string(&mut text).await.unwrap();
    let line: Value = serde_json::from_str(text.trim()).unwrap();
    assert_eq!(line["message"]["content"], "now run the linter");
    assert_eq!(line["session_id"], "s1");
    hub.stop();
}
