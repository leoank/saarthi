//! What a line of Pi's session file says, and a call as a person is shown it.

use serde_json::{Value, json};

use crate::claude::facts as common;
use crate::fact::{Body, Call, Fact, Item, Mark, Message, Reason, Role, Sender, Tool, ToolStatus, Usage};
use crate::{ParseState, Record};

/// How much of a result is shown.
const RESULT_CHARS: usize = 4000;

/// The entry in which our extension writes that a turn is over.
pub(super) const TURN: &str = "saarthi:turn";
/// The one in which it has what was typed for the message that is written next: that has a template's or a skill's text.
pub(super) const TYPED: &str = "saarthi:typed";
/// The one in which a fork is told where it goes on.
pub(super) const NOTICE: &str = "saarthi:notice";

pub(super) fn said(v: &Value) -> String {
    v.as_str().unwrap_or_default().to_string()
}

/// The words of a message, its pictures named.
pub(super) fn texts(content: &Value) -> String {
    common::result_text(content)
}

/// Under the names that a call of the same kind has elsewhere, so that both are shown alike.
pub(super) fn shown(tool: &str, input: &Value) -> Tool {
    let path = &input["path"];
    let (like, given) = match tool {
        "bash" => ("Bash", input.clone()),
        "read" => ("Read", json!({"file_path": path})),
        "write" => ("Write", json!({"file_path": path, "content": input["content"]})),
        "edit" => ("Edit", json!({"file_path": path})),
        "grep" => ("Grep", input.clone()),
        "find" | "ls" => ("Glob", json!({"pattern": input["pattern"].as_str().or(path.as_str()).unwrap_or(".")})),
        other => (other, input.clone()),
    };
    let mut shown = common::shown(like, &given);
    if tool == "edit" {
        let each = input["edits"].as_array().into_iter().flatten();
        let each = each.map(|e| {
            common::diff(e["oldText"].as_str().unwrap_or_default(), e["newText"].as_str().unwrap_or_default())
        });
        shown.detail = Some(each.collect::<Vec<_>>().join("\n")).filter(|d| !d.is_empty());
    }
    if like != tool {
        shown.name = tool.into();
    }
    shown
}

/// One edit of Pi's, when there is nothing in it but the two texts.
fn change(edit: &Value) -> Option<String> {
    let (old, new) = (edit["oldText"].as_str()?, edit["newText"].as_str()?);
    (edit.as_object()?.len() == 2).then(|| common::diff(old, new))
}

/// All of a call for whoever is to allow it; of a tool that is not Pi's own every input by its name.
pub(super) fn asks(tool: &str, input: &Value) -> Call {
    let (what, shown): (_, &[&str]) = match tool {
        "bash" => ("command", &[]),
        "edit" => ("path", &["edits"]),
        "write" => ("path", &["content"]),
        "read" | "ls" => ("path", &[]),
        "grep" | "find" => ("pattern", &[]),
        _ => return Call::of(input, "", &[], ""),
    };
    let mut call = Call::of(input, what, shown, "");
    call.change = match (tool, &input["edits"], &input["content"]) {
        ("edit", Value::Array(edits), _) => edits.iter().map(change).collect::<Option<Vec<_>>>().map(|e| e.join("\n")),
        ("write", _, Value::String(text)) => Some(common::diff("", text)),
        _ => None,
    };
    // What is not as Pi has it is shown as it is.
    if call.change.is_none() {
        call.others.extend(shown.iter().map(|k| (k.to_string(), input[*k].to_string())));
    }
    // In seconds.
    call.timeout_ms = input["timeout"].as_u64().filter(|_| tool == "bash").map(|s| s.saturating_mul(1000));
    if call.timeout_ms.is_some() {
        call.others.retain(|(name, _)| name != "timeout");
    }
    call
}

fn usage(id: &str, m: &Value, model: &str, u: &Value) -> Body {
    let n = |k: &str| u[k].as_u64().unwrap_or(0);
    let calls = m["content"].as_array().into_iter().flatten().filter(|b| b["type"] == "toolCall").count();
    // An entry's own id is short, and told apart from others of its session alone.
    let message = m["responseId"].as_str().filter(|r| !r.is_empty()).map(str::to_string);
    Body::Usage(Usage {
        message: message.unwrap_or_else(|| format!("{id}-{}", m["timestamp"])),
        model: model.into(),
        effort: said(&m["thinkingLevel"]),
        tool_uses: calls as u32,
        input: n("input"),
        output: n("output"),
        cache_read: n("cacheRead"),
        cache_write: n("cacheWrite"),
        cache_write_1h: n("cacheWrite1h"),
        ..Default::default()
    })
}

