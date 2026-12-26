//! A session forked onto another node (ADR-0087, ADR-0096), end to end on loopback with two
//! nodes: the new session's transcript on the target is the hub's copy of the conversation with
//! the old directory and home moved to the new ones, the old project's memory is added to the
//! project's memory there (what is there kept), and it resumes there with the prompt; a node
//! may read of another node's session only what a fork of its own inherits. And when it is forked: while
//! it works, before its last lines are in, and with its node away.

mod common;

use std::os::unix::fs::PermissionsExt;
use std::time::Duration;

use common::{HubProc, own_id, req, start_spawning_node};
use saarthi_proto::control::v1::control_service_client::ControlServiceClient;
use saarthi_proto::control::v1::*;
use tonic::transport::Channel;

const HOLD: Duration = Duration::from_secs(30);

/// Logs its arguments, then every input line; answers each `user` line with a `result`.
const FAKE: &str = r#"#!/bin/sh
echo "args=$*" >> LOG
while IFS= read -r line; do
  echo "$line" >> LOG
  case "$line" in
    *'"type":"user"'*) echo '{"type":"result","subtype":"success"}' ;;
  esac
done
"#;

async fn node_ids(c: &mut ControlServiceClient<Channel>) -> (String, String) {
    for _ in 0..250 {
        let nodes = c.list_nodes(req(ListNodesRequest {})).await.unwrap().into_inner().nodes;
        let id = |name: &str| nodes.iter().find(|n| n.name == name && n.connected).map(|n| n.id.clone());
        if let (Some(a), Some(b)) = (id("test-node"), id("other-node")) {
            return (a, b);
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    panic!("the two nodes never both connected");
}

async fn log_has(log: &std::path::Path, text: &str) -> String {
    for _ in 0..250 {
        let all = std::fs::read_to_string(log).unwrap_or_default();
        if all.contains(text) {
            return all;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    panic!("{text:?} never reached the fake claude");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_session_forks_onto_another_node_with_its_paths_moved_and_its_memory() {
    let dir = tempfile::tempdir().unwrap();
    let dir_path = dir.path().canonicalize().unwrap();
    let (home_a, root_b) = (dir_path.join("home-a"), dir_path.join("b-work"));
    let root_a = home_a.join("work");
    std::fs::create_dir_all(root_a.join("repo")).unwrap();
    std::fs::create_dir_all(&root_b).unwrap();
    let (log_a, log_b) = (dir_path.join("a.log"), dir_path.join("b.log"));
    let fake = |log: &std::path::Path, name: &str| {
        let path = dir_path.join(name);
        std::fs::write(&path, FAKE.replace("LOG", &format!("'{}'", log.display()))).unwrap();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
        path.to_string_lossy().into_owned()
    };
    let (claude_a, claude_b) = (home_a.join(".claude"), dir_path.join("home-b/.claude"));

    // The session's directory is a worktree of a bare repository, which keeps its memory.
    std::fs::create_dir_all(root_a.join(".bare/worktrees/repo")).unwrap();
    std::fs::write(root_a.join(".bare/worktrees/repo/commondir"), "../..\n").unwrap();
    std::fs::write(root_a.join("repo/.git"), format!("gitdir: {}\n", root_a.join(".bare/worktrees/repo").display()))
        .unwrap();

    let (hub, addr) = HubProc::start(&dir_path.join("hub.db"), "127.0.0.1:0");
    let _a = start_spawning_node(
        &addr,
        "t-node",
        &claude_a,
        HOLD,
        &fake(&log_a, "claude-a"),
        std::slice::from_ref(&root_a),
        Default::default(),
    )
    .await;
    let _b = start_spawning_node(
        &addr,
        "t-node-2",
        &claude_b,
        HOLD,
        &fake(&log_b, "claude-b"),
        std::slice::from_ref(&root_b),
        Default::default(),
    )
    .await;
    let mut c = ControlServiceClient::connect(format!("http://{addr}")).await.unwrap();
    let (a, b) = node_ids(&mut c).await;

    // A session on a, with a conversation naming its directory and a file in its home, and a
    // project memory.
    let cwd_a = root_a.join("repo").to_string_lossy().into_owned();
    let spawn = SpawnRequest {
        node_id: a.clone(),
        cwd: cwd_a.clone(),
        labels: [("job".to_string(), "7".to_string())].into(),
        ..Default::default()
    };
    let id = c.spawn(req(spawn)).await.unwrap().into_inner().session_id;
    let own = own_id(&mut c, &id).await;
    let transcript_a = saarthi_node::sessions::transcript_path(&claude_a, &cwd_a, &own);
    std::fs::create_dir_all(transcript_a.parent().unwrap()).unwrap();
    let home = home_a.to_string_lossy();
    let memory_a = saarthi_node::sessions::transcript_path(&claude_a, &root_a.join(".bare").to_string_lossy(), "x")
        .with_file_name("memory");
    let lines = [
        serde_json::json!({"type": "user", "uuid": "u1", "parentUuid": null, "cwd": cwd_a, "sessionId": own,
            "message": {"role": "user", "content": format!("read {cwd_a}/src/main.rs and {home}/notes.txt")}}),
        serde_json::json!({"type": "attachment", "uuid": "p1", "parentUuid": "u1", "cwd": cwd_a, "sessionId": own,
            "attachment": {"type": "prompt_snapshot", "systemPrompt": [format!("You have a memory at `{}/`.", memory_a.display())]}}),
        serde_json::json!({"type": "assistant", "uuid": "a1", "parentUuid": "p1", "cwd": cwd_a, "sessionId": own,
            "message": {"id": "msg_1", "model": "claude-haiku-4-5", "role": "assistant",
            "content": [{"type": "text", "text": format!("noted in {}/codeword.md", memory_a.display())}], "usage": {"input_tokens": 100, "output_tokens": 20}}}),
    ];
    std::fs::write(&transcript_a, lines.iter().map(|l| format!("{l}\n")).collect::<String>()).unwrap();
    std::fs::create_dir_all(&memory_a).unwrap();
    std::fs::write(memory_a.join("MEMORY.md"), "- [Codeword](codeword.md)\n").unwrap();
    std::fs::write(memory_a.join("codeword.md"), format!("LANTERN, in {cwd_a}\n")).unwrap();
    // The hub has the conversation once the reply's usage is in.
    for _ in 0..250 {
        let h = c.history(req(HistoryRequest { limit: 10, ..Default::default() })).await.unwrap().into_inner().sessions;
        if h.iter().any(|h| h.session.as_ref().is_some_and(|s| s.id == id) && !h.spent.is_empty()) {
            break;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }

    // b may not read a's session on its own.
    let b_api = saarthi_node::hub_client::HubClient::new(format!("http://{addr}").into(), "t-node-2".into());
    let refused = b_api.transcript_of(&id, &mut Vec::new()).await.unwrap_err();
    assert!(refused.contains("no such session on this node"), "{refused}");

    // Forked onto b, into a directory made for it, with a prompt.
    let cwd_b = root_b.join("proj").to_string_lossy().into_owned();
    let fork = |session_id: &str| ForkRequest {
        node_id: a.clone(),
        session_id: session_id.to_string(),
        to_node_id: b.clone(),
        cwd: cwd_b.clone(),
        create: true,
        prompt: "we are on another machine now".into(),
        ..Default::default()
    };
    let r = c.fork(req(fork(&id))).await.unwrap().into_inner();
    assert!(r.ok, "{}", r.error);
    assert!(r.note.contains("2 of the old project's 2 memory files"), "{}", r.note);
    let new = r.session_id.clone();
    assert!(!new.is_empty() && new != id);

    let new_own = own_id(&mut c, &new).await;
    let transcript_b = saarthi_node::sessions::transcript_path(&claude_b, &cwd_b, &new_own);
    let whole = std::fs::read_to_string(&transcript_b).unwrap();
    let (moved, notice) = whole.trim_end().rsplit_once('\n').unwrap();
    // It is told where it was and where it is, which the hub has as its own first line.
    let notice: serde_json::Value = serde_json::from_str(notice).unwrap();
    let told = notice["message"]["content"].as_str().unwrap();
    assert!(
        told.contains(&format!("on test-node, in {cwd_a}")) && told.contains(&format!("on other-node, in {cwd_b}"))
    );
    let target_home = std::env::var("HOME").unwrap();
    assert!(!moved.contains(&cwd_a) && !moved.contains(&*home), "{moved}");
    let first: serde_json::Value = serde_json::from_str(moved.lines().next().unwrap()).unwrap();
    assert_eq!(first["cwd"], cwd_b);
    assert_eq!(first["message"]["content"], format!("read {cwd_b}/src/main.rs and {target_home}/notes.txt"));
    let memory_b = transcript_b.with_file_name("memory");
    // The recorded prompt, which names the old project's memory, stays behind, and where the
    // conversation names it, it is this project's.
    let answer: serde_json::Value = serde_json::from_str(moved.lines().nth(1).unwrap()).unwrap();
    assert_eq!((answer["uuid"].as_str(), answer["parentUuid"].as_str()), (Some("a1"), Some("u1")), "{moved}");
    let named = answer["message"]["content"][0]["text"].as_str().unwrap();
    assert!(
        named.ends_with(&format!("/projects/{}/memory/codeword.md", saarthi_node::sessions::project_name(&cwd_b))),
        "{named}"
    );
    assert_eq!(std::fs::read_to_string(memory_b.join("codeword.md")).unwrap(), format!("LANTERN, in {cwd_b}\n"));
    assert_eq!((r.memory_added.join(" "), r.memory_kept.len()), ("MEMORY.md codeword.md".to_string(), 0));
    // It resumes there, with the prompt.
    let log = log_has(&log_b, "we are on another machine now").await;
    assert!(log.contains(&format!("--resume {new_own}")), "{log}");
    // The fork is the forker's, under the session's labels.
    let mut forked = None;
    for _ in 0..250 {
        let all = c
            .list_sessions(req(ListSessionsRequest { include_ended: true, ..Default::default() }))
            .await
            .unwrap()
            .into_inner()
            .sessions;
        if let Some(s) = all.into_iter().find(|s| s.id == new) {
            forked = Some(s);
            break;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    let forked = forked.expect("the fork listed");
    assert_eq!(
        (forked.node_id.as_str(), forked.cwd.as_str(), forked.launched_by.as_str()),
        (b.as_str(), cwd_b.as_str(), "client:test-client")
    );
    assert_eq!(forked.labels.get("job").map(String::as_str), Some("7"));

    // Forked again onto the same place: what the project there has is kept.
    std::fs::write(memory_b.join("codeword.md"), "BEACON\n").unwrap();
    let again = c.fork(req(fork(&id))).await.unwrap().into_inner();
    assert!(again.ok, "{}", again.error);
    assert!(again.note.contains("the project here already had the 2 memory files"), "{}", again.note);
    assert_eq!((again.memory_added.len(), again.memory_kept.join(" ")), (0, "MEMORY.md codeword.md".to_string()));
    assert_eq!(std::fs::read_to_string(memory_b.join("codeword.md")).unwrap(), "BEACON\n");
    // Asked to, a fork leaves the memory where it is.
    std::fs::remove_file(memory_b.join("codeword.md")).unwrap();
    let without = c.fork(req(ForkRequest { skip_memory: true, ..fork(&id) })).await.unwrap().into_inner();
    assert!(without.ok && without.note.contains("memory left alone"), "{without:?}");
    assert!(!memory_b.join("codeword.md").exists() && without.memory_added.is_empty());

    let missing = c.fork(req(fork("00000000-0000-4000-8000-000000000000"))).await.unwrap_err();
    assert_eq!(missing.code(), tonic::Code::NotFound);

    // ADR-0088: a rule labels the session by its directory; its answer counts under the
    // label; a label set by hand wins and moves it.
    let rule = SetLabelRuleRequest {
        id: "a".into(),
        cwd_prefix: root_a.to_string_lossy().into_owned(),
        labels: [("project".to_string(), "alpha".to_string())].into(),
    };
    let set = c.set_label_rule(req(rule)).await.unwrap().into_inner();
    assert_eq!((set.applied, set.rules.len()), (1, 1));
    let stats = |c: &mut ControlServiceClient<Channel>| {
        let mut c = c.clone();
        async move { c.stats(req(StatsRequest::default())).await.unwrap().into_inner() }
    };
    let r = stats(&mut c).await;
    assert_eq!(r.group_by, "label:project");
    let alpha = r.groups.iter().find(|g| g.key == "alpha").expect("alpha");
    assert_eq!((alpha.sessions, alpha.messages, alpha.tokens.unwrap().output, alpha.turns), (1, 1, 20, 1));
    // The forks' copies of its answer count under it alone.
    assert_eq!(r.total.unwrap().messages, 1);
    let labelled = c
        .set_labels(req(SetLabelsRequest {
            node_id: a.clone(),
            session_id: id.clone(),
            set: [("project".to_string(), "beta".to_string())].into(),
            remove: vec!["job".into()],
        }))
        .await
        .unwrap()
        .into_inner();
    assert_eq!(labelled.note, "project=beta");
    let r = stats(&mut c).await;
    assert!(r.groups.iter().any(|g| g.key == "beta") && !r.groups.iter().any(|g| g.key == "alpha"), "{r:?}");
    let bad = c.stats(req(StatsRequest { group_by: "colour".into(), ..Default::default() })).await.unwrap_err();
    assert_eq!(bad.code(), tonic::Code::InvalidArgument);
    hub.stop();
}

/// A prompt with HANG in it is never answered: the session stays at work.
const SLOW: &str = r#"#!/bin/sh
while IFS= read -r line; do
  case "$line" in
    *HANG*) ;;
    *'"type":"user"'*) echo '{"type":"result","subtype":"success"}' ;;
  esac
done
"#;

#[tokio::test(flavor = "multi_thread")]
async fn a_fork_waits_for_the_last_lines_and_says_what_it_lacks() {
    let dir = tempfile::tempdir().unwrap();
    let dir_path = dir.path().canonicalize().unwrap();
    let root = dir_path.join("work");
    std::fs::create_dir_all(root.join("repo")).unwrap();
    let fake = dir_path.join("claude");
    std::fs::write(&fake, SLOW).unwrap();
    std::fs::set_permissions(&fake, std::fs::Permissions::from_mode(0o755)).unwrap();
    let fake = fake.to_string_lossy();
    let (claude_a, claude_b) = (dir_path.join("a/.claude"), dir_path.join("b/.claude"));
    let (hub, addr) = HubProc::start(&dir_path.join("hub.db"), "127.0.0.1:0");
    let node_a =
        start_spawning_node(&addr, "t-node", &claude_a, HOLD, &fake, std::slice::from_ref(&root), Default::default())
            .await;
    let _b =
        start_spawning_node(&addr, "t-node-2", &claude_b, HOLD, &fake, std::slice::from_ref(&root), Default::default())
            .await;
    let mut c = ControlServiceClient::connect(format!("http://{addr}")).await.unwrap();
    let (a, b) = node_ids(&mut c).await;

    let cwd = root.join("repo").to_string_lossy().into_owned();
    let id = c
        .spawn(req(SpawnRequest { node_id: a.clone(), cwd: cwd.clone(), ..Default::default() }))
        .await
        .unwrap()
        .into_inner()
        .session_id;
    let own = own_id(&mut c, &id).await;
    let transcript = saarthi_node::sessions::transcript_path(&claude_a, &cwd, &own);
    std::fs::create_dir_all(transcript.parent().unwrap()).unwrap();
    let mut written = String::new();
    let mut say = |uuid: &str, parent: &str, kind: &str| {
        let attachment = if kind == "attachment" { r#","attachment":{"type":"environment"}"# } else { "" };
        written += &format!(
            r#"{{"parentUuid":"{parent}","type":"{kind}","uuid":"{uuid}","cwd":"{cwd}","sessionId":"{own}"{attachment}}}"#
        );
        written.push('\n');
        std::fs::write(&transcript, &written).unwrap();
        written.clone()
    };
    let fork = |to: &str| ForkRequest {
        node_id: a.clone(),
        session_id: id.clone(),
        to_node_id: to.into(),
        cwd: cwd.clone(),
        ..Default::default()
    };
    let forked = |claude: &std::path::Path, new: &str| {
        std::fs::read_to_string(saarthi_node::sessions::transcript_path(claude, &cwd, new)).unwrap()
    };

    // Forked at once after its last line is written, which the hub does not have yet; into
    // the session's own directory, it is the conversation to the byte.
    say("u1", "u0", "user");
    say("e1", "u1", "attachment");
    let whole = say("a1", "e1", "assistant");
    let r = c.fork(req(fork(&a))).await.unwrap().into_inner();
    assert!(r.ok, "{}", r.error);
    assert_eq!(r.note, "forked; the old project had no memory to carry");
    // (its first line's parent was never there)
    let new = own_id(&mut c, &r.session_id).await;
    let lines = forked(&claude_a, &new);
    let (copied, notice) = lines.trim_end().rsplit_once('\n').unwrap();
    assert_eq!(copied.replace("\"parentUuid\":null", "\"parentUuid\":\"u0\"").replace(&new, &own), whole.trim_end());
    assert!(notice.contains("Forked by saarthi") && notice.contains("\"parentUuid\":\"a1\""), "{notice}");
    // The same directory on another machine is another place: the environment stays behind.
    let r = c.fork(req(fork(&b))).await.unwrap().into_inner();
    assert!(r.ok, "{}", r.error);
    assert!(!forked(&claude_b, &own_id(&mut c, &r.session_id).await).contains("environment"));

    // While it works, the fork leaves that turn out and says so. (The one before it is answered.)
    for text in ["go on", "HANG"] {
        let prompt =
            PromptRequest { node_id: a.clone(), session_id: id.clone(), text: text.into(), ..Default::default() };
        c.prompt(req(prompt)).await.unwrap();
        let wait = AwaitTurnRequest { node_id: a.clone(), session_id: id.clone(), after_seq: 1, timeout_s: 5 };
        assert!(c.await_turn(req(wait)).await.unwrap().into_inner().done);
    }
    for _ in 0..250 {
        let all = c.list_sessions(req(ListSessionsRequest::default())).await.unwrap().into_inner().sessions;
        if all.iter().any(|s| s.id == id && s.status() == saarthi_proto::event::v1::SessionStatus::Busy) {
            break;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    let r = c.fork(req(fork(&b))).await.unwrap().into_inner();
    assert!(r.ok, "{}", r.error);
    assert!(r.note.contains("the turn the session was working on is left out"), "{}", r.note);

    // A line the hub never gets, written once the session is over, is waited for and then
    // forked without.
    let killed = c.kill(req(KillRequest { node_id: a.clone(), session_id: id.clone() })).await.unwrap().into_inner();
    assert!(killed.ok, "{}", killed.error);
    for _ in 0..250 {
        let all = c
            .list_sessions(req(ListSessionsRequest { include_ended: true, ..Default::default() }))
            .await
            .unwrap()
            .into_inner()
            .sessions;
        if all.iter().any(|s| s.id == id && s.ended_ms.is_some()) {
            break;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    tokio::time::sleep(Duration::from_millis(200)).await;
    say("u2", "a1", "user");
    let asked = std::time::Instant::now();
    let r = c.fork(req(fork(&b))).await.unwrap().into_inner();
    assert!(r.ok, "{}", r.error);
    assert!(r.note.contains("the newest lines of the conversation had not reached the hub"), "{}", r.note);
    assert!(!r.note.contains("was working"), "{}", r.note);
    assert!(asked.elapsed() >= Duration::from_secs(5), "{:?}", asked.elapsed());

    // A node that names no last line, as one older than the question does, or here one whose
    // transcript is gone, is not waited for.
    std::fs::remove_file(&transcript).unwrap();
    let r = c.fork(req(fork(&b))).await.unwrap().into_inner();
    assert!(r.ok, "{}", r.error);
    assert!(r.note.contains("its node did not say which line of the conversation is the last"), "{}", r.note);

    // With its node away it forks from what the hub has, and says so.
    node_a.task.abort();
    for _ in 0..250 {
        let nodes = c.list_nodes(req(ListNodesRequest {})).await.unwrap().into_inner().nodes;
        if nodes.iter().any(|n| n.id == a && !n.connected) {
            break;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    let r = c.fork(req(fork(&b))).await.unwrap().into_inner();
    assert!(r.ok, "{}", r.error);
    assert!(r.note.contains("its memory stayed behind, and the newest lines of the conversation may be missing: the node is not connected"), "{}", r.note);
    assert_eq!(forked(&claude_b, &own_id(&mut c, &r.session_id).await).lines().count(), 3, "u1, a1 and the notice");
    hub.stop();
}

/// The lines of a session whose node died with it are on that machine alone until the node is back and has sent them:
/// till then a fork of it is told to come again, and not that there is nothing to fork.
#[tokio::test(flavor = "multi_thread")]
async fn a_fork_of_what_has_not_come_yet_is_told_to_come_again() {
    use saarthi_proto::control::v2::failure::Why;
    use saarthi_proto::failure::why;
    let dir = tempfile::tempdir().unwrap();
    let dir_path = dir.path().canonicalize().unwrap();
    let cwd = dir_path.join("work").to_string_lossy().into_owned();
    std::fs::create_dir_all(&cwd).unwrap();
    let (claude_a, claude_b) = (dir_path.join("a/.claude"), dir_path.join("b/.claude"));
    let (hub, addr) = HubProc::start(&dir_path.join("hub.db"), "127.0.0.1:0");
    let start = async |token, claude: &std::path::Path| {
        start_spawning_node(&addr, token, claude, HOLD, common::NO_CLAUDE, &[dir_path.join("work")], Default::default())
            .await
    };
    let (node_a, _b) = (start("t-node", &claude_a).await, start("t-node-2", &claude_b).await);
    let mut c = ControlServiceClient::connect(format!("http://{addr}")).await.unwrap();
    let (a, b) = node_ids(&mut c).await;
    let transcript = saarthi_node::sessions::transcript_path(&claude_a, &cwd, "s1");
    let hook = serde_json::json!({"session_id": "s1", "hook_event_name": "SessionStart", "cwd": cwd,
        "transcript_path": transcript.to_string_lossy()});
    common::post_hook(node_a.hooks, hook.to_string()).await;
    own_id(&mut c, "s1").await;
    let fork = ForkRequest {
        node_id: a.clone(),
        session_id: "s1".into(),
        to_node_id: b,
        cwd: cwd.clone(),
        ..Default::default()
    };
    // Nothing was said in it, and its node says so.
    let r = c.fork(req(fork.clone())).await.unwrap().into_inner();
    assert!(!r.ok && r.error.contains("no conversation"), "{r:?}");

    node_a.task.abort();
    let linked = async |c: &mut ControlServiceClient<Channel>, is: bool| {
        while c
            .list_nodes(req(ListNodesRequest {}))
            .await
            .unwrap()
            .into_inner()
            .nodes
            .iter()
            .any(|n| n.id == a && n.connected != is)
        {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    };
    linked(&mut c, false).await;
    let e = c.fork(req(fork.clone())).await.unwrap_err();
    assert!(matches!(why(&e), Some(Why::Away(a)) if a.node == "test-node" && !a.hub), "{e:?}");

    // Back, it has a line that does not come: one that says nothing of where it was written is not read by itself.
    std::fs::create_dir_all(transcript.parent().unwrap()).unwrap();
    let line =
        r#"{"type":"user","uuid":"u1","parentUuid":null,"sessionId":"s1","message":{"role":"user","content":"x"}}"#;
    std::fs::write(&transcript, format!("{line}\n")).unwrap();
    let _again = start("t-node", &claude_a).await;
    linked(&mut c, true).await;
    let e = c.fork(req(fork.clone())).await.unwrap_err();
    assert!(
        matches!(why(&e), Some(Why::Away(a)) if a.node == "test-node") && e.message().contains("on its way"),
        "{e:?}"
    );

    // Its claude outlived the node that was killed, and says the rest after the next one has looked for what it missed.
    let more = r#"{"type":"assistant","uuid":"a1","parentUuid":"u1","sessionId":"s1","cwd":"CWD","message":{"role":"assistant","content":"y"}}"#;
    std::fs::write(&transcript, format!("{line}\n{}\n", more.replace("CWD", &cwd))).unwrap();
    let r = c.fork(req(fork)).await.unwrap().into_inner();
    assert!(r.ok && !r.note.contains("missing"), "{r:?}");
    hub.stop();
}

/// A session that went to another directory (`cd`) still belongs to the one it started in: that is
/// where its transcript is, whose memory it has and whose paths a fork moves.
#[tokio::test(flavor = "multi_thread")]
async fn a_fork_of_a_session_that_changed_directory_is_of_the_one_it_belongs_to() {
    let dir = tempfile::tempdir().unwrap();
    let dir_path = dir.path().canonicalize().unwrap();
    let (root, elsewhere) = (dir_path.join("work"), dir_path.join("elsewhere"));
    for d in [root.join("repo/crates/node"), root.join("new"), elsewhere.clone()] {
        std::fs::create_dir_all(d).unwrap();
    }
    let fake = dir_path.join("claude");
    std::fs::write(&fake, SLOW).unwrap();
    std::fs::set_permissions(&fake, std::fs::Permissions::from_mode(0o755)).unwrap();
    // Not `.claude`, whose parent would be taken for the home, and moved.
    let claude = dir_path.join("claude-config");
    let (hub, addr) = HubProc::start(&dir_path.join("hub.db"), "127.0.0.1:0");
    let node = start_spawning_node(
        &addr,
        "t-node",
        &claude,
        HOLD,
        &fake.to_string_lossy(),
        std::slice::from_ref(&root),
        Default::default(),
    )
    .await;
    let mut c = ControlServiceClient::connect(format!("http://{addr}")).await.unwrap();
    let node_id = loop {
        let nodes = c.list_nodes(req(ListNodesRequest {})).await.unwrap().into_inner().nodes;
        if let Some(n) = nodes.into_iter().find(|n| n.connected) {
            break n.id;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    };
    let path = |p: &str| root.join(p).to_string_lossy().into_owned();
    let (repo, sub, new) = (path("repo"), path("repo/crates/node"), path("new"));
    let spawn = SpawnRequest { node_id: node_id.clone(), cwd: repo.clone(), ..Default::default() };
    let id = c.spawn(req(spawn)).await.unwrap().into_inner().session_id;
    let own = own_id(&mut c, &id).await;
    let transcript = saarthi_node::sessions::transcript_path(&claude, &repo, &own);
    let memory = transcript.with_file_name("memory");
    std::fs::create_dir_all(&memory).unwrap();
    std::fs::write(memory.join("codeword.md"), "LANTERN\n").unwrap();
    let line = |uuid: &str, parent: &str, cwd: &str, text: &str| {
        let v = serde_json::json!({"type": "user", "uuid": uuid, "parentUuid": parent, "cwd": cwd, "sessionId": own,
            "message": {"role": "user", "content": text}});
        format!("{v}\n")
    };
    std::fs::write(
        &transcript,
        line("u1", "u0", &repo, &format!("read {repo}/README.md"))
            + &line("u2", "u1", &sub, &format!("and {sub}/x.rs")),
    )
    .unwrap();
    // As a hook reports a `cd`, once the hub has it.
    let gone_to = async |c: &mut ControlServiceClient<Channel>, cwd: &str| {
        let hook = serde_json::json!({"session_id": own, "hook_event_name": "PostToolUse", "cwd": cwd,
            "transcript_path": transcript.to_string_lossy()});
        reqwest::Client::new().post(format!("http://{}/hook", node.hooks)).json(&hook).send().await.unwrap();
        for _ in 0..250 {
            let all = c.list_sessions(req(ListSessionsRequest::default())).await.unwrap().into_inner().sessions;
            if all.iter().any(|s| s.id == id && s.cwd == cwd) {
                return;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        panic!("the hub never heard of the cd");
    };
    let fork = |cwd: &str| ForkRequest {
        node_id: node_id.clone(),
        session_id: id.clone(),
        to_node_id: node_id.clone(),
        cwd: cwd.into(),
        create: true,
        ..Default::default()
    };
    let forked = |cwd: &str, id: &str| {
        let path = saarthi_node::sessions::transcript_path(&claude, cwd, id);
        let lines = std::fs::read_to_string(&path).unwrap();
        // But for the notice, which names the old place.
        (lines.trim_end().rsplit_once('\n').unwrap().0.to_string(), path.with_file_name("memory/codeword.md"))
    };

    gone_to(&mut c, &sub).await;
    let r = c.fork(req(fork(&new))).await.unwrap().into_inner();
    assert!(r.ok, "{}", r.error);
    assert_eq!(r.note, "forked, with 1 of the old project's 1 memory files added here");
    let (lines, carried) = forked(&new, &own_id(&mut c, &r.session_id).await);
    assert!(!lines.contains(&repo), "{lines}");
    assert!(lines.contains(&format!("read {new}/README.md")) && lines.contains(&format!("and {new}/crates/node/x.rs")));
    assert_eq!(std::fs::read_to_string(carried).unwrap(), "LANTERN\n");

    // Into the directory it had gone to, which clients offer first: its paths are right there.
    let r = c.fork(req(fork(&sub))).await.unwrap().into_inner();
    assert!(r.ok, "{}", r.error);
    let (lines, _) = forked(&sub, &own_id(&mut c, &r.session_id).await);
    assert!(lines.contains(&format!("read {repo}/README.md")) && lines.contains(&format!("and {sub}/x.rs")), "{lines}");
    // And into the same one of another checkout, the checkouts correspond.
    std::fs::create_dir_all(root.join("other/.git")).unwrap();
    let r = c.fork(req(fork(&path("other/crates/node")))).await.unwrap().into_inner();
    assert!(r.ok, "{}", r.error);
    let (lines, _) = forked(&path("other/crates/node"), &own_id(&mut c, &r.session_id).await);
    assert!(lines.contains(&format!("read {}/README.md", path("other"))), "{lines}");
    // A directory that only ends like it is a new place for the whole project.
    let r = c.fork(req(fork(&path("like/crates/node")))).await.unwrap().into_inner();
    assert!(r.ok, "{}", r.error);
    let (lines, _) = forked(&path("like/crates/node"), &own_id(&mut c, &r.session_id).await);
    assert!(lines.contains(&format!("read {}/README.md", path("like/crates/node"))), "{lines}");

    // Out of the project altogether, its memory is still the project's.
    gone_to(&mut c, &elsewhere.to_string_lossy()).await;
    let r = c.fork(req(fork(&path("third")))).await.unwrap().into_inner();
    assert!(r.ok, "{}", r.error);
    assert_eq!(r.note, "forked, with 1 of the old project's 1 memory files added here");
    assert!(!forked(&path("third"), &own_id(&mut c, &r.session_id).await).0.contains(&repo));
    hub.stop();
}
