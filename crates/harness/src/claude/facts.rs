//! What a line of Claude Code's transcript means (EXP-20261016-rq1402): the conversation a person reads,
//! the usage it cost, the session's title, branch and model, its background shells, and what the line
//! says of its turn. The conversation's parsing is what `conversation.rs` of the core did; every shape
//! Claude Code writes into a user line is turned into something readable or dropped.

use std::collections::HashSet;

use serde_json::Value;

use super::{agents, hooks, restore, tasks};
use crate::fact::{
    AgentState, Body, Call, Fact, Item, Mark, Message, Reason, Role, Sender, Tool, ToolKind, ToolStatus, Usage,
};
use crate::{ParseState, Record};

/// How much of a tool result, a thinking block or a tool's detail is kept: a client folds them until
/// tapped, so a screen or two is enough.
const RESULT_CHARS: usize = 4000;
const THINKING_CHARS: usize = 2000;
const DETAIL_CHARS: usize = 4000;
/// An edit's text, a shell command of several lines and the diff of what a call changed, nearly whole.
const EDIT_CHARS: usize = 200_000;
const HEADLINE_CHARS: usize = 4000;

/// What the person's interrupt leaves in the transcript.
pub(super) const MARKER: &str = "[Request interrupted by user";

/// How the lines of a command and what it printed begin, and of the shell's `!`.
pub(super) const COMMANDS: [&str; 3] = ["<command-name>", "<local-command", "<bash-"];

/// The lines that name the session, best first: a name given to it outranks one Claude Code made, which
/// outranks a summary.
const TITLES: [(&str, &str, &str); 4] = [
    ("agent-name", "agentName", "name"),
    ("custom-title", "customTitle", "name"),
    ("ai-title", "aiTitle", "ai-title"),
    ("summary", "summary", "summary"),
];

pub(super) fn facts(r: &Record, st: &mut ParseState) -> Vec<Fact> {
    let v = &r.value;
    let time_ms = written(v);
    let mut out: Vec<Body> = Vec::new();
    if r.main {
        session(r, st, &mut out);
        out.extend(tasks::in_line(r.raw, v, st).into_iter().map(Body::Task));
    }
    if r.kept {
        let mark = if r.main { mark(r) } else { None };
        // A prompt can end the turn before it, so its own item comes after; all else ends what it is in.
        let (before, after) = mark.into_iter().partition::<Vec<_>, _>(|m| matches!(m, Mark::Prompt { .. }));
        out.extend(before.into_iter().map(Body::Mark));
        out.extend(agents::in_line(v, st).into_iter().map(Body::Agent));
        out.extend(items(&r.kind, &r.id, v, st).into_iter().map(Body::Item));
        if r.kind == "assistant" {
            out.extend(usage(v));
        }
        out.extend(after.into_iter().map(Body::Mark));
        if let Some(result) = v["toolUseResult"].as_object().filter(|o| o.contains_key("originalFile"))
            && let Some(call) = v["message"]["content"][0]["tool_use_id"].as_str()
        {
            out.extend(st.recorded(call, !result["originalFile"].is_null()));
        }
    }
    out.into_iter().map(|body| Fact { time_ms, body }).collect()
}

/// What a line says of the session itself: its title, branch, model and where it was copied from.
fn session(r: &Record, st: &mut ParseState, out: &mut Vec<Body>) {
    let v = &r.value;
    if let Some(rank) = TITLES.iter().position(|(kind, ..)| *kind == r.kind) {
        let (_, field, source) = TITLES[rank];
        out.push(Body::Title { rank, source, text: v[field].as_str().unwrap_or_default().trim().to_string() });
        return;
    }
    // Every message line names its session; before the session's own lines, a copied one.
    if let Some(id) = v["sessionId"].as_str()
        && !st.begun
        && !st.own.is_empty()
    {
        if id == st.own {
            st.begun = true;
        } else {
            out.push(Body::Parent(id.to_string()));
        }
    }
    if let Some(branch) = v["gitBranch"].as_str() {
        out.push(Body::Branch(branch.to_string()));
    }
    if let Some((id, effort)) = model(&r.kind, v) {
        out.push(Body::Model { id, effort });
    }
}

/// The model and effort a line names, each when it does: a reply's, or what `/model` and `/effort`
/// answered, which comes before the next reply.
pub fn model(kind: &str, v: &Value) -> Option<(Option<String>, Option<String>)> {
    if kind != "assistant" {
        return switched(v["message"]["content"].as_str().or(v["content"].as_str())?);
    }
    // An error is written as the reply of `<synthetic>`.
    let id = v["message"]["model"].as_str().filter(|id| !id.is_empty() && !id.starts_with('<'))?;
    Some((Some(id.to_string()), v["effort"].as_str().map(str::to_string)))
}

/// The command's own answer, "Set model to `sonnet (claude-sonnet-5-5)`", with the id in brackets when
/// there is one. The same words quoted in a prompt or a tool's result are not one.
fn switched(said: &str) -> Option<(Option<String>, Option<String>)> {
    let said = said.trim_start();
    let said = tagged(said, "local-command-stdout").filter(|_| said.starts_with('<'))?;
    let after = |marker: &str| {
        let rest = said.split(marker).nth(1)?.split(['(', ':', '"']).next()?.split(" and ").next()?;
        Some(rest.trim().trim_matches('`').to_string()).filter(|s| !s.is_empty())
    };
    let id = said.split("Set model to ").nth(1).and_then(|r| r.split("(claude-").nth(1)?.split([')', '`']).next());
    let id = id.map(|id| format!("claude-{id}")).or_else(|| after("Set model to "));
    let effort = after("Set effort level to ").map(|e| e.to_lowercase());
    (id.is_some() || effort.is_some()).then_some((id, effort))
}

/// A message's usage; each line it is written as says it again. An error, written as the reply of
/// `<synthetic>`, is no message of a model's.
fn usage(v: &Value) -> Option<Body> {
    let (message, u) = (&v["message"], v["message"].get("usage")?);
    let n = |k: &str| u[k].as_u64().unwrap_or(0);
    let model = message["model"].as_str().unwrap_or("unknown");
    if model.starts_with('<') {
        return None;
    }
    let calls = message["content"].as_array().into_iter().flatten().filter(|b| b["type"] == "tool_use");
    Some(Body::Usage(Usage {
        message: message["id"].as_str()?.to_string(),
        model: model.to_string(),
        effort: text(&v["effort"]),
        agent: agents::whose(v).into(),
        tool_uses: calls.count() as u32,
        request: text(&v["requestId"]),
        input: n("input_tokens"),
        output: n("output_tokens"),
        cache_read: n("cache_read_input_tokens"),
        cache_write: n("cache_creation_input_tokens"),
        cache_write_1h: u["cache_creation"]["ephemeral_1h_input_tokens"].as_u64().unwrap_or(0),
    }))
}

