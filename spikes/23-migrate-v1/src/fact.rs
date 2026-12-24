//! `saarthi.event.v2` as section 3.2 has it, as far as the v1 record fills it.

use prost::{Enumeration, Message, Oneof};

#[derive(Clone, PartialEq, Message)]
pub struct Fact {
    #[prost(int64, tag = "1")]
    pub time_ms: i64,
    /// The record it was read from, by its number in the session; 0 for none.
    #[prost(uint64, tag = "2")]
    pub record: u64,
    #[prost(oneof = "Body", tags = "10, 11, 12, 13, 14, 15")]
    pub body: Option<Body>,
}

#[derive(Clone, PartialEq, Oneof)]
pub enum Body {
    #[prost(message, tag = "10")]
    Item(Item),
    #[prost(message, tag = "11")]
    Turn(Turn),
    #[prost(message, tag = "12")]
    Usage(Usage),
    #[prost(message, tag = "13")]
    State(State),
    #[prost(message, tag = "14")]
    Request(Request),
    #[prost(message, tag = "15")]
    Closed(Closed),
}

/// An upsert by id: a tool call's result is the same item again with only what it adds.
#[derive(Clone, PartialEq, Message)]
pub struct Item {
    #[prost(string, tag = "1")]
    pub id: String,
    #[prost(enumeration = "Role", tag = "2")]
    pub role: i32,
    #[prost(string, tag = "3")]
    pub text: String,
    #[prost(message, optional, tag = "4")]
    pub tool: Option<Tool>,
    #[prost(string, tag = "5")]
    pub parent: String,
}

#[derive(Clone, PartialEq, Message)]
pub struct Tool {
    #[prost(enumeration = "Kind", tag = "1")]
    pub kind: i32,
    #[prost(string, tag = "2")]
    pub name: String,
    #[prost(string, tag = "3")]
    pub input: String,
    #[prost(string, optional, tag = "4")]
    pub detail: Option<String>,
    #[prost(string, optional, tag = "5")]
    pub diff: Option<String>,
    #[prost(enumeration = "Status", tag = "6")]
    pub status: i32,
    #[prost(string, optional, tag = "7")]
    pub output: Option<String>,
}

#[derive(Clone, PartialEq, Message)]
pub struct Turn {
    #[prost(string, tag = "1")]
    pub id: String,
    /// Unspecified while it runs.
    #[prost(enumeration = "Reason", tag = "2")]
    pub ended: i32,
    #[prost(string, tag = "3")]
    pub reply: String,
    #[prost(uint64, optional, tag = "4")]
    pub duration_ms: Option<u64>,
    /// The records of the prompts it answers: one typed while it ran joined it.
    #[prost(uint64, repeated, tag = "5")]
    pub prompts: Vec<u64>,
    /// No event of v1's says it ended: its lines do.
    #[prost(bool, tag = "6")]
    pub from_lines: bool,
    /// The spike's own: what in the lines.
    #[prost(string, tag = "7")]
    pub why: String,
}

#[derive(Clone, PartialEq, Message)]
pub struct Usage {
    #[prost(string, tag = "1")]
    pub message: String,
    #[prost(string, tag = "2")]
    pub model: String,
    #[prost(string, tag = "3")]
    pub effort: String,
    #[prost(bool, tag = "4")]
    pub subagent: bool,
    #[prost(uint64, tag = "5")]
    pub input: u64,
    #[prost(uint64, tag = "6")]
    pub output: u64,
    #[prost(uint64, tag = "7")]
    pub cache_read: u64,
    #[prost(uint64, tag = "8")]
    pub cache_write: u64,
    #[prost(uint64, tag = "9")]
    pub tool_uses: u64,
    #[prost(string, tag = "10")]
    pub request: String,
}

/// What the daemon alone knew (context, queue, title, a rate limit), as its JSON.
#[derive(Clone, PartialEq, Message)]
pub struct State {
    #[prost(string, tag = "1")]
    pub kind: String,
    #[prost(string, tag = "2")]
    pub json: String,
}

#[derive(Clone, PartialEq, Message)]
pub struct Request {
    #[prost(string, tag = "1")]
    pub id: String,
    #[prost(string, tag = "2")]
    pub kind: String,
    #[prost(string, tag = "3")]
    pub tool: String,
    #[prost(string, tag = "4")]
    pub input: String,
}

#[derive(Clone, PartialEq, Message)]
pub struct Closed {
    #[prost(string, tag = "1")]
    pub id: String,
    #[prost(string, optional, tag = "2")]
    pub reason: Option<String>,
    #[prost(string, optional, tag = "3")]
    pub resolution: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Enumeration)]
#[repr(i32)]
pub enum Role {
    User = 0,
    Assistant = 1,
    Thinking = 2,
    Tool = 3,
    Notice = 4,
    Summary = 5,
    Output = 6,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Enumeration)]
#[repr(i32)]
pub enum Kind {
    Other = 0,
    Shell = 1,
    Read = 2,
    Edit = 3,
    Write = 4,
    Search = 5,
    Fetch = 6,
    Agent = 7,
    Todo = 8,
    Ask = 9,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Enumeration)]
#[repr(i32)]
pub enum Status {
    Running = 0,
    Ok = 1,
    Failed = 2,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Enumeration)]
#[repr(i32)]
pub enum Reason {
    Running = 0,
    Done = 1,
    Interrupted = 2,
    Error = 3,
    Killed = 4,
    Ended = 5,
}
