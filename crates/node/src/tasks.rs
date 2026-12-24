//! The shells Claude Code runs in the background for a session (EXP-20261209-m72qv9): kept
//! from a spawned session's stream (`background_tasks_changed`, `task_started`,
//! `task_updated`, `task_notification`) and from any session's `Stop` hooks, which list the
//! running ones with their commands; and the output file each writes to.

use std::collections::HashMap;
use std::io::{Read, Seek, SeekFrom};
use std::path::Path;

use saarthi_proto::event::v1::BackgroundTask;
use serde_json::Value;

/// How many ended shells a session keeps listed beside its running ones.
const ENDED_KEPT: usize = 10;
/// The most of a shell's output a client is sent: its end.
pub const OUTPUT_MAX: usize = 64 * 1024;

const RUNNING: &str = "running";
/// A shell no longer listed as running, its end not reported: a terminal session's hooks
/// list the running ones only.
const ENDED: &str = "ended";

/// The stream's `local_bash` is what the hooks call a `shell`.
fn kind(k: &str) -> String {
    if k == "local_bash" { "shell" } else { k }.to_string()
}

fn find<'a>(tasks: &'a mut Vec<BackgroundTask>, id: &str) -> &'a mut BackgroundTask {
    match tasks.iter().position(|t| t.id == id) {
        Some(i) => &mut tasks[i],
        None => {
            tasks.push(BackgroundTask { id: id.to_string(), status: RUNNING.into(), ..Default::default() });
            tasks.last_mut().unwrap()
        }
    }
}

/// Sets what the source names and leaves the rest as it was.
fn fill(t: &mut BackgroundTask, kind_: &str, description: &str, command: &str, started_ms: i64) {
    if !kind_.is_empty() {
        t.kind = kind(kind_);
    }
    if !description.is_empty() {
        t.description = description.to_string();
    }
    if !command.is_empty() {
        t.command = command.to_string();
    }
    if started_ms > 0 {
        t.started_ms = started_ms;
    }
}

fn end(t: &mut BackgroundTask, status: &str, ended_ms: i64) {
    t.status = status.to_string();
    if t.ended_ms == 0 {
        t.ended_ms = ended_ms;
    }
}

/// The whole running list, as a source reported it: each listed shell is running (unless
/// its end was already heard: an end is final), each running one it leaves out has ended.
fn running(tasks: &mut Vec<BackgroundTask>, listed: &[(String, String, String, String, i64)], now: i64) {
    for (id, kind_, description, command, started_ms) in listed {
        let t = find(tasks, id);
        fill(t, kind_, description, command, if t.started_ms == 0 { *started_ms } else { 0 });
        // a hook does not say when it started: first seen, then
        if t.started_ms == 0 {
            t.started_ms = now;
        }
    }
    for t in tasks.iter_mut().filter(|t| t.status == RUNNING && !listed.iter().any(|l| l.0 == t.id)) {
        end(t, ENDED, now);
    }
}

/// The running ones and the latest ENDED_KEPT that ended, in the order they were first seen.
fn trim(tasks: &mut Vec<BackgroundTask>) {
    let ended = tasks.iter().filter(|t| t.status != RUNNING).count();
    let mut drop = ended.saturating_sub(ENDED_KEPT);
    tasks.retain(|t| {
        if drop > 0 && t.status != RUNNING {
            drop -= 1;
            false
        } else {
            true
        }
    });
}

/// Applies a message of a spawned session's stream, recording the output file a
/// `task_notification` names; whether it was one about background shells.
pub fn apply_stream(
    tasks: &mut Vec<BackgroundTask>,
    outputs: &mut HashMap<String, String>,
    msg: &Value,
    now: i64,
) -> bool {
    let s = |v: &Value| v.as_str().unwrap_or_default().to_string();
    let id = s(&msg["task_id"]);
    match msg["subtype"].as_str().unwrap_or_default() {
        "background_tasks_changed" => {
            let listed: Vec<_> = msg["tasks"]
                .as_array()
                .into_iter()
                .flatten()
                .map(|t| {
                    (
                        s(&t["task_id"]),
                        s(&t["task_type"]),
                        s(&t["description"]),
                        String::new(),
                        t["start_time"].as_i64().unwrap_or(0),
                    )
                })
                .filter(|l| !l.0.is_empty())
                .collect();
            running(tasks, &listed, now);
        }
        "task_started" if !id.is_empty() => {
            let t = find(tasks, &id);
            fill(t, &s(&msg["task_type"]), &s(&msg["description"]), "", if t.started_ms == 0 { now } else { 0 });
        }
        "task_updated" if !id.is_empty() => {
            let patch = &msg["patch"];
            if let Some(status) = patch["status"].as_str().filter(|st| *st != RUNNING) {
                end(find(tasks, &id), status, patch["end_time"].as_i64().unwrap_or(now));
            }
        }
        "task_notification" if !id.is_empty() => {
            if let Some(status) = msg["status"].as_str().filter(|st| *st != RUNNING) {
                end(find(tasks, &id), status, now);
            }
            if let Some(path) = msg["output_file"].as_str() {
                outputs.insert(id, path.to_string());
            }
        }
        _ => return false,
    }
    trim(tasks);
    true
}

