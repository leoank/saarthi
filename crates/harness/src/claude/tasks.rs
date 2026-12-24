//! What Claude Code says of the shells it runs in the background (EXP-20261209-m72qv9), in three
//! places: a spawned session's stream, any session's `Stop` hook, which lists the running ones, and
//! the transcript, as they start and end in the middle of a turn.

use serde_json::Value;

use crate::ParseState;
use crate::fact::{Task, TaskNews};

const RUNNING: &str = "running";

fn s(v: &Value) -> String {
    v.as_str().unwrap_or_default().to_string()
}

/// The stream's `local_bash` is what the hooks call a `shell`.
fn kind(v: &Value) -> String {
    if v == "local_bash" { "shell".into() } else { s(v) }
}

/// A message of the stream, when it is about them.
pub(super) fn in_stream(msg: &Value) -> Option<Vec<TaskNews>> {
    let id = s(&msg["task_id"]);
    let ended = |status: &Value, at_ms| {
        let status = status.as_str().filter(|s| *s != RUNNING)?.to_string();
        Some(TaskNews::Ended { id: id.clone(), status, at_ms })
    };
    Some(match msg["subtype"].as_str()? {
        "background_tasks_changed" => {
            let task = |t: &Value| Task {
                id: s(&t["task_id"]),
                kind: kind(&t["task_type"]),
                description: s(&t["description"]),
                started_ms: t["start_time"].as_i64().unwrap_or(0),
                ..Default::default()
            };
            vec![listed(msg["tasks"].as_array().into_iter().flatten().map(task))]
        }
        "task_started" if !id.is_empty() => vec![TaskNews::Started(Task {
            kind: kind(&msg["task_type"]),
            description: s(&msg["description"]),
            id,
            ..Default::default()
        })],
        "task_updated" if !id.is_empty() => {
            ended(&msg["patch"]["status"], msg["patch"]["end_time"].as_i64()).into_iter().collect()
        }
        "task_notification" if !id.is_empty() => {
            let path = msg["output_file"].as_str().map(|p| TaskNews::Output { id: id.clone(), path: p.into() });
            ended(&msg["status"], None).into_iter().chain(path).collect()
        }
        _ => return None,
    })
}

/// A `Stop` hook's list; none in an older Claude Code's.
pub(super) fn in_hook(input: &Value) -> Vec<TaskNews> {
    let Some(list) = input["background_tasks"].as_array() else { return Vec::new() };
    let task = |t: &Value| Task {
        id: s(&t["id"]),
        kind: kind(&t["type"]),
        description: s(&t["description"]),
        command: s(&t["command"]),
        ..Default::default()
    };
    let (running, over): (Vec<_>, Vec<_>) =
        list.iter().partition(|t| t["status"].as_str().is_none_or(|s| s == RUNNING));
    let over = over.into_iter().filter(|t| t["id"].as_str().is_some_and(|i| !i.is_empty())).flat_map(|t| {
        [TaskNews::Started(task(t)), TaskNews::Ended { id: s(&t["id"]), status: s(&t["status"]), at_ms: None }]
    });
    over.chain([listed(running.into_iter().map(task))]).collect()
}

fn listed(tasks: impl Iterator<Item = Task>) -> TaskNews {
    TaskNews::Running(tasks.filter(|t| !t.id.is_empty()).collect())
}

/// What a line of the transcript says of them. `st.calls` keeps the Bash calls until their results come,
/// as one that runs past its timeout is moved to the background without having asked to be.
pub(super) fn in_line(raw: &str, v: &Value, st: &mut ParseState) -> Vec<TaskNews> {
    let mut out = Vec::new();
    if raw.contains("\"name\":\"Bash\"") {
        // Calls whose results never named a shell are not kept forever.
        if st.calls.len() > 512 {
            st.calls.clear();
        }
        for b in v["message"]["content"].as_array().into_iter().flatten() {
            if b["type"] == "tool_use" && b["name"] == "Bash" {
                st.calls.insert(s(&b["id"]), (s(&b["input"]["command"]), s(&b["input"]["description"])));
            }
        }
    }
    let result = &v["toolUseResult"];
    if let Some(id) = result["backgroundTaskId"].as_str() {
        let blocks = v["message"]["content"].as_array();
        let call = blocks.into_iter().flatten().find_map(|b| b["tool_use_id"].as_str()).unwrap_or_default();
        let (command, description) = st.calls.remove(call).unwrap_or_default();
        out.push(TaskNews::Started(Task {
            id: id.into(),
            kind: "shell".into(),
            description,
            command,
            started_ms: super::facts::written(v).unwrap_or(0),
        }));
        if let Some(path) = result["backgroundOutputPath"].as_str() {
            out.push(TaskNews::Output { id: id.into(), path: path.into() });
        }
    }
    let ended = |id: String, status: &str| TaskNews::Ended { id, status: status.into(), at_ms: None };
    // Stopped by Claude's TaskStop: its result says which.
    if let Some(at) = raw.find("Successfully stopped task: ") {
        let id: String = raw[at + 27..].chars().take_while(|c| c.is_ascii_alphanumeric()).collect();
        if !id.is_empty() {
            out.push(ended(id, "stopped"));
        }
    }
    if raw.contains("task-notification") {
        let text = v.to_string();
        let tag = |t: &str, from: &str| -> Option<String> {
            let open = format!("<{t}>");
            let start = from.find(&open)? + open.len();
            let end = from[start..].find(&format!("</{t}>"))?;
            Some(from[start..start + end].to_string())
        };
        let mut rest = text.as_str();
        while let Some(at) = rest.find("<task-notification>") {
            let block = &rest[at..];
            let end = block.find("</task-notification>").map_or(block.len(), |e| e + 20);
            if let (Some(id), Some(status)) = (tag("task-id", &block[..end]), tag("status", &block[..end])) {
                out.push(ended(id, &status));
            }
            rest = &block[end..];
        }
    }
    out
}
