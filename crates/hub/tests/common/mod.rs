//! A real hub and a real node on loopback, shared by the hub's end-to-end tests.
#![allow(dead_code)]

use std::sync::Arc;
use std::time::Duration;

use saarthi_hub::claude_tokens::ClaudeTokens;
use saarthi_hub::db::Db;
use saarthi_hub::live::Live;
use saarthi_hub::node_service::Hub;
use saarthi_hub::tokens::Tokens;
use saarthi_node::link;
use saarthi_node::outbox::Outbox;
use saarthi_node::pending::Pending;
use saarthi_node::sessions::Sessions;
use saarthi_proto::control::v1::ListSessionsRequest;
use saarthi_proto::control::v1::control_service_client::ControlServiceClient;
use tokio::net::TcpListener;
use tokio::task::JoinHandle;
use tonic::transport::Channel;

/// A second node token, for a test with two nodes.
pub const TOKENS: &str = "test-node t-node\nother-node t-node-2\napp-node t-app app=test-client\n";
pub const CLIENT_TOKENS: &str = "test-client t-client\n";

/// A request from the client of [`CLIENT_TOKENS`].
pub fn req<T>(body: T) -> tonic::Request<T> {
    let mut r = tonic::Request::new(body);
    r.metadata_mut().insert("authorization", "Bearer t-client".parse().unwrap());
    r
}

/// Says a line of a session's transcript, as the node's tailer does.
pub async fn say_line(outbox: &Outbox, session: &str, raw: String) {
    use saarthi_harness::{Harness, claude::Claude, wire};
    let records = Claude.records().unwrap();
    let line = records.read(&raw, true).unwrap();
    let facts = wire::of_record(&line, &records.facts(&line, &mut Default::default()));
    outbox.record(session, saarthi_node::transcript::line_record(&line), facts, 1, None).await;
}

