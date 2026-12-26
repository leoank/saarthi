//! Claude Code's hooks (EXP-20261016-rq1401): what each says, and the one that is answered.

use std::path::{Path, PathBuf};

use serde_json::{Value, json};

use super::Claude;
use super::{agents, registry, tasks};
use crate::fact::{Body, Fact, Item, Made, Mark, Reason, Role, Tool};
use crate::{Decision, Files, Found, Gate, HookEndpoint, HookEvent, Letter, Observer, Question};

/// The events asked for, in the order Claude Code documents them. `StopFailure` is the only hook of a turn
/// the API refused ([[EXP-20261224-j0e9jr]]).
pub const EVENTS: [&str; 10] = [
    "SessionStart",
    "UserPromptSubmit",
    "PreToolUse",
    "PermissionRequest",
    "PostToolUse",
    "Notification",
    "Stop",
    "StopFailure",
    "SubagentStop",
    "SessionEnd",
];

/// Its tool for putting questions to the person (EXP-20261016-rq1404).
pub const QUESTION_TOOL: &str = "AskUserQuestion";

/// What Claude Code's suggestion subagent is told to answer with, in its own transcript's first lines
/// (EXP-20261209-krtvaq): the mark that a typeless subagent is the suggestion.
const SUGGESTION_MARK: &str = "Reply with ONLY the suggestion";

/// The questions of an [`QUESTION_TOOL`] call's input.
pub fn questions(input: &Value) -> Vec<Question> {
    let s = |v: &Value| v.as_str().unwrap_or_default().to_string();
    let option = |o: &Value| (s(&o["label"]), s(&o["description"]));
    let question = |q: &Value| Question {
        text: s(&q["question"]),
        header: s(&q["header"]),
        multi: q["multiSelect"] == true,
        options: q["options"].as_array().into_iter().flatten().map(option).collect(),
    };
    input["questions"].as_array().into_iter().flatten().map(question).collect()
}

/// The input that [`questions`] reads them out of.
pub fn asking(all: &[Question]) -> Value {
    let option = |(label, description): &(String, String)| json!({"label": label, "description": description});
    let question = |q: &Question| {
        let options: Vec<Value> = q.options.iter().map(option).collect();
        json!({"question": q.text, "header": q.header, "multiSelect": q.multi, "options": options})
    };
    json!({"questions": all.iter().map(question).collect::<Vec<_>>()})
}

/// A call as its permission request names it.
pub fn gate(id: &str, tool: &str, input: &Value) -> Gate {
    Gate {
        id: id.into(),
        tool: tool.into(),
        questions: if tool == QUESTION_TOOL { questions(input) } else { Vec::new() },
        reads: (tool == "Read").then(|| input["file_path"].as_str().map(PathBuf::from)).flatten(),
        input: input.clone(),
    }
}

impl Observer for Claude {
    fn settings(&self, at: HookEndpoint, timeout_secs: u32) -> Value {
        let hook = match at {
            HookEndpoint::Http { url } => json!({ "type": "http", "url": url, "timeout": timeout_secs }),
            // Loopback TCP is closed inside a sandbox, so a command posts to a socket (EXP-20261107-413q82).
            HookEndpoint::Socket { variable, curl } => {
                let command = format!(
                    "'{}' -s --noproxy '*' --max-time {timeout_secs} --unix-socket \"${variable}\" -X POST \
                     -H 'Content-Type: application/json' --data-binary @- http://hook/hook",
                    curl.display()
                );
                json!({ "type": "command", "command": command, "timeout": timeout_secs })
            }
        };
        let entry = json!([{ "hooks": [hook] }]);
        let hooks: serde_json::Map<String, Value> = EVENTS.iter().map(|e| (e.to_string(), entry.clone())).collect();
        json!({ "hooks": hooks })
    }

