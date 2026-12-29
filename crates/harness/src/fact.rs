//! What a harness says, in no harness's words (`saarthi.event.v2`, section 3.2 of the plan). Every
//! fact is an upsert by a key of its own. What is not for the wire is a [`Mark`], which
//! [`crate::turns`] makes turns of, and [`TaskNews`], which the node keeps a session's list from.

use crate::Question;

#[derive(Debug, Clone, PartialEq)]
pub struct Fact {
    /// When the harness wrote it; `None` for when it was read.
    pub time_ms: Option<i64>,
    pub body: Body,
}

impl From<Body> for Fact {
    fn from(body: Body) -> Self {
        Self { time_ms: None, body }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum Body {
    Item(Item),
    Turn(Turn),
    Usage(Usage),
    Status(Status),
    Mode(String),
    /// The next prompt it suggests; empty takes it back.
    Suggestion(String),
    Context {
        used: u64,
        max: u64,
        percentage: f64,
    },
    /// Its account's quota windows.
    Windows(Vec<Window>),
    /// A title from one of its sources, the lowest rank the best; empty takes that one back.
    Title {
        rank: usize,
        source: &'static str,
        text: String,
    },
    Branch(String),
    /// The session its first lines were copied from.
    Parent(String),
    Model {
        id: Option<String>,
        effort: Option<String>,
    },
    Task(TaskNews),
    /// What a record says of an agent within the session.
    Agent(Agent),
    /// The agents at work now, all of them.
    AtWork(Vec<String>),
    /// A file as it was before a call changed it, which the call's record lacks: a record of the node's.
    Before {
        call: String,
        text: String,
    },
    Mark(Mark),
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Window {
    /// `five_hour`, `seven_day`.
    pub name: String,
    pub used_pct: Option<f64>,
    pub resets_s: Option<i64>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Status {
    #[default]
    Unknown,
    Idle,
    Busy,
    /// In a turn that waits for a person at its terminal.
    Waiting,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Item {
    /// Its record's and its place in it; a tool call and its result share the call's.
    pub id: String,
    pub role: Role,
    pub text: String,
    pub tool: Option<Box<Tool>>,
    /// The agent whose item it is.
    pub parent: String,
    /// What it is when no person said it.
    pub message: Option<Message>,
    /// It came during a turn, which it is part of.
    pub joined: bool,
}

/// What was sent to a model by no person (`saarthi.event.v2.Message`).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Message {
    pub from: Sender,
    /// Which agent, when it is from one or to one.
    pub agent: String,
    /// An agent's word on what it was asked, when it is done.
    pub report: bool,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Sender {
    #[default]
    Session,
    Agent,
    Parent,
}

/// What one record says of an agent (`saarthi.event.v2.Agent`): it is named by its id or by the call that
/// started it, and what is not said is left empty.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Agent {
    pub id: String,
    pub name: String,
    pub kind: String,
    pub model: String,
    pub parent: String,
    pub call: String,
    /// What it came to and when.
    pub state: Option<(AgentState, i64)>,
    pub error: String,
    /// The opening of its report, where no message has it: that of one its call waited for.
    pub report: String,
}

/// How long an agent at work can say nothing before it is no longer waited for: its end may have been lost
/// ([[ADR-0104]]). Of 140 agents none was silent for more than 7 minutes between two calls.
pub const SILENT_MS: i64 = 20 * 60_000;
/// The same in the middle of a call, or while it waits for its own background work: the longest seen were 54 and
/// 51 minutes.
pub const SILENT_IN_CALL_MS: i64 = 2 * 3_600_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AgentState {
    Working,
    Waiting,
    Done,
    Failed,
    Limit,
    Stopped,
    Lost,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Role {
    #[default]
    User,
    Assistant,
    Thinking,
    Tool,
    Notice,
    Summary,
    Output,
    /// Sent to the model, and by no person.
    Message,
}

/// A call as it is made, or with only what its result adds.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Tool {
    pub kind: ToolKind,
    pub name: String,
    pub input: String,
    pub detail: Option<String>,
    /// What it asks a person, whole: `detail` is cut at a screen or two.
    pub questions: Vec<Question>,
    pub diff: Option<String>,
    pub status: ToolStatus,
    pub output: Option<String>,
    /// How the call was made, which only a hook says.
    pub made: Option<Made>,
}

/// A call that waits for a person, as they decide by it: all of it, and what it is besides its inputs.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Call {
    /// What it is about, whole; empty where the harness does not know which of the inputs says that.
    pub what: String,
    /// What else it is given, by the harness's own names.
    pub others: Vec<(String, String)>,
    /// The agent's words of it.
    pub about: String,
    pub sandbox_off: bool,
    pub background: bool,
    pub timeout_ms: Option<u64>,
    /// An edit of each place in the file that has the text.
    pub everywhere: bool,
    /// The change that it would make, or the text of a file that it would write: a line each, behind `- ` or `+ `. Whole, where
    /// [`Tool::detail`] is cut.
    pub change: Option<String>,
}

impl Call {
    /// Takes an input out of the others that says a yes; whether it was there.
    pub fn takes(&mut self, name: &str) -> bool {
        let before = self.others.len();
        self.others.retain(|(k, v)| !(k == name && v == "true"));
        before != self.others.len()
    }

    /// `input` told apart by which of it is what: the one that it is `about`, those that [`Self::change`] shows, which are `shown`,
    /// and the others.
    pub fn of(input: &serde_json::Value, what: &str, shown: &[&str], about: &str) -> Self {
        let text = |v: &serde_json::Value| v.as_str().map_or_else(|| v.to_string(), str::to_string);
        let one = |k: &str| input[k].as_str().unwrap_or_default().to_string();
        let all = input.as_object().into_iter().flatten();
        let known =
            |k: &str| k == what && input[k].is_string() || k == about && input[k].is_string() || shown.contains(&k);
        let others = all.filter(|(k, _)| !known(k)).map(|(k, v)| (k.clone(), text(v))).collect();
        Self { what: one(what), others, about: one(about), ..Default::default() }
    }
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Made {
    pub duration_ms: Option<u64>,
    pub mode: String,
    /// The context window in force, as the harness has it.
    pub context: Option<serde_json::Value>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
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

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum ToolStatus {
    #[default]
    Running,
    Ok,
    Failed,
}

/// One message of a model's: the same again for each line it is written as, the largest counting.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Usage {
    pub message: String,
    pub model: String,
    pub effort: String,
    /// The agent whose it is.
    pub agent: String,
    /// The calls in this line of it: they add up.
    pub tool_uses: u32,
    /// The API's id of the request, by which the relay knows the account that paid.
    pub request: String,
    pub input: u64,
    pub output: u64,
    pub cache_read: u64,
    pub cache_write: u64,
    /// The part of `cache_write` kept for an hour, not five minutes; 0 where it is not known.
    pub cache_write_1h: u64,
}

/// A background task. Sources differ in what they can say: one tells of a start or an end, another
/// lists what runs, and what a list leaves out has ended.
#[derive(Debug, Clone, PartialEq)]
pub enum TaskNews {
    Started(Task),
    /// `at` when the harness says when.
    Ended {
        id: String,
        status: String,
        at_ms: Option<i64>,
        code: Option<i32>,
    },
    /// Where it writes.
    Output {
        id: String,
        path: String,
    },
    Running(Vec<Task>),
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Task {
    pub id: String,
    pub kind: String,
    pub description: String,
    pub command: String,
    pub started_ms: i64,
}

/// What a source knows of a turn. No source knows all of it: see [`crate::turns`].
#[derive(Debug, Clone, PartialEq)]
pub enum Mark {
    /// The harness took a prompt. While a turn runs it joins it.
    Asked { id: String },
    /// A prompt's own record. `after` is the record it follows: two after the same one, and the
    /// first was taken back.
    Prompt { id: String, after: String },
    /// The agent went on, in this record; `finished` when this was the last it had to say.
    Answer { record: String, text: String, finished: bool },
    /// Over, and nothing of it is still to come.
    End { reason: Reason, reply: Option<String>, duration_ms: Option<u64> },
    /// Over, but the source of the last of it is another, which may be behind.
    Soon { reason: Reason, reply: Option<String> },
    /// The request failed, which ends the turn only if the harness gave up: it may try again.
    Failed { error: String },
    /// A command was done that asked the model nothing, so there was no turn: it began and ended at once, for whoever
    /// waits for the end of what they sent.
    Did { id: String, reply: String },
    /// The process is gone.
    Gone,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reason {
    Done,
    Interrupted,
    Error,
    Killed,
    /// The session ended in the middle of it.
    Ended,
}

/// `id; started | ended{reason, reply, duration}`.
#[derive(Debug, Clone, PartialEq)]
pub struct Turn {
    pub id: String,
    pub at_ms: i64,
    pub ended: Option<Ended>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Ended {
    pub reason: Reason,
    pub reply: String,
    pub duration_ms: Option<u64>,
    /// No source said so for certain in time.
    pub maybe_early: bool,
}
