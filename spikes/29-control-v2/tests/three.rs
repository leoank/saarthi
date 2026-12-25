//! EXP-20261225-4b44z6: the three users of control v2 over real gRPC on loopback.

use std::collections::BTreeMap;
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use control_v2::failure::why;
use control_v2::local::Socket;
use control_v2::machine::Fake;
use control_v2::sdk::{self, On, mine};
use control_v2::yajna::{At, Driver, Failed, Teachers, Works};
use saarthi_proto::control::v2::{failure::Why, *};
use saarthi_proto::event::v2::{Event, Role, fact::Body};
use tokio::sync::watch;
use tokio_stream::StreamExt;

async fn socket() -> (Arc<Fake>, String, watch::Sender<bool>) {
    let machine = Fake::new();
    let (socket, up) = Socket::new(machine.clone());
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = format!("http://{}", listener.local_addr().unwrap());
    tokio::spawn(socket.serve(listener));
    (machine, address, up)
}

fn code(text: &str) -> usize {
    text.lines().filter(|l| !l.trim().is_empty()).count()
}

#[tokio::test(flavor = "multi_thread")]
async fn p1_the_example() {
    let (_machine, address, _up) = socket().await;
    let example = Path::new(env!("CARGO_MANIFEST_DIR")).join("target");
    let example = std::env::var("CARGO_TARGET_DIR").map(Into::into).unwrap_or(example).join("debug/examples/job");
    let run = tokio::process::Command::new(example).env("SAARTHI_HUB", address).output();
    let out = tokio::time::timeout(Duration::from_secs(20), run).await.unwrap().unwrap();
    let said = String::from_utf8(out.stdout).unwrap();
    assert_eq!(said, "did: go\ngo\nInterrupted\nmade it\n", "{}", String::from_utf8_lossy(&out.stderr));
    println!("P1 the example: {} lines, blank ones left out", code(include_str!("../examples/job.rs")));
}

