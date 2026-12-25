//! Claude Code's hooks (EXP-20261016-rq1401): what each says, and the one that is answered.

use std::path::{Path, PathBuf};

use serde_json::{Value, json};

use super::Claude;
use super::{registry, tasks};
use crate::fact::{Body, Fact, Item, Made, Mark, Reason, Role, Tool};
use crate::{Decision, Files, Found, Gate, HookEndpoint, HookEvent, Letter, Observer, Question};

/// The events asked for, in the order Claude Code documents them. `StopFailure` is the only word of a
/// turn the API refused ([[EXP-20261224-j0e9jr]]).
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
            HookEndpoint::Socket { path } => {
                let command = format!(
                    "/usr/bin/curl -s --max-time {timeout_secs} --unix-socket '{}' -X POST \
                     -H 'Content-Type: application/json' --data-binary @- http://hook/hook",
                    path.display()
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
            ..Default::default()
        };
        let mut facts: Vec<Body> = v["permission_mode"].as_str().map(|m| Body::Mode(m.into())).into_iter().collect();
        match e.name.as_str() {
            "UserPromptSubmit" => {
                // A suggestion holds until the next prompt.
                facts.push(Body::Suggestion(String::new()));
                facts.push(Body::Mark(Mark::Asked { id: s("prompt_id") }));
                e.keep = true;
            }
            "PreToolUse" => facts.push(made(v)),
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
