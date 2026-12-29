//! What a session's facts come to for a person: its items as clients show them, its usage by model, what
//! each turn took and cost, and the state it says of itself. A fact is in no harness's words
//! (`saarthi.event.v2`, ADR-0101), so nothing here is.

use std::collections::{BTreeMap, HashMap};

use saarthi_proto::event::v2::{self, Ended, Event, Reason, Spent, State, fact::Body};
use saarthi_proto::prices::{self, cost};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::Question;
use crate::agents::Agent;
use crate::format::{dollars, duration, thousands};

#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize, uniffi::Enum)]
pub enum Role {
    /// A person's prompt.
    #[default]
    User,
    Assistant,
    /// Claude's thinking, folded by default.
    Thinking,
    /// A tool's call, with its result once it has one: `tool` names it, `text` is the one input a person
    /// cares about, `detail` the rest worth a look (an edit's diff, a file's content, an agent's prompt).
    Tool,
    /// What a command the person ran printed.
    Output,
    /// A notice of the harness's or the node's: slash commands, compaction, background tasks.
    System,
    /// The summary a harness writes for itself when it compacts the conversation: not the person's,
    /// folded by default.
    Compaction,
    /// What was sent to a model by no person: `message` says by whom (ADR-0104).
    Message,
    /// What stopped a turn: an interrupt, a kill, an error with the words of it in `detail`.
    Stopped,
    /// A finished turn's time and tokens, after its reply: "14 s · 3.2k in · 410 out · $0.01".
    Turn,
}

/// What a tool does, whatever its harness calls it.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize, uniffi::Enum)]
pub enum ToolKind {
    #[default]
    Other,
    Shell,
    Read,
    Edit,
    Write,
    Search,
    Fetch,
    Agent,
    Todo,
    Ask,
}

impl ToolKind {
    /// Whether it changes files, so that its call shows the edit.
    pub fn edits(self) -> bool {
        matches!(self, Self::Edit | Self::Write)
    }
}

/// What a tool returned, clipped.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, uniffi::Record)]
pub struct ToolResult {
    pub text: String,
    /// The unified diff of the files the call changed, one `=== path` header per file, hunks as `@@`
    /// lines and ` `, `-`, `+` lines.
    pub diff: Option<String>,
    pub error: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, uniffi::Record)]
pub struct Item {
    /// What it is known by: said again under it, it is the same item with more to it.
    pub id: String,
    /// The event it came with.
    pub seq: u64,
    pub time_ms: i64,
    pub role: Role,
    /// For a call, what the tool does, which is what a client goes by, and its name to print.
    pub kind: ToolKind,
    pub tool: String,
    pub text: String,
    /// What a tap reveals, when there is more than the headline.
    pub detail: Option<String>,
    /// What a call asks a person.
    pub questions: Vec<Question>,
    /// None while the call runs.
    pub result: Option<ToolResult>,
    /// The agent whose item it is; empty in the conversation that is shown, the session's or an agent's.
    pub parent: String,
    #[serde(default)]
    pub message: Option<Message>,
    /// A prompt or a message that begins no turn: it came during one, or was sent from here.
    #[serde(default)]
    pub within: bool,
}

/// Between a session, its agents and other sessions.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, uniffi::Record)]
pub struct Message {
    pub from: Sender,
    /// The agent it is from or to, by its id; empty for neither.
    pub agent: String,
    /// The agent's word on what it was asked, when it is done.
    pub report: bool,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize, uniffi::Enum)]
pub enum Sender {
    /// Another session, or a program that posts to this one.
    #[default]
    Session,
    /// To whoever started it.
    Agent,
    /// To an agent, from whoever started it.
    Parent,
}

impl Item {
    /// Adds what is said of it again: the fields that has, the others staying as they were.
    pub(crate) fn add(&mut self, said: Item) {
        // What a call returned says nothing of what was sent with it.
        if !said.unnamed() {
            self.role = said.role;
            self.message = said.message.or(self.message.take());
        }
        if !said.tool.is_empty() {
            (self.tool, self.kind) = (said.tool, said.kind);
        }
        if !said.text.is_empty() {
            self.text = said.text;
        }
        if !said.questions.is_empty() {
            self.questions = said.questions;
        }
        if !said.parent.is_empty() {
            self.parent = said.parent;
        }
        self.detail = said.detail.or(self.detail.take());
        if let Some(r) = said.result {
            let diff = r.diff.or(self.result.take().and_then(|r| r.diff));
            self.result = Some(ToolResult { diff, ..r });
        }
    }

