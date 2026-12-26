//! `saarthi-client` against a real hub and a real node with a stand-in for claude: what it promises an app, also when
//! the way to the hub is cut, or carries what is asked and not what is answered.

mod common;

use std::future::IntoFuture;
use std::sync::Arc;
use std::time::Duration;

use common::{Fleet, linked};
use saarthi_client::facts::{CloseReason, Item, Reason, Role, fact::Body};
use saarthi_client::v2::{self, Filter, Life, State};
use saarthi_client::{Change, Failure, Follow, Hub, On, Seen, Session, Token, Waited, Watch, mine, question};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::watch;

#[allow(dead_code)] // its `main`
#[path = "../../client/examples/job.rs"]
mod job;

#[tokio::test(flavor = "multi_thread")]
async fn the_example_runs_a_job() {
    let fleet = Fleet::start().await;
    let said = job::job(fleet.client(), fleet.on()).await.unwrap();
    assert_eq!(said, ["did: go", "did: and then"]);
    fleet.stop().await;
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Way {
    Open,
    /// What is asked arrives, and no answer comes back.
    Deaf,
    Cut,
}

/// A way to the hub that a test closes, with how often it did: that breaks every connection there was.
struct Road {
    addr: String,
    way: watch::Sender<(Way, u32)>,
}

impl Road {
    async fn to(hub: &str) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap().to_string();
        let way = watch::Sender::new((Way::Open, 0));
        let (hub, ways) = (hub.to_string(), way.clone());
        tokio::spawn(async move {
            loop {
                let (from, _) = listener.accept().await.unwrap();
                tokio::spawn(carry(from, hub.clone(), ways.subscribe()));
            }
        });
        Self { addr, way }
    }

    fn is(&self, way: Way) {
        self.way.send_modify(|(now, cuts)| (*now, *cuts) = (way, *cuts + u32::from(way == Way::Cut)));
    }

    fn client(&self) -> Hub {
        Hub::at(&format!("http://{}", self.addr), "t-client").unwrap()
    }
}

async fn carry(from: TcpStream, hub: String, way: watch::Receiver<(Way, u32)>) {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let (now, before) = *way.borrow();
    if now == Way::Cut {
        return;
    }
    let Ok(to) = TcpStream::connect(hub).await else { return };
    let ((mut up_from, mut down_to), (mut down_from, mut up_to)) = (from.into_split(), to.into_split());
    let mut ways = way.clone();
    let up = tokio::io::copy(&mut up_from, &mut up_to);
    let down = async {
        let mut some = [0; 4096];
        while let Ok(n @ 1..) = down_from.read(&mut some).await {
            if way.borrow().0 == Way::Open && down_to.write_all(&some[..n]).await.is_err() {
                return;
            }
        }
    };
    tokio::select! {
        _ = up => {}
        () = down => {}
        _ = ways.wait_for(|(_, cuts)| *cuts != before) => {}
    }
}

async fn within<T>(what: impl Future<Output = T>) -> T {
    tokio::time::timeout(Duration::from_secs(30), what).await.expect("it never came")
}

