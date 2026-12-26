//! What a client asks for under an id of its own is done once, whatever is killed and when, and however often it is
//! asked for (ADR-0103): a start, a fork, a resume and a prompt, of two clients that use the same ids. The hub and a
//! node run as processes of their own and are killed with SIGKILL at random; the stand-in for claude writes down
//! every prompt that reaches it. `STORIES=100 cargo test -p saarthi-hub --test done_once` runs more of them, `SEED=`
//! one again.

mod common;

use std::collections::BTreeMap;
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use common::apart::{Dice, hub, logs, node, run_node, stories};
use common::{folder, free};
use saarthi_proto::control::v2::failure::Why;
use saarthi_proto::control::v2::sessions_client::SessionsClient;
use saarthi_proto::control::v2::*;
use saarthi_proto::failure::why;
use tonic::transport::{Channel, Endpoint};
use tonic::{Request, Status};

/// How long what is killed may still be at it, or what it answered on its way.
const LATER: Duration = Duration::from_secs(2);

/// When the node was last killed, and each session.
type Killed = (Option<Instant>, BTreeMap<String, Instant>);

/// The clients, by their tokens.
const CLIENTS: [&str; 2] = ["t-client", "t-phone"];

#[tokio::test(flavor = "multi_thread")]
#[ignore = "run by the test beside it, as a process of its own"]
async fn the_node_that_is_killed() {
    run_node().await;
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
    /// When it was first told that it is done.
    done: Arc<Mutex<Option<Instant>>>,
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
            Ok(Ok((false, session))) => {
                self.told.lock().unwrap().push(Ok(session));
                self.done.lock().unwrap().get_or_insert_with(Instant::now);
            }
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

async fn linked(dir: &Path, addr: &str) {
    let hub = saarthi_client::Hub::at(&format!("http://{addr}"), CLIENTS[0]).unwrap();
    let came = tokio::time::timeout(Duration::from_secs(60), common::linked(&hub)).await;
    came.unwrap_or_else(|_| panic!("the node never came to {addr}\n{}", logs(dir)));
}

async fn story(seed: u64) {
    let (_tmp, dir) = &folder();
    let addr = free();
    let mut dice = Dice(seed);
    let (mut a_hub, mut a_node) = (Some(hub(dir, &addr)), Some(node(dir, &addr)));
    linked(dir, &addr).await;
    let mut calls: Vec<Call> = Vec::new();
    let mut made = tokio::task::JoinSet::new();
    let mut did = Vec::new();
    // What claude had not read of its input by then it never reads: when the node was last killed, which it ends with, and
    // when each session was.
    let killed: Arc<Mutex<Killed>> = Default::default();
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
                let call = Call { client, words, ask, told: Default::default(), done: Default::default() };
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
                killed.lock().unwrap().0 = Some(Instant::now() + LATER);
                "the node is killed".into()
            }
            _ if !calls.is_empty() => {
                let n = dice.roll(calls.len());
                let session = calls[n].told.lock().unwrap().iter().find_map(|t| t.as_ref().ok().cloned());
                let Some(session) = session else { continue };
                let mut c = SessionsClient::new(channel(&addr));
                let kill = KillRequest { session: session.clone() };
                let killing = async move { c.kill(by(0, kill)).await.is_ok() };
                let killed = killed.clone();
                made.spawn(async move {
                    drop(tokio::time::timeout(LATER, killing).await);
                    killed.lock().unwrap().1.insert(session, Instant::now() + LATER);
                });
                format!("the session of call {n} is killed")
            }
            _ => continue,
        };
        did.push(format!("{step}: {what}"));
        tokio::time::sleep(Duration::from_millis([0, 10, 50, 200, 600][dice.roll(5)])).await;
    }
    let (_hub, _node) = (a_hub.unwrap_or_else(|| hub(dir, &addr)), a_node.unwrap_or_else(|| node(dir, &addr)));
    linked(dir, &addr).await;
    while made.join_next().await.is_some() {}
    // A fork is refused for good where claude said nothing, and nowhere else.
    let refused_wrongly = |c: &Call| {
        let Ask::Start(r) = &c.ask else { return false };
        let Some(from) = &r.from else { return false };
        let of = |e: &Status| matches!(why(e), Some(Why::Unsupported(_)));
        let refused = c.told.lock().unwrap().last().is_some_and(|t| t.as_ref().is_err_and(of));
        refused && said(dir, &from.session)
    };
    // Whoever does not know yet asks until it does: now everything is there to say so.
    for _ in 0..3 {
        for call in calls.iter().filter(|c| !c.settled() || refused_wrongly(c)) {
            made.spawn(call.clone().made(addr.clone(), Duration::from_secs(25)));
        }
        while made.join_next().await.is_some() {}
    }
    tokio::time::sleep(Duration::from_secs(1)).await;
    let read = || std::fs::read_to_string(dir.join("log")).unwrap_or_default();
    // One that was started last may take longer to read its prompt, on a machine that is busy.
    let queued = |c: &Call| matches!(&c.ask, Ask::Send(r) if r.when() == When::Queued);
    // A start or a resume begins with its prompt, which claude reads first; one that comes behind another may be lost.
    let done = |c: &&Call| {
        let Some(at) = *c.done.lock().unwrap() else { return false };
        let (node, sessions) = &*killed.lock().unwrap();
        let of = c.told.lock().unwrap().iter().find_map(|t| t.as_ref().ok().cloned()).expect("told so");
        let with_node = matches!(c.ask, Ask::Send(_)) && node.is_some_and(|t| t > at);
        !queued(c) && !with_node && sessions.get(&of).is_none_or(|t| *t < at)
    };
    for again in [true, false] {
        for _ in 0..400 {
            let log = read();
            if calls.iter().filter(done).all(|c| log.contains(&c.words)) {
                break;
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        // A fork was refused rightly while its parent was at its first turn. That is over by now, so it is to be made.
        for call in calls.iter().filter(|c| again && refused_wrongly(c)) {
            made.spawn(call.clone().made(addr.clone(), Duration::from_secs(25)));
        }
        while made.join_next().await.is_some() {}
    }
    let log = read();
    let mut wrong = Vec::new();
    for (n, call) in calls.iter().enumerate() {
        let (times, told) = (log.matches(&call.words).count(), call.told.lock().unwrap().clone());
        let named: std::collections::BTreeSet<&String> = told.iter().filter_map(|t| t.as_ref().ok()).collect();
        if times > 1
            || named.len() > 1
            || (times == 0 && done(&call))
            || refused_wrongly(call)
            || (!call.settled() && !told.is_empty())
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
    assert!(wrong.is_empty(), "SEED={seed}\n{}\n{}\n{}", did.join("\n"), wrong.join("\n"), logs(dir));
}

/// Made by a node, and asked for again of a hub that never heard of it: as at the machine's own socket while the hub was
/// away. The node was restarted in between, and kept what it was asked for without a word of the prompt.
#[tokio::test(flavor = "multi_thread")]
async fn a_node_knows_what_it_made_over_a_restart_though_the_hub_does_not() {
    let (_tmp, dir) = &folder();
    let addr = free();
    let (a_hub, a_node) = (hub(dir, &addr), node(dir, &addr));
    linked(dir, &addr).await;
    let start = StartRequest {
        request_id: "r".into(),
        node: "test-node".into(),
        cwd: dir.join("work/app").to_string_lossy().into_owned(),
        prompt: "words-of-a-start".into(),
        account: "work".into(),
        ..Default::default()
    };
    let ask = async |ask: Ask| {
        let call = Call { client: 0, words: String::new(), ask, told: Default::default(), done: Default::default() };
        call.clone().made(addr.clone(), Duration::from_secs(25)).await;
        call.told.lock().unwrap().pop().expect("an answer").unwrap()
    };
    let session = ask(Ask::Start(Box::new(start.clone()))).await;
    // A fork is of what is finished.
    let mut c = SessionsClient::new(channel(&addr));
    let wait = WaitRequest { session: session.clone(), timeout_s: Some(60), ..Default::default() };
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
    linked(dir, &addr).await;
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
    stories(4, story).await;
}