    /// Whether only what came after a call is known: its result, or how it was made. The call itself is in
    /// an event before, or on its way.
    pub(crate) fn unnamed(&self) -> bool {
        self.role == Role::Tool && self.tool.is_empty()
    }

    /// Whether it is a prompt of the person's.
    pub fn is_prompt(&self) -> bool {
        self.role == Role::User && self.parent.is_empty()
    }

    /// Whether it may be a command of the person's that the agent did itself: shown as a notice with what was sent.
    pub fn is_command(&self) -> bool {
        self.role == Role::System && self.parent.is_empty() && self.text.starts_with('/')
    }

    /// Whether a turn begins with it.
    pub(crate) fn begins(&self) -> bool {
        matches!(self.role, Role::User | Role::Message) && self.parent.is_empty() && !self.within
    }
}

/// Token totals for one model over a session, subagents included, with what its messages cost by [`cost`].
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize, uniffi::Record)]
pub struct ModelTotals {
    pub model: String,
    pub messages: u64,
    pub input_tokens: u64,
    pub output_tokens: u64,
    pub cache_read_tokens: u64,
    pub cache_write_tokens: u64,
    /// The part of `cache_write_tokens` kept for an hour, not five minutes, where it is known.
    pub cache_write_1h_tokens: u64,
    /// An estimate from list prices, each message's added up; 0 for an unknown model.
    pub cost_usd: f64,
}

/// Totals by model. Of one with long prompts too there are two to a model, each with its price.
pub(crate) fn by_model(spent: &[Spent]) -> BTreeMap<String, ModelTotals> {
    let mut all = Totals::new();
    for s in spent {
        let t = of(&mut all, &s.model);
        t.messages += s.messages;
        t.add([s.input, s.output, s.cache_read, s.cache_write, s.cache_write_1h], s.long);
    }
    all
}

fn of<'a>(all: &'a mut Totals, model: &str) -> &'a mut ModelTotals {
    all.entry(model.into()).or_insert_with(|| ModelTotals { model: model.into(), ..Default::default() })
}

impl ModelTotals {
    fn add(&mut self, tokens: prices::Tokens, long: bool) {
        let [input, output, read, written, hour] = tokens;
        self.input_tokens += input;
        self.output_tokens += output;
        self.cache_read_tokens += read;
        self.cache_write_tokens += written;
        self.cache_write_1h_tokens += hour;
        self.cost_usd += cost(&self.model, tokens, long);
    }

    fn minus(&self, before: &ModelTotals) -> ModelTotals {
        ModelTotals {
            model: self.model.clone(),
            messages: self.messages.saturating_sub(before.messages),
            input_tokens: self.input_tokens.saturating_sub(before.input_tokens),
            output_tokens: self.output_tokens.saturating_sub(before.output_tokens),
            cache_read_tokens: self.cache_read_tokens.saturating_sub(before.cache_read_tokens),
            cache_write_tokens: self.cache_write_tokens.saturating_sub(before.cache_write_tokens),
            cache_write_1h_tokens: self.cache_write_1h_tokens.saturating_sub(before.cache_write_1h_tokens),
            cost_usd: (self.cost_usd - before.cost_usd).max(0.0),
        }
    }
}

type Totals = BTreeMap<String, ModelTotals>;

/// What the events of a stream add up to, from its [`v2::Before`] on.
#[derive(Debug, Default)]
pub struct Conversation {
    totals: Totals,
    /// The output counted of each message since: it is said with every line the message is written as,
    /// the largest counting.
    counted: HashMap<String, u64>,
    /// The totals when the last turn ended, or where the first stream began: the next turn's tokens count
    /// from them.
    settled: Option<Totals>,
    /// The turn that ended last, and the totals it counted from: an end that came too early is said again.
    last: Option<(String, Totals)>,
    /// When each turn began, and the one under way with the output tokens counted before it.
    began: HashMap<String, i64>,
    under_way: Option<TurnProgress>,
    model: Option<ModelInUse>,
    /// The agent whose conversation it is; empty for the session's own.
    agent: String,
}

/// What one event brings, each when it does.
#[derive(Debug, Default, PartialEq)]
pub struct Heard {
    pub items: Vec<Item>,
    pub usage: Option<Vec<ModelTotals>>,
    pub context: Option<ContextUsage>,
    pub queue: Option<Vec<QueuedPrompt>>,
    pub model: Option<ModelInUse>,
    /// Those of the session's agents of which something is new.
    pub agents: Vec<Agent>,
}

