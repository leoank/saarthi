//! Push interrupts only when it should (phase PHS-20261117-f22kxe item 5): a held request's
//! alert waits and goes out only if nobody answered it meanwhile, and a finished turn is
//! alerted only when it ran long; a turn whose start the hub never saw is alerted.

use std::sync::{Arc, Mutex};
use std::time::Duration;

use saarthi_hub::db::Db;
use saarthi_hub::notify::Notifier;
use saarthi_hub::record::Arrival;
use saarthi_proto::event::v1::{PendingKind, PendingRequest, Session};
use saarthi_proto::event::v2::{
    Agent, AgentState, AtWork, Ended, Event, Fact, From, Item, Message, Reason, Request, RequestClosed, Role, State,
    Turn, fact::Body,
};

type Got = Arc<Mutex<Vec<String>>>;

/// An ntfy stand-in keeping each alert's title.
async fn fake_ntfy() -> (String, Got) {
    let got: Got = Arc::default();
    let keep = got.clone();
    let app = axum::Router::new().route(
        "/saarthi",
        axum::routing::post(move |headers: axum::http::HeaderMap| {
            let keep = keep.clone();
            async move { keep.lock().unwrap().push(headers["title"].to_str().unwrap().to_string()) }
        }),
    );
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}/saarthi", listener.local_addr().unwrap());
    tokio::spawn(async move { axum::serve(listener, app).await });
    (url, got)
}

