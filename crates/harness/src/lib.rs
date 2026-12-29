//! What one coding agent is, behind one trait: how it is started, what is said to it and what it
//! says, where it keeps its records and what they mean. Pure data and codecs. A harness never opens
//! a file, starts a process or reads a clock: what it wants read it asks of [`Files`], what is to be
//! done it says as data ([`Invocation`], [`Keys`], lines), and the node does it.
//!
//! The parts of [`Harness`] a harness may lack are traits of their own behind an `Option`, so "this
//! agent keeps no records" is said once and not by every method.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::Duration;

use serde_json::Value;

pub mod claude;
pub mod codex;
pub mod fact;
pub mod follows;
pub mod pi;
pub mod turns;
pub mod wire;

use fact::{Fact, Status};

/// What a provider of a model speaks: Anthropic's API, and OpenAI's completions, as servers of one's own do.
pub const MESSAGES: &str = "messages";
pub const COMPLETIONS: &str = "completions";

pub trait Harness: Send + Sync + 'static {
    /// `Session.harness`.
    fn id(&self) -> &'static str;

    /// The name of its own directory in a sandbox's.
    fn folder(&self) -> &'static str {
        self.programs()[0]
    }
    /// The directory in which it keeps its own of a user whose home is `home`, unless it was told another.
    fn config(&self, home: &Path) -> PathBuf {
        home.join(format!(".{}", self.folder()))
    }
    /// Whether it runs under an account of the hub's whose provider `speaks` this ([`MESSAGES`], [`COMPLETIONS`]) and that is
    /// of this `kind`, `oauth-token` or `api-key` (ADR-0108).
    fn takes(&self, speaks: &str, _kind: &str) -> bool {
        speaks == MESSAGES
    }
    /// Whether a running session says which commands it takes ([`Control::Commands`]).
    fn says_commands(&self) -> bool {
        false
    }
    /// How a second one is asked for the commands of a first at a terminal, which cannot be asked itself (ADR-0119).
    fn beside(&self) -> Option<&dyn Beside> {
        None
    }
    /// Whether it is run in a sandbox alone, and never on the host.
    fn only_boxed(&self) -> bool {
        false
    }
    /// What of its own directory in a sandbox is there at the next start; all of it when it does not say.
    fn lasting(&self) -> Option<&'static [&'static str]> {
        None
    }
    /// The file in its directory with the user's own login, of one that is told its login and does not find it.
    fn login(&self) -> Option<&'static str> {
        None
    }
    /// The file of the project's with words for the agent, of one that is told them and does not read them.
    fn project_file(&self) -> Option<&'static str> {
        None
    }
    /// Whether this is one of its rules for a tool. One that it would not understand allows or forbids nothing, unsaid.
    fn is_rule(&self, _rule: &str) -> bool {
        true
    }

    /// What a client may offer for a session, by how it was started: one harness does more for a
    /// session the node drives than for one it only watches.
    fn caps(&self, origin: Origin) -> Caps;
    /// Questions to a person as the harness's own call of its tool for them has them, by the tool's name.
    fn asking(&self, questions: &[Question]) -> (String, Value) {
        ("ask".into(), claude::hooks::asking(questions))
    }
    /// The modes it can be started in.
    fn starts_in(&self) -> &'static [&'static str] {
        &[]
    }
    /// The one of those that is the mode which a running session calls so.
    fn start_of<'a>(&self, mode: &'a str) -> &'a str {
        mode
    }
    /// The mode, as a running session calls it, that a start without one has, of a harness whose modes are ours: its person has no
    /// setting for it, so that a session goes on in the one that it was in. Empty for one whose person has.
    fn usual_mode(&self) -> &'static str {
        ""
    }
    /// Whether a session in this mode changes nothing: it reads and plans.
    fn only_plans(&self, _mode: &str) -> bool {
        false
    }
    /// Whether a variable is the harness's own, by which a session would leave its account or its place.
    fn owns(&self, _variable: &str) -> bool {
        false
    }
    /// What such a start tells the session beside the harness's own prompt; empty for nothing.
    fn added(&self, _: &Launch) -> String {
        String::new()
    }
    /// A call held for a person as an item shows it.
    fn shown(&self, tool: &str, input: &Value) -> fact::Tool {
        fact::Tool { name: tool.into(), input: input.to_string(), ..Default::default() }
    }

    /// The same call for the person who is to allow it, with nothing left out.
    fn asks(&self, _tool: &str, input: &Value) -> fact::Call {
        fact::Call::of(input, "", &[], "")
    }

    /// Whether it takes this model and effort, each empty for none: both may be typed at a terminal, so
    /// nothing else passes.
    fn accepts(&self, model: &str, effort: &str) -> bool;

    /// What a prompt does when it is a command of the harness's own, to a session that came to be so, for whoever may
    /// prompt it and not do that. Rather too much than too little: one who may do both notices nothing.
    fn switches(&self, _prompt: &str, _origin: Origin) -> Vec<Switch> {
        Vec::new()
    }

    /// Its cheapest model, for a turn run only to hear its account's quota windows; `None` when a turn
    /// does not tell them.
    fn probe_model(&self) -> Option<&'static str>;

    /// The arguments and environment of a session the node starts.
    fn invocation(&self, launch: &Launch) -> Invocation;

    /// What to tell a person of a start that failed, where the harness's own words, `said`, would send them the wrong way.
    fn failed_to_start(&self, _said: &str, _launch: &Launch) -> Option<String> {
        None
    }

    /// What to ask the agent for, in a session with no request that stops a background task.
    fn stop_task_prompt(&self, task: &str) -> Option<String>;

    /// What sends its API requests to the node's proxy on `socket`, with no credential in it.
    fn api_env(&self, socket: &Path) -> Vec<(String, String)>;

    /// Of those, the variables that hold what the node gave another session, by `env`: a process started
    /// from inside one must not hand its proxy on, while the person's own of the same names are theirs.
    fn proxied(&self, env: &dyn Fn(&str) -> Option<String>) -> Vec<&'static str>;

    /// What has a session keep its files in `config`.
    fn config_env(&self, config: &Path) -> (String, String);

    /// Whether a variable is one a session gives the processes it starts, by which another would be taken
    /// for its child.
    fn marks_child(&self, variable: &str) -> bool;

    /// What its processes are called.
    fn programs(&self) -> &'static [&'static str];

    /// What a sandbox gives it, with its state under `state`.
    fn needs(&self, state: &Path) -> Needs;

    /// The files in which it keeps a login or another secret, of a user whose home is `home` and whose directory of it is
    /// `config`.
    fn secrets(&self, _home: &Path, _config: &Path) -> Vec<PathBuf> {
        Vec::new()
    }

    /// The two ends of a session the node started, over its stdin and stdout. It is told of the launch, as
    /// some take on their stream what others take as arguments.
    fn driver(&self, launch: &Launch) -> Box<dyn Driver>;

    /// How it is asked which models it has under its person's own login, if it can be.
    fn lists(&self) -> Option<&dyn Lists> {
        None
    }

    /// The records it keeps of a session on disk; `None` for one whose stream is all there is.
    fn records(&self) -> Option<&dyn Records>;

    /// Sessions the node did not start; `None` when they cannot be seen.
    fn observer(&self) -> Option<&dyn Observer>;

    /// What it goes by of the folder it is started in; `None` when that is nothing, and nobody has to trust it.
    fn follows(&self) -> Option<&dyn follows::Follows> {
        None
    }

    /// A session at a terminal under `saarthi run`; `None` when no keys are known for it.
    fn terminal(&self) -> Option<&dyn Terminal>;
}