/// The harness's own id of the session called `id`, once its node has reported it: what its
/// transcript is named by.
pub async fn own_id(c: &mut ControlServiceClient<Channel>, id: &str) -> String {
    for _ in 0..250 {
        let all = ListSessionsRequest { include_ended: true, ..Default::default() };
        let sessions = c.list_sessions(req(all)).await.unwrap().into_inner().sessions;
        if let Some(s) = sessions.into_iter().find(|s| s.id == id) {
            return s.harness_session;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    panic!("session {id} never showed");
}

/// A hub on its own runtime in its own thread, so stopping it drops every connection and
/// task it had, as a process exit would.
pub struct HubProc {
    stop: Option<tokio::sync::oneshot::Sender<()>>,
    thread: Option<std::thread::JoinHandle<()>>,
}

impl HubProc {
    pub fn start(db_path: &std::path::Path, addr: &str) -> (Self, String) {
        Self::start_with(db_path, addr, None)
    }

    /// The same, publishing notifications to an ntfy topic URL.
    pub fn start_with(db_path: &std::path::Path, addr: &str, ntfy: Option<String>) -> (Self, String) {
        Self::start_full(db_path, addr, ntfy, "")
    }

    /// The same, holding Claude tokens, with usage probes run on `node` about every `every`,
    /// the first at once (ADR-0043).
    pub fn start_probing(
        db_path: &std::path::Path,
        addr: &str,
        claude_tokens: &str,
        node: &str,
        every: Duration,
    ) -> (Self, String) {
        Self::start_inner(
            db_path,
            addr,
            None,
            claude_tokens,
            Some((node.to_string(), every)),
            saarthi_hub::claude_api::UPSTREAM,
        )
    }

    /// The same, holding Claude tokens and relaying nodes' Claude API requests to
    /// `upstream` instead of Anthropic (ADR-0051).
    pub fn start_relaying(
        db_path: &std::path::Path,
        addr: &str,
        claude_tokens: &str,
        upstream: &str,
    ) -> (Self, String) {
        Self::start_inner(db_path, addr, None, claude_tokens, None, upstream)
    }

    /// The same, holding the named Claude tokens of a `--claude-tokens` file's text.
    pub fn start_full(
        db_path: &std::path::Path,
        addr: &str,
        ntfy: Option<String>,
        claude_tokens: &str,
    ) -> (Self, String) {
        Self::start_inner(db_path, addr, ntfy, claude_tokens, None, saarthi_hub::claude_api::UPSTREAM)
    }

    /// The same, deciding by `policies` (ADR-0081) instead of the default set.
    pub fn start_with_policies(db_path: &std::path::Path, addr: &str, policies: &str) -> (Self, String) {
        Self::start_inner_with(db_path, addr, None, "", None, saarthi_hub::claude_api::UPSTREAM, policies)
    }

    /// The same, holding Claude tokens and relaying to `upstream`, under `policies`.
    pub fn start_relaying_with_policies(
        db_path: &std::path::Path,
        addr: &str,
        claude_tokens: &str,
        upstream: &str,
        policies: &str,
    ) -> (Self, String) {
        Self::start_inner_with(db_path, addr, None, claude_tokens, None, upstream, policies)
    }

    fn start_inner(
        db_path: &std::path::Path,
        addr: &str,
        ntfy: Option<String>,
        claude_tokens: &str,
        probes: Option<(String, Duration)>,
        upstream: &str,
    ) -> (Self, String) {
        Self::start_inner_with(
            db_path,
            addr,
            ntfy,
            claude_tokens,
            probes,
            upstream,
            saarthi_hub::authz::DEFAULT_POLICIES,
        )
    }

    fn start_inner_with(
        db_path: &std::path::Path,
        addr: &str,
        ntfy: Option<String>,
        claude_tokens: &str,
        probes: Option<(String, Duration)>,
        upstream: &str,
        policies: &str,
    ) -> (Self, String) {
        let policies = policies.to_string();
        let claude_tokens = claude_tokens.to_string();
        let upstream = upstream.to_string();
        let (stop, stopped) = tokio::sync::oneshot::channel();
        let (bound_tx, bound_rx) = std::sync::mpsc::channel();
        let (db_path, addr) = (db_path.to_path_buf(), addr.to_string());
        let thread = std::thread::spawn(move || {
            let rt = tokio::runtime::Runtime::new().unwrap();
            rt.block_on(async move {
                let db = Db::open(&db_path).await.unwrap();
                let claude_tokens = ClaudeTokens::parse(&claude_tokens).unwrap();
                let fps: Vec<(String, String)> = claude_tokens.fingerprints();
                db.sync_claude_tokens(&fps, saarthi_hub::node_service::now_ms()).await.unwrap();
                let listener = TcpListener::bind(&addr).await.unwrap();
                bound_tx.send(listener.local_addr().unwrap().to_string()).unwrap();
                let authz = saarthi_hub::authz::Authz::new(
                    &policies,
                    Tokens::parse(CLIENT_TOKENS).unwrap().names().iter().map(String::as_str),
                    claude_tokens.names().iter().map(String::as_str),
                )
                .unwrap();
                authz.fill(&db).await.unwrap();
                authz.load_stored(&db).await.unwrap();
                authz.record_refusals(db.clone());
                let authz = Arc::new(authz);
                let hub = Hub {
                    notifier: Arc::new(
                        saarthi_hub::notify::Notifier::new(ntfy, db.clone(), Vec::new())
                            .quiet(Default::default(), Default::default())
                            .heard_by(authz.clone()),
                    ),
                    authz,
                    activity: saarthi_hub::activity::Activity::new(db.clone()),
                    secrets_key: None,
                    db,
                    node_tokens: Arc::new(Tokens::parse(TOKENS).unwrap()),
                    client_tokens: Arc::new(Tokens::parse(CLIENT_TOKENS).unwrap()),
                    claude_tokens: Arc::new(claude_tokens),
                    claude_api: Arc::new(saarthi_hub::claude_api::ClaudeApi::new(&upstream)),
                    live: Live::new(),
                    admin_origin: None,
                };
                if let Some((node, every)) = probes {
                    tokio::spawn(saarthi_hub::run_usage_probes(hub.clone(), node, every, Duration::from_millis(1)));
                }
                tokio::select! {
                    r = saarthi_hub::serve(listener, hub) => r.unwrap(),
                    _ = stopped => {}
                }
            });
            rt.shutdown_timeout(Duration::ZERO);
        });
        let addr = bound_rx.recv().unwrap();
        (Self { stop: Some(stop), thread: Some(thread) }, addr)
    }

    pub fn stop(mut self) {
        let _ = self.stop.take().unwrap().send(());
        self.thread.take().unwrap().join().unwrap();
    }
}

/// A node as `saarthi-node serve --hub` runs it: its outbox draining into a link to the hub,
/// and its hook endpoint on a free port holding PermissionRequest for `hold`.
pub struct NodeProc {
    pub outbox: Outbox,
    pub sessions: Arc<Sessions>,
    pub pending: Arc<Pending>,
    pub hooks: std::net::SocketAddr,
    pub task: JoinHandle<()>,
    /// The shell holder's socket (ADR-0078), in a directory that lives as long as the node.
    pub shells: std::path::PathBuf,
    _shells_dir: tempfile::TempDir,
}

pub async fn start_node(hub_addr: &str, token: &str, claude_dir: &std::path::Path, hold: Duration) -> NodeProc {
    start_spawning_node(hub_addr, token, claude_dir, hold, "claude", &[], Default::default()).await
}

/// The same, reaching the hub as `hub` says, such as through a tailnet identity of its own.
pub async fn start_node_at(hub: link::HubAddr, token: &str, claude_dir: &std::path::Path, hold: Duration) -> NodeProc {
    start_node_full(hub, token, claude_dir, hold, "claude", &[], Default::default(), Default::default()).await
}

/// The same, allowed to spawn sessions under `roots` with `claude` as the program.
pub async fn start_spawning_node(
    hub_addr: &str,
    token: &str,
    claude_dir: &std::path::Path,
    hold: Duration,
    claude: &str,
    roots: &[std::path::PathBuf],
    contained: saarthi_node::spawner::Contained,
) -> NodeProc {
    start_node_full(direct(hub_addr), token, claude_dir, hold, claude, roots, contained, Default::default()).await
}

/// A node offering local services through the hub (ADR-0052).
pub async fn start_serving_node(
    hub_addr: &str,
    token: &str,
    claude_dir: &std::path::Path,
    services: Arc<saarthi_node::services::Services>,
) -> NodeProc {
    let hold = Duration::from_secs(30);
    start_node_full(direct(hub_addr), token, claude_dir, hold, "claude", &[], Default::default(), services).await
}

fn direct(hub_addr: &str) -> link::HubAddr {
    link::HubAddr::direct(format!("http://{hub_addr}"))
}

#[allow(clippy::too_many_arguments)]
async fn start_node_full(
    hub: link::HubAddr,
    token: &str,
    claude_dir: &std::path::Path,
    hold: Duration,
    claude: &str,
    roots: &[std::path::PathBuf],
    contained: saarthi_node::spawner::Contained,
    services: Arc<saarthi_node::services::Services>,
) -> NodeProc {
    let (outbox, rx) = Outbox::new(1024);
    // What the tests' own hooks and lines are of goes by the same name at the hub.
    let own = "s1 s2 s3 a b ghost earlier titled s-wrapped s-term mine theirs spawned lost kept";
    own.split(' ').for_each(|s| outbox.ids().bind(s, s));
    let sessions =
        Arc::new(Sessions::new(claude_dir.to_path_buf(), outbox.clone(), Duration::from_millis(20), Vec::new()));
    let pending = Pending::new(outbox.clone());
    // A shell holder of its own, in this process (ADR-0078).
    let shells_dir = tempfile::tempdir().unwrap();
    let shells = shells_dir.path().join("shells.sock");
    let socket = shells.clone();
    tokio::spawn(async move { saarthi_node::shells::serve(&socket).await });
    let hub = saarthi_node::hub_client::HubClient::new(hub, token.to_string());
    let cfg = link::Config {
        hub: hub.clone(),
        name: "test-node".to_string(),
        buffer_cap: 100_000,
        unacked: None,
        terminal: Some("/bin/sh".into()),
        shells: shells.clone(),
    };
    let wrappers = saarthi_node::wrapper::Wrappers::new(sessions.clone(), pending.clone(), Some(hub.clone()));
    let spawner = saarthi_node::spawner::Spawner::new(
        claude.into(),
        "/bin/sh".into(),
        roots,
        None,
        contained,
        sessions.clone(),
        Some(hub),
    );
    let parts = link::Parts {
        sessions: sessions.clone(),
        pending: pending.clone(),
        wrappers,
        spawner,
        keep_awake: Default::default(),
        services,
        queue: saarthi_node::queue::Queue::new(sessions.clone()),
        uploads: std::env::temp_dir().join("saarthi-test-uploads"),
    };
    link::run_queue(&parts);
    let task = tokio::spawn(link::run(cfg, rx, parts));
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let hooks = listener.local_addr().unwrap();
    let hold = saarthi_node::hooks::Hold {
        pending: pending.clone(),
        duration: hold,
        wrapped_duration: hold,
        upload_roots: Vec::new(),
    };
    let app = saarthi_node::hooks::router(outbox.clone(), sessions.clone(), Some(hold));
    tokio::spawn(async move { axum_serve(listener, app).await });
    NodeProc { outbox, sessions, pending, hooks, task, shells, _shells_dir: shells_dir }
}

async fn axum_serve(listener: TcpListener, app: axum::Router) {
    let _ = axum::serve(listener, app).await;
}

/// Posts a hook input the way Claude Code does and returns the response body.
pub async fn post_hook(addr: std::net::SocketAddr, body: String) -> String {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let mut stream = tokio::net::TcpStream::connect(addr).await.unwrap();
    let request = format!(
        "POST /hook HTTP/1.1\r\nHost: {addr}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    );
    stream.write_all(request.as_bytes()).await.unwrap();
    let mut reply = String::new();
    stream.read_to_string(&mut reply).await.unwrap();
    reply.split("\r\n\r\n").nth(1).unwrap_or_default().to_string()
}

/// A stand-in for Anthropic's API on plain HTTP (ADR-0051): answers every request with the
/// credential and path it got, and the unified rate-limit headers of an account at 57% of
/// its five-hour window and 13% of its week.
pub async fn fake_claude_api() -> String {
    let app = axum::Router::new().fallback(|req: axum::extract::Request| async move {
        let auth = req
            .headers()
            .get("authorization")
            .map(|v| v.to_str().unwrap().to_string())
            .unwrap_or_default();
        let key = req.headers().contains_key("x-api-key");
        let path = req.uri().to_string();
        let body = axum::body::to_bytes(req.into_body(), 1 << 20).await.unwrap();
        let mut json = serde_json::json!({
            "auth": auth, "x_api_key": key, "path": path, "body": String::from_utf8_lossy(&body),
        });
        // The Models API (ADR-0093): one model named for the credential it was asked with,
        // one retired; the echo stays in `data`'s sibling.
        if path.starts_with("/v1/models") {
            json = serde_json::json!({"data": [
                {"id": "claude-opus-5-6", "display_name": auth, "line": "opus", "lifecycle": "active",
                 "created_at": "2026-12-21T00:00:00Z",
                 "capabilities": {"effort": {"supported": true, "low": {"supported": true}, "max": {"supported": true}}}},
                {"id": "claude-opus-4-5", "display_name": "Claude Opus 4.5", "line": "opus", "lifecycle": "deprecated",
                 "created_at": "2025-11-24T00:00:00Z", "capabilities": {}},
            ], "has_more": false, "echo": json});
        }
        // each answer's id, as the API names it in a header and Claude Code in the transcript
        static ANSWERS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let request_id = format!("req_{}", ANSWERS.fetch_add(1, std::sync::atomic::Ordering::SeqCst));
        (
            [
                ("anthropic-ratelimit-unified-5h-utilization", "0.57".to_string()),
                ("anthropic-ratelimit-unified-5h-reset", "1794670200".to_string()),
                ("anthropic-ratelimit-unified-7d-utilization", "0.13".to_string()),
                ("anthropic-ratelimit-unified-7d-reset", "1795172400".to_string()),
                ("content-type", "application/json".to_string()),
                ("request-id", request_id),
            ],
            json.to_string(),
        )
    });
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(axum_serve(listener, app));
    format!("http://{addr}")
}

/// Sends a Claude API request the way a proxied claude does, as plain HTTP over its unix
/// socket, and returns the status line and the JSON the fake API answered with.
pub async fn through_socket(socket: &std::path::Path, path: &str) -> (String, serde_json::Value) {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let mut s = tokio::net::UnixStream::connect(socket).await.unwrap();
    let request = format!(
        "POST {path} HTTP/1.1\r\nHost: api.anthropic.com\r\nAuthorization: Bearer saarthi-proxied\r\n\
         x-api-key: nope\r\nContent-Length: 5\r\nConnection: close\r\n\r\nhello"
    );
    s.write_all(request.as_bytes()).await.unwrap();
    let mut out = String::new();
    s.read_to_string(&mut out).await.unwrap();
    let status = out.lines().next().unwrap_or_default().to_string();
    // Streamed back, so chunked: the JSON is the one object in the body.
    let json = match (out.find('{'), out.rfind('}')) {
        (Some(a), Some(b)) => serde_json::from_str(&out[a..=b]).unwrap_or_default(),
        _ => serde_json::Value::Null,
    };
    (status, json)
}