/// How far the turn under way has gone: since when, and the output tokens it has used, when
/// known (a session opened mid-turn does not know what came before it was opened).
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct TurnProgress {
    pub since_ms: i64,
    pub output_tokens: Option<u64>,
}

/// The model a session replies with and its reasoning effort (phase PHS-20261117-f22kxe item 18):
/// `label` as people say it ("Opus 5.5"), `effort` as the harness has it, empty when not known.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct ModelInUse {
    pub label: String,
    pub effort: String,
}

/// "Opus 5.5" for `claude-opus-5-5`, "Haiku 4.5" for `claude-haiku-4-5-20251001`: the family
/// and its version, without the date or a context suffix; anything else as it is.
pub fn model_label(id: &str) -> String {
    let bare = id.split('[').next().unwrap_or(id).trim();
    let Some(rest) = bare.strip_prefix("claude-") else {
        return bare.to_string();
    };
    let mut parts = rest.split('-');
    let family = parts.next().unwrap_or_default();
    let version: Vec<&str> = parts.take_while(|p| p.len() < 6 && p.chars().all(|c| c.is_ascii_digit())).collect();
    let mut name: String = family.chars().take(1).flat_map(char::to_uppercase).chain(family.chars().skip(1)).collect();
    if !version.is_empty() {
        name.push(' ');
        name.push_str(&version.join("."));
    }
    name
}

/// A prompt the node holds until its session is next idle (phase PHS-20261117-f22kxe item 7).
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct QueuedPrompt {
    pub id: String,
    pub text: String,
    pub time_ms: i64,
}

/// How full a session's context is, as its harness says after a turn: the tokens in use and the
/// window before it compacts.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct ContextUsage {
    pub used_tokens: u64,
    pub max_tokens: u64,
}

impl Conversation {
    /// That of an agent of a session's.
    pub fn of_agent(agent: &str) -> Self {
        Self { agent: agent.into(), ..Default::default() }
    }

    /// Takes the next event.
    pub fn push(&mut self, e: &Event) -> Heard {
        let mut out = Heard::default();
        let bodies = || e.facts.iter().filter_map(|f| f.body.as_ref());
        let begins = bodies().find_map(|b| if let Body::Before(b) = b { Some(b) } else { None });
        if let Some(before) = begins {
            self.totals = by_model(&before.spent);
            self.counted.clear();
        }
        let mut counted = begins.is_some();
        let model = self.model.clone();
        for body in bodies() {
            match body {
                Body::Item(i) => {
                    let n = out.items.len();
                    out.items.push(item(e, i, n, &self.agent));
                }
                Body::Usage(u) => {
                    counted |= self.count(u);
                    // A subagent may run on another.
                    if u.agent.is_empty() {
                        self.runs_on(Some(&u.model), Some(&u.effort).filter(|e| !e.is_empty()));
                    }
                }
                Body::State(s) => self.state(s, &mut out),
                Body::Turn(v2::Turn { id, ended: None }) => {
                    self.began.insert(id.clone(), e.time_ms);
                    self.under_way = Some(TurnProgress { since_ms: e.time_ms, output_tokens: Some(self.output()) });
                }
                Body::Turn(v2::Turn { id, ended: Some(end) }) => {
                    let n = out.items.len();
                    let ended = self.ended(e, id, end);
                    out.items.push(Item { id: format!("turn-{}", named(id, e, n)), ..ended });
                    self.under_way = None;
                }
                Body::Agent(a) => out.agents.push(a.clone().into()),
                // Who watches the session's requests hears of them there.
                Body::AtWork(_) | Body::Request(_) | Body::Closed(_) | Body::Before(_) => {}
            }
        }
        if begins.is_some() {
            self.settled.get_or_insert_with(|| self.totals.clone());
        }
        out.usage = counted.then(|| self.totals.values().cloned().collect());
        out.model = self.model.clone().filter(|_| self.model != model);
        out
    }

    fn output(&self) -> u64 {
        self.totals.values().map(|t| t.output_tokens).sum()
    }

    /// The turn under way, when it was seen to begin.
    pub fn working(&self) -> Option<TurnProgress> {
        let t = self.under_way.as_ref()?;
        let used = t.output_tokens.map(|before| self.output().saturating_sub(before));
        Some(TurnProgress { since_ms: t.since_ms, output_tokens: used })
    }

