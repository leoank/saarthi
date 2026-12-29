//! Where Pi keeps a session, and its lines: `sessions/--<directory>--/<id>.jsonl` in its directory, named so by us, as Pi goes on
//! with whatever file it is given; its own begin with the time. The lines are a tree, each with the id of the one it follows, and
//! what comes last in the file is where it goes on.

use std::path::{Path, PathBuf};

use serde_json::{Value, json};

use super::{Pi, facts};
use crate::fact::Fact;
use crate::{ParseState, Place, Record, Records, Restore};

/// Whether it is a session's id of ours, and not one that Pi or a person named.
fn is_ours(stem: &str) -> bool {
    stem.len() == 36
        && stem.bytes().enumerate().all(|(n, b)| match n {
            8 | 13 | 18 | 23 => b == b'-',
            _ => b.is_ascii_hexdigit(),
        })
}

impl Records for Pi {
    fn path(&self, config: &Path, cwd: &str, id: &str) -> PathBuf {
        let named: String =
            cwd.trim_start_matches('/').chars().map(|c| if "/\\:".contains(c) { '-' } else { c }).collect();
        config.join("sessions").join(format!("--{named}--")).join(format!("{id}.jsonl"))
    }

    fn all(&self, config: &Path) -> Vec<PathBuf> {
        let within = |dir: PathBuf| std::fs::read_dir(dir).into_iter().flatten().flatten().map(|e| e.path());
        let ours = |f: &PathBuf| {
            f.extension().is_some_and(|e| e == "jsonl") && f.file_stem().and_then(|s| s.to_str()).is_some_and(is_ours)
        };
        within(config.join("sessions")).flat_map(within).filter(ours).collect()
    }

    fn beside(&self, _: &Path) -> Option<PathBuf> {
        None
    }

