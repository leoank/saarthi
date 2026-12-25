//! EXP-20261225-fwr5vj: one client on a machine's socket, while the hub is stopped and started again. `away <folder>` with a
//! stand-in for claude; `away <folder> --real` with the real one, itself under `saarthi run`, at most five turns of haiku.

mod local;
mod node;
mod socket;

use std::collections::BTreeMap;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};

use saarthi_hub::{config::Config, node_service::Hub, tokens::Tokens};
use saarthi_proto::control::v2::{self as c, *};
use saarthi_proto::event::v2::{Event, fact::Body};
use saarthi_proto::failure::why;
use tokio::sync::{oneshot, watch};
use tokio_stream::StreamExt;
use tonic::transport::{Channel, Endpoint};
use tonic::{Request, Status};

/// The hub on a runtime of its own: stopped, every connection and task it had is gone, as with its process.
struct HubProc(oneshot::Sender<()>, std::thread::JoinHandle<()>);

impl HubProc {
    fn start(db: &Path, port: u16) -> Self {
        let (stop, stopped) = oneshot::channel();
        let (bound, is_bound) = std::sync::mpsc::channel();
        let tokens = |text| Tokens::parse(text).unwrap();
        let cfg = Config::new(db.into(), tokens("machine t-node\n"), tokens("machine t-machine\nphone t-phone\n"));
        let thread = std::thread::spawn(move || {
            let rt = tokio::runtime::Runtime::new().unwrap();
            let db = rt.block_on(async move {
                let hub = Hub::build(cfg).await.unwrap();
                let (db, listener) = (hub.db.clone(), tokio::net::TcpListener::bind(("127.0.0.1", port)).await.unwrap());
                bound.send(()).unwrap();
                tokio::select! {
                    r = saarthi_hub::serve(listener, hub) => r.unwrap(),
                    _ = stopped => {}
                }
                db
            });
            rt.shutdown_timeout(Duration::ZERO);
            tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap().block_on(db.close());
        });
        is_bound.recv().unwrap();
        Self(stop, thread)
    }

    fn stop(self) {
        let _ = self.0.send(());
        self.1.join().unwrap();
    }
}

fn phone<T>(body: T) -> Request<T> {
    let mut r = Request::new(body);
    r.metadata_mut().insert("authorization", "Bearer t-phone".parse().unwrap());
    r
}

