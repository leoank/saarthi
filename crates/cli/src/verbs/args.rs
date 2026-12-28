//! What the verbs take.

use std::path::PathBuf;

use clap::{Args, Subcommand, ValueEnum};

use crate::HubArgs;
use crate::ctl::label;

/// What names a thing: an empty one, as of a variable that was never set, is a mistake.
fn id(s: &str) -> Result<String, String> {
    if s.trim().is_empty() { Err("it is empty".into()) } else { Ok(s.into()) }
}

/// What may be left out: empty, it was not said.
pub fn said(s: Option<String>) -> Option<String> {
    s.filter(|s| !s.trim().is_empty())
}

/// What every verb takes beside its own.
#[derive(Args)]
pub struct To {
    /// Print JSON, an object a line (see the guide, "From a shell and from scripts").
    #[arg(long)]
    pub json: bool,
    #[command(flatten)]
    pub hub: HubArgs,
}

#[derive(Args)]
pub struct With<A: Args> {
    #[command(flatten)]
    pub args: A,
    #[command(flatten)]
    pub to: To,
}

#[derive(Subcommand)]
pub enum Verb {
    /// Start a session on a node, in a directory under one of its spawn roots; prints its id, or with `--wait` its reply.
    Start(With<Start>),
    /// Send a prompt to a session. One at work takes it at its next step.
    Send(With<Send>),
    /// Wait until a session's turn is over and print the reply: that of the latest prompt the hub knows of, or the first after
    /// `--after`, as is right after a `send`.
    Wait(With<Wait>),
    /// Go on with a session that has ended.
    Resume(With<Resume>),
    /// Start another session with what was said in this one, where it ran or elsewhere.
    Fork(With<Fork>),
    /// What was said and done in a session.
    Show(With<Show>),
    /// How a session is, and what you may do with it.
    About(With<One>),
    /// Break off what a session does.
    Interrupt(With<One>),
    /// End a session.
    Kill(With<One>),
    /// Delete a session that has ended from the hub, for good.
    Rm(With<Rm>),
    /// Change a session's model, effort, permission mode or account.
    Set(With<Set>),
    /// Label sessions, `key=value`, or take labels off; prints what each has after.
    Label(With<Label>),
    /// Drop a prompt that waits in a session's queue, or send it now.
    Unqueue(With<Unqueue>),
    /// A session's background tasks; of one, the end of what it wrote.
    Tasks(With<Tasks>),
    /// What is typed for a session and not sent, or type it.
    Draft(With<Draft>),
    /// Put a question to people on a session that this client started, and print the answer.
    Ask(With<Ask>),
    /// Let a held call go on.
    Allow(With<Request>),
    /// Refuse a held call, or a question; the agent reads the message.
    Deny(With<Deny>),
    /// Answer a question, or several in their order.
    Answer(With<Answer>),
    /// List sessions, the live ones; or nodes, or what waits for a person.
    Ls(With<Ls>),
    /// Print each change to nodes, sessions and requests, beginning with all there is, until interrupted.
    Watch(With<Of>),
    /// Usage and time over a period, grouped.
    Stats(With<Stats>),
    /// Who this client is to the hub, and the hub's version.
    Whoami(With<Nothing>),
    /// The accounts, with what is used of each.
    Accounts(With<Nothing>),
    /// The models that an account can use, the newest first.
    Models(With<Models>),
    /// The quotas on the accounts, and how much of each is used.
    Quotas(With<Nothing>),
    /// What a label is set to, `project` when none is named.
    Labels(With<Labels>),
    /// The rules that label sessions by the directory or the repository that they began in.
    Rules(With<Nothing>),
    /// Set a rule for your own sessions, or with `--everyone` for all, or `--remove` one; those that are there gain and lose
    /// labels by it too, but for what somebody set by hand.
    Rule(With<Rule>),
    /// One node: how it is, or change it.
    Node(With<Node>),
    /// What a folder's own settings would have a session run, and to trust them.
    Trust(With<Trust>),
    /// An MCP server on stdin and stdout, for an agent to start sessions and work with them.
    Mcp(Mcp),
}

#[derive(Args)]
pub struct Nothing {}

