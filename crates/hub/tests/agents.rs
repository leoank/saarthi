//! The agents within a session (ADR-0104), end to end on loopback: a client that follows the session hears of
//! each and is sent none of its items, one that follows the agent is sent those, a turn that ends says how many
//! still work, and the session lists them.

mod common;

use std::time::Duration;

use common::{HubProc, app, post_hook, say_line, start_node, until};
use saarthi_client::Follow;
use saarthi_client::control::update;
use saarthi_client::facts::{AgentState, Event, Reason, fact::Body};
use serde_json::{Value, json};

const ONE: &str = "a0000000000000001";

/// The next event that says something to a person, as its items' texts and its agents' states.
async fn next(s: &mut Follow<Event>) -> (Vec<String>, Vec<AgentState>) {
    loop {
        let e = tokio::time::timeout(Duration::from_secs(10), s.next()).await.unwrap().unwrap().unwrap();
        let (mut items, mut agents) = (Vec::new(), Vec::new());
        for f in e.facts {
            match f.body {
                Some(Body::Item(i)) => items.push(i.tool.map_or(i.text, |t| t.name)),
                Some(Body::Agent(a)) => agents.push(a.state()),
                _ => {}
            }
        }
        if !items.is_empty() || !agents.is_empty() {
            return (items, agents);
        }
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_session_s_stream_tells_of_its_agents_and_an_agent_s_is_its_own() {
    let dir = tempfile::tempdir().unwrap();
    let (hub, addr) = HubProc::start(&dir.path().join("hub.db"), "127.0.0.1:0");
    let node = start_node(&addr, "t-node", dir.path(), Duration::from_millis(300)).await;
    let mut s = app(&addr).session("s1");
    let hook = |name: &str| json!({"hook_event_name": name, "session_id": "s1", "cwd": "/w"});
    post_hook(node.hooks, hook("UserPromptSubmit").to_string()).await;
    let say = async |id: &str, side: bool, mut line: Value| {
        // Now, as one that was last heard of long ago is not waited for.
        (line["uuid"], line["timestamp"]) = (id.into(), jiff::Timestamp::now().to_string().into());
        if side {
            (line["isSidechain"], line["agentId"]) = (true.into(), ONE.into());
        }
        say_line(&node.outbox, "s1", line.to_string()).await;
    };
    let call = |name: &str, id: &str| {
        json!({"type": "assistant", "message": {"content": [{"type": "tool_use", "id": id, "name": name,
            "input": {"description": "Find it", "command": "ls"}}]}})
    };
    say("l1", false, json!({"type": "user", "message": {"content": "go"}})).await;
    until(&s, |_| true).await;
    let mut talk = s.events().follow();
    assert_eq!(next(&mut talk).await, (vec!["go".into()], vec![]));

    // What is stored together is told of with the last of it, so each is waited for.
    say("l2", false, call("Agent", "t1")).await;
    assert_eq!(next(&mut talk).await, (vec!["Agent".into()], vec![]));
    // Its result names the agent, whether or not it is known that the call started one.
    let result = json!({"type": "user", "toolUseResult": {"resumedAgentId": ONE},
        "message": {"content": [{"type": "tool_result", "tool_use_id": "t1", "content": "launched"}]}});
    say("l3", false, result).await;
    // A fork has these lines too: the agent is this session's once something of its own is heard.
    assert_eq!(next(&mut talk).await, (vec!["".into()], vec![]));
    say("a1", true, call("Bash", "t2")).await;
    assert_eq!(next(&mut talk).await, (vec![], vec![AgentState::Working]), "its step is not in the talk");

    let mut own = s.events().agent(ONE).follow();
    assert_eq!(next(&mut own).await, (vec!["Bash".into()], vec![]));
    assert_eq!(next(&mut own).await, (vec![], vec![AgentState::Working]));

    let mut stop = hook("Stop");
    stop["last_assistant_message"] = "It looks for it.".into();
    stop["background_tasks"] = json!([{"id": ONE, "type": "subagent", "status": "running"}]);
    post_hook(node.hooks, stop.to_string()).await;
    let turn = tokio::time::timeout(Duration::from_secs(10), s.wait()).await.unwrap().unwrap();
    assert_eq!((turn.end, turn.agents), (Reason::Done, 1));
    let at_work = s.get().await.unwrap().agents;
    assert_eq!(at_work.iter().map(|a| a.id.as_str()).collect::<Vec<_>>(), [ONE]);
    assert_eq!(at_work[0].last.as_ref().unwrap().input, "ls");

    // A later page of the talk has nothing of the agent's.
    let note = format!(
        "<task-notification><task-id>{ONE}</task-id><status>completed</status><result>There.</result></task-notification>"
    );
    let mut done = json!({"type": "user", "message": {"content": note}});
    done["origin"] = json!({"kind": "task-notification"});
    say("l4", false, done).await;
    assert_eq!(next(&mut talk).await, (vec!["There.".into()], vec![AgentState::Done]));
    assert!(s.get().await.unwrap().agents.is_empty());
    hub.stop();
}

/// An agent whose request is refused ends alone: its hook has the session's id, and the session works on.
#[tokio::test(flavor = "multi_thread")]
async fn a_refused_agent_ends_no_turn_but_its_own_work() {
    let dir = tempfile::tempdir().unwrap();
    let (hub, addr) = HubProc::start(&dir.path().join("hub.db"), "127.0.0.1:0");
    let node = start_node(&addr, "t-node", dir.path(), Duration::from_millis(300)).await;
    let mut s = app(&addr).session("s1");
    let hook =
        |name: &str| json!({"hook_event_name": name, "session_id": "s1", "cwd": "/w", "permission_mode": "default"});
    post_hook(node.hooks, hook("UserPromptSubmit").to_string()).await;
    let say = async |id: &str, side: bool, mut line: Value| {
        (line["uuid"], line["timestamp"]) = (id.into(), jiff::Timestamp::now().to_string().into());
        if side {
            (line["isSidechain"], line["agentId"]) = (true.into(), ONE.into());
        }
        say_line(&node.outbox, "s1", line.to_string()).await;
    };
    say("l1", false, json!({"type": "user", "message": {"content": "go"}})).await;
    let step = json!({"type": "assistant", "message": {"content": [{"type": "text", "text": "I look."}]}});
    say("a1", true, step).await;
    until(&s, |s| s.agents.len() == 1).await;

    say(
        "a2",
        true,
        json!({"type": "assistant", "isApiErrorMessage": true, "error": "server_error",
            "message": {"content": [{"type": "text", "text": "API Error: 529"}]}}),
    )
    .await;
    let mut refused = hook("StopFailure");
    (refused["agent_id"], refused["cwd"], refused["permission_mode"]) = (ONE.into(), "/w/tree".into(), "plan".into());
    post_hook(node.hooks, refused.to_string()).await;
    until(&s, |s| s.agents.is_empty()).await;
    // Long enough for a turn that was told to be over soon.
    tokio::time::sleep(Duration::from_secs(2)).await;
    let now = s.get().await.unwrap();
    assert_eq!(now.last_turn, None, "the session's turn goes on");
    assert_eq!((now.cwd.as_str(), now.mode.as_str()), ("/w", "default"));

    let mut stop = hook("Stop");
    stop["last_assistant_message"] = "Done without it.".into();
    post_hook(node.hooks, stop.to_string()).await;
    let turn = tokio::time::timeout(Duration::from_secs(10), s.wait()).await.unwrap().unwrap();
    assert_eq!((turn.end, turn.reply.as_str()), (Reason::Done, "Done without it."));
    let mut own = s.events().agent(ONE).follow();
    let mut last = Vec::new();
    while last != [AgentState::Failed] {
        last = next(&mut own).await.1;
    }
    hub.stop();
}

/// An agent that is not heard of any more is told of when it comes to that, though nothing happens then, and
/// again as heard of with its next word.
#[tokio::test(flavor = "multi_thread")]
async fn that_an_agent_is_silent_is_said_as_time_passes_and_taken_back_when_it_speaks() {
    use saarthi_harness::fact::SILENT_MS;
    use saarthi_hub::live::News;
    use saarthi_hub::node_service::{Hub, tell_of_silence};
    use saarthi_proto::event::v1::Session;
    use saarthi_proto::event::v2::{Fact, Item, Role};
    let dir = tempfile::tempdir().unwrap();
    let hub = Hub::build(common::config(&dir.path().join("hub.db"))).await.unwrap();
    let (node, _) = hub.db.register_node("n", "0", 1).await.unwrap();
    let live = Session { id: "s".into(), harness: "h".into(), started_ms: 1, ..Default::default() };
    hub.db.store_session(&node, &live).await.unwrap();
    let now = saarthi_node::outbox::now_ms();
    let speaks = async |id: &str, at_ms: i64| {
        let role = Role::Assistant.into();
        let i = Item { id: id.into(), role, text: "x".into(), parent: ONE.into(), ..Default::default() };
        hub.db.said(&node, "s", at_ms, vec![Fact { body: Some(Body::Item(i)) }]).await.unwrap().remove(0)
    };
    let (mut watch, mut events) = (hub.live.subscribe(), hub.live.subscribe_events());
    let mut cards = || {
        let mut out = Vec::new();
        while let Ok(u) = watch.try_recv() {
            if let News::Is(u) = u
                && let Some(update::Body::Session(s)) = u.body
            {
                out.extend(s.agents.iter().map(|a| a.silent));
            }
        }
        out
    };
    let heard = now - SILENT_MS;
    assert!(speaks("1", heard).await.shown);
    // It was said while the hub heard, though the test says it now.
    hub.db.hears(&node, Some(heard));
    let mut said = Default::default();
    tell_of_silence(&hub, &mut said, heard + SILENT_MS - 1).await.unwrap();
    assert!(cards().is_empty(), "it is waited for");
    for at_ms in [heard + SILENT_MS, now + 1] {
        tell_of_silence(&hub, &mut said, at_ms).await.unwrap();
    }
    assert_eq!(cards(), [true], "once");
    let e = events.try_recv().unwrap();
    assert_eq!((e.event.seq, e.agents.len(), e.agents[0].silent), (0, 1, true));
    // That the node was away, or the hub, takes nothing back.
    for hears in [None, Some(now + 1)] {
        hub.db.hears(&node, hears);
        assert!(hub.db.agents("s").await.unwrap()[0].silent, "{hears:?}");
    }
    let again = speaks("2", now).await;
    assert!(again.shown && !again.agents[0].silent);
    tell_of_silence(&hub, &mut said, now).await.unwrap();
    assert!(cards().is_empty());
}

/// What comes late was said while the hub did not hear, so silence is counted from when it came.
#[tokio::test(flavor = "multi_thread")]
async fn what_comes_late_is_no_sign_of_silence_before_it() {
    use saarthi_proto::event::v2::{Fact, Item};
    let dir = tempfile::tempdir().unwrap();
    let hub = saarthi_hub::node_service::Hub::build(common::config(&dir.path().join("hub.db"))).await.unwrap();
    let (node, _) = hub.db.register_node("n", "0", 1).await.unwrap();
    let now = saarthi_node::outbox::now_ms();
    let hears = async |id: &str, at_ms: i64| {
        let i = Item { id: id.into(), text: "x".into(), ..Default::default() };
        hub.db.said(&node, "s", at_ms, vec![Fact { body: Some(Body::Item(i)) }]).await.unwrap();
        hub.db.hears_since(&node)
    };
    assert_eq!(hears("1", now).await, None, "it is not linked");
    hub.db.hears(&node, Some(5));
    assert_eq!(hears("2", now).await, Some(5));
    assert!(hears("3", now - 25 * 60_000).await.unwrap() >= now);
}

/// A look that fails is said, and the next one looks again.
#[tokio::test(flavor = "multi_thread")]
async fn a_database_that_cannot_be_read_for_a_while_ends_no_looking() {
    use saarthi_hub::node_service::{Hub, look_after_agents};
    use saarthi_proto::event::v1::Session;
    use saarthi_proto::event::v2::{Agent, Ended, Fact, Item, Turn};
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("hub.db");
    let hub = Hub::build(common::config(&path)).await.unwrap();
    let (node, _) = hub.db.register_node("n", "0", 1).await.unwrap();
    let live = Session { id: "s".into(), harness: "h".into(), started_ms: 1, ..Default::default() };
    hub.db.store_session(&node, &live).await.unwrap();
    let t = saarthi_node::outbox::now_ms() - 30_000;
    let agent = |state: AgentState, since_ms| {
        Body::Agent(Agent { id: ONE.into(), state: state.into(), since_ms, ..Default::default() })
    };
    for (at_ms, body) in [
        (t, Body::Turn(Turn { id: "t".into(), ended: None })),
        (t, agent(AgentState::Working, t)),
        (t, Body::Item(Item { id: "i".into(), text: "x".into(), parent: ONE.into(), ..Default::default() })),
        (
            t + 1,
            Body::Turn(Turn {
                id: "t".into(),
                ended: Some(Ended { reason: Reason::Done.into(), ..Default::default() }),
            }),
        ),
        (t + 2, agent(AgentState::Stopped, t + 2)),
    ] {
        hub.db.said(&node, "s", at_ms, vec![Fact { body: Some(body) }]).await.unwrap();
    }
    hub.db.hears(&node, Some(t));
    let mut told = hub.notifier.hold("c");
    let to = sqlx::sqlite::SqliteConnectOptions::new().filename(&path);
    let db = sqlx::SqlitePool::connect_with(to).await.unwrap();
    sqlx::query("alter table sessions rename to elsewhere").execute(&db).await.unwrap();
    let looking = tokio::spawn(look_after_agents(hub.clone(), Duration::from_millis(20)));
    tokio::time::sleep(Duration::from_millis(200)).await;
    assert!(told.messages.try_recv().is_err() && !looking.is_finished());
    sqlx::query("alter table elsewhere rename to sessions").execute(&db).await.unwrap();
    let m = tokio::time::timeout(Duration::from_secs(5), told.messages.recv()).await.unwrap().unwrap();
    assert!(m.body.contains("turn finished"), "{}", m.body);
    looking.abort();
}
