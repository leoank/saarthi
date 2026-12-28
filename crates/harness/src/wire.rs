//! Facts as they go over the wire and into the hub's store (`saarthi.event.v2`). What is not for the
//! wire is left out: a mark is made into a turn first, and what a session is (its mode, its tasks) goes
//! with the session.

use saarthi_proto::control::v2 as control;
use saarthi_proto::event::v1::{self, Launch};
use saarthi_proto::event::v2::{self, fact::Body as Wire};

use crate::fact::{
    Agent, AgentState, Body, Fact, Item, Message, Reason, Role, Sender, Tool, ToolKind, ToolStatus, Turn, Usage, Window,
};
use crate::{Caps, Origin, Record};

/// How much of a session's first prompt and of its latest reply a list shows.
pub const PROMPT_CHARS: usize = 300;
pub const REPLY_CHARS: usize = 280;

/// The start of a text on one line.
pub fn opening(text: &str, chars: usize) -> String {
    let flat = text.split_whitespace().collect::<Vec<_>>().join(" ");
    match flat.char_indices().nth(chars) {
        Some((at, _)) => format!("{}…", &flat[..at]),
        None => flat,
    }
}

/// How much is told of why a model does not answer.
const WHY_CHARS: usize = 120;

/// Why a request failed, in one short line: the words of a provider, or of whoever is at that address. A body of JSON is told by
/// its message, and what could be a key or the name of one request is left out.
pub fn shortly(why: &str) -> String {
    let (before, body) = why.split_at(why.find('{').unwrap_or(why.len()));
    let body: Option<serde_json::Value> = serde_json::from_str(body).ok();
    let message = body.as_ref().and_then(|b| b["error"]["message"].as_str().or(b["message"].as_str()));
    let said = message.map_or_else(|| why.to_string(), |m| format!("{before}{m}"));
    let secret = |word: &str| {
        let word = word.trim_matches(|c: char| !c.is_alphanumeric());
        let (digit, letter) = (|c: char| c.is_ascii_digit(), |c: char| c.is_ascii_alphabetic());
        word.starts_with("sk-") || word.chars().count() >= 16 && word.contains(digit) && word.contains(letter)
    };
    let words = said.split_whitespace().map(|w| if secret(w) { "…" } else { w });
    opening(&words.collect::<Vec<_>>().join(" "), WHY_CHARS)
}

/// What a record says, as the facts of one event. The same record gives the same facts again, so the
/// hub can read it a second time and put them in the place of the first.
pub fn of_record(record: &Record, facts: &[Fact]) -> Vec<v2::Fact> {
    // A message names its model with its usage; only a switch says it alone.
    let answer = facts.iter().any(|f| matches!(f.body, Body::Usage(_)));
    let said = facts.iter().filter_map(|f| match &f.body {
        Body::Item(i) => Some(Wire::Item(item(i, &record.id))),
        Body::Usage(u) => Some(Wire::Usage(usage(u))),
        Body::Model { id, effort } if !answer => {
            Some(Wire::State(v2::State { model: id.clone(), effort: effort.clone(), ..Default::default() }))
        }
        Body::Agent(a) => Some(Wire::Agent(agent(a))),
        _ => None,
    });
    said.map(fact).collect()
}

/// What a hook says that no line does, kept under `id`: its items, and which agents work.
pub fn of_hook(facts: &[Fact], id: &str) -> Vec<v2::Fact> {
    let said = facts.iter().filter_map(|f| match &f.body {
        Body::Item(i) => Some(Wire::Item(item(i, id))),
        Body::AtWork(agents) => Some(Wire::AtWork(v2::AtWork { agents: agents.clone() })),
        _ => None,
    });
    said.map(fact).collect()
}

/// What the file of an agent says, when it does.
pub fn of_agent(fact: &Fact) -> Option<v2::Fact> {
    if let Body::Agent(a) = &fact.body { Some(self::fact(Wire::Agent(agent(a)))) } else { None }
}