    /// Counts a message; whether the totals changed.
    fn count(&mut self, u: &v2::Usage) -> bool {
        let said = self.counted.get(&u.message).copied();
        if said.is_some_and(|output| u.output <= output) {
            return false;
        }
        self.counted.insert(u.message.clone(), u.output);
        let t = of(&mut self.totals, &u.model);
        // A line that goes on has the same prompt, by which the whole message is priced.
        let long = prices::long([u.input, 0, u.cache_read, u.cache_write, 0]);
        match said {
            Some(output) => t.add([0, u.output - output, 0, 0, 0], long),
            None => {
                t.messages += 1;
                t.add([u.input, u.output, u.cache_read, u.cache_write, u.cache_write_1h], long);
            }
        }
        true
    }

    fn state(&mut self, s: &State, out: &mut Heard) {
        self.runs_on(s.model.as_ref(), s.effort.as_ref());
        if let Some(c) = &s.context {
            out.context = Some(ContextUsage { used_tokens: c.used, max_tokens: c.max });
        }
        if let Some(q) = &s.queue {
            let queued = q.items.iter();
            let queued = queued.map(|q| QueuedPrompt { id: q.id.clone(), text: q.text.clone(), time_ms: q.time_ms });
            out.queue = Some(queued.collect());
        }
    }

    fn runs_on(&mut self, model: Option<&String>, effort: Option<&String>) {
        if model.is_none() && effort.is_none() {
            return;
        }
        let now = self.model.get_or_insert_with(|| ModelInUse { label: String::new(), effort: String::new() });
        if let Some(id) = model {
            now.label = model_label(id);
        }
        if let Some(effort) = effort {
            now.effort.clone_from(effort);
        }
    }

    /// How a turn ended, as the item that says so: a finished one's time and tokens, or what stopped it.
    fn ended(&mut self, e: &Event, id: &str, end: &Ended) -> Item {
        let from = match self.last.take_if(|(last, _)| last == id) {
            Some((_, from)) => from,
            None => self.settled.take().unwrap_or_default(),
        };
        let none = ModelTotals::default();
        let spent = self.totals.values().map(|t| t.minus(from.get(&t.model).unwrap_or(&none)));
        let spent: Vec<ModelTotals> = spent.filter(|t| t.messages > 0 || t.output_tokens > 0).collect();
        self.settled = Some(self.totals.clone());
        self.last = Some((id.to_string(), from));
        let took = end.duration_ms.or_else(|| Some((e.time_ms - self.began.get(id)?).max(0) as u64));
        let (role, text, detail) = match end.reason() {
            Reason::Done | Reason::Unspecified => (Role::Turn, turn_line(took, &spent), None),
            Reason::Interrupted => (Role::Stopped, "Interrupted".into(), None),
            Reason::Killed => (Role::Stopped, "Killed".into(), None),
            Reason::Ended => (Role::Stopped, "The session ended".into(), None),
            // Refused by the hub, in its own words, which claude hands on with its own before them: at a quota, or the account
            // itself, as it may not be used any more. That begins with a person's name.
            Reason::Error if let Some(at) = &end.at_quota => {
                let words = end.error.split_once("saarthi: ").map_or(end.error.as_str(), |(_, words)| words);
                if at.quota.is_empty() {
                    (Role::Stopped, "Refused the account".into(), Some(words.into()))
                } else {
                    let mut letters = words.chars();
                    let first = letters.next().map(|c| c.to_uppercase().to_string()).unwrap_or_default();
                    (Role::Stopped, "Refused at a quota".into(), Some(first + letters.as_str()))
                }
            }
            Reason::Error => (Role::Stopped, "Failed".into(), Some(end.error.clone()).filter(|e| !e.is_empty())),
        };
        Item { seq: e.seq, time_ms: e.time_ms, role, text, detail, ..Default::default() }
    }
}

/// An id, or for what was said without one a name from its place.
fn named(id: &str, e: &Event, n: usize) -> String {
    if id.is_empty() { format!("{}#{n}", e.seq) } else { id.to_string() }
}