/// The kinds of blocks in a message.
pub(super) fn blocks(v: &Value) -> HashSet<&str> {
    v["message"]["content"].as_array().into_iter().flatten().filter_map(|b| b["type"].as_str()).collect()
}

/// The text of a message, whichever way it is written.
pub(super) fn said(v: &Value) -> String {
    match &v["message"]["content"] {
        Value::String(s) => s.clone(),
        c => c.as_array().into_iter().flatten().filter_map(|b| b["text"].as_str()).collect::<Vec<_>>().join("\n\n"),
    }
}

/// What a line of the main thread says of its turn ([[EXP-20261224-j0e9jr]], [[EXP-20261224-k2gsd2]]).
fn mark(r: &Record) -> Option<Mark> {
    let v = &r.value;
    let (blocks, said) = (blocks(v), said(v));
    let answer = |text, finished| Some(Mark::Answer { record: r.id.clone(), text, finished });
    match r.kind.as_str() {
        "assistant" if v["isApiErrorMessage"] == true => Some(Mark::Failed { error: said }),
        "assistant" => {
            let finished = matches!(v["message"]["stop_reason"].as_str(), Some("end_turn" | "stop_sequence"));
            answer(said, finished)
        }
        // The marker can come in the line of the result it cut.
        "user" if said.starts_with(MARKER) || blocks.contains("tool_result") && said.contains(MARKER) => {
            Some(Mark::End { reason: Reason::Interrupted, reply: None, duration_ms: None })
        }
        "user" if blocks.contains("tool_result") => answer(String::new(), false),
        "user" if v["isCompactSummary"] == true || v["isMeta"] == true => None,
        // What a command printed, which comes when it is over ([[EXP-20261229-26appq]]).
        "user" if said.starts_with("<local-command-std") => did(r, &said),
        // A command, and the shell's `!`: a turn may follow, begun by claude itself.
        "user" if COMMANDS.iter().any(|t| said.starts_with(t)) => None,
        "user" => Some(Mark::Prompt {
            id: v["promptId"].as_str().unwrap_or(&r.id).to_string(),
            after: text(&v["parentUuid"]),
        }),
        "system" if v["subtype"] == "local_command" => did(r, v["content"].as_str()?),
        "system" if v["subtype"] == "informational" => {
            let unknown = v["content"].as_str().filter(|c| c.starts_with("Unknown command: /"))?;
            Some(Mark::Did { id: r.id.clone(), reply: unknown.into() })
        }
        "system" if v["subtype"] == "turn_duration" => {
            Some(Mark::End { reason: Reason::Done, reply: None, duration_ms: v["durationMs"].as_u64() })
        }
        _ => None,
    }
}

/// The end of a command that Claude Code does itself, by what that printed.
fn did(r: &Record, said: &str) -> Option<Mark> {
    let reply = said.starts_with("<local-command-std").then(|| user_text(said, false, false))?;
    Some(Mark::Did { id: r.id.clone(), reply: reply.map(|(_, t)| t).unwrap_or_default() })
}

/// When Claude Code wrote a line, by its own `timestamp`.
pub fn written(v: &Value) -> Option<i64> {
    let t: jiff::Timestamp = v["timestamp"].as_str()?.parse().ok()?;
    Some(t.as_millisecond())
}

fn kind_of(name: &str) -> ToolKind {
    match name {
        "Bash" => ToolKind::Shell,
        "Read" => ToolKind::Read,
        "Edit" | "MultiEdit" | "NotebookEdit" => ToolKind::Edit,
        "Write" => ToolKind::Write,
        "Glob" | "Grep" | "ToolSearch" => ToolKind::Search,
        "WebFetch" | "WebSearch" => ToolKind::Fetch,
        "Agent" | "Task" => ToolKind::Agent,
        "TodoWrite" => ToolKind::Todo,
        "AskUserQuestion" => ToolKind::Ask,
        _ => ToolKind::Other,
    }
}

struct Out<'a> {
    uuid: &'a str,
    parent: String,
    joined: bool,
    items: Vec<Item>,
}

impl Out<'_> {
    /// An item whose id is its line's and its place in it.
    fn say(&mut self, role: Role, text: String) {
        let id = format!("{}#{}", self.uuid, self.items.len());
        let (parent, joined) = (self.parent.clone(), self.joined);
        self.items.push(Item { id, role, text, parent, joined, ..Default::default() });
    }

    /// What was sent to the model by no person.
    fn tell(&mut self, from: Sender, agent: &str, report: bool, text: &str) {
        self.say(Role::Message, text.trim().to_string());
        self.items.last_mut().expect("just said").message = Some(Message { from, agent: agent.into(), report });
    }

    /// The same by a call, whose id it has: its result is that it went.
    fn sent(&mut self, call: &Value, from: Sender, agent: &str, report: bool, text: &str) {
        self.tell(from, agent, report, text);
        self.items.last_mut().expect("just told").id = call.as_str().unwrap_or_default().into();
    }

    /// A tool call or its result: one item, as both name the call.
    fn tool(&mut self, id: &Value, tool: Tool) {
        let role = Role::Tool;
        let parent = self.parent.clone();
        self.items.push(Item { id: text(id), role, tool: Some(Box::new(tool)), parent, ..Default::default() });
    }
}