    fn hook(&self, v: &Value, files: &dyn Files) -> Option<HookEvent> {
        let s = |k: &str| v[k].as_str().unwrap_or_default().to_string();
        let mut e = HookEvent {
            session: v["session_id"].as_str()?.to_string(),
            name: v["hook_event_name"].as_str()?.to_string(),
            cwd: v["cwd"].as_str().map(str::to_string),
            file: v["transcript_path"].as_str().map(PathBuf::from),
            of_agent: v["agent_id"].as_str().is_some_and(|id| !id.is_empty()),
            ..Default::default()
        };
        let mode = v["permission_mode"].as_str().filter(|_| !e.of_agent);
        let mut facts: Vec<Body> = mode.map(|m| Body::Mode(m.into())).into_iter().collect();
        match e.name.as_str() {
            // An agent's turn, or a helper's, of which its own lines tell.
            "UserPromptSubmit" | "Stop" | "StopFailure" if e.of_agent => e.read_now = true,
            "UserPromptSubmit" => {
                // A suggestion holds until the next prompt.
                facts.push(Body::Suggestion(String::new()));
                facts.push(Body::Mark(Mark::Asked { id: s("prompt_id") }));
                e.keep = true;
            }
            "PostToolUse" => {
                facts.push(made(v));
                e.before = v["tool_response"]["originalFile"].as_str().map(|t| (s("tool_use_id"), t.to_string()));
            }
            "PermissionRequest" => e.gate = Some(gate(&s("tool_use_id"), &s("tool_name"), &v["tool_input"])),
            "Notification" => {
                // A permission prompt shows as its request and an idle one as the session's state.
                let routine = matches!(v["notification_type"].as_str(), Some("permission_prompt" | "idle_prompt"));
                if let Some(m) = v["message"].as_str().filter(|_| !routine) {
                    facts.push(Body::Item(Item { role: Role::Notice, text: m.into(), ..Default::default() }));
                }
                e.keep = true;
            }
            "Stop" => {
                facts.extend(tasks::in_hook(v).into_iter().map(Body::Task));
                facts.extend(agents::in_hook(v).map(Body::AtWork));
                facts.push(Body::Mark(Mark::Soon {
                    reason: Reason::Done,
                    reply: v["last_assistant_message"].as_str().map(str::to_string),
                }));
                (e.keep, e.read_now) = (true, true);
            }
            "StopFailure" => {
                facts.push(Body::Mark(Mark::Soon { reason: Reason::Error, reply: None }));
                (e.keep, e.read_now) = (true, true);
            }
            "SubagentStop" => facts.extend(suggestion(v, files).map(Body::Suggestion)),
            "SessionEnd" => (e.keep, e.ended) = (true, true),
            _ => {}
        }
        e.facts = facts.into_iter().map(Fact::from).collect();
        Some(e)
    }

    fn decision(&self, gate: &Gate, decision: &Decision) -> Value {
        let decision = match decision {
            Decision::Leave => return json!({}),
            Decision::Allow => json!({"behavior": "allow"}),
            Decision::Deny(message) => json!({"behavior": "deny", "message": message}),
            // One string for a question that takes one answer, an array for one that takes more.
            Decision::Answers(answers) => {
                let answer = |q: &Question| {
                    let values = answers.get(&q.text).cloned().unwrap_or_default();
                    (q.text.clone(), if q.multi { json!(values) } else { json!(values.first()) })
                };
                let mut updated = gate.input.clone();
                updated["answers"] = Value::Object(gate.questions.iter().map(answer).collect());
                json!({"behavior": "allow", "updatedInput": updated})
            }
        };
        json!({"hookSpecificOutput": {"hookEventName": "PermissionRequest", "decision": decision}})
    }

    fn discover(&self, config: &Path, files: &dyn Files) -> Vec<Found> {
        registry::discover(config, files)
    }

    fn letter(&self, to: &Found, config: &Path, mode: &str, text: &str, files: &dyn Files) -> Option<Letter> {
        registry::letter(to, config, mode, text, files)
    }
}

/// What only the tool hooks say of a call: how long it took, in which mode, with which context window.
fn made(v: &Value) -> Body {
    let made = Made {
        duration_ms: v["duration_ms"].as_u64(),
        mode: v["permission_mode"].as_str().unwrap_or_default().into(),
        context: Some(v["context_window"].clone()).filter(|c| !c.is_null()),
    };
    Body::Item(Item {
        id: v["tool_use_id"].as_str().unwrap_or_default().into(),
        role: Role::Tool,
        // The agent's whose call it is.
        parent: v["agent_id"].as_str().unwrap_or_default().into(),
        tool: Some(Box::new(Tool { made: Some(made), ..Default::default() })),
        ..Default::default()
    })
}