/// What a harness says beside its records, for one that keeps none and for what no record has; `None` for
/// what is not for the wire, or goes with the session.
pub fn said(body: &Body) -> Option<v2::Fact> {
    let state = match body {
        Body::Item(i) => return Some(fact(Wire::Item(item(i, "")))),
        Body::Usage(u) => return Some(fact(Wire::Usage(usage(u)))),
        Body::Context { used, max, percentage } => {
            let context = v2::Context { used: *used, max: *max, percentage: *percentage };
            v2::State { context: Some(context), ..Default::default() }
        }
        Body::Windows(w) => v2::State { windows: Some(windows(w)), ..Default::default() },
        _ => return None,
    };
    Some(fact(Wire::State(state)))
}

pub fn windows(windows: &[Window]) -> v2::Windows {
    let window = |w: &Window| v2::Window { name: w.name.clone(), used_pct: w.used_pct, resets_s: w.resets_s };
    v2::Windows { windows: windows.iter().map(window).collect() }
}

/// A fact of one event.
pub fn fact(body: Wire) -> v2::Fact {
    v2::Fact { body: Some(body) }
}

/// An item, named after its record when it has no name of its own.
pub fn item(i: &Item, record: &str) -> v2::Item {
    let role = match i.role {
        Role::User => v2::Role::User,
        Role::Assistant => v2::Role::Assistant,
        Role::Thinking => v2::Role::Thinking,
        Role::Tool => v2::Role::Tool,
        Role::Notice => v2::Role::Notice,
        Role::Summary => v2::Role::Summary,
        Role::Output => v2::Role::Output,
        Role::Message => v2::Role::Message,
    };
    v2::Item {
        id: if i.id.is_empty() { record.into() } else { i.id.clone() },
        role: role.into(),
        text: i.text.clone(),
        tool: i.tool.as_deref().map(tool),
        parent: i.parent.clone(),
        message: i.message.as_ref().map(message),
        joined: i.joined,
    }
}

fn message(m: &Message) -> v2::Message {
    let from = match m.from {
        Sender::Session => v2::From::Session,
        Sender::Agent => v2::From::Agent,
        Sender::Parent => v2::From::Parent,
    };
    v2::Message { from: from.into(), agent: m.agent.clone(), report: m.report }
}

/// What a record says of an agent; the hub adds the rest.
pub fn agent(a: &Agent) -> v2::Agent {
    let state = a.state.map_or(v2::AgentState::Unspecified, |(state, _)| match state {
        AgentState::Working => v2::AgentState::Working,
        AgentState::Waiting => v2::AgentState::Waiting,
        AgentState::Done => v2::AgentState::Done,
        AgentState::Failed => v2::AgentState::Failed,
        AgentState::Limit => v2::AgentState::Limit,
        AgentState::Stopped => v2::AgentState::Stopped,
        AgentState::Lost => v2::AgentState::Lost,
    });
    v2::Agent {
        id: a.id.clone(),
        name: a.name.clone(),
        r#type: a.kind.clone(),
        model: a.model.clone(),
        parent: a.parent.clone(),
        call: a.call.clone(),
        state: state.into(),
        error: a.error.clone(),
        report: a.report.clone(),
        since_ms: a.state.map_or(0, |(_, at)| at),
        ..Default::default()
    }
}

/// A call that waits for a person, as the hub and a machine that answers for itself say it.
pub fn call(c: crate::fact::Call) -> control::Call {
    control::Call {
        what: c.what,
        others: c.others.into_iter().map(|(name, value)| control::Input { name, value }).collect(),
        about: c.about,
        sandbox_off: c.sandbox_off,
        background: c.background,
        timeout_ms: c.timeout_ms.unwrap_or_default(),
        everywhere: c.everywhere,
        change: c.change,
    }
}

