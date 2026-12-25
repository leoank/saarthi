//! Push interrupts only when it should (phase PHS-20261117-f22kxe item 5): a held request's
//! alert waits and goes out only if nobody answered it meanwhile, and a finished turn is
//! alerted only when it ran long; a turn whose start the hub never saw is alerted.

use std::sync::{Arc, Mutex};
use std::time::Duration;

use saarthi_hub::db::Db;
use saarthi_hub::notify::Notifier;
use saarthi_proto::event::v1::{PendingKind, PendingRequest, Session};
use saarthi_proto::event::v2::{Ended, Fact, Reason, Request, RequestClosed, Turn, fact::Body};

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
        notifier.pending("n", &node_id, &q);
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
            if let Some(began) = s.turn_began_ms {
                notifier.turn("n", &s, began).await;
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

/// A turn that ends with agents at work is not the end of what was asked: the one that ends with none is, and
/// its minute is counted from the prompt.
#[tokio::test(flavor = "multi_thread")]
async fn a_finished_turn_is_told_of_when_the_agents_are_done_too() {
    use saarthi_proto::event::v2::{Agent, AgentState, Item, Role};
    let dir = tempfile::tempdir().unwrap();
    let db = Db::open(&dir.path().join("hub.db")).await.unwrap();
    let (node_id, _) = db.register_node("n", "0", 1).await.unwrap();
    let live = Session { id: "s".into(), harness: "h".into(), started_ms: 1, ..Default::default() };
    db.store_session(&node_id, &live).await.unwrap();
    let (url, got) = fake_ntfy().await;
    let notifier = Notifier::new(Some(url), db.clone(), Vec::new()).quiet(Duration::ZERO, Duration::from_secs(60));
    let t = 1_000_000;
    let turn = |id: &str, ended: bool| {
        let ended = ended.then(|| Ended { reason: Reason::Done.into(), ..Default::default() });
        Body::Turn(Turn { id: id.into(), ended })
    };
    let agent = |state: AgentState, since_ms| {
        Body::Agent(Agent { id: "a1".into(), state: state.into(), since_ms, ..Default::default() })
    };
    let prompt = Item { id: "p".into(), role: Role::User.into(), text: "go".into(), ..Default::default() };
    let mut told = Vec::new();
    for (time_ms, body) in [
        (t, Body::Item(prompt)),
        (t, turn("one", false)),
        (t + 1_000, agent(AgentState::Working, t + 1_000)),
        (t + 90_000, turn("one", true)),
        (t + 100_000, agent(AgentState::Done, t + 100_000)),
        (t + 100_000, turn("two", false)),
        (t + 105_000, turn("two", true)),
        // Nobody asked for this one, and it was short.
        (t + 900_000, turn("three", false)),
        (t + 901_000, turn("three", true)),
    ] {
        for s in db.said(&node_id, "s", time_ms, vec![Fact { body: Some(body) }]).await.unwrap() {
            if let Some(began) = s.turn_began_ms {
                notifier.turn("n", &s, began).await;
                tokio::time::sleep(Duration::from_millis(300)).await;
                told.push(got.lock().unwrap().len());
            }
        }
    }
    assert_eq!(told, [0, 1, 1]);
}
