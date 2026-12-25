//! What a client asks for under an id of its own is done once, whatever is killed and when, and however often it is
//! asked for (ADR-0103): a start, a fork, a resume and a prompt, of two clients that use the same ids. The hub and a
//! node run as processes of their own and are killed with SIGKILL at random; the stand-in for claude writes down
//! every prompt that reaches it. `STORIES=100 cargo test -p saarthi-hub --test done_once` runs more of them, `SEED=`
//! one again.

mod common;

use std::collections::BTreeMap;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use saarthi_node::node::{Hub, Node, Options};
use saarthi_proto::control::v2::failure::Why;
use saarthi_proto::control::v2::nodes_client::NodesClient;
use saarthi_proto::control::v2::sessions_client::SessionsClient;
use saarthi_proto::control::v2::*;
use saarthi_proto::failure::why;
use tonic::transport::{Channel, Endpoint};
use tonic::{Request, Status};

/// The clients, by their tokens.
const CLIENTS: [&str; 2] = ["t-client", "t-phone"];

struct Killed(Child);

impl Drop for Killed {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn log(dir: &Path, name: &str) -> Stdio {
    std::fs::OpenOptions::new().create(true).append(true).open(dir.join(name)).unwrap().into()
}

fn hub(dir: &Path, addr: &str) -> Killed {
    let mut hub = Command::new(env!("CARGO_BIN_EXE_saarthi-hub"));
    hub.args(["--listen", addr, "--db", "hub.db", "--node-tokens", "nodes", "--client-tokens", "clients"]);
    hub.args(["--accounts", "accounts"]);
    Killed(hub.current_dir(dir).stdout(Stdio::null()).stderr(log(dir, "hub.log")).spawn().unwrap())
}

/// This program again, told by its environment to run `the_node_that_is_killed`.
fn node(dir: &Path, addr: &str) -> Killed {
    let mut node = Command::new(std::env::current_exe().unwrap());
    node.args(["--exact", "the_node_that_is_killed", "--ignored"]).env("NODE_DIR", dir).env("NODE_HUB", addr);
    Killed(node.stdout(Stdio::null()).stderr(log(dir, "node.log")).spawn().unwrap())
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "run by the test beside it, as a process of its own"]
async fn the_node_that_is_killed() {
    let Ok(dir) = std::env::var("NODE_DIR").map(PathBuf::from) else { return };
    tracing_subscriber::fmt().with_ansi(false).with_writer(std::io::stderr).init();
    let hub = Hub::direct(format!("http://{}", std::env::var("NODE_HUB").unwrap()), "t-node".to_string());
    let opts = Options {
        hub: Some(hub),
        claude: dir.join("claude").to_string_lossy().into_owned(),
        shell: "/bin/sh".into(),
        spawn_roots: vec![dir.join("work")],
        transcript_poll: Duration::from_millis(20),
        ..Options::new("test-node", dir.join("state"))
    };
    Node::start(opts).await.unwrap().finished().await;
}

/// Choices that follow from a seed.
struct Dice(u64);

impl Dice {
    fn roll(&mut self, sides: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 20) as usize % sides
    }
}

#[derive(Clone, Debug)]
enum Ask {
    Start(Box<StartRequest>),
    Resume(ResumeRequest),
    Send(SendRequest),
}

/// What a client asks for, with what it was told so far.
#[derive(Clone)]
struct Call {
    client: usize,
    /// The words of its prompt, which no other call has.
    words: String,
    ask: Ask,
    /// The session that each answer named, or why it was refused.
    told: Arc<Mutex<Vec<Result<String, Status>>>>,
}

fn channel(addr: &str) -> Channel {
    Endpoint::from_shared(format!("http://{addr}")).unwrap().connect_lazy()
}

fn by<T>(client: usize, body: T) -> Request<T> {
    let mut r = Request::new(body);
    r.metadata_mut().insert("authorization", format!("Bearer {}", CLIENTS[client]).parse().unwrap());
    r
}

impl Call {
    /// Asks, and hangs up after `within`.
    async fn made(self, addr: String, within: Duration) {
        let mut c = SessionsClient::new(channel(&addr));
        let made = async {
            match self.ask.clone() {
                Ask::Start(r) => {
                    c.start(by(self.client, *r)).await.map(|s| (s.get_ref().starting, s.into_inner().session))
                }
                Ask::Resume(r) => {
                    c.resume(by(self.client, r)).await.map(|s| (s.get_ref().starting, s.into_inner().session))
                }
                Ask::Send(r) => {
                    let to = r.session.clone();
                    c.send(by(self.client, r)).await.map(|_| (false, to))
                }
            }
        };
        match tokio::time::timeout(within, made).await {
            Err(_) | Ok(Ok((true, _))) => {}
            Ok(Ok((false, session))) => self.told.lock().unwrap().push(Ok(session)),
            Ok(Err(e)) => self.told.lock().unwrap().push(Err(e)),
        }
    }