/// Whether the hub has the node, asked from outside as the link does not say. The node knows it by itself.
async fn sides(hub: Channel, tell: watch::Sender<bool>) {
    let mut nodes = nodes_client::NodesClient::new(hub);
    loop {
        let asked = tokio::time::timeout(Duration::from_secs(2), nodes.list(phone(ListNodesRequest {}))).await;
        let up = matches!(asked, Ok(Ok(r)) if r.get_ref().nodes.iter().any(|n| n.connected));
        tell.send_if_modified(|was| std::mem::replace(was, up) != up);
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
}

struct Client {
    hub: hub_client::HubClient<Channel>,
    sessions: sessions_client::SessionsClient<Channel>,
    requests: requests_client::RequestsClient<Channel>,
}

impl Client {
    async fn on(socket: PathBuf) -> Self {
        let connect = tower::service_fn(move |_: http::Uri| {
            let socket = socket.clone();
            async move { Ok::<_, std::io::Error>(hyper_util::rt::TokioIo::new(tokio::net::UnixStream::connect(socket).await?)) }
        });
        // No address and no credential: who the caller is, is the socket's to say.
        let ch = Endpoint::from_static("http://machine").connect_with_connector(connect).await.unwrap();
        let most = saarthi_proto::MESSAGE_MOST;
        Self {
            hub: hub_client::HubClient::new(ch.clone()),
            sessions: sessions_client::SessionsClient::new(ch.clone()).max_decoding_message_size(most),
            requests: requests_client::RequestsClient::new(ch),
        }
    }

    async fn away(&mut self) -> bool {
        self.hub.hello(HelloRequest { client: "away".into(), revision: c::REVISION }).await.unwrap().into_inner().hub_away
    }

    async fn start(&mut self, cwd: &Path, prompt: &str, request: &str) -> Started {
        let r = StartRequest {
            request_id: request.into(),
            cwd: cwd.to_string_lossy().into_owned(),
            prompt: prompt.into(),
            account: "local".into(),
            model: "haiku".into(),
            mode: "manual".into(),
            node: "machine".into(),
            ..Default::default()
        };
        self.sessions.start(r).await.unwrap().into_inner()
    }

    async fn send(&mut self, session: &str, text: &str) -> Option<Cursor> {
        let r = SendRequest { session: session.into(), text: text.into(), ..Default::default() };
        self.sessions.send(r).await.unwrap().into_inner().cursor
    }

    /// The reply of the turn after `after`, or the request that it waits for.
    async fn wait(&mut self, session: &str, after: Option<Cursor>, or_request: bool) -> Result<wait_response::What, Status> {
        let r = WaitRequest { session: session.into(), after, timeout_s: 90, or_request };
        Ok(self.sessions.wait(r).await?.into_inner().what.expect("in time"))
    }

    async fn reply(&mut self, session: &str, after: Option<Cursor>) -> String {
        match self.wait(session, after, false).await.unwrap() {
            wait_response::What::Turn(t) => t.ended.map(|e| format!("{}{}", e.reply, e.error)).unwrap_or_default().trim().into(),
            wait_response::What::Request(r) => format!("a request: {}", r.input_json),
        }
    }

    async fn held(&mut self, session: &str, after: Option<Cursor>) -> OpenRequest {
        match self.wait(session, after, true).await.unwrap() {
            wait_response::What::Request(r) => r,
            wait_response::What::Turn(t) => panic!("no request, but the turn's end: {t:?}"),
        }
    }

    async fn allow(&mut self, request: &str) {
        let (which, decision) = (resolve_request::Which::Request(request.into()), resolve_request::Decision::Allow(Allow {}));
        self.requests.resolve(ResolveRequest { which: Some(which), decision: Some(decision) }).await.unwrap();
    }

    async fn list(&mut self) -> Vec<Session> {
        let r = ListRequest { filter: None, page: String::new(), limit: 0 };
        self.sessions.list(r).await.unwrap().into_inner().found.into_iter().filter_map(|f| f.session).collect()
    }

    async fn events(&mut self, session: &str) -> Vec<Event> {
        let r = EventsRequest { session: session.into(), ..Default::default() };
        let mut s = self.sessions.events(r).await.unwrap().into_inner();
        let mut out = Vec::new();
        while let Some(e) = s.next().await {
            out.push(e.unwrap());
        }
        out
    }
}

/// What a person reads of a session, by the facts' own keys: how often each was said, and what it came to.
fn facts(events: &[Event]) -> BTreeMap<String, (usize, String)> {
    let mut out: BTreeMap<String, (usize, String)> = BTreeMap::new();
    for f in events.iter().flat_map(|e| &e.facts) {
        let (key, text) = match &f.body {
            Some(Body::Item(i)) => {
                let tool = i.tool.as_ref().map(|t| format!("{} {:?}", t.name, t.output)).unwrap_or_default();
                (format!("item {}", i.id), format!("{:?} {}{tool}", i.role(), i.text))
            }
            Some(Body::Turn(t)) if t.ended.is_some() => {
                let e = t.ended.as_ref().unwrap();
                (format!("turn {}", t.id), format!("{:?} {}", e.reason(), e.reply))
            }
            Some(Body::Request(r)) => (format!("request {}", r.id), r.input_json.clone()),
            Some(Body::Closed(r)) => (format!("closed {}", r.id), format!("{:?}", r.reason())),
            Some(Body::Usage(u)) => (format!("usage {}", u.message), u.model.clone()),
            _ => continue,
        };
        let e = out.entry(key).or_default();
        (e.0, e.1) = (e.0 + 1, text);
    }
    out
}

async fn until<T>(what: &str, most: u64, mut f: impl AsyncFnMut() -> Option<T>) -> (T, f64) {
    let since = Instant::now();
    loop {
        if let Some(t) = f().await {
            return (t, since.elapsed().as_secs_f64());
        }
        assert!(since.elapsed().as_secs() < most, "never: {what}");
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

const SUM: &str = "With Bash, run exactly: python3 -c 'print(A*B)' . Then reply with just its output.";

#[tokio::main]
async fn main() {
    if std::env::var_os("LOG").is_some() {
        tracing_subscriber::fmt().with_writer(std::io::stderr).init();
    }
    let args: Vec<String> = std::env::args().collect();
    let real = args.iter().any(|a| a == "--real");
    let base = PathBuf::from(&args[1]).canonicalize().unwrap();
    // Not a directory that the machine's own node tracks.
    let (work, config, state) = (base.join("target/live-work-37"), base.join("config"), base.join("state"));
    for d in [&work, &config, &state] {
        std::fs::create_dir_all(d).unwrap();
    }
    std::fs::set_permissions(&state, std::fs::Permissions::from_mode(0o700)).unwrap();
    let mut shim = format!("#!/bin/sh\nexport CLAUDE_CONFIG_DIR='{}'\n", config.display());
    if real {
        // The way to the API of this machine, as far as this node knows; a login that nobody made lies beside it (EXP-20261225-fwr6am, P6).
        for name in ["CLAUDE_CODE_OAUTH_TOKEN", "ANTHROPIC_UNIX_SOCKET", "ANTHROPIC_BASE_URL"] {
            shim += &format!("export {name}='{}'\n", std::env::var(name).expect("run it under `saarthi run`"));
        }
        shim += "exec claude \"$@\"\n";
    } else {
        shim += &format!("exec '{}/standin.py' \"$@\"\n", env!("CARGO_MANIFEST_DIR"));
    }
    let claude = base.join("claude");
    std::fs::write(&claude, shim).unwrap();
    std::fs::set_permissions(&claude, std::fs::Permissions::from_mode(0o700)).unwrap();
    let login = config.join(".credentials.json");
    let before = r#"{"claudeAiOauth":{"accessToken":"sk-ant-oat01-invented","refreshToken":"sk-ant-ort01-invented","expiresAt":4102444800000,"scopes":["user:inference","user:profile"],"subscriptionType":"max"}}"#;
    std::fs::write(&login, before).unwrap();

    let port = std::net::TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
    let (db, url) = (base.join("hub.db"), format!("http://127.0.0.1:{port}"));
    let hub = HubProc::start(&db, port);
    let node = node::start(&url, "t-node", &config, &claude.to_string_lossy(), &work, &state).await;
    let to_hub = Endpoint::from_shared(url).unwrap().connect_timeout(Duration::from_secs(2)).connect_lazy();
    let (tell, up) = watch::channel(false);
    tokio::spawn(sides(to_hub.clone(), tell));
    let answers = local::Local { node: node.clone(), started: Default::default() };
    let routes = tonic::service::Routes::new(hub_server::HubServer::new(answers.clone()))
        .add_service(sessions_server::SessionsServer::new(answers.clone()).max_decoding_message_size(saarthi_proto::MESSAGE_MOST))
        .add_service(requests_server::RequestsServer::new(answers));
    let (sock, carried) = (state.join("control.sock"), Arc::new(socket::Carried::default()));
    let router = socket::Router {
        up: up.clone(),
        hub: to_hub.clone(),
        bearer: "Bearer t-machine".parse().unwrap(),
        node: routes,
        carried: carried.clone(),
    };
    let at = sock.clone();
    tokio::spawn(async move { router.serve(&at).await });
    until("the socket", 5, async || sock.exists().then_some(())).await;
    until("the node at the hub", 10, async || up.borrow().then_some(())).await;
    let mut m = Client::on(sock).await;

    // While the hub is there.
    let you = m.hub.hello(HelloRequest::default()).await.unwrap().into_inner();
    println!("P1 hello through the socket: away {}, you are {:?}", you.hub_away, you.you.map(|y| y.launcher));
    let a = m.start(&work, "Reply with just the word: one", "r1").await;
    println!("P1 a session begun through the hub: {} says {:?}", a.session, m.reply(&a.session, a.cursor.clone()).await);
    let after = m.send(&a.session, &SUM.replace("A*B", "6*7")).await;
    let held = m.held(&a.session, after.clone()).await;
    println!("P1 its call is held: {}", held.input_json);
    let follow = EventsRequest { session: a.session.clone(), follow: true, ..Default::default() };
    let mut open = m.sessions.events(follow).await.unwrap().into_inner();
    let follows = tokio::spawn(async move {
        let mut n = 0;
        loop {
            match open.next().await {
                Some(Ok(_)) => n += 1,
                Some(Err(e)) => return (n, format!("{:?}: {:?}", e.code(), why(&e))),
                None => return (n, "ended without a word".into()),
            }
        }
    });

    // It goes.
    tokio::time::sleep(Duration::from_millis(500)).await;
    tokio::task::spawn_blocking(|| hub.stop()).await.unwrap();
    let (_, took) = until("the node answers", 10, async || (!*up.borrow()).then_some(())).await;
    let (n, how) = follows.await.unwrap();
    println!("P2 the hub is stopped: the side changed after {took:.1} s; an open stream of {n} events ended as {how}; away {}", m.away().await);
    let listed = m.list().await;
    println!("P3 on this machine: {:?}", listed.iter().map(|s| (s.id == a.session, s.state())).collect::<Vec<_>>());
    let still = m.requests.list(ListRequestsRequest::default()).await.unwrap().into_inner().requests;
    println!("P5 still held: {}", still.iter().any(|r| r.id == held.id));
    tokio::time::sleep(Duration::from_secs(12)).await; // past the 10 s in which a terminal gets its dialog back
    m.allow(&held.id).await;
    println!("P5 allowed at the socket, it says {:?}", m.reply(&a.session, None).await);
    let b = m.start(&work, &SUM.replace("A*B", "6*8"), "r2").await;
    let again = m.start(&work, "never", "r2").await;
    let held = m.held(&b.session, b.cursor.clone()).await;
    println!("P4 a session begun while it is away: {} (asked twice, one: {}), held: {}", b.session, again.session == b.session, held.input_json);
    m.allow(&held.id).await;
    println!("P4 allowed, it says {:?}", m.reply(&b.session, None).await);
    let after = m.send(&a.session, "Reply with just the word: two").await;
    println!("P3 the one from before says {:?}", m.reply(&a.session, after).await);
    let mut far = Request::new(StartRequest { account: "work".into(), ..Default::default() });
    let no = m.sessions.start(far.get_ref().clone()).await.unwrap_err();
    println!("   one of the hub's accounts: {:?} {:?}", no.message(), why(&no));
    far.metadata_mut().insert("authorization", "Bearer sa_an-app".parse().unwrap());
    println!("   an app's credential: {:?}", m.sessions.start(far).await.unwrap_err().message());
    let mine: Vec<_> = [&a, &b].map(|s| facts(&node.events(&s.session))).into();

    // And comes back.
    let hub = {
        let db = db.clone();
        tokio::task::spawn_blocking(move || HubProc::start(&db, port)).await.unwrap()
    };
    let (_, took) = until("the node is back", 40, async || up.borrow().then_some(())).await;
    println!("P6 the hub is back: the node with it after {took:.1} s; away {}", m.away().await);
    let settled = Instant::now();
    for (what, s, mine) in [("the first", &a, &mine[0]), ("the second", &b, &mine[1])] {
        let read = |f: &BTreeMap<String, (usize, String)>| -> BTreeMap<String, String> {
            // Usage is told a client in sums, and a request held over the change is told of by the registration.
            f.iter().filter(|(k, _)| k.starts_with("item") || k.starts_with("turn")).map(|(k, (_, t))| (k.clone(), t.clone())).collect()
        };
        let want = read(mine);
        let mut got = Default::default();
        for _ in 0..200 {
            got = facts(&m.events(&s.session).await);
            if read(&got) == want {
                break;
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        let theirs = read(&got);
        let lacks: Vec<_> = want.iter().filter(|(k, v)| theirs.get(*k) != Some(v)).collect();
        let more: Vec<_> = theirs.iter().filter(|(k, _)| !want.contains_key(*k)).collect();
        let twice = got.iter().filter(|(k, (n, _))| k.starts_with("turn") && *n > 1).count();
        println!(
            "P6 {what}: {} items and turns' ends at the node, {} at the hub {:.1} s later; it lacks {lacks:?}, has beside {more:?}, a turn's end twice {twice}",
            want.len(), theirs.len(), settled.elapsed().as_secs_f64()
        );
        println!("   its prompts and answers there: {:?}", got.values().filter(|(_, t)| t.starts_with("User ") || t.starts_with("Assistant ")).map(|(_, t)| t.split_once(' ').unwrap().1.chars().take(24).collect::<String>()).collect::<Vec<_>>());
        println!("   what became of its requests there: {:?}", got.iter().filter(|(k, _)| k.starts_with("closed") || k.starts_with("request")).map(|(k, (_, t))| (k.split(' ').next().unwrap(), t.chars().take(40).collect::<String>())).collect::<Vec<_>>());
    }
    for s in m.list().await {
        println!("P6 at the hub: {} {:?}, by {}, account {:?}", if s.id == a.session { "the first" } else { "the second" }, s.state(), s.launched_by, s.account);
    }
    println!("P6 requests open there: {}", m.requests.list(ListRequestsRequest::default()).await.unwrap().into_inner().requests.len());
    let r = m.start(&work, "never", "r2").await;
    println!("   the start asked at the node, asked again at the hub: {}", if r.session == b.session { "the same" } else { "ANOTHER session" });
    println!("carried to the hub {}, to the node {}", carried.to_hub.load(Ordering::Relaxed), carried.to_node.load(Ordering::Relaxed));
    println!("the login beside it is as it was: {}", std::fs::read_to_string(&login).unwrap() == before);
    for s in node.sessions.snapshot().await {
        let _ = node.controls.of(&s.harness_session, tokio::time::Instant::now() + Duration::from_secs(9)).await.kill().await;
    }
    tokio::task::spawn_blocking(|| hub.stop()).await.unwrap();
}
