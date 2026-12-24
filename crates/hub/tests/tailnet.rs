//! A node linking to the hub over a tailnet, each through an identity of its own (ADR-0048).
//! Tests cannot reach a tailnet's control server, so this runs only when
//! `SAARTHI_TAILNET_AUTHKEY_FILE` names a file holding a reusable, pre-approved auth key;
//! both identities are ephemeral and leave the tailnet soon after the test. No tailnet of
//! anybody's is needed: `spikes/20-tailnet-crate/with-headscale.sh <scratch directory> cargo test
//! -p saarthi-hub --test tailnet` gives them a control server of their own on loopback, which can
//! log an identity out too ([[EXP-20261224-hd4vct]]).

mod common;

use std::sync::Arc;
use std::time::Duration;

use saarthi_hub::claude_tokens::ClaudeTokens;
use saarthi_hub::db::Db;
use saarthi_hub::live::Live;
use saarthi_hub::node_service::Hub;
use saarthi_hub::tokens::Tokens;
use saarthi_proto::control::v1::ListNodesRequest;
use saarthi_proto::control::v1::control_service_client::ControlServiceClient;
use saarthi_tailnet::{Options, Tailnet};

fn hub(db: Db) -> Hub {
    Hub {
        notifier: Arc::new(saarthi_hub::notify::Notifier::new(None, db.clone(), Vec::new())),
        activity: saarthi_hub::activity::Activity::new(db.clone()),
        secrets_key: None,
        db,
        node_tokens: Arc::new(Tokens::parse(common::TOKENS).unwrap()),
        client_tokens: Arc::new(Tokens::parse(common::CLIENT_TOKENS).unwrap()),
        claude_tokens: Arc::new(ClaudeTokens::parse("").unwrap()),
        claude_api: Arc::new(saarthi_hub::claude_api::ClaudeApi::new(saarthi_hub::claude_api::UPSTREAM)),
        live: Live::new(),
        admin_origin: None,
        authz: Arc::new(
            saarthi_hub::authz::Authz::new(
                saarthi_hub::authz::DEFAULT_POLICIES,
                Tokens::parse(common::CLIENT_TOKENS).unwrap().names().iter().map(String::as_str),
                [],
            )
            .unwrap(),
        ),
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_node_links_over_the_tailnet_and_the_hub_records_who_it_is() {
    let Ok(key) = std::env::var("SAARTHI_TAILNET_AUTHKEY_FILE") else {
        eprintln!("skipped: SAARTHI_TAILNET_AUTHKEY_FILE is not set");
        return;
    };
    let dir = tempfile::tempdir().unwrap();
    // Fresh names each run, so a dial never reaches an earlier run's machine.
    let run = uuid::Uuid::new_v4().simple().to_string()[..6].to_string();
    let (hub_host, node_host) = (format!("saarthi-test-hub-{run}"), format!("saarthi-test-node-{run}"));
    let start = |name: &str, host: &str| {
        Tailnet::start(Options {
            name: name.to_string(),
            dir: dir.path().join(name),
            hostname: host.to_string(),
            authkey: Some(saarthi_tailnet::AuthKey::File(key.clone().into())),
            ephemeral: true,
            give_up_after: None,
        })
    };
    let (hub_tailnet, node_tailnet) = tokio::join!(start("home", &hub_host), start("hub", &node_host));
    let (hub_tailnet, node_tailnet) = (hub_tailnet.unwrap(), node_tailnet.unwrap());

    let db = Db::open(&dir.path().join("hub.db")).await.unwrap();
    let hub = hub(db.clone());
    let serving = hub_tailnet.clone();
    tokio::spawn(async move { saarthi_hub::serve_tailnet(&serving, 7700, hub).await });

    let addr = saarthi_node::link::HubAddr::via_tailnet(format!("http://{hub_host}:7700"));
    addr.tailnet_up(node_tailnet);
    let claude = tempfile::tempdir().unwrap();
    let _node = common::start_node_at(addr, "t-node", claude.path(), Duration::from_secs(5)).await;

    let deadline = tokio::time::Instant::now() + Duration::from_secs(60);
    let node = loop {
        let nodes = db.nodes().await.unwrap();
        if let Some(n) = nodes.into_iter().find(|n| !n.tailnet.is_empty()) {
            break n;
        }
        assert!(tokio::time::Instant::now() < deadline, "the node never linked over the tailnet");
        tokio::time::sleep(Duration::from_millis(200)).await;
    };
    assert_eq!(node.name, "test-node");
    assert_eq!(node.tailnet, "home");
    assert!(node.tailnet_peer.starts_with(&format!("{node_host} (")), "peer recorded as {:?}", node.tailnet_peer);
}

/// A node the tailnet logs out joins again with its key and links to the hub, the same node as
/// before, with nobody starting it again. Runs only beside a headscale, which `HEADSCALE` says
/// how to command.
#[tokio::test(flavor = "multi_thread")]
async fn a_node_the_tailnet_logs_out_joins_again() {
    let (Ok(key), Ok(headscale)) = (std::env::var("SAARTHI_TAILNET_AUTHKEY_FILE"), std::env::var("HEADSCALE")) else {
        eprintln!("skipped: HEADSCALE is not set");
        return;
    };
    let dir = tempfile::tempdir().unwrap();
    let hub_host = "saarthi-test-hub-out";
    let tailnet = Tailnet::start(Options {
        name: "home".into(),
        dir: dir.path().join("home"),
        hostname: hub_host.into(),
        authkey: Some(saarthi_tailnet::AuthKey::File(key.clone().into())),
        ephemeral: true,
        give_up_after: None,
    })
    .await
    .unwrap();
    let hub = hub(Db::open(&dir.path().join("hub.db")).await.unwrap());
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(saarthi_hub::serve(listener, hub.clone()));
    tokio::spawn(async move { saarthi_hub::serve_tailnet(&tailnet, 7700, hub).await });

    let mut opts = saarthi_node::node::Options::new("test-node", dir.path().join("node"));
    let mut to = saarthi_node::node::Hub::direct("", "t-node");
    to.addr = saarthi_node::link::HubAddr::via_tailnet(format!("http://{hub_host}:7700"));
    to.tailnet.authkey = Some(saarthi_tailnet::AuthKey::File(key.into()));
    to.tailnet.hostname = Some("saarthi-test-out".into());
    opts.hub = Some(to);
    opts.user_claude = dir.path().join("no-user-claude");
    let _node = saarthi_node::node::Node::start(opts).await.unwrap();

    let mut c = ControlServiceClient::connect(format!("http://{addr}")).await.unwrap();
    let mut linked = async |want: bool| {
        let wait = tokio::time::timeout(Duration::from_secs(120), async {
            loop {
                let nodes = c.list_nodes(common::req(ListNodesRequest {})).await.unwrap().into_inner().nodes;
                match nodes.first() {
                    Some(n) if n.connected == want => return n.id.clone(),
                    _ => tokio::time::sleep(Duration::from_millis(200)).await,
                }
            }
        });
        wait.await.unwrap_or_else(|_| panic!("the node was never linked: {want}"))
    };
    let before = linked(true).await;
    let command = |args: String| {
        let out = std::process::Command::new("sh").arg("-c").arg(format!("{headscale} {args}")).output().unwrap();
        assert!(out.status.success(), "{args}: {}", String::from_utf8_lossy(&out.stderr));
        out.stdout
    };
    let machines: Vec<serde_json::Value> = serde_json::from_slice(&command("nodes list -o json".into())).unwrap();
    let out = machines.iter().find(|m| m["given_name"] == "saarthi-test-out").expect("the node at headscale");
    command(format!("nodes expire --force -i {}", out["id"]));
    let out_at = std::time::Instant::now();
    linked(false).await;
    eprintln!("unlinked after {:?}", out_at.elapsed());
    assert_eq!(linked(true).await, before);
    eprintln!("linked again after {:?}", out_at.elapsed());
}

/// What the process logs, for a test to read.
#[derive(Clone, Default)]
struct Log(Arc<std::sync::Mutex<Vec<u8>>>);

impl std::io::Write for Log {
    fn write(&mut self, b: &[u8]) -> std::io::Result<usize> {
        self.0.lock().unwrap().extend(b);
        Ok(b.len())
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

/// A node started again after the tailnet logged it out, with its key gone, says so, and joins
/// once there is a key. Beside a headscale, as the one above.
#[tokio::test(flavor = "multi_thread")]
async fn a_node_started_while_logged_out_says_so_and_takes_a_key() {
    let (Ok(key), Ok(headscale)) = (std::env::var("SAARTHI_TAILNET_AUTHKEY_FILE"), std::env::var("HEADSCALE")) else {
        eprintln!("skipped: HEADSCALE is not set");
        return;
    };
    let log = Log::default();
    let to = log.clone();
    let _ = tracing_subscriber::fmt().with_ansi(false).with_writer(move || to.clone()).try_init();
    let said = |text: &str| String::from_utf8_lossy(&log.0.lock().unwrap()).contains(text);
    let dir = tempfile::tempdir().unwrap();
    let hub_host = "saarthi-test-hub-again";
    let tailnet = Tailnet::start(Options {
        name: "home".into(),
        dir: dir.path().join("home"),
        hostname: hub_host.into(),
        authkey: Some(saarthi_tailnet::AuthKey::File(key.clone().into())),
        ephemeral: true,
        give_up_after: None,
    })
    .await
    .unwrap();
    let db = Db::open(&dir.path().join("hub.db")).await.unwrap();
    let hub = hub(db.clone());
    let live = hub.live.clone();
    tokio::spawn(async move { saarthi_hub::serve_tailnet(&tailnet, 7700, hub).await });

    let own_key = dir.path().join("key");
    std::fs::copy(&key, &own_key).unwrap();
    let start = || {
        let mut opts = saarthi_node::node::Options::new("test-node", dir.path().join("node"));
        let mut to = saarthi_node::node::Hub::direct("", "t-node");
        to.addr = saarthi_node::link::HubAddr::via_tailnet(format!("http://{hub_host}:7700"));
        to.tailnet.authkey = Some(saarthi_tailnet::AuthKey::File(own_key.clone()));
        to.tailnet.hostname = Some("saarthi-test-again".into());
        opts.hub = Some(to);
        opts.user_claude = dir.path().join("no-user-claude");
        saarthi_node::node::Node::start(opts)
    };
    let linked = async || {
        let wait = async {
            loop {
                if let Some(n) = db.nodes().await.unwrap().first()
                    && live.spawning(&n.id).await.is_some()
                {
                    return n.id.clone();
                }
                tokio::time::sleep(Duration::from_millis(100)).await;
            }
        };
        tokio::time::timeout(Duration::from_secs(120), wait).await.expect("the node was never linked")
    };
    let node = start().await.unwrap();
    let before = linked().await;
    node.stop().await;
    while live.spawning(&before).await.is_some() {
        tokio::time::sleep(Duration::from_millis(100)).await;
    }

    let command = |args: String| {
        let out = std::process::Command::new("sh").arg("-c").arg(format!("{headscale} {args}")).output().unwrap();
        assert!(out.status.success(), "{args}: {}", String::from_utf8_lossy(&out.stderr));
        out.stdout
    };
    let machines: Vec<serde_json::Value> = serde_json::from_slice(&command("nodes list -o json".into())).unwrap();
    let out = machines.iter().find(|m| m["given_name"] == "saarthi-test-again").expect("the node at headscale");
    command(format!("nodes expire --force -i {}", out["id"]));
    std::fs::remove_file(&own_key).unwrap();

    let started = std::time::Instant::now();
    let _node = start().await.unwrap();
    while !said("no auth key to log in with") {
        assert!(started.elapsed() < Duration::from_secs(90), "not a word of it: {}", {
            String::from_utf8_lossy(&log.0.lock().unwrap()).into_owned()
        });
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    eprintln!("said so after {:?}", started.elapsed());
    std::fs::copy(&key, &own_key).unwrap();
    let given = std::time::Instant::now();
    assert_eq!(linked().await, before);
    eprintln!("linked {:?} after the key came", given.elapsed());
}
