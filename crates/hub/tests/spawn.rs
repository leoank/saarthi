//! Phase 2 step 1 end to end on loopback (ADR-0034): a client spawns a session on a node
//! allowed to, with a stand-in for claude; the session is listed as spawned under the id
//! the spawn returned, takes a prompt and a kill over its input and ends; spawning outside
//! the node's roots, with an unknown permission mode, and on a node without roots is
//! refused; keep-awake is switched. A node's launch profiles reach clients, and a session
//! spawned under one is listed with it (ADR-0038).

mod common;

use std::os::unix::fs::PermissionsExt;
use std::time::Duration;

use common::{HubProc, own_id, req, start_node, start_spawning_node};
use saarthi_node::containment::Profiles;
use saarthi_node::spawner::Contained;
use saarthi_proto::control::v1::control_service_client::ControlServiceClient;
use saarthi_proto::control::v1::*;
use saarthi_proto::control::v2::{self, nodes_client::NodesClient};
use saarthi_proto::event::v1::{Launch, Session};
use tonic::transport::Channel;

const HOLD: Duration = Duration::from_secs(30);

/// A profile that runs as the node's user, so the test runs where seatbelt does not.
const PROFILES: &str = r#"
[profiles.plain]
backend = "host"
description = "As the node's user, under a name"
"#;

/// One that is only listed, with no network but by the Nix daemon.
const QUIET: &str = "[profiles.quiet]\nstate_dir = \"/quiet\"\nnetwork = \"none\"\nnix = true\nbackend =";

/// Logs every input line and answers each `user` line with a `result`; exits on EOF.
const FAKE: &str = r#"#!/bin/sh
while IFS= read -r line; do
  echo "$line" >> LOG
  case "$line" in
    *'"type":"user"'*) echo '{"type":"result","subtype":"success"}' ;;
  esac
done
"#;

