//! A turn's result without following the session (phase PHS-20261126-f3e51h item 13), end to end on loopback with hooks
//! posted as Claude Code posts them: a wait has the first turn's end after where its holder is, with Claude's last reply
//! from the Stop hook, an interrupt the daemon records, or the session's end; for a session just taken up it is the turn
//! after the latest prompt.

mod common;

use std::time::Duration;

use common::{Fleet, HubProc, app, linked, post_hook, start_node, until};
use saarthi_client::Session;
use saarthi_client::facts::{self, Ended, State, Turn, fact::Body as Said};
use saarthi_harness::fact::{Body, Mark, Reason};
use saarthi_harness::wire;
use saarthi_node::transcript::Read;
use saarthi_proto::event::v1;
use serde_json::json;
use tokio::task::JoinHandle;

fn hook(kind: &str, extra: serde_json::Value) -> String {
    let mut v = json!({"hook_event_name": kind, "session_id": "s1", "cwd": "/w"});
    v.as_object_mut().unwrap().extend(extra.as_object().unwrap().clone());
    v.to_string()
}

/// Waits for the next turn from where `s` is, and gives it back as it is then.
fn wait(s: &Session) -> JoinHandle<(Session, saarthi_client::Turn)> {
    let mut s = s.clone();
    tokio::spawn(async move {
        let turn = tokio::time::timeout(Duration::from_secs(20), s.wait()).await.expect("no end came").unwrap();
        (s, turn)
    })
}

#[tokio::test(flavor = "multi_thread")]
async fn a_turn_s_end_and_reply_are_awaited_without_the_stream() {
    let dir = tempfile::tempdir().unwrap();
    let (hub, addr) = HubProc::start(&dir.path().join("hub.db"), "127.0.0.1:0");
    let node = start_node(&addr, "t-node", dir.path(), Duration::from_millis(300)).await;
    let client = app(&addr);
    linked(&client).await;
    post_hook(node.hooks, hook("UserPromptSubmit", json!({"prompt": "one"}))).await;
    let s = client.session("s1");
    until(&s, |_| true).await;

    // Asked while the turn runs, answered when it stops, with the reply whole.
    let first = wait(&s);
    tokio::time::sleep(Duration::from_millis(200)).await;
    assert!(!first.is_finished());
    let reply = "Done.\n\nThe tests pass.";
    post_hook(node.hooks, hook("Stop", json!({"last_assistant_message": reply}))).await;
    let (after_one, first) = first.await.unwrap();
    assert_eq!((first.end, first.reply.as_str()), (facts::Reason::Done, reply));

    // Asked again of where it was, the turn's end is there at once.
    assert_eq!(wait(&s).await.unwrap().1, first);

    // The next turn: not over when somebody waits no longer, who waits on from the same place; then interrupted.
    post_hook(node.hooks, hook("UserPromptSubmit", json!({"prompt": "two"}))).await;
    let mut held = after_one.clone();
    assert!(tokio::time::timeout(Duration::from_millis(500), held.wait()).await.is_err());
    let second = wait(&held);
    tokio::time::sleep(Duration::from_millis(200)).await;
    let cut = Mark::End { reason: Reason::Interrupted, reply: None, duration_ms: None };
    node.sessions.tell("s1", vec![Body::Mark(cut)], Read::After).await;
    let (after_two, second) = second.await.unwrap();
    assert_eq!((second.end, second.reply.as_str()), (facts::Reason::Interrupted, ""));

    // One the API refused, which no Stop tells.
    let refused = wait(&after_two);
    post_hook(node.hooks, hook("UserPromptSubmit", json!({"prompt": "three", "prompt_id": "p3"}))).await;
    post_hook(node.hooks, hook("StopFailure", json!({}))).await;
    let (after_three, refused) = refused.await.unwrap();
    assert_eq!(refused.end, facts::Reason::Error);

    // The session's end ends the wait for a turn.
    let last = wait(&after_three);
    tokio::time::sleep(Duration::from_millis(200)).await;
    post_hook(node.hooks, hook("SessionEnd", json!({"reason": "other"}))).await;
    assert_eq!(last.await.unwrap().1.end, facts::Reason::Ended);
    // From where it was after the first, the second is there still.
    assert_eq!(wait(&after_one).await.unwrap().1, second);
    hub.stop();
}

