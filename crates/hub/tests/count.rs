//! `Sessions.Count` says what `Sessions.List` has: for many filters, words among them, every number is held against the
//! sessions that a list with that choice in the filter pages through, for the owner and for a member.

mod common;

use std::collections::{BTreeMap, BTreeSet};
use std::time::Instant;

use common::apart::Dice;
use common::{HubProc, app};
use saarthi_client::Hub;
use saarthi_client::v2::*;
use saarthi_hub::db::Db;
use saarthi_hub::record::Arrival;
use saarthi_hub::tokens::hash;
use saarthi_node::identity::secret;
use saarthi_proto::event::v1::Session as Told;
use saarthi_proto::event::v2::fact::Body as Said;
use saarthi_proto::event::v2::{Checkout, Event, Fact, Item, Record, RecordKind, Role, State as Patch, Title};
use tonic::Code;

const REMOTES: [&str; 4] = ["", "github.com/some/app", "github.com/some/app/sub", "github.com/some/web"];
const PROJECTS: [&str; 4] = ["", "app", "web", "it's \"so\" 100%_"];

fn fact(body: Said) -> Fact {
    Fact { body: Some(body) }
}

/// A line of session `id`, as its node says it.
async fn line(db: &Db, node: &str, id: &str, n: usize, text: &str) {
    let item = Item { id: format!("{id}-{n}#0"), role: Role::User.into(), text: text.into(), ..Default::default() };
    let event = Event { session: id.into(), time_ms: 5, facts: vec![fact(Said::Item(item))], ..Default::default() };
    let record = Some(Record { kind: RecordKind::Line.into(), id: format!("{id}-{n}"), body: b"{}".to_vec() });
    db.ingest(node, vec![Arrival { link_seq: 0, event, record }]).await.unwrap();
}

/// A hub with `n` sessions of the owner's and of ana's, on two machines, and a client of each.
async fn hub(n: usize) -> (tempfile::TempDir, HubProc, Hub, Hub) {
    let dir = tempfile::tempdir().unwrap();
    let (hub, addr) = HubProc::start(&dir.path().join("hub.db"), "127.0.0.1:0");
    let owner = app(&addr);
    let ana = OnboardRequest { name: "ana".into(), role: "member".into() };
    owner.ask(ana, |c, r| async move { c.admin().onboard(r).await }).await.unwrap();
    let phone = invite_request::Device { person: "ana".into(), name: "ana-phone".into(), ..Default::default() };
    let kind = Some(invite_request::Kind::Client(phone));
    let ask = InviteRequest { kind, address: "http://hub:7700".into(), ..Default::default() };
    let made = owner.ask(ask, |c, r| async move { c.admin().invite(r).await }).await.unwrap();
    let code = made.link.split('&').find_map(|p| p.strip_prefix("code=")).unwrap().to_string();
    let token = secret("sc_");
    let r = RedeemRequest { code, client_hash: hash(&token), ..Default::default() };
    owner.ask(r, |c, r| async move { c.hub().redeem(r).await }).await.unwrap();
    let ana = Hub::at(&format!("http://{addr}"), token).unwrap();
    let hers = ana.hello().await.unwrap().you.unwrap().launcher;

    let db = Db::open(&dir.path().join("hub.db")).await.unwrap();
    let mut nodes = Vec::new();
    for name in ["test-node", "other-node"] {
        nodes.push(db.register_node(name, "0", 1).await.unwrap().0);
    }
    let mut dice = Dice(7);
    for i in 0..n {
        let (id, node) = (format!("s{i}"), &nodes[dice.roll(2)]);
        let by = ["client:test-client", "node:test-node", "client:other", &hers][dice.roll(4)];
        let mut labels = std::collections::HashMap::new();
        for (key, values) in [("project", &PROJECTS[..]), ("job", &["", "1", "2"])] {
            let value = values[dice.roll(values.len())];
            if !value.is_empty() {
                labels.insert(key.to_string(), value.to_string());
            }
        }
        db.record_launch(node, &id, by, &labels, &Default::default(), &Default::default()).await.unwrap();
        let cwd = ["/w/app", "/w/app/sub", "/w/apple"][dice.roll(3)];
        let ended = dice.roll(3) > 0;
        let s = Told {
            id: id.clone(),
            harness: "h".into(),
            harness_session: format!("own-{i}"),
            cwd: cwd.into(),
            launched_by: by.into(),
            started_ms: 1 + dice.roll(40) as i64,
            ended_ms: ended.then_some(100),
            ..Default::default()
        };
        db.store_session(node, &s).await.unwrap();
        let title = ["Fix the parser", "Write a report"][dice.roll(2)];
        let title = Some(Title { text: title.into(), source: "ai-title".into() });
        let remote = REMOTES[dice.roll(REMOTES.len())];
        let checkout = (!remote.is_empty()).then(|| Checkout { remote: remote.into(), top: cwd.into() });
        db.said(node, &id, 2, vec![fact(Said::State(Patch { title, checkout, ..Default::default() }))]).await.unwrap();
        // Some never had a line: one of those that ended is in no list, but found by its title.
        for n in 0..dice.roll(3) {
            line(&db, node, &id, n, ["the parser is slow", "nothing of note"][dice.roll(2)]).await;
        }
    }
    (dir, hub, owner, ana)
}