/// Every harness there is code for, on whatever machine.
pub const KNOWN: [&dyn Harness; 3] = [&claude::Claude, &pi::Pi, &codex::Codex];

/// The harness a session names, to read its records again.
pub fn named(id: &str) -> Option<&'static dyn Harness> {
    KNOWN.into_iter().find(|h| h.id() == id)
}

/// How a session came to be, as far as it decides what can be done with it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Origin {
    /// The node started it and holds its input.
    Spawned,
    /// At a terminal, under `saarthi run`.
    Wrapped,
    /// At a terminal, by hand.
    Bare,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Caps {
    pub interrupt: bool,
    /// A prompt can be sent while it works.
    pub steer: bool,
    /// Tool calls can be held for a person.
    pub gate: bool,
    /// The agent can put a question to a person.
    pub questions: bool,
    /// The permission modes it can be switched to while it runs.
    pub modes: Vec<String>,
    pub models: bool,
    pub efforts: Vec<String>,
    pub resume: bool,
    pub fork: bool,
    /// Background tasks: listed, and stopped by a request of its own.
    pub tasks: bool,
    pub stop_task: bool,
    pub suggestions: bool,
    /// It reports its account's quota windows.
    pub windows: bool,
    /// A question can be answered at its terminal, once the node no longer holds it.
    pub dialogs: bool,
    /// It may have agents at work, and tells of them.
    pub agents: bool,
}

