//! What Claude Code writes of the agents within a session ([[EXP-20261225-8eskt4]]), in four places: the
//! lines of whoever started one, the agent's own, a small file beside those, and the hook of a turn's end,
//! which lists those at work. A record says what is in it and no more: who puts it together is the hub, as
//! the files are read one beside the other.

use std::path::Path;

use serde_json::Value;

use super::facts::{clip, said, tagged, text, written};
use crate::ParseState;
use crate::fact::{Agent, AgentState, Body, Fact};

/// How much of a report an agent's fact has, of which the hub keeps the opening.
const REPORT_CHARS: usize = 600;

/// Its ids: a shell's are shorter and a session's are UUIDs.
pub(super) fn is_agent(id: &str) -> bool {
    id.len() == 17 && id.starts_with('a') && id.bytes().all(|b| b.is_ascii_hexdigit())
}

/// The agent whose line it is; empty for the session's own.
pub(super) fn whose(v: &Value) -> &str {
    if v["isSidechain"] == true { v["agentId"].as_str().filter(|a| !a.is_empty()).unwrap_or("?") } else { "" }
}

/// `agent-<id>.meta.json`.
pub(super) fn of_file(file: &Path) -> Option<String> {
    file.file_name()?.to_str()?.strip_prefix("agent-")?.strip_suffix(".meta.json").map(str::to_string)
}

pub(super) fn in_file(id: &str, said: &str) -> Option<Fact> {
    let v: Value = serde_json::from_str(said).ok()?;
    let agent = Agent {
        id: id.into(),
        name: text(&v["description"]),
        kind: text(&v["agentType"]),
        model: text(&v["model"]),
        parent: text(&v["parentAgentId"]),
        call: text(&v["toolUseId"]),
        ..Default::default()
    };
    Some(Body::Agent(agent).into())
}

/// Those a `Stop` hook lists; `None` in an older Claude Code's.
pub(super) fn in_hook(v: &Value) -> Option<Vec<String>> {
    let running = |t: &&Value| is_task(&t["type"]) && t["status"].as_str().is_none_or(|s| s == "running");
    Some(v["background_tasks"].as_array()?.iter().filter(running).map(|t| text(&t["id"])).collect())
}

/// Those the stream lists, each time the list changes.
pub(super) fn in_stream(msg: &Value) -> Option<Vec<String>> {
    let list = msg["tasks"].as_array().filter(|_| msg["subtype"] == "background_tasks_changed")?;
    Some(list.iter().filter(|t| is_task(&t["task_type"])).map(|t| text(&t["task_id"])).collect())
}

/// What the hooks and the stream call an agent among the background tasks.
pub(super) fn is_task(kind: &Value) -> bool {
    kind == "subagent" || kind == "local_agent"
}