/// The items a transcript line holds, in its order.
fn items(kind: &str, uuid: &str, v: &Value, st: &mut ParseState) -> Vec<Item> {
    let me = agents::whose(v);
    let queued = queued(kind, v);
    let mut out = Out { uuid, parent: me.into(), joined: queued.is_some(), items: Vec::new() };
    let content = queued.unwrap_or(&v["message"]["content"]);
    match kind {
        "user" if v["isCompactSummary"] == true => {
            let summary = match content {
                Value::String(s) => s.clone(),
                Value::Array(blocks) => blocks.iter().map(|b| text(&b["text"])).collect::<Vec<_>>().join("\n\n"),
                _ => String::new(),
            };
            out.say(Role::Summary, summary.trim().to_string());
        }
        "attachment" if queued.is_none() => {}
        "user" | "attachment" if told(v, content, me, &mut out, st) => {}
        "user" | "attachment" => {
            let meta = v["isMeta"] == true || v["attachment"]["isMeta"] == true;
            if let Value::String(s) = content
                && let Some((role, t)) = user_text(s, meta, agents::typed(v))
            {
                out.say(role, t);
            }
            for b in content.as_array().into_iter().flatten() {
                match b["type"].as_str() {
                    Some("text") => {
                        if let Some((role, t)) = user_text(&text(&b["text"]), meta, agents::typed(v)) {
                            out.say(role, t);
                        }
                    }
                    Some("tool_result") => {
                        let status = if b["is_error"] == true { ToolStatus::Failed } else { ToolStatus::Ok };
                        let output = Some(clip(&result_text(&b["content"]), RESULT_CHARS));
                        let diff = changed_files(&v["toolUseResult"]);
                        out.tool(&b["tool_use_id"], Tool { status, output, diff, ..Default::default() });
                    }
                    _ => {}
                }
            }
        }
        // The API's error is said by the turn it ended.
        "assistant" if v["isApiErrorMessage"] == true => {}
        "assistant" => {
            for b in content.as_array().into_iter().flatten() {
                match b["type"].as_str() {
                    Some("text") if !text(&b["text"]).trim().is_empty() => out.say(Role::Assistant, text(&b["text"])),
                    Some("thinking") if !text(&b["thinking"]).trim().is_empty() => {
                        out.say(Role::Thinking, clip(text(&b["thinking"]).trim(), THINKING_CHARS))
                    }
                    Some("tool_use") if b["name"] == "SubagentHandback" => {
                        out.sent(&b["id"], Sender::Agent, me, true, &text(&b["input"]["message"]))
                    }
                    Some("tool_use") if b["name"] == "SendMessage" && b["input"]["to"] == "main" => {
                        out.sent(&b["id"], Sender::Agent, me, false, &text(&b["input"]["message"]))
                    }
                    Some("tool_use")
                        if b["name"] == "SendMessage" && b["input"]["to"].as_str().is_some_and(agents::is_agent) =>
                    {
                        let to = text(&b["input"]["to"]);
                        out.sent(&b["id"], Sender::Parent, &to, false, &text(&b["input"]["message"]))
                    }
                    Some("tool_use") => {
                        out.tool(&b["id"], shown(b["name"].as_str().unwrap_or("tool"), &b["input"]));
                    }
                    _ => {}
                }
            }
        }
        "system" => {
            let content = v["content"].as_str().unwrap_or_default();
            match v["subtype"].as_str().unwrap_or_default() {
                // What was typed, by its tags or, when it is not there headless, by itself; then what it said.
                "local_command" if content.starts_with('/') => out.say(Role::Notice, content.to_string()),
                "local_command" => user_text(content, false, false).into_iter().for_each(|(role, t)| out.say(role, t)),
                "compact_boundary" => out.say(Role::Notice, "Conversation compacted".into()),
                // One closes a turn, the other is written for Claude's own use after an absence.
                "turn_duration" | "away_summary" => {}
                _ if !content.is_empty() => out.say(Role::Notice, content.to_string()),
                _ => {}
            }
        }
        _ => {}
    }
    // Nobody types in an agent's conversation: what it is asked, whoever started it asks.
    for i in out.items.iter_mut().filter(|i| i.role == Role::User && !me.is_empty()) {
        i.role = Role::Message;
        i.message = Some(Message { from: Sender::Parent, agent: me.into(), report: false });
    }
    out.items
}

/// What was typed or sent while Claude worked. It is given to Claude within the turn, and stands in this
/// attachment alone: one still queued at the turn's end is a user line instead ([[EXP-20261225-8eskt4]]).
fn queued<'a>(kind: &str, v: &'a Value) -> Option<&'a Value> {
    let a = &v["attachment"];
    (kind == "attachment" && a["type"] == "queued_command").then_some(&a["prompt"])
}

/// Says what a line has that no person wrote, by its `origin`, which came to each kind at a version of its
/// own, or as such a line began before that. `false` when it is something else.
fn told(v: &Value, content: &Value, me: &str, out: &mut Out, st: &mut ParseState) -> bool {
    let origin = if out.joined { &v["attachment"]["origin"] } else { &v["origin"] };
    let words = content.as_str().or(content[0]["text"].as_str()).unwrap_or_default();
    let from = origin["kind"].as_str().unwrap_or_default();
    if from == "human" {
        return out.joined && v["attachment"]["commandMode"] != "prompt";
    }
    if from == "peer" || words.starts_with(PEER) {
        let words = words.strip_prefix(PEER).and_then(|w| w.split_once(":\n")).map_or(words, |(_, w)| w);
        // Followed by a paragraph of advice to the model; the person reads only what was sent.
        let words = words.split("\n\nThis came from another Claude session").next().unwrap_or(words);
        // An agent's is in a tag that names it.
        let tag = words.trim_start().strip_prefix("<agent-message from=\"").and_then(|w| w.split_once('"'));
        let agent = origin["senderTaskId"].as_str().or(tag.map(|(id, _)| id)).filter(|a| agents::is_agent(a));
        let Some(agent) = agent else {
            out.tell(Sender::Session, "", false, words);
            return true;
        };
        let inner = tag.and_then(|(_, w)| w.split_once('>')).map_or(words, |(_, w)| w);
        let inner = inner.rsplit_once("</agent-message>").map_or(inner, |(w, _)| w);
        let report = origin["handback"] == true || origin.is_null();
        out.tell(Sender::Agent, agent, report, origin["handbackReportText"].as_str().unwrap_or(inner));
        if report {
            st.reported.insert(agent.into());
        }
        return true;
    }
    if from == "coordinator" || words.starts_with(COORDINATOR) {
        let words = words.strip_prefix(COORDINATOR).unwrap_or(words);
        let words = words.split("\n\nAddress this before completing your current task.").next().unwrap_or(words);
        out.tell(Sender::Parent, me, false, words);
        return true;
    }
    // An agent's notification is its state; the report in it is said when no message brought it.
    let notes = agents::notes(v);
    for n in &notes {
        if n.state == AgentState::Waiting {
            st.reported.remove(n.agent);
        } else if st.reported.insert(n.agent.into()) && !n.result.is_empty() {
            out.tell(Sender::Agent, n.agent, true, n.result);
        }
    }
    // What a shell came to while Claude worked is in the list of them.
    !notes.is_empty() || out.joined && (from == "task-notification" || v["attachment"]["commandMode"] != "prompt")
}

/// How a message over the messaging socket begins (ADR-0014): up to the colon it says when it came.
const PEER: &str = "Another Claude session sent a message";
/// And how one to an agent at work does.
const COORDINATOR: &str = "The coordinator sent a message while you were working:\n";