/// Whoever waited for a turn finds the whole of it: its Stop hook comes before its last lines are read,
/// and the session is said to have ended ahead of them too.
#[tokio::test(flavor = "multi_thread")]
async fn a_turn_s_end_is_not_answered_before_its_reply_is_stored() {
    use std::io::Write;
    const TURNS: usize = 12;
    let dir = tempfile::tempdir().unwrap();
    let db_path = dir.path().join("hub.db");
    let (hub, addr) = HubProc::start(&db_path, "127.0.0.1:0");
    let node = start_node(&addr, "t-node", dir.path(), Duration::from_millis(300)).await;
    let s = app(&addr).session("s1");
    let db = saarthi_hub::db::Db::open(&db_path).await.unwrap();
    let transcript = dir.path().join("s1.jsonl");
    let hook = |kind: &str, extra: serde_json::Value| {
        let mut v: serde_json::Value = serde_json::from_str(&hook(kind, extra)).unwrap();
        v["transcript_path"] = transcript.to_string_lossy().into();
        v.to_string()
    };
    post_hook(node.hooks, hook("SessionStart", json!({}))).await;
    until(&s, |_| true).await;
    let mut file = std::fs::OpenOptions::new().create(true).append(true).open(&transcript).unwrap();
    let mut after_seq = 0;
    // Before the first of them, as whoever takes it up later waits for its latest prompt's.
    let mut from = s.clone();
    for turn in 0..TURNS {
        let id = format!("p{turn}");
        post_hook(node.hooks, hook("UserPromptSubmit", json!({"prompt_id": id}))).await;
        writeln!(
            file,
            "{}",
            json!({"type": "user", "uuid": format!("u{turn}"), "promptId": id, "message": {"content": "go"}})
        )
        .unwrap();
        let waits = wait(&from);
        let say = |file: &mut std::fs::File| {
            let reply = json!({"type": "assistant", "uuid": format!("a{turn}"), "message": {"id": format!("m{turn}"),
                "stop_reason": "end_turn", "content": [{"type": "text", "text": format!("reply {turn}")}]}});
            writeln!(file, "{reply}").unwrap();
        };
        let last = turn + 1 == TURNS;
        if last {
            // Its process ends with the lines just written.
            say(&mut file);
            post_hook(node.hooks, hook("SessionEnd", json!({}))).await;
        } else {
            post_hook(node.hooks, hook("Stop", json!({"last_assistant_message": format!("reply {turn}")}))).await;
            tokio::time::sleep(Duration::from_millis(turn as u64 * 15)).await;
            say(&mut file);
            tokio::time::sleep(Duration::from_millis(turn as u64 * 5)).await;
            writeln!(
                file,
                "{}",
                json!({"type": "system", "subtype": "turn_duration", "uuid": format!("d{turn}"), "durationMs": 7})
            )
            .unwrap();
        }
        let end;
        (from, end) = waits.await.unwrap();
        // At once: nothing of the turn is still to come.
        let events = db.session_events("s1", after_seq, 1000).await.unwrap();
        assert_eq!((end.end, end.reply), (facts::Reason::Done, format!("reply {turn}")));
        let of = |id: &str| events.iter().find(|(e, _)| e.from_record == id).map(|(e, _)| e.seq);
        let ended = events.iter().find(|(e, _)| {
            e.facts.iter().any(|f| matches!(&f.body, Some(Said::Turn(t)) if t.id == end.id && t.ended.is_some()))
        });
        let ended = ended.expect("its end is stored").0.seq;
        assert!(of(&format!("a{turn}")).is_some_and(|seq| seq < ended), "turn {turn}: {ended} of {events:?}");
        after_seq = ended;
    }
    hub.stop();
}

/// A session's state goes ahead of its events, so its end can come before anything of its last turn: who
/// waits is told of the turn all the same, and of an end with no turn as soon as nothing more is to come.
#[tokio::test(flavor = "multi_thread")]
async fn a_session_s_end_ahead_of_its_whole_last_turn_does_not_answer_for_it() {
    let dir = tempfile::tempdir().unwrap();
    let (hub, addr) = HubProc::start(&dir.path().join("hub.db"), "127.0.0.1:0");
    let node = start_node(&addr, "t-node", dir.path(), Duration::from_millis(300)).await;
    let mut s = app(&addr).session("s1");
    let ended = async |ended_ms: i64| {
        let (harness_session, harness, cwd) = ("s1".into(), "claude-code".into(), "/w".into());
        let over = v1::Session { harness_session, harness, cwd, ended_ms: Some(ended_ms), ..Default::default() };
        node.outbox.session(over).await;
        until(&app(&addr).session("s1"), |s| s.ended_ms == ended_ms).await;
    };
    let turn = |ended| wire::fact(Said::Turn(Turn { id: "p".into(), ended }));
    let over = |ms| wire::fact(Said::State(State { ended_ms: Some(ms), ..Default::default() }));

    let first = saarthi_node::outbox::now_ms();
    ended(first).await;
    let waits = wait(&s);
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert!(!waits.is_finished(), "answered with its turn still on its way");
    node.outbox.said("s1", vec![turn(None)]).await;
    let done = Ended { reason: facts::Reason::Done.into(), reply: "all of it".into(), ..Default::default() };
    node.outbox.said("s1", vec![turn(Some(done))]).await;
    node.outbox.said("s1", vec![over(first)]).await;
    let end;
    (s, end) = waits.await.unwrap();
    assert_eq!((end.end, end.reply.as_str()), (facts::Reason::Done, "all of it"));

    // It went on, and ended with no turn: the word for the end before is not for this one.
    let second = saarthi_node::outbox::now_ms();
    ended(second).await;
    let waits = wait(&s);
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert!(!waits.is_finished());
    let said = std::time::Instant::now();
    node.outbox.said("s1", vec![over(second)]).await;
    assert_eq!(waits.await.unwrap().1.end, facts::Reason::Ended);
    assert!(said.elapsed() < Duration::from_secs(3), "waited {:?} though nothing more was to come", said.elapsed());
    hub.stop();
}

/// No hook tells of an interrupt, so the wait for a spawned session's turn went on to its timeout.
#[tokio::test(flavor = "multi_thread")]
async fn a_client_s_interrupt_of_a_spawned_session_ends_the_wait() {
    let fleet = Fleet::start().await;
    let s = fleet.starts("long work").await.unwrap();
    let waits = wait(&s);
    until(&s, |s| s.can().any(|a| a == saarthi_client::v2::Act::Interrupt)).await;
    s.interrupt().await.unwrap();
    assert_eq!(waits.await.unwrap().1.end, facts::Reason::Interrupted);
    fleet.stop().await;
}