/// What a line says of them. The call that starts one is in one line and how it went in another, which may
/// name the agent or not.
pub(super) fn in_line(v: &Value, st: &mut ParseState) -> Vec<Agent> {
    let (mut out, me) = (Vec::new(), whose(v));
    let at = written(v).unwrap_or(0);
    if v["type"] == "assistant" {
        if v["isApiErrorMessage"] == true && !me.is_empty() {
            // 402: whoever pays lets it spend no more.
            let limit = v["error"] == "rate_limit" || v["apiErrorStatus"] == 402;
            let state = if limit { AgentState::Limit } else { AgentState::Failed };
            out.push(Agent { id: me.into(), state: Some((state, at)), error: said(v), ..Default::default() });
        }
        for b in v["message"]["content"].as_array().into_iter().flatten() {
            if b["type"] == "tool_use" && (b["name"] == "Agent" || b["name"] == "Task") {
                st.starting.insert(text(&b["id"]));
                out.push(Agent {
                    call: text(&b["id"]),
                    name: text(&b["input"]["description"]),
                    kind: text(&b["input"]["subagent_type"]),
                    parent: me.into(),
                    ..Default::default()
                });
            }
        }
        return out;
    }
    let result = &v["toolUseResult"];
    for b in v["message"]["content"].as_array().into_iter().flatten().filter(|b| b["type"] == "tool_result") {
        let call = text(&b["tool_use_id"]);
        if !st.starting.remove(&call) {
            continue;
        }
        let told = super::facts::result_text(&b["content"]);
        let state = match result["status"].as_str() {
            Some("async_launched") => AgentState::Working,
            None if told.starts_with("Async agent launched") => AgentState::Working,
            _ if b["is_error"] != true => AgentState::Done,
            _ if told.contains("interrupted by user") || told.contains("doesn't want to proceed") => {
                AgentState::Stopped
            }
            _ => AgentState::Failed,
        };
        // Its report comes first, and something for the model after it.
        let first = b["content"][0]["text"].as_str().unwrap_or(&told);
        let report = if state == AgentState::Done { clip(first, REPORT_CHARS) } else { String::new() };
        out.push(Agent {
            report,
            id: text(&result["agentId"]),
            name: text(&result["description"]),
            model: text(&result["resolvedModel"]),
            parent: me.into(),
            call,
            state: Some((state, at)),
            ..Default::default()
        });
    }
    let came = |id: &str, state| Agent { id: id.into(), state: Some((state, at)), ..Default::default() };
    if let Some(id) = result["resumedAgentId"].as_str() {
        st.reported.remove(id);
        out.push(came(id, AgentState::Working));
    }
    if is_task(&result["task_type"])
        && let Some(id) = result["task_id"].as_str()
    {
        out.push(came(id, AgentState::Stopped));
    }
    // When it was queued, for one that waited for Claude to take it.
    let at = written(&v["attachment"]).unwrap_or(at);
    for n in notes(v) {
        out.push(Agent { id: n.agent.into(), state: Some((n.state, at)), ..Default::default() });
    }
    out
}

/// A notification of an agent's.
pub(super) struct Note<'a> {
    pub agent: &'a str,
    pub state: AgentState,
    /// The last it said.
    pub result: &'a str,
}

/// Whether a line says that a person typed it: whatever is in it is theirs.
pub(super) fn typed(v: &Value) -> bool {
    v["origin"]["kind"] == "human" || v["attachment"]["origin"]["kind"] == "human"
}

