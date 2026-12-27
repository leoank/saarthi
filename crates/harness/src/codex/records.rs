//! What Codex writes down of a thread, in the file that we begin for it: `sessions/saarthi/<id>.jsonl` in its directory, as it goes
//! on with whatever file it is given; its own are named after the time. What a model is sent (`response_item`) is there
//! beside what happened (`event_msg`).

use std::path::{Path, PathBuf};

use serde_json::{Value, json};

use super::{Codex, TRIED, stream};
use crate::claude::facts as common;
use crate::fact::{Body, Call, Fact, Item, Mark, Reason, Role, Tool, ToolStatus, Usage};
use crate::{ParseState, Place, Record, Records, Restore};

/// How much of a result is shown.
const RESULT_CHARS: usize = 4000;

/// The lines have no names of their own: the time is in each, so what is written of two is never the same.
fn name(raw: &str) -> String {
    let hash = raw.bytes().fold(0xcbf2_9ce4_8422_2325_u64, |h, b| (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3));
    format!("{hash:016x}")
}

impl Records for Codex {
    fn path(&self, config: &Path, _: &str, id: &str) -> PathBuf {
        config.join("sessions/saarthi").join(format!("{id}.jsonl"))
    }

    fn all(&self, config: &Path) -> Vec<PathBuf> {
        let within =
            std::fs::read_dir(config.join("sessions/saarthi")).into_iter().flatten().flatten().map(|e| e.path());
        within.filter(|f| f.extension().is_some_and(|e| e == "jsonl")).collect()
    }

    fn beside(&self, _: &Path) -> Option<PathBuf> {
        None
    }

    fn read<'a>(&self, raw: &'a str, main: bool) -> Option<Record<'a>> {
        let value: Value = serde_json::from_str(raw).ok()?;
        let (kind, of) = (value["type"].as_str()?, value["payload"]["type"].as_str());
        let kind = of.map_or(kind.to_string(), |of| format!("{kind}/{of}"));
        let spoken = matches!(kind.as_str(), "event_msg/user_message" | "event_msg/agent_message");
        // The first line has the session's id, and is written anew wherever the conversation goes.
        Some(Record { raw, id: name(raw), kept: kind != "session_meta", kind, value, main, spoken })
    }

    fn facts(&self, record: &Record, state: &mut ParseState) -> Vec<Fact> {
        let time_ms = common::written(&record.value);
        facts(record, state).into_iter().map(|body| Fact { time_ms, body }).collect()
    }

    fn is(&self, raw: &str, id: &str) -> bool {
        name(raw) == id
    }

    fn cwd(&self, raw: &str) -> Option<String> {
        let v: Value = serde_json::from_str(raw).ok().filter(|v: &Value| v["type"] == "session_meta")?;
        v["payload"]["cwd"].as_str().map(str::to_string)
    }

    fn memory(&self, _: &Path, _: &Path) -> Option<PathBuf> {
        None
    }

    fn project(&self, _: &str) -> Option<String> {
        None
    }

    fn restore(&self, to: Place) -> Box<dyn Restore> {
        Box::new(Restoring { to, begun: false, last: None })
    }
}

/// The lines go as they are: Codex tells the model of the directory that it is in now by itself.
struct Restoring {
    to: Place,
    begun: bool,
    last: Option<String>,
}

impl Restore for Restoring {
    fn from(&mut self, _: &Place) {}

    fn line(&mut self, raw: &str) -> Option<String> {
        let record = Codex.read(raw, true)?;
        let begins = !std::mem::replace(&mut self.begun, true);
        // The hub has no first line, and a file here has another session's.
        let at = &record.value["timestamp"];
        let header = json!({"timestamp": at, "type": "session_meta", "payload": {"id": self.to.session, "timestamp": at,
            "cwd": self.to.cwd, "originator": "saarthi", "cli_version": TRIED, "source": "vscode"}});
        if !record.kept {
            return begins.then(|| header.to_string());
        }
        self.last = Some(record.id);
        Some(if begins { format!("{header}\n{raw}") } else { raw.to_string() })
    }

