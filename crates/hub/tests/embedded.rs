//! Two nodes built as a library (ADR-0080) in one process, against a real hub on loopback:
//! each registers with a token of its own and lists only the sessions it starts; those run
//! in the node's own Claude config directory, only under the hub's accounts, through a
//! proxy whose socket is in the node's state directory; an app's labels come back with the
//! session and find it (phase item 5); stopping a node ends its sessions. A node whose line
//! in the hub's node-token file names an app is listed as that app's (phase item 16).

mod common;

use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::time::Duration;

use common::{HubProc, fake_claude_api, post_hook, req, through_socket};
use saarthi_node::node::{Hub, Node, Options};
use saarthi_proto::control::v1::control_service_client::ControlServiceClient;
use saarthi_proto::control::v1::*;
use tokio_stream::StreamExt;
use tonic::transport::Channel;

/// Records where it runs and under what, then answers each `user` line with a `result`;
/// exits on EOF.
const FAKE: &str = r#"#!/bin/sh
echo "config=${CLAUDE_CONFIG_DIR:-none} token=${CLAUDE_CODE_OAUTH_TOKEN:-none} socket=${ANTHROPIC_UNIX_SOCKET:-none}" >> LOG
while IFS= read -r line; do
  case "$line" in *'"type":"user"'*) echo '{"type":"result","subtype":"success"}' ;; esac
done
"#;

async fn node(state: &Path, name: &str, token: &str, hub: &str, claude: &Path, root: &Path) -> Node {
    let mut o = Options::new(name, state.to_path_buf());
    o.hub = Some(Hub::direct(format!("http://{hub}"), token));
    o.claude = claude.to_string_lossy().into_owned();
    o.tuning.shell = "/bin/sh".into();
    o.tuning.user_claude = state.join("no-user-claude");
    o.spawn_roots = vec![root.to_path_buf()];
    o.tuning.transcript_poll = Duration::from_millis(20);
    Node::start(o).await.unwrap()
}

