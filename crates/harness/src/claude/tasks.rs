//! What Claude Code says of the shells it runs in the background (EXP-20261209-m72qv9), in three
//! places: a spawned session's stream, any session's `Stop` hook, which lists the running ones, and
//! the transcript, as they start and end in the middle of a turn.

use serde_json::Value;

use super::agents;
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

/// The exit code at the end of the words that Claude Code has for an end ([[EXP-20261228-39sbs7]]). What the shell is called stands
/// before them, and may be anything.
fn code(summary: &str) -> Option<i32> {
    let summary = summary.trim_end();
    let well = summary.strip_suffix(')').and_then(|s| s.rsplit_once(" completed (exit code "));
    let failed = || summary.rsplit_once(" failed with exit code ");
    well.or_else(failed)?.1.parse().ok()
}

/// The last line that Claude Code writes into the file of a shell that is over, and what came before it. With the code, where it
/// is one that ended by itself.
pub fn at_its_end(written: &str) -> (&str, Option<i32>) {
    let whole = written.trim_end_matches('\n');
    let (before, last) = whole.rsplit_once('\n').unwrap_or(("", whole));
    if last == "[killed]" {
        return (before, None);
    }
    let code = last.strip_prefix("[exited with code ").and_then(|s| s.strip_suffix(']')).and_then(|n| n.parse().ok());
    if code.is_some() { (before, code) } else { (written, None) }
}