    fn read<'a>(&self, raw: &'a str, main: bool) -> Option<Record<'a>> {
        let value: Value = serde_json::from_str(raw).ok()?;
        let kind = value["type"].as_str()?.to_string();
        // The first line has the session's id, and is written anew wherever the conversation goes.
        let id = if kind == "session" { String::new() } else { facts::said(&value["id"]) };
        let spoken = matches!(value["message"]["role"].as_str(), Some("user" | "assistant"));
        Some(Record { raw, value, kind, kept: !id.is_empty(), id, main, spoken })
    }

    fn facts(&self, record: &Record, state: &mut ParseState) -> Vec<Fact> {
        facts::facts(record, state)
    }

    fn cwd(&self, raw: &str) -> Option<String> {
        let v: Value = serde_json::from_str(raw).ok().filter(|v: &Value| v["type"] == "session")?;
        v["cwd"].as_str().map(str::to_string)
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

/// The lines go as they are, ids and all: Pi tells the model of the directory that it is in now by itself.
struct Restoring {
    to: Place,
    begun: bool,
    last: Option<String>,
}

impl Restore for Restoring {
    fn from(&mut self, _: &Place) {}

    fn line(&mut self, raw: &str) -> Option<String> {
        let record = Pi.read(raw, true)?;
        let begins = !std::mem::replace(&mut self.begun, true);
        // The hub has no first line, and a file here has another session's.
        let at = record.value["timestamp"].clone();
        let header =
            json!({"type": "session", "version": 3, "id": self.to.session, "timestamp": at, "cwd": self.to.cwd});
        if !record.kept {
            return begins.then(|| header.to_string());
        }
        self.last = Some(record.id);
        Some(if begins { format!("{header}\n{raw}") } else { raw.to_string() })
    }

    /// A call that it was cut off from Pi closes itself.
    fn notice(&mut self, ids: &mut dyn FnMut() -> String, at: &str, text: &str) -> Vec<String> {
        let id = ids()[..8].to_string();
        let line = json!({"type": "custom_message", "id": id, "parentId": self.last, "timestamp": at,
            "customType": facts::NOTICE, "content": text, "display": true});
        self.last = Some(id);
        vec![line.to_string()]
    }

    fn last(&self) -> Option<&str> {
        self.last.as_deref()
    }

    fn text(&self, text: &str) -> String {
        text.to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fact::{Body, Mark, Role, ToolKind, ToolStatus};

    fn entry(id: &str, after: &str, rest: Value) -> String {
        let mut v = json!({"type": "message", "id": id, "parentId": after, "timestamp": "2026-12-26T00:00:00Z"});
        v.as_object_mut().unwrap().extend(rest.as_object().unwrap().clone());
        v.to_string()
    }

    fn read(lines: &[String]) -> Vec<Body> {
        let mut st = ParseState::default();
        lines.iter().flat_map(|l| Pi.facts(&Pi.read(l, true).unwrap(), &mut st)).map(|f| f.body).collect()
    }

    #[test]
    fn a_template_and_a_skill_are_shown_as_they_were_typed() {
        let typed = |id: &str, after: &str, text: &str, at: u64| {
            json!({"type": "custom", "customType": "saarthi:typed", "id": id, "parentId": after, "timestamp": "2026-12-29T00:00:00Z",
                "data": {"text": text, "at": at}})
            .to_string()
        };
        let user = |id: &str, after: &str, text: &str, at: u64| {
            entry(
                id,
                after,
                json!({"message": {"role": "user", "content": [{"type": "text", "text": text}], "timestamp": at}}),
            )
        };
        let all = read(&[
            typed("b", "a", "/greet Ada", 5),
            user("c", "b", "Greet Ada, and be brief.", 5),
            user("d", "c", "and this", 6),
            // One that was never written down, as Pi was killed, and what was said after it.
            typed("e", "d", "/skill:mine", 7),
            user("f", "e", "go on", 8),
            user("g", "f", "/skill:mine", 9),
        ]);
        let said: Vec<_> =
            all.iter().filter_map(|b| if let Body::Item(i) = b { Some(i.text.as_str()) } else { None }).collect();
        assert_eq!(said, ["/greet Ada", "and this", "go on", "/skill:mine"]);
        let after: Vec<_> = all
            .iter()
            .filter_map(|b| if let Body::Mark(Mark::Prompt { after, .. }) = b { Some(after.as_str()) } else { None })
            .collect();
        assert_eq!(after, ["a", "c", "e", "f"], "what it follows is what came before both");
    }

    #[test]
    fn a_turn_s_lines_are_items_usage_and_marks() {
        let user = |id: &str, after: &str, text: &str| {
            entry(id, after, json!({"message": {"role": "user", "content": [{"type": "text", "text": text}]}}))
        };
        let call = json!({"message": {"role": "assistant", "model": "claude-x", "responseId": "msg_1", "thinkingLevel": "high",
            "content": [{"type": "thinking", "thinking": "hm"}, {"type": "text", "text": "I edit"},
                {"type": "toolCall", "id": "t1", "name": "edit",
                 "arguments": {"path": "b.txt", "edits": [{"oldText": "two", "newText": "2"}]}}],
            "usage": {"input": 100, "output": 9, "cacheRead": 7, "cacheWrite": 3, "totalTokens": 119}, "stopReason": "toolUse"}});
        let result = json!({"message": {"role": "toolResult", "toolCallId": "t1", "toolName": "edit", "isError": false,
            "content": [{"type": "text", "text": "ok"}], "details": {"patch": "-two\n+2\n"}}});
        let end = json!({"type": "custom", "customType": "saarthi:turn", "data": {"aborted": false}});
        let all = read(&[
            json!({"type": "session", "id": "s", "cwd": "/w"}).to_string(),
            user("a", "", "go"),
            entry("b", "a", call),
            entry("c", "b", result),
            user("d", "c", "and this"),
            entry("e", "d", end),
            user("f", "e", "next"),
        ]);
        let items: Vec<_> = all.iter().filter_map(|b| if let Body::Item(i) = b { Some(i) } else { None }).collect();
        let roles: Vec<_> = items.iter().map(|i| i.role).collect();
        use Role::*;
        assert_eq!(roles, [User, Thinking, Assistant, Tool, Tool, User, User]);
        assert_eq!(
            items.iter().map(|i| i.joined).collect::<Vec<_>>(),
            [false, false, false, false, false, true, false]
        );
        let (made, came) = (items[3].tool.as_ref().unwrap(), items[4].tool.as_ref().unwrap());
        assert_eq!((made.kind, made.name.as_str(), made.input.as_str()), (ToolKind::Edit, "edit", "b.txt"));
        assert_eq!(made.detail.as_deref(), Some("- two\n+ 2"));
        assert_eq!((came.status, came.output.as_deref(), &items[3].id), (ToolStatus::Ok, Some("ok"), &items[4].id));
        assert!(came.diff.as_ref().unwrap().contains("+2"));
        let used = all.iter().find_map(|b| if let Body::Usage(u) = b { Some(u) } else { None }).unwrap();
        assert_eq!((used.message.as_str(), used.input, used.cache_read, used.tool_uses), ("msg_1", 100, 7, 1));
        let ends = all.iter().filter(|b| matches!(b, Body::Mark(Mark::End { .. }))).count();
        let asked = all.iter().filter(|b| matches!(b, Body::Mark(Mark::Prompt { .. }))).count();
        assert_eq!((ends, asked), (1, 3));
    }

    /// Pi does not say by which model it compacted.
    #[test]
    fn a_compaction_is_the_session_s_models() {
        let compacts = |id: &str| {
            json!({"type": "compaction", "id": id, "summary": "s", "timestamp": "t", "usage": {"input": 5}}).to_string()
        };
        let model = json!({"type": "model_change", "id": "a", "provider": "p", "modelId": "m"}).to_string();
        let reply = entry(
            "b",
            "a",
            json!({"message": {"role": "assistant", "provider": "q", "model": "n",
            "content": [], "usage": {"totalTokens": 1}}}),
        );
        let all = read(&[compacts("0"), model, compacts("1"), reply, compacts("2")]);
        let used = all.iter().filter_map(|b| if let Body::Usage(u) = b { Some(u.model.as_str()) } else { None });
        assert_eq!(used.collect::<Vec<_>>(), ["unknown", "p/m", "q/n", "q/n"]);
    }

    #[test]
    fn a_held_call_is_told_of_with_all_that_it_is_given() {
        let c = facts::asks("bash", &json!({"command": "ls\nrm x", "timeout": 5, "later": true}));
        assert_eq!(
            (c.what.as_str(), c.timeout_ms, c.others),
            ("ls\nrm x", Some(5000), vec![("later".into(), "true".into())])
        );
        let edit = json!({"oldText": "x\n", "newText": "y\n"});
        let c = facts::asks("edit", &json!({"path": "a", "edits": [edit, edit]}));
        assert_eq!((c.what.as_str(), c.change.as_deref()), ("a", Some("- x\n+ y\n- x\n+ y")));
        assert!(c.others.is_empty());
        // One that is odd is shown as it is, and none of the others in its place.
        let c = facts::asks("edit", &json!({"path": "a", "edits": [edit, {"oldText": "x", "newText": 1}]}));
        assert!(c.change.is_none() && c.others[0].0 == "edits" && c.others[0].1.contains(r#""newText":1"#));
        let c = facts::asks("mcp__notes__add", &json!({"text": "x"}));
        assert_eq!((c.what.as_str(), c.others), ("", vec![("text".into(), "x".into())]));
    }

    #[test]
    fn a_conversation_is_written_under_another_id_and_directory_and_told_so() {
        let to = Place { session: "new".into(), cwd: "/there".into(), ..Default::default() };
        let lines =
            [entry("a", "", json!({"message": {"role": "user", "content": "hi /w/x"}})), entry("b", "a", json!({}))];
        let header = json!({"type": "session", "version": 3, "id": "old", "timestamp": "t", "cwd": "/w"}).to_string();
        // The hub's copy, which has no first line, and a file's own.
        for own in [false, true] {
            let mut r = Pi.restore(to.clone());
            let from = own.then(|| header.clone()).into_iter().chain(lines.clone());
            let mut out: Vec<String> = from.filter_map(|l| r.line(&l)).collect();
            out.extend(r.notice(&mut || "0123456789".into(), "2026-12-26T00:00:01Z", "you are elsewhere"));
            let out: Vec<Value> = out.join("\n").lines().map(|l| serde_json::from_str(l).unwrap()).collect();
            assert_eq!(out.len(), 4);
            assert_eq!((&out[0]["id"], &out[0]["cwd"]), (&json!("new"), &json!("/there")));
            assert_eq!(out[1]["message"]["content"], "hi /w/x");
            assert_eq!((&out[3]["parentId"], r.last()), (&json!("b"), Some("01234567")));
        }
    }

    #[test]
    fn its_file_is_in_the_folder_that_pi_has_for_the_directory() {
        let p = Pi.path(Path::new("/h/.pi/agent"), "/Users/me/a.b", "x");
        assert_eq!(p, Path::new("/h/.pi/agent/sessions/--Users-me-a.b--/x.jsonl"));
        assert!(is_ours("0a1b2c3d-4e5f-4789-8abc-def012345678") && !is_ours("2026-12-25T13-52-34-469Z_01a2ad79-8ea4"));
    }
}