/// A read the node does for a harness.
pub trait Files {
    /// The start of a file, at most `max` bytes.
    fn head(&self, path: &Path, max: usize) -> Option<String>;
    /// The files directly in a directory.
    fn list(&self, dir: &Path) -> Vec<PathBuf>;
    /// All files, at any depth and through links, of the directories called `whole` in `dir`, and the files called `one` there;
    /// with `below` also of those in the directories below, of which names alone are read. A link to a directory that was gone
    /// through already is among them as itself. `None` when there are more than can be looked through, or this cannot be told.
    fn found(&self, _dir: &Path, _whole: &str, _one: &str, _below: bool) -> Option<Lying> {
        None
    }
    /// The files of a directory of the folder, with `kept` only those that git keeps, where that is known; no file where it is no
    /// such directory. `None` as for [`Files::found`].
    fn under(&self, _dir: &Path, _kept: bool) -> Option<Lying> {
        None
    }
    /// Whether git keeps a file in the repository that it is in, so that it comes with that; `None` where there is no git. One
    /// of which that is not known is kept.
    fn tracked(&self, _: &Path) -> Option<bool> {
        Some(true)
    }
}

/// Where a harness's own lies in a folder.
#[derive(Debug, Default)]
pub struct Lying {
    pub files: Vec<PathBuf>,
    /// Links to directories whose files are there by another way.
    pub links: Vec<PathBuf>,
}

/// No file is there, as for a record read again at the hub.
pub struct NoFiles;

impl Files for NoFiles {
    fn head(&self, _: &Path, _: usize) -> Option<String> {
        None
    }
    fn list(&self, _: &Path) -> Vec<PathBuf> {
        Vec::new()
    }
}

// ---- starting one

#[derive(Debug, Clone, Default)]
pub struct Launch<'a> {
    pub cwd: &'a str,
    /// The id the session is to have. A harness that names its own sessions leaves it, and says the
    /// name with [`Signal::Ready`].
    pub id: &'a str,
    /// Continue the session `id` from its records.
    pub resume: bool,
    /// Empty for the harness's own default.
    pub model: &'a str,
    pub mode: &'a str,
    /// What [`Observer::settings`] gave, for a session whose own settings may lack it.
    pub settings: Option<&'a str>,
    /// The node's own question tool, for a harness with none in this mode.
    pub ask: Option<AskTool<'a>>,
    /// Its API requests go through the node, so it cannot read its account's settings.
    pub proxied: bool,
    /// The server whose account it is under, of one that the harness does not know.
    pub server: Option<Served<'a>>,
    /// Nobody trusted the folder it is started in: it goes by its person's own settings and by none of that's (ADR-0114).
    pub alone: bool,
    /// What it is told beside the harness's own prompt and the node's.
    pub prompt: &'a str,
    /// Tools that run without asking, each as the harness writes such a rule, and tools that never do.
    pub allowed: &'a [String],
    pub disallowed: &'a [String],
    /// MCP servers beside the person's. They may hold secrets, which the arguments of a process show to everybody on the
    /// machine.
    pub servers: &'a [(String, Server)],
    pub suggest: bool,
    /// Where [`Invocation::files`] go: this path with an ending. The session can read them and, in a sandbox, not write them.
    pub beside: &'a str,
    /// Its records ([`Records::path`]); empty for a harness that keeps none.
    pub records: &'a str,
    /// A word that nobody else knows and no other start has, and the time, as RFC 3339 has it.
    pub word: &'a str,
    /// Another, for the driver alone: it is in no file, no argument and no variable that a session could read.
    pub secret: &'a str,
    pub now: &'a str,
    /// The text of [`Harness::login`]'s file and of [`Harness::project_file`]'s; empty for none.
    pub login: &'a str,
    pub project: &'a str,
    pub boxed: Option<Boxed<'a>>,
}

/// The sandbox that a session runs in, as far as what fails there is told by it.
#[derive(Debug, Clone, Copy)]
pub struct Boxed<'a> {
    pub profile: &'a str,
    /// What of the person's own of the harness is there, by its names in the harness's directory.
    pub files: &'a [String],
    /// How far it reaches, for a person: `reaches no host at all`.
    pub reach: &'static str,
}