/// The suggested next prompt a `SubagentStop` hook carries: the last message of a subagent of no type,
/// short and on one line, whose transcript is the suggestion's.
fn suggestion(v: &Value, files: &dyn Files) -> Option<String> {
    if v["agent_type"].as_str() != Some("") {
        return None;
    }
    let text = v["last_assistant_message"].as_str()?.trim();
    if text.is_empty() || text.len() > 200 || text.contains('\n') {
        return None;
    }
    let head = files.head(Path::new(v["agent_transcript_path"].as_str()?), 64 * 1024)?;
    head.contains(SUGGESTION_MARK).then(|| text.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::NoFiles;

    #[test]
    fn what_a_hook_knows_of_an_agent_s_call_is_the_agent_s() {
        let v = json!({"hook_event_name": "PostToolUse", "session_id": "s", "agent_id": "a1", "tool_use_id": "t",
            "duration_ms": 5});
        let facts = Claude.hook(&v, &NoFiles).unwrap().facts;
        let [Fact { body: Body::Item(i), .. }] = &facts[..] else { panic!("{facts:?}") };
        assert_eq!((i.id.as_str(), i.parent.as_str()), ("t", "a1"));
    }

    /// The hooks of a session's agents, and of the helper that suggests a prompt, have the session's id
    /// ([[EXP-20261225-qemdsq]]). What they say of an end, a mode or a directory is their own.
    #[test]
    fn an_agent_s_hook_says_nothing_of_the_session_s_turn() {
        for name in ["UserPromptSubmit", "Stop", "StopFailure", "PreToolUse"] {
            let said = |agent: &str| {
                let v = json!({"hook_event_name": name, "session_id": "s", "agent_id": agent, "permission_mode": "plan",
                    "prompt_id": "p", "background_tasks": [], "last_assistant_message": "x"});
                Claude.hook(&v, &NoFiles).unwrap()
            };
            assert!(!said("").facts.is_empty() && !said("").of_agent, "{name}");
            let of_agent = said("a0123456789abcdef");
            assert!(of_agent.facts.is_empty() && of_agent.of_agent && !of_agent.keep, "{name}: {of_agent:?}");
        }
    }

    #[test]
    fn settings_post_every_event_over_http_or_to_a_socket() {
        let s = Claude.settings(HookEndpoint::Http { url: "http://127.0.0.1:7777/hook" }, 600);
        let socket = Claude.settings(HookEndpoint::Socket { variable: "SOCK", curl: Path::new("/usr/bin/curl") }, 600);
        for e in EVENTS {
            assert_eq!(s["hooks"][e][0]["hooks"][0]["url"], "http://127.0.0.1:7777/hook");
            let h = &socket["hooks"][e][0]["hooks"][0];
            assert_eq!(h["type"], "command");
            let c = h["command"].as_str().unwrap();
            assert!(
                c.starts_with("'/usr/bin/curl' -s")
                    && c.contains("--unix-socket \"$SOCK\"")
                    && c.ends_with("http://hook/hook"),
                "{c}"
            );
        }
    }

    fn asked(tool: &str, input: Value) -> Gate {
        let body =
            json!({"hook_event_name": "PermissionRequest", "session_id": "s", "tool_name": tool, "tool_input": input});
        Claude.hook(&body, &NoFiles).unwrap().gate.unwrap()
    }

    #[test]
    fn a_decision_is_the_hooks_reply() {
        let gate = asked("Bash", json!({"command": "rm -rf build"}));
        let said = |d| Claude.decision(&gate, &d)["hookSpecificOutput"]["decision"].clone();
        assert_eq!(said(Decision::Allow), json!({"behavior": "allow"}));
        assert_eq!(said(Decision::Deny("not now".into())), json!({"behavior": "deny", "message": "not now"}));
        assert_eq!(Claude.decision(&gate, &Decision::Leave), json!({}), "the dialog is the terminal's");
        assert_eq!(asked("Read", json!({"file_path": "/p/a.jpg"})).reads, Some("/p/a.jpg".into()));
    }

    /// One string for a question that takes one answer, an array for one that takes more.
    #[test]
    fn answers_become_the_tools_input() {
        let gate = asked(
            QUESTION_TOOL,
            json!({"questions": [
                {"question": "Which db?", "header": "DB", "multiSelect": false, "options": [{"label": "sqlite"}]},
                {"question": "Which targets?", "header": "Targets", "multiSelect": true, "options": [{"label": "linux"}]}]}),
        );
        assert_eq!((gate.questions[0].text.as_str(), gate.questions[1].multi), ("Which db?", true));
        let picks = [("Which db?", vec!["a key-value store"]), ("Which targets?", vec!["darwin", "linux"])];
        let picks = picks.map(|(q, a)| (q.to_string(), a.into_iter().map(String::from).collect()));
        let reply = Claude.decision(&gate, &Decision::Answers(picks.into()));
        let updated = &reply["hookSpecificOutput"]["decision"]["updatedInput"];
        let wanted = json!({"Which db?": "a key-value store", "Which targets?": ["darwin", "linux"]});
        assert_eq!(updated["answers"], wanted);
        assert_eq!(updated["questions"][0]["header"], "DB");
    }
}