/// Applies a `Stop` hook's `background_tasks`, the running list with each one's command;
/// false when the hook carries none (an older Claude Code).
pub fn apply_hook(tasks: &mut Vec<BackgroundTask>, input: &Value, now: i64) -> bool {
    let Some(list) = input["background_tasks"].as_array() else { return false };
    let s = |v: &Value| v.as_str().unwrap_or_default().to_string();
    let mut listed = Vec::new();
    for t in list {
        let id = s(&t["id"]);
        if id.is_empty() {
            continue;
        }
        match t["status"].as_str().unwrap_or(RUNNING) {
            RUNNING => listed.push((id, s(&t["type"]), s(&t["description"]), s(&t["command"]), 0)),
            other => {
                let other = other.to_string();
                let task = find(tasks, &id);
                fill(task, &s(&t["type"]), &s(&t["description"]), &s(&t["command"]), 0);
                if task.status == RUNNING {
                    end(task, &other, now);
                }
            }
        }
    }
    running(tasks, &listed, now);
    trim(tasks);
    true
}

/// What a session's transcript says of its background shells as it is written, so a shell
/// started mid-turn is known at once, not at the turn's `Stop`: started (the tool call with
/// `run_in_background`, then its result naming the shell), or ended (Claude Code's
/// `<task-notification>`).
#[derive(Debug, Clone, PartialEq)]
pub enum Seen {
    Started { id: String, command: String, description: String, output: String, at_ms: i64 },
    Ended { id: String, status: String },
}

/// Reads a transcript line for [`Seen`]; `uses` keeps the Bash calls by their tool-use id
/// until their results come, as one that runs past its timeout is moved to the background
/// without having asked to be. Lines that do not mention background work are not parsed.
pub fn seen_in(raw: &str, uses: &mut HashMap<String, (String, String)>) -> Vec<Seen> {
    let mut out = Vec::new();
    if raw.contains("\"name\":\"Bash\"")
        && let Ok(v) = serde_json::from_str::<Value>(raw)
    {
        // Calls whose results never named a shell are not kept forever.
        if uses.len() > 512 {
            uses.clear();
        }
        for b in v["message"]["content"].as_array().into_iter().flatten() {
            if b["type"] == "tool_use" && b["name"] == "Bash" {
                let s = |k: &str| b["input"][k].as_str().unwrap_or_default().to_string();
                uses.insert(b["id"].as_str().unwrap_or_default().to_string(), (s("command"), s("description")));
            }
        }
    }
    if raw.contains("backgroundTaskId")
        && let Ok(v) = serde_json::from_str::<Value>(raw)
        && let Some(id) = v["toolUseResult"]["backgroundTaskId"].as_str()
    {
        let use_id = v["message"]["content"]
            .as_array()
            .into_iter()
            .flatten()
            .find_map(|b| b["tool_use_id"].as_str())
            .unwrap_or_default();
        let (command, description) = uses.remove(use_id).unwrap_or_default();
        let at_ms =
            v["timestamp"].as_str().and_then(|t| t.parse::<jiff::Timestamp>().ok()).map_or(0, |t| t.as_millisecond());
        let output = v["toolUseResult"]["backgroundOutputPath"].as_str().unwrap_or_default().to_string();
        out.push(Seen::Started { id: id.to_string(), command, description, output, at_ms });
    }
    // Stopped by Claude's TaskStop: its result says which.
    if let Some(at) = raw.find("Successfully stopped task: ") {
        let id: String = raw[at + 27..].chars().take_while(|c| c.is_ascii_alphanumeric()).collect();
        if !id.is_empty() {
            out.push(Seen::Ended { id, status: "stopped".into() });
        }
    }
    if raw.contains("task-notification") {
        let text = serde_json::from_str::<Value>(raw).ok().map(|v| v.to_string()).unwrap_or_else(|| raw.to_string());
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
                out.push(Seen::Ended { id, status });
            }
            rest = &block[end..];
        }
    }
    out
}