/// Once what was asked has come to the hub, as `heard` says, its answer is lost and the way is open again.
async fn loses_the_answer<T>(road: &Road, asked: impl Future<Output = T>, heard: impl AsyncFn() -> bool) -> T {
    road.is(Way::Deaf);
    let breaks = async {
        while !heard().await {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        road.is(Way::Cut);
        road.is(Way::Open);
        std::future::pending().await
    };
    within(async {
        tokio::select! {
            asked = asked => asked,
            () = breaks => unreachable!(),
        }
    })
    .await
}

#[tokio::test(flavor = "multi_thread")]
async fn what_is_asked_for_is_done_once_though_its_answer_is_lost() {
    let fleet = Fleet::start().await;
    let road = Road::to(&fleet.addr).await;
    let hub = road.client();
    let read = |words: &str| fleet.log().matches(words).count();
    let start = || hub.start(fleet.on()).account("work").prompt("begin");
    let mut s = loses_the_answer(&road, async { start().await }, async || read("begin") > 0).await.unwrap();
    // Where it was before the prompt was lost with the answer: the wait is for the prompt all the same.
    assert_eq!(within(s.wait()).await.unwrap().reply, "did: begin");
    loses_the_answer(&road, async { s.send("go on").await }, async || read("go on") > 0).await.unwrap();
    assert_eq!(within(s.wait()).await.unwrap().reply, "did: go on");
    assert_eq!((read("begin"), read("go on")), (1, 1));

    // What has no id is not asked for twice, and that it may have been done is said.
    s.send("long work").await.unwrap();
    let seen = fleet.client().session(s.id());
    let idle = async || seen.get().await.unwrap().state() == State::Idle;
    let e = loses_the_answer(&road, s.interrupt(), idle).await.unwrap_err();
    assert!(matches!(e, Failure::Unsure { request_id: None, .. }), "{e:?}");
    assert_eq!(within(s.wait()).await.unwrap().end, Reason::Interrupted);

    // A decision that was taken is one's own, though that was heard from a second try.
    s.send("ask first").await.unwrap();
    let Waited::Asked(r) = within(s.wait_or_asked()).await.unwrap() else { panic!("nothing asked") };
    let decided = async || fleet.client().requests(mine()).await.unwrap().is_empty();
    loses_the_answer(&road, hub.allow(&r.id), decided).await.unwrap();
    let e = hub.allow(&r.id).await.unwrap_err();
    assert!(matches!(&e, Failure::Closed { closed, .. } if closed.by == "client:test-client"), "{e:?}");
    assert_eq!(within(s.wait()).await.unwrap().reply, "did: ask first");

    // Asked for by an id of one's own by a program that was begun again.
    let by = |hub: &Hub| hub.start(fleet.on()).account("work").prompt("the report").request_id("job 7");
    let (one, two) = (by(&hub).await.unwrap(), by(&fleet.client()).await.unwrap());
    assert_eq!(one.id(), two.id());
    assert_eq!(within(hub.session(two.id()).wait()).await.unwrap().reply, "did: the report");
    assert_eq!(read("the report"), 1);
    fleet.stop().await;
}

/// Its node made it and was killed with the hub before anybody heard of it: by the id that the app has there is one, and it
/// is over.
#[tokio::test(flavor = "multi_thread")]
async fn a_start_that_was_lost_with_its_node_is_a_session_that_is_over() {
    let mut fleet = Fleet::start().await;
    let by = |hub: &Hub| hub.start(fleet.on()).account("work").prompt("begin").label("job", "9").request_id("job 9");
    let id = by(&fleet.client()).await.unwrap().id().to_string();
    within(fleet.client().session(&id).wait()).await.unwrap();
    fleet.node.take().unwrap().stop().await;
    fleet.hub_stops();
    std::fs::remove_dir_all(fleet.dir.join("state/claude/projects")).unwrap();
    let db = sqlx::SqlitePool::connect(&fleet.dir.join("hub.db").to_string_lossy()).await.unwrap();
    for lost in ["UPDATE asked SET answer = NULL", "DELETE FROM events", "DELETE FROM turns", "DELETE FROM sessions"] {
        sqlx::query(lost).execute(&db).await.unwrap();
    }
    db.close().await;
    fleet.hub_starts();
    fleet.node = Some(common::node_of(&fleet.dir, &fleet.addr).await);
    linked(&fleet.client()).await;
    let mut s = fleet.client().start(fleet.on()).account("work").prompt("begin").request_id("job 9").await.unwrap();
    assert_eq!(s.id(), id);
    assert_eq!(within(s.wait()).await.unwrap().end, Reason::Ended);
    let is = s.get().await.unwrap();
    assert_eq!((is.state(), is.launched_by.as_str()), (State::Ended, "client:test-client"));
    // Nothing of it is left to go on with: that is said at once, and is not offered.
    assert!(!is.can().any(|a| matches!(a, v2::Act::Resume | v2::Act::Fork)));
    let e = within(s.resume().prompt("more").into_future()).await.unwrap_err();
    assert!(matches!(&e, Failure::Unsupported { what, .. } if what == "resume"), "{e:?}");
    let e = within(s.fork().prompt("more").into_future()).await.map(|_| ()).unwrap_err();
    assert!(matches!(&e, Failure::Unsupported { what, .. } if what == "fork"), "{e:?}");
    assert_eq!((is.cwd.as_str(), is.account.as_str()), (fleet.dir.join("work/app").to_str().unwrap(), "work"));
    assert_eq!(fleet.log().matches("started ").count(), 1);
    fleet.stop().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_failure_says_what_became_of_the_call() {
    let mut fleet = Fleet::start().await;
    let road = Road::to(&fleet.addr).await;
    let hub = road.client();
    let mut s = hub.start(fleet.on()).account("work").prompt("begin").await.unwrap();
    within(s.wait()).await.unwrap();

    let e = hub.start(On::node("nowhere").dir("/")).await.map(|_| ()).unwrap_err();
    assert!(matches!(e, Failure::NotFound { .. }), "{e:?}");
    let e = hub.start(On::node("test-node").dir("/etc")).account("work").await.map(|_| ()).unwrap_err();
    assert!(matches!(e, Failure::Invalid { .. }), "{e:?}");
    s.kill().await.unwrap();
    while s.get().await.unwrap().state() != State::Ended {}
    let e = s.send("more").await.unwrap_err();
    assert!(matches!(e, Failure::WrongState { is: State::Ended, .. }), "{e:?}");
    // Gone on with, the same handle is for what it became.
    s.resume().prompt("again").await.unwrap();
    assert_eq!(within(s.wait()).await.unwrap().reply, "did: again");

    // Sent, and nobody says what came of it: by its id it is asked for again, and is done once.
    road.is(Way::Deaf);
    // One that gives up soon, for what no answer comes to alone: how fast a busy machine answers is not what is tried.
    let mut hasty = road.client().patience(Duration::from_millis(500)).session(s.id());
    let sent = async { hasty.send("deploy").request_id("d1").await };
    let read = async || fleet.log().contains("deploy");
    let cut = async {
        while !read().await {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        road.is(Way::Cut);
        std::future::pending::<()>().await
    };
    let e = within(async {
        tokio::select! {
            e = sent => e.unwrap_err(),
            () = cut => unreachable!(),
        }
    })
    .await;
    assert!(matches!(&e, Failure::Unsure { request_id: Some(id), .. } if id == "d1"), "{e:?}");
    // Nothing that only reads may have been done.
    assert!(matches!(hasty.get().await.unwrap_err(), Failure::Unreached { .. }));
    road.is(Way::Open);
    s.send("deploy").request_id("d1").await.unwrap();
    assert_eq!(within(s.wait()).await.unwrap().reply, "did: deploy");
    assert_eq!(fleet.log().matches("deploy").count(), 1);

    // Its machine is away: that is said at once, and nothing was done.
    fleet.node.take().unwrap().stop().await;
    while hub.nodes().await.unwrap()[0].connected {}
    let e = hub.start(fleet.on()).account("work").await.map(|_| ()).unwrap_err();
    assert!(matches!(&e, Failure::Away { node, hub: false, .. } if node == "test-node"), "{e:?}");
    // And with no hub at all.
    fleet.hub_stops();
    let gone = fleet.client().patience(Duration::from_millis(300));
    let e = gone.start(fleet.on()).await.map(|_| ()).unwrap_err();
    assert!(matches!(e, Failure::Unreached { .. }), "{e:?}");
    let e = saarthi_client::connect_to(&format!("http://{}", fleet.addr), "t-client").await.map(|_| ()).unwrap_err();
    assert!(matches!(e, Failure::Unreached { .. }), "{e:?}");
    for (address, token) in [("s3cret", Token::from("t-client")), ("http://127.0.0.1:1", Token::File("s3cret".into()))]
    {
        let e = saarthi_client::connect_to(address, token).await.map(|_| ()).unwrap_err();
        assert!(!e.to_string().contains("s3cret"), "{e}");
    }
}

/// The texts of a session's items as they come, until `last`.
async fn texts(items: &mut Follow<Item>, last: &str) -> Vec<String> {
    let mut all = Vec::new();
    while all.last().is_none_or(|t| t != last) {
        all.push(within(items.next()).await.unwrap().unwrap().text);
    }
    all
}

#[tokio::test(flavor = "multi_thread")]
async fn a_session_is_followed_over_every_break_until_the_right_to_it_ends() {
    let mut fleet = Fleet::start().await;
    let road = Road::to(&fleet.addr).await;
    let mut s = fleet.starts("one").await.unwrap();
    let mut items = road.client().session(s.id()).items().follow();
    assert_eq!(texts(&mut items, "did: one").await, ["one", "did: one"]);
    within(s.wait()).await.unwrap();
    // The way is cut, what is said meanwhile comes after, and nothing twice.
    road.is(Way::Cut);
    s.send("two").await.unwrap();
    within(s.wait()).await.unwrap();
    road.is(Way::Open);
    assert_eq!(texts(&mut items, "did: two").await, ["two", "did: two"]);
    // The same of a hub that starts anew, for a wait too.
    let place = items.place().clone();
    let mut waits = s.clone();
    let waits = tokio::spawn(async move { waits.wait().await });
    fleet.hub_stops();
    fleet.hub_starts();
    linked(&fleet.client()).await;
    s.send("three").await.unwrap();
    assert_eq!(within(waits).await.unwrap().unwrap().reply, "did: three");
    assert_eq!(texts(&mut items, "did: three").await, ["three", "did: three"]);
    // From a place that was kept, and what is before it.
    let read = || fleet.client().session(s.id()).items();
    let of = |items: Vec<Item>| items.into_iter().map(|i| i.text).collect::<Vec<_>>();
    assert_eq!(of(read().after(place.clone()).all().await.unwrap()), ["three", "did: three"]);
    assert_eq!(of(read().before(place).last(1).all().await.unwrap()), ["two"]);
    assert_eq!(of(read().last(2).all().await.unwrap()), ["three", "did: three"]);

    // A hub that reads its records in another way now has it all come anew, and says so.
    let mut events = fleet.client().session(s.id()).events().last(1).follow();
    let begins = |e: &saarthi_client::facts::Event| e.facts.iter().any(|f| matches!(&f.body, Some(Body::Before(_))));
    assert!(begins(&within(events.next()).await.unwrap().unwrap()));
    while within(events.next()).await.unwrap().unwrap().from_record.is_empty() {}
    fleet.hub_stops();
    let db = sqlx::SqlitePool::connect(&fleet.dir.join("hub.db").to_string_lossy()).await.unwrap();
    sqlx::query("UPDATE sessions SET reading = reading + 1").execute(&db).await.unwrap();
    db.close().await;
    fleet.hub_starts();
    while !begins(&within(events.next()).await.unwrap().unwrap()) {}

    // The right to read ends, and with it what was read by it: said as that, and not tried again.
    let text = r#"forbid (principal, action == Saarthi::Action::"StreamSession", resource);"#;
    let set = v2::SetPolicyRequest { id: "no".into(), text: text.into() };
    fleet.client().ask(set, |c, r| async move { c.admin().set_policy(r).await }).await.unwrap();
    let end = loop {
        if let Err(e) = within(items.next()).await.unwrap() {
            break e;
        }
    };
    assert!(matches!(&end, Failure::Refused { action, .. } if action == "StreamSession"), "{end:?}");
    assert!(within(items.next()).await.is_none());
    fleet.stop().await;
}

async fn until(watch: &mut Watch, seen: &mut Seen, f: impl Fn(&Change) -> bool) -> Vec<Change> {
    let mut all = Vec::new();
    loop {
        let change = within(watch.next()).await.expect("it ended").unwrap();
        seen.apply(change.clone());
        all.push(change);
        if f(all.last().unwrap()) {
            return all;
        }
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_watch_tells_what_changed_while_it_was_cut_off() {
    let fleet = Fleet::start().await;
    let road = Road::to(&fleet.addr).await;
    let hub = fleet.client();
    let mut all: Vec<Session> = Vec::new();
    for prompt in ["ends", "is deleted", "is relabelled", "goes on"] {
        let mut s = fleet.starts(prompt).label("job", "1").await.unwrap();
        within(s.wait()).await.unwrap();
        all.push(s);
    }
    let [ends, deleted, relabelled, goes_on] = &mut all[..] else { unreachable!() };
    let first = goes_on.ask([question("First?", ["Yes"])]).await.unwrap();
    let draft = |session: &Session, text: &str| v2::SetDraftRequest { session: session.id().into(), text: text.into() };
    let drafts = async |ask| hub.ask(ask, |c, r| async move { c.sessions().set_draft(r).await }).await.unwrap();
    drafts(draft(goes_on, "and th")).await;
    let filter = Filter { labels: [("job".to_string(), "1".to_string())].into(), ..mine() };
    let (mut watch, mut seen) = (road.client().watch(filter.clone()), Seen::default());
    let ready = |c: &Change| *c == Change::Ready;
    until(&mut watch, &mut seen, ready).await;
    assert_eq!((seen.sessions.len(), seen.nodes.len(), seen.requests.len(), seen.drafts.len()), (4, 1, 1, 1));

    road.is(Way::Cut);
    let away = until(&mut watch, &mut seen, |c| matches!(c, Change::Away(_))).await;
    assert_eq!(away.len(), 1);
    ends.kill().await.unwrap();
    deleted.kill().await.unwrap();
    let delete = v2::DeleteRequest { session: deleted.id().into() };
    while hub.ask(delete.clone(), |c, r| async move { c.sessions().delete(r).await }).await.is_err() {}
    let relabel = v2::SetLabelsRequest {
        sessions: vec![relabelled.id().into()],
        set: [("job".to_string(), "2".to_string())].into(),
        remove: vec![],
    };
    hub.ask(relabel, |c, r| async move { c.sessions().set_labels(r).await }).await.unwrap();
    first.withdraw().await.unwrap();
    let second = goes_on.ask([question("Second?", ["Yes"])]).await.unwrap();
    drafts(draft(goes_on, "")).await;
    let new = fleet.starts("is new").label("job", "1").await.unwrap();
    road.is(Way::Open);
    let told = until(&mut watch, &mut seen, ready).await;
    let of = |id: &str| told.iter().filter(|c| matches!(c, Change::Session(s) if s.id == id)).count();
    assert!(told.contains(&Change::Left(deleted.id().into())) && told.contains(&Change::Left(relabelled.id().into())));
    assert!(told.iter().any(|c| matches!(c, Change::Session(s) if s.id == ends.id() && s.state() == State::Ended)));
    assert!(told.iter().any(|c| matches!(c, Change::Closed(c) if c.id == first.id())));
    assert!(told.iter().any(|c| matches!(c, Change::Draft(d) if d.text.is_empty())));
    assert_eq!((of(new.id()), of(deleted.id()), of(relabelled.id())), (1, 0, 0));
    assert!(seen.requests.contains_key(second.id()) && seen.requests.len() == 1 && seen.drafts.is_empty());
    // What it comes to is what somebody sees who begins now.
    let (mut anew, mut whole) = (hub.watch(Filter { life: Life::Both.into(), ..filter }), Seen::default());
    until(&mut anew, &mut whole, ready).await;
    while seen != whole {
        tokio::select! {
            c = watch.next() => { seen.apply(c.unwrap().unwrap()); }
            c = anew.next() => { whole.apply(c.unwrap().unwrap()); }
            () = tokio::time::sleep(Duration::from_secs(10)) => panic!("{seen:#?}\n{whole:#?}"),
        }
    }
    fleet.stop().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_token_that_is_revoked_ends_a_watch_and_one_in_a_file_is_read_again() {
    let fleet = Fleet::start().await;
    let file = fleet.dir.join("token");
    std::fs::write(&file, "t-client\n").unwrap();
    let from_file = Hub::at(&format!("http://{}", fleet.addr), Token::File(file.clone())).unwrap();
    let mut kept = from_file.watch(Filter::default()).keep();
    let mut watch = fleet.client().watch(Filter::default());
    let mut seen = Seen::default();
    until(&mut watch, &mut seen, |c| *c == Change::Ready).await;
    within(kept.wait_for(|seen| seen.away.is_none() && seen.nodes.len() == 1)).await.unwrap();

    let phone = Hub::at(&format!("http://{}", fleet.addr), "t-phone").unwrap();
    let all = phone.ask(v2::CredentialsRequest {}, |c, r| async move { c.admin().credentials(r).await }).await.unwrap();
    let id = all.credentials.into_iter().find(|c| c.name == "test-client").unwrap().id;
    let revoke = v2::RevokeCredentialRequest { id, invited: false };
    phone.ask(revoke, |c, r| async move { c.admin().revoke_credential(r).await }).await.unwrap();
    let end = loop {
        match within(watch.next()).await.expect("it ended without a word") {
            Ok(change) => _ = seen.apply(change),
            Err(e) => break e,
        }
    };
    assert!(matches!(end, Failure::Unauthenticated { .. }), "{end:?}");
    assert!(within(watch.next()).await.is_none() && seen.away.is_some());
    within(kept.wait_for(|seen| seen.away.is_some())).await.unwrap();
    std::fs::write(&file, "t-phone\n").unwrap();
    within(kept.wait_for(|seen| seen.away.is_none())).await.unwrap();
    assert_eq!(from_file.hello().await.unwrap().you.unwrap().launcher, "client:phone");
    fleet.stop().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_question_is_answered_withdrawn_or_over() {
    let mut fleet = Fleet::start().await;
    let hub = fleet.client();
    let mut s = fleet.starts("begin").await.unwrap();
    within(s.wait()).await.unwrap();
    let asked = Arc::new(s.ask([question("Which lesson next?", ["Loops", "Traits"])]).await.unwrap());
    let open = hub.requests(mine()).await.unwrap();
    assert_eq!((open.len(), open[0].id.as_str(), open[0].asked_by.as_str()), (1, asked.id(), "client:test-client"));
    let waits = tokio::spawn({
        let asked = asked.clone();
        async move { asked.answered().await }
    });
    // It is waited for though the hub is another by then.
    fleet.hub_stops();
    fleet.hub_starts();
    linked(&hub).await;
    hub.answer(asked.id(), [("Which lesson next?", vec!["Traits"])]).await.unwrap();
    assert_eq!(within(waits).await.unwrap().unwrap()["Which lesson next?"], ["Traits"]);

    let asked = s.ask([question("Go on?", ["Yes"])]).await.unwrap();
    asked.withdraw().await.unwrap();
    let closed = |e: Failure| match e {
        Failure::Closed { closed, .. } => (closed.reason(), closed.decision),
        e => panic!("{e:?}"),
    };
    assert_eq!(closed(asked.answered().await.unwrap_err()), (CloseReason::Resolved, "withdrawn".to_string()));
    let asked = s.ask([question("Now?", ["Yes"])]).open_for(Duration::from_secs(1)).await.unwrap();
    assert_eq!(closed(within(asked.answered()).await.unwrap_err()).0, CloseReason::Timeout);
    let said = s.items().all().await.unwrap();
    assert!(said.iter().all(|i| i.role() != Role::Tool));
    fleet.stop().await;
}
