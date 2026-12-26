//! The shells a session runs in the background (EXP-20261209-m72qv9): one list for each session, kept
//! from whatever its harness says of them ([`TaskNews`]), and the output file each writes to.

use std::collections::HashMap;
use std::io::{Read, Seek, SeekFrom};
use std::path::Path;

use saarthi_harness::fact::{Body, Task, TaskNews};
use saarthi_harness::{ParseState, Records};
use saarthi_proto::event::v1::BackgroundTask;

/// How many ended shells a session keeps listed beside its running ones.
const ENDED_KEPT: usize = 10;
/// The most of a shell's output a client is sent: its end.
pub const OUTPUT_MAX: usize = 64 * 1024;

const RUNNING: &str = "running";
/// A shell no longer listed as running, its end not reported: a terminal session's hooks
/// list the running ones only.
const ENDED: &str = "ended";

fn find<'a>(tasks: &'a mut Vec<BackgroundTask>, id: &str) -> &'a mut BackgroundTask {
    match tasks.iter().position(|t| t.id == id) {
        Some(i) => &mut tasks[i],
        None => {
            tasks.push(BackgroundTask { id: id.to_string(), status: RUNNING.into(), ..Default::default() });
            tasks.last_mut().unwrap()
        }
    }
}

/// Sets what the source names and leaves the rest as it was; a start it does not know is when it
/// was first heard of.
fn fill(t: &mut BackgroundTask, said: Task, now: i64) {
    for (to, from) in [(&mut t.kind, said.kind), (&mut t.description, said.description), (&mut t.command, said.command)]
    {
        if !from.is_empty() {
            *to = from;
        }
    }
    if t.started_ms == 0 {
        t.started_ms = if said.started_ms > 0 { said.started_ms } else { now };
    }
}

fn end(t: &mut BackgroundTask, status: &str, ended_ms: i64) {
    t.status = status.to_string();
    if t.ended_ms == 0 {
        t.ended_ms = ended_ms;
    }
}