/// Waits until `f` holds.
fn until(what: &str, f: impl Fn() -> bool) {
    for _ in 0..200 {
        if f() {
            return;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    panic!("never: {what}");
}

#[test]
fn p2_yajnas_driver() {
    let runtime = tokio::runtime::Runtime::new().unwrap();
    let (_machine, hub, up) = runtime.block_on(socket());
    let address = hub.clone();
    let file = std::env::temp_dir().join(format!("control-v2-{}", std::process::id()));
    std::fs::write(&file, "a-token\n").unwrap();
    let token_file = file.to_string_lossy().into_owned();
    let d = Teachers::new(At { hub, token_file, node: "ghost001".into(), model: "opus".into() }).unwrap();
    let (tx, told) = std::sync::mpsc::channel();
    d.tell(tx);
    until("heard", || d.silent().is_none());
    assert!(d.check(Path::new("/srv/book")).iter().all(|(ok, _)| *ok), "{:?}", d.check(Path::new("/srv/book")));
    assert!(!d.check(Path::new("/home")).last().unwrap().0);

    let s = d.start(Path::new("/srv/book"), "teach", &[("yajna.lesson", "LSN-1")]).unwrap();
    until("idle", || d.works(&s) == Some(Works::Idle));
    assert_eq!(d.find(("yajna.lesson", "LSN-1")).unwrap(), std::slice::from_ref(&s));
    assert_eq!(d.error(&s), None);
    d.prompt(&s, "fail now").unwrap();
    until("the error", || d.error(&s).is_some());
    assert_eq!(d.error(&s).unwrap(), "You've hit your 5-hour limit");
    d.prompt(&s, "ask for it").unwrap();
    until("held", || !d.held(&s).is_empty());
    assert_eq!((d.works(&s), d.error(&s)), (Some(Works::Busy), None));
    let held = d.held(&s).remove(0);
    assert_eq!((held.tool.as_str(), held.input.as_str()), ("Bash", r#"{"command":"make"}"#));
    d.answer(&s, &held.id, false).unwrap();
    until("not held", || d.held(&s).is_empty());
    assert!(matches!(d.answer(&s, &held.id, true), Err(Failed::Refused(_))));

    runtime.block_on(async {
        let hub = sdk::connect_to(&address, None).await.unwrap();
        hub.sessions().kill(KillRequest { session: s.clone() }).await.unwrap();
    });
    until("ended", || d.works(&s) == Some(Works::Ended));
    // One that is over is refused, and so taken up again, as yajna does.
    assert!(matches!(d.prompt(&s, "go on"), Err(Failed::Refused(_))));
    d.resume(&s, "go on").unwrap();
    until("idle again", || d.works(&s) == Some(Works::Idle));
    assert!(told.try_iter().count() > 3);

    // With the hub away yajna hears nothing of its own, and says why.
    up.send(false).unwrap();
    until("silent", || d.silent().is_some());
    assert_eq!(d.works(&s), None);
    println!("P2 silent with the hub away: {}", d.silent().unwrap());
    up.send(true).unwrap();
    until("heard again", || d.works(&s) == Some(Works::Idle));
    let own = include_str!("../src/yajna.rs").split("// ---- the driver ----").nth(1).unwrap();
    println!("P2 yajna's driver: {} lines, blank ones left out", code(own));
    std::fs::remove_file(file).unwrap();
}

/// Every call at the node with the hub away: answered, or refused for want of the hub.
#[tokio::test(flavor = "multi_thread")]
async fn p3_a_node_by_itself() {
    let (_machine, address, up) = socket().await;
    let hub = sdk::connect_to(&address, None).await.unwrap();
    up.send(false).unwrap();
    let hello = hub.hello().await.unwrap();
    assert!(hello.hub_away);

    let s = hub.start(On::node("").dir("/srv/x")).prompt("go").await.unwrap();
    assert_eq!(s.wait().await.unwrap().reply, "did: go");
    let mut sessions = hub.sessions();
    let session = || s.id.clone();
    let mut answered = vec!["Hub.Hello", "Sessions.Start", "Sessions.Wait"];
    macro_rules! ok {
        ($name:literal, $call:expr) => {{
            let got = $call.await;
            assert!(got.is_ok(), "{}: {:?}", $name, got.err());
            answered.push($name);
            got.unwrap()
        }};
    }
    let mut refused = Vec::new();
    macro_rules! no {
        ($name:literal, $call:expr) => {{
            let e = $call.await.err().unwrap();
            assert!(matches!(why(&e), Some(Why::Away(Away { hub: true, .. }))), "{}: {e:?}", $name);
            refused.push($name);
        }};
    }
    let attachments = vec![];
    let ask = SendRequest { session: session(), text: "more".into(), attachments, ..Default::default() };
    ok!("Sessions.Send", sessions.send(ask));
    ok!("Sessions.Unqueue", sessions.unqueue(UnqueueRequest { session: session(), ..Default::default() }));
    ok!("Sessions.Interrupt", sessions.interrupt(InterruptRequest { session: session() }));
    ok!("Sessions.SetModel", sessions.set_model(SetModelRequest { session: session(), ..Default::default() }));
    ok!("Sessions.SetMode", sessions.set_mode(SetModeRequest { session: session(), mode: "plan".into() }));
    let local = SetAccountRequest { session: session(), account: "local".into() };
    ok!("Sessions.SetAccount to local", sessions.set_account(local));
    let theirs = SetAccountRequest { session: session(), account: "work".into() };
    no!("Sessions.SetAccount to the hub's", sessions.set_account(theirs));
    ok!("Sessions.TaskOutput", sessions.task_output(TaskOutputRequest { session: session(), task: "t".into() }));
    ok!("Sessions.StopTask", sessions.stop_task(StopTaskRequest { session: session(), task: "t".into() }));
    ok!("Sessions.Get", sessions.get(GetRequest { session: session() }));
    ok!("Sessions.List", sessions.list(ListRequest::default()));
    no!(
        "Sessions.List by words",
        sessions.list(ListRequest {
            filter: Some(Filter { text: "x".into(), ..Default::default() }),
            ..Default::default()
        })
    );
    no!("Sessions.List of mine", sessions.list(ListRequest { filter: Some(mine()), ..Default::default() }));
    ok!("Sessions.Events", sessions.events(EventsRequest { session: session(), ..Default::default() }));
    no!("Sessions.SetLabels", sessions.set_labels(SetLabelsRequest::default()));
    no!("Sessions.Delete", sessions.delete(DeleteRequest::default()));
    no!("Sessions.GetDraft", sessions.get_draft(GetDraftRequest::default()));
    no!("Sessions.SetDraft", sessions.set_draft(SetDraftRequest::default()));
    no!("Sessions.Ask", sessions.ask(AskRequest::default()));
    no!("Sessions.Start under the hub's account", async {
        let mut start = hub.start(On::node(""));
        start.ask.account = "work".into();
        start.await
    });
    s.send("ask again").await.unwrap();
    let held = ok!("Requests.List", hub.requests()).remove(0);
    ok!("Requests.Resolve", held.allow());
    let mut w = watch_client::WatchClient::connect(address.clone()).await.unwrap();
    ok!("Watch.Watch", w.watch(WatchRequest::default()));
    ok!("Sessions.Kill", sessions.kill(KillRequest { session: session() }));
    ok!("Sessions.Resume", s.resume("on", ""));
    ok!("Nodes.List", hub.nodes());
    let mut nodes = nodes_client::NodesClient::connect(address).await.unwrap();
    ok!("Nodes.Health", nodes.health(HealthRequest::default()));
    let change = Some(set_node_request::Change::KeepAwake(true));
    ok!("Nodes.Set keep_awake", nodes.set(SetNodeRequest { node: "".into(), change }));
    no!("Nodes.Shells", nodes.shells(ShellsRequest::default()));
    println!("P3 answered by the node, {}: {}", answered.len(), answered.join(", "));
    println!("P3 refused for want of the hub, {}: {}", refused.len(), refused.join(", "));
}

#[tokio::test(flavor = "multi_thread")]
async fn p4_a_refusal_says_which() {
    let (_machine, address, up) = socket().await;
    let hub = sdk::connect_to(&address, None).await.unwrap();
    let s = hub.start(On::node("ghost001")).prompt("go").await.unwrap();
    hub.sessions().kill(KillRequest { session: s.id.clone() }).await.unwrap();
    let e = s.send("more").await.unwrap_err();
    assert_eq!(why(&e), Some(Why::State(WrongState { is: State::Ended.into() })), "{e:?}");
    let e = hub.allow("r1").await.unwrap_err();
    assert!(matches!(why(&e), Some(Why::Closed(c)) if c.by == "client:phone"), "{e:?}");

    let ask = EventsRequest { session: s.id.clone(), follow: true, ..Default::default() };
    let mut events = hub.sessions().events(ask).await.unwrap().into_inner();
    events.message().await.unwrap();
    up.send(false).unwrap();
    let e = loop {
        match events.message().await {
            Ok(m) => assert!(m.is_some(), "it ended without a word"),
            Err(e) => break e,
        }
    };
    assert_eq!(why(&e), Some(Why::Again(Again {})), "{e:?}");
    println!("P4 a detail came whole from a call and at a stream's end, in {} bytes", e.details().len());
}

/// A start that takes long and one whose answer is lost, by the same id: one session.
#[tokio::test(flavor = "multi_thread")]
async fn p4_a_start_is_made_once() {
    let (_machine, address, _up) = socket().await;
    let hub = sdk::connect_to(&address, None).await.unwrap();
    let start = hub.start(On::node("ghost001")).prompt("slow one");
    let ask = start.ask.clone();
    let s = start.await.unwrap();
    assert_eq!(hub.sessions().start(ask).await.unwrap().into_inner().session, s.id);
    assert_eq!(hub.list(Filter::default()).await.unwrap().len(), 1);
    println!("P4 a start asked for four times, behind a lost answer, is one session");
}

/// What a client holds, as the SDK's stream tells it.
#[derive(Default)]
struct Held {
    items: BTreeMap<String, String>,
    ends: BTreeMap<String, i32>,
    heard: usize,
    dropped: usize,
}

impl Held {
    async fn take(&mut self, events: &mut (impl StreamExt<Item = Option<Event>> + Unpin), quiet: u64) {
        while let Ok(Some(e)) = tokio::time::timeout(Duration::from_millis(quiet), events.next()).await {
            let Some(e) = e else {
                self.dropped += 1;
                self.items.clear();
                self.ends.clear();
                continue;
            };
            for f in e.facts {
                match f.body {
                    Some(Body::Item(i)) => drop(self.items.insert(i.id, i.text)),
                    Some(Body::Turn(t)) => drop(self.ends.insert(t.id, t.ended.unwrap_or_default().reason)),
                    _ => continue,
                }
                self.heard += 1;
            }
        }
    }
}

/// The sides change in the midst of a session's lines; the client begins on one or on the other.
#[tokio::test(flavor = "multi_thread")]
async fn p5_from_one_side_to_the_other_and_back() {
    for begins in [true, false] {
        let (machine, address, up) = socket().await;
        let hub = sdk::connect_to(&address, None).await.unwrap();
        let s = hub.start(On::node("ghost001")).prompt("long one").await.unwrap();
        up.send(begins).unwrap();
        let mut events = Box::pin(s.events());
        let mut held = Held::default();
        for change in 0..8 {
            for n in 0..25 {
                machine.line(&s.id, Role::Assistant, &format!("line {change}.{n}"));
                held.take(&mut events, 2).await;
            }
            // A turn's end has no line, so the node's part of a cursor does not tell of it.
            if change % 3 == 0 {
                machine.finish(&s.id);
            }
            up.send((change % 2 == 1) == begins).unwrap();
        }
        machine.finish(&s.id);
        up.send(true).unwrap();
        held.take(&mut events, 300).await;
        let mut whole = Held::default();
        let ask = EventsRequest { session: s.id.clone(), ..Default::default() };
        let direct = hub.sessions().events(ask).await.unwrap().into_inner();
        whole.take(&mut direct.map(|e| Some(e.unwrap())), 300).await;
        assert_eq!(whole.items.len(), 201);
        assert_eq!((&held.items, &held.ends), (&whole.items, &whole.ends));
        let from = if begins { "hub" } else { "node" };
        println!(
            "P5 begun at the {from}: {} items and {} ends, {} facts heard over 9 changes of side, {} times all dropped, none missing",
            whole.items.len(),
            whole.ends.len(),
            held.heard,
            held.dropped
        );
    }
}