pub(super) fn facts(r: &Record, st: &mut ParseState) -> Vec<Fact> {
    let v = &r.value;
    let time_ms = common::written(v);
    let mut out = Vec::new();
    let item = |role, text: String| Item { id: r.id.clone(), role, text, ..Default::default() };
    match r.kind.as_str() {
        "message" => message(r, st, &mut out),
        "model_change" => {
            st.model = format!("{}/{}", said(&v["provider"]), said(&v["modelId"]));
            out.push(Body::Model { id: Some(st.model.clone()), effort: None });
        }
        "thinking_level_change" => {
            out.push(Body::Model { id: None, effort: v["thinkingLevel"].as_str().map(str::to_string) });
        }
        "compaction" | "branch_summary" => {
            out.push(Body::Item(item(Role::Summary, said(&v["summary"]))));
            if v["usage"].is_object() {
                // It does not say by which model: Pi asks the session's.
                let model = if st.model.is_empty() { "unknown" } else { &st.model };
                out.push(usage(&r.id, &json!({"timestamp": v["timestamp"]}), model, &v["usage"]));
            }
        }
        "usage" => {
            let m = json!({"timestamp": v["timestamp"]});
            out.push(usage(&r.id, &m, v["model"].as_str().unwrap_or("unknown"), &v["usage"]));
        }
        "custom_message" if v["customType"] == NOTICE => {
            out.push(Body::Item(item(Role::Notice, texts(&v["content"]))));
        }
        // An extension's words to the model.
        "custom_message" => {
            let message = Some(Message { from: Sender::Session, ..Default::default() });
            out.push(Body::Item(Item { message, ..item(Role::Message, texts(&v["content"])) }));
        }
        "session_info" => {
            out.push(Body::Title { rank: 0, source: "name", text: said(&v["name"]).trim().to_string() });
        }
        "custom" if v["customType"] == TYPED => st.typed = Some(v.clone()),
        "custom" if v["customType"] == TURN => {
            st.begun = false;
            let (reason, reply) = match v["data"]["error"].as_str() {
                _ if v["data"]["aborted"] == true => (Reason::Interrupted, None),
                Some(error) => (Reason::Error, Some(error.to_string())),
                None => (Reason::Done, None),
            };
            out.push(Body::Mark(Mark::End { reason, reply, duration_ms: None }));
        }
        _ => {}
    }
    out.into_iter().map(|body| Fact { time_ms, body }).collect()
}

fn message(r: &Record, st: &mut ParseState, out: &mut Vec<Body>) {
    let m = &r.value["message"];
    let item = |id: String, role, text: String| Item { id, role, text, ..Default::default() };
    match m["role"].as_str() {
        Some("user") => {
            // In a turn that is not over it was sent to the agent at work, and is of that turn.
            let joined = std::mem::replace(&mut st.begun, true);
            // As the person said it. One whose message never came is not taken for the next one's.
            let typed = st.typed.take().filter(|t| m["timestamp"].is_number() && t["data"]["at"] == m["timestamp"]);
            let text = typed.as_ref().and_then(|t| t["data"]["text"].as_str()).map(str::to_string);
            let text = text.unwrap_or_else(|| texts(&m["content"]));
            out.push(Body::Item(Item { joined, ..item(r.id.clone(), Role::User, text) }));
            let after = said(&typed.as_ref().unwrap_or(&r.value)["parentId"]);
            out.push(Body::Mark(Mark::Prompt { id: r.id.clone(), after }));
        }
        Some("assistant") => {
            st.begun = true;
            let mut reply = Vec::new();
            for (n, part) in m["content"].as_array().into_iter().flatten().enumerate() {
                let id = format!("{}#{n}", r.id);
                match part["type"].as_str() {
                    Some("text") => {
                        reply.push(said(&part["text"]));
                        out.push(Body::Item(item(id, Role::Assistant, said(&part["text"]))));
                    }
                    Some("thinking") if part["thinking"].as_str().is_some_and(|t| !t.trim().is_empty()) => {
                        out.push(Body::Item(item(id, Role::Thinking, said(&part["thinking"]))));
                    }
                    Some("toolCall") => {
                        let tool = Some(Box::new(shown(&said(&part["name"]), &part["arguments"])));
                        out.push(Body::Item(Item { tool, ..item(said(&part["id"]), Role::Tool, String::new()) }));
                    }
                    _ => {}
                }
            }
            if m["stopReason"] != "error" && m["usage"]["totalTokens"].as_u64().is_some_and(|n| n > 0) {
                // As it is switched to by it.
                st.model = format!("{}/{}", said(&m["provider"]), said(&m["model"]));
                out.push(usage(&r.id, m, &st.model, &m["usage"]));
            }
            // That it had no more to say does not end the turn: what was sent meanwhile goes on with it.
            out.push(Body::Mark(Mark::Answer { record: r.id.clone(), text: reply.join("\n"), finished: false }));
            if m["stopReason"] == "error" {
                out.push(Body::Mark(Mark::Failed { error: said(&m["errorMessage"]) }));
            }
        }
        Some("toolResult") => {
            let output = common::clip(&texts(&m["content"]), RESULT_CHARS);
            let status = if m["isError"] == true { ToolStatus::Failed } else { ToolStatus::Ok };
            let diff = m["details"]["patch"].as_str().map(str::to_string);
            let tool = Some(Box::new(Tool { status, output: Some(output), diff, ..Default::default() }));
            out.push(Body::Item(Item { tool, ..item(said(&m["toolCallId"]), Role::Tool, String::new()) }));
        }
        // A command that the person ran themselves, at a terminal.
        Some("bashExecution") => {
            let text = format!("! {}\n{}", said(&m["command"]), common::clip(&said(&m["output"]), RESULT_CHARS));
            out.push(Body::Item(item(r.id.clone(), Role::Output, text)));
        }
        // The prompt and the tools, which Pi writes down as a message.
        _ => {}
    }
}