/// Applies what a transcript said of a shell; whether the list changed. A shell started
/// before the session's current process (`since_ms`) was ended with it, unreported.
pub fn apply_seen(
    tasks: &mut Vec<BackgroundTask>,
    outputs: &mut HashMap<String, String>,
    seen: Seen,
    since_ms: i64,
) -> bool {
    let before = tasks.clone();
    match seen {
        Seen::Started { at_ms, .. } if at_ms > 0 && at_ms < since_ms => return false,
        Seen::Started { id, command, description, output, at_ms } => {
            if !output.is_empty() {
                outputs.insert(id.clone(), output);
            }
            let t = find(tasks, &id);
            fill(t, "shell", &description, &command, if t.started_ms == 0 { at_ms } else { 0 });
        }
        Seen::Ended { id, status } => {
            if let Some(t) = tasks.iter_mut().find(|t| t.id == id)
                && t.status == RUNNING
            {
                end(t, &status, crate::outbox::now_ms());
            }
        }
    }
    trim(tasks);
    *tasks != before
}

/// Whether a process still holds a shell's output file open: Claude Code's shell keeps it
/// open while it runs, and some ends leave no line in the transcript. None when it cannot be
/// told (no `lsof` on macOS, no `/proc` elsewhere).
pub fn held_open(path: &Path) -> Option<bool> {
    if cfg!(target_os = "linux") {
        let want = std::fs::canonicalize(path).ok()?;
        let procs = std::fs::read_dir("/proc").ok()?;
        for p in procs.flatten() {
            let Ok(fds) = std::fs::read_dir(p.path().join("fd")) else { continue };
            if fds.flatten().any(|fd| std::fs::read_link(fd.path()).is_ok_and(|l| l == want)) {
                return Some(true);
            }
        }
        Some(false)
    } else {
        let out = std::process::Command::new("lsof").arg("-t").arg("--").arg(path).output().ok()?;
        // lsof exits 1 when no process has it open, and for an error; an error says nothing.
        match out.status.code() {
            Some(0) => Some(!out.stdout.is_empty()),
            Some(1) if out.stderr.is_empty() => Some(false),
            _ => None,
        }
    }
}

/// Ends the running shells whose output files no process holds open any more, as `ended`;
/// whether any did. `checks` is what [`held_open`] said of each, by id.
pub fn end_unheld(tasks: &mut [BackgroundTask], checks: &HashMap<String, Option<bool>>, now: i64) -> bool {
    let mut changed = false;
    for t in tasks.iter_mut().filter(|t| t.status == RUNNING) {
        if checks.get(&t.id) == Some(&Some(false)) {
            end(t, ENDED, now);
            changed = true;
        }
    }
    changed
}

/// The output file of a background shell, as the tool result that started it names it in
/// the session's transcript (`toolUseResult.backgroundOutputPath`).
pub fn output_file(transcript: &Path, task_id: &str) -> Option<String> {
    let text = std::fs::read_to_string(transcript).ok()?;
    text.lines()
        .filter(|l| l.contains(task_id) && l.contains("backgroundOutputPath"))
        .filter_map(|l| serde_json::from_str::<Value>(l).ok())
        .find(|v| v["toolUseResult"]["backgroundTaskId"] == task_id)
        .and_then(|v| v["toolUseResult"]["backgroundOutputPath"].as_str().map(str::to_string))
}

/// The end of a file, at most OUTPUT_MAX bytes, and whether more came before it.
pub fn read_tail(path: &Path) -> Result<(String, bool), String> {
    let mut f = std::fs::File::open(path).map_err(|e| format!("its output: {e}"))?;
    let len = f.metadata().map_err(|e| format!("its output: {e}"))?.len();
    let from = len.saturating_sub(OUTPUT_MAX as u64);
    f.seek(SeekFrom::Start(from)).map_err(|e| format!("its output: {e}"))?;
    let mut bytes = Vec::new();
    f.read_to_end(&mut bytes).map_err(|e| format!("its output: {e}"))?;
    Ok((String::from_utf8_lossy(&bytes).into_owned(), from > 0))
}

/// The end of a text, at most OUTPUT_MAX bytes on a character boundary, and whether it was cut.
pub fn tail(text: &str) -> (String, bool) {
    if text.len() <= OUTPUT_MAX {
        return (text.to_string(), false);
    }
    let mut at = text.len() - OUTPUT_MAX;
    while !text.is_char_boundary(at) {
        at += 1;
    }
    (text[at..].to_string(), true)
}