/// A harness that says its models, by a process of its own that starts no turn.
pub trait Lists: Send + Sync {
    fn invocation(&self) -> Invocation;
    /// What is said to it, a line each.
    fn asks(&self) -> Vec<String>;
    /// Takes a line of its answer; whether that is all.
    fn reads(&self, line: &str, all: &mut Listed) -> bool;
}

/// A second one, started for a moment where a first runs at a terminal, that runs nothing of anybody's and says which commands the
/// first takes.
pub trait Beside: Send + Sync {
    /// Beside the one with the arguments `first`; `n` is a number that no other has, `tmp` for its passing files, and `read`
    /// reads a file that is named there.
    fn invocation(&self, first: &[String], n: u32, tmp: &Path, read: &dyn Fn(&str) -> Option<String>) -> Invocation;
    /// What is said to it, a line.
    fn asks(&self) -> String;
    /// A line of its answer: what [`Beside::commands`] reads, or why it is to be killed and not asked again.
    fn reads(&self, line: &str, first: &[String]) -> Option<Result<Value, String>>;
    fn commands(&self, said: &Value) -> Vec<Command>;
}

/// What a harness has to pick from.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Listed {
    pub models: Vec<ListedModel>,
    /// The one that a start takes that names none, as that has it.
    pub usual: String,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct ListedModel {
    /// As a start takes it.
    pub id: String,
    pub name: String,
    pub context: u64,
    pub efforts: Vec<String>,
}

/// A server of somebody's own that speaks [`COMPLETIONS`], and its models.
#[derive(Debug, Clone, Copy)]
pub struct Served<'a> {
    pub name: &'a str,
    pub models: &'a [ServedModel],
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct ServedModel {
    pub id: String,
    pub context: u64,
    pub output: u64,
    pub images: bool,
    /// The harness's levels, each as the server says it.
    pub efforts: BTreeMap<String, String>,
}

impl<'a> Served<'a> {
    /// The model that somebody means who writes it with the server's name before it, or without; the first, who names none.
    pub fn model(self, said: &str) -> Result<&'a str, String> {
        let ids = || self.models.iter().map(|m| m.id.as_str());
        if said.is_empty() {
            return ids().next().ok_or_else(|| format!("{} has no model", self.name));
        }
        let bare = said.strip_prefix(self.name).and_then(|s| s.strip_prefix('/'));
        let is = |name: &str| ids().find(|id| *id == name);
        is(said)
            .or_else(|| bare.and_then(is))
            .ok_or_else(|| format!("{} has no model {said}, but {}", self.name, ids().collect::<Vec<_>>().join(", ")))
    }
}

/// An MCP server that a session is lent.
#[derive(Debug, Clone, PartialEq)]
pub enum Server {
    Program { command: String, args: Vec<String>, env: BTreeMap<String, String> },
    Http { url: String, headers: BTreeMap<String, String> },
}

