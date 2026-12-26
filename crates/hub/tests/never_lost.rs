//! Apps on `saarthi-client` against a hub and a node that are killed at random: every call ends with one truth, which
//! is what reached claude; a prompt is answered by its own turn; and neither one who watches nor one who follows has
//! missed anything in the end. `STORIES=100 cargo test -p saarthi-hub --test never_lost` runs more of them, `SEED=` one
//! again.

mod common;

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use common::apart::{Dice, hub, logs, node, run_node, stories};
use common::{folder, free, linked};
use saarthi_client::facts::{Event, Reason, fact::Body};
use saarthi_client::v2::{Filter, Life, State};
use saarthi_client::{Change, Failure, Hub, On, Seen, Session, Watch, mine, question};
use tokio::sync::watch;

#[tokio::test(flavor = "multi_thread")]
#[ignore = "run by the test beside it, as a process of its own"]
async fn the_node_that_is_killed() {
    run_node().await;
}

/// What an app was told of each of its prompts, by the words of it that no other has.
type Told = Arc<Mutex<BTreeMap<String, String>>>;

/// How long something is killed all the time, before the apps come to their end.
const KILLS: Duration = Duration::from_secs(20);

#[derive(Clone)]
struct Story {
    begun: std::time::Instant,
    told: Told,
    sessions: watch::Sender<Vec<Session>>,
}

impl Story {
    fn is_over(&self) -> bool {
        self.begun.elapsed() > KILLS
    }
}

/// Whether it got as far as claude, as far as the app was told: it did, as it was answered.
const ANSWERED: &str = "answered";
/// Its machine took it, and may have been killed before claude read it.
const TAKEN: &str = "taken";
const NOT: &str = "not done";
/// Its node was killed in the midst of it, and nobody can ever say.
const UNSURE: &str = "it may have been done";

/// What goes on for a while in a story, and comes to an end when everything is there again.
async fn within<T>(what: &str, f: impl Future<Output = T>) -> T {
    let late = |_| panic!("never came to an end: {what}");
    tokio::time::timeout(Duration::from_secs(120), f).await.unwrap_or_else(late)
}

fn note(told: &Told, words: &str, made: &Result<(), Failure>) {
    let is = match made {
        Ok(()) => TAKEN,
        Err(Failure::Unsure { request_id: Some(_), .. }) => UNSURE,
        Err(Failure::WrongState { .. } | Failure::Away { .. } | Failure::Unreached { .. }) => NOT,
        Err(e) => panic!("{words}: {e:?}"),
    };
    told.lock().unwrap().insert(words.into(), is.into());
}

/// An app with a session after the other: it prompts, waits for the answer, and goes on with one that ended under it.
async fn app(n: usize, hub: Hub, on: On, story: Story, mut dice: Dice) {
    let mut session: Option<Session> = None;
    for step in 0.. {
        if story.is_over() {
            return;
        }
        tokio::time::sleep(Duration::from_millis([0, 30, 200][dice.roll(3)])).await;
        let words = format!("words-{n}-{step}-");
        let what = format!("{words} of {:?}", session.as_ref().map(|s| s.id().to_string()));
        let made = match &mut session {
            Some(s) if dice.roll(5) > 0 => {
                let made = match dice.roll(3) {
                    0 => within(&what, s.send(&words).after_interrupt().into_future()).await,
                    _ => within(&what, s.send(&words).into_future()).await,
                };
                match made {
                    Err(Failure::WrongState { is: State::Ended, .. }) => {
                        within(&what, s.resume().prompt(&words).into_future()).await
                    }
                    made => made.map(|_| ()),
                }
            }
            _ => {
                let start = hub.start(on.clone()).account("work").prompt(&words);
                within(&what, start.into_future()).await.map(|s| {
                    story.sessions.send_modify(|all| all.push(s.clone()));
                    session = Some(s);
                })
            }
        };
        note(&story.told, &words, &made);
        let Some(s) = session.as_mut().filter(|_| made.is_ok()) else {
            tokio::time::sleep(Duration::from_millis(200)).await;
            continue;
        };
        let turn = within(&what, s.wait()).await.unwrap_or_else(|e| panic!("{what}: {e:?}"));
        // Its own turn's end, or that of a session that its node took with it.
        match turn.end {
            Reason::Done => {
                assert_eq!(turn.reply, format!("did: {words}"), "{what}");
                story.told.lock().unwrap().insert(words.clone(), ANSWERED.into());
            }
            Reason::Ended | Reason::Killed => {}
            end => panic!("{what} ended as {end:?}: {turn:?}"),
        }
        // A question of its own is answered by a person as it was asked.
        if turn.end == Reason::Done && dice.roll(3) == 0 {
            let asked = async {
                match s.ask([question(&words, [format!("yes-{words}")])]).await {
                    Ok(asked) => asked.answered().await,
                    Err(e) => Err(e),
                }
            };
            match within(&what, asked).await {
                Ok(answers) => assert_eq!(answers[&words], [format!("yes-{words}")]),
                Err(Failure::Closed { .. } | Failure::WrongState { .. } | Failure::Away { .. }) => {}
                // The hub did not come back for as long as the app has patience: it may ask again by the same id.
                Err(Failure::Unreached { .. } | Failure::Unsure { request_id: Some(_), .. }) => {}
                Err(e) => panic!("{what}: {e:?}"),
            }
        }
    }
}