async fn listed(hub: &Hub, filter: Filter) -> Vec<String> {
    let all: Vec<String> = hub.sessions(filter).await.unwrap().into_iter().map(|s| s.id).collect();
    assert_eq!(all.iter().collect::<BTreeSet<_>>().len(), all.len(), "each once");
    all
}

/// Every filter with none, one or two of its parts set, some with three, and with words.
fn filters(dice: &mut Dice, n: usize, node: &str, by: &[&str]) -> Vec<Filter> {
    let mut all = vec![Filter::default()];
    for _ in 0..n {
        let mut f = Filter::default();
        for _ in 0..=dice.roll(3) {
            match dice.roll(10) {
                0 => f.node = node.into(),
                1 => f.launched_by = by[dice.roll(by.len())].into(),
                2 => f.person = ["me", "ana", "owner", "nobody"][dice.roll(4)].into(),
                3 => f.remote = REMOTES[1 + dice.roll(3)].into(),
                4 => f.life = [Life::Live, Life::Ended, Life::Both][dice.roll(3)].into(),
                5 => drop(f.labels.insert("project".into(), PROJECTS[1 + dice.roll(3)].into())),
                6 => drop(f.labels.insert("job".into(), "1".into())),
                7 => f.without.push(["project", "job", "none"][dice.roll(3)].into()),
                8 => f.cwd = "/w/app".into(),
                _ => f.text = ["pars", "the parser", "report ", "slow", "--"][dice.roll(5)].into(),
            }
        }
        all.push(f);
    }
    all
}