/// A message of the stream, when it is about them.
pub(super) fn in_stream(msg: &Value) -> Option<Vec<TaskNews>> {
    let id = s(&msg["task_id"]);
    let ended = |status: &Value, at_ms| {
        let status = status.as_str().filter(|s| *s != RUNNING)?.to_string();
        Some(TaskNews::Ended { id: id.clone(), status, at_ms, code: code(&s(&msg["summary"])) })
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
            let shells = msg["tasks"].as_array().into_iter().flatten().filter(|t| !agents::is_task(&t["task_type"]));
            vec![listed(shells.map(task))]
        }
        "task_started" if agents::is_task(&msg["task_type"]) => Vec::new(),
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
    let (running, over): (Vec<_>, Vec<_>) = list
        .iter()
        .filter(|t| !agents::is_task(&t["type"]))
        .partition(|t| t["status"].as_str().is_none_or(|s| s == RUNNING));
    let over = over.into_iter().filter(|t| t["id"].as_str().is_some_and(|i| !i.is_empty())).flat_map(|t| {
        [
            TaskNews::Started(task(t)),
            TaskNews::Ended { id: s(&t["id"]), status: s(&t["status"]), at_ms: None, code: None },
        ]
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
    let ended = |id: String, status: &str, code| TaskNews::Ended { id, status: status.into(), at_ms: None, code };
    // Stopped by Claude's TaskStop: its result says which.
    if let Some(at) = raw.find("Successfully stopped task: ") {
        let id: String = raw[at + 27..].chars().take_while(|c| c.is_ascii_alphanumeric()).collect();
        if !id.is_empty() {
            out.push(ended(id, "stopped", None));
        }
    }
    if raw.contains("task-notification") && !agents::typed(v) {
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
                let code = tag("summary", &block[..end]).and_then(|s| code(&s));
                out.push(ended(id, &status, code));
            }
            rest = &block[end..];
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn task(id: &str, kind: &str, description: &str, command: &str, started_ms: i64) -> Task {
        let s = str::to_string;
        Task { id: s(id), kind: s(kind), description: s(description), command: s(command), started_ms }
    }

    fn ended(id: &str, status: &str, at_ms: Option<i64>) -> TaskNews {
        TaskNews::Ended { id: id.into(), status: status.into(), at_ms, code: None }
    }

    #[test]
    fn the_code_is_the_last_word_of_an_end_and_not_of_what_the_shell_is_called() {
        for (summary, is) in [
            (r#"Background command "x" completed (exit code 0)"#, Some(0)),
            (r#"Background command "x" failed with exit code 3"#, Some(3)),
            (r#"Background command "it failed with exit code 9" completed (exit code 0)"#, Some(0)),
            (r#"Background command "a completed (exit code 0)" failed with exit code 101"#, Some(101)),
            (r#"Background command "failed with exit code 9""#, None),
            ("x", None),
            ("", None),
        ] {
            assert_eq!(code(summary), is, "{summary}");
        }
        let block = "<task-notification>\n<task-id>b1</task-id>\n<status>failed</status>\n<summary>Background command \"x\" failed \
                     with exit code 3</summary>\n</task-notification>";
        let v = json!({"type": "queue-operation", "operation": "enqueue", "content": block});
        let news = in_line(&v.to_string(), &v, &mut ParseState::default());
        assert!(matches!(&news[..], [TaskNews::Ended { code: Some(3), .. }]), "{news:?}");
        assert_eq!(at_its_end("half\n[exited with code 0]\n"), ("half", Some(0)));
        assert_eq!(at_its_end("a\n\n[killed]\n"), ("a\n", None));
        assert_eq!(at_its_end("a\n[exited with code x]\n"), ("a\n[exited with code x]\n", None));
    }

    #[test]
    fn a_streams_messages_say_what_runs_starts_and_ends() {
        let said = |v: Value| in_stream(&v);
        let list = json!({"subtype": "background_tasks_changed", "tasks": [
            {"task_id": "b1", "task_type": "local_bash", "description": "ticks", "start_time": 1000}]});
        assert_eq!(said(list), Some(vec![TaskNews::Running(vec![task("b1", "shell", "ticks", "", 1000)])]));
        let started =
            json!({"subtype": "task_started", "task_id": "b1", "task_type": "local_bash", "description": "ticks"});
        assert_eq!(said(started), Some(vec![TaskNews::Started(task("b1", "shell", "ticks", "", 0))]));
        let updated =
            json!({"subtype": "task_updated", "task_id": "b1", "patch": {"status": "killed", "end_time": 2000}});
        assert_eq!(said(updated), Some(vec![ended("b1", "killed", Some(2000))]));
        let note =
            json!({"subtype": "task_notification", "task_id": "b1", "status": "stopped", "output_file": "/tmp/b1"});
        let output = TaskNews::Output { id: "b1".into(), path: "/tmp/b1".into() };
        assert_eq!(said(note), Some(vec![ended("b1", "stopped", None), output]));
        assert_eq!(said(json!({"subtype": "init"})), None);
    }

    #[test]
    fn a_stop_hook_lists_the_running_ones_with_their_commands() {
        let list = json!({"background_tasks": [
            {"id": "a", "type": "shell", "status": "running", "description": "d", "command": "run a"},
            {"id": "b", "type": "shell", "status": "failed", "description": "d", "command": "run b"}]});
        let b = task("b", "shell", "d", "run b", 0);
        let running = TaskNews::Running(vec![task("a", "shell", "d", "run a", 0)]);
        assert_eq!(in_hook(&list), [TaskNews::Started(b), ended("b", "failed", None), running]);
        assert_eq!(in_hook(&json!({"hook_event_name": "Stop"})), [], "an older Claude Code's");
    }

    #[test]
    fn a_transcripts_lines_say_one_as_it_starts_and_ends() {
        let mut st = ParseState::default();
        let mut said = |v: Value| in_line(&v.to_string(), &v, &mut st);
        let call = |id: &str, command: &str| {
            json!({"type": "assistant", "message": {"content": [{"type": "tool_use", "id": id, "name": "Bash",
                "input": {"command": command, "description": "Run it"}}]}})
        };
        assert_eq!(said(call("toolu_1", "nix run .#test")), []);
        let result = json!({"type": "user", "timestamp": "2026-12-09T23:57:01.818Z",
            "message": {"content": [{"type": "tool_result", "tool_use_id": "toolu_1", "content": "running in background"}]},
            "toolUseResult": {"backgroundTaskId": "b1", "backgroundOutputPath": "/tmp/t/b1.output"}});
        let started = task("b1", "shell", "Run it", "nix run .#test", 1_796_860_621_818);
        let output = TaskNews::Output { id: "b1".into(), path: "/tmp/t/b1.output".into() };
        assert_eq!(said(result), [TaskNews::Started(started), output]);
        let note = json!({"type": "queue-operation", "operation": "enqueue",
            "content": "<task-notification>\n<task-id>b1</task-id>\n<status>completed</status>\n</task-notification>"});
        assert_eq!(said(note), [ended("b1", "completed", None)]);
        assert_eq!(said(json!({"type": "user", "message": {"content": "hi"}})), []);
        // A call moved to the background at its timeout, and a stop by TaskStop.
        said(call("toolu_2", "nix build"));
        let moved = json!({"type": "user", "message": {"content": [{"type": "tool_result", "tool_use_id": "toolu_2",
            "content": "moved to the background (ID: b2)."}]}, "toolUseResult": {"backgroundTaskId": "b2"}});
        assert_eq!(said(moved), [TaskNews::Started(task("b2", "shell", "Run it", "nix build", 0))]);
        let stop = json!({"type": "user", "message": {"content": [{"type": "tool_result",
            "content": "{\"message\":\"Successfully stopped task: b2 (nix build)\"}"}]}});
        assert_eq!(said(stop), [ended("b2", "stopped", None)]);
    }
}