/// Which account it runs under.
#[derive(Args)]
pub struct Account {
    /// One of the hub's accounts.
    #[arg(long)]
    account: Option<String>,
    /// The node's own login, not one of the hub's.
    #[arg(long, conflicts_with = "account")]
    own_login: bool,
}

impl Account {
    pub fn is_said(&self) -> bool {
        self.own_login || self.account.as_ref().is_some_and(|a| !a.trim().is_empty())
    }

    /// None: as it is, or the usual one.
    pub fn pick(self) -> Option<String> {
        if self.own_login { Some("local".into()) } else { said(self.account) }
    }
}

/// Whether to wait for the turn.
#[derive(Args)]
pub struct Waits {
    /// Wait until the turn is over, and print the reply.
    #[arg(long)]
    pub wait: bool,
    /// `request`: also until the session waits for a person, with exit code 7. It means `--wait`.
    #[arg(long, value_enum)]
    pub until: Option<Until>,
    /// Give up waiting after so many seconds, with exit code 2. The session goes on. It means `--wait`.
    #[arg(long)]
    pub timeout: Option<u64>,
}

impl Waits {
    pub fn any(&self) -> bool {
        self.wait || self.until.is_some() || self.timeout.is_some()
    }
}

#[derive(Clone, Copy, PartialEq, ValueEnum)]
pub enum Until {
    /// The turn is over.
    Turn,
    /// It is, or a call is held or a question open.
    Request,
}

/// How a new session is.
#[derive(Args)]
pub struct How {
    /// Make the directory if it is not there.
    #[arg(long)]
    pub create: bool,
    /// The permission mode: `manual`, which asks, `acceptEdits`, `plan`, …
    #[arg(long)]
    pub mode: Option<String>,
    #[arg(long)]
    pub model: Option<String>,
    #[command(flatten)]
    pub account: Account,
    /// A launch profile of the node's, such as a sandbox, or `host`.
    #[arg(long)]
    pub profile: Option<String>,
    /// A label, `key=value`; repeatable.
    #[arg(long = "label", value_parser = label)]
    pub labels: Vec<(String, String)>,
    /// Told to the agent after its own system prompt, here and at each resume.
    #[arg(long)]
    pub system_prompt: Option<String>,
    /// A tool that runs without asking, as the agent writes such a rule; repeatable.
    #[arg(long = "allow-tool", value_name = "RULE")]
    pub allow_tools: Vec<String>,
    /// A tool that never runs; repeatable.
    #[arg(long = "forbid-tool", value_name = "RULE")]
    pub forbid_tools: Vec<String>,
    /// The same id again, within a day, is the same session and starts no other.
    #[arg(long, value_parser = id)]
    pub request_id: Option<String>,
    #[command(flatten)]
    pub waits: Waits,
}

#[derive(Args)]
pub struct Start {
    /// By its name or its id.
    #[arg(value_parser = id)]
    pub node: String,
    /// On the node; quote a `~` that is meant there.
    #[arg(value_parser = id)]
    pub dir: String,
    /// `-` reads it from stdin. Without one the session waits for it.
    pub prompt: Option<String>,
    /// The agent that it is of, as `saarthi node <node> --json` names those there: `claude-code` when not said and it is
    /// there, `pi`, or `codex`, which wants a sandboxed `--profile`.
    #[arg(long)]
    pub harness: Option<String>,
    #[command(flatten)]
    pub how: How,
}

#[derive(Args)]
pub struct Send {
    #[arg(value_parser = id)]
    pub session: String,
    /// `-` reads it from stdin.
    pub prompt: String,
    /// Once the session is idle. Not with `--wait`, as nobody can say yet which turn will be that prompt's.
    #[arg(long, conflicts_with_all = ["wait", "until", "timeout"])]
    pub queue: bool,
    /// In place of what the session does now.
    #[arg(long, conflicts_with = "queue")]
    pub interrupt: bool,
    /// A picture to go with it; repeatable.
    #[arg(long, value_name = "FILE")]
    pub attach: Vec<PathBuf>,
    /// The same id again, within a day, is the same prompt and sends no other.
    #[arg(long, value_parser = id)]
    pub request_id: Option<String>,
    #[command(flatten)]
    pub waits: Waits,
}