/// A background shell's id as Claude Code makes them; anything else is refused before it is
/// put in a prompt or a request.
pub fn valid_id(id: &str) -> bool {
    !id.is_empty() && id.len() <= 64 && id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_spawned_sessions_shell_is_listed_from_its_stream_and_ends_with_its_output_file() {
        let (mut tasks, mut outputs) = (Vec::new(), HashMap::new());
        let changed = json!({"type": "system", "subtype": "background_tasks_changed", "tasks": [
            {"task_id": "b1", "task_type": "local_bash", "description": "ticks", "start_time": 1000}]});
        assert!(apply_stream(&mut tasks, &mut outputs, &changed, 1500));
        let started =
            json!({"subtype": "task_started", "task_id": "b1", "task_type": "local_bash", "description": "ticks"});
        apply_stream(&mut tasks, &mut outputs, &started, 1600);
        assert_eq!(tasks.len(), 1);
        assert_eq!((tasks[0].kind.as_str(), tasks[0].status.as_str(), tasks[0].started_ms), ("shell", "running", 1000));

        let updated =
            json!({"subtype": "task_updated", "task_id": "b1", "patch": {"status": "killed", "end_time": 2000}});
        apply_stream(&mut tasks, &mut outputs, &updated, 2100);
        let note = json!({"subtype": "task_notification", "task_id": "b1", "status": "stopped", "output_file": "/tmp/b1.output"});
        apply_stream(&mut tasks, &mut outputs, &note, 2200);
        let empty = json!({"subtype": "background_tasks_changed", "tasks": []});
        apply_stream(&mut tasks, &mut outputs, &empty, 2300);
        assert_eq!((tasks[0].status.as_str(), tasks[0].ended_ms), ("stopped", 2000));
        assert_eq!(outputs["b1"], "/tmp/b1.output");
        assert!(!apply_stream(&mut tasks, &mut outputs, &json!({"subtype": "init"}), 0));
    }

    #[test]
    fn a_stop_hook_lists_the_running_shells_with_their_commands_and_one_left_out_has_ended() {
        let mut tasks = Vec::new();
        let stop = |ids: &[&str]| {
            json!({"hook_event_name": "Stop", "background_tasks": ids.iter().map(|id| json!(
                {"id": id, "type": "shell", "status": "running", "description": "d", "command": format!("run {id}")})).collect::<Vec<_>>()})
        };
        assert!(apply_hook(&mut tasks, &stop(&["a", "b"]), 100));
        assert_eq!(
            tasks.iter().map(|t| (t.command.as_str(), t.status.as_str())).collect::<Vec<_>>(),
            [("run a", "running"), ("run b", "running")]
        );
        apply_hook(&mut tasks, &stop(&["b"]), 200);
        assert_eq!((tasks[0].status.as_str(), tasks[0].ended_ms), ("ended", 200));
        assert_eq!(tasks[1].status, "running");
        assert!(!apply_hook(&mut tasks, &json!({"hook_event_name": "Stop"}), 300));

        // the latest ten that ended stay listed
        for i in 0..15 {
            apply_hook(&mut tasks, &stop(&[&format!("x{i}")]), 300 + i);
        }
        assert_eq!(tasks.iter().filter(|t| t.status == "ended").count(), 10);
        assert_eq!(tasks.last().unwrap().id, "x14");
    }

    #[test]
    fn a_terminal_sessions_shell_is_known_from_its_transcript_as_it_starts_and_ends() {
        let mut uses = HashMap::new();
        let call = json!({"type": "assistant", "message": {"content": [{"type": "tool_use", "id": "toolu_1", "name": "Bash",
            "input": {"command": "nix run .#test", "description": "Run the tests", "run_in_background": true}}]}});
        assert!(seen_in(&call.to_string(), &mut uses).is_empty());
        let result = json!({"type": "user", "timestamp": "2026-12-09T23:57:01.818Z",
            "message": {"content": [{"type": "tool_result", "tool_use_id": "toolu_1", "content": "Command running in background with ID: b1"}]},
            "toolUseResult": {"backgroundTaskId": "b1", "backgroundOutputPath": "/tmp/t/b1.output"}});
        let started = seen_in(&result.to_string(), &mut uses);
        assert_eq!(
            started,
            [Seen::Started {
                id: "b1".into(),
                command: "nix run .#test".into(),
                description: "Run the tests".into(),
                output: "/tmp/t/b1.output".into(),
                at_ms: 1_796_860_621_818
            }]
        );
        let note = json!({"type": "queue-operation", "operation": "enqueue",
            "content": "<task-notification>\n<task-id>b1</task-id>\n<status>completed</status>\n</task-notification>"});
        let ended = seen_in(&note.to_string(), &mut uses);
        assert_eq!(ended, [Seen::Ended { id: "b1".into(), status: "completed".into() }]);
        assert!(seen_in(r#"{"type":"user","message":{"content":"hi"}}"#, &mut uses).is_empty());
        // a call moved to the background at its timeout, and a stop by TaskStop
        let call = json!({"type": "assistant", "message": {"content": [{"type": "tool_use", "id": "toolu_2", "name": "Bash",
            "input": {"command": "nix build", "description": "Build"}}]}});
        seen_in(&call.to_string(), &mut uses);
        let moved = json!({"type": "user", "message": {"content": [{"type": "tool_result", "tool_use_id": "toolu_2",
            "content": "Command did not complete within its 120s timeout and was moved to the background (ID: b2)."}]},
            "toolUseResult": {"backgroundTaskId": "b2"}});
        assert!(
            matches!(&seen_in(&moved.to_string(), &mut uses)[0], Seen::Started { command, .. } if command == "nix build")
        );
        let stop = json!({"type": "user", "message": {"content": [{"type": "tool_result",
            "content": "{\"message\":\"Successfully stopped task: b2 (nix build)\"}"}]}});
        assert_eq!(seen_in(&stop.to_string(), &mut uses), [Seen::Ended { id: "b2".into(), status: "stopped".into() }]);

        let (mut tasks, mut outputs) = (Vec::new(), HashMap::new());
        assert!(apply_seen(&mut tasks, &mut outputs, started[0].clone(), 1_796_860_000_000));
        assert_eq!((tasks[0].command.as_str(), tasks[0].status.as_str()), ("nix run .#test", "running"));
        assert_eq!(outputs["b1"], "/tmp/t/b1.output");
        assert!(apply_seen(&mut tasks, &mut outputs, ended[0].clone(), 0));
        assert_eq!(tasks[0].status, "completed");
        // a shell from before the session's process: ended with it
        let old = Seen::Started {
            id: "b0".into(),
            command: String::new(),
            description: String::new(),
            output: String::new(),
            at_ms: 5,
        };
        assert!(!apply_seen(&mut tasks, &mut outputs, old, 1_000));
    }

    #[test]
    fn a_shell_whose_output_file_no_process_holds_has_ended() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("b1.output");
        let mut child = std::process::Command::new("sh")
            .arg("-c")
            .arg(format!("exec 3>{}; sleep 5", file.display()))
            .spawn()
            .unwrap();
        std::thread::sleep(std::time::Duration::from_millis(300));
        assert_eq!(held_open(&file), Some(true));
        child.kill().unwrap();
        child.wait().unwrap();
        assert_eq!(held_open(&file), Some(false));
        let mut tasks = vec![BackgroundTask { id: "b1".into(), status: RUNNING.into(), ..Default::default() }];
        assert!(end_unheld(&mut tasks, &HashMap::from([("b1".to_string(), Some(false))]), 9));
        assert_eq!((tasks[0].status.as_str(), tasks[0].ended_ms), ("ended", 9));
        tasks[0].status = RUNNING.into();
        assert!(!end_unheld(&mut tasks, &HashMap::from([("b1".to_string(), None)]), 9), "unknown is not an end");
    }

    #[test]
    fn a_shells_output_file_comes_from_the_transcript_and_only_its_end_is_read() {
        let dir = tempfile::tempdir().unwrap();
        let out = dir.path().join("b1.output");
        std::fs::write(&out, "x".repeat(OUTPUT_MAX + 10) + "last").unwrap();
        let transcript = dir.path().join("s.jsonl");
        let line = json!({"type": "user", "toolUseResult": {"backgroundTaskId": "b1", "backgroundOutputPath": out}});
        std::fs::write(&transcript, format!("{{\"type\":\"user\"}}\n{line}\n")).unwrap();
        let path = output_file(&transcript, "b1").unwrap();
        assert_eq!(output_file(&transcript, "b2"), None);
        let (text, cut) = read_tail(Path::new(&path)).unwrap();
        assert!(cut && text.ends_with("last") && text.len() == OUTPUT_MAX);
        assert_eq!(tail("short"), ("short".to_string(), false));
        assert!(valid_id("b1840y4bv") && !valid_id("a; rm") && !valid_id(""));
    }
}