fn item(e: &Event, i: &v2::Item, n: usize, of: &str) -> Item {
    let role = match i.role() {
        v2::Role::User => Role::User,
        v2::Role::Assistant => Role::Assistant,
        v2::Role::Thinking => Role::Thinking,
        v2::Role::Tool => Role::Tool,
        v2::Role::Notice | v2::Role::Unspecified => Role::System,
        v2::Role::Summary => Role::Compaction,
        v2::Role::Output => Role::Output,
        v2::Role::Message => Role::Message,
    };
    let message = i.message.as_ref().map(|m| Message {
        from: match m.from() {
            v2::From::Unspecified | v2::From::Session => Sender::Session,
            v2::From::Agent => Sender::Agent,
            v2::From::Parent => Sender::Parent,
        },
        agent: m.agent.clone(),
        report: m.report,
    });
    // An agent hears from whoever started it, and the session from its agents: the other way it was sent.
    let sent = |m: &Message| match m.from {
        Sender::Session => false,
        Sender::Agent => m.agent == i.parent,
        Sender::Parent => m.agent != i.parent,
    };
    let said = Item {
        id: named(&i.id, e, n),
        seq: e.seq,
        time_ms: e.time_ms,
        role,
        text: i.text.clone(),
        parent: if i.parent == of { String::new() } else { i.parent.clone() },
        within: i.joined || message.as_ref().is_some_and(sent),
        message,
        ..Default::default()
    };
    let Some(t) = &i.tool else { return said };
    let kind = kind(t.kind());
    let over = t.status() != v2::ToolStatus::Unspecified || t.output.is_some();
    let result = over.then(|| ToolResult {
        text: t.output.clone().unwrap_or_default(),
        diff: t.diff.clone(),
        error: t.status() == v2::ToolStatus::Failed,
    });
    let questions = t.questions.iter().map(question).collect();
    Item { kind, tool: t.name.clone(), text: t.input.clone(), detail: t.detail.clone(), questions, result, ..said }
}

/// What a tool does, as clients take it.
pub(crate) fn kind(kind: v2::ToolKind) -> ToolKind {
    match kind {
        v2::ToolKind::Unspecified => ToolKind::Other,
        v2::ToolKind::Shell => ToolKind::Shell,
        v2::ToolKind::Read => ToolKind::Read,
        v2::ToolKind::Edit => ToolKind::Edit,
        v2::ToolKind::Write => ToolKind::Write,
        v2::ToolKind::Search => ToolKind::Search,
        v2::ToolKind::Fetch => ToolKind::Fetch,
        v2::ToolKind::Agent => ToolKind::Agent,
        v2::ToolKind::Todo => ToolKind::Todo,
        v2::ToolKind::Ask => ToolKind::Ask,
    }
}

fn question(q: &v2::Question) -> Question {
    Question {
        question: q.text.clone(),
        header: q.header.clone(),
        multi_select: q.multi,
        options: q.options.iter().map(|o| o.label.clone()).collect(),
        descriptions: q.options.iter().map(|o| o.description.clone()).collect(),
    }
}

/// "14 s · 22 in · 410 out · 48k cached · $0.01", with the words `/cost` uses: "in" is
/// uncached input only; the cached context is its own figure.
fn turn_line(took: Option<u64>, spent: &[ModelTotals]) -> String {
    let mut parts = vec![took.map_or_else(|| "Done".to_string(), duration)];
    let input: u64 = spent.iter().map(|t| t.input_tokens).sum();
    let output: u64 = spent.iter().map(|t| t.output_tokens).sum();
    let cached: u64 = spent.iter().map(|t| t.cache_read_tokens + t.cache_write_tokens).sum();
    let cost: f64 = spent.iter().map(|t| t.cost_usd).sum();
    if input + output + cached > 0 {
        parts.push(format!("{} in", thousands(input)));
        parts.push(format!("{} out", thousands(output)));
    }
    if cached > 0 {
        parts.push(format!("{} cached", thousands(cached)));
    }
    if cost > 0.0 {
        parts.push(dollars(cost));
    }
    parts.join(" · ")
}

/// The answers in an AskUserQuestion's result, as Claude Code writes them: `User has
/// answered your questions: "question"="answer", "question"="answer". ...`; (question,
/// answer) pairs, an answer of several picks joined by ", ".
pub fn question_answers(result: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    let mut rest = result;
    while let Some(start) = rest.find('"') {
        let after = &rest[start + 1..];
        let Some(mid) = after.find("\"=\"") else { break };
        let question = &after[..mid];
        let tail = &after[mid + 3..];
        // the answer ends at the quote before `, "`, `. ` or the end
        let end = tail
            .match_indices('"')
            .map(|(i, _)| i)
            .find(|&i| {
                let next = &tail[i + 1..];
                next.is_empty() || next.starts_with(", \"") || next.starts_with('.') || next.starts_with(' ')
            })
            .unwrap_or(tail.len());
        out.push((question.to_string(), tail[..end].to_string()));
        rest = &tail[(end + 1).min(tail.len())..];
    }
    out
}