async fn node_ids(c: &mut ControlServiceClient<Channel>) -> (String, String) {
    for _ in 0..250 {
        let nodes = c.list_nodes(req(ListNodesRequest {})).await.unwrap().into_inner().nodes;
        let id = |name: &str| nodes.iter().find(|n| n.name == name && n.connected).map(|n| n.id.clone());
        // The hub names a node by its token, whatever it registers as.
        if let (Some(a), Some(b)) = (id("test-node"), id("other-node")) {
            return (a, b);
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    panic!("the two nodes never both connected");
}

/// The nodes that list session `id`, and whether it has ended on each.
async fn listed(c: &mut ControlServiceClient<Channel>, id: &str) -> Vec<(String, bool)> {
    c.list_sessions(req(ListSessionsRequest { node_id: String::new(), include_ended: true, ..Default::default() }))
        .await
        .unwrap()
        .into_inner()
        .sessions
        .into_iter()
        .filter(|s| s.id == id)
        .map(|s| (s.node_id, s.ended_ms.is_some()))
        .collect()
}

async fn wait_for(mut check: impl AsyncFnMut() -> bool, what: &str) {
    for _ in 0..250 {
        if check().await {
            return;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    panic!("never: {what}");
}

/// What a node said while the hub was away reaches it though the node was started again since: a turn's end is read from nothing a second time.
#[tokio::test(flavor = "multi_thread")]
async fn what_the_hub_was_not_told_outlives_the_node() {
    use saarthi_proto::event::v2::{RecordKind, Turn, fact::Body};
    let dir = tempfile::tempdir().unwrap();
    let addr = {
        let free = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        free.local_addr().unwrap().to_string()
    };
    let state = dir.path().join("state");
    let start = || node(&state, "test-node", "t-node", &addr, Path::new(common::NO_CLAUDE), dir.path());
    let first = start().await;
    for (name, more) in [("UserPromptSubmit", ""), ("Stop", r#","last_assistant_message":"done""#)] {
        let hook = format!(r#"{{"hook_event_name":"{name}","session_id":"own","cwd":"/w","prompt_id":"p"{more}}}"#);
        post_hook(first.hook_addr(), hook).await;
    }
    // Said to have ended once no line has come for two seconds.
    let unacked = || std::fs::read(state.join("unacked")).unwrap_or_default();
    wait_for(async || unacked().windows(4).filter(|w| w == b"done").count() == 2, "the turn's end").await;
    first.stop().await;

    let db_path = dir.path().join("hub.db");
    let (hub, _) = HubProc::start(&db_path, &addr);
    let _again = start().await;
    let ids = || std::fs::read_to_string(state.join("session-ids")).unwrap_or_default();
    wait_for(async || ids().ends_with('\n'), "its id").await;
    let ids = ids();
    let id = ids.trim().strip_prefix("own ").unwrap();
    let db = saarthi_hub::db::Db::open(&db_path).await.unwrap();
    wait_for(async || db.turn_end_after(id, 0, "").await.unwrap().is_some(), "the turn's end at the hub").await;
    let events = db.session_events(id, 0, 10).await.unwrap();
    let hooks = events.iter().filter(|(_, r)| r.as_ref().is_some_and(|r| r.kind() == RecordKind::Hook)).count();
    let ended = |b: &Body| matches!(b, Body::Turn(Turn { id, ended: Some(e) }) if id == "p" && e.reply == "done");
    assert!(
        hooks == 2 && events.iter().flat_map(|(e, _)| &e.facts).any(|f| ended(f.body.as_ref().unwrap())),
        "{events:?}"
    );
    wait_for(async || unacked().is_empty(), "the file emptied").await;
    hub.stop();
}

#[tokio::test(flavor = "multi_thread")]
async fn two_embedded_nodes_in_one_process_keep_to_their_own_sessions() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("work");
    std::fs::create_dir_all(root.join("repo")).unwrap();
    let log = dir.path().join("starts.log");
    let fake = dir.path().join("claude");
    std::fs::write(&fake, FAKE.replace("LOG", &format!("'{}'", log.display()))).unwrap();
    std::fs::set_permissions(&fake, std::fs::Permissions::from_mode(0o755)).unwrap();
    let (hub, addr) =
        HubProc::start_relaying(&dir.path().join("hub.db"), "127.0.0.1:0", "work tok-work\n", &fake_claude_api().await);

    let (sa, sb) = (dir.path().join("a"), dir.path().join("b"));
    let a = node(&sa, "app-a", "t-node", &addr, &fake, &root).await;
    let b = node(&sb, "app-b", "t-node-2", &addr, &fake, &root).await;
    let mut c = ControlServiceClient::connect(format!("http://{addr}")).await.unwrap();
    let (ida, idb) = node_ids(&mut c).await;
    let spawn = |claude_token: Option<&str>| SpawnRequest {
        node_id: ida.clone(),
        cwd: root.canonicalize().unwrap().join("repo").to_string_lossy().into_owned(),
        prompt: "hello".into(),
        model: String::new(),
        create: false,
        permission_mode: String::new(),
        profile: String::new(),
        claude_token: claude_token.map(str::to_string),
        // An app's own labels, to find its work again (phase item 5).
        labels: [("job".to_string(), "1234".to_string())].into(),
    };

    // Its config dir has no login: without a hub token there is nothing to run under.
    let r = c.spawn(req(spawn(None))).await.unwrap().into_inner();
    assert!(!r.ok);
    assert!(r.error.contains("only under the hub's accounts"), "{}", r.error);
    assert!(!log.exists(), "nothing started");

    // Watches that keep the app's sessions, and ones started at a machine (phase item 6).
    let watch = |launched_by: &str| WatchRequest { launched_by: launched_by.into(), ..Default::default() };
    let mut mine = c.watch(req(watch("client:test-client"))).await.unwrap().into_inner();
    let mut by_hand = c.watch(req(watch("node:"))).await.unwrap().into_inner();

    let r = c.spawn(req(spawn(Some("work")))).await.unwrap().into_inner();
    assert!(r.ok, "{}", r.error);
    let id = r.session_id;
    wait_for(async || log.exists(), "the session started").await;
    let start = std::fs::read_to_string(&log).unwrap();
    let start = start.lines().next().unwrap();
    assert!(
        start.starts_with(&format!("config={} token=saarthi-proxied socket=", sa.join("claude").display())),
        "{start}"
    );
    let socket = Path::new(start.rsplit_once("socket=").unwrap().1);
    assert_eq!(socket.parent().unwrap(), sa.join("api"));
    let (status, json) = through_socket(socket, "/v1/messages?beta=true").await;
    assert!(status.contains("200"), "{status}");
    assert_eq!(json["auth"], "Bearer tok-work");

    // Listed under the node that started it and no other.
    wait_for(async || listed(&mut c, &id).await == [(ida.clone(), false)], "listed under a alone").await;
    assert_ne!(ida, idb);

    // With the app's labels, and found by them; launched by the app's client.
    let by_label = |job: &str| ListSessionsRequest {
        node_id: String::new(),
        include_ended: true,
        labels: [("job".to_string(), job.to_string())].into(),
        launched_by: String::new(),
    };
    let found = c.list_sessions(req(by_label("1234"))).await.unwrap().into_inner().sessions;
    assert_eq!(found.iter().map(|s| s.id.as_str()).collect::<Vec<_>>(), [id.as_str()]);
    assert_eq!(found[0].labels["job"], "1234");
    assert_eq!(found[0].launched_by, "client:test-client");
    assert!(c.list_sessions(req(by_label("9"))).await.unwrap().into_inner().sessions.is_empty());
    // And by launcher: this client, every client, not those started at a machine.
    let by = |l: &str| ListSessionsRequest { include_ended: true, launched_by: l.into(), ..Default::default() };
    for (l, n) in [("client:test-client", 1), ("client:", 1), ("node:", 0), ("client:other", 0)] {
        assert_eq!(c.list_sessions(req(by(l))).await.unwrap().into_inner().sessions.len(), n, "{l}");
    }
    // The hub tells a client its own name as a launcher.
    assert_eq!(c.list_nodes(req(ListNodesRequest {})).await.unwrap().into_inner().you, "client:test-client");
    // The watch on this client's sessions saw it; the one on machines' saw no session.
    let session_in = async |w: &mut tonic::Streaming<Update>, wait: Duration| {
        let deadline = tokio::time::Instant::now() + wait;
        while let Ok(Some(Ok(u))) = tokio::time::timeout_at(deadline, w.next()).await {
            if let Some(update::Body::Session(s)) = u.body {
                return Some(s.id);
            }
        }
        None
    };
    assert_eq!(session_in(&mut mine, Duration::from_secs(5)).await.as_deref(), Some(id.as_str()));
    assert_eq!(session_in(&mut by_hand, Duration::from_millis(500)).await, None);
    let bad = SpawnRequest { labels: [("no spaces".to_string(), String::new())].into(), ..spawn(Some("work")) };
    let e = c.spawn(req(bad)).await.unwrap_err();
    assert_eq!(e.code(), tonic::Code::InvalidArgument, "{e}");

    // Stopping a ends its session; b goes on.
    a.stop().await;
    wait_for(async || listed(&mut c, &id).await == [(ida.clone(), true)], "the session ended").await;
    let nodes = c.list_nodes(req(ListNodesRequest {})).await.unwrap().into_inner().nodes;
    assert!(nodes.iter().any(|n| n.id == idb && n.connected));
    b.stop().await;
    hub.stop();
}

/// The app a node is embedded in is what the hub's token file says (`app=test-client` on
/// `app-node`'s line), never what the node calls itself; a node without one is a machine.
#[tokio::test(flavor = "multi_thread")]
async fn a_node_is_the_app_s_its_token_line_names() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("work");
    std::fs::create_dir_all(&root).unwrap();
    let (hub, addr) = HubProc::start(&dir.path().join("hub.db"), "127.0.0.1:0");
    let claude = Path::new("/usr/bin/false");
    let embedded = node(&dir.path().join("a"), "reports-node", "t-app", &addr, claude, &root).await;
    let machine = node(&dir.path().join("m"), "laptop", "t-node", &addr, claude, &root).await;
    let mut c = ControlServiceClient::connect(format!("http://{addr}")).await.unwrap();
    let mut apps = Vec::new();
    wait_for(
        async || {
            let r = c.list_nodes(req(ListNodesRequest {})).await.unwrap().into_inner();
            apps = r.nodes.iter().filter(|n| n.connected).map(|n| (n.name.clone(), n.app.clone())).collect();
            apps.sort();
            apps.len() == 2
        },
        "both nodes connected",
    )
    .await;
    assert_eq!(
        apps,
        [("app-node".to_string(), "client:test-client".to_string()), ("test-node".to_string(), String::new())]
    );
    // The app knows its own node by comparing with what the hub calls it.
    let you = c.list_nodes(req(ListNodesRequest {})).await.unwrap().into_inner().you;
    assert_eq!(you, "client:test-client");
    embedded.stop().await;
    machine.stop().await;
    hub.stop();
}