pub fn tool(t: &Tool) -> v2::Tool {
    let kind = match t.kind {
        ToolKind::Other => v2::ToolKind::Unspecified,
        ToolKind::Shell => v2::ToolKind::Shell,
        ToolKind::Read => v2::ToolKind::Read,
        ToolKind::Edit => v2::ToolKind::Edit,
        ToolKind::Write => v2::ToolKind::Write,
        ToolKind::Search => v2::ToolKind::Search,
        ToolKind::Fetch => v2::ToolKind::Fetch,
        ToolKind::Agent => v2::ToolKind::Agent,
        ToolKind::Todo => v2::ToolKind::Todo,
        ToolKind::Ask => v2::ToolKind::Ask,
    };
    let status = match t.status {
        ToolStatus::Running => v2::ToolStatus::Unspecified,
        ToolStatus::Ok => v2::ToolStatus::Ok,
        ToolStatus::Failed => v2::ToolStatus::Failed,
    };
    let option =
        |(label, description): &(String, String)| v2::Option { label: label.clone(), description: description.clone() };
    let question = |q: &crate::Question| v2::Question {
        text: q.text.clone(),
        header: q.header.clone(),
        multi: q.multi,
        options: q.options.iter().map(option).collect(),
    };
    v2::Tool {
        kind: kind.into(),
        name: t.name.clone(),
        input: t.input.clone(),
        detail: t.detail.clone(),
        questions: t.questions.iter().map(question).collect(),
        diff: t.diff.clone(),
        status: status.into(),
        output: t.output.clone(),
        made: t.made.as_ref().map(|m| v2::Made {
            duration_ms: m.duration_ms,
            mode: m.mode.clone(),
            context_json: m.context.as_ref().map(|c| c.to_string()).unwrap_or_default(),
        }),
    }
}

fn usage(u: &Usage) -> v2::Usage {
    v2::Usage {
        message: u.message.clone(),
        model: u.model.clone(),
        effort: u.effort.clone(),
        agent: u.agent.clone(),
        input: u.input,
        output: u.output,
        cache_read: u.cache_read,
        cache_write: u.cache_write,
        cache_write_1h: u.cache_write_1h,
        tool_uses: u.tool_uses,
        request: u.request.clone(),
    }
}

/// A turn, `last` the last record of its own thread, which only who reads the records knows.
pub fn turn(t: &Turn, last: &str) -> v2::Turn {
    let ended = t.ended.as_ref().map(|e| {
        let reason = match e.reason {
            Reason::Done => v2::Reason::Done,
            Reason::Interrupted => v2::Reason::Interrupted,
            Reason::Error => v2::Reason::Error,
            Reason::Killed => v2::Reason::Killed,
            Reason::Ended => v2::Reason::Ended,
        };
        let (reply, error) = match e.reason {
            Reason::Error => (String::new(), e.reply.clone()),
            _ => (e.reply.clone(), String::new()),
        };
        v2::Ended {
            reason: reason.into(),
            reply,
            error,
            duration_ms: e.duration_ms,
            maybe_early: e.maybe_early,
            last_record: last.into(),
            at_quota: None,
        }
    });
    v2::Turn { id: t.id.clone(), ended }
}

/// A request that a node holds, as a fact of its session.
pub fn request(p: &v1::PendingRequest) -> v2::Request {
    let kind = match p.kind() {
        v1::PendingKind::Permission => v2::RequestKind::Permission,
        v1::PendingKind::Question => v2::RequestKind::Question,
        v1::PendingKind::Unspecified => v2::RequestKind::Unspecified,
    };
    v2::Request {
        id: p.id.clone(),
        kind: kind.into(),
        tool: p.tool_name.clone(),
        input_json: p.tool_input_json.clone(),
    }
}

/// How it ended, as another. The reasons have the same numbers in both.
pub fn request_closed(c: &v1::PendingClosed) -> v2::RequestClosed {
    let v1::PendingClosed { pending_id, reason, by, decision } = c.clone();
    v2::RequestClosed { id: pending_id, reason, by, decision }
}

/// The same back, for who watches in the words of before.
pub fn pending_closed(c: &v2::RequestClosed) -> v1::PendingClosed {
    let v2::RequestClosed { id, reason, by, decision } = c.clone();
    v1::PendingClosed { pending_id: id, reason, by, decision }
}

/// How a session came to be, by what the node calls it.
pub fn origin(launch: Launch) -> Origin {
    match launch {
        Launch::Spawned => Origin::Spawned,
        Launch::Wrapper => Origin::Wrapped,
        Launch::Bare | Launch::Unspecified => Origin::Bare,
    }
}