/// The input a person decides on: a command, a path, a URL, a pattern or a question.
pub fn key_input(input: &Value) -> Option<String> {
    ["command", "file_path", "url", "pattern", "description"]
        .iter()
        .find_map(|k| input[k].as_str())
        .map(str::to_string)
        .or_else(|| input["questions"][0]["question"].as_str().map(str::to_string))
}

#[cfg(test)]
mod tests {
    use super::*;
    use saarthi_proto::event::v2::{AtQuota, Before, Context, Fact, Queue, Queued, Turn, Usage};

    fn event(seq: u64, facts: Vec<Body>) -> Event {
        let facts = facts.into_iter().map(|body| Fact { body: Some(body) }).collect();
        Event { seq, time_ms: seq as i64 * 1000, facts, ..Default::default() }
    }

    fn began(id: &str) -> Body {
        Body::Turn(Turn { id: id.into(), ended: None })
    }

    fn ended(id: &str, reason: Reason, more: Ended) -> Body {
        Body::Turn(Turn { id: id.into(), ended: Some(Ended { reason: reason.into(), ..more }) })
    }

    fn usage(message: &str, input: u64, output: u64) -> Body {
        let model = "claude-haiku-4-5".into();
        Body::Usage(Usage { message: message.into(), model, input, output, cache_read: 1000, ..Default::default() })
    }

    fn one(heard: Heard) -> (Role, String, Option<String>) {
        let [i] = &heard.items[..] else { panic!("{heard:?}") };
        (i.role, i.text.clone(), i.detail.clone())
    }

    /// One that came begins a turn unless it was during one; what was sent is part of the turn it was sent in,
    /// and what the call returned leaves it what it is.
    #[test]
    fn a_message_begins_a_turn_when_it_comes_and_not_when_it_is_sent() {
        let said = |of: &str, from: v2::From, agent: &str, parent: &str, joined| {
            let message = Some(v2::Message { from: from.into(), agent: agent.into(), report: false });
            let role = v2::Role::Message.into();
            let i = v2::Item { id: "i".into(), role, message, parent: parent.into(), joined, ..Default::default() };
            let mut c = if of.is_empty() { Conversation::default() } else { Conversation::of_agent(of) };
            c.push(&event(1, vec![Body::Item(i)])).items.remove(0)
        };
        use v2::From::*;
        assert!(said("", Agent, "a", "", false).begins());
        assert!(!said("", Agent, "a", "", true).begins());
        assert!(!said("", Parent, "a", "", false).begins(), "to an agent");
        assert!(said("a", Parent, "a", "a", false).begins());
        assert!(!said("a", Agent, "a", "a", false).begins(), "its report");
        let mut sent = said("", Parent, "a", "", false);
        let result = Some(ToolResult { text: "Message sent".into(), ..Default::default() });
        sent.add(Item { role: Role::Tool, result, ..Default::default() });
        assert_eq!((sent.role, sent.message.is_some(), sent.result.is_some()), (Role::Message, true, true));
    }

    #[test]
    fn a_turn_has_its_time_and_the_tokens_of_its_messages_each_counted_once() {
        let mut c = Conversation::default();
        c.push(&event(1, vec![began("a"), usage("m1", 2000, 5)]));
        // The message goes on for another line, with its last count.
        let totals = c.push(&event(2, vec![usage("m1", 2000, 400)])).usage.unwrap();
        assert_eq!((totals[0].messages, totals[0].input_tokens, totals[0].output_tokens), (1, 2000, 400));
        assert!((totals[0].cost_usd - (2000.0 * 1.0 + 400.0 * 5.0 + 1000.0 * 0.1) / 1e6).abs() < 1e-9);
        assert_eq!(c.push(&event(3, vec![usage("m1", 2000, 400)])).usage, None, "said again");
        assert_eq!(c.working(), Some(TurnProgress { since_ms: 1000, output_tokens: Some(400) }));
        let done = |ms| Ended { duration_ms: ms, ..Default::default() };
        let line = one(c.push(&event(9, vec![ended("a", Reason::Done, done(Some(14_200)))])));
        assert_eq!(line, (Role::Turn, "14.2 s · 2.0k in · 400 out · 1.0k cached · $0.004".into(), None));
        assert_eq!(c.working(), None);
        // The next counts only what it added, and is timed by its events when nothing says how long it took.
        c.push(&event(10, vec![began("b")]));
        c.push(&event(11, vec![usage("m2", 500, 50)]));
        let early = c.push(&event(12, vec![ended("b", Reason::Done, done(None))]));
        assert_eq!(early.items[0].id, "turn-b");
        assert_eq!(one(early).1, "2.0 s · 500 in · 50 out · 1.0k cached · $0.001");
        // Said again, as the first word came too early, it is the same item with all of the turn.
        c.push(&event(13, vec![usage("m2", 500, 150)]));
        let sure = c.push(&event(14, vec![ended("b", Reason::Done, done(Some(3000)))]));
        assert_eq!(sure.items[0].id, "turn-b");
        assert_eq!(one(sure).1, "3.0 s · 500 in · 150 out · 1.0k cached · $0.001");
    }