/// Applies news of them; whether the list changed. A task started before the session's current process
/// (`since_ms`) was ended with it, unreported.
pub fn apply(
    tasks: &mut Vec<BackgroundTask>,
    outputs: &mut HashMap<String, String>,
    news: TaskNews,
    now: i64,
    since_ms: i64,
) -> bool {
    let before = tasks.clone();
    match news {
        TaskNews::Started(t) if t.started_ms > 0 && t.started_ms < since_ms => return false,
        TaskNews::Started(t) => fill(find(tasks, &t.id), t, now),
        // One the node does not know is an earlier process's.
        TaskNews::Ended { id, status, at_ms } => {
            if let Some(t) = tasks.iter_mut().find(|t| t.id == id) {
                end(t, &status, at_ms.unwrap_or(now));
            }
        }
        TaskNews::Output { id, path } => {
            outputs.insert(id, path);
        }
        // Each listed is running, unless its end was already heard; each running one left out has ended.
        TaskNews::Running(listed) => {
            let over = |t: &BackgroundTask| t.status == RUNNING && !listed.iter().any(|l| l.id == t.id);
            tasks.iter_mut().filter(|t| over(t)).for_each(|t| end(t, ENDED, now));
            for t in listed {
                fill(find(tasks, &t.id), t, now);
            }
        }
    }
    trim(tasks);
    *tasks != before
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

/// The output file of a background shell, as a session's records name it.
pub fn output_file(records: &dyn Records, file: &Path, task_id: &str) -> Option<String> {
    let text = std::io::read_to_string(crate::containment::open(file).ok()?).ok()?;
    let mut state = ParseState::default();
    let lines = text.lines().filter(|l| l.contains(task_id)).filter_map(|l| records.read(l, true));
    lines.flat_map(|r| records.facts(&r, &mut state)).find_map(|f| match f.body {
        Body::Task(TaskNews::Output { id, path }) if id == task_id => Some(path),
        _ => None,
    })
}

/// The end of a file, at most OUTPUT_MAX bytes, and whether more came before it.
pub fn read_tail(path: &Path) -> Result<(String, bool), String> {
    let mut f = crate::containment::open(path).map_err(|e| format!("its output: {e}"))?;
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

/// A background shell's id as a harness makes them; anything else is refused before it is
/// put in a prompt or a request.
pub fn valid_id(id: &str) -> bool {
    !id.is_empty() && id.len() <= 64 && id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

#[cfg(test)]
mod tests {
    use super::*;

    fn task(id: &str, description: &str, command: &str, started_ms: i64) -> Task {
        let s = str::to_string;
        Task { id: s(id), kind: "shell".into(), description: s(description), command: s(command), started_ms }
    }

    fn ended(id: &str, status: &str, at_ms: Option<i64>) -> TaskNews {
        TaskNews::Ended { id: id.into(), status: status.into(), at_ms }
    }

    #[test]
    fn a_shell_is_listed_as_its_sources_tell_of_it_and_its_first_end_is_when_it_ended() {
        let (mut tasks, mut outputs) = (Vec::new(), HashMap::new());
        let mut hear = |news, now| (apply(&mut tasks, &mut outputs, news, now, 0), tasks.clone(), outputs.clone());
        assert!(hear(TaskNews::Running(vec![task("b1", "ticks", "", 1000)]), 1500).0);
        let (changed, tasks, _) = hear(TaskNews::Started(task("b1", "", "tick", 0)), 1600);
        assert!(changed && tasks.len() == 1);
        let t = &tasks[0];
        assert_eq!((t.description.as_str(), t.command.as_str(), t.started_ms), ("ticks", "tick", 1000));
        hear(ended("b1", "killed", Some(2000)), 2100);
        hear(ended("b1", "stopped", None), 2200);
        hear(TaskNews::Output { id: "b1".into(), path: "/tmp/b1.output".into() }, 2200);
        let (changed, tasks, outputs) = hear(TaskNews::Running(Vec::new()), 2300);
        assert!(!changed);
        assert_eq!((tasks[0].status.as_str(), tasks[0].ended_ms), ("stopped", 2000));
        assert_eq!(outputs["b1"], "/tmp/b1.output");
        assert!(!hear(ended("b9", "stopped", None), 2400).0, "one it never knew");
    }

    #[test]
    fn one_a_list_leaves_out_has_ended_and_the_latest_ten_stay() {
        let mut tasks = Vec::new();
        let mut list = |ids: &[&str], now| {
            let running = TaskNews::Running(ids.iter().map(|id| task(id, "d", &format!("run {id}"), 0)).collect());
            apply(&mut tasks, &mut HashMap::new(), running, now, 0);
            tasks.clone()
        };
        assert!(list(&["a", "b"], 100).iter().all(|t| t.status == RUNNING && t.started_ms == 100));
        let tasks = list(&["b"], 200);
        assert_eq!((tasks[0].status.as_str(), tasks[0].ended_ms, tasks[1].status.as_str()), (ENDED, 200, RUNNING));
        for i in 0..15 {
            list(&[&format!("x{i}")], 300 + i);
        }
        let tasks = list(&["x14"], 400);
        assert_eq!(tasks.iter().filter(|t| t.status == ENDED).count(), ENDED_KEPT);
        assert_eq!(tasks.last().unwrap().id, "x14");
    }

    #[test]
    fn one_from_before_the_sessions_process_ended_with_it() {
        let (mut tasks, mut outputs) = (Vec::new(), HashMap::new());
        assert!(!apply(&mut tasks, &mut outputs, TaskNews::Started(task("b0", "", "", 5)), 2_000, 1_000));
        assert!(tasks.is_empty());
        assert!(apply(&mut tasks, &mut outputs, TaskNews::Started(task("b1", "", "", 1_500)), 2_000, 1_000));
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
        use saarthi_harness::claude::Claude;
        let dir = tempfile::tempdir().unwrap();
        let out = dir.path().join("b1.output");
        std::fs::write(&out, "x".repeat(OUTPUT_MAX + 10) + "last").unwrap();
        let transcript = dir.path().join("s.jsonl");
        let line = serde_json::json!({"type": "user", "toolUseResult": {"backgroundTaskId": "b1", "backgroundOutputPath": out}});
        std::fs::write(&transcript, format!("{{\"type\":\"user\"}}\n{line}\n")).unwrap();
        let path = output_file(&Claude, &transcript, "b1").unwrap();
        assert_eq!(output_file(&Claude, &transcript, "b2"), None);
        let (text, cut) = read_tail(Path::new(&path)).unwrap();
        assert!(cut && text.ends_with("last") && text.len() == OUTPUT_MAX);
        assert_eq!(tail("short"), ("short".to_string(), false));
        assert!(valid_id("b1840y4bv") && !valid_id("a; rm") && !valid_id(""));
    }
}