pub fn caps(c: &Caps) -> v2::Caps {
    v2::Caps {
        interrupt: c.interrupt,
        steer: c.steer,
        gate: c.gate,
        questions: c.questions,
        modes: c.modes.clone(),
        models: c.models,
        efforts: c.efforts.clone(),
        resume: c.resume,
        fork: c.fork,
        tasks: c.tasks,
        stop_task: c.stop_task,
        suggestions: c.suggestions,
        windows: c.windows,
        dialogs: c.dialogs,
        agents: c.agents,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::claude::Claude;
    use crate::{Harness, ParseState};
    use serde_json::json;

    fn said(line: serde_json::Value) -> Vec<Wire> {
        let (raw, records) = (line.to_string(), Claude.records().unwrap());
        let record = records.read(&raw, true).unwrap();
        let facts = records.facts(&record, &mut ParseState::default());
        of_record(&record, &facts).into_iter().filter_map(|f| f.body).collect()
    }

    #[test]
    fn why_a_model_does_not_answer_is_one_short_line_with_no_key_in_it() {
        assert_eq!(shortly(r#"429: {"type":"rate_limit_error","message":"slow\ndown"}"#), "429: slow down");
        assert_eq!(shortly(r#"{"error":{"message":"no"}}"#), "no");
        assert_eq!(
            shortly("Connection error.: other side closed (UND_ERR_SOCKET)"),
            "Connection error.: other side closed (UND_ERR_SOCKET)"
        );
        assert_eq!(shortly("bad key sk-abc, req_011CQxyz0123456789 (api.openai.com)"), "bad key … … (api.openai.com)");
        assert_eq!(shortly(&"word ".repeat(99)).chars().count(), WHY_CHARS + 1);
        assert_eq!(shortly("{ no json"), "{ no json");
    }

    #[test]
    fn an_answer_is_its_items_and_its_usage_with_the_model_once() {
        let line = json!({"type": "assistant", "uuid": "u1", "gitBranch": "main", "effort": "high", "requestId": "r1",
            "isSidechain": true, "agentId": "a", "message": {"id": "m1", "model": "claude-opus-5-5", "stop_reason": "tool_use",
            "usage": {"input_tokens": 1, "output_tokens": 2, "cache_read_input_tokens": 3, "cache_creation_input_tokens": 9,
                      "cache_creation": {"ephemeral_5m_input_tokens": 4, "ephemeral_1h_input_tokens": 5}},
            "content": [{"type": "text", "text": "Looking."},
                        {"type": "tool_use", "id": "t1", "name": "Bash", "input": {"command": "ls"}}]}});
        let got = said(line);
        let [Wire::Item(text), Wire::Item(call), Wire::Usage(u)] = &got[..] else { panic!("{got:?}") };
        assert_eq!((text.id.as_str(), text.role(), text.parent.as_str()), ("u1#0", v2::Role::Assistant, "a"));
        assert_eq!((call.id.as_str(), call.tool.as_ref().unwrap().kind()), ("t1", v2::ToolKind::Shell));
        let counted = v2::Usage {
            message: "m1".into(),
            model: "claude-opus-5-5".into(),
            effort: "high".into(),
            agent: "a".into(),
            input: 1,
            output: 2,
            cache_read: 3,
            cache_write: 9,
            cache_write_1h: 5,
            tool_uses: 1,
            request: "r1".into(),
        };
        assert_eq!(*u, counted);
    }

    #[test]
    fn a_switch_names_a_model_and_an_error_is_no_message_of_one() {
        let switch = json!({"type": "user", "uuid": "u2", "message": {"role": "user",
            "content": "<local-command-stdout>Set model to `sonnet (claude-sonnet-5-5)`</local-command-stdout>"}});
        let got = said(switch);
        assert!(
            matches!(&got[..], [Wire::State(s), Wire::Item(_)] if s.model.as_deref() == Some("claude-sonnet-5-5")),
            "{got:?}"
        );
        let refused = json!({"type": "assistant", "uuid": "u3", "isApiErrorMessage": true, "message": {"id": "m2",
            "model": "<synthetic>", "usage": {"input_tokens": 0}, "content": [{"type": "text", "text": "no such model"}]}});
        assert!(said(refused).is_empty(), "its turn's end says it");
    }
}