    /// A long prompt makes its message dearer and no other, whether it is heard or was before; what was written for
    /// an hour costs more than for five minutes.
    #[test]
    fn a_message_is_priced_by_itself() {
        let model = "claude-haiku-5-5";
        let said = |message: &str, cache_read, cache_write, cache_write_1h, output| {
            let (message, model) = (message.into(), model.into());
            Body::Usage(Usage { message, model, cache_read, cache_write, cache_write_1h, output, ..Default::default() })
        };
        let near = |got: f64, want: f64| assert!((got - want).abs() < 1e-12, "{got} is not {want}");
        let spent =
            |long, cache_read| Spent { model: model.into(), messages: 1, cache_read, long, ..Default::default() };
        let before = Before { spent: vec![spent(false, 90_000), spent(true, 200_000)], reading: 0 };
        let mut c = Conversation::default();
        let [t] = &c.push(&event(1, vec![Body::Before(before)])).usage.unwrap()[..] else { panic!() };
        assert_eq!((t.messages, t.cache_read_tokens), (2, 290_000));
        near(t.cost_usd, 0.0009 + 0.01);
        c.push(&event(2, vec![began("a"), said("m1", 90_000, 10_000, 4000, 100)]));
        let [t] = &c.push(&event(3, vec![said("m2", 90_000, 10_001, 0, 100)])).usage.unwrap()[..] else { panic!() };
        assert_eq!((t.cache_write_tokens, t.cache_write_1h_tokens), (20_001, 4000));
        let short = 0.0009 + 6000.0 * 0.125e-6 + 4000.0 * 0.2e-6 + 100.0 * 0.5e-6;
        let long = 0.0045 + 10_001.0 * 0.625e-6 + 100.0 * 2.5e-6;
        near(t.cost_usd, 0.0109 + short + long);
        // Its next line, with more written, is of the same long prompt.
        let [t] = &c.push(&event(4, vec![said("m2", 90_000, 10_001, 0, 300)])).usage.unwrap()[..] else { panic!() };
        near(t.cost_usd, 0.0109 + short + long + 200.0 * 2.5e-6);
        let end = ended("a", Reason::Done, Ended { duration_ms: Some(1000), ..Default::default() });
        assert_eq!(one(c.push(&event(5, vec![end]))).1, "1.0 s · 0 in · 400 out · 200.0k cached · $0.01");
    }

    #[test]
    fn what_stopped_a_turn_is_said_with_its_error() {
        let mut c = Conversation::default();
        let mut stopped = |reason, error: &str| {
            let end = ended("t", reason, Ended { error: error.into(), ..Default::default() });
            one(c.push(&event(5, vec![end])))
        };
        assert_eq!(stopped(Reason::Interrupted, ""), (Role::Stopped, "Interrupted".into(), None));
        assert_eq!(stopped(Reason::Killed, ""), (Role::Stopped, "Killed".into(), None));
        assert_eq!(stopped(Reason::Ended, ""), (Role::Stopped, "The session ended".into(), None));
        let failed = stopped(Reason::Error, "API Error: 529 Overloaded");
        assert_eq!(failed, (Role::Stopped, "Failed".into(), Some("API Error: 529 Overloaded".into())));
        let words = "API Error: 402 saarthi: the project demo has used its 30%.".to_string();
        let refused = Ended {
            error: words,
            at_quota: Some(AtQuota { quota: "q".into(), ..Default::default() }),
            ..Default::default()
        };
        let (role, text, detail) = one(c.push(&event(5, vec![ended("t", Reason::Error, refused)])));
        assert_eq!((role, text.as_str()), (Role::Stopped, "Refused at a quota"));
        assert_eq!(detail.as_deref(), Some("The project demo has used its 30%."));
        // The account itself, at no quota: none is named.
        let words = "API Error: 402 saarthi: ines may not use the account work any more.".to_string();
        let refused = Ended { error: words, at_quota: Some(AtQuota::default()), ..Default::default() };
        let (_, text, detail) = one(c.push(&event(6, vec![began("u"), ended("u", Reason::Error, refused)])));
        assert_eq!((&*text, &*detail.unwrap()), ("Refused the account", "ines may not use the account work any more."));
    }