/// An MCP server of the node's with one tool, which holds a question until it is answered.
#[derive(Debug, Clone, Copy)]
pub struct AskTool<'a> {
    pub url: &'a str,
    pub bearer: &'a str,
    /// The server's name and the tool's.
    pub server: &'static str,
    pub tool: &'static str,
    /// How long a person may take.
    pub hold: Duration,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Invocation {
    pub args: Vec<String>,
    pub env: Vec<(String, String)>,
    /// Files to be there for as long as it runs, for this user alone, each with its text: written anew at each start.
    pub files: Vec<(PathBuf, String)>,
    /// Its records as they are to begin, when there are none yet.
    pub begins: Option<(PathBuf, String)>,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Needs {
    pub env: Vec<(String, String)>,
    /// Where its sessions could reach others of its own.
    pub denied: Vec<PathBuf>,
}

// ---- a session the node drives

pub enum Control<'a> {
    Prompt(&'a str),
    Interrupt,
    Model {
        model: &'a str,
        effort: &'a str,
    },
    Mode(&'a str),
    TaskOutput(&'a str),
    StopTask(&'a str),
    /// Which commands it takes; of a harness that [`Harness::says_commands`].
    Commands,
    /// The answer to a gate the stream opened.
    Decide {
        gate: &'a Gate,
        decision: &'a Decision,
    },
}

/// What a control becomes: the lines to write, and the name its [`Signal::Reply`] will have when it
/// gets one. No lines when the harness is not ready: the driver says them itself once it is.
#[derive(Debug, Default, PartialEq)]
pub struct Sent {
    pub lines: Vec<String>,
    pub reply: Option<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Signal {
    Fact(Fact),
    /// A tool call waiting for a person, answered with [`Control::Decide`].
    Gate(Gate),
    Reply {
        to: String,
        result: Result<Answer, String>,
    },
    /// Written back at once: a handshake's next step, or something the harness has to be asked for.
    Say(String),
    /// It takes prompts now, under its own name for the session when that is not the caller's, and with
    /// what it can do when only it knows.
    Ready {
        session: Option<String>,
        caps: Option<Caps>,
    },
    /// A call that was held is let go, by its [`Gate::id`]: the mode that the session is in now asks nobody.
    Free(String),
    /// Something about the session for its person to read, that no record of the harness's has.
    Note(String),
    /// It came up as it must not be used, or became so, and why: it is ended.
    Unfit(String),
    /// How it goes with the model.
    Model(Answering),
}

/// Whether the model answers, as far as a stream tells ([[EXP-20261228-0230a4]]). What is said of an agent's model within the
/// session is not here: the session itself waits for a tool then.
#[derive(Debug, Clone, PartialEq)]
pub enum Answering {
    /// It is the model's turn, and nothing came of it yet.
    Asked,
    /// Something came: a word, a thought, or that it goes on with either.
    Heard,
    /// The request failed, and the harness tries again; why, in the words of whoever answered.
    Refused(String),
    /// Nothing is asked of it: a tool runs, a person is waited for, or the turn is over.
    Rests,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Answer {
    Done,
    Mode(String),
    Output { text: String, cut: bool },
    Commands(Vec<Command>),
}

/// What a prompt that begins with a slash may name in a session (ADR-0119).
#[derive(Debug, Clone, PartialEq)]
pub struct Command {
    /// Without the slash, as it is called.
    pub name: String,
    pub description: String,
    /// What comes after the name; empty where nothing does or nobody says.
    pub hint: String,
    pub whose: Whose,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Whose {
    Agent,
    Person,
    Project,
    Extension,
    Server,
}

/// What of a session a prompt switches ([`Harness::switches`]).
#[derive(Debug, Clone, PartialEq)]
pub enum Switch {
    /// Its model or its effort.
    Model,
    /// Its permission mode, to this one.
    Mode(String),
    /// None of it: it is done as the person themselves, past the session's mode and rules (ADR-0120). What it does.
    Person(String),
}

/// Whether a session takes a prompt.
#[derive(Debug, Clone, PartialEq)]
pub enum Takes {
    Now,
    /// Not before what runs is over: until then it waits in the node's queue, where everybody sees it.
    Later,
    /// A command of the harness's own that it cannot do over its connection, and would lose the session by or take for
    /// words to the model: why.
    Never(String),
}

pub trait Driver: Send {
    /// What is said before anything else, for a harness that shakes hands first: a session of it is started once
    /// [`Signal::Ready`] came.
    fn open(&mut self) -> Vec<String> {
        Vec::new()
    }
    /// Whether a prompt can go to the session as it is now. [`Driver::encode`] refuses one that cannot.
    fn takes(&self, _prompt: &str) -> Takes {
        Takes::Now
    }
    /// Whether something runs that is told of as a turn only when it is over or broken off, so that a prompt in its
    /// place is not to go before that.
    fn hidden(&self) -> bool {
        false
    }
    fn encode(&mut self, control: Control) -> Result<Sent, String>;
    fn decode(&mut self, line: &str) -> Vec<Signal>;
}

// ---- gates: from a hook, from the stream or from the node's question tool, ending in one place

/// A tool call held for a person.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Gate {
    /// The harness's own id for it, when it has one.
    pub id: String,
    pub tool: String,
    pub input: Value,
    /// Set when the call is a question to the person.
    pub questions: Vec<Question>,
    /// The one file it asks to read, when that is all it does.
    pub reads: Option<PathBuf>,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Question {
    pub text: String,
    pub header: String,
    pub multi: bool,
    /// Each option's label and what choosing it means.
    pub options: Vec<(String, String)>,
}

/// Whether these are answers to the questions: by their exact texts and every question answered
/// (EXP-20261016-rq1404), one that takes one answer with one, another with at most its options and one in the
/// person's own words.
pub fn checked(questions: &[Question], answers: &BTreeMap<String, Vec<String>>) -> Result<(), String> {
    for q in questions {
        let text = &q.text;
        let given = answers.get(text).ok_or_else(|| format!("no answer for the question {text:?}"))?.len();
        let most = if q.multi { q.options.len() + 1 } else { 1 };
        if q.multi && (given == 0 || given > most) {
            return Err(format!("{text:?} takes between 1 and {most} answers"));
        }
        if !q.multi && given != 1 {
            return Err(format!("{text:?} takes exactly one answer"));
        }
    }
    match answers.keys().find(|k| !questions.iter().any(|q| q.text == **k)) {
        Some(extra) => Err(format!("{extra:?} is not one of the questions")),
        None => Ok(()),
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum Decision {
    Allow,
    Deny(String),
    /// By question, what was picked or said.
    Answers(BTreeMap<String, Vec<String>>),
    /// Nobody decided: left to whoever is at the terminal, or refused where there is none.
    Leave,
}

// ---- records

/// One line a harness wrote about a session, parsed once.
#[derive(Debug, Clone)]
pub struct Record<'a> {
    pub raw: &'a str,
    pub value: Value,
    pub kind: String,
    /// Stable, so a line read twice is known.
    pub id: String,
    /// Whether the conversation can be continued without it. Those that cannot go to the hub.
    pub kept: bool,
    /// It is the session's own thread and not a subagent's.
    pub main: bool,
    /// The person's words or the agent's, and not what goes with them.
    pub spoken: bool,
}

/// What reading a session's records one after another needs to remember.
#[derive(Debug, Default)]
pub struct ParseState {
    /// Calls whose results have not come, by their id: a harness's own, opaque to the caller.
    pub calls: std::collections::HashMap<String, (String, String)>,
    /// The session's own id, to tell its lines from those it copied; empty when not wanted.
    pub own: String,
    pub begun: bool,
    /// The calls that start an agent, until their results come.
    pub starting: std::collections::HashSet<String>,
    /// The model that the session had last, for what does not say by which it was done.
    pub model: String,
    /// What was typed for the prompt that comes next, in the harness's own form, where its record has another text.
    pub typed: Option<serde_json::Value>,
    /// The agents whose report was read, until they are woken.
    pub reported: std::collections::HashSet<String>,
    /// By call, a file's text as it was before an edit, or that a record lacked it: whichever of the
    /// hook and the record comes first waits for the other ([`ParseState::before`]).
    before: std::collections::HashMap<String, Option<String>>,
}

impl ParseState {
    /// A hook had the file as it was before `call`; kept when the call's record does not.
    pub fn before(&mut self, call: &str, text: String) -> Option<Fact> {
        match self.before.remove(call) {
            Some(None) => Some(fact::Body::Before { call: call.into(), text }.into()),
            _ => {
                self.before.insert(call.into(), Some(text));
                None
            }
        }
    }

    /// The record of `call`, with the text or without.
    fn recorded(&mut self, call: &str, has: bool) -> Option<fact::Body> {
        match self.before.remove(call) {
            Some(Some(text)) if !has => Some(fact::Body::Before { call: call.into(), text }),
            None if !has => {
                self.before.insert(call.into(), None);
                None
            }
            _ => None,
        }
    }
}

/// Where a conversation is or was: a directory on some machine, with what names it there.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Place {
    /// Which machine, by whatever name the caller has for it: in one place on one machine a
    /// conversation is written as it is.
    pub machine: String,
    pub session: String,
    /// The directory the conversation belongs to, where its records are kept.
    pub cwd: String,
    /// The one it was last in, when a `cd` took it to another; empty for none.
    pub last: String,
    /// The top of the checkout `cwd` is in; empty when it is in none.
    pub checkout: String,
    pub home: String,
    /// The harness's own directory there, which a sandbox has another of; empty when not known.
    pub config: String,
    /// The directory whose project holds the memory: the repository's, which its worktrees share.
    /// Empty for a session recorded before the node said it.
    pub project: String,
}

/// Gives each record of a conversation in its turn as it is to be written; none for one that is left out.
pub type Rewrite = Box<dyn FnMut(&str) -> Option<String> + Send>;

pub trait Records: Send + Sync {
    /// Where the records of session `id` in `cwd` are, under the harness's directory `config`.
    fn path(&self, config: &Path, cwd: &str, id: &str) -> PathBuf;
    /// The records of every session there are under `config`, whatever became of it.
    fn all(&self, config: &Path) -> Vec<PathBuf>;
    /// A directory of more files of the same session, its subagents'.
    fn beside(&self, records: &Path) -> Option<PathBuf>;
    /// `None` for a line that is none of the harness's.
    fn read<'a>(&self, raw: &'a str, main: bool) -> Option<Record<'a>>;
    fn facts(&self, record: &Record, state: &mut ParseState) -> Vec<Fact>;
    /// Whether a line is the record `id`, asked of each line of a file: one that does not have it in it is not read.
    fn is(&self, raw: &str, id: &str) -> bool {
        raw.contains(id) && self.read(raw, true).is_some_and(|r| r.id == id)
    }
    /// The agent that a file beside the records tells of, when it is no records itself.
    fn agent_of(&self, _file: &Path) -> Option<String> {
        None
    }
    /// What that file says of it.
    fn agent(&self, _id: &str, _said: &str) -> Option<Fact> {
        None
    }
    /// The directory the session was in when it wrote a record.
    fn cwd(&self, raw: &str) -> Option<String>;
    /// Where the memory of the project whose main directory is `project` is kept, if it is in files.
    fn memory(&self, config: &Path, project: &Path) -> Option<PathBuf>;
    /// The project a record says the memory is under, for a conversation whose place does not
    /// ([`Place::project`]).
    fn project(&self, raw: &str) -> Option<String>;
    /// The prompt a record says the session was started with, which the harness goes on with whatever it is told
    /// at a resume.
    fn prompt(&self, _raw: &str) -> Option<String> {
        None
    }
    /// Each record of a conversation as it is with that prompt left out of it, for the harness to make it
    /// anew; none for one that is left out itself.
    fn unprompted(&self) -> Rewrite {
        Box::new(|raw| Some(raw.to_string()))
    }
    /// Writes a conversation at a place, one record at a time.
    fn restore(&self, to: Place) -> Box<dyn Restore>;
}

/// A restore under way. Records are pushed in and lines come out, because they arrive from the hub
/// over a stream: an iterator here would have to block on it.
pub trait Restore: Send {
    /// The records from here on were written at `from`. A fork's fork has more than one author.
    fn from(&mut self, from: &Place);
    /// The line to write for a record, or none for one that stays behind.
    fn line(&mut self, raw: &str) -> Option<String>;
    /// The lines that end a fork, after the last of those copied: what became of the calls it was cut off
    /// from, and `text`, which tells the model where it goes on, for a person to read too. Written `at` (RFC
    /// 3339), each under an id of its own from `ids`.
    fn notice(&mut self, ids: &mut dyn FnMut() -> String, at: &str, text: &str) -> Vec<String>;
    /// The id of the last line given.
    fn last(&self) -> Option<&str>;
    /// A text that goes along with the conversation, such as its memory, as the place has it.
    fn text(&self, text: &str) -> String;
}

// ---- a session the node did not start

/// Where a harness is to send its hooks.
pub enum HookEndpoint<'a> {
    Http {
        url: &'a str,
    },
    /// For a sandbox, whose loopback is closed: a socket of the session's own, which this variable of its environment
    /// names, so that sessions may share their settings.
    Socket {
        variable: &'a str,
        curl: &'a Path,
    },
}

/// What a hook says. The session's own part is said in full each time, as a hook may be the first
/// the node hears of it.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct HookEvent {
    pub session: String,
    pub name: String,
    /// It is one of the session's agents' and not its own: where that works is not where the session does.
    pub of_agent: bool,
    pub cwd: Option<String>,
    /// Its records' file.
    pub file: Option<PathBuf>,
    pub ended: bool,
    /// Said by the hook alone, so with no record: a reindex keeps them as they are.
    pub facts: Vec<Fact>,
    /// The body is a record: facts are read from it that no other record has.
    pub keep: bool,
    /// By call, a file as it was before the call changed it ([`ParseState::before`]).
    pub before: Option<(String, String)>,
    pub gate: Option<Gate>,
    /// Its records are to be read now: what follows a turn's end outruns the next poll.
    pub read_now: bool,
}

/// A running session as the harness itself lists it.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Found {
    pub pid: u32,
    pub session: String,
    pub cwd: String,
    pub started_ms: i64,
    pub status: Status,
    /// Where it takes messages from outside; empty for nowhere.
    pub mailbox: PathBuf,
    /// The dialog that waits at its terminal, if one does.
    pub dialog: Option<Dialog>,
}

/// What a dialog at a terminal waits for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Dialog {
    /// The person's leave for a call, or something the harness has no word for that is known here.
    Call,
    /// The person's answer to a question of the agent's.
    Question,
    /// A choice in a menu of the harness's own, such as the one that confirms a switch of model.
    Menu,
}

/// A prompt for a session that is neither driven nor wrapped.
#[derive(Debug, Clone, PartialEq)]
pub struct Letter {
    pub lines: String,
    /// What to tell the person of how it arrives.
    pub note: &'static str,
}

pub trait Observer: Send + Sync {
    /// The settings that make a session of the person's call the node.
    fn settings(&self, at: HookEndpoint, timeout_secs: u32) -> Value;
    fn hook(&self, body: &Value, files: &dyn Files) -> Option<HookEvent>;
    /// The reply to the hook of `gate`.
    fn decision(&self, gate: &Gate, decision: &Decision) -> Value;
    /// The sessions listed under the harness's directory `config`; an entry may outlive its process.
    fn discover(&self, config: &Path, files: &dyn Files) -> Vec<Found>;
    /// `None` when nothing from outside reaches a session.
    fn letter(&self, to: &Found, config: &Path, mode: &str, text: &str, files: &dyn Files) -> Option<Letter>;
}

// ---- a session at a terminal of ours

pub enum Intent<'a> {
    Prompt(&'a str),
    Interrupt {
        then: Option<&'a str>,
    },
    Model {
        model: &'a str,
        effort: &'a str,
    },
    Mode(&'a str),
    /// The answers to the question it has open.
    Answers(&'a BTreeMap<String, Vec<String>>),
}

/// What the node knows of the session the keys are for.
#[derive(Debug, Default)]
pub struct View<'a> {
    pub mode: &'a str,
    pub open: &'a [Question],
}

#[derive(Debug, Clone, PartialEq)]
pub enum Step {
    /// Text, a pause for the box to take it, then Enter.
    Submit(String),
    Press {
        keys: String,
        times: u32,
    },
    Pause(Duration),
}

/// What is typed, and what typing it must not leave behind.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Keys {
    pub steps: Vec<Step>,
    pub keep: Option<Keep>,
    pub note: &'static str,
}

/// A value typed over the person's own, and its key in the file it is saved to.
pub type Typed = (&'static str, String);

/// A file in the harness's directory that typing the keys changes, read before the first and watched to
/// the last. No other keys that change it are typed meanwhile, at any session.
#[derive(Debug, Clone)]
pub struct Keep {
    pub file: &'static str,
    pub typed: Vec<Typed>,
    /// What to write in the end, if anything: from the text before, empty for no file, and each other it
    /// has had since, the last of them as it stands.
    pub restored: fn(before: &str, since: &[String], typed: &[Typed]) -> Option<String>,
    /// Whether the harness has saved there what is waited for: put back before that, it would be written
    /// over.
    pub saved: fn(before: &str, since: &[String], typed: &[Typed]) -> bool,
}

impl PartialEq for Keep {
    fn eq(&self, other: &Self) -> bool {
        (self.file, &self.typed) == (other.file, &other.typed)
    }
}

/// A change to a file in the home directory: its text now, empty for none, to its text after, or nothing.
#[derive(Debug, Clone, Copy)]
pub struct Edit {
    pub file: &'static str,
    pub edited: fn(now: &str) -> Option<String>,
}

pub trait Terminal: Send + Sync {
    /// What goes before the person's own `args`, and the environment, for a session whose requests go
    /// through the node: it cannot read its account's defaults, of which `model` is one, empty for none.
    fn launch(&self, args: &[String], model: &str, env: &dyn Fn(&str) -> Option<String>) -> Invocation;

    /// What marks its first-run setup done, which would ask how to sign in.
    fn set_up(&self) -> Option<Edit>;

    fn keys(&self, intent: Intent, now: &View) -> Result<Keys, String>;

    /// A prompt as it can be typed there and be nothing but text, or why it cannot be.
    fn typed(&self, prompt: &str) -> Result<String, String>;
}