fn user_text(s: &str, meta: bool, typed: bool) -> Option<(Role, String)> {
    if let Some(told) = restore::notice(s) {
        return Some((Role::Notice, told.to_string()));
    }
    if meta {
        // Skill bodies, hook output and other text injected for the model.
        return None;
    }
    let t = s.trim_start();
    // One that somebody quotes is theirs.
    if !typed
        && t.starts_with("<task-notification>")
        && let Some(inner) = tagged(t, "task-notification")
    {
        let summary = tagged(inner, "summary").map(str::trim).filter(|x| !x.is_empty());
        return Some((
            Role::Notice,
            match summary {
                Some(x) => format!("Background task: {x}"),
                None => "A background task finished".into(),
            },
        ));
    }
    if t.starts_with("<command-name>") {
        return slash_command(t).map(|c| (Role::Notice, c));
    }
    // A command that prompts the model (a plugin's or the person's own, such as
    // `/yajna:project <brief>`) is written message first: it is what the person typed.
    if t.starts_with("<command-message>") {
        return slash_command(t).map(|c| (Role::User, c));
    }
    let error = || tagged(t, "local-command-stderr").filter(|_| t.starts_with('<'));
    if let Some(inner) = tagged(t, "local-command-stdout").or_else(error) {
        let shown = strip_ansi(inner.trim());
        return (!shown.is_empty() && shown != "(no content)").then(|| (Role::Output, clip(&shown, RESULT_CHARS)));
    }
    if t.starts_with("<local-command-caveat>") || t.starts_with("<system-reminder>") {
        return None;
    }
    if let Some(cmd) = tagged(t, "bash-input") {
        return Some((Role::User, format!("! {}", cmd.trim())));
    }
    if t.starts_with("<bash-stdout>") {
        let out = tagged(t, "bash-stdout").unwrap_or_default().trim();
        let err = tagged(t, "bash-stderr").unwrap_or_default().trim();
        let shown = [out, err].iter().filter(|x| !x.is_empty()).copied().collect::<Vec<_>>().join("\n");
        return (!shown.is_empty()).then(|| (Role::Output, clip(&shown, RESULT_CHARS)));
    }
    // Its turn's end says so.
    if t.starts_with(MARKER) {
        return None;
    }
    // Reminders can be appended to what was typed; the person's words stay.
    let own = without_tagged(s, "system-reminder");
    let own = own.trim();
    (!own.is_empty()).then(|| (Role::User, own.to_string()))
}

fn slash_command(s: &str) -> Option<String> {
    let name = tagged(s, "command-name")?.trim();
    let args = tagged(s, "command-args").map(str::trim).unwrap_or_default();
    Some(if args.is_empty() { name.to_string() } else { format!("{name} {args}") })
}

pub(super) fn tagged<'a>(s: &'a str, tag: &str) -> Option<&'a str> {
    let open = format!("<{tag}>");
    let close = format!("</{tag}>");
    let start = s.find(&open)? + open.len();
    let end = s[start..].find(&close).map(|i| start + i).unwrap_or(s.len());
    Some(&s[start..end])
}

fn without_tagged(s: &str, tag: &str) -> String {
    let open = format!("<{tag}>");
    let close = format!("</{tag}>");
    let mut out = String::new();
    let mut rest = s;
    while let Some(i) = rest.find(&open) {
        out.push_str(&rest[..i]);
        rest = match rest[i..].find(&close) {
            Some(j) => &rest[i + j + close.len()..],
            None => "",
        };
    }
    out.push_str(rest);
    out
}

fn strip_ansi(s: &str) -> String {
    let mut out = String::new();
    let mut chars = s.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '\u{1b}' {
            if chars.peek() == Some(&'[') {
                chars.next();
                while let Some(&n) = chars.peek() {
                    chars.next();
                    if n.is_ascii_alphabetic() {
                        break;
                    }
                }
            }
            continue;
        }
        out.push(c);
    }
    out
}

/// A call as a person is shown it, before it has run.
pub fn shown(full: &str, input: &Value) -> Tool {
    let kind = kind_of(full);
    let questions = if kind == ToolKind::Ask { hooks::questions(input) } else { Vec::new() };
    let (name, input, detail) = tool_use(full, input);
    Tool { kind, name, input, detail, questions, ..Default::default() }
}

/// The input by which a command is run outside Claude Code's own sandbox.
const SANDBOX_OFF: &str = "dangerouslyDisableSandbox";

/// All of a call for whoever is to allow it. Of a tool that is not Claude Code's own, or none that is known here, every input
/// is said by its name.
pub fn asks(full: &str, input: &Value) -> Call {
    let (what, shown, about): (_, &[&str], _) = match full {
        "Bash" => ("command", &[], "description"),
        "Edit" => ("file_path", &["old_string", "new_string"], ""),
        "Write" => ("file_path", &["content"], ""),
        "Read" => ("file_path", &[], ""),
        "Glob" | "Grep" => ("pattern", &[], ""),
        "WebFetch" => ("url", &[], ""),
        "WebSearch" => ("query", &[], ""),
        "Agent" | "Task" => ("prompt", &[], "description"),
        _ => return Call { sandbox_off: input[SANDBOX_OFF] == true, ..Call::of(input, "", &[], "") },
    };
    let mut call = Call::of(input, what, shown, about);
    let text = |k: &str| input[k].as_str().unwrap_or_default();
    call.change = match full {
        "Edit" => Some(diff(text("old_string"), text("new_string"))),
        "Write" => Some(diff("", text("content"))),
        _ => None,
    };
    // One that is no text is shown as it is.
    let odd = shown.iter().filter(|k| !input[**k].is_string() && !input[**k].is_null());
    call.others.extend(odd.map(|k| (k.to_string(), input[*k].to_string())));
    // As it is when it is not said.
    call.others.retain(|(_, value)| value != "false");
    // A yes alone is one, whatever stands there as a text.
    let is = |name: &str| input[name] == true;
    call.sandbox_off = is(SANDBOX_OFF) && call.takes(SANDBOX_OFF);
    call.background = is("run_in_background") && call.takes("run_in_background");
    call.everywhere = is("replace_all") && call.takes("replace_all");
    call.timeout_ms = input["timeout"].as_u64().filter(|_| full == "Bash");
    if call.timeout_ms.is_some() {
        call.others.retain(|(name, _)| name != "timeout");
    }
    call
}