    fn settled(&self) -> bool {
        // A hub that was killed, or is not there yet, says nothing.
        let says = |e: &Status| why(e).is_some_and(|w| !matches!(w, Why::Away(_))) || e.code() as i32 == 5;
        self.told.lock().unwrap().last().is_some_and(|t| t.as_ref().err().is_none_or(says))
    }
}

/// Takes out of the hub's record, while it does not run, what clients asked it for by an id.
async fn never_asked(dir: &Path) {
    let db = sqlx::SqlitePool::connect(&dir.join("hub.db").to_string_lossy()).await.unwrap();
    sqlx::query("DELETE FROM asked").execute(&db).await.unwrap();
    db.close().await;
}

/// Whether claude ever said something in a session, by its own file: there is nothing else to fork.
fn said(dir: &Path, session: &str) -> bool {
    let ids = std::fs::read_to_string(dir.join("state/session-ids")).unwrap_or_default();
    let own = ids.lines().rfind(|l| l.ends_with(session)).and_then(|l| l.split(' ').next()).unwrap_or("none");
    let projects = std::fs::read_dir(dir.join("state/claude/projects")).into_iter().flatten().flatten();
    let mut files = projects.map(|p| p.path().join(format!("{own}.jsonl")));
    files.any(|f| std::fs::read_to_string(f).is_ok_and(|t| t.contains(r#""role":"assistant""#)))
}

async fn linked(addr: &str) {
    // Two processes begin, on a machine that may be busy with others.
    for _ in 0..3000 {
        let mut nodes = NodesClient::new(channel(addr));
        if let Ok(all) = nodes.list(by(0, ListNodesRequest {})).await
            && all.get_ref().nodes.iter().any(|n| n.connected)
        {
            return;
        }
        tokio::time::sleep(Duration::from_millis(40)).await;
    }
    panic!("the node never came");
}

/// A folder with what a hub and a node of these tests need.
fn folder() -> (tempfile::TempDir, PathBuf) {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path().canonicalize().unwrap();
    std::fs::create_dir_all(dir.join("work/app")).unwrap();
    std::fs::write(dir.join("nodes"), "test-node t-node\n").unwrap();
    std::fs::write(dir.join("clients"), "test-client t-client\nphone t-phone\n").unwrap();
    std::fs::write(dir.join("accounts"), "work t-work\n").unwrap();
    let text = |p: PathBuf| p.to_string_lossy().into_owned();
    let fake = common::FAKE.replace("LOG", &text(dir.join("log"))).replace("CLAUDE", &text(dir.join("state/claude")));
    std::fs::write(dir.join("claude"), fake).unwrap();
    std::fs::set_permissions(dir.join("claude"), std::fs::Permissions::from_mode(0o755)).unwrap();
    (tmp, dir)
}

fn free() -> String {
    std::net::TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().to_string()
}

async fn story(seed: u64) {
    let (_tmp, dir) = &folder();
    let addr = free();
    let mut dice = Dice(seed);
    let (mut a_hub, mut a_node) = (Some(hub(dir, &addr)), Some(node(dir, &addr)));
    linked(&addr).await;
    let mut calls: Vec<Call> = Vec::new();
    let mut made = tokio::task::JoinSet::new();
    let mut did = Vec::new();
    // How many calls there were when the node was killed last. Claude ends with it, and what it had not read of its
    // input by then it never reads: a prompt that it was given behind another may be lost, though never doubled.
    let mut cut = 0;
    for step in 0..50 {
        // What was killed is not gone for long.
        if a_hub.is_none() && dice.roll(3) == 0 {
            a_hub = Some(hub(dir, &addr));
            did.push(format!("{step}: the hub starts"));
        }
        if a_node.is_none() && dice.roll(3) == 0 {
            a_node = Some(node(dir, &addr));
            did.push(format!("{step}: the node starts"));
        }
        let what = match dice.roll(12) {
            // Something new. Every client names its calls alike, and every kind of call has the same names.
            0..=3 => {
                let n = calls.len();
                let client = dice.roll(2);
                let mine = calls.iter().filter(|c| c.client == client).count();
                let (request_id, words) = (format!("r{mine}"), format!("words-{n}-"));
                let known: Vec<String> = calls
                    .iter()
                    .filter_map(|c| c.told.lock().unwrap().iter().find_map(|t| t.as_ref().ok().cloned()))
                    .collect();
                let start = StartRequest {
                    request_id: request_id.clone(),
                    prompt: words.clone(),
                    account: "work".into(),
                    ..Default::default()
                };
                let some = |dice: &mut Dice| known[dice.roll(known.len())].clone();
                let ask = match dice.roll(6) {
                    0 if !known.is_empty() => {
                        let from = From { session: some(&mut dice), ..Default::default() };
                        Ask::Start(Box::new(StartRequest { from: Some(from), ..start }))
                    }
                    1 if !known.is_empty() => Ask::Resume(ResumeRequest {
                        request_id,
                        session: some(&mut dice),
                        prompt: words.clone(),
                        ..Default::default()
                    }),
                    2..=4 if !known.is_empty() => Ask::Send(SendRequest {
                        request_id,
                        session: some(&mut dice),
                        text: words.clone(),
                        when: [When::Unspecified, When::Queued, When::Interrupt][dice.roll(3)].into(),
                        ..Default::default()
                    }),
                    _ => Ask::Start(Box::new(StartRequest {
                        node: "test-node".into(),
                        cwd: dir.join("work/app").to_string_lossy().into_owned(),
                        ..start
                    })),
                };
                let call = Call { client, words, ask, told: Default::default() };
                calls.push(call.clone());
                made.spawn(call.made(addr.clone(), Duration::from_millis([20, 200, 2000][dice.roll(3)])));
                format!("call {n} by {client}: {:?}", calls[n].ask)
            }
            // The same again, or twice at once.
            4..=7 if !calls.is_empty() => {
                let n = dice.roll(calls.len());
                for _ in 0..=dice.roll(2) {
                    let within = Duration::from_millis([20, 200, 2000][dice.roll(3)]);
                    made.spawn(calls[n].clone().made(addr.clone(), within));
                }
                format!("call {n} again")
            }
            8 | 9 if a_hub.take().is_some() => {
                // For one that lost its record of the calls it is as for one that was away when they were made at the
                // machine itself: the node alone knows.
                let forgets = dice.roll(3) == 0;
                if forgets {
                    never_asked(dir).await;
                }
                format!("the hub is killed{}", if forgets { ", and was never asked" } else { "" })
            }
            10 if a_node.take().is_some() => {
                cut = calls.len();
                "the node is killed".into()
            }
            _ if !calls.is_empty() => {
                let n = dice.roll(calls.len());
                let session = calls[n].told.lock().unwrap().iter().find_map(|t| t.as_ref().ok().cloned());
                let Some(session) = session else { continue };
                let mut c = SessionsClient::new(channel(&addr));
                let killing = async move { c.kill(by(0, KillRequest { session })).await.is_ok() };
                made.spawn(async move { drop(tokio::time::timeout(Duration::from_secs(2), killing).await) });
                format!("the session of call {n} is killed")
            }
            _ => continue,
        };
        did.push(format!("{step}: {what}"));
        tokio::time::sleep(Duration::from_millis([0, 10, 50, 200, 600][dice.roll(5)])).await;
    }
    let (_hub, _node) = (a_hub.unwrap_or_else(|| hub(dir, &addr)), a_node.unwrap_or_else(|| node(dir, &addr)));
    linked(&addr).await;
    while made.join_next().await.is_some() {}
    // Whoever does not know yet asks until it does: now everything is there to say so.
    for _ in 0..3 {
        for call in calls.iter().filter(|c| !c.settled()) {
            made.spawn(call.clone().made(addr.clone(), Duration::from_secs(25)));
        }
        while made.join_next().await.is_some() {}
    }
    tokio::time::sleep(Duration::from_secs(1)).await;
    let log = std::fs::read_to_string(dir.join("log")).unwrap_or_default();
    let mut wrong = Vec::new();
    for (n, call) in calls.iter().enumerate() {
        let (times, told) = (log.matches(&call.words).count(), call.told.lock().unwrap().clone());
        let named: std::collections::BTreeSet<&String> = told.iter().filter_map(|t| t.as_ref().ok()).collect();
        let queued = matches!(&call.ask, Ask::Send(r) if r.when() == When::Queued || n < cut);
        // Refused for good, and rightly.
        let nothing = match &call.ask {
            Ask::Start(r) => r.from.as_ref().is_some_and(|f| !said(dir, &f.session)),
            _ => false,
        };
        if times > 1
            || named.len() > 1
            || (times == 0 && !named.is_empty() && !queued)
            || (!call.settled() && !told.is_empty() && !nothing)
        {
            wrong.push(format!("call {n} reached claude {times} times, and was told {told:?}"));
        }
    }
    let ends: BTreeMap<&str, usize> = calls.iter().fold(BTreeMap::new(), |mut ends, c| {
        *ends
            .entry(if c.told.lock().unwrap().last().is_some_and(Result::is_ok) { "done" } else { "not" })
            .or_default() += 1;
        ends
    });
    eprintln!("SEED={seed}: {ends:?}");
    if !wrong.is_empty() {
        let tail = |name: &str| std::fs::read_to_string(dir.join(name)).unwrap_or_default();
        panic!("SEED={seed}\n{}\n{}\n{}\n{}", did.join("\n"), wrong.join("\n"), tail("node.log"), tail("hub.log"));
    }
}

/// Made by a node, and asked for again of a hub that never heard of it: as at the machine's own socket while the hub was
/// away. The node was restarted in between, and kept what it was asked for without a word of the prompt.
#[tokio::test(flavor = "multi_thread")]
async fn a_node_knows_what_it_made_over_a_restart_though_the_hub_does_not() {
    let (_tmp, dir) = &folder();
    let addr = free();
    let (a_hub, a_node) = (hub(dir, &addr), node(dir, &addr));
    linked(&addr).await;
    let start = StartRequest {
        request_id: "r".into(),
        node: "test-node".into(),
        cwd: dir.join("work/app").to_string_lossy().into_owned(),
        prompt: "words-of-a-start".into(),
        account: "work".into(),
        ..Default::default()
    };
    let ask = async |ask: Ask| {
        let call = Call { client: 0, words: String::new(), ask, told: Default::default() };
        call.clone().made(addr.clone(), Duration::from_secs(25)).await;
        call.told.lock().unwrap().pop().expect("an answer").unwrap()
    };
    let session = ask(Ask::Start(Box::new(start.clone()))).await;
    // A fork is of what is finished.
    let mut c = SessionsClient::new(channel(&addr));
    let wait = WaitRequest { session: session.clone(), timeout_s: 60, ..Default::default() };
    assert!(c.wait(by(0, wait)).await.unwrap().into_inner().what.is_some());
    let fork = StartRequest {
        from: Some(From { session: session.clone(), ..Default::default() }),
        request_id: "f".into(),
        prompt: "words-of-a-fork".into(),
        account: "work".into(),
        ..Default::default()
    };
    let forked = ask(Ask::Start(Box::new(fork.clone()))).await;
    drop(a_node);
    let kept = std::fs::read(dir.join("state/asked")).unwrap();
    assert!(!kept.is_empty() && !String::from_utf8_lossy(&kept).contains("words"));
    drop(a_hub);
    never_asked(dir).await;
    let (_hub, _node) = (hub(dir, &addr), node(dir, &addr));
    linked(&addr).await;
    assert_eq!(ask(Ask::Start(Box::new(start))).await, session);
    assert_eq!(ask(Ask::Start(Box::new(fork))).await, forked);
    let log = std::fs::read_to_string(dir.join("log")).unwrap();
    assert_eq!((log.matches("words-of-a-start").count(), log.matches("words-of-a-fork").count()), (1, 1));
    // What the hub had written down for others in their place is gone.
    let all = c.list(by(0, ListRequest::default())).await.unwrap().into_inner().found;
    assert_eq!(all.len(), 2, "{all:?}");
}

#[tokio::test(flavor = "multi_thread")]
async fn what_is_asked_for_by_an_id_is_done_once_whatever_is_killed() {
    if let Ok(seed) = std::env::var("SEED") {
        return story(seed.parse().unwrap()).await;
    }
    let stories: u64 = std::env::var("STORIES").map_or(4, |n| n.parse().unwrap());
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_millis() as u64;
    let mut all = tokio::task::JoinSet::new();
    for n in 0..stories {
        if all.len() == 4 {
            all.join_next().await.unwrap().unwrap();
        }
        all.spawn(story(now + n));
    }
    while let Some(done) = all.join_next().await {
        done.unwrap();
    }
}
