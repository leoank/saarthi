//! A session the hub has as live that its node no longer has, because the node's machine
//! rebooted or its disk was wiped, ends when the node registers again, so it can be resumed;
//! one the node still runs stays live.

mod common;

use std::time::Duration;

use common::{HubProc, req, start_node};
use saarthi_proto::control::v1::control_service_client::ControlServiceClient;
use saarthi_proto::control::v1::{DeleteSessionRequest, ListSessionsRequest};
use saarthi_proto::event::v1::Session;
use saarthi_proto::node::v2::node_service_client::NodeServiceClient;
use saarthi_proto::node::v2::{NodeMessage, Register, hub_message, node_message::Body};

fn record(id: &str) -> saarthi_node::registry::Record {
    saarthi_node::registry::Record {
        pid: std::process::id(),
        session_id: id.into(),
        cwd: "/w".into(),
        started_at: 1,
        status: "idle".into(),
        messaging_socket_path: String::new(),
        claude_dir: None,
        profile: String::new(),
    }
}

async fn session(addr: &str, id: &str, ended: bool) -> Session {
    let mut c = ControlServiceClient::connect(format!("http://{addr}")).await.unwrap();
    for _ in 0..250 {
        let all = c
            .list_sessions(req(ListSessionsRequest {
                node_id: String::new(),
                include_ended: true,
                ..Default::default()
            }))
            .await
            .unwrap()
            .into_inner()
            .sessions;
        if let Some(s) = all.into_iter().find(|s| s.id == id && s.ended_ms.is_some() == ended) {
            return s;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    panic!("session {id} never showed with ended={ended}");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_session_the_node_lost_ends_when_it_registers_again() {
    let dir = tempfile::tempdir().unwrap();
    let (hub, addr) = HubProc::start(&dir.path().join("hub.db"), "127.0.0.1:0");
    let claude_dir = dir.path().join(".claude");

    let node = start_node(&addr, "t-node", &claude_dir, Duration::from_secs(30)).await;
    node.sessions.apply_registry(&[record("lost"), record("kept")]).await;
    session(&addr, "lost", false).await;
    session(&addr, "kept", false).await;
    node.task.abort();

    // The machine comes back: its node runs "kept" still, and knows nothing of "lost".
    let again = start_node(&addr, "t-node", &claude_dir, Duration::from_secs(30)).await;
    again.sessions.apply_registry(&[record("kept")]).await;
    let lost = session(&addr, "lost", true).await;
    assert!(lost.ended_ms.unwrap() > 0);
    // "kept" was reported after the registration, so it may end and come back; it ends live.
    tokio::time::sleep(Duration::from_millis(300)).await;
    session(&addr, "kept", false).await;
    hub.stop();
}

/// What a node's older stream still holds is older than its registration on a new one, and is not taken.
#[tokio::test(flavor = "multi_thread")]
async fn nothing_of_a_node_s_older_link_is_taken_once_it_registers_again() {
    let dir = tempfile::tempdir().unwrap();
    let (hub, addr) = HubProc::start(&dir.path().join("hub.db"), "127.0.0.1:0");
    let lost = Session {
        id: "lost".into(),
        harness: "claude-code".into(),
        harness_session: "lost".into(),
        started_ms: 1,
        ..Default::default()
    };
    let link = async |sessions: Vec<Session>| {
        let mut c = NodeServiceClient::connect(format!("http://{addr}")).await.unwrap();
        let (tx, rx) = tokio::sync::mpsc::channel(8);
        let register = Register { name: "test-node".into(), sessions, ..Default::default() };
        tx.send(NodeMessage { body: Some(Body::Register(register)) }).await.unwrap();
        let mut request = tonic::Request::new(tokio_stream::wrappers::ReceiverStream::new(rx));
        request.metadata_mut().insert("authorization", "Bearer t-node".parse().unwrap());
        let mut answers = c.link(request).await.unwrap().into_inner();
        assert!(matches!(answers.message().await.unwrap().unwrap().body, Some(hub_message::Body::Registered(_))));
        (tx, answers)
    };
    let (older, _older) = link(vec![lost.clone()]).await;
    session(&addr, "lost", false).await;
    let _newer = link(Vec::new()).await;
    session(&addr, "lost", true).await;
    let _ = older.send(NodeMessage { body: Some(Body::Session(lost)) }).await;
    tokio::time::sleep(Duration::from_millis(300)).await;
    session(&addr, "lost", true).await;
    hub.stop();
}

/// Who decided a request is said with its end, though the node's word that it did as it was told comes after that: a
/// watch says each change once.
#[tokio::test(flavor = "multi_thread")]
async fn a_request_that_is_closed_says_who_decided_it_whatever_its_node_says_first() {
    use saarthi_proto::control::v2::{
        self, requests_client::RequestsClient, resolve_request, update, watch_client::WatchClient,
    };
    use saarthi_proto::event::v1::{PendingClosed, PendingKind, PendingRequest, ReleaseReason};
    use saarthi_proto::node::v2::CommandResult;
    let dir = tempfile::tempdir().unwrap();
    let (hub, addr) = HubProc::start(&dir.path().join("hub.db"), "127.0.0.1:0");
    let s = Session {
        id: "s1".into(),
        harness: "claude-code".into(),
        harness_session: "s1".into(),
        started_ms: 1,
        ..Default::default()
    };
    let mut c = NodeServiceClient::connect(format!("http://{addr}")).await.unwrap();
    let (tx, rx) = tokio::sync::mpsc::channel(8);
    let say = async |body| tx.send(NodeMessage { body: Some(body) }).await.unwrap();
    say(Body::Register(Register { name: "test-node".into(), sessions: vec![s], ..Default::default() })).await;
    let mut request = tonic::Request::new(tokio_stream::wrappers::ReceiverStream::new(rx));
    request.metadata_mut().insert("authorization", "Bearer t-node".parse().unwrap());
    let mut asked = c.link(request).await.unwrap().into_inner();
    session(&addr, "s1", false).await;
    let watch = WatchClient::connect(format!("http://{addr}")).await.unwrap().watch(req(Default::default())).await;
    let mut watch = watch.unwrap().into_inner();
    let kind = PendingKind::Permission.into();
    let p = PendingRequest { id: "r1".into(), session_id: "s1".into(), kind, created_ms: 1, ..Default::default() };
    say(Body::Pending(p)).await;
    let mut told = async || watch.message().await.unwrap().unwrap().body.unwrap();
    while !matches!(told().await, update::Body::Request(_)) {}
    let decide = v2::ResolveRequest {
        which: Some(resolve_request::Which::Request("r1".into())),
        decision: Some(resolve_request::Decision::Deny(Default::default())),
    };
    let mut requests = RequestsClient::connect(format!("http://{addr}")).await.unwrap();
    let decided = tokio::spawn(async move { requests.resolve(req(decide)).await });
    let command = loop {
        if let Some(hub_message::Body::Command(cmd)) = asked.message().await.unwrap().unwrap().body {
            break cmd;
        }
    };
    let closed = PendingClosed {
        pending_id: "r1".into(),
        reason: ReleaseReason::Resolved.into(),
        by: command.by,
        decision: "deny".into(),
    };
    say(Body::PendingClosed(closed)).await;
    let closed = loop {
        if let update::Body::Closed(c) = told().await {
            break c;
        }
    };
    assert!(closed.by.ends_with("test-client") && closed.decision == "deny", "{closed:?}");
    say(Body::CommandResult(CommandResult { command_id: command.id, ok: true, ..Default::default() })).await;
    decided.await.unwrap().unwrap();
    hub.stop();
}

/// A node that was restarted knows no more of what it was at: it is asked again as soon as it is back, by the same
/// command, and whoever waits for a start is told then and not when the time for a slow one is over.
#[tokio::test(flavor = "multi_thread")]
async fn what_a_node_was_asked_for_is_asked_again_over_its_new_link() {
    use saarthi_proto::control::v2::{StartRequest, sessions_client::SessionsClient};
    use saarthi_proto::node::v2::{Command, CommandResult};
    let dir = tempfile::tempdir().unwrap();
    let (hub, addr) = HubProc::start(&dir.path().join("hub.db"), "127.0.0.1:0");
    let link = async || {
        let mut c = NodeServiceClient::connect(format!("http://{addr}")).await.unwrap();
        let (tx, rx) = tokio::sync::mpsc::channel(8);
        let register = Register { name: "test-node".into(), ..Default::default() };
        tx.send(NodeMessage { body: Some(Body::Register(register)) }).await.unwrap();
        let mut request = tonic::Request::new(tokio_stream::wrappers::ReceiverStream::new(rx));
        request.metadata_mut().insert("authorization", "Bearer t-node".parse().unwrap());
        (tx, c.link(request).await.unwrap().into_inner())
    };
    let asked = async |commands: &mut tonic::Streaming<_>| -> Command {
        loop {
            let message: saarthi_proto::node::v2::HubMessage = commands.message().await.unwrap().unwrap();
            if let Some(hub_message::Body::Command(cmd)) = message.body {
                return cmd;
            }
        }
    };
    let (tx, mut commands) = link().await;
    let registered = commands.message().await.unwrap().unwrap();
    assert!(matches!(registered.body, Some(hub_message::Body::Registered(_))));
    let mut c = SessionsClient::connect(format!("http://{addr}")).await.unwrap();
    let start =
        StartRequest { request_id: "r".into(), node: "test-node".into(), cwd: "/w".into(), ..Default::default() };
    let started = tokio::spawn(async move { c.start(req(start)).await });
    let first = asked(&mut commands).await;
    drop((tx, commands));
    let (tx, mut commands) = link().await;
    let again = tokio::time::timeout(Duration::from_secs(8), asked(&mut commands)).await.expect("not asked again");
    assert_eq!((&again.id, first.again, again.again), (&first.id, false, true));
    let done = CommandResult { command_id: again.id, ok: true, ..Default::default() };
    tx.send(NodeMessage { body: Some(Body::CommandResult(done)) }).await.unwrap();
    assert_eq!(started.await.unwrap().unwrap().into_inner().session, first.session_id);
    hub.stop();
}

/// Whose account a session runs under is the hub's to know: who watches is told of it with the node's first word of the
/// session, and when it goes on under another, though the node says nothing of that.
#[tokio::test(flavor = "multi_thread")]
async fn the_account_of_a_session_is_told_of_with_its_start() {
    use saarthi_hub::{accounts::Accounts, config::Config};
    use saarthi_proto::control::v2::{
        ResumeRequest, StartRequest, sessions_client::SessionsClient, update, watch_client::WatchClient,
    };
    use saarthi_proto::node::v2::CommandResult;
    let dir = tempfile::tempdir().unwrap();
    let accounts = Accounts::parse("work t-work\nhome t-home\n").unwrap();
    let cfg = Config { accounts, ..common::config(&dir.path().join("hub.db")) };
    let (hub, addr) = HubProc::start_as(cfg, "127.0.0.1:0", None);
    let mut c = NodeServiceClient::connect(format!("http://{addr}")).await.unwrap();
    let (tx, rx) = tokio::sync::mpsc::channel(8);
    let say = async |body| tx.send(NodeMessage { body: Some(body) }).await.unwrap();
    say(Body::Register(Register { name: "test-node".into(), ..Default::default() })).await;
    let mut request = tonic::Request::new(tokio_stream::wrappers::ReceiverStream::new(rx));
    request.metadata_mut().insert("authorization", "Bearer t-node".parse().unwrap());
    let mut commands = c.link(request).await.unwrap().into_inner();
    let told = |within: &'static str, mut watch: tonic::Streaming<saarthi_proto::control::v2::Update>| async move {
        let session = async {
            loop {
                if let update::Body::Session(s) = watch.message().await.unwrap().unwrap().body.unwrap() {
                    break s;
                }
            }
        };
        let s = tokio::time::timeout(Duration::from_secs(5), session).await.expect(within);
        (s, watch)
    };
    let watch = WatchClient::connect(format!("http://{addr}")).await.unwrap().watch(req(Default::default())).await;
    let watch = watch.unwrap().into_inner();
    let mut sessions = SessionsClient::connect(format!("http://{addr}")).await.unwrap();
    while commands.message().await.unwrap().unwrap().body.is_none() {}
    let start =
        StartRequest { node: "test-node".into(), cwd: "/w".into(), account: "work".into(), ..Default::default() };
    let mut c = sessions.clone();
    let started = tokio::spawn(async move { c.start(req(start)).await });
    let mut asked = async || loop {
        if let Some(hub_message::Body::Command(cmd)) = commands.message().await.unwrap().unwrap().body {
            break cmd;
        }
    };
    let command = asked().await;
    let s = Session {
        id: command.session_id.clone(),
        harness: "claude-code".into(),
        harness_session: "own".into(),
        cwd: "/w".into(),
        started_ms: 1,
        ..Default::default()
    };
    say(Body::Session(s.clone())).await;
    let (told_of, watch) = told("the session", watch).await;
    assert_eq!((told_of.id, told_of.account.as_str()), (command.session_id.clone(), "work"));
    say(Body::Session(Session { ended_ms: Some(2), ..s.clone() })).await;
    let done = |id| Body::CommandResult(CommandResult { command_id: id, ok: true, ..Default::default() });
    say(done(command.id)).await;
    started.await.unwrap().unwrap();
    let (mut told_of, mut watch) = told("its end", watch).await;
    while told_of.ended_ms == 0 {
        (told_of, watch) = told("its end", watch).await;
    }
    let on = ResumeRequest { session: command.session_id, account: "home".into(), ..Default::default() };
    let resumed = tokio::spawn(async move { sessions.resume(req(on)).await });
    let command = asked().await;
    say(Body::Session(s)).await;
    say(done(command.id)).await;
    resumed.await.unwrap().unwrap();
    while told_of.account != "home" {
        (told_of, watch) = told("its other account", watch).await;
    }
    assert!(told_of.ended_ms == 0);
    hub.stop();
}

/// A session has one id for good: a node that lost its state calls it by a new one, and is told.
#[tokio::test(flavor = "multi_thread")]
async fn a_node_that_lost_its_state_learns_its_sessions_ids_back() {
    let dir = tempfile::tempdir().unwrap();
    let (hub, addr) = HubProc::start(&dir.path().join("hub.db"), "127.0.0.1:0");
    let mut c = ControlServiceClient::connect(format!("http://{addr}")).await.unwrap();
    let claude_dir = dir.path().join(".claude");
    let start = || start_node(&addr, "t-node", &claude_dir, Duration::from_secs(30));
    let mut before: Vec<(String, String)> = Vec::new();
    for _ in 0..2 {
        // Its ids are kept nowhere here, so each start makes its own.
        let node = start().await;
        node.sessions.apply_registry(&[record("found"), record("gone")]).await;
        node.sessions
            .apply_hook(&serde_json::json!({"session_id": "found", "hook_event_name": "UserPromptSubmit"}))
            .await;
        let mut ids = Vec::new();
        for own in ["found", "gone"] {
            let id = loop {
                let all = ListSessionsRequest { include_ended: true, ..Default::default() };
                let all = c.list_sessions(req(all)).await.unwrap().into_inner().sessions;
                assert!(all.len() <= 2, "{all:?}");
                match all.into_iter().find(|s| s.harness_session == own && s.ended_ms.is_none()) {
                    Some(s) if node.outbox.ids().id(own) == s.id => break s.id,
                    _ => tokio::time::sleep(Duration::from_millis(20)).await,
                }
            };
            assert!(id.starts_with("s_"), "{id}");
            ids.push((own.to_string(), id));
        }
        assert!(before.is_empty() || before == ids, "{before:?} {ids:?}");
        before = ids;
        node.task.abort();
    }
    // Deleted, it stays deleted though a node finds it again under yet another id.
    let node = start().await;
    let ended = session(&addr, &before[1].1, true).await;
    let delete = DeleteSessionRequest { node_id: ended.node_id, session_id: ended.id };
    assert!(c.delete_session(req(delete)).await.unwrap().into_inner().ok);
    node.sessions.apply_registry(&[record("found"), record("gone")]).await;
    session(&addr, &before[0].1, false).await;
    tokio::time::sleep(Duration::from_millis(200)).await;
    let all = ListSessionsRequest { include_ended: true, ..Default::default() };
    let all = c.list_sessions(req(all)).await.unwrap().into_inner().sessions;
    assert_eq!(all.iter().map(|s| s.id.as_str()).collect::<Vec<_>>(), [before[0].1.as_str()]);
    hub.stop();
}

#[tokio::test(flavor = "multi_thread")]
async fn killing_a_session_its_node_no_longer_runs_ends_it() {
    let dir = tempfile::tempdir().unwrap();
    let db_path = dir.path().join("hub.db");
    let (hub, addr) = HubProc::start(&db_path, "127.0.0.1:0");
    let _node = start_node(&addr, "t-node", &dir.path().join(".claude"), Duration::from_secs(30)).await;
    let mut c = ControlServiceClient::connect(format!("http://{addr}")).await.unwrap();
    let node_id = loop {
        let nodes =
            c.list_nodes(req(saarthi_proto::control::v1::ListNodesRequest {})).await.unwrap().into_inner().nodes;
        if let Some(n) = nodes.into_iter().find(|n| n.connected) {
            break n.id;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    };
    // The hub has it live, as after a node restarted on 0.12.0 or older.
    let db = saarthi_hub::db::Db::open(&db_path).await.unwrap();
    let ghost = Session { id: "ghost".into(), cwd: "/w".into(), started_ms: 1, pid: 99, ..Default::default() };
    db.store_session(&node_id, &ghost).await.unwrap();
    session(&addr, "ghost", false).await;

    let kill = saarthi_proto::control::v1::KillRequest { node_id: node_id.clone(), session_id: "ghost".into() };
    let r = c.kill(req(kill)).await.unwrap().into_inner();
    assert!(r.ok, "{}", r.error);
    assert!(r.note.contains("not running"), "{}", r.note);
    session(&addr, "ghost", true).await;
    hub.stop();
}

#[tokio::test(flavor = "multi_thread")]
async fn a_session_carries_its_title_and_branch_from_its_transcript() {
    let dir = tempfile::tempdir().unwrap();
    let (hub, addr) = HubProc::start(&dir.path().join("hub.db"), "127.0.0.1:0");
    let claude_dir = dir.path().join(".claude");
    let node = start_node(&addr, "t-node", &claude_dir, Duration::from_secs(30)).await;
    let transcript = saarthi_node::sessions::transcript_path(&claude_dir, "/w", "titled");
    std::fs::create_dir_all(transcript.parent().unwrap()).unwrap();
    std::fs::write(
        &transcript,
        concat!(
            // Resumed from "earlier": its lines come first, under its id.
            r#"{"type":"user","uuid":"u0","sessionId":"earlier","message":{"role":"user","content":"before"}}"#, "\n",
            r#"{"type":"user","uuid":"u1","gitBranch":"feat/parser","message":{"role":"user","content":"fix it"}}"#, "\n",
            r#"{"type":"ai-title","aiTitle":"Fix the parser","sessionId":"titled"}"#, "\n",
            r#"{"type":"agent-name","agentName":"Parser rework","sessionId":"titled"}"#, "\n",
            r#"{"type":"assistant","uuid":"a1","message":{"id":"m1","role":"assistant","content":[{"type":"text","text":"Fixed it:\n the parser   now handles tabs."}]}}"#, "\n",
        ),
    )
    .unwrap();
    node.sessions.apply_registry(&[record("titled")]).await;
    let mut s = session(&addr, "titled", false).await;
    for _ in 0..250 {
        if !s.title.is_empty() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
        s = session(&addr, "titled", false).await;
    }
    assert_eq!(
        (s.title.as_str(), s.title_source.as_str(), s.git_branch.as_str()),
        ("Parser rework", "name", "feat/parser")
    );
    assert_eq!(s.last_reply, "Fixed it: the parser now handles tabs.");
    assert_eq!(s.parent_id, "earlier");
    // Search finds it by a word of the reply, once the index has caught up (ADR-0063).
    let mut c = ControlServiceClient::connect(format!("http://{addr}")).await.unwrap();
    let mut hits = Vec::new();
    for _ in 0..250 {
        let q = saarthi_proto::control::v1::SearchRequest {
            query: "handles ta".into(),
            node_id: String::new(),
            limit: 0,
            ..Default::default()
        };
        hits = c.search(req(q)).await.unwrap().into_inner().hits;
        if !hits.is_empty() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    assert_eq!(hits.len(), 1, "never found by search");
    assert_eq!(hits[0].session.as_ref().unwrap().id, "titled");
    assert!(hits[0].snippet.contains("handles tabs"), "{}", hits[0].snippet);
    // What the hub holds of it, for About this session.
    let about = c
        .session_about(req(saarthi_proto::control::v1::SessionAboutRequest {
            node_id: s.node_id.clone(),
            session_id: "titled".into(),
        }))
        .await
        .unwrap()
        .into_inner();
    assert!(about.transcript_lines >= 3 && about.events >= about.transcript_lines && about.bytes > 100, "{about:?}");
    assert!(about.first_ms > 0 && about.last_ms >= about.first_ms);
    // The node's next report of the session, without a title, keeps the hub's.
    let mut busy = record("titled");
    busy.status = "busy".into();
    node.sessions.apply_registry(&[busy]).await;
    tokio::time::sleep(Duration::from_millis(200)).await;
    assert_eq!(session(&addr, "titled", false).await.title, "Parser rework");
    hub.stop();
}

/// A session in a sandbox may put a link in its own directory to what it cannot read. Followed by the node, which can, it
/// would be on the hub as the session's own lines, and come back to it with a resume, which writes there what the hub has.
#[tokio::test(flavor = "multi_thread")]
async fn what_a_link_in_a_sandboxed_sessions_directory_leads_to_does_not_come_back_to_it() {
    use std::os::unix::fs::symlink;
    let dir = tempfile::tempdir().unwrap();
    let (hub, addr) = HubProc::start(&dir.path().join("hub.db"), "127.0.0.1:0");
    let node = start_node(&addr, "t-node", &dir.path().join(".claude"), Duration::from_secs(30)).await;
    let line = |uuid: &str, text: &str| {
        let message = serde_json::json!({"role": "user", "content": text});
        serde_json::json!({"type": "user", "uuid": uuid, "message": message}).to_string() + "\n"
    };
    let anothers = dir.path().join("another.jsonl");
    std::fs::write(&anothers, line("x1", "a secret of another") + &line("x2", "and more of it")).unwrap();
    let id = "0a1b2c3d-4e5f-4789-8abc-def012345678";
    let config = dir.path().join("box/s/0a1b2c3d4e5f4789/claude");
    let own = saarthi_node::sessions::transcript_path(&config, "/w", id);
    let beside = own.with_extension("");
    std::fs::create_dir_all(beside.join("subagents")).unwrap();
    std::fs::write(&own, line("o1", "its own")).unwrap();
    let harness = node.sessions.harness().clone();
    node.sessions.add_spawned(harness, id, std::process::id(), "/w", &config, "", "", "", true).await;

    let api = saarthi_node::hub_client::HubClient::new(format!("http://{addr}").into(), "t-node".into());
    let on_the_hub = async || {
        let mut copy = Vec::new();
        let _ = api.transcript_of(&node.outbox.ids().id(id), &mut copy).await;
        String::from_utf8(copy).unwrap()
    };
    let has = async |text: &str| {
        for _ in 0..500 {
            if on_the_hub().await.contains(text) {
                return;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        panic!("the hub never had {text:?}");
    };
    has("its own").await;
    // An agent's lines, by a link and by another name of the same file; the folder of them; and the transcript itself.
    symlink(&anothers, beside.join("subagents/agent-a.jsonl")).unwrap();
    std::fs::hard_link(&anothers, beside.join("subagents/agent-b.jsonl")).unwrap();
    std::fs::write(beside.join("subagents/agent-c.jsonl"), line("c1", "of its own agent")).unwrap();
    has("of its own agent").await;
    std::fs::remove_dir_all(beside.join("subagents")).unwrap();
    std::fs::rename(&anothers, dir.path().join("agent-d.jsonl")).unwrap();
    symlink(dir.path(), beside.join("subagents")).unwrap();
    std::fs::remove_file(&own).unwrap();
    symlink(dir.path().join("agent-d.jsonl"), &own).unwrap();
    tokio::time::sleep(Duration::from_millis(500)).await;
    // It is read still, once it is a file of its own again.
    std::fs::remove_file(&own).unwrap();
    std::fs::write(&own, line("o1", "its own") + &line("o2", "and it goes on")).unwrap();
    has("and it goes on").await;
    let all = on_the_hub().await;
    assert!(!all.contains("another") && !all.contains("more of it"), "{all}");
    hub.stop();
}

/// Both are killed as the node has begun a session and told nobody: it finds the session again by its transcript, which
/// says neither whose account it ran under nor in what. The start's own record does, for a session and for a fork of it,
/// so whoever goes on with it is asked for nothing.
#[tokio::test(flavor = "multi_thread")]
async fn what_a_session_was_started_under_outlives_a_node_that_never_said() {
    use saarthi_hub::{accounts::Accounts, config::Config};
    use saarthi_proto::control::v2::{From, ResumeRequest, StartRequest, sessions_client::SessionsClient};
    use saarthi_proto::node::v2::{Command, CommandResult, HubMessage, command::Action};
    let dir = tempfile::tempdir().unwrap();
    let cfg =
        || Config { accounts: Accounts::parse("work t-work\n").unwrap(), ..common::config(&dir.path().join("hub.db")) };
    let link = async |addr: &str, sessions: Vec<Session>| {
        let mut c = NodeServiceClient::connect(format!("http://{addr}")).await.unwrap();
        let (tx, rx) = tokio::sync::mpsc::channel(8);
        let register = Register { name: "test-node".into(), sessions, ..Default::default() };
        tx.send(NodeMessage { body: Some(Body::Register(register)) }).await.unwrap();
        let mut request = tonic::Request::new(tokio_stream::wrappers::ReceiverStream::new(rx));
        request.metadata_mut().insert("authorization", "Bearer t-node".parse().unwrap());
        let mut down = c.link(request).await.unwrap().into_inner();
        assert!(matches!(down.message().await.unwrap().unwrap().body, Some(hub_message::Body::Registered(_))));
        (tx, down)
    };
    // The start, fork or resume that is asked for; the memory of the project of what is forked is not to be had.
    let asked = async |tx: &tokio::sync::mpsc::Sender<_>, down: &mut tonic::Streaming<HubMessage>| -> Command {
        loop {
            let Some(hub_message::Body::Command(cmd)) = down.message().await.unwrap().unwrap().body else { continue };
            if !matches!(cmd.action, Some(Action::ReadMemory(_))) {
                return cmd;
            }
            let none = CommandResult { command_id: cmd.id, error: "none".into(), ..Default::default() };
            tx.send(NodeMessage { body: Some(Body::CommandResult(none)) }).await.unwrap();
        }
    };
    // As a node says one that it knows by its transcript alone.
    let found = |id: &str, own: &str| Session {
        id: id.into(),
        harness: "claude-code".into(),
        harness_session: own.into(),
        cwd: "/w".into(),
        started_ms: 1,
        ended_ms: Some(2),
        from_records: true,
        ..Default::default()
    };
    let start = |request: &str| StartRequest {
        request_id: request.into(),
        node: "test-node".into(),
        cwd: "/w".into(),
        profile: "box".into(),
        mode: "dontAsk".into(),
        account: "work".into(),
        labels: [("job".to_string(), "7".to_string())].into(),
        ..Default::default()
    };
    let mut had: Vec<Session> = Vec::new();
    for own in ["one", "fork"] {
        let (hub, addr) = HubProc::start_as(cfg(), "127.0.0.1:0", None);
        let (tx, mut commands) = link(&addr, had.clone()).await;
        if own == "fork" {
            // Something of the first to go on from.
            let line = r#"{"type":"assistant","uuid":"l1","message":{"role":"assistant","content":[{"type":"text","text":"x"}]}}"#;
            let (outbox, mut says) = saarthi_node::outbox::Outbox::new(8);
            common::say_line(&outbox, &had[0].id, line.into()).await;
            tx.send(says.recv().await.unwrap()).await.unwrap();
            while !matches!(commands.message().await.unwrap().unwrap().body, Some(hub_message::Body::Ack(_))) {}
        }
        let mut c = SessionsClient::connect(format!("http://{addr}")).await.unwrap();
        let from = had.first().map(|s| From { session: s.id.clone(), ..Default::default() });
        let begun = tokio::spawn(async move { c.start(req(StartRequest { from, ..start(own) })).await });
        let id = asked(&tx, &mut commands).await.session_id;
        drop((tx, commands));
        begun.abort();
        hub.stop();
        had.push(found(&id, own));
    }
    let (hub, addr) = HubProc::start_as(cfg(), "127.0.0.1:0", None);
    let (tx, mut commands) = link(&addr, had.clone()).await;
    for s in &had {
        let known = session(&addr, &s.id, true).await;
        assert_eq!((known.account.as_str(), known.profile.as_str()), ("work", "box"), "{}", s.harness_session);
        assert_eq!((known.launched_by.as_str(), known.labels["job"].as_str()), ("client:test-client", "7"));
        let mut c = SessionsClient::connect(format!("http://{addr}")).await.unwrap();
        let on = ResumeRequest { session: s.id.clone(), ..Default::default() };
        let resumed = tokio::spawn(async move { c.resume(req(on)).await });
        let Some(Action::Resume(r)) = asked(&tx, &mut commands).await.action else { panic!("no resume") };
        let account = r.account.unwrap_or_default().name;
        assert_eq!((account.as_str(), r.profile.as_str(), r.permission_mode.as_str()), ("work", "box", "dontAsk"));
        resumed.abort();
    }
    hub.stop();
}