    /// Told to the model as its developer, and to a person by a line that Codex passes over.
    fn notice(&mut self, _: &mut dyn FnMut() -> String, at: &str, text: &str) -> Vec<String> {
        let told = json!({"timestamp": at, "type": "response_item", "payload": {"type": "message", "role": "developer",
            "content": [{"type": "input_text", "text": format!("{NOTICE}{text}")}]}});
        let lines = vec![told.to_string()];
        self.last = lines.last().map(|l| name(l));
        lines
    }

    fn last(&self) -> Option<&str> {
        self.last.as_deref()
    }

    fn text(&self, text: &str) -> String {
        text.to_string()
    }
}

/// What a fork's word on where it goes on begins with, by which it is told apart from what else a developer says.
const NOTICE: &str = "<saarthi>\n";

fn text(v: &Value) -> String {
    v.as_str().unwrap_or_default().to_string()
}

/// The lines that a change takes away and puts there, of one of Codex's for a file: a whole text, or a unified diff.
fn lines(kind: &str, diff: &str) -> String {
    match kind {
        "add" => common::diff("", diff),
        "delete" => common::diff(diff, ""),
        _ => {
            let change = |l: &str| match l.split_at_checked(1) {
                Some(("+", rest)) => Some(format!("+ {rest}")),
                Some(("-", rest)) => Some(format!("- {rest}")),
                _ => None,
            };
            diff.lines().filter_map(change).collect::<Vec<_>>().join("\n")
        }
    }
}

/// Of each file of a patch its name, where it goes to, and its change; `None` where one is not as Codex has them.
fn changes(input: &Value) -> Option<Vec<(String, String)>> {
    let each = input["changes"].as_array()?.iter().map(|c| {
        let (path, kind) = (c["path"].as_str()?, c["kind"]["type"].as_str()?);
        let to = c["kind"]["move_path"].as_str().map(|to| format!(" → {to}")).unwrap_or_default();
        let gone = if kind == "delete" { " (deleted)" } else { "" };
        Some((format!("{path}{to}{gone}"), lines(kind, c["diff"].as_str()?)))
    });
    each.collect::<Option<Vec<_>>>().filter(|c| !c.is_empty())
}

/// The files that the text of a patch names, and the lines that it takes away and puts there.
fn patched(patch: &str) -> (String, String) {
    let named = ["*** Add File: ", "*** Update File: ", "*** Delete File: "];
    let files = patch.lines().filter_map(|l| named.iter().find_map(|n| l.strip_prefix(n)));
    (files.collect::<Vec<_>>().join(", "), lines("update", patch))
}

pub(super) fn shown(tool: &str, input: &Value) -> Tool {
    let mut shown = match tool {
        "exec_command" => {
            let command = if input["cmd"].is_string() { &input["cmd"] } else { &input["command"] };
            common::shown("Bash", &json!({"command": command}))
        }
        "apply_patch" => {
            let (files, change) = match (changes(input), input.as_str()) {
                (Some(all), _) => {
                    let (files, change): (Vec<_>, Vec<_>) = all.into_iter().unzip();
                    (files.join(", "), change.join("\n"))
                }
                (None, patch) => patched(patch.unwrap_or_default()),
            };
            let mut shown = common::shown("Edit", &json!({"file_path": files}));
            shown.detail = Some(change).filter(|c| !c.is_empty());
            shown
        }
        other => return common::shown(other, input),
    };
    shown.name = tool.into();
    shown
}

/// All of a call for whoever is to allow it.
pub(super) fn asks(tool: &str, input: &Value) -> Call {
    match (tool, changes(input)) {
        ("exec_command", _) => Call::of(input, "command", &[], "reason"),
        ("apply_patch", Some(all)) => {
            let (files, change): (Vec<_>, Vec<_>) = all.into_iter().unzip();
            let mut call = Call::of(input, "", &["changes"], "reason");
            (call.what, call.change) = (files.join(", "), Some(change.join("\n")));
            call
        }
        _ => Call::of(input, "", &[], "reason"),
    }
}