#[derive(Args)]
pub struct Wait {
    #[arg(value_parser = id)]
    pub session: String,
    /// The `cursor` that a verb printed with `--json`: the first turn that is over after it.
    #[arg(long, value_name = "CURSOR")]
    pub after: Option<String>,
    /// What to wait for; exit code 7 when it is a request.
    #[arg(long, value_enum, default_value = "turn")]
    pub until: Until,
    /// Give up after so many seconds, with exit code 2.
    #[arg(long)]
    pub timeout: Option<u64>,
}

#[derive(Args)]
pub struct Resume {
    #[arg(value_parser = id)]
    pub session: String,
    /// `-` reads it from stdin. Without one the session waits for it.
    pub prompt: Option<String>,
    #[arg(long)]
    pub model: Option<String>,
    #[command(flatten)]
    pub account: Account,
    /// As for `start`.
    #[arg(long, value_parser = id)]
    pub request_id: Option<String>,
    #[command(flatten)]
    pub waits: Waits,
}

#[derive(Args)]
pub struct Fork {
    #[arg(value_parser = id)]
    pub session: String,
    /// `-` reads it from stdin. Without one the session waits for it.
    pub prompt: Option<String>,
    /// Where to, in place of where it ran.
    #[arg(long, num_args = 2, value_names = ["NODE", "DIR"])]
    pub to: Vec<String>,
    /// Up to this item, it included, as `show --json` names it; without it, to the end of the last turn that is over.
    #[arg(long, value_name = "ITEM")]
    pub at: Option<String>,
    /// Leave the project's memory behind.
    #[arg(long)]
    pub skip_memory: bool,
    #[command(flatten)]
    pub how: How,
}

#[derive(Args)]
pub struct Show {
    #[arg(value_parser = id)]
    pub session: String,
    /// Only what the last so many lines of its transcript say.
    #[arg(long, value_name = "N")]
    pub last: Option<u32>,
    /// Stay, for what comes, until interrupted.
    #[arg(long)]
    pub follow: bool,
    /// Only what comes after this `cursor` of an item.
    #[arg(long, value_name = "CURSOR")]
    pub after: Option<String>,
    /// The conversation of one of its agents, by its id.
    #[arg(long, value_name = "ID")]
    pub agent: Option<String>,
}

#[derive(Args)]
pub struct One {
    #[arg(value_parser = id)]
    pub session: String,
}

#[derive(Args)]
pub struct Rm {
    #[arg(value_parser = id)]
    pub session: String,
    /// Do not ask. Needed where there is no terminal to ask at.
    #[arg(long)]
    pub yes: bool,
}

#[derive(Args)]
#[command(group = clap::ArgGroup::new("change").required(true).multiple(true).args(["model", "effort", "mode", "account", "own_login"]))]
pub struct Set {
    #[arg(value_parser = id)]
    pub session: String,
    #[arg(long)]
    pub model: Option<String>,
    #[arg(long)]
    pub effort: Option<String>,
    /// The permission mode.
    #[arg(long)]
    pub mode: Option<String>,
    #[command(flatten)]
    pub account: Account,
}

#[derive(Args)]
pub struct Label {
    /// Sessions, and the labels to set as `key=value`.
    #[arg(required = true, value_name = "SESSION|KEY=VALUE")]
    pub what: Vec<String>,
    /// A label to take off, by its key; repeatable.
    #[arg(long, value_name = "KEY")]
    pub remove: Vec<String>,
}

#[derive(Args)]
pub struct Unqueue {
    #[arg(value_parser = id)]
    pub session: String,
    /// The prompt's id, as `send --queue --json` gives it in `queued`.
    pub id: String,
    /// Send it now in place of dropping it.
    #[arg(long)]
    pub send: bool,
}

#[derive(Args)]
pub struct Tasks {
    #[arg(value_parser = id)]
    pub session: String,
    pub id: Option<String>,
    /// Stop it.
    #[arg(long, requires = "id")]
    pub stop: bool,
}

#[derive(Args)]
pub struct Draft {
    #[arg(value_parser = id)]
    pub session: String,
    /// `-` reads it from stdin.
    pub text: Option<String>,
    #[arg(long, conflicts_with = "text")]
    pub clear: bool,
}

