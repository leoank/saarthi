//! What becomes of the hub's commands at a node when one of them waits for something that never
//! answers, and when the link goes: the hub waits so long for each (`live.rs`), and what it tells
//! the person has to be what happened.

mod common;

use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use common::{HubProc, NodeProc, own_id, req, start_node, start_spawning_node};
use saarthi_proto::control::v1::control_service_client::ControlServiceClient;
use saarthi_proto::control::v1::*;
use tonic::transport::Channel;

const HOLD: Duration = Duration::from_secs(60);

type Client = ControlServiceClient<Channel>;

/// The hub's id of its one node, once linked.
async fn linked(c: &mut Client) -> String {
    loop {
        let nodes = c.list_nodes(req(ListNodesRequest {})).await.unwrap().into_inner().nodes;
        if let Some(n) = nodes.into_iter().find(|n| n.connected) {
            return n.id;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
}

/// A shell holder that takes a call and says nothing, in the place of the node's.
async fn silent_holder(node: &NodeProc) -> tokio::net::UnixListener {
    while !node.shells.exists() {
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
    std::fs::remove_file(&node.shells).unwrap();
    tokio::net::UnixListener::bind(&node.shells).unwrap()
}

/// Behind a shell holder that says nothing, a command is still answered while the hub waits for
/// it, and one of a session does not wait at all.
#[tokio::test(flavor = "multi_thread")]
async fn a_silent_shell_holder_does_not_keep_the_commands_behind_it() {
    let dir = tempfile::tempdir().unwrap();
    let (hub, addr) = HubProc::start(&dir.path().join("hub.db"), "127.0.0.1:0");
    let node = start_node(&addr, "t-node", &dir.path().join(".claude"), HOLD).await;
    let mut c = ControlServiceClient::connect(format!("http://{addr}")).await.unwrap();
    let node_id = linked(&mut c).await;
    let silent = silent_holder(&node).await;

    let shells = tokio::spawn({
        let (mut c, node_id) = (c.clone(), node_id.clone());
        async move { c.list_shells(req(ListShellsRequest { node_id })).await }
    });
    let _held = silent.accept().await.unwrap();
    // Of the node, as the shells are: it keeps its turn behind them.
    let next = tokio::spawn({
        let (mut c, node_id) = (c.clone(), node_id.clone());
        async move { c.set_keep_awake(req(SetKeepAwakeRequest { node_id, on: false })).await }
    });
    // Of a session: a permission dialog's answer.
    let hook = serde_json::json!({"session_id": "s1", "hook_event_name": "PermissionRequest", "cwd": "/tmp",
        "tool_name": "Bash", "tool_input": {"command": "ls"}});
    let hooks = node.hooks;
    let dialog = tokio::spawn(async move {
        let r = reqwest::Client::new().post(format!("http://{hooks}/hook")).json(&hook).send().await.unwrap();
        r.json::<serde_json::Value>().await.unwrap()
    });
    let held = loop {
        if let Some(p) = node.pending.snapshot().await.pop() {
            break p.id;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    };
    let allow = ResolveRequest {
        node_id,
        resolution: Some(saarthi_proto::event::v1::Resolution {
            pending_id: held,
            decision: Some(saarthi_proto::event::v1::resolution::Decision::Allow(Default::default())),
        }),
    };
    let asked = Instant::now();
    let r = loop {
        // Until the hub has the request from the node.
        match c.resolve(req(allow.clone())).await {
            Err(e) if e.code() == tonic::Code::NotFound => tokio::time::sleep(Duration::from_millis(10)).await,
            r => break r.expect("the permission's answer waited for the shells").into_inner(),
        }
    };
    assert!(r.ok, "{}", r.error);
    assert!(asked.elapsed() < Duration::from_secs(5), "{:?}", asked.elapsed());
    assert_eq!(dialog.await.unwrap()["hookSpecificOutput"]["decision"]["behavior"], "allow");

    assert!(next.await.unwrap().expect("the command behind the shells").into_inner().ok);
    // The node itself says that the holder did not answer.
    let e = shells.await.unwrap().unwrap_err();
    assert_eq!(e.code(), tonic::Code::FailedPrecondition, "{e:?}");
    hub.stop();
}

/// Logs every input line, and answers a prompt but no control request.
const NO_ANSWERS: &str = r#"#!/bin/sh
while IFS= read -r line; do
  echo "$line" >> LOG
  case "$line" in
    *'"type":"user"'*) echo '{"type":"result","subtype":"success"}' ;;
  esac
done
"#;

/// A prompt behind commands their session does not answer: what the hub says of it is what
/// became of it, so that sending again what it says failed does not make two.
#[tokio::test(flavor = "multi_thread")]
async fn a_prompt_said_to_have_failed_is_not_delivered_later() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    let (log, fake): (PathBuf, PathBuf) = (root.join("log"), root.join("claude"));
    std::fs::write(&fake, NO_ANSWERS.replace("LOG", &format!("'{}'", log.display()))).unwrap();
    std::fs::set_permissions(&fake, std::fs::Permissions::from_mode(0o755)).unwrap();
    let work = root.join("work");
    std::fs::create_dir_all(&work).unwrap();
    let (hub, addr) = HubProc::start(&root.join("hub.db"), "127.0.0.1:0");
    let _node = start_spawning_node(
        &addr,
        "t-node",
        &root.join(".claude"),
        HOLD,
        &fake.to_string_lossy(),
        std::slice::from_ref(&work),
        Default::default(),
    )
    .await;
    let mut c = ControlServiceClient::connect(format!("http://{addr}")).await.unwrap();
    let node_id = linked(&mut c).await;
    let spawn = SpawnRequest { node_id: node_id.clone(), cwd: work.to_string_lossy().into(), ..Default::default() };
    let session_id = c.spawn(req(spawn)).await.unwrap().into_inner().session_id;

    let mode = tokio::spawn({
        let (mut c, node_id, session_id) = (c.clone(), node_id.clone(), session_id.clone());
        async move {
            c.set_permission_mode(req(SetPermissionModeRequest { node_id, session_id, mode: "plan".into() })).await
        }
    });
    let log_has = |text: &str| std::fs::read_to_string(&log).unwrap_or_default().contains(text);
    while !log_has("set_permission_mode") {
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    let prompt = PromptRequest { node_id, session_id, text: "PROMPT-ONE".into(), ..Default::default() };
    let r = c.prompt(req(prompt)).await;
    let said = r.as_ref().is_ok_and(|r| r.get_ref().ok);
    // The hub gives up after 15 s; a node that does not know it delivered this at 20.
    tokio::time::sleep(Duration::from_secs(if said { 1 } else { 8 })).await;
    assert_eq!(log_has("PROMPT-ONE"), said, "the hub said: {r:?}");
    assert!(said, "{r:?}");
    assert!(!mode.await.unwrap().unwrap().into_inner().ok);
    hub.stop();
}

/// A connection passed on to the hub until it is cut.
async fn cut_link(hub: String) -> (String, tokio::sync::watch::Sender<u32>) {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap().to_string();
    let (cut, cuts) = tokio::sync::watch::channel(0);
    tokio::spawn(async move {
        while let Ok((mut from, _)) = listener.accept().await {
            let (hub, mut cuts) = (hub.clone(), cuts.clone());
            cuts.mark_unchanged();
            tokio::spawn(async move {
                let mut to = tokio::net::TcpStream::connect(hub).await.unwrap();
                tokio::select! {
                    _ = tokio::io::copy_bidirectional(&mut from, &mut to) => {}
                    _ = cuts.changed() => {}
                }
            });
        }
    });
    (addr, cut)
}

/// A command under way when the link drops is carried out, and its answer, made while there was
/// no link, reaches the person on the next one.
#[tokio::test(flavor = "multi_thread")]
async fn an_answer_made_while_the_link_is_down_arrives_on_the_next() {
    let dir = tempfile::tempdir().unwrap();
    let (hub, addr) = HubProc::start(&dir.path().join("hub.db"), "127.0.0.1:0");
    let (through, cut) = cut_link(addr.clone()).await;
    let node = start_node(&through, "t-node", &dir.path().join(".claude"), HOLD).await;
    let mut c = ControlServiceClient::connect(format!("http://{addr}")).await.unwrap();
    let node_id = linked(&mut c).await;
    let silent = silent_holder(&node).await;

    let shells = tokio::spawn({
        let mut c = c.clone();
        async move { c.list_shells(req(ListShellsRequest { node_id })).await }
    });
    let held = silent.accept().await.unwrap();
    cut.send(1).unwrap();
    while c.list_nodes(req(ListNodesRequest {})).await.unwrap().into_inner().nodes.iter().any(|n| n.connected) {
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
    // The holder goes, which is the command's answer, before the node is back in a second.
    drop((held, silent));
    let e = shells.await.unwrap().unwrap_err();
    assert_eq!(e.code(), tonic::Code::FailedPrecondition, "{e:?}");
    hub.stop();
}

/// A fork whose node takes longer than an ordinary command to fetch the conversation is waited
/// for, and answered with the new session.
#[tokio::test(flavor = "multi_thread")]
async fn a_fork_that_fetches_for_long_is_waited_for() {
    const FETCH: Duration = Duration::from_secs(17);
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    let (log, fake) = (root.join("log"), root.join("claude"));
    std::fs::write(&fake, NO_ANSWERS.replace("LOG", &format!("'{}'", log.display()))).unwrap();
    std::fs::set_permissions(&fake, std::fs::Permissions::from_mode(0o755)).unwrap();
    let (work, claude) = (root.join("work"), root.join(".claude"));
    std::fs::create_dir_all(&work).unwrap();
    let (hub, addr) = HubProc::start(&root.join("hub.db"), "127.0.0.1:0");
    // The node's link is its first connection; what it fetches comes over the next.
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let through = listener.local_addr().unwrap().to_string();
    tokio::spawn({
        let addr = addr.clone();
        async move {
            let mut delay = Duration::ZERO;
            loop {
                let (mut from, _) = listener.accept().await.unwrap();
                let addr = addr.clone();
                tokio::spawn(async move {
                    tokio::time::sleep(delay).await;
                    let mut to = tokio::net::TcpStream::connect(addr).await.unwrap();
                    let _ = tokio::io::copy_bidirectional(&mut from, &mut to).await;
                });
                delay = FETCH;
            }
        }
    });
    let _node = start_spawning_node(
        &through,
        "t-node",
        &claude,
        HOLD,
        &fake.to_string_lossy(),
        std::slice::from_ref(&work),
        Default::default(),
    )
    .await;
    let mut c = ControlServiceClient::connect(format!("http://{addr}")).await.unwrap();
    let node_id = linked(&mut c).await;
    let cwd = work.to_string_lossy().into_owned();
    let spawn = SpawnRequest { node_id: node_id.clone(), cwd: cwd.clone(), ..Default::default() };
    let session_id = c.spawn(req(spawn)).await.unwrap().into_inner().session_id;
    let own = own_id(&mut c, &session_id).await;
    let transcript = saarthi_node::sessions::transcript_path(&claude, &cwd, &own);
    std::fs::create_dir_all(transcript.parent().unwrap()).unwrap();
    let line = serde_json::json!({"type": "user", "uuid": "u1", "parentUuid": null, "cwd": cwd,
        "sessionId": own, "message": {"role": "user", "content": "hello"}});
    std::fs::write(&transcript, format!("{line}\n")).unwrap();
    let about = SessionAboutRequest { node_id: node_id.clone(), session_id: session_id.clone() };
    while c.session_about(req(about.clone())).await.unwrap().into_inner().transcript_lines == 0 {
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    // Here it would be read, and nothing fetched.
    std::fs::remove_file(&transcript).unwrap();

    let asked = Instant::now();
    let fork = ForkRequest {
        node_id: node_id.clone(),
        session_id,
        to_node_id: node_id,
        cwd,
        prompt: "FORKED".into(),
        ..Default::default()
    };
    let r = c.fork(req(fork)).await.expect("the fork went on after the hub gave up on it").into_inner();
    assert!(r.ok && !r.session_id.is_empty(), "{r:?}");
    assert!(asked.elapsed() >= FETCH, "the fetch was not slow: {:?}", asked.elapsed());
    hub.stop();
}

/// A node whose outbox is full when its link comes up links all the same: it reads its sessions
/// before it takes from the outbox, and what is said of a session waits for room there. A dial
/// takes seconds over a tailnet, and a node that starts has a day's transcripts to send.
#[tokio::test(flavor = "multi_thread")]
async fn a_node_whose_outbox_is_full_links_all_the_same() {
    use saarthi_node::{link, outbox::Outbox, pending::Pending, sessions::Sessions};
    let dir = tempfile::tempdir().unwrap();
    let (hub, addr) = HubProc::start(&dir.path().join("hub.db"), "127.0.0.1:0");
    let (outbox, rx) = Outbox::new(1);
    let sessions = std::sync::Arc::new(Sessions::new(dir.path().into(), outbox.clone(), HOLD, Vec::new()));
    let pending = Pending::new(outbox.clone());
    let to_hub = saarthi_node::hub_client::HubClient::new(format!("http://{addr}").into(), "t-node".into());
    let parts = link::Parts {
        sessions: sessions.clone(),
        pending: pending.clone(),
        wrappers: saarthi_node::wrapper::Wrappers::new(sessions.clone(), pending, Some(to_hub.clone())),
        spawner: saarthi_node::spawner::Spawner::new(
            "no claude here".into(),
            "/bin/sh".into(),
            &[],
            None,
            Default::default(),
            sessions.clone(),
            Some(to_hub.clone()),
        ),
        keep_awake: Default::default(),
        services: Default::default(),
        queue: saarthi_node::queue::Queue::new(sessions.clone()),
        uploads: dir.path().into(),
    };
    let said: Vec<_> = (0..4)
        .map(|n| {
            let hook =
                serde_json::json!({"session_id": format!("s{n}"), "hook_event_name": "PreToolUse", "cwd": "/tmp"});
            let sessions = sessions.clone();
            tokio::spawn(async move { sessions.apply_hook(&hook).await })
        })
        .collect();
    tokio::time::sleep(Duration::from_millis(200)).await;
    assert!(said.iter().any(|h| !h.is_finished()), "the outbox is not full");
    let cfg = link::Config {
        hub: to_hub,
        name: "test-node".into(),
        buffer_cap: 100,
        unacked: None,
        asked: None,
        terminal: None,
        shells: Default::default(),
    };
    tokio::spawn(link::run(cfg, rx, parts));
    for s in said {
        tokio::time::timeout(Duration::from_secs(10), s).await.expect("the node stands still for good").unwrap();
    }
    let mut c = ControlServiceClient::connect(format!("http://{addr}")).await.unwrap();
    linked(&mut c).await;
    hub.stop();
}

/// A session that answers nothing can be stopped while it is asked: a kill does not wait behind what
/// its session will not answer.
#[tokio::test(flavor = "multi_thread")]
async fn a_kill_does_not_wait_behind_what_its_session_does_not_answer() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    let (log, fake) = (root.join("log"), root.join("claude"));
    std::fs::write(&fake, NO_ANSWERS.replace("LOG", &format!("'{}'", log.display()))).unwrap();
    std::fs::set_permissions(&fake, std::fs::Permissions::from_mode(0o755)).unwrap();
    let work = root.join("work");
    std::fs::create_dir_all(&work).unwrap();
    let (hub, addr) = HubProc::start(&root.join("hub.db"), "127.0.0.1:0");
    let node = start_spawning_node(
        &addr,
        "t-node",
        &root.join(".claude"),
        HOLD,
        &fake.to_string_lossy(),
        std::slice::from_ref(&work),
        Default::default(),
    )
    .await;
    let mut c = ControlServiceClient::connect(format!("http://{addr}")).await.unwrap();
    let node_id = linked(&mut c).await;
    let spawn = SpawnRequest { node_id: node_id.clone(), cwd: work.to_string_lossy().into(), ..Default::default() };
    let session_id = c.spawn(req(spawn)).await.unwrap().into_inner().session_id;
    // The shells sheet asks again by itself.
    for _ in 0..3 {
        let (mut c, node_id, session_id) = (c.clone(), node_id.clone(), session_id.clone());
        tokio::spawn(async move {
            c.task_output(req(TaskOutputRequest { node_id, session_id, task_id: "b1".into() })).await
        });
    }
    while !std::fs::read_to_string(&log).unwrap_or_default().contains("get_task_output") {
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    let asked = Instant::now();
    let r = c.kill(req(KillRequest { node_id, session_id: session_id.clone() })).await.unwrap().into_inner();
    assert!(r.ok, "{}", r.error);
    while node.sessions.is_live(&session_id).await {
        assert!(asked.elapsed() < Duration::from_secs(7), "still live");
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    hub.stop();
}