/// Whether what a call came to is that it failed, by the words that Codex has for it.
fn is_failed(output: &str) -> bool {
    output.starts_with("exec_command failed")
        || output.starts_with("patch rejected")
        || output.starts_with("apply_patch verification failed")
        || output.lines().take(6).any(|l| {
            let code = l.strip_prefix("Process exited with code ").or(l.strip_prefix("Exit code: "));
            code.is_some_and(|c| c.trim() != "0")
        })
}

fn facts(r: &Record, st: &mut ParseState) -> Vec<Body> {
    let p = &r.value["payload"];
    let item = |id: String, role, text: String| Item { id, role, text, ..Default::default() };
    match r.kind.as_str() {
        "event_msg/user_message" => {
            // In a turn that is not over it was sent to the agent at work, and is of that turn.
            let joined = std::mem::replace(&mut st.begun, true);
            let pictures = ["images", "local_images"].map(|k| p[k].as_array().map_or(0, Vec::len)).iter().sum();
            let said = std::iter::once(text(&p["message"])).chain(std::iter::repeat_n("[image]".into(), pictures));
            let said = said.filter(|t| !t.is_empty()).collect::<Vec<_>>().join("\n");
            vec![
                Body::Item(Item { joined, ..item(r.id.clone(), Role::User, said) }),
                Body::Mark(Mark::Prompt { id: r.id.clone(), after: String::new() }),
            ]
        }
        "event_msg/agent_message" => {
            st.begun = true;
            let said = text(&p["message"]);
            // Whether it had no more to say only the turn's end tells.
            let mark = Mark::Answer { record: r.id.clone(), text: said.clone(), finished: false };
            vec![Body::Item(item(r.id.clone(), Role::Assistant, said)), Body::Mark(mark)]
        }
        "event_msg/agent_reasoning" => vec![Body::Item(item(r.id.clone(), Role::Thinking, text(&p["text"])))],
        "response_item/function_call" | "response_item/custom_tool_call" => {
            let given = match &p["input"] {
                Value::Null => serde_json::from_str(p["arguments"].as_str().unwrap_or_default()).unwrap_or_default(),
                patch => patch.clone(),
            };
            let name = [&p["namespace"], &p["name"]].iter().filter_map(|n| n.as_str()).collect::<Vec<_>>().join("::");
            let tool = Some(Box::new(shown(&name, &given)));
            vec![Body::Item(Item { tool, ..item(text(&p["call_id"]), Role::Tool, String::new()) })]
        }
        "response_item/function_call_output" | "response_item/custom_tool_call_output" => {
            let output = common::result_text(&p["output"]);
            let status = if is_failed(&output) { ToolStatus::Failed } else { ToolStatus::Ok };
            let output = Some(common::clip(&output, RESULT_CHARS));
            let tool = Some(Box::new(Tool { status, output, ..Default::default() }));
            vec![Body::Item(Item { tool, ..item(text(&p["call_id"]), Role::Tool, String::new()) })]
        }
        "response_item/message" if p["role"] == "developer" => {
            let said = p["content"][0]["text"].as_str().and_then(|t| t.strip_prefix(NOTICE));
            said.map(|t| Body::Item(item(r.id.clone(), Role::Notice, t.into()))).into_iter().collect()
        }
        "compacted" => vec![Body::Item(item(r.id.clone(), Role::Summary, text(&p["message"])))],
        "turn_context" => {
            let named = |k: &str| p[k].as_str().map(str::to_string);
            vec![Body::Model { id: named("model"), effort: named("effort") }]
        }
        "token_usage_record" => {
            let u = |k: &str| p["usage"][k].as_u64().unwrap_or(0);
            let (read, write) = (u("cached_input_tokens"), u("cache_write_input_tokens"));
            vec![Body::Usage(Usage {
                message: text(&p["response_id"]),
                model: text(&p["model"]),
                input: u("input_tokens").saturating_sub(read + write),
                output: u("output_tokens"),
                cache_read: read,
                cache_write: write,
                ..Default::default()
            })]
        }
        "event_msg/task_complete" | "event_msg/turn_aborted" => {
            st.begun = false;
            let (reason, reply) = match (r.kind.as_str(), &p["error"]) {
                ("event_msg/turn_aborted", _) => (Reason::Interrupted, None),
                (_, Value::Null) => (Reason::Done, p["last_agent_message"].as_str().map(str::to_string)),
                (_, e) => (Reason::Error, Some(stream::error(e))),
            };
            vec![Body::Mark(Mark::End { reason, reply, duration_ms: p["duration_ms"].as_u64() })]
        }
        _ => Vec::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fact::ToolKind;

    fn line(kind: &str, payload: Value) -> String {
        json!({"timestamp": "2026-12-27T04:12:43.940Z", "type": kind, "payload": payload}).to_string()
    }

    fn read(lines: &[String]) -> Vec<Body> {
        let mut st = ParseState::default();
        lines.iter().flat_map(|l| Codex.facts(&Codex.read(l, true).unwrap(), &mut st)).map(|f| f.body).collect()
    }

    /// Lines as 0.180.0 writes them.
    #[test]
    fn a_turn_s_lines_are_items_usage_and_marks() {
        let patch = "*** Begin Patch\n*** Update File: a.txt\n@@\n one\n-two\n+2\n*** End Patch\n";
        let all = read(&[
            line("session_meta", json!({"id": "s", "cwd": "/w"})),
            line("event_msg", json!({"type": "task_started", "turn_id": "t"})),
            line("turn_context", json!({"model": "gpt-x", "effort": "high", "cwd": "/w"})),
            line(
                "response_item",
                json!({"type": "message", "role": "user", "content": [{"type": "input_text", "text": "go"}]}),
            ),
            line("event_msg", json!({"type": "user_message", "message": "go", "images": [], "local_images": []})),
            line(
                "response_item",
                json!({"type": "function_call", "name": "exec_command", "arguments": "{\"cmd\": \"ls; exit 3\"}", "call_id": "c1"}),
            ),
            line(
                "response_item",
                json!({"type": "custom_tool_call", "name": "apply_patch", "input": patch, "call_id": "c2"}),
            ),
            line(
                "token_usage_record",
                json!({"response_id": "r1", "model": "gpt-x",
                "usage": {"input_tokens": 400, "cached_input_tokens": 300, "cache_write_input_tokens": 0, "output_tokens": 30}}),
            ),
            line(
                "response_item",
                json!({"type": "function_call_output", "call_id": "c1",
                "output": "Chunk ID: 7\nWall time: 0.0 seconds\nProcess exited with code 3\nOriginal token count: 2\nOutput:\na.txt\n"}),
            ),
            line(
                "response_item",
                json!({"type": "custom_tool_call_output", "call_id": "c2", "output": "Exit code: 0\nWall time: 0 seconds\nOutput:\nSuccess."}),
            ),
            line("event_msg", json!({"type": "user_message", "message": "and this"})),
            line("event_msg", json!({"type": "agent_message", "message": "did it"})),
            line("event_msg", json!({"type": "task_complete", "last_agent_message": "did it", "duration_ms": 47})),
            line("event_msg", json!({"type": "user_message", "message": "again"})),
            line(
                "event_msg",
                json!({"type": "task_complete", "last_agent_message": null, "error": {"message": "{\"error\": {\"message\": \"no\"}}"}}),
            ),
        ]);
        let items: Vec<_> = all.iter().filter_map(|b| if let Body::Item(i) = b { Some(i) } else { None }).collect();
        use Role::*;
        assert_eq!(
            items.iter().map(|i| i.role).collect::<Vec<_>>(),
            [User, Tool, Tool, Tool, Tool, User, Assistant, User]
        );
        assert_eq!(items.iter().filter(|i| i.joined).map(|i| i.text.as_str()).collect::<Vec<_>>(), ["and this"]);
        let tool = |n: usize| items[n].tool.as_ref().unwrap();
        assert_eq!(
            (tool(1).kind, tool(1).name.as_str(), tool(1).input.as_str()),
            (ToolKind::Shell, "exec_command", "ls; exit 3")
        );
        assert_eq!(
            (tool(2).kind, tool(2).input.as_str(), tool(2).detail.as_deref()),
            (ToolKind::Edit, "a.txt", Some("- two\n+ 2"))
        );
        assert_eq!((tool(3).status, tool(4).status), (ToolStatus::Failed, ToolStatus::Ok));
        let used = all.iter().find_map(|b| if let Body::Usage(u) = b { Some(u) } else { None }).unwrap();
        assert_eq!((used.message.as_str(), used.input, used.cache_read, used.output), ("r1", 100, 300, 30));
        let ends: Vec<_> = all
            .iter()
            .filter_map(|b| {
                if let Body::Mark(Mark::End { reason, reply, .. }) = b {
                    Some((*reason, reply.as_deref()))
                } else {
                    None
                }
            })
            .collect();
        assert_eq!(ends, [(Reason::Done, Some("did it")), (Reason::Error, Some("no"))]);
        assert!(
            all.iter()
                .any(|b| matches!(b, Body::Model { id: Some(m), effort: Some(e) } if m == "gpt-x" && e == "high"))
        );
    }

    #[test]
    fn a_held_call_is_told_of_with_all_that_it_is_given() {
        let c = asks("exec_command", &json!({"command": "ls\nrm x", "cwd": "/w", "reason": "to see"}));
        assert_eq!(
            (c.what.as_str(), c.about.as_str(), c.others),
            ("ls\nrm x", "to see", vec![("cwd".into(), "/w".into())])
        );
        let of = |kind: Value, path: &str, diff: &str| json!({"path": path, "kind": kind, "diff": diff});
        let all = json!({"changes": [of(json!({"type": "add"}), "/w/b", "new\n"), of(json!({"type": "delete"}), "/w/c", "old\n"),
            of(json!({"type": "update", "move_path": "/w/d"}), "/w/a", "@@ -1,2 +1,2 @@\n one\n-two\n+2\n")]});
        let c = asks("apply_patch", &all);
        assert_eq!(c.what, "/w/b, /w/c (deleted), /w/a → /w/d");
        assert_eq!(c.change.as_deref(), Some("+ new\n- old\n- two\n+ 2"));
        assert!(c.others.is_empty());
        // One that is odd is shown as it is.
        let c = asks("apply_patch", &json!({"changes": [{"path": "/w/a", "kind": {"type": "update"}, "diff": 1}]}));
        assert!(c.change.is_none() && c.others[0].1.contains(r#""diff":1"#));
    }

    #[test]
    fn a_conversation_is_written_under_another_id_and_directory_and_told_so() {
        let to = Place { session: "new".into(), cwd: "/there".into(), ..Default::default() };
        let header = line("session_meta", json!({"id": "old", "cwd": "/w"}));
        let lines = [
            line("event_msg", json!({"type": "user_message", "message": "hi"})),
            line("compacted", json!({"message": "m"})),
        ];
        // The hub's copy, which has no first line, and a file's own.
        for own in [false, true] {
            let mut r = Codex.restore(to.clone());
            let from = own.then(|| header.clone()).into_iter().chain(lines.clone());
            let mut out: Vec<String> = from.filter_map(|l| r.line(&l)).collect();
            out.extend(r.notice(&mut String::new, "2026-12-27T00:00:01Z", "you are elsewhere"));
            let out: Vec<String> = out.join("\n").lines().map(str::to_string).collect();
            assert_eq!(out.len(), 4);
            assert_eq!((Codex.cwd(&out[0]).as_deref(), &out[1]), (Some("/there"), &lines[0]));
            assert!(out[0].contains(r#""id":"new""#));
            let last = Codex.read(&out[3], true).unwrap();
            assert_eq!(r.last(), Some(last.id.as_str()));
            let told = read(&out[3..]);
            assert!(matches!(&told[..], [Body::Item(i)] if i.role == Role::Notice && i.text == "you are elsewhere"));
        }
    }
}