async fn connected(c: &mut ControlServiceClient<Channel>) -> Node {
    loop {
        let nodes = c.list_nodes(req(ListNodesRequest {})).await.unwrap().into_inner().nodes;
        if let Some(n) = nodes.into_iter().find(|n| n.connected) {
            return n;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

async fn session(c: &mut ControlServiceClient<Channel>, id: &str, ended: bool) -> Session {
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

async fn log_has(log: &std::path::Path, text: &str) {
    for _ in 0..250 {
        if std::fs::read_to_string(log).unwrap_or_default().contains(text) {
            return;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    panic!("{text:?} never reached the fake claude");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_client_spawns_prompts_and_kills_a_headless_session() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("work");
    std::fs::create_dir_all(root.join("repo")).unwrap();
    let log = dir.path().join("input.log");
    let fake = dir.path().join("claude");
    std::fs::write(&fake, FAKE.replace("LOG", &format!("'{}'", log.display()))).unwrap();
    std::fs::set_permissions(&fake, std::fs::Permissions::from_mode(0o755)).unwrap();

    let (hub, addr) = HubProc::start(&dir.path().join("hub.db"), "127.0.0.1:0");
    let backend = if cfg!(target_os = "macos") { "seatbelt" } else { "bubblewrap" };
    let profiles = format!("{PROFILES}{QUIET} \"{backend}\"\n");
    let _node = start_spawning_node(
        &addr,
        "t-node",
        &dir.path().join(".claude"),
        HOLD,
        &fake.to_string_lossy(),
        std::slice::from_ref(&root),
        Contained { profiles: Profiles::parse(&profiles, dir.path()).unwrap(), ..Default::default() },
    )
    .await;
    let mut c = ControlServiceClient::connect(format!("http://{addr}")).await.unwrap();
    let node = connected(&mut c).await;
    let root = root.canonicalize().unwrap();
    assert_eq!(node.spawn_roots, vec![root.to_string_lossy().into_owned()]);
    assert_eq!(node.profiles.len(), 2);
    assert_eq!(node.profiles[0].name, "plain");
    assert_eq!(node.profiles[0].description, "As the node's user, under a name");
    assert!(!node.profiles[0].sandboxed);
    // To both versions of the API alike.
    let v2 = tonic::transport::Endpoint::from_shared(format!("http://{addr}")).unwrap().connect_lazy();
    let v2 = NodesClient::new(v2).list(req(v2::ListNodesRequest {})).await.unwrap().into_inner();
    let has = |network: &str, nix| (network.to_string(), nix);
    let all: Vec<_> = v2.nodes[0].profiles.iter().map(|p| has(&p.network, p.nix)).collect();
    assert_eq!(all, [has("", false), has("none", true)]);
    let all: Vec<_> = node.profiles.iter().map(|p| has(&p.network, p.nix)).collect();
    assert_eq!(all, [has("", false), has("none", true)]);

    let cwd = root.join("repo").to_string_lossy().into_owned();
    let spawn = SpawnRequest {
        node_id: node.id.clone(),
        cwd: cwd.clone(),
        prompt: "write the tests".into(),
        model: String::new(),
        create: false,
        permission_mode: String::new(),
        profile: "plain".into(),
        claude_token: None,
        labels: Default::default(),
    };
    let r = c.spawn(req(spawn)).await.unwrap().into_inner();
    assert!(r.ok, "{}", r.error);
    assert!(r.session_id.starts_with("s_"), "{}", r.session_id);
    let id = r.session_id;
    log_has(&log, "write the tests").await;
    let s = session(&mut c, &id, false).await;
    assert_eq!(s.launch(), Launch::Spawned);
    assert_eq!(s.cwd, cwd);
    assert_eq!(s.profile, "plain");

    let prompt = PromptRequest {
        node_id: node.id.clone(),
        session_id: id.clone(),
        text: "and run them".into(),
        attachments: Vec::new(),
        queue: false,
    };
    let r = c.prompt(req(prompt)).await.unwrap().into_inner();
    assert!(r.ok && r.note.is_empty(), "{} {}", r.error, r.note);
    log_has(&log, "and run them").await;

    let kill = KillRequest { node_id: node.id.clone(), session_id: id.clone() };
    let r = c.kill(req(kill)).await.unwrap().into_inner();
    assert!(r.ok, "{}", r.error);
    session(&mut c, &id, true).await;

    // Outside the roots: refused, with the reason.
    let outside = SpawnRequest {
        node_id: node.id.clone(),
        cwd: dir.path().to_string_lossy().into_owned(),
        prompt: "hi".into(),
        model: String::new(),
        create: false,
        permission_mode: String::new(),
        profile: String::new(),
        claude_token: None,
        labels: Default::default(),
    };
    let r = c.spawn(req(outside)).await.unwrap().into_inner();
    assert!(!r.ok && r.error.contains("spawn root"), "{}", r.error);
    assert!(r.session_id.is_empty());

    // A permission mode claude does not list: refused, so no other flag gets through.
    let flag = SpawnRequest {
        node_id: node.id.clone(),
        cwd: cwd.clone(),
        prompt: "hi".into(),
        model: String::new(),
        create: false,
        permission_mode: "--yolo".into(),
        profile: String::new(),
        claude_token: None,
        labels: Default::default(),
    };
    let r = c.spawn(req(flag)).await.unwrap().into_inner();
    assert!(!r.ok && r.error.contains("permission mode"), "{}", r.error);

    // A launch profile the node does not have: refused by the node, the name carried there.
    let unknown = SpawnRequest {
        node_id: node.id.clone(),
        cwd: cwd.clone(),
        prompt: "hi".into(),
        model: String::new(),
        create: false,
        permission_mode: String::new(),
        profile: "boxed".into(),
        claude_token: None,
        labels: Default::default(),
    };
    let r = c.spawn(req(unknown)).await.unwrap().into_inner();
    assert!(!r.ok && r.error.contains("no launch profile boxed"), "{}", r.error);

    let on = SetKeepAwakeRequest { node_id: node.id.clone(), on: true };
    let r = c.set_keep_awake(req(on)).await.unwrap().into_inner();
    assert!(r.ok, "{}", r.error);
    hub.stop();
}

#[tokio::test(flavor = "multi_thread")]
async fn a_node_without_spawn_roots_refuses_to_spawn() {
    let dir = tempfile::tempdir().unwrap();
    let (hub, addr) = HubProc::start(&dir.path().join("hub.db"), "127.0.0.1:0");
    let _node = start_node(&addr, "t-node", dir.path(), HOLD).await;
    let mut c = ControlServiceClient::connect(format!("http://{addr}")).await.unwrap();
    let node = connected(&mut c).await;
    assert!(node.spawn_roots.is_empty());
    let spawn = SpawnRequest {
        node_id: node.id,
        cwd: dir.path().to_string_lossy().into_owned(),
        prompt: "hi".into(),
        model: String::new(),
        create: false,
        permission_mode: String::new(),
        profile: String::new(),
        claude_token: None,
        labels: Default::default(),
    };
    let r = c.spawn(req(spawn)).await.unwrap().into_inner();
    assert!(!r.ok && r.error.contains("--spawn-root"), "{}", r.error);
    hub.stop();
}

#[tokio::test(flavor = "multi_thread")]
async fn history_lists_a_session_with_its_first_prompt_and_usage_and_it_resumes_in_place() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("work");
    std::fs::create_dir_all(root.join("repo")).unwrap();
    let log = dir.path().join("input.log");
    let fake = dir.path().join("claude");
    std::fs::write(&fake, FAKE.replace("LOG", &format!("'{}'", log.display()))).unwrap();
    std::fs::set_permissions(&fake, std::fs::Permissions::from_mode(0o755)).unwrap();
    let claude_dir = dir.path().join(".claude");

    let (hub, addr) = HubProc::start(&dir.path().join("hub.db"), "127.0.0.1:0");
    let _node = start_spawning_node(
        &addr,
        "t-node",
        &claude_dir,
        HOLD,
        &fake.to_string_lossy(),
        std::slice::from_ref(&root),
        Default::default(),
    )
    .await;
    let mut c = ControlServiceClient::connect(format!("http://{addr}")).await.unwrap();
    let node = connected(&mut c).await;
    let cwd = root.canonicalize().unwrap().join("repo").to_string_lossy().into_owned();
    let spawn = SpawnRequest {
        node_id: node.id.clone(),
        cwd: cwd.clone(),
        prompt: String::new(),
        model: String::new(),
        create: false,
        permission_mode: String::new(),
        profile: String::new(),
        claude_token: None,
        labels: Default::default(),
    };
    let id = c.spawn(req(spawn)).await.unwrap().into_inner().session_id;

    // What claude would write: a typed prompt and a reply that used tokens.
    let transcript = saarthi_node::sessions::transcript_path(&claude_dir, &cwd, &own_id(&mut c, &id).await);
    std::fs::create_dir_all(transcript.parent().unwrap()).unwrap();
    let lines = [
        serde_json::json!({"type": "user", "uuid": "u1", "message": {"role": "user", "content": "write the tests"}}),
        serde_json::json!({"type": "assistant", "uuid": "a1", "message": {"id": "msg_1", "model": "claude-haiku-4-5",
            "role": "assistant", "content": [{"type": "text", "text": "done"}],
            "usage": {"input_tokens": 100, "output_tokens": 20}}}),
    ];
    let text: String = lines.iter().map(|l| format!("{l}\n")).collect();
    std::fs::write(&transcript, text).unwrap();

    let kill = KillRequest { node_id: node.id.clone(), session_id: id.clone() };
    assert!(c.kill(req(kill)).await.unwrap().into_inner().ok);
    session(&mut c, &id, true).await;

    let mut found = None;
    for _ in 0..250 {
        let h = c
            .history(req(HistoryRequest { node_id: String::new(), before_ms: 0, limit: 10, ..Default::default() }))
            .await
            .unwrap()
            .into_inner()
            .sessions;
        if let Some(h) = h.into_iter().find(|h| {
            h.session.as_ref().is_some_and(|s| s.id == id) && !h.spent.is_empty() && !h.first_prompt.is_empty()
        }) {
            found = Some(h);
            break;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    let h = found.expect("the session in history with its opening and usage");
    assert!(h.first_prompt.contains("write the tests"), "{}", h.first_prompt);
    assert_eq!((h.spent[0].model.as_str(), h.spent[0].output), ("claude-haiku-4-5", 20));

    let resume = ResumeRequest {
        node_id: node.id.clone(),
        session_id: id.clone(),
        prompt: "and run them".into(),
        model: String::new(),
        claude_token: None,
    };
    let r = c.resume(req(resume.clone())).await.unwrap().into_inner();
    assert!(r.ok, "{}", r.error);
    log_has(&log, "and run them").await;
    let s = session(&mut c, &id, false).await;
    assert_eq!(s.launch(), Launch::Spawned);
    // Live again: a second resume is turned away by the hub.
    let again = c.resume(req(resume)).await.unwrap_err();
    assert_eq!(again.code(), tonic::Code::FailedPrecondition);
    hub.stop();
}

#[tokio::test(flavor = "multi_thread")]
async fn a_session_resumes_on_a_node_that_lost_its_transcript_from_the_hubs_copy() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("work");
    std::fs::create_dir_all(root.join("repo")).unwrap();
    let log = dir.path().join("input.log");
    let fake = dir.path().join("claude");
    std::fs::write(&fake, FAKE.replace("LOG", &format!("'{}'", log.display()))).unwrap();
    std::fs::set_permissions(&fake, std::fs::Permissions::from_mode(0o755)).unwrap();
    let claude_dir = dir.path().join(".claude");

    let (hub, addr) = HubProc::start(&dir.path().join("hub.db"), "127.0.0.1:0");
    let _node = start_spawning_node(
        &addr,
        "t-node",
        &claude_dir,
        HOLD,
        &fake.to_string_lossy(),
        std::slice::from_ref(&root),
        Default::default(),
    )
    .await;
    let mut c = ControlServiceClient::connect(format!("http://{addr}")).await.unwrap();
    let node = connected(&mut c).await;
    let cwd = root.canonicalize().unwrap().join("repo").to_string_lossy().into_owned();
    let spawn = SpawnRequest {
        node_id: node.id.clone(),
        cwd: cwd.clone(),
        prompt: String::new(),
        model: String::new(),
        create: false,
        permission_mode: String::new(),
        profile: String::new(),
        claude_token: None,
        labels: [("job".to_string(), "7".to_string())].into(),
    };
    let id = c.spawn(req(spawn)).await.unwrap().into_inner().session_id;

    // A prompt, an attachment it chains through, and a reply; then a line the node never
    // sends, which is not part of the conversation.
    let transcript = saarthi_node::sessions::transcript_path(&claude_dir, &cwd, &own_id(&mut c, &id).await);
    std::fs::create_dir_all(transcript.parent().unwrap()).unwrap();
    let lines = [
        serde_json::json!({"type": "user", "uuid": "u1", "parentUuid": null, "message": {"role": "user", "content": "write the tests"}}),
        serde_json::json!({"type": "attachment", "uuid": "t1", "parentUuid": "u1", "attachment": {"type": "environment"}}),
        serde_json::json!({"type": "assistant", "uuid": "a1", "parentUuid": "t1", "message": {"id": "msg_1",
            "model": "claude-haiku-4-5", "role": "assistant", "content": [{"type": "text", "text": "done"}],
            "usage": {"input_tokens": 100, "output_tokens": 20}}}),
        serde_json::json!({"type": "last-prompt", "lastPrompt": "write the tests"}),
    ];
    let text: String = lines.iter().map(|l| format!("{l}\n")).collect();
    std::fs::write(&transcript, text).unwrap();

    let kill = KillRequest { node_id: node.id.clone(), session_id: id.clone() };
    assert!(c.kill(req(kill)).await.unwrap().into_inner().ok);
    session(&mut c, &id, true).await;
    // The hub has the reply once its usage is in the history.
    for _ in 0..250 {
        let h = c
            .history(req(HistoryRequest { node_id: String::new(), before_ms: 0, limit: 10, ..Default::default() }))
            .await
            .unwrap()
            .into_inner()
            .sessions;
        if h.iter().any(|h| h.session.as_ref().is_some_and(|s| s.id == id) && !h.spent.is_empty()) {
            break;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }

    // The node is wiped: its transcripts are gone.
    std::fs::remove_dir_all(claude_dir.join("projects")).unwrap();
    let resume = ResumeRequest {
        node_id: node.id.clone(),
        session_id: id.clone(),
        prompt: "and run them".into(),
        model: String::new(),
        claude_token: None,
    };
    let r = c.resume(req(resume)).await.unwrap().into_inner();
    assert!(r.ok, "{}", r.error);
    log_has(&log, "and run them").await;
    let restored: Vec<serde_json::Value> =
        std::fs::read_to_string(&transcript).unwrap().lines().map(|l| serde_json::from_str(l).unwrap()).collect();
    assert_eq!(restored, lines[..3], "the conversation as it was, attachment and all");

    // ADR-0066. Behind: this node's copy stops at the prompt; the resume catches it up.
    let end = |c: &mut ControlServiceClient<Channel>| {
        let kill = KillRequest { node_id: node.id.clone(), session_id: id.clone() };
        let mut c = c.clone();
        async move { assert!(c.kill(req(kill)).await.unwrap().into_inner().ok) }
    };
    let resume = |prompt: &str| ResumeRequest {
        node_id: node.id.clone(),
        session_id: id.clone(),
        prompt: prompt.into(),
        model: String::new(),
        claude_token: None,
    };
    let read = |path: &std::path::Path| -> Vec<serde_json::Value> {
        std::fs::read_to_string(path).unwrap().lines().map(|l| serde_json::from_str(l).unwrap()).collect()
    };
    end(&mut c).await;
    session(&mut c, &id, true).await;
    std::fs::write(&transcript, format!("{}\n", lines[0])).unwrap();
    let r = c.resume(req(resume("go on"))).await.unwrap().into_inner();
    assert!(r.ok && r.session_id.is_empty(), "{} {}", r.error, r.session_id);
    assert_eq!(read(&transcript), lines[..3], "caught up, not rewritten");

    // Diverged: this node's copy went on without the hub; the hub's resumes as a new session.
    end(&mut c).await;
    session(&mut c, &id, true).await;
    let elsewhere = serde_json::json!({"type": "user", "uuid": "x1", "parentUuid": "u1", "message": {"role": "user", "content": "something else"}});
    std::fs::write(&transcript, format!("{}\n{elsewhere}\n", lines[0])).unwrap();
    let r = c.resume(req(resume("and then"))).await.unwrap().into_inner();
    assert!(r.ok && !r.session_id.is_empty(), "{} {}", r.error, r.session_id);
    assert!(r.note.contains("new session"), "{}", r.note);
    assert_eq!(read(&transcript), [lines[0].clone(), elsewhere], "this node's copy untouched");
    let fork = saarthi_node::sessions::transcript_path(&claude_dir, &cwd, &own_id(&mut c, &r.session_id).await);
    let copy = read(&fork);
    assert_eq!(copy[..3], lines[..3], "the hub's copy, under the new id");
    assert!(copy.len() == 4 && copy[3]["message"]["content"].as_str().unwrap().contains("Forked by saarthi"));
    assert_eq!(r.session_id, forked_from(&mut c, &node.id, &id).await, "written down as the fork it is");
    let forked = session(&mut c, &r.session_id, false).await;
    assert_eq!(forked.cwd, cwd);
    // The fork carries on the session's work: its labels, and its resumer as launcher.
    assert_eq!(forked.labels["job"], "7");
    assert_eq!(forked.launched_by, "client:test-client");
    hub.stop();
}

/// The session the hub made as a fork of `parent`.
async fn forked_from(c: &mut ControlServiceClient<Channel>, node_id: &str, parent: &str) -> String {
    let all = ListSessionsRequest { include_ended: true, ..Default::default() };
    for s in c.list_sessions(req(all)).await.unwrap().into_inner().sessions {
        let about = SessionAboutRequest { node_id: node_id.into(), session_id: s.id.clone() };
        let lineage = c.session_about(req(about)).await.unwrap().into_inner().lineage;
        if lineage.is_some_and(|l| l.parent_id == parent) {
            return s.id;
        }
    }
    String::new()
}

/// Logs where it is started and with what, then every input line; answers a prompt.
const SAYS_WHERE: &str = r#"#!/bin/sh
echo "in=$(pwd) args=$*" >> LOG
while IFS= read -r line; do
  echo "$line" >> LOG
  case "$line" in
    *'"type":"user"'*) echo '{"type":"result","subtype":"success"}' ;;
  esac
done
"#;

/// A session that changed directory resumes where its transcript is, which is where claude looks
/// for it, and not in a second copy of it in the directory it was last in.
#[tokio::test(flavor = "multi_thread")]
async fn a_session_that_changed_directory_resumes_where_its_transcript_is() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap().join("work");
    std::fs::create_dir_all(root.join("repo/crates/node")).unwrap();
    let (log, fake) = (dir.path().join("log"), dir.path().join("claude"));
    std::fs::write(&fake, SAYS_WHERE.replace("LOG", &format!("'{}'", log.display()))).unwrap();
    std::fs::set_permissions(&fake, std::fs::Permissions::from_mode(0o755)).unwrap();
    let claude_dir = dir.path().join(".claude");
    let (hub, addr) = HubProc::start(&dir.path().join("hub.db"), "127.0.0.1:0");
    let node_proc = start_spawning_node(
        &addr,
        "t-node",
        &claude_dir,
        HOLD,
        &fake.to_string_lossy(),
        std::slice::from_ref(&root),
        Default::default(),
    )
    .await;
    let mut c = ControlServiceClient::connect(format!("http://{addr}")).await.unwrap();
    let node = connected(&mut c).await;
    let (repo, sub) = (root.join("repo"), root.join("repo/crates/node"));
    let (repo, sub) = (repo.to_string_lossy(), sub.to_string_lossy());
    let spawn = SpawnRequest { node_id: node.id.clone(), cwd: repo.to_string(), ..Default::default() };
    let id = c.spawn(req(spawn)).await.unwrap().into_inner().session_id;
    let own = own_id(&mut c, &id).await;
    let transcript = saarthi_node::sessions::transcript_path(&claude_dir, &repo, &own);
    std::fs::create_dir_all(transcript.parent().unwrap()).unwrap();
    let line = |uuid: &str, parent: &str, cwd: &str| {
        let v = serde_json::json!({"type": "user", "uuid": uuid, "parentUuid": parent, "cwd": cwd, "sessionId": own,
            "message": {"role": "user", "content": "hello"}});
        format!("{v}\n")
    };
    let text = line("u1", "u0", &repo) + &line("u2", "u1", &sub);
    std::fs::write(&transcript, &text).unwrap();
    let hook = serde_json::json!({"session_id": own, "hook_event_name": "PostToolUse", "cwd": sub,
        "transcript_path": transcript.to_string_lossy()});
    reqwest::Client::new().post(format!("http://{}/hook", node_proc.hooks)).json(&hook).send().await.unwrap();
    for _ in 0..250 {
        if session(&mut c, &id, false).await.cwd == sub {
            break;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    let kill = KillRequest { node_id: node.id.clone(), session_id: id.clone() };
    assert!(c.kill(req(kill)).await.unwrap().into_inner().ok);
    assert_eq!(session(&mut c, &id, true).await.cwd, sub, "what the hub has of it");

    let resume = ResumeRequest {
        node_id: node.id.clone(),
        session_id: id.clone(),
        prompt: "go on there".into(),
        ..Default::default()
    };
    let r = c.resume(req(resume)).await.unwrap().into_inner();
    assert!(r.ok && r.session_id.is_empty(), "{r:?}");
    log_has(&log, "go on there").await;
    let log = std::fs::read_to_string(&log).unwrap();
    assert!(log.contains(&format!("in={repo} args=")) && !log.contains(&format!("in={sub} ")), "{log}");
    assert!(log.contains(&format!("--resume {own}")), "{log}");
    let copies: Vec<_> = std::fs::read_dir(claude_dir.join("projects"))
        .unwrap()
        .map(|p| p.unwrap().path().join(format!("{own}.jsonl")))
        .filter(|p| p.exists())
        .collect();
    assert_eq!(copies, std::slice::from_ref(&transcript), "a second copy");
    assert_eq!(std::fs::read_to_string(&transcript).unwrap(), text);
    hub.stop();
}