#[derive(Args)]
pub struct Ask {
    #[arg(value_parser = id)]
    pub session: String,
    pub question: String,
    #[arg(required = true)]
    pub options: Vec<String>,
    /// Give up waiting after so many seconds, with exit code 2. The question stays open for a day, and the same
    /// `--request-id` waits on.
    #[arg(long)]
    pub timeout: Option<u64>,
    #[arg(long, value_parser = id)]
    pub request_id: Option<String>,
}

#[derive(Args)]
pub struct Request {
    /// Its id, as `ls requests` prints it.
    #[arg(value_parser = id)]
    pub request: String,
}

#[derive(Args)]
pub struct Deny {
    /// Its id, as `ls requests` prints it.
    #[arg(value_parser = id)]
    pub request: String,
    #[arg(default_value = "")]
    pub message: String,
}

#[derive(Args)]
pub struct Answer {
    /// The request's id; or a session's, for a question that stands at its terminal, with `--question`.
    #[arg(value_parser = id)]
    pub request: String,
    /// One for each question, in their order: an option's label, or words of your own.
    #[arg(required_unless_present = "questions")]
    pub answers: Vec<String>,
    /// `<question>=<answer>`, in place of the order; repeatable, also for each of several choices.
    #[arg(long = "question", value_name = "QUESTION=ANSWER", conflicts_with = "answers", value_parser = answer)]
    pub questions: Vec<(String, String)>,
}

/// The last `=` parts them: a question has one sooner than its answer.
fn answer(s: &str) -> Result<(String, String), String> {
    let (q, a) = s.rsplit_once('=').ok_or("write <question>=<answer>")?;
    Ok((q.into(), a.into()))
}

#[derive(Clone, Copy, PartialEq, ValueEnum)]
pub enum What {
    Sessions,
    Nodes,
    Requests,
}

/// Which sessions.
#[derive(Args)]
pub struct Of {
    /// Only on this node.
    #[arg(long)]
    pub node: Option<String>,
    /// Only in this directory and under it. A link on this machine is followed, as sessions know their directories without.
    #[arg(long)]
    pub dir: Option<String>,
    /// Only those that this launched: `client:phone`, `node:` for every one started at a machine, `me`.
    #[arg(long)]
    pub by: Option<String>,
    /// Only this person's; `me` for your own.
    #[arg(long)]
    pub person: Option<String>,
    /// Only those with this label, `key=value`; repeatable.
    #[arg(long = "label", value_parser = label)]
    pub labels: Vec<(String, String)>,
}

#[derive(Args)]
pub struct Ls {
    #[arg(value_enum, default_value = "sessions")]
    pub what: What,
    /// The ended sessions too; of the nodes, those whose way in to the hub is over.
    #[arg(long)]
    pub all: bool,
    /// The ended sessions alone.
    #[arg(long, conflicts_with = "all")]
    pub ended: bool,
    /// Those, live or ended, in which these words were said, the best first.
    #[arg(long, value_name = "WORDS", conflicts_with = "ended")]
    pub text: Option<String>,
    #[command(flatten)]
    pub of: Of,
    /// At most so many sessions; all the live ones, and 50 with `--all`, `--ended` or `--text`.
    #[arg(long)]
    pub limit: Option<usize>,
}

#[derive(Args)]
pub struct Stats {
    /// `label:<key>`, `node`, `account`, `model`, `directory` or `launcher`.
    #[arg(long = "group", value_name = "GROUP", default_value = "label:project")]
    pub group: String,
    /// How far back: `7d`, `12h`, a date `YYYY-MM-DD`, or `all`.
    #[arg(long, default_value = "30d")]
    pub since: String,
    #[command(flatten)]
    pub of: Of,
}

#[derive(Args)]
pub struct Models {
    /// Those of this account; of the first that you may see when neither it nor a machine is named.
    #[arg(default_value = "", conflicts_with = "session")]
    pub account: String,
    /// What a session that is started on this machine can have: under the account, or what is usual there.
    #[arg(long, value_parser = id)]
    pub node: Option<String>,
    /// Of which agent there, `pi`; the machine's first when it is not said.
    #[arg(long, value_name = "AGENT", requires = "node")]
    pub harness: Option<String>,
    /// There, under the machine's own login.
    #[arg(long, requires = "node", conflicts_with = "account")]
    pub own_login: bool,
    /// What this session can go on with.
    #[arg(long, value_parser = id, conflicts_with = "node")]
    pub session: Option<String>,
}

