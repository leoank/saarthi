//! A machine goes on while its hub is away (ADR-0109, 8 and 9): over its own socket sessions are started, asked, steered and
//! answered, what is asked at both ends is done once, and the hub has all of it when it is back.

mod common;

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::Duration;

use common::HubProc;
use saarthi_client::facts::fact::Body;
use saarthi_client::v2::{self, Act, Bounds, Origin, invite_request};
use saarthi_client::{Failure, Hub, On, Token, Waited, over_socket};
use saarthi_node::identity::{FILE, Identity, secret};
use saarthi_node::node::{Machine, Node, Options, Tuning};

const SOON: Duration = Duration::from_secs(60);

/// A hub that comes and goes on its record, and a machine that joined it.
struct World {
    dir: PathBuf,
    addr: String,
    hub: Option<HubProc>,
    _tmp: tempfile::TempDir,
}

fn state(dir: &Path) -> PathBuf {
    dir.join("state")
}

/// The node of the machine, whose claude is the stand-in and has a login of its own.
async fn node(dir: &Path) -> Node {
    let claude_dir = dir.join("claude-home");
    std::fs::create_dir_all(&claude_dir).unwrap();
    common::write_fake(&dir.join("claude"), &dir.join("log"), &claude_dir);
    let opts = Options {
        claude: dir.join("claude").to_string_lossy().into_owned(),
        spawn_roots: vec![dir.join("work")],
        tuning: Tuning { shell: "/bin/sh".into(), transcript_poll: Duration::from_millis(20), ..Default::default() },
        machine: Some(Machine {
            identity: Some(state(dir).join(FILE)),
            claude_dir: claude_dir.clone(),
            registry_every: Duration::from_millis(100),
            wrapper_socket: dir.join("wrap/node.sock"),
            ..Machine::of(dir)
        }),
        ..Options::new("the-host", state(dir))
    };
    let node = Node::start(opts).await.unwrap();
    // Where the stand-in looks for its hooks.
    let hooks = format!(r#"{{"hooks":"http://{}/hook"}}"#, node.hook_addr());
    std::fs::write(claude_dir.join("settings.json"), hooks).unwrap();
    node
}

/// Whoever is the machine's user.
fn own(dir: &Path) -> Hub {
    Hub::over(over_socket(&saarthi_node::own_socket::path(&state(dir))), Token::None).patience(Duration::from_secs(5))
}

impl World {
    async fn new() -> Self {
        let (_tmp, dir) = common::folder();
        std::fs::create_dir_all(state(&dir)).unwrap();
        let mut world = Self { dir, addr: common::free(), hub: None, _tmp };
        world.hub_comes();
        let machine = invite_request::Machine { person: "owner".into(), name: "box".into(), replace: false };
        let address = format!("http://{}", world.addr);
        let ask = v2::InviteRequest {
            kind: Some(invite_request::Kind::Machine(machine)),
            address: address.clone(),
            ..Default::default()
        };
        let made = common::app(&world.addr).ask(ask, |c, r| async move { c.admin().invite(r).await }).await.unwrap();
        let code = made.link.split('&').find_map(|p| p.strip_prefix("code=")).unwrap().to_string();
        let (node, client) = (secret("sn_"), secret("sc_"));
        let hash = saarthi_hub::tokens::hash;
        let r = v2::RedeemRequest { code, client_hash: hash(&client), node_hash: hash(&node), ..Default::default() };
        let mut joins = v2::hub_client::HubClient::connect(address.clone()).await.unwrap();
        joins.redeem(r).await.unwrap();
        let is = Identity {
            hub: address,
            name: "box".into(),
            person: "owner".into(),
            node: Some(node),
            client: Some(client),
            tailnet_key: None,
        };
        is.save(&state(&world.dir).join(FILE)).unwrap();
        world
    }

    fn hub_comes(&mut self) {
        let accounts = saarthi_hub::accounts::Accounts::parse("work t-work\n").unwrap();
        let cfg = saarthi_hub::config::Config { accounts, ..common::config(&self.dir.join("hub.db")) };
        self.hub = Some(HubProc::start_as(cfg, &self.addr, None).0);
    }

    fn hub_goes(&mut self) {
        self.hub.take().unwrap().stop();
    }

    fn on(&self) -> On {
        On::node("box").dir(self.dir.join("work/app").to_string_lossy())
    }

    /// How often claude was started.
    fn starts(&self) -> usize {
        let log = std::fs::read_to_string(self.dir.join("log")).unwrap_or_default();
        log.lines().filter(|l| l.starts_with("started ")).count()
    }
}

/// Waits until the machine's socket is answered by the hub, or by the node itself.
async fn side(own: &Hub, away: bool) {
    let until = tokio::time::Instant::now() + SOON;
    while !own.hello().await.is_ok_and(|h| h.hub_away == away) {
        assert!(tokio::time::Instant::now() < until, "hub_away is not {away}: {:?}", own.hello().await);
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
}

async fn asked(s: &mut saarthi_client::Session) -> String {
    match tokio::time::timeout(SOON, s.wait_or_asked()).await.expect("in time").unwrap() {
        Waited::Asked(r) => r.id,
        other => panic!("{other:?}"),
    }
}

async fn reply(s: &mut saarthi_client::Session) -> String {
    tokio::time::timeout(SOON, s.wait()).await.expect("in time").unwrap().reply
}

/// All that is recorded of a session.
async fn facts(hub: &Hub, id: &str) -> Vec<Body> {
    let all = hub.session(id).events().all().await.unwrap();
    all.into_iter().flat_map(|e| e.facts).filter_map(|f| f.body).collect()
}

fn texts(facts: &[Body]) -> Vec<String> {
    let text = |b: &Body| if let Body::Item(i) = b { Some(i.text.clone()) } else { None };
    facts.iter().filter_map(text).collect()
}

fn is_away<T>(r: Result<T, Failure>) {
    let r = r.map(drop);
    assert!(matches!(&r, Err(Failure::Away { hub: true, .. })), "{r:?}");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_machine_goes_on_without_its_hub_and_the_hub_has_all_of_it_after() {
    let mut world = World::new().await;
    let node = node(&world.dir).await;
    let own = own(&world.dir);
    side(&own, false).await;
    let phone = common::app(&world.addr);

    let mut one = own.start(world.on()).account("local").prompt("one").await.unwrap();
    assert_eq!(reply(&mut one).await, "did: one");
    // Followed over the changes of sides, as a client does that knows of none.
    let mut said = one.items().follow();
    let mut watched = own.watch(Default::default());
    one.send("ask to make").await.unwrap();
    let held = asked(&mut one).await;
    let began = own.start(world.on()).account("local").prompt("before").request_id("across").await.unwrap();

    // Its program may be on its way still.
    common::until(&began, |s| s.last_reply == "did: before").await;

    world.hub_goes();
    side(&own, true).await;
    let you = own.hello().await.unwrap().you.unwrap();
    assert_eq!((you.launcher.as_str(), you.person.as_str()), ("client:box", "owner"));

    // What was held is held still, and is answered here.
    let open = own.requests(Default::default()).await.unwrap();
    assert_eq!(open.iter().map(|r| &r.id).collect::<Vec<_>>(), [&held]);
    assert_eq!(open[0].call.as_ref().unwrap().what, "make");
    own.allow(&held).await.unwrap();
    assert_eq!(reply(&mut one).await, "did: ask to make");
    match own.allow(&held).await {
        Err(Failure::Closed { closed, .. }) => assert_eq!((&*closed.by, &*closed.decision), ("client:box", "allow")),
        other => panic!("{other:?}"),
    }

    // What was asked of the hub is not done again here, nor what is asked here twice; and an id is good for one thing.
    let again = own.start(world.on()).account("local").prompt("before").request_id("across").await.unwrap();
    assert_eq!(again.id(), began.id());
    let bounds = Bounds { disallowed_tools: vec!["WebFetch".into()], ..Default::default() };
    let on = world.on();
    let two = |prompt: &str| {
        let start = own.start(on.clone()).account("local").prompt(prompt).request_id("r-2");
        start.label("job", "7").mode("plan").bounds(bounds.clone())
    };
    let mut second = two("two").await.unwrap();
    assert_eq!(reply(&mut second).await, "did: two");
    assert_eq!(two("two").await.unwrap().id(), second.id());
    assert!(matches!(two("another").await, Err(Failure::Invalid { .. })));
    assert_eq!(world.starts(), 3);

    // What is the hub's to know or to decide is not guessed.
    is_away(own.start(world.on()).prompt("under what?").await);
    is_away(own.start(world.on()).account("work").prompt("go").await);
    is_away(own.start(On::node("attic").dir("/w")).account("local").prompt("go").await);
    is_away(own.sessions(saarthi_client::mine()).await);
    is_away(own.session(one.id()).fork().prompt("go").await);
    is_away(own.ask(v2::ListQuotasRequest {}, |c, r| async move { c.quotas().list(r).await }).await);
    is_away(own.ask(v2::ListAccountsRequest {}, |c, r| async move { c.accounts().list(r).await }).await);
    let set = v2::SetLabelsRequest { sessions: vec![one.id().into()], ..Default::default() };
    is_away(own.ask(set, |c, r| async move { c.sessions().set_labels(r).await }).await);
    let token = Hub::over(over_socket(&saarthi_node::own_socket::path(&state(&world.dir))), "t-client");
    is_away(token.hello().await);
    assert_eq!(world.starts(), 3);

    // It is ended, and goes on held as it was.
    let id = second.id().to_string();
    second.kill().await.unwrap();
    common::until(&second, |s| s.state() == v2::State::Ended).await;
    second.resume().prompt("three").await.unwrap();
    assert_eq!(reply(&mut second).await, "did: three");
    let log = std::fs::read_to_string(world.dir.join("log")).unwrap();
    let resumed = log.lines().rfind(|l| l.starts_with("started ")).unwrap();
    assert!(resumed.contains("--resume") && resumed.contains("WebFetch"), "{resumed}");
    assert_eq!(second.get().await.unwrap().bounds, Some(bounds.clone()));

    // One that is open as the hub comes back is answered at both ends at once: one answer counts, and both hear which.
    second.send("ask again").await.unwrap();
    let both = asked(&mut second).await;
    world.hub_comes();
    let phones = async {
        loop {
            match phone.deny(&both, "no").await {
                // The machine is not back yet, or its request is not known yet.
                Err(Failure::Away { .. } | Failure::NotFound { .. }) => {}
                done => return done,
            }
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    };
    let machines = async {
        while common::app(&world.addr).nodes().await.is_ok_and(|n| n.iter().all(|n| !n.connected)) {
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
        own.allow(&both).await
    };
    let (at_phone, at_machine) = tokio::time::timeout(SOON, async { tokio::join!(phones, machines) }).await.unwrap();
    let (by, decision) = match (&at_phone, &at_machine) {
        (Ok(()), Err(Failure::Closed { closed, .. })) => (closed, ("client:test-client", "deny")),
        (Err(Failure::Closed { closed, .. }), Ok(())) => (closed, ("client:box", "allow")),
        other => panic!("one answer counts: {other:?}"),
    };
    assert_eq!((&*by.by, &*by.decision), decision);

    side(&own, false).await;
    // Asked for at the hub now: it is the one that was made without it.
    assert_eq!(two("two").await.unwrap().id(), id);
    assert_eq!(world.starts(), 4);
    // Whole on the record: who, under what, and what was said and decided.
    let s = common::until(&phone.session(&id), |s| s.last_reply == "did: ask again").await;
    assert_eq!((&*s.launched_by, &*s.account, &*s.mode, &*s.node), ("client:box", "local", "plan", &*you.node));
    assert_eq!((s.bounds.clone(), s.labels["job"].value.as_str(), s.origin()), (Some(bounds), "7", Origin::Spawned));
    let record = facts(&phone, &id).await;
    assert_eq!(texts(&record), ["two", "did: two", "three", "did: three", "ask again", "did: ask again"]);
    for (request, by, decision) in [(&held, "client:box", "allow"), (&both, decision.0, decision.1)] {
        let of = if request == &held { facts(&phone, one.id()).await } else { record.clone() };
        let closed = of.iter().filter_map(|b| if let Body::Closed(c) = b { Some(c) } else { None });
        let closed: Vec<_> = closed.filter(|c| &c.id == request).map(|c| (&*c.by, &*c.decision)).collect();
        assert_eq!(closed, [(by, decision)], "{request}");
    }
    let texts_of = texts(&facts(&phone, one.id()).await);
    assert_eq!(texts_of, ["one", "did: one", "ask to make", "did: ask to make"]);

    // Whoever followed was cut off by neither change, and missed nothing.
    let mut heard = Vec::new();
    while heard.last().is_none_or(|t| t != "did: ask to make") {
        heard.push(tokio::time::timeout(SOON, said.next()).await.expect("in time").unwrap().unwrap().text);
    }
    heard.dedup();
    assert_eq!(heard, texts_of);
    let mut seen = saarthi_client::Seen::default();
    while seen.sessions.get(&id).is_none_or(|s| s.labels.is_empty()) {
        seen.apply(tokio::time::timeout(SOON, watched.next()).await.expect("in time").unwrap().unwrap());
    }
    node.stop().await;
    world.hub_goes();
}

/// Starts and prompts while the hub goes and comes, each asked for by an id of its own until there is an answer, as a
/// program does that is begun anew: whichever end was asked first, each is done once.
#[tokio::test(flavor = "multi_thread")]
async fn what_is_asked_as_the_sides_change_is_done_once() {
    let mut world = World::new().await;
    let node = node(&world.dir).await;
    let own = own(&world.dir);
    side(&own, false).await;
    let mut one = own.start(world.on()).account("local").prompt("one").await.unwrap();
    reply(&mut one).await;
    let mut asked = tokio::task::JoinSet::new();
    let mut ids = std::collections::HashSet::new();
    for round in 0..3 {
        for n in 0..8 {
            let (own, on, id) = (own.clone(), world.on(), one.id().to_string());
            asked.spawn(async move {
                tokio::time::sleep(Duration::from_millis(n * 25)).await;
                let (name, until) = (format!("{round}-{n}"), tokio::time::Instant::now() + SOON);
                loop {
                    let start = own.start(on.clone()).account("local").prompt(format!("start {name}"));
                    let (start, mut s) = (start.request_id(&name), own.session(&id));
                    let done = match n % 2 {
                        0 => start.await.map(|s| s.id().to_string()),
                        _ => s.send(format!("say {name}")).request_id(&name).await.map(|_| name.clone()),
                    };
                    match done {
                        Ok(done) => return done,
                        Err(Failure::Away { .. } | Failure::Unreached { .. } | Failure::Unsure { .. })
                            if tokio::time::Instant::now() < until => {}
                        Err(e) => panic!("{name}: {e:?}"),
                    }
                    tokio::time::sleep(Duration::from_millis(20)).await;
                }
            });
        }
        tokio::time::sleep(Duration::from_millis(60)).await;
        world.hub_goes();
        tokio::time::sleep(Duration::from_millis(60)).await;
        world.hub_comes();
        while let Some(done) = asked.join_next().await {
            assert!(ids.insert(done.unwrap()), "two were given one session");
        }
        side(&own, false).await;
    }
    assert_eq!((ids.len(), world.starts()), (24, 13));
    let said = common::until(&one, |s| s.state() == v2::State::Idle).await;
    assert_eq!(said.origin(), Origin::Spawned);
    let log = std::fs::read_to_string(world.dir.join("log")).unwrap();
    for name in ids.iter().filter(|id| !id.starts_with("s_")) {
        assert_eq!(log.matches(&format!("say {name}\"")).count(), 1, "{name}");
    }
    node.stop().await;
    world.hub_goes();
}

/// The hub and the node say the same of a session, but for what only the hub knows.
#[tokio::test(flavor = "multi_thread")]
async fn the_node_says_of_a_session_what_the_hub_says() {
    let mut world = World::new().await;
    let git = world.dir.join("work/app/.git");
    std::fs::create_dir_all(&git).unwrap();
    std::fs::write(git.join("config"), "[remote \"origin\"]\n\turl = git@github.com:some/app.git\n").unwrap();
    let node = node(&world.dir).await;
    let own = own(&world.dir);
    side(&own, false).await;
    let bounds = Bounds { system_prompt: "Be brief.".into(), ..Default::default() };
    let start = own.start(world.on()).account("local").prompt("first").mode("plan").bounds(bounds).label("job", "7");
    let mut s = start.await.unwrap();
    reply(&mut s).await;
    s.send("fail this").await.unwrap();
    tokio::time::timeout(SOON, s.wait()).await.unwrap().unwrap();
    s.send("second").await.unwrap();
    assert_eq!(reply(&mut s).await, "did: second");
    let at_hub = common::until(&s, |s| s.last_reply == "did: second" && s.state() == v2::State::Idle).await;
    let (told, place) = (facts(&own, s.id()).await, s.place().cloned().unwrap());
    let commands = s.commands().await.unwrap();
    assert_eq!(commands.commands.iter().map(|c| c.name.as_str()).collect::<Vec<_>>(), ["mine"]);

    world.hub_goes();
    side(&own, true).await;
    assert_eq!(s.commands().await.unwrap(), commands);
    let here = s.get().await.unwrap();
    // The hub's alone: who launched it, its labels, and what they let one do.
    let theirs = |s: &v2::Session| v2::Session {
        launched_by: String::new(),
        launched_first: String::new(),
        person: String::new(),
        labels: HashMap::new(),
        can: s
            .can
            .iter()
            .filter(|a| ![Act::Fork, Act::SetLabels, Act::Ask].map(i32::from).contains(a))
            .copied()
            .collect(),
        ..s.clone()
    };
    assert_eq!((theirs(&here), here.remote.as_str()), (theirs(&at_hub), "github.com/some/app"));
    assert!(here.labels.is_empty() && here.launched_by.is_empty() && !at_hub.launched_by.is_empty());
    let ends = |all: &[Body]| {
        let ended = |b: &Body| if let Body::Turn(t) = b { t.ended.clone().map(|e| (t.id.clone(), e)) } else { None };
        all.iter().filter_map(ended).collect::<Vec<_>>()
    };
    let said = facts(&own, s.id()).await;
    let items = |all: &[Body]| all.iter().filter(|b| matches!(b, Body::Item(_))).cloned().collect::<Vec<_>>();
    assert_eq!(items(&said), items(&told));
    assert_eq!(ends(&said), ends(&told));
    // The last lines alone, and what comes after a place that the hub had given: nothing yet, and then the next.
    let last = own.session(s.id()).items().last(1).all().await.unwrap();
    assert_eq!(last.iter().map(|i| &*i.text).collect::<Vec<_>>(), ["did: second"]);
    let mut s = own.session(s.id()).after(place);
    assert!(tokio::time::timeout(Duration::from_millis(300), s.wait()).await.is_err());
    s.send("third").await.unwrap();
    assert_eq!(reply(&mut s).await, "did: third");
    node.stop().await;
}

/// The program of a session's agent is gone, and the hub is away: the mode that the session is kept in is kept all the same.
#[tokio::test(flavor = "multi_thread")]
async fn a_session_is_kept_in_its_mode_without_its_agent_s_program() {
    let mut world = World::new().await;
    let node = node(&world.dir).await;
    let own = own(&world.dir);
    side(&own, false).await;
    let mut s = own.start(world.on()).account("local").prompt("first").mode("dontAsk").await.unwrap();
    reply(&mut s).await;
    world.hub_goes();
    side(&own, true).await;
    std::fs::remove_file(world.dir.join("claude")).unwrap();
    own.start(world.on()).account("local").prompt("misses it").await.unwrap();
    let gone = async {
        while own.nodes().await.unwrap()[0].harnesses.iter().any(|h| h.name == "claude-code") {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    };
    tokio::time::timeout(SOON, gone).await.expect("it is missed");
    let mode = v2::SetModeRequest { session: s.id().into(), mode: "acceptEdits".into() };
    is_away(own.ask(mode, |c, r| async move { c.sessions().set_mode(r).await }).await);
    node.stop().await;
}

/// Run by the test below as a process of its own.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "run by the test below, as a process of its own"]
async fn the_node_that_is_killed() {
    let Ok(dir) = std::env::var("NODE_DIR").map(PathBuf::from) else { return };
    node(&dir).await.finished().await;
}

/// The hub away and the machine's node killed: what was begun meanwhile is nobody's guess when both are back.
#[tokio::test(flavor = "multi_thread")]
async fn how_a_session_was_begun_outlives_the_node() {
    let mut world = World::new().await;
    world.hub_goes();
    let log = std::fs::File::create(world.dir.join("node.log")).unwrap();
    let mut apart = std::process::Command::new(std::env::current_exe().unwrap());
    apart.args(["the_node_that_is_killed", "--exact", "--ignored", "--nocapture"]).env("NODE_DIR", &world.dir);
    let mut killed = apart.stdout(log.try_clone().unwrap()).stderr(log).spawn().unwrap();
    let own = own(&world.dir);
    side(&own, true).await;
    let bounds = Bounds { allowed_tools: vec!["Read".into()], ..Default::default() };
    let start =
        own.start(world.on()).account("local").prompt("go").mode("plan").bounds(bounds.clone()).label("job", "7");
    let mut s = start.await.unwrap();
    assert_eq!(reply(&mut s).await, "did: go");
    let id = s.id().to_string();
    killed.kill().unwrap();
    killed.wait().unwrap();

    world.hub_comes();
    let node = node(&world.dir).await;
    let at_hub = common::app(&world.addr).session(&id);
    let s = common::until(&at_hub, |s| s.last_reply == "did: go" && !s.labels.is_empty()).await;
    assert_eq!((&*s.launched_by, &*s.account, &*s.mode, &*s.profile), ("client:box", "local", "plan", "host"));
    assert_eq!((s.bounds.clone(), s.labels["job"].value.as_str()), (Some(bounds), "7"));
    assert_eq!((s.origin(), s.state()), (Origin::Spawned, v2::State::Ended));
    node.stop().await;
    world.hub_goes();
}