/// Each number of a count against the list with that choice. How many there were.
async fn agrees(hub: &Hub, filter: Filter) -> usize {
    let asked = ["job", "project", "none"];
    let got = hub.count(filter.clone(), &asked).await.unwrap().expect("a hub that counts");
    let whole = listed(hub, filter.clone()).await;
    assert_eq!(got.total as usize, whole.len(), "{filter:?}");
    type Sets = Box<dyn Fn(&mut Filter, &str) + Send + Sync>;
    let mut lists: Vec<(&str, Vec<Count>, u32, Sets)> = vec![
        ("node", got.nodes, 0, Box::new(|f, v| f.node = v.into())),
        ("launcher", got.launchers, 0, Box::new(|f, v| f.launched_by = v.into())),
        ("person", got.persons, 0, Box::new(|f, v| f.person = v.into())),
        ("remote", got.remotes, 0, Box::new(|f, v| f.remote = v.into())),
    ];
    assert_eq!(got.labels.iter().map(|l| l.key.as_str()).collect::<Vec<_>>(), asked);
    for l in got.labels {
        let key = l.key.clone();
        let sets: Sets = Box::new(move |f, v| {
            f.labels.remove(&key);
            f.without.retain(|k| *k != key);
            match v {
                "" => {}
                "without" => f.without.push(key.clone()),
                v => drop(f.labels.insert(key.clone(), v.into())),
            }
        });
        lists.push(("label", l.values, l.without, sets));
    }
    let mut n = 1;
    for (part, counts, without, sets) in &lists {
        let with = |value: &str| {
            let mut f = filter.clone();
            sets(&mut f, value);
            f
        };
        assert!(counts.is_sorted_by(|a, b| a.sessions >= b.sessions) && counts.iter().all(|c| c.sessions > 0));
        for c in counts {
            assert_eq!(listed(hub, with(&c.value)).await.len(), c.sessions as usize, "{part} {c:?} of {filter:?}");
        }
        // And no value is left out: with none chosen there are as many as all of them have, but that nobody knows the
        // repository of some.
        let all: u32 = counts.iter().map(|c| c.sessions).sum::<u32>() + without;
        let open = hub.sessions(with("")).await.unwrap();
        let open = open.iter().filter(|s| *part != "remote" || !s.remote.is_empty()).count();
        // Nor is a machine named to whoever may not see it, though a session of their own is there.
        if *part != "node" || all > 0 {
            assert_eq!(open, all as usize, "{part} of {filter:?}");
        }
        if *part == "label" {
            assert_eq!(listed(hub, with("without")).await.len(), *without as usize, "without, of {filter:?}");
        }
        n += counts.len();
    }
    for (life, count) in [(Life::Live, got.live), (Life::Ended, got.ended)] {
        assert_eq!(
            listed(hub, Filter { life: life.into(), ..filter.clone() }).await.len(),
            count as usize,
            "{filter:?}"
        );
    }
    n
}

#[tokio::test(flavor = "multi_thread")]
async fn every_number_is_what_a_list_with_that_choice_has() {
    let (_dir, stop, owner, ana) = hub(200).await;
    let everything = owner.count(Filter::default(), &[]).await.unwrap().unwrap();
    assert_eq!(
        everything.labels.iter().map(|l| l.key.as_str()).collect::<Vec<_>>(),
        ["project"],
        "by none, by project"
    );
    assert_eq!((everything.nodes.len(), everything.persons.len(), everything.remotes.len()), (2, 2, 3));
    let mut dice = Dice(11);
    let by = ["me", "client:", "node:", "client:test-client", "client:other", "app:"];
    let mut compared = 0;
    for f in filters(&mut dice, 40, "test-node", &by) {
        compared += agrees(&owner, f).await;
    }
    assert!(compared > 300, "{compared}");

    // A member is told of no value that is another's alone, and has no number with another's in it.
    let own = ana.count(Filter::default(), &["project", "job"]).await.unwrap().unwrap();
    assert!(own.total > 20 && own.total < everything.total / 2, "{} of {}", own.total, everything.total);
    assert_eq!(own.persons, [Count { value: "ana".into(), sessions: own.total }]);
    assert_eq!((own.launchers.len(), own.nodes.len()), (1, 0));
    let others = ana.count(Filter { person: "owner".into(), ..Default::default() }, &[]).await.unwrap().unwrap();
    assert_eq!((others.total, others.live, others.ended, others.nodes.len()), (0, 0, 0, 0));
    assert_eq!(others.persons, own.persons, "whose, with that left out");
    // The owner's machines are not there for her.
    let there = Filter { node: "test-node".into(), ..Default::default() };
    assert!(ana.count(there.clone(), &[]).await.is_err() && ana.sessions(there).await.is_err());
    for f in filters(&mut dice, 20, "", &by) {
        agrees(&ana, f).await;
    }
    stop.stop();
}