#[derive(Args)]
pub struct Labels {
    #[arg(default_value = "project")]
    pub key: String,
}

#[derive(Args)]
#[command(group = clap::ArgGroup::new("what").args(["dir", "remote", "remove"]).required(true))]
pub struct Rule {
    /// Its name: another by the same is in its place after.
    #[arg(value_parser = id)]
    pub id: String,
    /// What the sessions are labelled with, `key=value`.
    #[arg(value_parser = label, required_unless_present = "remove")]
    pub labels: Vec<(String, String)>,
    /// Those that began in this directory of any machine, or below it. `'~/work'`, in quotes, is in the home of each.
    #[arg(long)]
    pub dir: Option<String>,
    /// Those that began in a checkout of this repository, `github.com/some/app`, or of any below that name.
    #[arg(long)]
    pub remote: Option<String>,
    /// On this node alone.
    #[arg(long, value_parser = id)]
    pub node: Option<String>,
    /// Everybody's sessions, which an admin may.
    #[arg(long, conflicts_with = "person")]
    pub everyone: bool,
    /// This person's sessions, which an admin may.
    #[arg(long, value_parser = id)]
    pub person: Option<String>,
    /// Only say how many sessions gain and lose labels.
    #[arg(long)]
    pub dry_run: bool,
    /// Take the rule away, and with it the labels that it gave.
    #[arg(long, conflicts_with_all = ["labels", "node", "everyone", "person", "dry_run"])]
    pub remove: bool,
}

#[derive(Args)]
#[command(group = clap::ArgGroup::new("one").args(["health", "shells", "keep_awake", "account", "own_login"]))]
pub struct Node {
    #[arg(value_parser = id)]
    pub node: String,
    /// Its measurements, each as it was taken, since so long ago: `10m`, `2h`.
    #[arg(long, value_name = "SINCE", num_args = 0..=1, default_missing_value = "10m")]
    pub health: Option<String>,
    /// The shells that it keeps.
    #[arg(long)]
    pub shells: bool,
    #[arg(long, value_parser = ["on", "off"])]
    pub keep_awake: Option<String>,
    /// With `--account` or `--own-login`: of which agent the sessions are, `pi`; Claude Code's when it is not said.
    #[arg(long, value_name = "AGENT")]
    pub agent: Option<String>,
    /// Its sessions run under this account of the hub's when none is picked.
    #[arg(long, value_parser = id)]
    pub account: Option<String>,
    /// They run under its own login.
    #[arg(long)]
    pub own_login: bool,
}

#[derive(Args)]
pub struct Trust {
    /// By its name or its id.
    #[arg(value_parser = id)]
    pub node: String,
    /// On the node; quote a `~` that is meant there.
    #[arg(value_parser = id)]
    pub dir: String,
    /// The agent whose settings they are: the node's first when not said.
    #[arg(long)]
    pub harness: Option<String>,
    /// Print the programs of the folder's own that they name, too.
    #[arg(long, conflicts_with_all = ["seen", "end"])]
    pub read: bool,
    /// Trust it without being asked, as it was when it was printed with `--json`, which has this word.
    #[arg(long, value_name = "WORD", value_parser = id, conflicts_with = "end")]
    pub seen: Option<String>,
    /// Trust it no more.
    #[arg(long)]
    pub end: bool,
}

#[derive(Args)]
pub struct Mcp {
    /// What the sessions that this server starts are labelled with, `mcp=<name>`. Begun again by the same name, it has them
    /// again. This machine and directory when it is not said.
    #[arg(long)]
    pub name: Option<String>,
    /// See and steer every session that the client may, and not only those that this server started.
    #[arg(long)]
    pub every_session: bool,
    /// Offer `allow` and `deny` too. An agent may then let a call go on that is held for you.
    #[arg(long)]
    pub decide: bool,
    /// Let sessions start in the mode `auto`, in which the agent's own judgement stands in for most of your answers.
    #[arg(long)]
    pub auto: bool,
    /// Let sessions start in the mode `bypassPermissions`, in which nothing is asked, and in `auto`.
    #[arg(long)]
    pub bypass: bool,
    /// Every session starts in this launch profile, as a sandbox, and in no other.
    #[arg(long)]
    pub profile: Option<String>,
    #[command(flatten)]
    pub hub: HubArgs,
}