    /// A stream that begins midway has what came before in its first event, and one that goes on after a
    /// break has it again: neither loses the turn under way nor counts a message twice.
    #[test]
    fn a_stream_begins_with_what_came_before_it() {
        let spent = Spent { model: "claude-haiku-4-5".into(), messages: 7, output: 1000, ..Default::default() };
        let before = |seq, more: Vec<Body>| {
            let before = Body::Before(Before { spent: vec![spent.clone()], reading: 0 });
            event(seq, [vec![before], more].concat())
        };
        let mut c = Conversation::default();
        let heard = c.push(&before(20, vec![usage("m8", 10, 60)]));
        let total = &heard.usage.unwrap()[0];
        assert_eq!((total.messages, total.output_tokens), (8, 1060));
        assert!(heard.items.is_empty());
        c.push(&event(21, vec![began("a"), usage("m8", 10, 60), usage("m9", 10, 40)]));
        // The link went, and came back.
        c.push(&before(21, vec![usage("m8", 10, 60), usage("m9", 10, 40)]));
        assert_eq!(c.working().unwrap().output_tokens, Some(40));
        let end = ended("a", Reason::Done, Ended { duration_ms: Some(1000), ..Default::default() });
        assert_eq!(one(c.push(&event(22, vec![end]))).1, "1.0 s · 10 in · 40 out · 1.0k cached · $0.000");
    }

    #[test]
    fn the_model_the_context_and_the_queue_are_said_when_they_change() {
        assert_eq!(model_label("claude-opus-5-5"), "Opus 5.5");
        assert_eq!(model_label("claude-haiku-4-5-20251001"), "Haiku 4.5");
        assert_eq!(model_label("claude-sonnet-5-5[1m]"), "Sonnet 5.5");
        assert_eq!(model_label("gpt-x"), "gpt-x");
        let mut c = Conversation::default();
        let replied = |message: &str, model: &str, effort: &str, agent: &str| {
            Body::Usage(Usage {
                message: message.into(),
                model: model.into(),
                effort: effort.into(),
                agent: agent.into(),
                ..Default::default()
            })
        };
        let in_use = |label: &str, effort: &str| Some(ModelInUse { label: label.into(), effort: effort.into() });
        let mut say = |b: Body| c.push(&event(1, vec![b]));
        assert_eq!(say(replied("1", "claude-opus-5-5", "high", "")).model, in_use("Opus 5.5", "high"));
        assert_eq!(say(replied("2", "claude-opus-5-5", "high", "")).model, None, "unchanged");
        assert_eq!(say(replied("3", "claude-haiku-4-5", "", "a")).model, None, "a subagent's own");
        // Switched, before a reply says so.
        let to = State { model: Some("Sonnet 5.5".into()), ..Default::default() };
        assert_eq!(say(Body::State(to)).model, in_use("Sonnet 5.5", "high"));
        let to = State { effort: Some("low".into()), ..Default::default() };
        assert_eq!(say(Body::State(to)).model, in_use("Sonnet 5.5", "low"));

        let context = Context { used: 16804, max: 1_000_000, percentage: 2.0 };
        let heard = say(Body::State(State { context: Some(context), ..Default::default() }));
        assert_eq!(heard.context, Some(ContextUsage { used_tokens: 16804, max_tokens: 1_000_000 }));
        assert_eq!(heard.queue, None);
        let queue = |items| Body::State(State { queue: Some(Queue { items }), ..Default::default() });
        let q = Queued { id: "q1".into(), text: "then this".into(), time_ms: 5 };
        let held = QueuedPrompt { id: "q1".into(), text: "then this".into(), time_ms: 5 };
        assert_eq!(say(queue(vec![q])).queue, Some(vec![held]));
        assert_eq!(say(queue(vec![])).queue, Some(vec![]), "the whole of it");
    }

    #[test]
    fn a_question_s_answers_are_read_back() {
        assert_eq!(
            question_answers(
                r#"User has answered your questions: "Who decides?"="This machine", "Which backends?"="tailnet, iroh". You can now continue."#
            ),
            vec![
                ("Who decides?".to_string(), "This machine".to_string()),
                ("Which backends?".to_string(), "tailnet, iroh".to_string())
            ]
        );
    }
}