fn tool_use(full: &str, input: &Value) -> (String, String, Option<String>) {
    // MCP tools are `mcp__<server>__<tool>`; the tool's own name is enough.
    let name = full.rsplit("__").next().unwrap_or(full).to_string();
    let s = |k: &str| input[k].as_str().map(str::to_string);
    let (headline, detail) = match full {
        // A command of several lines (a heredoc, a script) is shown whole: it is often the
        // file being written, which the terminal shows and the first line hides.
        "Bash" => {
            let command = s("command").unwrap_or_default();
            let detail =
                if command.trim().contains('\n') { Some(command.trim_end().to_string()) } else { s("description") };
            (Some(command), detail)
        }
        "Edit" => {
            (s("file_path"), Some(diff(&s("old_string").unwrap_or_default(), &s("new_string").unwrap_or_default())))
        }
        "Write" | "NotebookEdit" => (s("file_path"), s("content").or_else(|| s("new_source")).map(|c| diff("", &c))),
        "Read" => (s("file_path"), None),
        "Glob" | "Grep" => (
            s("pattern").map(|p| match s("path") {
                Some(path) => format!("{p} in {path}"),
                None => p,
            }),
            None,
        ),
        "WebFetch" => (s("url"), s("prompt")),
        "WebSearch" => (s("query"), None),
        "Agent" => (s("description"), s("prompt")),
        // The questions go whole, beside this.
        "AskUserQuestion" => (input["questions"][0]["question"].as_str().map(str::to_string), None),
        "Skill" => (s("skill"), s("args")),
        "SendMessage" => (s("summary").or_else(|| s("message")), s("message")),
        "TodoWrite" => {
            let todos = input["todos"].as_array().map(|t| t.len()).unwrap_or(0);
            let list = input["todos"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|t| {
                    let mark = match t["status"].as_str() {
                        Some("completed") => "[x]",
                        Some("in_progress") => "[~]",
                        _ => "[ ]",
                    };
                    t["content"].as_str().map(|c| format!("{mark} {c}"))
                })
                .collect::<Vec<_>>()
                .join("\n");
            (Some(format!("{todos} todos")), Some(list))
        }
        _ => {
            // Any other tool: its first string input, the rest as detail.
            let first = ["command", "file_path", "url", "pattern", "query", "description", "prompt", "task_id"]
                .iter()
                .find_map(|k| s(k))
                .or_else(|| input.as_object().into_iter().flatten().find_map(|(_, v)| v.as_str().map(str::to_string)));
            let detail = match input {
                Value::Object(m) if m.len() > 1 => serde_json::to_string_pretty(input).ok(),
                _ => None,
            };
            (first, detail)
        }
    };
    let headline =
        headline.map(|h| clip(h.lines().next().unwrap_or_default().trim(), HEADLINE_CHARS)).unwrap_or_default();
    let keep = match full {
        "Bash" | "Edit" | "Write" | "NotebookEdit" => EDIT_CHARS,
        _ => DETAIL_CHARS,
    };
    let detail = detail.map(|d| clip(&d, keep)).filter(|d| !d.trim().is_empty());
    (name, headline, detail)
}

pub(crate) fn diff(old: &str, new: &str) -> String {
    let mut out = Vec::new();
    for l in old.lines() {
        out.push(format!("- {l}"));
    }
    for l in new.lines() {
        out.push(format!("+ {l}"));
    }
    out.join("\n")
}

fn changed_files(result: &Value) -> Option<String> {
    let mut out = String::new();
    if let Some(files) = result["bashEditDiff"]["files"].as_array() {
        for f in files {
            push_file(&mut out, f["filePath"].as_str().unwrap_or("?"), &f["hunks"]);
        }
        if let Some(more) = result["bashEditDiff"]["moreFiles"].as_u64().filter(|m| *m > 0) {
            out.push_str(&format!("… {more} more files\n"));
        }
    } else if result["structuredPatch"].is_array() {
        push_file(&mut out, result["filePath"].as_str().unwrap_or("?"), &result["structuredPatch"]);
    }
    let out = out.trim_end();
    (!out.is_empty()).then(|| clip(out, EDIT_CHARS))
}

fn push_file(out: &mut String, path: &str, hunks: &Value) {
    let hunks = hunks.as_array().into_iter().flatten().collect::<Vec<_>>();
    if hunks.is_empty() {
        return;
    }
    out.push_str(&format!("=== {path}\n"));
    for h in hunks {
        out.push_str(&format!(
            "@@ -{},{} +{},{} @@\n",
            h["oldStart"].as_u64().unwrap_or(0),
            h["oldLines"].as_u64().unwrap_or(0),
            h["newStart"].as_u64().unwrap_or(0),
            h["newLines"].as_u64().unwrap_or(0)
        ));
        for l in h["lines"].as_array().into_iter().flatten() {
            out.push_str(l.as_str().unwrap_or_default());
            out.push('\n');
        }
    }
}

pub(crate) fn text(v: &Value) -> String {
    v.as_str().unwrap_or_default().to_string()
}

pub(crate) fn result_text(content: &Value) -> String {
    match content {
        Value::String(s) => s.clone(),
        Value::Array(parts) => parts
            .iter()
            .filter_map(|p| match p["type"].as_str() {
                Some("text") => p["text"].as_str().map(str::to_string),
                Some("image") => Some("[image]".to_string()),
                Some("tool_reference") => p["tool_name"].as_str().map(|n| format!("[tool {n} loaded]")),
                _ => None,
            })
            .collect::<Vec<_>>()
            .join("\n"),
        _ => String::new(),
    }
}