/// Somebody who answers whatever is asked.
async fn person(hub: Hub, mut watch: Watch) {
    while let Some(change) = watch.next().await {
        let Change::Request(r) = change.unwrap() else { continue };
        let text = r.tool.unwrap().questions[0].text.clone();
        let made = hub.answer(&r.id, [(text.clone(), vec![format!("yes-{text}")])]).await;
        assert!(matches!(made, Ok(()) | Err(Failure::Closed { .. } | Failure::Unreached { .. })), "{text}: {made:?}");
    }
}

/// What a session's events come to, each once and in their order.
#[derive(Default, Debug, PartialEq)]
struct Heard(Vec<(u64, Vec<Body>)>);

impl Heard {
    fn take(&mut self, e: Event) {
        let bodies: Vec<Body> = e.facts.into_iter().filter_map(|f| f.body).collect();
        if matches!(bodies[..], [Body::Before(_), ..]) {
            self.0.clear();
            return;
        }
        assert!(self.0.last().is_none_or(|(last, _)| *last < e.seq), "{} after {:?}", e.seq, self.0.last());
        self.0.push((e.seq, bodies));
    }
}

/// The lines of the one that the other has not, each way: what was held, and what is.
fn differ(held: &str, is: &str) -> String {
    let but = |a: &str, b: &str| a.lines().filter(|l| !b.contains(l)).collect::<Vec<_>>().join("\n");
    format!("held:\n{}\nis:\n{}", but(held, is), but(is, held))
}

