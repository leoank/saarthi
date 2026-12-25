//! The agents within a session (ADR-0104), end to end on loopback: a client that follows the session hears of
//! each and is sent none of its items, one that follows the agent is sent those, a turn that ends says how many
//! still work, and the session lists them.

mod common;

use std::time::Duration;

use common::{HubProc, post_hook, req, say_line, start_node};
use saarthi_proto::control::v1::control_service_client::ControlServiceClient;
use saarthi_proto::control::v1::*;
use saarthi_proto::event::v2::{AgentState, Event, fact::Body};
use serde_json::{Value, json};

const ONE: &str = "a0000000000000001";

/// The next event that says something to a person, as its items' texts and its agents' states.
async fn next(s: &mut tonic::Streaming<Event>) -> (Vec<String>, Vec<AgentState>) {
    loop {
        let e = tokio::time::timeout(Duration::from_secs(10), s.message()).await.unwrap().unwrap().unwrap();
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
    let mut c = ControlServiceClient::connect(format!("http://{addr}")).await.unwrap();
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
    let session = async |c: &mut ControlServiceClient<_>| loop {
        let all = c.list_sessions(req(ListSessionsRequest::default())).await.unwrap().into_inner().sessions;
        if let Some(s) = all.into_iter().find(|s| s.id == "s1") {
            return s;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    };
    let node_id = session(&mut c).await.node_id;
    let follow = |agent: &str| {
        let (mut c, node_id, agent) = (c.clone(), node_id.clone(), agent.to_string());
        async move {
            let r = StreamSessionRequest { node_id, session_id: "s1".into(), agent, ..Default::default() };
            c.stream_session(req(r)).await.unwrap().into_inner()
        }
    };
    let mut talk = follow("").await;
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

    let mut own = follow(ONE).await;
    assert_eq!(next(&mut own).await, (vec!["Bash".into()], vec![]));
    assert_eq!(next(&mut own).await, (vec![], vec![AgentState::Working]));

    let mut stop = hook("Stop");
    stop["last_assistant_message"] = "It looks for it.".into();
    stop["background_tasks"] = json!([{"id": ONE, "type": "subagent", "status": "running"}]);
    post_hook(node.hooks, stop.to_string()).await;
    let wait = AwaitTurnRequest { node_id, session_id: "s1".into(), after_seq: 0, timeout_s: 10 };
    let turn = c.await_turn(req(wait)).await.unwrap().into_inner();
    assert_eq!((turn.end.as_str(), turn.agents), ("stopped", 1));
    let at_work = session(&mut c).await.agents;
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
    assert!(session(&mut c).await.agents.is_empty());
    hub.stop();
}

/// An agent that is not heard of any more is told of when it comes to that, though nothing happens then, and
/// again as heard of with its next word.
#[tokio::test(flavor = "multi_thread")]
async fn that_an_agent_is_silent_is_said_as_time_passes_and_taken_back_when_it_speaks() {
    use saarthi_harness::fact::SILENT_MS;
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
            if let Some(update::Body::Session(s)) = u.body {
                out.extend(s.agents.iter().map(|a| a.silent));
            }
        }
        out
    };
    let heard = now - SILENT_MS;
    assert!(speaks("1", heard).await.shown);
    let mut said = Default::default();
    tell_of_silence(&hub, &mut said, heard + SILENT_MS - 1).await.unwrap();
    assert!(cards().is_empty(), "it is waited for");
    for at_ms in [heard + SILENT_MS, now + 1] {
        tell_of_silence(&hub, &mut said, at_ms).await.unwrap();
    }
    assert_eq!(cards(), [true], "once");
    let e = events.try_recv().unwrap();
    assert_eq!((e.event.seq, e.agents.len(), e.agents[0].silent), (0, 1, true));
    let again = speaks("2", now).await;
    assert!(again.shown && !again.agents[0].silent);
    tell_of_silence(&hub, &mut said, now).await.unwrap();
    assert!(cards().is_empty());
}