fn question(id: &str) -> PendingRequest {
    PendingRequest {
        id: id.into(),
        session_id: "s1".into(),
        kind: PendingKind::Question.into(),
        tool_name: "AskUserQuestion".into(),
        tool_input_json: r#"{"questions":[{"question":"Which?"}]}"#.into(),
        ..Default::default()
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn only_unanswered_requests_and_long_turns_are_alerted() {
    let dir = tempfile::tempdir().unwrap();
    let db = Db::open(&dir.path().join("hub.db")).await.unwrap();
    let (node_id, _) = db.register_node("n", "0", 1).await.unwrap();
    let (url, got) = fake_ntfy().await;
    let notifier = Arc::new(
        Notifier::new(Some(url), db.clone(), Vec::new()).quiet(Duration::from_millis(300), Duration::from_secs(60)),
    );

    // A question answered within the hold is not alerted; one left open is.
    for id in ["answered", "open"] {
        let q = question(id);
        let request = Request { id: id.into(), tool: q.tool_name.clone(), ..Default::default() };
        db.said(&node_id, "s1", 1, vec![Fact { body: Some(Body::Request(request)) }]).await.unwrap();
        notifier.pending("n", &node_id, "claude-code", &q, "Claude");
    }
    let closed = RequestClosed { id: "answered".into(), ..Default::default() };
    db.said(&node_id, "s1", 2, vec![Fact { body: Some(Body::Closed(closed)) }]).await.unwrap();

    // A ten-second turn is not alerted, a two-minute one is, and so is one with no prompt seen.
    let t = 1_000_000;
    let done = || Some(Ended { reason: Reason::Done.into(), ..Default::default() });
    for (session, time_ms, ended) in [
        ("quick", t, None),
        ("quick", t + 10_000, done()),
        ("long", t, None),
        ("long", t + 120_000, done()),
        ("unknown", t, done()),
    ] {
        let turn = Fact { body: Some(Body::Turn(Turn { id: "t".into(), ended })) };
        for s in db.said(&node_id, session, time_ms, vec![turn]).await.unwrap() {
            if s.turn_began_ms.is_some() {
                notifier.finished(session, t + 120_000).await.unwrap();
            }
        }
    }

    // The three that should come, then as long again as an alert is held for one that should not.
    let sent = tokio::time::timeout(Duration::from_secs(10), async {
        while got.lock().unwrap().len() < 3 {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    });
    let _ = sent.await;
    tokio::time::sleep(Duration::from_millis(300)).await;
    let mut titles = got.lock().unwrap().clone();
    titles.sort();
    assert_eq!(titles.len(), 3, "{titles:?}");
    assert_eq!(titles.iter().filter(|t| *t == "n: turn finished").count(), 2, "{titles:?}");
    assert!(titles.contains(&"n: Claude asks".to_string()), "{titles:?}");
}

/// What a hub is told of a session, a fact at a time or all at once, and what it tells a person of it.
struct Told {
    _dir: tempfile::TempDir,
    db: Db,
    node_id: String,
    url: String,
    got: Arc<Mutex<Vec<String>>>,
    notifier: Notifier,
}

const MINUTE: i64 = 60_000;

fn notifier(url: &str, db: &Db) -> Notifier {
    Notifier::new(Some(url.into()), db.clone(), Vec::new()).quiet(Duration::ZERO, Duration::from_secs(60))
}

impl Told {
    async fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let db = Db::open(&dir.path().join("hub.db")).await.unwrap();
        let (node_id, _) = db.register_node("n", "0", 1).await.unwrap();
        let (url, got) = fake_ntfy().await;
        let told = Self { notifier: notifier(&url, &db), _dir: dir, db, node_id, url, got };
        told.session(None).await;
        told.db.hears(&told.node_id, Some(saarthi_node::outbox::now_ms()));
        told
    }

    async fn session(&self, ended_ms: Option<i64>) {
        let s = Session { id: "s".into(), harness: "h".into(), started_ms: 1, ended_ms, ..Default::default() };
        self.db.store_session(&self.node_id, &s).await.unwrap();
    }

    /// Takes facts, each said so many ms after `t`, and weighs as the hub does at `now_ms`, then.
    async fn hear(&self, t: i64, at_once: bool, said: Vec<(i64, Body)>) {
        let last = said.last().map_or(t, |(at, _)| t + at);
        let arrival = |(at, body): (i64, Body)| {
            let facts = vec![Fact { body: Some(body) }];
            Arrival {
                event: Event { session: "s".into(), time_ms: t + at, facts, ..Default::default() },
                ..Default::default()
            }
        };
        let all: Vec<Arrival> = said.into_iter().map(arrival).collect();
        for some in all.chunks(if at_once { all.len() } else { 1 }) {
            let now_ms = if at_once { last } else { some[0].event.time_ms };
            for s in self.db.ingest(&self.node_id, some.to_vec()).await.unwrap() {
                if s.turn_began_ms.is_some() {
                    self.notifier.finished("s", now_ms).await.unwrap();
                }
            }
        }
    }

    /// The titles sent so far.
    async fn titles(&self) -> Vec<String> {
        tokio::time::sleep(Duration::from_millis(250)).await;
        self.got.lock().unwrap().iter().map(|t| t.trim_start_matches("n: ").to_string()).collect()
    }
}

fn turn(id: &str, ended: Option<Reason>) -> Body {
    let ended = ended.map(|r| Ended { reason: r.into(), error: "You've hit your limit".into(), ..Default::default() });
    Body::Turn(Turn { id: id.into(), ended })
}

fn says(id: &str, from: Option<From>, parent: &str) -> Body {
    let message = from.map(|from| Message { from: from.into(), agent: "a1".into(), report: from == From::Agent });
    let role = if message.is_some() { Role::Message } else { Role::User };
    Body::Item(Item {
        id: id.into(),
        role: role.into(),
        text: "go".into(),
        message,
        parent: parent.into(),
        ..Default::default()
    })
}

fn agent(state: AgentState, since_ms: i64) -> Body {
    Body::Agent(Agent { id: "a1".into(), state: state.into(), since_ms, ..Default::default() })
}

fn listed(ids: &[&str]) -> Body {
    Body::AtWork(AtWork { agents: ids.iter().map(|id| id.to_string()).collect() })
}

/// A prompt whose turn of a minute and a half starts an agent and leaves it at work.
fn begins(t: i64) -> Vec<(i64, Body)> {
    vec![
        (0, says("p", None, "")),
        (1, turn("one", None)),
        (1_000, agent(AgentState::Working, t + 1_000)),
        (2_000, says("i", Some(From::Parent), "a1")),
        (90_000, listed(&["a1"])),
        (90_100, turn("one", Some(Reason::Done))),
    ]
}

/// One prompt is told of once, when nothing works on it any more, however its story comes.
#[tokio::test(flavor = "multi_thread")]
async fn one_prompt_is_told_of_once_whatever_becomes_of_its_agents() {
    let done = Some(Reason::Done);
    let t = saarthi_node::outbox::now_ms();
    let reports = |state| {
        vec![
            (200_000, turn("two", None)),
            (200_001, agent(state, t + 200_001)),
            (200_001, says("r", Some(From::Agent), "")),
        ]
    };
    type Said = Vec<(i64, Body)>;
    let story = |more: Said| [begins(t), more].concat();
    let rows: Vec<(&str, Said, &[&str])> = vec![
        ("nothing more is heard", story(vec![]), &[]),
        (
            "the agent reports and the turn of that ends",
            story([reports(AgentState::Done), vec![(205_000, turn("two", done))]].concat()),
            &["turn finished"],
        ),
        (
            "and another turn comes of itself, a short one",
            story(
                [
                    reports(AgentState::Done),
                    vec![(205_000, turn("two", done)), (900_000, turn("3", None)), (901_000, turn("3", done))],
                ]
                .concat(),
            ),
            &["turn finished"],
        ),
        (
            "a limit ends the agent, and the turn after it",
            story([reports(AgentState::Failed), vec![(201_000, turn("two", Some(Reason::Error)))]].concat()),
            &["turn failed"],
        ),
        (
            "a person stops the turn after it",
            story([reports(AgentState::Done), vec![(201_000, turn("two", Some(Reason::Interrupted)))]].concat()),
            &[],
        ),
        (
            // Its notification comes when the end was told of.
            "the agent is done while the last reply is written",
            {
                let mut all = begins(t);
                all[4].1 = listed(&[]);
                all.extend([
                    (90_200, turn("two", None)),
                    (90_201, agent(AgentState::Done, t + 90_201)),
                    (90_201, says("r", Some(From::Agent), "")),
                    (95_000, turn("two", done)),
                ]);
                all
            },
            &["turn finished"],
        ),
        (
            // Nobody expects it, however soon it comes; and it is the same limit until something works again.
            "a limit fails turn after turn, and again after one that worked",
            vec![
                (0, says("p", None, "")),
                (1, turn("one", None)),
                (2_000, turn("one", Some(Reason::Error))),
                (60_000, turn("two", None)),
                (61_000, turn("two", Some(Reason::Error))),
                (62_000, turn("3", None)),
                (63_000, turn("3", Some(Reason::Interrupted))),
                (70_000, turn("4", None)),
                (71_000, turn("4", Some(Reason::Error))),
                (80_000, turn("5", None)),
                (81_000, turn("5", done)),
                (90_000, turn("6", None)),
                (91_000, turn("6", Some(Reason::Error))),
            ],
            &["turn failed", "turn failed"],
        ),
        (
            "a shell's end begins a long turn, which is of itself",
            vec![
                (0, says("p", None, "")),
                (1, turn("one", None)),
                (70_000, turn("one", done)),
                (900_000, turn("two", None)),
                (1_000_000, turn("two", done)),
            ],
            &["turn finished", "turn finished"],
        ),
        (
            "another session asks for something, and it takes long",
            vec![
                (0, says("p", None, "")),
                (1, turn("one", None)),
                (70_000, turn("one", done)),
                (900_000, turn("two", None)),
                (900_001, says("m", Some(From::Session), "")),
                (1_000_000, turn("two", done)),
            ],
            &["turn finished", "turn finished"],
        ),
    ];
    // Told of after 70 s; a shell's end begins the next, which starts an agent.
    let shell = |more: Said| {
        let first = vec![
            (0, says("p", None, "")),
            (1, turn("one", None)),
            (70_000, turn("one", done)),
            (900_000, turn("two", None)),
            (910_000, agent(AgentState::Working, t + 910_000)),
            (911_000, says("i", Some(From::Parent), "a1")),
        ];
        [first, more].concat()
    };
    let joins = |id: &str, from| {
        let Body::Item(i) = says(id, from, "") else { unreachable!() };
        Body::Item(Item { joined: true, ..i })
    };
    let rows = [
        rows,
        vec![
            (
                "an agent is done within a turn that a shell's end began",
                shell(vec![(960_000, agent(AgentState::Done, t + 960_000)), (1_200_000, turn("two", done))]),
                &["turn finished", "turn finished"],
            ),
            (
                "and a person's words join it",
                shell(vec![
                    (960_000, agent(AgentState::Done, t + 960_000)),
                    (970_000, joins("j", None)),
                    (1_600_000, turn("two", done)),
                ]),
                &["turn finished", "turn finished"],
            ),
            (
                "the agent of such a turn reports after it",
                shell(vec![
                    (930_000, listed(&["a1"])),
                    (930_100, turn("two", done)),
                    (1_200_000, turn("3", None)),
                    (1_200_001, agent(AgentState::Done, t + 1_200_001)),
                    (1_200_001, says("r", Some(From::Agent), "")),
                    (1_210_000, turn("3", done)),
                ]),
                &["turn finished", "turn finished"],
            ),
            (
                "another session says something shortly before the agents are done",
                story(vec![
                    (900_000, says("j", Some(From::Parent), "a1")),
                    (1_760_000, turn("two", None)),
                    (1_760_001, says("m", Some(From::Session), "")),
                    (1_763_000, listed(&["a1"])),
                    (1_763_100, turn("two", done)),
                    (1_790_000, turn("3", None)),
                    (1_790_001, agent(AgentState::Done, t + 1_790_001)),
                    (1_790_001, says("r", Some(From::Agent), "")),
                    (1_800_000, turn("3", done)),
                ]),
                &["turn finished"],
            ),
            (
                "a prompt joins the turn of a report, when all before was told of",
                vec![
                    (0, says("p", None, "")),
                    (1, turn("one", None)),
                    (1_000, agent(AgentState::Working, t + 1_000)),
                    (2_000, says("i", Some(From::Parent), "a1")),
                    (90_000, listed(&[])),
                    (90_100, turn("one", done)),
                    (90_200, turn("two", None)),
                    (90_201, agent(AgentState::Done, t + 90_201)),
                    (90_201, says("r", Some(From::Agent), "")),
                    (100_000, joins("j", None)),
                    (400_000, turn("two", done)),
                ],
                &["turn finished", "turn finished"],
            ),
            (
                "a shell line of the person's is nothing asked",
                vec![
                    (0, says("p", None, "")),
                    (1, turn("one", None)),
                    (70_000, turn("one", done)),
                    (300_000, says("! ls", None, "")),
                    (1_200_000, turn("two", None)),
                    (1_203_000, turn("two", done)),
                ],
                &["turn finished"],
            ),
        ],
    ]
    .concat();
    for (what, said, wanted) in rows {
        let told = Told::new().await;
        told.hear(t, false, said.clone()).await;
        assert_eq!(told.titles().await, wanted, "{what}");
        // All of it after an outage: the last word counts, and no more than one is said.
        let told = Told::new().await;
        told.hear(t, true, said).await;
        assert_eq!(told.titles().await, wanted[wanted.len().saturating_sub(1)..], "{what}, at once");
    }
}

/// What nothing but time changes: an agent whose end begins no turn, one whose end was lost, a session that was
/// killed and is there again; and a hub that starts anew knows of what it told and what it waits for.
#[tokio::test(flavor = "multi_thread")]
async fn a_push_that_waits_goes_out_in_time_or_not_at_all() {
    use saarthi_harness::fact::SILENT_MS;
    let t = saarthi_node::outbox::now_ms();
    let after = |told: &Told, ms: i64| {
        let n = notifier(&told.url, &told.db);
        // As a hub that was started since.
        async move {
            n.look(t + ms).await.unwrap();
        }
    };
    // Its end begins no turn: the session is given a moment, and no two hours.
    let told = Told::new().await;
    told.hear(t, false, begins(t)).await;
    told.hear(t, false, vec![(200_000, agent(AgentState::Stopped, t + 200_000))]).await;
    told.notifier.look(t + 205_000).await.unwrap();
    assert_eq!(told.titles().await, [""; 0]);
    told.notifier.look(t + 211_000).await.unwrap();
    assert_eq!(told.titles().await, ["turn finished"]);
    told.notifier.look(t + 300_000).await.unwrap();
    after(&told, 400_000).await;
    assert_eq!(told.titles().await.len(), 1, "once");

    // The hub stopped in that moment, and starts again.
    let told = Told::new().await;
    told.hear(t, false, begins(t)).await;
    told.hear(t, false, vec![(200_000, agent(AgentState::Stopped, t + 200_000))]).await;
    after(&told, 211_000).await;
    assert_eq!(told.titles().await, ["turn finished"]);

    // The hub, or the node, was away: what it did not hear is no silence.
    let told = Told::new().await;
    told.hear(t, false, begins(t)).await;
    told.db.hears(&told.node_id, None);
    after(&told, 25 * MINUTE).await;
    told.db.hears(&told.node_id, Some(t + 25 * MINUTE));
    after(&told, 25 * MINUTE + SILENT_MS - 1).await;
    assert_eq!(told.titles().await, [""; 0]);
    after(&told, 25 * MINUTE + SILENT_MS + 11_000).await;
    assert_eq!(told.titles().await, ["turn finished"]);

    // Three things were over meanwhile, and are heard of one after the other: one word is enough, and in time.
    let told = Told::new().await;
    told.db.hears(&told.node_id, Some(t + 25 * MINUTE));
    for n in 0..3 {
        let (id, from) = (format!("t{n}"), n * 5 * MINUTE);
        let all = [(from, says(&format!("p{n}"), None, "")), (from + 1, turn(&id, None))];
        let ends = (from + 3 * MINUTE, turn(&id, Some(Reason::Done)));
        for (at, body) in all.into_iter().chain([ends]) {
            told.db.said(&told.node_id, "s", t + at, vec![Fact { body: Some(body) }]).await.unwrap();
            told.notifier.finished("s", t + 25 * MINUTE).await.unwrap();
        }
    }
    assert_eq!(told.titles().await, [""; 0]);
    after(&told, 25 * MINUTE + 11_000).await;
    assert_eq!(told.titles().await, ["turn finished"]);

    // Its end was lost.
    let told = Told::new().await;
    told.hear(t, false, begins(t)).await;
    after(&told, 90_000 + SILENT_MS - 1).await;
    assert_eq!(told.titles().await, [""; 0], "it may work still");
    after(&told, 90_000 + SILENT_MS + 11_000).await;
    assert_eq!(told.titles().await, ["turn finished"]);

    // Killed, which is told of by itself, and gone on with, idle.
    let told = Told::new().await;
    told.hear(t, false, begins(t)).await;
    let over = State { ended_ms: Some(t + 100_000), ..Default::default() };
    told.hear(t, false, vec![(100_000, Body::State(over))]).await;
    told.session(Some(t + 100_000)).await;
    told.session(None).await;
    told.notifier.look(t + 100 * MINUTE).await.unwrap();
    assert_eq!(told.titles().await, [""; 0]);
}