pub(crate) fn clip(s: &str, max: usize) -> String {
    match s.char_indices().nth(max) {
        Some((i, _)) => format!("{}…", &s[..i]),
        None => s.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Harness, NoFiles};
    use serde_json::json;

    /// What a person allows is all of it, by what it is and by the harness's names.
    #[test]
    fn a_held_call_says_all_that_it_is_given() {
        let asks = |tool: &str, input: Value| super::asks(tool, &input);
        let other = |c: &Call| c.others.iter().map(|(k, v)| format!("{k}={v}")).collect::<Vec<_>>().join(" ");
        let input = json!({"command": "git status\nrm -rf ~/work", "description": "Look", "timeout": 600000,
            "run_in_background": false, "dangerouslyDisableSandbox": true, "later": 1});
        let c = asks("Bash", input);
        assert_eq!((c.what.as_str(), c.about.as_str(), c.sandbox_off), ("git status\nrm -rf ~/work", "Look", true));
        assert_eq!((other(&c).as_str(), c.timeout_ms, c.background), ("later=1", Some(600_000), false));
        assert!(asks("Bash", json!({"command": "ls", "run_in_background": true})).background);
        // As long as it is on, that is no news; and what is no yes or no is shown as it is.
        let c = asks("Bash", json!({"command": "ls", "dangerouslyDisableSandbox": false}));
        assert_eq!((c.sandbox_off, other(&c).as_str()), (false, ""));
        let c = asks("Bash", json!({"command": "ls", "dangerouslyDisableSandbox": "true"}));
        assert_eq!((c.sandbox_off, other(&c).as_str()), (false, "dangerouslyDisableSandbox=true"));
        let c = asks("Edit", json!({"file_path": "/a", "old_string": "x", "new_string": "y", "replace_all": true}));
        assert_eq!(
            (c.what.as_str(), c.change.as_deref(), c.everywhere, other(&c).as_str()),
            ("/a", Some("- x\n+ y"), true, "")
        );
        // However long it is, and with its empty lines, as more may stand under them.
        let long = format!("{}\n\n", "x\n".repeat(150_000));
        let c = asks("Write", json!({"file_path": "/a", "content": long}));
        assert_eq!(c.change.unwrap().lines().count(), 150_002);
        let c = asks("Edit", json!({"file_path": "/a", "old_string": ["x"], "new_string": "y"}));
        assert_eq!((c.change.as_deref(), other(&c).as_str()), (Some("+ y"), r#"old_string=["x"]"#));
        // A server's tool may mean anything by its names, and by a no too.
        let c = asks("mcp__mail__send", json!({"to": "crew@example.org", "url": "https://x", "dry_run": false}));
        assert_eq!((c.what.as_str(), other(&c).as_str()), ("", "to=crew@example.org url=https://x dry_run=false"));
        assert_eq!(other(&asks("Bash", json!({"command": ["rm", "x"]}))), r#"command=["rm","x"]"#);
    }

    #[test]
    fn a_switch_is_read_from_the_command_s_answer_and_not_from_words_that_quote_it() {
        let user = |content: Value| model("user", &serde_json::json!({"message": {"content": content}}));
        let answer = "<local-command-stdout>Set model to `haiku (claude-haiku-5-5)`</local-command-stdout>";
        assert_eq!(user(answer.into()), Some((Some("claude-haiku-5-5".into()), None)));
        assert_eq!(user(format!("what does {answer} mean?").into()), None);
        let result = serde_json::json!([{"type": "tool_result", "tool_use_id": "t", "content": answer}]);
        assert_eq!(user(result), None);
    }

    /// The hook of an edit has the file as it was; its line has it too, or null. Either comes first.
    #[test]
    fn a_file_before_an_edit_is_kept_only_when_the_call_s_line_lacks_it() {
        let claude = super::super::Claude;
        let hook = |call: &str| {
            let body = serde_json::json!({"hook_event_name": "PostToolUse", "session_id": "s", "tool_use_id": call,
                "duration_ms": 12, "permission_mode": "plan", "tool_response": {"originalFile": "old"}});
            claude.observer().unwrap().hook(&body, &NoFiles).unwrap()
        };
        let line = |call: &str, had: Value| {
            serde_json::json!({"type": "user", "uuid": call, "toolUseResult": {"originalFile": had},
                "message": {"content": [{"type": "tool_result", "tool_use_id": call}]}})
            .to_string()
        };
        let kept = |facts: Vec<Fact>| {
            facts.into_iter().find_map(|f| if let Body::Before { call, .. } = f.body { Some(call) } else { None })
        };
        let mut st = ParseState::default();
        let read = |st: &mut ParseState, l: String| {
            let records = claude.records().unwrap();
            kept(records.facts(&records.read(&l, true).unwrap(), st))
        };
        for (call, had, wanted) in [("a", Value::Null, Some("a")), ("b", "old".into(), None)] {
            let (id, text) = hook(call).before.unwrap();
            assert_eq!(st.before(&id, text), None, "until the line is read");
            assert_eq!(read(&mut st, line(call, had)).as_deref(), wanted);
        }
        assert_eq!(read(&mut st, line("c", Value::Null)), None);
        let (id, text) = hook("c").before.unwrap();
        assert_eq!(kept(st.before(&id, text).into_iter().collect()).as_deref(), Some("c"));
        // What only the hook has of the call goes on the call's item.
        let Body::Item(i) = &hook("a").facts[1].body else { panic!("no item") };
        let made = i.tool.as_ref().unwrap().made.as_ref().unwrap();
        assert_eq!((i.id.as_str(), made.duration_ms, made.mode.as_str()), ("a", Some(12), "plan"));
    }

    /// A person reads where a fork came from, and it is no prompt that begins a turn.
    #[test]
    fn a_fork_s_notice_is_an_item_and_no_prompt() {
        let claude = super::super::Claude;
        let records = claude.records().unwrap();
        let mut fork = records.restore(Default::default());
        let lines = fork.notice(&mut || "n1".into(), "2026-12-25T00:00:00Z", "Forked: a to b.");
        let read = records.read(&lines[0], true).unwrap();
        assert!(read.kept);
        let facts = records.facts(&read, &mut ParseState::default());
        let [Fact { body: Body::Item(i), time_ms: Some(_) }] = &facts[..] else { panic!("{facts:?}") };
        assert_eq!((i.role, i.text.as_str()), (Role::Notice, "Forked: a to b."));
    }

    /// The items of a line of this kind.
    fn read(kind: &str, line: Value) -> Vec<Item> {
        items(kind, "u", &line, &mut ParseState::default())
    }

    fn user(content: Value) -> Value {
        json!({"message": {"role": "user", "content": content}})
    }

    fn shown(line: Value) -> Vec<(Role, String)> {
        read("user", line).into_iter().map(|i| (i.role, i.text)).collect()
    }

    fn call(name: &str, input: Value) -> Tool {
        let line = json!({"message": {"content": [{"type": "tool_use", "id": "t", "name": name, "input": input}]}});
        *read("assistant", line).remove(0).tool.unwrap()
    }

    #[test]
    fn transcript_lines_become_a_conversation() {
        assert_eq!(shown(user("run the tests".into())), [(Role::User, "run the tests".into())]);
        let assistant = json!({"message": {"content": [
            {"type": "thinking", "thinking": "hm"},
            {"type": "text", "text": "Running them."},
            {"type": "tool_use", "id": "t1", "name": "Bash", "input": {"command": "cargo test", "description": "Run the suite"}}]}});
        let items = read("assistant", assistant);
        assert_eq!(items.iter().map(|i| i.role).collect::<Vec<_>>(), [Role::Thinking, Role::Assistant, Role::Tool]);
        assert_eq!(
            (items[1].id.as_str(), items[1].text.as_str(), items[2].id.as_str()),
            ("u#1", "Running them.", "t1")
        );
        let bash = items[2].tool.as_ref().unwrap();
        assert_eq!((bash.kind, bash.name.as_str(), bash.input.as_str()), (ToolKind::Shell, "Bash", "cargo test"));
        assert_eq!(bash.detail.as_deref(), Some("Run the suite"));
        let heredoc =
            call("Bash", json!({"command": "cat > a.txt <<'EOF'\nalpha\nbeta\nEOF", "description": "Write a.txt"}));
        assert_eq!(heredoc.input, "cat > a.txt <<'EOF'");
        assert_eq!(heredoc.detail.as_deref(), Some("cat > a.txt <<'EOF'\nalpha\nbeta\nEOF"));
        // Edits and scripts are kept whole well past other details, for the full-screen view.
        let long = "line\n".repeat(2000);
        let script = call("Bash", json!({"command": format!("cat > a <<'EOF'\n{long}EOF")}));
        assert!(script.detail.unwrap().ends_with("line\nEOF"));
        let write = call("Write", json!({"file_path": "a", "content": long}));
        assert_eq!(write.detail.unwrap().lines().count(), 2000);
        let other = call("Agent", json!({"description": "d", "prompt": long}));
        assert_eq!(other.detail.unwrap().chars().count(), 4001);
        // a long one-line command is kept whole
        let long = format!("git commit -m \"{}\"", "x".repeat(600));
        assert_eq!(call("Bash", json!({"command": long.clone()})).input, long);
        let result =
            json!([{"type": "tool_result", "tool_use_id": "t1", "content": "x".repeat(5000), "is_error": true}]);
        let r = read("user", user(result)).remove(0);
        let t = r.tool.unwrap();
        assert_eq!((r.id.as_str(), t.status), ("t1", ToolStatus::Failed));
        assert_eq!(t.output.unwrap().chars().count(), 4001);
    }

    #[test]
    fn a_result_carries_the_diff_of_the_files_the_call_changed() {
        let diff = |result: Value| {
            let mut line = user(json!([{"type": "tool_result", "tool_use_id": "t", "content": "ok"}]));
            line["toolUseResult"] = result;
            read("user", line).remove(0).tool.unwrap().diff
        };
        let bash = json!({"stdout": "ok", "bashEditDiff": {"changedFiles": ["/w/a.rs"], "moreFiles": 1,
            "files": [{"filePath": "/w/a.rs", "hunks": [{"oldStart": 3, "oldLines": 2, "newStart": 3, "newLines": 2,
                "lines": [" fn main() {", "-    old();", "+    new();"]}]}]}});
        assert_eq!(
            diff(bash).as_deref(),
            Some("=== /w/a.rs\n@@ -3,2 +3,2 @@\n fn main() {\n-    old();\n+    new();\n… 1 more files")
        );
        let edit = json!({"filePath": "/w/b.nix", "structuredPatch": [{"oldStart": 1, "oldLines": 1, "newStart": 1,
            "newLines": 1, "lines": ["-x", "+y"]}]});
        assert_eq!(diff(edit).as_deref(), Some("=== /w/b.nix\n@@ -1,1 +1,1 @@\n-x\n+y"));
        assert_eq!(diff(json!({"stdout": "ok"})), None);
    }

    #[test]
    fn tool_calls_name_what_matters() {
        let said = |name: &str, input: Value| {
            let t = call(name, input);
            (t.name, t.input, t.detail)
        };
        // every question with its options, however long
        let options: Vec<Value> =
            (0..4).map(|n| json!({"label": format!("{n}"), "description": "d".repeat(1500)})).collect();
        let ask = json!({"questions": [
            {"header": "Principal", "question": "Who decides?", "multiSelect": false, "options": options},
            {"question": "Which backends?", "multiSelect": true, "options": [{"label": "tailnet"}, {"label": "iroh"}]}]});
        let ask = call("AskUserQuestion", ask);
        assert_eq!((ask.kind, ask.input.as_str(), ask.detail), (ToolKind::Ask, "Who decides?", None));
        let q = &ask.questions;
        assert_eq!((q.len(), q[0].header.as_str(), q[0].options.len(), q[1].multi), (2, "Principal", 4, true));
        assert_eq!(q[0].options[3].1.len(), 1500);
        assert_eq!(
            said("Edit", json!({"file_path": "a.rs", "old_string": "x\nz", "new_string": "y"})),
            ("Edit".into(), "a.rs".into(), Some("- x\n- z\n+ y".into()))
        );
        assert_eq!(said("WebSearch", json!({"query": "tsnet android", "mode": "standard"})).1, "tsnet android");
        assert_eq!(said("Grep", json!({"pattern": "fn main", "path": "src"})).1, "fn main in src");
        let mcp = said("mcp__plugin_x_playwright__browser_navigate", json!({"url": "http://h"}));
        assert_eq!((mcp.0.as_str(), mcp.1.as_str()), ("browser_navigate", "http://h"));
        let todo = json!({"todos": [{"content": "a", "status": "completed"}, {"content": "b", "status": "pending"}]});
        let todo = said("TodoWrite", todo);
        assert_eq!((todo.1.as_str(), todo.2.as_deref()), ("2 todos", Some("[x] a\n[ ] b")));
        let unknown = said("Frob", json!({"n": 3, "what": "thing"}));
        assert_eq!(unknown.1, "thing");
        assert!(unknown.2.is_some());
    }

    #[test]
    fn what_claude_code_writes_into_user_lines_is_made_readable() {
        let peer = "Another Claude session sent a message:\nReply with just the word osprey.\n\nThis came from another Claude session \u{2014} not typed by your user.";
        assert_eq!(shown(user(peer.into())), [(Role::Message, "Reply with just the word osprey.".into())]);
        let note = "<task-notification>\n<task-id>a0</task-id>\n<status>completed</status>\n<summary>Agent \"Verify hooks\" finished</summary>\n<result>…</result>\n</task-notification>";
        assert_eq!(
            shown(user(note.into())),
            [(Role::Notice, "Background task: Agent \"Verify hooks\" finished".into())]
        );
        let cmd = "<command-name>/model</command-name>\n            <command-message>model</command-message>\n            <command-args>haiku</command-args>";
        assert_eq!(shown(user(cmd.into())), [(Role::Notice, "/model haiku".into())]);
        let prompted = "<command-message>yajna:project</command-message>\n<command-name>/yajna:project</command-name>\n<command-args>green tea steeping</command-args>";
        assert_eq!(shown(user(prompted.into())), [(Role::User, "/yajna:project green tea steeping".into())]);
        assert!(shown(user("<local-command-stdout>(no content)</local-command-stdout>".into())).is_empty());
        assert_eq!(
            shown(user("<local-command-stdout>\u{1b}[2mCompacted\u{1b}[22m</local-command-stdout>".into())),
            [(Role::Output, "Compacted".into())]
        );
        assert!(shown(user("<local-command-caveat>The command below…</local-command-caveat>".into())).is_empty());
        assert_eq!(shown(user("<bash-input>pwd</bash-input>".into())), [(Role::User, "! pwd".into())]);
        assert_eq!(
            shown(user("<bash-stdout>/tmp</bash-stdout><bash-stderr></bash-stderr>".into())),
            [(Role::Output, "/tmp".into())]
        );
        assert_eq!(
            shown(user("fix it\n<system-reminder>be careful</system-reminder>".into())),
            [(Role::User, "fix it".into())]
        );
        let mut meta = user(json!([{"type": "text", "text": "Base directory for this skill: /x"}]));
        meta["isMeta"] = true.into();
        assert!(shown(meta).is_empty());
        let image = json!([{"type": "tool_result", "tool_use_id": "t",
            "content": [{"type": "image", "source": {"data": "AAAA"}}, {"type": "text", "text": "ok"}]}]);
        let image = read("user", user(image)).remove(0).tool.unwrap();
        assert_eq!(image.output.as_deref(), Some("[image]\nok"));
        // The summary of a compaction is Claude Code's, not a prompt (EXP-20261128-rjdjkt).
        let mut summary = user("This session is being continued from a previous conversation.\n".into());
        summary["isCompactSummary"] = true.into();
        let told = "This session is being continued from a previous conversation.";
        assert_eq!(shown(summary), [(Role::Summary, told.into())]);
    }

    /// Typed while Claude works, a prompt is in the talk where Claude was given it, and begins no turn. What
    /// else is queued, and the queue's own lines, are none.
    #[test]
    fn a_prompt_typed_during_a_turn_is_an_item_and_no_turn() {
        let queued = |more: Value| {
            let mut a = json!({"type": "queued_command", "commandMode": "prompt", "source_uuid": "s",
                "origin": {"kind": "human"}, "prompt": "and the docs"});
            more.as_object().unwrap().iter().for_each(|(k, v)| a[k] = v.clone());
            let raw = json!({"type": "attachment", "uuid": "q", "sessionId": "s1", "attachment": a,
                "timestamp": "2026-12-25T00:00:00Z"});
            let records = super::super::Claude.records().unwrap();
            let raw = raw.to_string();
            let facts = records.facts(&records.read(&raw, true).unwrap(), &mut ParseState::default());
            facts.into_iter().map(|f| f.body).collect::<Vec<_>>()
        };
        let typed = |more: Value| match &queued(more)[..] {
            [Body::Item(i)] => {
                assert_eq!((i.id.as_str(), i.role, i.joined, i.parent.as_str()), ("q#0", Role::User, true, ""));
                i.text.clone()
            }
            other => panic!("{other:?}"),
        };
        assert_eq!(typed(json!({})), "and the docs");
        assert_eq!(typed(json!({"origin": null})), "and the docs");
        let photo = json!([{"type": "image", "source": {}}, {"type": "text", "text": "look"}]);
        assert_eq!(typed(json!({"prompt": photo})), "look");
        for other in [
            json!({"commandMode": "task-notification", "origin": {"kind": "task-notification"}}),
            json!({"commandMode": "bash"}),
            json!({"type": "environment"}),
        ] {
            assert!(queued(other).is_empty());
        }
        let line = json!({"type": "queue-operation", "operation": "enqueue", "content": "and the docs"}).to_string();
        let records = super::super::Claude.records().unwrap();
        assert!(records.facts(&records.read(&line, true).unwrap(), &mut ParseState::default()).is_empty());
    }

    #[test]
    fn a_system_line_shows_only_where_it_adds_something() {
        let shown = |line: Value| read("system", line).into_iter().map(|i| (i.role, i.text)).collect::<Vec<_>>();
        assert!(shown(json!({"subtype": "turn_duration", "durationMs": 5})).is_empty());
        assert!(shown(json!({"subtype": "away_summary", "content": "Planning…"})).is_empty());
        let slash = "<command-name>/context</command-name>\n<command-args></command-args>";
        assert_eq!(shown(json!({"subtype": "local_command", "content": slash})), [(Role::Notice, "/context".into())]);
        let mark = |kind: &str, line: Value| {
            let raw = json!({"type": kind, "uuid": "u", "subtype": line["subtype"], "content": line["content"], "message": line["message"]});
            let records = super::super::Claude.records().unwrap();
            let raw = raw.to_string();
            let said = records.facts(&records.read(&raw, true).unwrap(), &mut ParseState::default());
            said.into_iter().find_map(|f| if let Body::Mark(m) = f.body { Some(m) } else { None })
        };
        let did = |reply: &str| Some(Mark::Did { id: "u".into(), reply: reply.into() });
        let compacted = "<local-command-stdout>\u{1b}[2mCompacted\u{1b}[22m</local-command-stdout>";
        assert_eq!(mark("user", json!({"message": {"content": compacted}})), did("Compacted"));
        assert_eq!(mark("system", json!({"subtype": "local_command", "content": compacted})), did("Compacted"));
        assert_eq!(mark("system", json!({"subtype": "local_command", "content": slash})), None);
        let unknown = "Unknown command: /nosuchthing";
        assert_eq!(mark("system", json!({"subtype": "informational", "content": unknown})), did(unknown));
        assert_eq!(mark("system", json!({"subtype": "informational", "content": "Something"})), None);
        // Headless, what a command answers is such a line too ([[EXP-20261229-26appq]]).
        let said = |t: &str| shown(json!({"subtype": "local_command", "content": t}));
        let answer = "<local-command-stdout>Current model: \u{1b}[1mSonnet\u{1b}[22m</local-command-stdout>";
        assert_eq!(said(answer), [(Role::Output, "Current model: Sonnet".into())]);
        let error = "<local-command-stderr>Error: No messages to compact</local-command-stderr>";
        assert_eq!(said(error), [(Role::Output, "Error: No messages to compact".into())]);
        assert!(said("<local-command-stdout></local-command-stdout>").is_empty());
        assert_eq!(said("/exit"), [(Role::Notice, "/exit".into())]);
        assert_eq!(
            shown(json!({"subtype": "compact_boundary", "content": "Conversation compacted"})),
            [(Role::Notice, "Conversation compacted".into())]
        );
    }

    /// What ended a turn is said by the turn, and once: neither the marker an interrupt leaves nor an
    /// error of the API's is an item beside it.
    #[test]
    fn an_interrupt_and_an_api_error_end_the_turn_and_are_no_items() {
        let bodies = |line: Value| {
            let records = super::super::Claude.records().unwrap();
            let raw = line.to_string();
            let read = records.read(&raw, true).unwrap();
            records.facts(&read, &mut ParseState::default()).into_iter().map(|f| f.body).collect::<Vec<_>>()
        };
        let marker = json!({"type": "user", "uuid": "a",
            "message": {"content": [{"type": "text", "text": "[Request interrupted by user]"}]}});
        assert!(matches!(&bodies(marker)[..], [Body::Mark(Mark::End { reason: Reason::Interrupted, .. })]));
        let error = json!({"type": "assistant", "uuid": "b", "isApiErrorMessage": true, "message": {"model": "<synthetic>",
            "content": [{"type": "text", "text": "API Error: 529 Overloaded"}]}});
        let said = bodies(error);
        assert!(matches!(&said[..], [Body::Mark(Mark::Failed { error })] if error.contains("529")), "{said:?}");
    }
}