/// Those in a line; a shell's are none.
pub(super) fn notes(v: &Value) -> Vec<Note<'_>> {
    if typed(v) {
        return Vec::new();
    }
    let content = v["message"]["content"].as_str().or(v["attachment"]["prompt"].as_str()).unwrap_or_default();
    let mut out = Vec::new();
    // One quoted in a prompt or a report is none.
    if !content.trim_start().starts_with("<task-notification>") {
        return out;
    }
    for block in content.split("<task-notification>").skip(1) {
        let of = |tag| tagged(block, tag).map(str::trim).unwrap_or_default();
        let (agent, summary) = (of("task-id"), of("summary"));
        let state = match of("status") {
            "completed" if summary.contains("waiting on its own background work") => AgentState::Waiting,
            "completed" => AgentState::Done,
            "failed" => AgentState::Failed,
            "killed" => AgentState::Stopped,
            // Said when a session is taken up again, of one that its last process took with it.
            "stopped" if summary.contains("didn't finish before the previous session ended") => AgentState::Lost,
            "stopped" => AgentState::Stopped,
            _ => continue,
        };
        if is_agent(agent) {
            out.push(Note { agent, state, result: of("result") });
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fact::{Item, Message, Role, Sender};
    use crate::{Harness, NoFiles};
    use serde_json::json;

    const ONE: &str = "a0123456789abcdef";
    const AT: &str = "2026-12-25T00:00:01Z";
    const MS: i64 = 1_798_156_801_000;

    /// What lines read one after another say: of agents as `id or call state report`, and each item.
    fn read(lines: &[Value]) -> (Vec<String>, Vec<Item>) {
        let (records, mut st) = (super::super::Claude.records().unwrap(), ParseState::default());
        let (mut agents, mut items) = (Vec::new(), Vec::new());
        for (n, line) in lines.iter().enumerate() {
            let mut line = line.clone();
            line["uuid"] = format!("u{n}").into();
            line["timestamp"] = AT.into();
            let raw = line.to_string();
            for f in records.facts(&records.read(&raw, true).unwrap(), &mut st) {
                match f.body {
                    Body::Agent(a) => {
                        let who = if a.id.is_empty() { &a.call } else { &a.id };
                        let state = a.state.map(|(s, at)| {
                            assert_eq!(at, MS);
                            format!(" {s:?}")
                        });
                        let report = if a.report.is_empty() { String::new() } else { format!(" {}", a.report) };
                        agents.push(format!("{who}{}{report}", state.unwrap_or_default()));
                    }
                    Body::Item(i) => items.push(i),
                    _ => {}
                }
            }
        }
        (agents, items)
    }

    fn call(name: &str, id: &str, input: Value) -> Value {
        json!({"type": "assistant", "message": {"content": [{"type": "tool_use", "id": id, "name": name, "input": input}]}})
    }

    fn result(id: &str, content: &str, more: Value) -> Value {
        json!({"type": "user", "toolUseResult": more,
            "message": {"content": [{"type": "tool_result", "tool_use_id": id, "content": content}]}})
    }

    fn note(status: &str, summary: &str, result: &str) -> String {
        format!(
            "<task-notification>\n<task-id>{ONE}</task-id>\n<status>{status}</status>\n<summary>{summary}</summary>\n\
             <result>{result}</result>\n</task-notification>"
        )
    }

    fn by_itself(text: String) -> Value {
        json!({"type": "user", "origin": {"kind": "task-notification"}, "message": {"content": text}})
    }

    fn message(i: &Item) -> (Role, &str, Option<Message>, bool) {
        (i.role, i.text.as_str(), i.message.clone(), i.joined)
    }

    fn from(from: Sender, agent: &str, report: bool) -> Option<Message> {
        Some(Message { from, agent: agent.into(), report })
    }

    #[test]
    fn an_agent_is_told_from_its_start_to_its_end_and_reports_once_each_time_it_was_woken() {
        let report = |joined: bool| {
            let body = format!("<agent-message from=\"{ONE}\">\nSeven callers.\n</agent-message>");
            let origin = json!({"kind": "peer", "from": ONE, "senderTaskId": ONE, "handback": true, "body": body,
                "handbackReportText": "Seven callers."});
            if joined {
                json!({"type": "attachment", "attachment": {"type": "queued_command", "commandMode": "prompt",
                    "isMeta": true, "origin": origin, "prompt": body}})
            } else {
                let text =
                    format!("Another Claude session sent a message:\n{body}\n\nThis came from another Claude session");
                json!({"type": "user", "isMeta": true, "origin": origin, "message": {"content": text}})
            }
        };
        let wake = [
            call("SendMessage", "t2", json!({"to": ONE, "message": "And the tests?"})),
            result("t2", "resumed", json!({"success": true, "resumedAgentId": ONE})),
        ];
        let mut lines = vec![
            call("Agent", "t1", json!({"description": "Who calls push", "subagent_type": "Explore", "prompt": "Find"})),
            result("t1", "Async agent launched", json!({"status": "async_launched", "agentId": ONE})),
            report(true),
            by_itself(note("completed", "Agent \"Who calls push\" finished", "Seven callers.")),
            // The same end, in a line of the other kind.
            by_itself(note("completed", "Agent \"Who calls push\" finished", "Seven callers.")),
        ];
        lines.extend(wake);
        lines.push(by_itself(note(
            "completed",
            "Agent \"Who calls push\" is waiting on its own background work",
            "Soon.",
        )));
        lines.push(by_itself(note("completed", "Agent \"Who calls push\" finished", "They pass.")));
        lines.push(by_itself(note("failed", "Agent \"Who calls push\" failed", "")));
        lines.push(by_itself(note("stopped", "Background agent didn't finish before the previous session ended", "")));
        let (agents, items) = read(&lines);
        let said = |state: &str| format!("{ONE} {state}");
        let wanted = ["Working", "Done", "Done", "Working", "Waiting", "Done", "Failed", "Lost"].map(said);
        assert_eq!(agents[0], "t1");
        assert_eq!(agents[1..], wanted);
        let told: Vec<_> = items.iter().filter(|i| i.role == Role::Message).map(message).collect();
        assert_eq!(
            told,
            [
                (Role::Message, "Seven callers.", from(Sender::Agent, ONE, true), true),
                (Role::Message, "And the tests?", from(Sender::Parent, ONE, false), false),
                (Role::Message, "They pass.", from(Sender::Agent, ONE, true), false),
            ]
        );
        assert_eq!(items.iter().filter(|i| matches!(i.role, Role::User | Role::Notice)).count(), 0);
        let (_, items) = read(&[report(false)]);
        assert_eq!(message(&items[0]), (Role::Message, "Seven callers.", from(Sender::Agent, ONE, true), false));
    }

    /// Started in the foreground, it is over with its call, whose result need not name it.
    #[test]
    fn a_call_that_waits_for_its_agent_ends_it_and_a_file_beside_the_lines_says_which() {
        let start = call("Agent", "t1", json!({"description": "inner"}));
        let refused = |text: &str| {
            let mut line = result("t1", text, Value::Null);
            line["message"]["content"][0]["is_error"] = true.into();
            line
        };
        for (line, wanted) in [
            (result("t1", "It said deep.", Value::Null), "t1 Done It said deep."),
            (refused("[Request interrupted by user for tool use]"), "t1 Stopped"),
            (refused("no such type"), "t1 Failed"),
        ] {
            assert_eq!(read(&[start.clone(), line]).0, ["t1", wanted]);
        }
        let file = Path::new("/p/s/subagents").join(format!("agent-{ONE}.meta.json"));
        assert_eq!(of_file(&file).as_deref(), Some(ONE));
        assert_eq!(of_file(&file.with_extension("jsonl")), None);
        let said = json!({"agentType": "Explore", "description": "inner", "toolUseId": "t1", "parentAgentId": "a1"});
        let Body::Agent(a) = in_file(ONE, &said.to_string()).unwrap().body else { panic!("no agent") };
        assert_eq!((a.id.as_str(), a.kind.as_str(), a.call.as_str(), a.parent.as_str()), (ONE, "Explore", "t1", "a1"));
        assert_eq!(a.state, None);
    }

    #[test]
    fn in_an_agent_s_own_lines_no_person_speaks() {
        let own = |mut line: Value| {
            (line["isSidechain"], line["agentId"]) = (true.into(), ONE.into());
            line
        };
        let queued = json!({"type": "attachment", "attachment": {"type": "queued_command", "isMeta": true,
            "origin": {"kind": "coordinator"}, "prompt": "And the docs."}});
        let limit = json!({"type": "assistant", "isApiErrorMessage": true, "error": "rate_limit",
            "message": {"content": [{"type": "text", "text": "You've hit your limit"}]}});
        // A relay that lets it spend no more ([[EXP-20261225-qemdsq]]).
        let used_up = json!({"type": "assistant", "isApiErrorMessage": true, "error": "unknown", "apiErrorStatus": 402,
            "message": {"content": [{"type": "text", "text": "API Error: 402 used up"}]}});
        let while_at_work = format!(
            "{}And the docs.\n\nAddress this before completing your current task.",
            "The coordinator sent a message while you were working:\n"
        );
        let (agents, items) = read(&[
            own(json!({"type": "user", "message": {"content": "Find every caller."}})),
            own(queued),
            own(
                json!({"type": "user", "isMeta": true, "origin": {"kind": "coordinator"}, "message": {"content": while_at_work}}),
            ),
            own(call("SendMessage", "t1", json!({"to": "main", "message": "Two so far."}))),
            own(call("SubagentHandback", "t2", json!({"message": "Seven."}))),
            own(limit),
            own(used_up),
        ]);
        assert_eq!(agents, [format!("{ONE} Limit"), format!("{ONE} Limit")]);
        assert!(items.iter().all(|i| i.parent == ONE));
        assert_eq!(
            items.iter().map(message).collect::<Vec<_>>(),
            [
                (Role::Message, "Find every caller.", from(Sender::Parent, ONE, false), false),
                (Role::Message, "And the docs.", from(Sender::Parent, ONE, false), true),
                (Role::Message, "And the docs.", from(Sender::Parent, ONE, false), false),
                (Role::Message, "Two so far.", from(Sender::Agent, ONE, false), false),
                (Role::Message, "Seven.", from(Sender::Agent, ONE, true), false),
            ]
        );
        assert_eq!((items[3].id.as_str(), items[4].id.as_str()), ("t1", "t2"), "a call's, whose result adds to it");
    }

    #[test]
    fn a_prompt_over_the_messaging_socket_is_another_session_s_until_the_hub_knows_better() {
        let line = json!({"type": "attachment", "attachment": {"type": "queued_command", "commandMode": "prompt",
            "isMeta": true, "origin": {"kind": "peer", "from": "unknown"}, "prompt": "and lint"}});
        let (_, items) = read(&[line]);
        assert_eq!(message(&items[0]), (Role::Message, "and lint", from(Sender::Session, "", false), true));
    }

    /// What a person typed is theirs, whatever it quotes or begins with; `origin` says who, where there is one.
    #[test]
    fn a_person_s_words_are_a_prompt_though_they_hold_a_notification_or_a_message() {
        let (note, shell) = (note("completed", "x", "Seven."), note("completed", "x", "").replace(ONE, "b12345678"));
        let peer = "Another Claude session sent a message:\nyes";
        for text in [
            format!("why was this shown as mine?\n{note}"),
            format!("{note}\nwhy was this shown as mine?"),
            format!("{shell}\nand this?"),
            format!("{peer}\n\nwhat is this?"),
        ] {
            let origin = json!({"kind": "human"});
            let own = json!({"type": "user", "origin": origin, "message": {"content": text}});
            let joined = json!({"type": "attachment", "attachment": {"type": "queued_command", "commandMode": "prompt",
                "origin": origin, "prompt": text}});
            for line in [own, joined] {
                let (agents, items) = read(&[line]);
                assert_eq!(agents, [""; 0], "{text}");
                assert_eq!(
                    items.iter().map(|i| (i.role, i.text.as_str())).collect::<Vec<_>>(),
                    [(Role::User, &text[..])]
                );
            }
        }
        // Without one, a notification is what begins as one.
        let quoted = format!("why was this shown as mine?\n{shell}");
        let (_, items) = read(&[json!({"type": "user", "message": {"content": quoted}})]);
        assert_eq!((items[0].role, items[0].text.as_str()), (Role::User, &quoted[..]));
    }

    /// Words that quote a notification are somebody's, and a shell's has no agent.
    #[test]
    fn a_notification_is_one_only_where_it_is_the_line() {
        let quoted =
            json!({"type": "user", "message": {"content": format!("what is {}?", note("completed", "", "x"))}});
        assert_eq!(read(&[quoted]).0, [""; 0]);
        let shell = note("completed", "Background command \"x\" completed", "").replace(ONE, "b12345678");
        let (agents, items) = read(&[by_itself(shell)]);
        assert_eq!((agents.len(), items[0].role), (0, Role::Notice));
    }

    #[test]
    fn a_hook_and_the_stream_list_those_at_work_apart_from_the_shells() {
        let hook = json!({"hook_event_name": "Stop", "session_id": "s", "background_tasks": [
            {"id": ONE, "type": "subagent", "status": "running"}, {"id": "b1", "type": "shell", "status": "running"}]});
        let facts = super::super::Claude.observer().unwrap().hook(&hook, &NoFiles).unwrap().facts;
        let listed = |of: Vec<Body>| {
            let mut out = (Vec::new(), Vec::new());
            for b in of {
                match b {
                    Body::AtWork(a) => out.0.extend(a),
                    Body::Task(crate::fact::TaskNews::Running(t)) => out.1.extend(t.into_iter().map(|t| t.id)),
                    _ => {}
                }
            }
            out
        };
        assert_eq!(listed(facts.into_iter().map(|f| f.body).collect()), (vec![ONE.into()], vec!["b1".to_string()]));
        let list = json!({"type": "system", "subtype": "background_tasks_changed", "tasks": [
            {"task_id": ONE, "task_type": "local_agent"}, {"task_id": "b1", "task_type": "local_bash"}]});
        let mut stream = super::super::Claude.driver(&Default::default());
        let said = stream.decode(&list.to_string()).into_iter();
        let said = said.filter_map(|s| if let crate::Signal::Fact(f) = s { Some(f.body) } else { None });
        assert_eq!(listed(said.collect()), (vec![ONE.into()], vec!["b1".to_string()]));
    }
}