/// A word that is on more lines than are looked at for the best: whoever goes on through the pages gets to each session.
#[tokio::test(flavor = "multi_thread")]
async fn words_that_are_everywhere_are_counted_and_paged_to_the_last() {
    let (dir, stop, owner, _ana) = hub(0).await;
    let db = Db::open(&dir.path().join("hub.db")).await.unwrap();
    let (node, _) = db.register_node("test-node", "0", 1).await.unwrap();
    for i in 0..230 {
        let id = format!("s{i}");
        let s = Told { id: id.clone(), harness: "h".into(), cwd: "/w".into(), started_ms: 1, ..Default::default() };
        db.store_session(&node, &s).await.unwrap();
        // The first has the best lines, and more of them than are looked at.
        match i {
            0 => {
                for n in 0..520 {
                    line(&db, &node, &id, n, "parser").await;
                }
            }
            _ => line(&db, &node, &id, 0, "a long line in which there is a word of the parser too").await,
        }
    }
    let f = Filter { text: "parser".into(), ..Default::default() };
    assert_eq!(owner.count(f.clone(), &[]).await.unwrap().unwrap().total, 230);
    assert_eq!(listed(&owner, f).await.len(), 230);
    stop.stop();
}

#[tokio::test(flavor = "multi_thread")]
async fn what_cannot_be_counted_by_is_refused() {
    let (_dir, stop, owner, _) = hub(0).await;
    for remote in ["app", "github.com/../x"] {
        let f = Filter { remote: remote.into(), ..Default::default() };
        let refused = [owner.count(f.clone(), &[]).await.unwrap_err(), owner.sessions(f).await.unwrap_err()];
        assert!(refused.iter().all(|e| matches!(e, saarthi_client::Failure::Invalid { .. })), "{remote}: {refused:?}");
    }
    let keys: Vec<String> = (0..17).map(|n| format!("k{n}")).collect();
    let keys: Vec<&str> = keys.iter().map(String::as_str).collect();
    for wrong in [&keys[..], &["a b"], &[""]] {
        let e = owner.count(Filter::default(), wrong).await.unwrap_err();
        assert!(matches!(e, saarthi_client::Failure::Invalid { .. }), "{e:?}");
    }
    // An address of a repository is its name.
    let f = Filter { remote: "git@github.com:some/app.git".into(), ..Default::default() };
    assert_eq!(owner.count(f, &[]).await.unwrap().unwrap().total, 0);
    // Whoever watches is told of what cannot be judged there.
    let f = Filter { remote: REMOTES[1].into(), ..Default::default() };
    let e = owner.requests(f).await.unwrap_err();
    assert!(!matches!(e, saarthi_client::Failure::Other { code: Code::Internal, .. }), "{e:?}");
    stop.stop();
}

/// Run by hand, in a release build: what a touch of a filter costs.
#[tokio::test(flavor = "multi_thread")]
#[ignore]
async fn how_long_a_count_takes() {
    for n in [350, 3000] {
        let (_dir, stop, owner, ana) = hub(n).await;
        let open = Filter::default;
        for (who, hub) in [("owner", &owner), ("ana", &ana)] {
            let filters: BTreeMap<&str, Filter> = [
                ("no filter", open()),
                ("one project", Filter { labels: [("project".into(), "app".into())].into(), ..open() }),
                ("words", Filter { text: "pars".into(), ..open() }),
            ]
            .into();
            for (what, f) in filters {
                let mut took = Vec::new();
                for _ in 0..15 {
                    let at = Instant::now();
                    hub.count(f.clone(), &["project", "job"]).await.unwrap();
                    took.push(at.elapsed());
                }
                took.sort();
                println!("{n} sessions, {who}, {what}: {:?} in the middle, {:?} at most", took[7], took[14]);
            }
        }
        stop.stop();
    }
}