async fn story(seed: u64) {
    let (_tmp, dir) = &folder();
    let addr = free();
    let mut dice = Dice(seed);
    eprintln!("SEED={seed}");
    let (mut a_hub, mut a_node) = (Some(hub(dir, &addr)), Some(node(dir, &addr)));
    let client = |token: &str| Hub::at(&format!("http://{addr}"), token).unwrap().patience(Duration::from_secs(20));
    linked(&client("t-client")).await;

    let mut watch = client("t-client").watch(mine());
    let watched = Arc::new(Mutex::new((Seen::default(), Vec::new())));
    let told = watched.clone();
    tokio::spawn(async move {
        while let Some(change) = watch.next().await {
            let (change, mut watched) = (change.unwrap(), told.lock().unwrap());
            watched.0.apply(change.clone());
            watched.1.push(change);
        }
    });
    // It is told of what lives as it begins to hear, and of all that begins after: so it hears before anything does.
    within("its beginning", async {
        while !watched.lock().unwrap().1.contains(&Change::Ready) {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await;
    let person = tokio::spawn(person(client("t-phone"), client("t-phone").watch(Filter::default())));
    let begun = std::time::Instant::now();
    let story = Story { begun, told: Told::default(), sessions: watch::Sender::new(Vec::new()) };
    let mut apps = tokio::task::JoinSet::new();
    for n in 0..3 {
        let on = On::node("test-node").dir(dir.join("work/app").to_string_lossy());
        let seed = Dice(seed ^ ((n as u64 + 1) * 0x9E37_79B9));
        apps.spawn(app(n, client("t-client"), on, story.clone(), seed));
    }
    // Everybody's sessions are followed from their start.
    let mut new = story.sessions.subscribe();
    let following = tokio::spawn(async move {
        let mut each = Vec::new();
        while new.wait_for(|all| all.len() > each.len()).await.is_ok() {
            let s = new.borrow()[each.len()].clone();
            each.push((s.clone(), Arc::new(Mutex::new(Heard::default()))));
            let (heard, mut events) = (each.last().unwrap().1.clone(), s.events().follow());
            tokio::spawn(async move {
                while let Some(e) = events.next().await {
                    heard.lock().unwrap().take(e.unwrap());
                }
            });
        }
        each
    });

    let mut did = Vec::new();
    loop {
        let pause = Duration::from_millis([20, 100, 300, 1000][dice.roll(4)]);
        match tokio::time::timeout(pause, apps.join_next()).await {
            Ok(None) => break,
            Ok(Some(done)) => {
                if let Err(e) = done {
                    panic!("SEED={seed} {e}\n{}\n{}", did.join("\n"), logs(dir));
                }
                continue;
            }
            Err(_) => {}
        }
        let calm = story.is_over();
        let what = match dice.roll(5) {
            _ if a_hub.is_none() && (calm || dice.roll(2) == 0) => {
                a_hub = Some(hub(dir, &addr));
                "the hub starts"
            }
            _ if a_node.is_none() && (calm || dice.roll(2) == 0) => {
                a_node = Some(node(dir, &addr));
                "the node starts"
            }
            0..=2 if !calm && a_hub.take().is_some() => "the hub is killed",
            3 if !calm && a_node.take().is_some() => "the node is killed",
            _ => continue,
        };
        did.push(format!("{:?}: {what}", begun.elapsed()));
    }
    // The apps may have given up while one of them was away.
    a_hub.get_or_insert_with(|| hub(dir, &addr));
    a_node.get_or_insert_with(|| node(dir, &addr));
    // It may take long to start on a busy machine, which is not what is looked at here.
    linked(&client("t-client")).await;
    person.abort();
    let log = std::fs::read_to_string(dir.join("log")).unwrap_or_default();
    let told = story.told.lock().unwrap().clone();
    drop(story);
    let wrong = |what: String| panic!("SEED={seed} {what}\n{}\n{}", did.join("\n"), logs(dir));
    for (words, is) in &told {
        let times = log.lines().filter(|l| l.contains(r#""type":"user""#) && l.contains(words)).count();
        if times > 1 || (is == ANSWERED && times == 0) || (is == NOT && times > 0) {
            wrong(format!("{words} reached claude {times} times, and its app was told: {is}"));
        }
    }

    // Who watched from the beginning has what somebody sees who looks now, and heard of it by changes alone.
    let mut whole = client("t-client").watch(Filter { life: Life::Both.into(), ..mine() }).keep();
    let same = |watched: &Seen, whole: &Seen| watched == whole && whole.away.is_none();
    let until = std::time::Instant::now() + Duration::from_secs(60);
    while !same(&watched.lock().unwrap().0, &whole.borrow_and_update()) {
        if std::time::Instant::now() > until {
            let (seen, whole) = (&watched.lock().unwrap().0, whole.borrow());
            let session = |seen: &Seen, id: &String| format!("{:#?}", seen.sessions.get(id));
            let ids = whole.sessions.keys().filter(|id| seen.sessions.get(*id) != whole.sessions.get(*id));
            let each: Vec<_> = ids.map(|id| differ(&session(seen, id), &session(&whole, id))).collect();
            let rest = |s: &Seen| format!("{:#?} {:#?} {:#?} {:?}", s.nodes, s.requests, s.drafts, s.away);
            wrong(format!("{}\n{}", each.join("\n"), differ(&rest(seen), &rest(&whole))));
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    let (whole, changes) = (whole.borrow().clone(), std::mem::take(&mut watched.lock().unwrap().1));
    for id in whole.sessions.keys() {
        let mut of = changes.iter().filter(|c| matches!(c, Change::Session(s) if s.id == *id));
        assert_eq!(of.next_back(), Some(&Change::Session(whole.sessions[id].clone())));
    }
    let mut lines = 0;
    for (s, heard) in following.await.unwrap() {
        let mut is = Heard::default();
        within("its record", s.events().all()).await.unwrap().into_iter().for_each(|e| is.take(e));
        lines += is.0.len();
        while *heard.lock().unwrap() != is && std::time::Instant::now() < until {
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        let heard = std::mem::take(&mut *heard.lock().unwrap());
        if heard != is {
            wrong(format!("{}: {}", s.id(), differ(&format!("{heard:#?}"), &format!("{is:#?}"))));
        }
    }
    let of = |what: &str| told.values().filter(|is| *is == what).count();
    let (kills, sessions) = (did.iter().filter(|d| d.contains("killed")).count(), whole.sessions.len());
    eprintln!(
        "SEED={seed}: prompts: {} answered, {} more taken, {} not, {} nobody can say; {kills} kills, {sessions} sessions, {lines} events, {} \
         changes, in {:?}",
        of(ANSWERED),
        of(TAKEN),
        of(NOT),
        of(UNSURE),
        changes.len(),
        begun.elapsed()
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn nothing_is_lost_or_done_twice_whatever_is_killed() {
    stories(4, story).await;
}
