//! The node's view of its sessions, merged from what their harness says in hooks, which name the
//! session and its transcript, in its own list of what runs, which adds the pid and idle or busy status
//! and finds sessions that predate the node, and in the stream of one the node started. Each known
//! session has a transcript tailer.

use std::collections::{BTreeSet, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::pin::Pin;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, OnceLock};
use std::time::Duration;

use saarthi_harness::claude::Claude;
use saarthi_harness::fact::{Body, Mark, SILENT_IN_CALL_MS, Status, TaskNews};
use saarthi_harness::{Dialog, Files, Harness, HookEvent, Origin, Records, wire};
use saarthi_proto::control::v2::State;
use saarthi_proto::event::v1::{Launch, Session, SessionStatus};
use saarthi_proto::event::v2;
use serde_json::Value;
use tokio::sync::{Mutex, mpsc, oneshot, watch};
use tokio::task::JoinHandle;

use crate::begun::Ledger;
use crate::containment;
use crate::disk::Disk;
use crate::outbox::{Outbox, now_ms};
use crate::refusal::Refusal;
use crate::registry::Record;
use crate::transcript::{self, Read, TailState, Told};

pub struct Sessions {
    /// Working directories whose sessions are not tracked at all (ADR-0028).
    ignore: Vec<glob::Pattern>,
    claude_dir: PathBuf,
    outbox: Outbox,
    poll: Duration,
    /// Never held while anything is sent: the link reads it as it connects, before it takes from the
    /// outbox, so a full outbox would stop both for good.
    entries: Mutex<HashMap<String, Entry>>,
    /// Of which the commands are asked for just now.
    pub(crate) asking: crate::control::Asking,
    /// One report at a time, so that the last one sent is of the latest state.
    reporting: Mutex<()>,
    /// Pids running under an `saarthi run` wrapper.
    wrapped: Mutex<HashSet<u32>>,
    /// The named Claude account each wrapped pid runs under (ADR-0046); absent for its own login.
    wrapped_tokens: Mutex<HashMap<u32, String>>,
    /// What the transcripts' tailers see of background shells, applied by `follow_seen`.
    seen: mpsc::UnboundedSender<(String, TaskNews)>,
    seen_rx: std::sync::Mutex<Option<mpsc::UnboundedReceiver<(String, TaskNews)>>>,
    /// Read what the hub lacks of sessions that are over, one after the other.
    catching: std::sync::Mutex<Catching>,
    one_catches: Arc<Mutex<()>>,
    /// No transcript is to be read now.
    stopped: AtomicBool,
    /// Those a session can be of; the first is the one of a session that names none.
    harnesses: Vec<Runs>,
    ask_claude: Option<AskClaude>,
    no_claude: std::sync::Mutex<Option<String>>,
    /// Whether that was found out once, one way or the other.
    claude_known: AtomicBool,
    looking: Mutex<()>,
    /// How often a program was asked for that starts one of them, and answered.
    answered: watch::Sender<u64>,
    begun: Ledger,
}

#[derive(Default)]
struct Catching {
    tasks: Vec<JoinHandle<()>>,
    /// Since the link did, whoever finds a harness has its sessions looked for.
    began: bool,
    /// The sessions of which an earlier run left something unsaid, for as long as a harness may still come.
    of: BTreeSet<String>,
}

/// A harness that this node runs sessions of.
struct Runs {
    harness: Arc<dyn Harness>,
    /// `None` for those of the node's first.
    apart: Option<Apart>,
}

impl Runs {
    /// Whether sessions of it can be started.
    fn is_there(&self) -> bool {
        self.apart.as_ref().is_none_or(|a| a.config.get().is_some())
    }

    /// Whether nobody knows that yet.
    fn is_asked(&self) -> bool {
        !self.is_there() && self.apart.as_ref().is_some_and(|a| a.answers.load(Ordering::SeqCst) == 0)
    }
}

/// Whether Claude Code can be started here: why not, where it cannot; nothing where that could not be found out.
pub type AskClaude = Box<dyn Fn() -> Pin<Box<dyn Future<Output = Option<Result<(), String>>> + Send>> + Send + Sync>;

/// Where a harness keeps its own of the user's, or why there is none; it takes as long as it takes.
pub type Ask = Box<dyn Fn() -> Pin<Box<dyn Future<Output = Result<PathBuf, String>> + Send>> + Send + Sync>;

/// A harness that has a program of its own on the machine, or may have.
struct Apart {
    program: String,
    /// Where it was the last time, or else usually is: what lies there is no other's, before it is found too.
    likely: PathBuf,
    /// Where it is, once it was found.
    config: OnceLock<PathBuf>,
    ask: Ask,
    /// Why it is not there, by the last answer. Held while it is asked.
    why: Mutex<String>,
    answers: AtomicU64,
}

/// How long a start waits to hear whether its harness is there: with what comes after that the hub still waits for it.
const ANSWERS_IN: Duration = Duration::from_secs(5);

/// The agents that work, as a session has them: who they are the hub knows.
fn at_work(ids: &[String]) -> Vec<v2::Agent> {
    ids.iter().map(|id| v2::Agent { id: id.clone(), ..Default::default() }).collect()
}

/// A session with a turn under way, or with agents at work after it.
pub struct Busy {
    pub id: String,
    /// It is at a dialog, for a person to answer.
    pub waits: bool,
    /// When it last wrote, its subagents too.
    pub written_ms: Option<i64>,
}

struct Entry {
    session: Session,
    harness: Arc<dyn Harness>,
    /// Seen in the registry, so leaving it means the process is gone.
    in_registry: bool,
    /// From the registry: where a prompt can be delivered.
    socket: String,
    /// The harness's directory whose registry lists it, once seen there.
    config: PathBuf,
    /// Started by the node's spawner, which owns its input and knows idle from busy; the
    /// registry's status of such a session stays `busy` (EXP-20261106-37f79k).
    spawned: bool,
    /// When a prompt was handed to it at its terminal, until it says itself that it works.
    prompted: Option<std::time::Instant>,
    tail: Option<Tail>,
    /// Each background shell's output file, as a spawned session's stream named it.
    task_outputs: HashMap<String, String>,
    /// The hub was told of which repository the directory is that it began in.
    placed: bool,
}

/// Where and how to deliver a prompt to a running session.
#[derive(Debug, Clone, PartialEq)]
pub struct PromptTarget {
    pub pid: u32,
    pub socket: PathBuf,
    pub permission_mode: String,
}

struct Tail {
    tell: mpsc::UnboundedSender<Told>,
    /// Given when the session ended, it reads what is left and stops.
    stop: watch::Sender<Option<i64>>,
    task: JoinHandle<TailState>,
}

/// How long the files of a session's shells are looked at for one list.
const LOOKS_FOR: Duration = Duration::from_secs(10);

/// How often the running shells of terminal sessions are checked for an end the transcript
/// did not record.
const SHELL_SWEEP: Duration = Duration::from_secs(30);

/// How long a session at a terminal may be listed as idle after a prompt before that is believed: one that
/// starts no turn, as a command of the harness's own, leaves it idle.
const TAKES_A_PROMPT: Duration = Duration::from_secs(3);

/// The harness's own id of the session that a transcript is of.
fn own(file: &Path) -> String {
    file.file_stem().and_then(|s| s.to_str()).unwrap_or_default().to_string()
}

impl Sessions {
    /// What the sessions tell the hub through.
    pub fn outbox(&self) -> &Outbox {
        &self.outbox
    }

    pub fn new(claude_dir: PathBuf, outbox: Outbox, poll: Duration, ignore: Vec<glob::Pattern>) -> Self {
        let (seen, seen_rx) = mpsc::unbounded_channel();
        Self {
            asking: Default::default(),
            seen,
            seen_rx: std::sync::Mutex::new(Some(seen_rx)),
            ignore,
            claude_dir,
            outbox,
            poll,
            entries: Mutex::new(HashMap::new()),
            reporting: Mutex::new(()),
            wrapped: Mutex::new(HashSet::new()),
            wrapped_tokens: Mutex::new(HashMap::new()),
            catching: Default::default(),
            one_catches: Default::default(),
            answered: watch::Sender::new(0),
            stopped: Default::default(),
            harnesses: vec![Runs { harness: Arc::new(Claude), apart: None }],
            ask_claude: None,
            no_claude: Default::default(),
            claude_known: Default::default(),
            looking: Default::default(),
            begun: Default::default(),
        }
    }

    /// How each that this node started was begun.
    pub fn begun(&self) -> &Ledger {
        &self.begun
    }

    /// Has the hub told, when it is there again, of those that somebody at the machine started.
    pub async fn tell_begun(&self) {
        for k in self.begun.untold() {
            self.outbox.begun(&k.session, k.how).await;
            self.begun.told(&k.session);
        }
    }

    /// With another harness, before the ones it has.
    pub fn with_harness(mut self, harness: Arc<dyn Harness>) -> Self {
        self.harnesses.insert(0, Runs { harness, apart: None });
        self
    }

    /// With one more, which `program` starts. It is there once `ask` has found it, which keeps its own in `likely` until
    /// that says otherwise.
    pub fn and_harness(mut self, harness: Arc<dyn Harness>, program: String, likely: PathBuf, ask: Ask) -> Self {
        let (config, why, answers) = Default::default();
        self.harnesses.push(Runs { harness, apart: Some(Apart { program, likely, config, ask, why, answers }) });
        self
    }

    /// With a way to find out whether Claude Code is there. It is taken to be until that says otherwise.
    pub fn looks_for_claude(mut self, ask: AskClaude) -> Self {
        self.ask_claude = Some(ask);
        self
    }

    /// Why sessions of Claude Code cannot be started, where it is known that they cannot.
    fn without_claude(&self) -> Option<String> {
        self.no_claude.lock().expect("not poisoned").clone()
    }

    /// Asks once at a time, so that the later answer is the one that counts. For a claude that was found this is done when a
    /// start does not find it.
    pub async fn look_for_claude(&self) {
        let Some(ask) = &self.ask_claude else { return };
        let _one = self.looking.lock().await;
        let Some(is_there) = ask().await else { return };
        self.claude_known.store(true, Ordering::SeqCst);
        let was = std::mem::replace(&mut *self.no_claude.lock().expect("not poisoned"), is_there.clone().err());
        if was != is_there.clone().err() {
            tracing::info!("sessions of claude-code: {}", is_there.err().unwrap_or("they can be started".into()));
            self.answered.send_modify(|n| *n += 1);
        }
    }

    fn apart(&self, harness: &dyn Harness) -> Option<&Apart> {
        self.harnesses.iter().find(|r| r.harness.id() == harness.id())?.apart.as_ref()
    }

    /// Changes each time that somebody has heard whether a harness is there.
    pub fn answered(&self) -> watch::Receiver<u64> {
        self.answered.subscribe()
    }

    /// Asks for each harness that is not there; returns once all have answered. Claude Code is taken to be there, so it is asked
    /// for `first` too.
    pub async fn ask_all(&self, first: bool) {
        let others = async {
            for apart in self.harnesses.iter().filter_map(|r| r.apart.as_ref()) {
                let _ = self.ask(apart).await;
            }
        };
        let claude = async {
            if first || self.without_claude().is_some() {
                self.look_for_claude().await;
            }
        };
        tokio::join!(claude, others);
    }

    /// Asks once at a time: whoever comes meanwhile has the same answer.
    async fn ask(&self, apart: &Apart) -> Result<(), String> {
        let before = apart.answers.load(Ordering::SeqCst);
        let mut why = apart.why.lock().await;
        if apart.config.get().is_some() {
            return Ok(());
        }
        if apart.answers.load(Ordering::SeqCst) != before {
            return Err(why.clone());
        }
        let answer = match (apart.ask)().await {
            Ok(config) => {
                tracing::info!(program = %apart.program, config = %config.display(), "sessions of it can be started");
                let _ = apart.config.set(config);
                Ok(())
            }
            Err(e) => {
                // It is asked for again and again, and said once.
                if *why != e {
                    tracing::info!(program = %apart.program, "no sessions of it: {e}");
                }
                *why = e.clone();
                Err(e)
            }
        };
        apart.answers.fetch_add(1, Ordering::SeqCst);
        drop(why);
        self.answered.send_modify(|n| *n += 1);
        answer
    }

    /// The harness called `name`, for a session that is to be started. One that is not there is asked for again, as it may
    /// have come since; one that does not say in time whether it is there goes on being asked.
    pub async fn harness_wanted(self: &Arc<Self>, name: &str) -> Result<Arc<dyn Harness>, Refusal> {
        let none = match self.harness_called(name) {
            Ok(harness) if harness.id() == Claude.id() => return self.claude_wanted(harness, name).await,
            Ok(harness) => return Ok(harness),
            Err(none) => none,
        };
        let Some(at) = self.harnesses.iter().position(|r| r.harness.id() == name && r.apart.is_some()) else {
            return Err(Refusal::invalid(none));
        };
        let this = self.clone();
        let asked = tokio::spawn(async move {
            let runs = &this.harnesses[at];
            this.ask(runs.apart.as_ref().expect("looked for")).await.map(|()| runs.harness.clone())
        });
        match tokio::time::timeout(ANSWERS_IN, asked).await {
            Ok(Ok(Ok(harness))) => Ok(harness),
            Ok(Ok(Err(why))) => Err(Refusal::invalid(format!("{none}: {why}"))),
            Ok(Err(e)) => Err(format!("asking for {name}: {e}").into()),
            Err(_) => Err(Refusal::later(format!(
                "{name} is still being asked whether it is there, which takes long on a busy machine: start it again in a \
                 moment. Nothing was started"
            ))),
        }
    }

    /// Waits for what a node that has just begun is finding out, or asks once more where that could not be told. When it takes
    /// too long Claude Code is taken to be there.
    async fn first_look(&self) {
        let known = || self.claude_known.load(Ordering::SeqCst) || self.ask_claude.is_none();
        let look = async {
            drop(self.looking.lock().await);
            if !known() {
                self.look_for_claude().await;
            }
        };
        if !known() {
            let _ = tokio::time::timeout(ANSWERS_IN, look).await;
        }
    }

    /// Claude Code, unless there is none, for which it is asked once more. Another agent is never started in its place.
    async fn claude_wanted(&self, claude: Arc<dyn Harness>, name: &str) -> Result<Arc<dyn Harness>, Refusal> {
        self.first_look().await;
        if self.without_claude().is_none() {
            return Ok(claude);
        }
        if tokio::time::timeout(ANSWERS_IN, self.look_for_claude()).await.is_err() {
            return Err(Refusal::later(format!(
                "{} is still being looked for: start it again in a moment. Nothing was started",
                claude.id()
            )));
        }
        let Some(why) = self.without_claude() else { return Ok(claude) };
        let none = format!("this node runs no sessions of {}: {why}", claude.id());
        Err(Refusal::invalid(match name {
            "" => format!("{none}. No agent was named, which means that one: name another to start it"),
            _ => none,
        }))
    }

    /// The files with the user's own login of those harnesses that are told it.
    pub fn logins(&self) -> Vec<PathBuf> {
        self.all().filter_map(|h| Some(self.config_of(&**h).join(h.login()?))).collect()
    }

    /// What starts a harness that has a program of its own here.
    pub fn program_of(&self, harness: &dyn Harness) -> Option<&str> {
        self.apart(harness).map(|a| a.program.as_str())
    }

    /// Where a harness keeps its own on the host.
    pub fn config_of(&self, harness: &dyn Harness) -> &Path {
        self.apart(harness).map_or(&self.claude_dir, |a| a.config.get().unwrap_or(&a.likely))
    }

    /// The harness whose records are at `file`, on the host or in a directory of one of the `profiles`.
    fn harness_at(&self, file: &Path, profiles: &[(String, PathBuf)]) -> &Arc<dyn Harness> {
        &self.runs_at(file, profiles).harness
    }

    fn runs_at(&self, file: &Path, profiles: &[(String, PathBuf)]) -> &Runs {
        let boxed = profiles.iter().map(|(_, dir)| dir).find(|dir| file.starts_with(dir));
        let its = |r: &&Runs| match boxed {
            Some(dir) => dir.ends_with(r.harness.folder()),
            None => file.starts_with(self.config_of(&*r.harness)),
        };
        self.harnesses.iter().find(its).unwrap_or(&self.harnesses[0])
    }

    /// The harness whose own files, hooks and registry the node watches.
    pub fn harness(&self) -> &Arc<dyn Harness> {
        &self.harnesses[0].harness
    }

    /// Those that sessions can be started of.
    pub fn harnesses(&self) -> Vec<String> {
        let without = self.without_claude().is_some();
        let offered = self.all().filter(|h| !(without && h.id() == Claude.id()));
        offered.map(|h| h.id().to_string()).collect()
    }

    /// Those whose records and logins are here. Claude Code's may be without its program.
    pub fn all(&self) -> impl Iterator<Item = &Arc<dyn Harness>> {
        self.harnesses.iter().filter(|r| r.is_there()).map(|r| &r.harness)
    }

    /// Those that may come too: what is theirs is no other's.
    pub fn ever(&self) -> impl Iterator<Item = &Arc<dyn Harness>> {
        self.harnesses.iter().map(|r| &r.harness)
    }

    /// The one called `name`, whose records are here; the node's first, which is Claude Code, when it is empty. Whether it can be
    /// started [`Self::harness_wanted`] says.
    pub fn harness_called(&self, name: &str) -> Result<Arc<dyn Harness>, String> {
        let known = self.all().find(|h| name.is_empty() || h.id() == name);
        known.cloned().ok_or_else(|| format!("this node runs no sessions of {name}"))
    }

    /// The same of one whose program may be gone, for what a session of it is.
    pub fn harness_known(&self, name: &str) -> Option<&Arc<dyn Harness>> {
        self.ever().find(|h| name.is_empty() || h.id() == name)
    }

    /// The harness of a session.
    pub async fn harness_of(&self, id: &str) -> Arc<dyn Harness> {
        self.entries.lock().await.get(id).map_or_else(|| self.harness().clone(), |e| e.harness.clone())
    }

    /// A session as the hub is told of it.
    fn stated(&self, e: &Entry) -> Session {
        let caps = e.harness.caps(wire::origin(e.session.launch()));
        Session { caps: Some(wire::caps(&caps)), ..e.session.clone() }
    }

    /// Tells the hub how a session now stands, after a change to its entry.
    async fn report(&self, id: &str) {
        let _turn = self.reporting.lock().await;
        let mut began = None;
        let session = self.entries.lock().await.get_mut(id).map(|e| {
            if !e.session.cwd.is_empty() && !std::mem::replace(&mut e.placed, true) {
                began = Some(PathBuf::from(&e.session.cwd));
            }
            self.stated(e)
        });
        let Some(session) = session else { return };
        self.outbox.session(session).await;
        // Nothing waits for the directory, which may be on a disk that does not answer.
        if let Some(dir) = began {
            let (outbox, id) = (self.outbox.clone(), id.to_string());
            tokio::spawn(async move {
                if let Some(checkout) = crate::repository::read(dir).await {
                    let state = v2::State { checkout: Some(checkout), ..Default::default() };
                    outbox.said(&id, vec![wire::fact(v2::fact::Body::State(state))]).await;
                }
            });
        }
    }

    /// Changes a known session's entry with `change`, and reports it when that says it did.
    async fn change(&self, id: &str, change: impl FnOnce(&mut Entry) -> bool) {
        let changed = self.entries.lock().await.get_mut(id).is_some_and(change);
        if changed {
            self.report(id).await;
        }
    }

    /// How a session came to be, for what can be done with it.
    pub async fn origin(&self, id: &str) -> Origin {
        if self.is_spawned(id).await {
            Origin::Spawned
        } else if self.is_wrapped(id).await {
            Origin::Wrapped
        } else {
            Origin::Bare
        }
    }

    /// Tells a session's tailer what another source says of its turns.
    pub async fn tell(&self, id: &str, facts: Vec<Body>, read: Read) {
        if let Some(entry) = self.entries.lock().await.get(id) {
            entry.tell(facts, read);
        }
    }

    /// Takes what a spawned session's stream says of it: its state is kept and reported, and what
    /// concerns its turn goes to its tailer.
    pub async fn take(&self, id: &str, fact: Body) {
        match fact {
            Body::Mark(_) => self.tell(id, vec![fact], Read::Before).await,
            Body::Status(s) => self.set_status(id, status(s)).await,
            Body::Mode(m) => self.set_permission_mode(id, &m).await,
            Body::Suggestion(text) => self.set_suggestion(id, &text).await,
            // What its records say of the conversation comes from them.
            Body::Item(_) | Body::Usage(_) if self.harness_of(id).await.records().is_some() => {}
            // The hub keeps the windows per account (ADR-0042).
            Body::Item(_) | Body::Usage(_) | Body::Context { .. } | Body::Windows(_) => {
                self.outbox.said(id, wire::said(&fact).into_iter().collect()).await;
            }
            Body::Task(news) => {
                let apply = |e: &mut Entry| {
                    crate::tasks::apply(&mut e.session.background_tasks, &mut e.task_outputs, news, now_ms(), 0)
                };
                self.change(id, apply).await;
            }
            // For keep-awake: the stream of a session that the node drives says it is idle while they work.
            Body::AtWork(agents) => {
                let agents = at_work(&agents);
                let apply = |e: &mut Entry| {
                    let changed = e.session.agents != agents;
                    e.session.agents = agents;
                    changed
                };
                self.change(id, apply).await;
            }
            _ => {}
        }
    }

    /// A session in an ignored working directory: not listed, not tailed, not held.
    pub fn ignored(&self, cwd: &str) -> bool {
        self.ignore.iter().any(|p| p.matches(cwd))
    }

    /// Every session the node knows, for the registration message after a (re)connect.
    pub async fn snapshot(&self) -> Vec<Session> {
        self.entries.lock().await.values().map(|e| self.stated(e)).collect()
    }

    /// One of them, as the hub is told of it.
    pub(crate) async fn stated_as(&self, id: &str) -> Option<Session> {
        self.entries.lock().await.get(id).map(|e| self.stated(e))
    }

    /// Marks a pid as running under a wrapper, or no longer, and updates its session; a
    /// wrapper that started it under a named Claude account says which (ADR-0046).
    pub async fn set_wrapped(&self, pid: u32, wrapped: bool, account: &str) {
        {
            let mut set = self.wrapped.lock().await;
            let mut tokens = self.wrapped_tokens.lock().await;
            if wrapped {
                set.insert(pid);
                if !account.is_empty() {
                    tokens.insert(pid, account.to_string());
                }
            } else {
                set.remove(&pid);
                tokens.remove(&pid);
            }
        }
        let mut changed = Vec::new();
        for entry in self.entries.lock().await.values_mut().filter(|e| e.session.pid == pid) {
            let launch = if wrapped { Launch::Wrapper } else { Launch::Bare };
            let token_changed = wrapped && !account.is_empty() && entry.session.account != account;
            if token_changed {
                entry.session.account = account.to_string();
            }
            if entry.session.launch() != launch || token_changed {
                entry.session.launch = launch.into();
                changed.push(entry.session.id.clone());
            }
        }
        for id in changed {
            self.report(&id).await;
        }
    }

    /// The hub's token a session now runs under, after a switch (ADR-0086); reported.
    pub async fn set_account(&self, id: &str, name: &str) {
        let set = |e: &mut Entry| std::mem::replace(&mut e.session.account, name.to_string()) != name;
        self.change(id, set).await;
        let Some(pid) = self.pid(id).await else { return };
        // A wrapped session's name is kept by pid too, for the registry's next read.
        if let Some(t) = self.wrapped_tokens.lock().await.get_mut(&pid) {
            *t = name.to_string();
        }
    }

    pub async fn is_wrapped(&self, id: &str) -> bool {
        match self.pid(id).await {
            Some(pid) => self.wrapped.lock().await.contains(&pid),
            None => false,
        }
    }

    /// Known and not ended.
    pub async fn is_live(&self, id: &str) -> bool {
        let entries = self.entries.lock().await;
        entries.get(id).is_some_and(|e| e.session.ended_ms.is_none())
    }

    /// Whether a live session is idle, waiting for a prompt; None for one that is not live.
    pub async fn idle(&self, id: &str) -> Option<bool> {
        let entries = self.entries.lock().await;
        let e = entries.get(id).filter(|e| e.session.ended_ms.is_none())?;
        Some(e.session.status() == SessionStatus::Idle)
    }

    /// Whether a live session is working on a turn.
    pub async fn busy(&self, id: &str) -> bool {
        let entries = self.entries.lock().await;
        entries.get(id).is_some_and(|e| e.session.ended_ms.is_none() && e.session.status() == SessionStatus::Busy)
    }

    /// The sessions that work, their agents too, or wait for a person in the middle of it.
    pub async fn busy_ones(&self) -> Vec<Busy> {
        let entries = self.entries.lock().await;
        let works = |s: &Session| s.status() == SessionStatus::Busy || !s.agents.is_empty();
        let busy = entries.values().filter(|e| e.session.ended_ms.is_none() && works(&e.session));
        let one = |e: &Entry| {
            let own = PathBuf::from(&e.session.transcript_path);
            let beside = e.harness.records().and_then(|r| r.beside(&own)).map(|dir| Disk.list(&dir));
            let files = std::iter::once(own).chain(beside.into_iter().flatten());
            let written_ms = files.filter_map(|f| crate::disk::written_ms(&f)).max();
            // Agents that nobody has heard of for longer than one works in silence keep nothing awake: their end
            // may have been lost, and a terminal calls itself busy for as long as it counts on them.
            let silent = !e.session.agents.is_empty()
                && !e.session.at_dialog
                && written_ms.is_some_and(|at| now_ms() - at > SILENT_IN_CALL_MS);
            (!silent).then(|| Busy { id: e.session.id.clone(), waits: e.session.at_dialog, written_ms })
        };
        busy.filter_map(one).collect()
    }

    /// The dialog that waits at its terminal, as the harness lists the session now, some 10 ms after the
    /// dialog's hook ([[EXP-20261224-n6p7bs]]); the last scan may be two seconds old.
    pub async fn dialog(&self, id: &str) -> Option<Dialog> {
        let (pid, config) = self.entries.lock().await.get(id).map(|e| (e.session.pid, e.config.clone()))?;
        let listed = self.harness().observer()?.discover(&config, &Disk);
        listed.into_iter().find(|f| f.session == id && f.pid == pid)?.dialog
    }

    /// The permission mode in force, as the latest hook (or a spawned session's stream) said;
    /// empty when none has yet.
    pub async fn permission_mode(&self, id: &str) -> String {
        self.entries.lock().await.get(id).map(|e| e.session.permission_mode.clone()).unwrap_or_default()
    }

    /// Applies what the transcripts' tailers see of background shells, for as long as the node
    /// runs: a terminal session's shell is known as it starts, not at the turn's `Stop`
    /// (EXP-20261209-m72qv9). Spawned once, by the node.
    pub async fn follow_seen(self: std::sync::Arc<Self>) {
        let Some(mut rx) = self.seen_rx.lock().unwrap().take() else { return };
        // Some ends leave no line: every so often, a running shell whose output file no
        // process holds open any more has ended.
        let mut sweep = tokio::time::interval(SHELL_SWEEP);
        loop {
            tokio::select! {
                got = rx.recv() => {
                    let Some((id, news)) = got else { return };
                    let apply = |e: &mut Entry| {
                        let since = e.session.started_ms;
                        crate::tasks::apply(&mut e.session.background_tasks, &mut e.task_outputs, news, now_ms(), since)
                    };
                    self.change(&id, apply).await;
                }
                _ = sweep.tick() => self.sweep_shells().await,
            }
        }
    }

    /// Ends the running shells of sessions not spawned here (whose stream says when theirs
    /// end) that no process holds the output file of.
    async fn sweep_shells(&self) {
        let files: Vec<(String, String, PathBuf)> = {
            let entries = self.entries.lock().await;
            entries
                .values()
                .filter(|e| !e.spawned && e.session.ended_ms.is_none())
                .flat_map(|e| {
                    e.session.background_tasks.iter().filter(|t| t.status == "running").filter_map(|t| {
                        e.task_outputs.get(&t.id).map(|p| (e.session.id.clone(), t.id.clone(), PathBuf::from(p)))
                    })
                })
                .collect()
        };
        if files.is_empty() {
            return;
        }
        let checked = tokio::task::spawn_blocking(move || {
            files.into_iter().map(|(s, t, p)| (s, t, crate::tasks::held_open(&p))).collect::<Vec<_>>()
        })
        .await
        .unwrap_or_default();
        let mut by_session: HashMap<String, HashMap<String, Option<bool>>> = HashMap::new();
        for (s, t, held) in checked {
            by_session.entry(s).or_default().insert(t, held);
        }
        for (s, checks) in by_session {
            let end = |e: &mut Entry| crate::tasks::end_unheld(&mut e.session.background_tasks, &checks, now_ms());
            self.change(&s, end).await;
        }
    }

    /// A session's main transcript, as the node knows it.
    pub async fn transcript_path(&self, id: &str) -> Option<PathBuf> {
        let entries = self.entries.lock().await;
        let path = &entries.get(id)?.session.transcript_path;
        (!path.is_empty()).then(|| PathBuf::from(path))
    }

    /// The output file of a background shell of the session: as its stream named it, or as
    /// its transcript does. Of one in a sandbox only a file in its own directory: it could name any other of the user's.
    pub async fn task_output_file(&self, id: &str, task_id: &str) -> Option<PathBuf> {
        let (transcript, named, harness) = {
            let entries = self.entries.lock().await;
            let entry = entries.get(id)?;
            let named = entry.task_outputs.get(task_id).map(PathBuf::from);
            (entry.session.transcript_path.clone(), named, entry.harness.clone())
        };
        let own = containment::own_of(Path::new(&transcript)).map(Path::to_path_buf);
        let may = |path: &PathBuf| own.as_ref().is_none_or(|own| crate::fork::within(own, path));
        if named.is_some() {
            return named.filter(may);
        }
        let path = tokio::task::spawn_blocking({
            let task_id = task_id.to_string();
            move || crate::tasks::output_file(harness.records()?, Path::new(&transcript), &task_id)
        });
        path.await.ok().flatten().map(PathBuf::from).filter(may)
    }

    /// How each background shell of the session goes on, by what is in its file.
    pub async fn look_at_tasks(&self, id: &str) -> Vec<saarthi_proto::control::v2::Task> {
        let all = self.entries.lock().await.get(id).map(|e| e.session.background_tasks.clone()).unwrap_or_default();
        let mut files = Vec::new();
        for t in all {
            if let Some(path) = self.task_output_file(id, &t.id).await {
                files.push((t, path));
            }
        }
        // Whoever asked has given up by then.
        let until = std::time::Instant::now() + LOOKS_FOR;
        let in_time = move |_: &&(saarthi_proto::event::v1::BackgroundTask, PathBuf)| std::time::Instant::now() < until;
        let look =
            move || files.iter().take_while(in_time).filter_map(|(t, path)| crate::tasks::look(t, path)).collect();
        tokio::task::spawn_blocking(look).await.unwrap_or_default()
    }

    /// Records the next prompt a spawned session's stream suggests, or clears it ("").
    pub async fn set_suggestion(&self, id: &str, text: &str) {
        let text = text.trim();
        let set = |e: &mut Entry| std::mem::replace(&mut e.session.prompt_suggestion, text.to_string()) != text;
        self.change(id, set).await;
    }

    /// Records the mode a spawned session's stream reports, or one just switched to; the hub
    /// hears of a change.
    pub async fn set_permission_mode(&self, id: &str, mode: &str) {
        let set = |e: &mut Entry| std::mem::replace(&mut e.session.permission_mode, mode.to_string()) != mode;
        self.change(id, set).await;
    }

    pub async fn is_spawned(&self, id: &str) -> bool {
        let entries = self.entries.lock().await;
        entries.get(id).is_some_and(|e| e.spawned)
    }

    /// Starts tracking a session the spawner has just started, before the registry or a
    /// hook reports it: spawned, busy when it was given a first prompt, idle otherwise, its
    /// transcript tailed (from when the first prompt writes it) in `claude_dir`, the node's
    /// own config directory or a sandboxed profile's, under the launch `profile` (empty for
    /// the host) and the named Claude account `account` (empty for the node's own login).
    #[allow(clippy::too_many_arguments)]
    pub async fn add_spawned(
        &self,
        harness: Arc<dyn Harness>,
        id: &str,
        pid: u32,
        cwd: &str,
        claude_dir: &Path,
        profile: &str,
        account: &str,
        mode: &str,
        busy: bool,
    ) {
        {
            let mut entries = self.entries.lock().await;
            let entry = entries.entry(id.to_string()).or_insert_with(|| Entry::new(id, harness.clone()));
            entry.spawned = true;
            let s = &mut entry.session;
            s.launch = Launch::Spawned.into();
            s.pid = pid;
            s.cwd = cwd.to_string();
            s.transcript_path = records_path(&*harness, claude_dir, cwd, id);
            s.status = if busy { SessionStatus::Busy } else { SessionStatus::Idle }.into();
            s.profile = profile.to_string();
            s.account = account.to_string();
            // Until its stream says so itself.
            if !mode.is_empty() {
                s.permission_mode = mode.to_string();
            }
            s.ended_ms = None;
            self.ensure_tail(entry);
        }
        self.report(id).await;
    }

    /// The result of a command answered later than it arrived, such as a usage probe.
    pub async fn command_result(&self, result: saarthi_proto::node::v2::CommandResult) {
        self.outbox.command_result(result).await;
    }

    /// Sets an open session's status, as the spawner reads it from the stream.
    pub async fn set_status(&self, id: &str, status: SessionStatus) {
        let set = |e: &mut Entry| {
            let changes = e.session.ended_ms.is_none() && e.session.status() != status;
            if changes {
                e.session.status = status.into();
            }
            changes
        };
        self.change(id, set).await;
    }

    /// A prompt was handed to a session at a terminal: it works, and is said to before the prompt is answered
    /// for. Its registry says so a moment later.
    pub async fn prompted(&self, id: &str) {
        let set = |e: &mut Entry| {
            let changes = e.session.ended_ms.is_none() && e.session.status() != SessionStatus::Busy;
            if changes {
                e.session.status = SessionStatus::Busy.into();
                e.prompted = Some(std::time::Instant::now());
            }
            changes
        };
        self.change(id, set).await;
    }

    /// Ends a session whose process the node saw exit, if nothing has ended it yet.
    pub async fn finish(&self, id: &str) {
        self.change(id, Entry::end).await;
    }

    /// The launch profile the session runs under; empty for the host or an unknown session.
    pub async fn profile(&self, id: &str) -> String {
        let entries = self.entries.lock().await;
        entries.get(id).map(|e| e.session.profile.clone()).unwrap_or_default()
    }

    /// The session's pid, once the registry has given it.
    pub async fn pid(&self, id: &str) -> Option<u32> {
        let entries = self.entries.lock().await;
        entries.get(id).map(|e| e.session.pid).filter(|&p| p != 0)
    }

    /// The open session a pid belongs to.
    pub async fn session_for_pid(&self, pid: u32) -> Option<String> {
        let entries = self.entries.lock().await;
        entries.values().find(|e| e.session.pid == pid && e.session.ended_ms.is_none()).map(|e| e.session.id.clone())
    }

    pub fn claude_dir(&self) -> &Path {
        &self.claude_dir
    }

    /// Where to deliver a prompt to a session, or why it cannot be prompted.
    pub async fn prompt_target(&self, id: &str) -> Result<PromptTarget, Refusal> {
        let entries = self.entries.lock().await;
        let Some(e) = entries.get(id) else {
            // The hub asks its own node: it ran with an earlier run of this one, and ended with that.
            return Err(Refusal::state(State::Ended, "the session has ended: this node runs nothing of it"));
        };
        if e.session.ended_ms.is_some() {
            return Err(Refusal::state(State::Ended, "the session has ended"));
        }
        if e.socket.is_empty() {
            return Err("the session has no messaging socket in Claude Code's registry".into());
        }
        Ok(PromptTarget {
            pid: e.session.pid,
            socket: PathBuf::from(&e.socket),
            permission_mode: e.session.permission_mode.clone(),
        })
    }

    /// Updates the session a hook of the harness's names.
    pub async fn apply_hook(&self, input: &Value) {
        if let Some(event) = self.harness().observer().and_then(|o| o.hook(input, &Disk)) {
            self.apply(&event).await;
        }
    }

    /// Updates the session a hook is about. One that says its end ends it; any other hook on an
    /// ended session reopens it, as a resume does.
    pub async fn apply(&self, event: &HookEvent) {
        if self.ignored(event.cwd.as_deref().unwrap_or_default()) {
            return;
        }
        let mut entries = self.entries.lock().await;
        let entry =
            entries.entry(event.session.clone()).or_insert_with(|| Entry::new(&event.session, self.harness().clone()));
        let before = entry.session.clone();
        if let Some(cwd) = event.cwd.as_ref().filter(|_| !event.of_agent || entry.session.cwd.is_empty()) {
            entry.session.cwd.clone_from(cwd);
        }
        if let Some(file) = &event.file {
            entry.session.transcript_path = file.to_string_lossy().into_owned();
        }
        // Which agents work is known of the time after a turn: said at its end, and no more once the next begins.
        if event.facts.iter().any(|f| matches!(f.body, Body::Mark(Mark::Asked { .. } | Mark::Soon { .. }))) {
            entry.session.agents.clear();
            entry.prompted = None;
        }
        let mut marks = Vec::new();
        for fact in &event.facts {
            match &fact.body {
                Body::Mark(_) => marks.push(fact.body.clone()),
                Body::Mode(mode) => entry.session.permission_mode.clone_from(mode),
                Body::Suggestion(text) => entry.session.prompt_suggestion.clone_from(text),
                Body::Task(news) => {
                    let tasks = &mut entry.session.background_tasks;
                    crate::tasks::apply(tasks, &mut entry.task_outputs, news.clone(), now_ms(), 0);
                }
                Body::AtWork(agents) => entry.session.agents = at_work(agents),
                _ => {}
            }
        }
        if event.ended {
            entry.end();
        } else {
            entry.goes_on_at_a_terminal();
            entry.session.ended_ms = None;
            self.ensure_tail(entry);
            marks.extend(event.before.clone().map(|(call, text)| Body::Before { call, text }));
            if !marks.is_empty() || event.read_now {
                entry.tell(marks, if event.read_now { Read::After } else { Read::Later });
            }
        }
        let changed = entry.session != before;
        drop(entries);
        if changed {
            self.report(&event.session).await;
        }
    }

    /// Applies a registry scan: records update their sessions, and a session that was in the
    /// registry and has left it has ended.
    pub async fn apply_registry(&self, live: &[Record]) {
        let one_each = one_per_session(live);
        let mut changed = Vec::new();
        let mut entries = self.entries.lock().await;
        for record in one_each.iter().filter(|r| !self.ignored(&r.cwd)) {
            let new = || Entry::new(&record.session_id, self.harness().clone());
            let entry = entries.entry(record.session_id.clone()).or_insert_with(new);
            let before = entry.session.clone();
            entry.in_registry = true;
            entry.socket = record.messaging_socket_path.clone();
            let claude_dir = record.claude_dir.as_deref().unwrap_or(&self.claude_dir);
            entry.config = claude_dir.to_path_buf();
            let wrapped = self.wrapped.lock().await.contains(&record.pid);
            // Its own process may still be listed a moment after it ended.
            if entry.session.pid != record.pid {
                entry.goes_on_at_a_terminal();
            }
            let s = &mut entry.session;
            s.pid = record.pid;
            if wrapped {
                s.launch = Launch::Wrapper.into();
                if let Some(name) = self.wrapped_tokens.lock().await.get(&record.pid) {
                    s.account = name.clone();
                }
            }
            let said = saarthi_harness::claude::registry::status(&record.status);
            s.at_dialog = said == Status::Waiting;
            if entry.prompted.is_some_and(|at| said != Status::Idle || at.elapsed() > TAKES_A_PROMPT) {
                entry.prompted = None;
            }
            if !entry.spawned && entry.prompted.is_none() {
                s.status = status(said).into();
            }
            if s.cwd.is_empty() {
                s.cwd = record.cwd.clone();
            }
            if s.transcript_path.is_empty() {
                let claude_dir = record.claude_dir.as_deref().unwrap_or(&self.claude_dir);
                s.transcript_path = records_path(&**self.harness(), claude_dir, &record.cwd, &record.session_id);
            }
            if record.started_at > 0 {
                s.started_ms = record.started_at;
            }
            if !record.profile.is_empty() {
                s.profile = record.profile.clone();
            }
            s.ended_ms = None;
            self.ensure_tail(entry);
            // At every scan, as a turn may start and be taken back between two.
            if !entry.spawned {
                entry.tell(vec![Body::Status(said)], Read::Later);
            }
            if entry.session != before {
                changed.push(record.session_id.clone());
            }
        }
        for (id, entry) in entries.iter_mut() {
            let gone = entry.in_registry && !live.iter().any(|r| r.session_id == *id);
            if gone && entry.end() {
                changed.push(id.clone());
            }
        }
        drop(entries);
        for id in changed {
            self.report(&id).await;
        }
    }

    /// Stops all reading of transcripts until [`Self::read_on`], for them to be read from their start.
    pub async fn stop_reading(&self) {
        let catching = {
            let mut catching = self.catching.lock().unwrap();
            self.stopped.store(true, Ordering::Relaxed);
            std::mem::take(&mut catching.tasks)
        };
        for task in catching {
            task.abort();
            let _ = task.await;
        }
        let mut entries = self.entries.lock().await;
        for entry in entries.values_mut() {
            if let Some(tail) = entry.tail.take() {
                tail.task.abort();
                let _ = tail.task.await;
            }
        }
    }

    /// Follows the sessions that run again, after [`Self::stop_reading`].
    pub async fn read_on(&self) {
        let mut entries = self.entries.lock().await;
        self.stopped.store(false, Ordering::Relaxed);
        for entry in entries.values_mut().filter(|e| e.session.ended_ms.is_none()) {
            self.ensure_tail(entry);
        }
    }

    /// Reads what the hub lacks of the transcripts that nobody follows, those of sessions that ended, one
    /// after the other; `profiles` have directories of their own. Of a session that began and ended while no
    /// node ran the transcript is all there is. What the outbox holds for a session goes once its lines are
    /// sent, and at once when it has none to send. Of the sessions `of` which an earlier run left something unsaid
    /// it is told that they are, as that run may not have come to say even that. What is of a harness that is not there
    /// waits until that is known ([`Self::catch_up_again`]).
    pub fn catch_up(self: &Arc<Self>, profiles: Vec<(String, PathBuf)>, of: BTreeSet<String>) {
        let mut catching = self.catching.lock().unwrap();
        catching.began = true;
        catching.of.extend(of);
        self.catches(&mut catching, profiles);
    }

    /// The same once more, as a harness has said whether it is there. Before the link did it, and while it is to begin
    /// anew, that will.
    pub fn catch_up_again(self: &Arc<Self>, profiles: Vec<(String, PathBuf)>) {
        let mut catching = self.catching.lock().unwrap();
        if catching.began && !self.stopped.load(Ordering::Relaxed) {
            self.catches(&mut catching, profiles);
        }
    }

    fn catches(self: &Arc<Self>, catching: &mut Catching, profiles: Vec<(String, PathBuf)>) {
        catching.tasks.retain(|t| !t.is_finished());
        // Read before anything is looked for: one that answers later has all of it done again.
        let asked: Vec<String> =
            self.harnesses.iter().filter(|r| r.is_asked()).map(|r| r.harness.id().to_string()).collect();
        let of = if asked.is_empty() { std::mem::take(&mut catching.of) } else { catching.of.clone() };
        let this = self.clone();
        catching.tasks.push(tokio::spawn(async move {
            let _one = this.one_catches.clone().lock_owned().await;
            let (all, dirs, outbox) = (this.clone(), profiles.clone(), this.outbox.reader());
            let waits = !asked.is_empty();
            let owed = tokio::task::spawn_blocking(move || {
                let (now, known) = (now_ms(), all.outbox.files());
                let is_there = |file: &Path| all.runs_at(file, &dirs).is_there();
                let its = |dir: &Path| {
                    let of = all.harness_at(dir, &dirs).records();
                    let all = of.map(|r| r.all(dir)).unwrap_or_default().into_iter();
                    all.filter(|file| crate::containment::may_hold(dir, file)).collect::<Vec<_>>()
                };
                let hosts = all.all().map(|h| all.config_of(&**h));
                let mut found: Vec<PathBuf> = hosts
                    .chain(dirs.iter().map(|(_, dir)| dir.as_path()).filter(|d| is_there(d)))
                    .flat_map(its)
                    .collect();
                found.retain(|file| {
                    let since = all.outbox.looked(all.harness_at(file, &dirs).id());
                    let new = !known.contains_key(file) && crate::disk::written_ms(file).is_some_and(|at| at >= since);
                    let session = new.then(|| transcript::session_of(&**all.harness_at(file, &dirs), file)).flatten();
                    session.is_some_and(|s| !all.ignored(&s.cwd))
                });
                all.outbox.have_looked(now, found, asked);
                let files = all.outbox.files();
                let mut owed = BTreeSet::new();
                for h in all.all() {
                    let its = |file: &PathBuf| all.harness_at(file, &dirs).id() == h.id();
                    let its =
                        files.iter().filter(|(file, _)| its(file)).map(|(file, at)| (file.clone(), *at)).collect();
                    let Some(records) = h.records() else { continue };
                    owed.extend(transcript::owed(records, &its, |file, end| outbox.read_to(file, end)));
                }
                let of: HashSet<String> = of.iter().filter_map(|id| all.outbox.ids().own(id)).collect();
                let known: HashSet<String> = files.keys().filter(|f| is_there(f)).map(|f| own(f)).collect();
                owed.extend(files.into_keys().filter(|f| of.contains(&own(f)) && is_there(f)));
                (owed, known)
            });
            let (owed, known) = owed.await.unwrap_or_default();
            for id in this.outbox.held() {
                let read = this.entries.lock().await.get(&id).is_some_and(|e| e.tail.is_some());
                // Whose the others are is not known yet.
                if !read && !owed.iter().any(|f| own(f) == id) && (!waits || known.contains(&id)) {
                    this.outbox.release(&id).await;
                }
            }
            for file in owed {
                this.read_out(&file, &profiles).await;
                // One that says nothing of its session, or is followed after all.
                let id = own(&file);
                if this.entries.lock().await.get(&id).is_none_or(|e| e.tail.is_none()) {
                    this.outbox.release(&id).await;
                }
            }
        }));
    }

    /// The transcript of a session that is over was written anew: it is read from its start when it goes on,
    /// and not as one that somebody changed.
    pub async fn begin_anew(&self, id: &str) {
        if let Some(entry) = self.entries.lock().await.get_mut(id).filter(|e| e.session.ended_ms.is_some()) {
            entry.tail = None;
        }
    }

    /// Reads what a transcript has got since [`Self::catch_up`] looked, of a session that this run of the node did not
    /// have: its claude outlives a node that was killed, and says to the end what it was at.
    pub(crate) async fn read_late(&self, file: &Path, profiles: &[(String, PathBuf)]) {
        if std::fs::metadata(file).is_ok_and(|m| m.len() <= self.outbox.acked_to(file)) {
            return;
        }
        if let Some(entry) = self.entries.lock().await.get_mut(&own(file)) {
            if !entry.session.from_records || entry.tail.as_ref().is_some_and(|t| !t.task.is_finished()) {
                return;
            }
            entry.tail = None;
        }
        self.read_out(file, profiles).await;
    }

    /// Reads the transcript of a session that is over to its end, unless it is followed.
    async fn read_out(&self, file: &Path, profiles: &[(String, PathBuf)]) {
        let (harness, path) = (self.harness_at(file, profiles).clone(), file.to_path_buf());
        let of = harness.clone();
        let told = tokio::task::spawn_blocking(move || transcript::session_of(&*harness, &path)).await;
        let Ok(Some(mut session)) = told else {
            tracing::warn!(file = %file.display(), "it does not say where its session ran, so its lines stay here");
            return;
        };
        if self.ignored(&session.cwd) {
            return;
        }
        if let Some((name, _)) = profiles.iter().find(|(_, dir)| file.starts_with(dir)) {
            session.profile.clone_from(name);
        }
        // Its transcript does not say how it was begun.
        if let Some(k) = self.begun.get(&session.id) {
            session.launch = Launch::Spawned.into();
            (session.profile, session.account) = (k.how.profile, k.account);
            (session.permission_mode, session.started_ms) = (k.how.permission_mode, k.began_ms);
        }
        let (id, (done, over)) = (session.id.clone(), oneshot::channel::<()>());
        {
            let mut entries = self.entries.lock().await;
            let entry = entries.entry(id.clone()).or_insert_with(|| {
                let new = Entry::new(&id, of);
                Entry { session, ..new }
            });
            if entry.tail.is_some() || entry.session.ended_ms.is_none() {
                return;
            }
            let (harness, began) = (entry.harness.clone(), entry.session.started_ms);
            let (stop, stopped) = watch::channel(entry.session.ended_ms);
            let (tell, told) = mpsc::unbounded_channel();
            let (outbox, poll, seen) = (self.outbox.reader(), self.poll, self.seen.clone());
            let (id, file) = (id.clone(), file.to_path_buf());
            let task = tokio::spawn(async move {
                let _done = done;
                let state = TailState::new(harness.clone(), began);
                transcript::tail(id, file, outbox, poll, stopped, told, state, seen).await;
                // Of hundreds of these none is likely to go on: one that does is read from its start.
                TailState::new(harness, began)
            });
            entry.tail = Some(Tail { tell, stop, task });
        }
        self.report(&id).await;
        let _ = over.await;
    }

    /// Has a session's records followed, from where they were left when they were before.
    fn ensure_tail(&self, entry: &mut Entry) {
        if entry.session.transcript_path.is_empty() && entry.harness.records().is_some() {
            if entry.session.cwd.is_empty() {
                return;
            }
            entry.session.transcript_path =
                records_path(&*entry.harness, self.config_of(&*entry.harness), &entry.session.cwd, &entry.session.id);
        }
        if entry.tail.as_ref().is_some_and(|t| t.stop.borrow().is_none()) || self.stopped.load(Ordering::Relaxed) {
            return;
        }
        // It was known from its transcript alone.
        if std::mem::take(&mut entry.session.from_records) && entry.session.launch() == Launch::Unspecified {
            entry.session.launch = Launch::Bare.into();
        }
        let (stop, stop_rx) = watch::channel(None);
        let (tell, told) = mpsc::unbounded_channel();
        let before = entry.tail.take();
        let fresh = TailState::new(entry.harness.clone(), entry.session.started_ms);
        let driven_from = entry.spawned.then(now_ms);
        let (id, file) = (entry.session.id.clone(), PathBuf::from(&entry.session.transcript_path));
        let (outbox, poll, seen) = (self.outbox.reader(), self.poll, self.seen.clone());
        let task = tokio::spawn(async move {
            // The last one may still be sending what it read.
            let mut state = match before {
                Some(tail) => tail.task.await.unwrap_or(fresh),
                None => fresh,
            };
            match driven_from {
                Some(from) => state.drive(from),
                None => state.at_a_terminal(),
            }
            transcript::tail(id, file, outbox, poll, stop_rx, told, state, seen).await
        });
        entry.tail = Some(Tail { tell, stop, task });
    }
}

impl Entry {
    /// A session that ended is there again, and not by the spawner, which says so first: the person went on
    /// with it at a terminal, whoever started it before.
    fn goes_on_at_a_terminal(&mut self) {
        if self.spawned && self.session.ended_ms.is_some() {
            self.spawned = false;
            self.session.launch = Launch::Bare.into();
        }
    }

    /// The session is over; whether it was not before.
    fn end(&mut self) -> bool {
        if self.session.ended_ms.is_some() {
            return false;
        }
        self.session.ended_ms = Some(now_ms());
        self.session.status = SessionStatus::Unspecified.into();
        self.session.at_dialog = false;
        self.session.agents.clear();
        self.in_registry = false;
        if let Some(tail) = &self.tail {
            // The tailer reads once more before it stops, so the last lines are not lost.
            let _ = tail.stop.send(self.session.ended_ms);
        }
        true
    }

    fn tell(&self, facts: Vec<Body>, read: Read) {
        if let Some(tail) = &self.tail {
            let _ = tail.tell.send(Told { facts, read });
        }
    }

    fn new(id: &str, harness: Arc<dyn Harness>) -> Self {
        let session = Session {
            id: id.to_string(),
            harness_session: id.to_string(),
            harness: harness.id().into(),
            launch: Launch::Bare.into(),
            started_ms: now_ms(),
            ..Default::default()
        };
        Self {
            session,
            harness,
            in_registry: false,
            socket: String::new(),
            config: PathBuf::new(),
            spawned: false,
            prompted: None,
            tail: None,
            task_outputs: HashMap::new(),
            placed: false,
        }
    }
}

/// Where a harness keeps the records of session `id`; empty for one that keeps none.
fn records_path(harness: &dyn Harness, config: &Path, cwd: &str, id: &str) -> String {
    harness.records().map(|r| r.path(config, cwd, id).to_string_lossy().into_owned()).unwrap_or_default()
}

fn status(said: Status) -> SessionStatus {
    match said {
        Status::Idle => SessionStatus::Idle,
        // At a dialog a turn is running all the same: taken for idle, a queued prompt would be typed into
        // the dialog, where its Enter allows the call ([[EXP-20261224-n6p7bs]]).
        Status::Busy | Status::Waiting => SessionStatus::Busy,
        Status::Unknown => SessionStatus::Unspecified,
    }
}

/// One record per session. Two processes can have one session open (`claude --resume` of a
/// session still running in another terminal), each with a record of its own; taken one
/// after the other they flipped the session's pid, start and status on every scan, and every
/// flip went to the clients. The newest process stands for the session, working if either is.
fn one_per_session(live: &[Record]) -> Vec<Record> {
    let mut out: Vec<Record> = Vec::new();
    for r in live {
        match out.iter_mut().find(|o| o.session_id == r.session_id) {
            None => out.push(r.clone()),
            Some(o) => {
                let working = ["busy", "waiting"].into_iter().find(|s| o.status == *s || r.status == *s);
                if (r.started_at, r.pid) > (o.started_at, o.pid) {
                    *o = r.clone();
                }
                if let Some(status) = working {
                    o.status = status.into();
                }
            }
        }
    }
    out
}

pub use saarthi_harness::claude::project_name;

/// Where Claude Code keeps the records of a session (EXP-20261016-rq1402).
pub fn transcript_path(claude_dir: &Path, cwd: &str, session_id: &str) -> PathBuf {
    Claude.path(claude_dir, cwd, session_id)
}

#[cfg(test)]
mod tests {
    use super::*;
    use saarthi_harness::fact::{Body as Said, Mark, Reason};
    use saarthi_proto::event::v2::{self, fact::Body as Fact};
    use saarthi_proto::node::v2::node_message::Body;
    use tokio::sync::mpsc;

    fn drain_sessions(rx: &mut mpsc::Receiver<saarthi_proto::node::v2::NodeMessage>) -> Vec<Session> {
        let mut out = Vec::new();
        while let Ok(msg) = rx.try_recv() {
            if let Some(Body::Session(s)) = msg.body {
                out.push(s);
            }
        }
        out
    }

    #[tokio::test]
    async fn a_folder_that_does_not_answer_holds_up_no_report() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir(dir.path().join(".git")).unwrap();
        let (outbox, mut rx) = Outbox::new(100);
        let sessions = Sessions::new(dir.path().to_path_buf(), outbox, Duration::from_secs(60), Vec::new());
        let nothing = crate::repository::testing::nothing_answers().await;
        let started =
            |id: &str| serde_json::json!({"hook_event_name": "SessionStart", "session_id": id, "cwd": dir.path()});
        let both = async {
            sessions.apply_hook(&started("a")).await;
            sessions.apply_hook(&started("b")).await;
        };
        // Long, for a machine that has other things to do: without the mend they would never come back.
        let long = Duration::from_secs(120);
        tokio::time::timeout(long, both).await.expect("neither waits for the folder");
        let ids: HashSet<String> = drain_sessions(&mut rx).into_iter().map(|s| s.id).collect();
        assert_eq!(ids.len(), 2);
        // Once it answers, the hub is told of it.
        drop(nothing);
        let mut tops = 0;
        while tops < 2 {
            let said = tokio::time::timeout(long, rx.recv()).await.expect("told").unwrap();
            tops += usize::from(format!("{said:?}").contains("checkout: Some"));
        }
    }

    #[tokio::test]
    async fn a_session_open_in_two_processes_does_not_flip_between_them() {
        let dir = tempfile::tempdir().unwrap();
        let (outbox, mut rx) = Outbox::new(100);
        let sessions = Sessions::new(dir.path().to_path_buf(), outbox, Duration::from_secs(60), Vec::new());
        let record = |pid: u32, started_at: i64, status: &str| Record {
            pid,
            session_id: "s".into(),
            cwd: "/w".into(),
            started_at,
            status: status.into(),
            messaging_socket_path: String::new(),
            claude_dir: None,
            profile: String::new(),
        };
        let (old, new) = (record(93263, 100, "idle"), record(50259, 200, "idle"));
        sessions.apply_registry(&[old.clone(), new.clone()]).await;
        let first = drain_sessions(&mut rx);
        assert_eq!(
            (first.last().unwrap().pid, first.last().unwrap().started_ms),
            (50259, 200),
            "the newest stands for it"
        );
        // The same two in the other order, scan after scan: nothing changes, nothing is sent.
        for _ in 0..3 {
            sessions.apply_registry(&[new.clone(), old.clone()]).await;
            sessions.apply_registry(&[old.clone(), new.clone()]).await;
        }
        assert!(drain_sessions(&mut rx).is_empty());
        // Either one working makes the session busy.
        sessions.apply_registry(&[record(93263, 100, "busy"), new.clone()]).await;
        assert_eq!(drain_sessions(&mut rx).last().unwrap().status(), SessionStatus::Busy);
        // So does a dialog that waits, in which a prompt from the queue has no place.
        sessions.apply_registry(&[old, new.clone()]).await;
        sessions.apply_registry(&[Record { status: "waiting".into(), ..new }]).await;
        assert_eq!((sessions.busy("s").await, sessions.idle("s").await), (true, Some(false)));
    }

    #[tokio::test]
    async fn a_terminal_sessions_suggestion_comes_from_its_typeless_subagent_and_goes_at_the_next_prompt() {
        let dir = tempfile::tempdir().unwrap();
        let (outbox, mut rx) = Outbox::new(100);
        let sessions = Sessions::new(dir.path().to_path_buf(), outbox, Duration::from_secs(60), Vec::new());
        let agent = dir.path().join("agent.jsonl");
        std::fs::write(&agent, "{\"message\": \"... Reply with ONLY the suggestion, no quotes or explanation.\"}\n")
            .unwrap();
        let other = dir.path().join("other.jsonl");
        std::fs::write(&other, "{\"message\": \"Summarise the session\"}\n").unwrap();
        let stop = |path: &std::path::Path, kind: &str, text: &str| {
            serde_json::json!({"hook_event_name": "SubagentStop", "session_id": "s", "cwd": "/w", "agent_type": kind,
                "agent_transcript_path": path.to_string_lossy(), "last_assistant_message": text})
        };
        sessions.apply_hook(&stop(&other, "", "a summary")).await;
        sessions.apply_hook(&stop(&agent, "general-purpose", "a real agent's answer")).await;
        assert!(drain_sessions(&mut rx).iter().all(|s| s.prompt_suggestion.is_empty()), "not a suggestion's");
        sessions.apply_hook(&stop(&agent, "", "commit this")).await;
        assert_eq!(drain_sessions(&mut rx).last().unwrap().prompt_suggestion, "commit this");
        sessions
            .apply_hook(&serde_json::json!({"hook_event_name": "UserPromptSubmit", "session_id": "s", "cwd": "/w"}))
            .await;
        assert_eq!(drain_sessions(&mut rx).last().unwrap().prompt_suggestion, "", "gone at the next prompt");
    }

    /// Agents at work are work, whether its harness calls the session busy or idle, until they have been silent
    /// for longer than one that works is.
    #[tokio::test]
    async fn agents_at_work_keep_a_session_busy_until_they_are_heard_of_no_more() {
        let dir = tempfile::tempdir().unwrap();
        let (outbox, _rx) = Outbox::new(1000);
        let sessions = Sessions::new(dir.path().to_path_buf(), outbox, Duration::from_millis(10), Vec::new());
        let transcript = dir.path().join("s.jsonl");
        std::fs::write(&transcript, "").unwrap();
        let hook = |event: &str, agents: &[&str]| {
            let list: Vec<_> = agents
                .iter()
                .map(|id| serde_json::json!({"id": id, "type": "subagent", "status": "running"}))
                .collect();
            serde_json::json!({"hook_event_name": event, "session_id": "s", "cwd": "/w",
                "transcript_path": transcript.to_string_lossy(), "background_tasks": list})
        };
        let written = |ago_ms: i64| {
            let at = std::time::SystemTime::now() - Duration::from_millis(ago_ms as u64);
            std::fs::File::options().append(true).open(&transcript).unwrap().set_modified(at).unwrap();
        };
        let busy = async || sessions.busy_ones().await.len();
        sessions.apply_hook(&hook("Stop", &["a1"])).await;
        for status in [SessionStatus::Idle, SessionStatus::Busy] {
            sessions.set_status("s", status).await;
            for (ago_ms, holds) in [(0, 1), (SILENT_IN_CALL_MS - 60_000, 1), (SILENT_IN_CALL_MS + 60_000, 0)] {
                written(ago_ms);
                assert_eq!(busy().await, holds, "{status:?}, {ago_ms} ms ago");
            }
        }
        // The next turn is work by itself, however long it says nothing.
        written(SILENT_IN_CALL_MS + 60_000);
        sessions.set_status("s", SessionStatus::Busy).await;
        sessions.apply_hook(&hook("UserPromptSubmit", &[])).await;
        assert_eq!(busy().await, 1);
        sessions.set_status("s", SessionStatus::Idle).await;
        assert_eq!(busy().await, 0);
        // What ended a turn or the session without a list of them leaves none.
        written(0);
        for over in ["StopFailure", "SessionEnd"] {
            sessions.apply_hook(&hook("Stop", &["a1"])).await;
            sessions.apply_hook(&hook(over, &[])).await;
            sessions.apply_hook(&hook("SessionStart", &[])).await;
            sessions.set_status("s", SessionStatus::Idle).await;
            assert_eq!(busy().await, 0, "{over}");
        }
    }

    #[tokio::test]
    async fn a_terminal_sessions_background_shell_shows_mid_turn_from_its_transcript() {
        let dir = tempfile::tempdir().unwrap();
        let (outbox, mut rx) = Outbox::new(1000);
        let sessions =
            std::sync::Arc::new(Sessions::new(dir.path().to_path_buf(), outbox, Duration::from_millis(10), Vec::new()));
        tokio::spawn(sessions.clone().follow_seen());
        let transcript = dir.path().join("s.jsonl");
        std::fs::write(&transcript, "").unwrap();
        let hook = |event: &str| {
            serde_json::json!({"hook_event_name": event, "session_id": "s", "cwd": "/w",
            "transcript_path": transcript.to_string_lossy()})
        };
        sessions.apply_hook(&hook("UserPromptSubmit")).await;
        // the turn goes on: a shell started, no Stop yet
        let now = jiff::Timestamp::now().to_string();
        let lines = [
            serde_json::json!({"type": "assistant", "message": {"content": [{"type": "tool_use", "id": "toolu_1", "name": "Bash",
                "input": {"command": "sleep 600", "description": "wait", "run_in_background": true}}]}}),
            serde_json::json!({"type": "user", "timestamp": now, "message": {"content": [{"type": "tool_result", "tool_use_id": "toolu_1"}]},
                "toolUseResult": {"backgroundTaskId": "b1", "backgroundOutputPath": "/tmp/b1.output"}}),
        ];
        std::fs::write(&transcript, lines.iter().map(|l| format!("{l}\n")).collect::<String>()).unwrap();
        let mut running = Vec::new();
        for _ in 0..200 {
            running = drain_sessions(&mut rx).last().map(|s| s.background_tasks.clone()).unwrap_or(running);
            if !running.is_empty() {
                break;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        assert_eq!(running.first().map(|t| (t.command.as_str(), t.status.as_str())), Some(("sleep 600", "running")));
        assert_eq!(sessions.task_output_file("s", "b1").await, Some(PathBuf::from("/tmp/b1.output")));
    }

    /// A session in a sandbox writes its own transcript, and could name any file of the user's as what a shell of its wrote.
    #[tokio::test]
    async fn a_sandboxed_sessions_output_is_read_in_its_own_directory_alone() {
        let dir = tempfile::tempdir().unwrap();
        let own = dir.path().join("box/s/0a1b2c3d4e5f4789");
        let file = own.join("claude/projects/-w/0a1b2c3d-4e5f-4789-8abc-def012345678.jsonl");
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        let named = |id: &str, path: &Path| {
            serde_json::json!({"type": "user", "timestamp": "2026-12-26T00:00:00Z", "message": {"content": [{"type": "tool_result", "tool_use_id": id}]},
                "toolUseResult": {"backgroundTaskId": id, "backgroundOutputPath": path}})
        };
        let lines = [named("b1", &own.join("tmp/b1.output")), named("b2", &dir.path().join("key"))];
        std::fs::write(&file, lines.map(|l| format!("{l}\n")).concat()).unwrap();
        let (outbox, _rx) = Outbox::new(64);
        let sessions = Sessions::new(dir.path().join("host"), outbox, Duration::from_millis(10), Vec::new());
        sessions
            .apply_hook(&serde_json::json!({"hook_event_name": "SessionStart", "session_id": "s", "cwd": "/w", "transcript_path": file}))
            .await;
        assert_eq!(sessions.task_output_file("s", "b1").await, Some(own.join("tmp/b1.output")));
        assert_eq!(sessions.task_output_file("s", "b2").await, None);
    }

    #[test]
    fn transcript_path_encodes_the_cwd() {
        let p = transcript_path(Path::new("/h/.claude"), "/Users/ank/work.dir", "abc");
        assert_eq!(p, Path::new("/h/.claude/projects/-Users-ank-work-dir/abc.jsonl"));
    }

    /// The link reads the sessions as it connects, before it takes anything from the outbox.
    #[tokio::test]
    async fn the_sessions_can_be_read_while_the_outbox_is_full() {
        let dir = tempfile::tempdir().unwrap();
        let (outbox, mut rx) = Outbox::new(1);
        let poll = Duration::from_millis(10);
        let sessions = Arc::new(Sessions::new(dir.path().to_path_buf(), outbox, poll, Vec::new()));
        let hook = |name: &str| {
            serde_json::json!({"hook_event_name": name, "session_id": "s", "cwd": "/w",
            "transcript_path": dir.path().join("s.jsonl"), "permission_mode": name})
        };
        sessions.apply_hook(&hook("SessionStart")).await;
        // Ended, reopened and changed with nobody taking what is said of it.
        for name in ["SessionEnd", "UserPromptSubmit", "Stop"] {
            let (sessions, hook) = (sessions.clone(), hook(name));
            tokio::spawn(async move { sessions.apply_hook(&hook).await });
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        let read = tokio::time::timeout(Duration::from_secs(5), sessions.snapshot()).await;
        assert_eq!(read.expect("the sessions were held by a full outbox")[0].permission_mode, "Stop");
        // The last that is said is how it stands.
        let mut last = None;
        while let Ok(Some(m)) = tokio::time::timeout(Duration::from_millis(200), rx.recv()).await {
            if let Some(Body::Session(s)) = m.body {
                last = Some(s);
            }
        }
        assert_eq!(last.unwrap().permission_mode, "Stop");
    }

    #[tokio::test]
    async fn sessions_in_an_ignored_directory_are_not_tracked() {
        let dir = tempfile::tempdir().unwrap();
        let (outbox, _rx) = Outbox::new(10);
        let ignore = vec![glob::Pattern::new("*/target/live-work-*").unwrap()];
        let sessions = Sessions::new(dir.path().to_path_buf(), outbox, Duration::from_millis(10), ignore);
        assert!(sessions.ignored("/w/saarthi/target/live-work-7"));
        assert!(!sessions.ignored("/w/saarthi"));
        let hook = serde_json::json!({"hook_event_name": "UserPromptSubmit", "session_id": "t1",
            "cwd": "/w/saarthi/target/live-work-7"});
        sessions.apply_hook(&hook).await;
        let record = Record {
            pid: std::process::id(),
            session_id: "t2".into(),
            cwd: "/w/saarthi/target/live-work-8".into(),
            started_at: 1,
            status: "idle".into(),
            messaging_socket_path: String::new(),
            claude_dir: None,
            profile: String::new(),
        };
        sessions.apply_registry(&[record]).await;
        assert!(sessions.snapshot().await.is_empty());
    }

    #[tokio::test]
    async fn hooks_and_registry_merge_into_one_session() {
        let dir = tempfile::tempdir().unwrap();
        let (outbox, mut rx) = Outbox::new(64);
        let sessions = Sessions::new(dir.path().to_path_buf(), outbox, Duration::from_millis(10), Vec::new());

        let start = serde_json::json!({"hook_event_name": "SessionStart", "session_id": "s1",
            "cwd": "/w", "transcript_path": dir.path().join("s1.jsonl"),
            "permission_mode": "bypassPermissions"});
        sessions.apply_hook(&start).await;
        assert!(sessions.prompt_target("s1").await.is_err(), "no socket known yet");
        let of_before = sessions.prompt_target("s0").await.unwrap_err();
        let r = of_before.on(Default::default());
        let ended = saarthi_proto::control::v2::WrongState { is: State::Ended.into() };
        assert_eq!(r.failure.unwrap().why, Some(saarthi_proto::control::v2::failure::Why::State(ended)), "{}", r.error);
        let record = Record {
            pid: 42,
            session_id: "s1".into(),
            cwd: "/w".into(),
            started_at: 7,
            status: "busy".into(),
            messaging_socket_path: "/tmp/cc-socks/42.sock".into(),
            claude_dir: None,
            profile: String::new(),
        };
        sessions.apply_registry(std::slice::from_ref(&record)).await;
        assert_eq!(
            sessions.prompt_target("s1").await.unwrap(),
            PromptTarget {
                pid: 42,
                socket: "/tmp/cc-socks/42.sock".into(),
                permission_mode: "bypassPermissions".into()
            }
        );
        // Unchanged scans say nothing.
        sessions.apply_registry(&[record]).await;
        // The process left the registry: the session ended.
        sessions.apply_registry(&[]).await;
        assert_eq!(&*sessions.prompt_target("s1").await.unwrap_err(), "the session has ended");

        let seen = drain_sessions(&mut rx);
        assert_eq!(seen.len(), 3);
        assert_eq!(seen[0].cwd, "/w");
        assert_eq!((seen[1].pid, seen[1].status()), (42, SessionStatus::Busy));
        assert!(seen[2].ended_ms.is_some());
    }

    /// A session that ended and was gone on with at once has two readers, the first not done yet. When
    /// everything is to be sent again, neither sends a line more or says that the hub has something.
    #[tokio::test]
    async fn no_reader_of_before_sends_a_line_once_all_are_sent_again() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("s.jsonl");
        let lines: String = (0..20).map(|i| format!("{{\"type\":\"user\",\"uuid\":\"u{i}\"}}\n")).collect();
        std::fs::write(&path, lines).unwrap();
        let (outbox, mut rx) = Outbox::new(1024);
        outbox.lines_at_most(5, usize::MAX);
        let sessions = Sessions::new(dir.path().into(), outbox.clone(), Duration::from_millis(5), Vec::new());
        for hook in ["SessionStart", "SessionEnd", "UserPromptSubmit"] {
            let hook =
                serde_json::json!({"hook_event_name": hook, "session_id": "s", "cwd": "/w", "transcript_path": path});
            sessions.apply_hook(&hook).await;
            tokio::time::sleep(Duration::from_millis(30)).await;
        }
        // How many lines come: as many as there have to be, however long they take, and what comes soon after them.
        let mut lines = async |outbox: &Outbox, wanted: usize| {
            let (mut sent, mut last) = (0, 0);
            loop {
                let within = Duration::from_millis(if sent < wanted { 20_000 } else { 60 });
                let Ok(msg) = tokio::time::timeout(within, rx.recv()).await else { break };
                if let Some(Body::Event(a)) = msg.unwrap().body {
                    (sent, last) = (sent + usize::from(a.record.is_some()), a.seq);
                }
            }
            outbox.acked(last);
            sent
        };
        assert_eq!(lines(&outbox, 5).await, 5);
        sessions.stop_reading().await;
        outbox.forget_all(0).await;
        // What was under way when they were told to stop.
        lines(&outbox, 0).await;
        assert_eq!((lines(&outbox, 0).await, outbox.acked_to(&path)), (0, 0));
        sessions.read_on().await;
        assert_eq!(lines(&outbox, 5).await, 5);
    }

    #[tokio::test]
    async fn a_session_in_a_profiles_registry_is_listed_under_that_profile() {
        let dir = tempfile::tempdir().unwrap();
        let (outbox, _rx) = Outbox::new(64);
        let sessions = Sessions::new(dir.path().to_path_buf(), outbox, Duration::from_millis(10), Vec::new());
        let boxed = dir.path().join("box/claude");
        let record = Record {
            pid: std::process::id(),
            session_id: "s2".into(),
            cwd: "/w".into(),
            started_at: 1,
            status: "idle".into(),
            messaging_socket_path: String::new(),
            claude_dir: Some(boxed.clone()),
            profile: "box".into(),
        };
        sessions.apply_registry(&[record]).await;
        let s = sessions.snapshot().await.pop().unwrap();
        assert_eq!(s.profile, "box");
        assert_eq!(Path::new(&s.transcript_path), transcript_path(&boxed, "/w", "s2"));
    }

    /// Started or killed from here, then gone on with at a terminal by the person: a session like any other
    /// there, whose lines end its turns.
    #[tokio::test]
    async fn a_session_gone_on_with_at_a_terminal_is_driven_and_killed_no_more() {
        use std::io::Write;
        for registry in [false, true] {
            let dir = tempfile::tempdir().unwrap();
            let (outbox, mut rx) = Outbox::new(256);
            let sessions = Sessions::new(dir.path().to_path_buf(), outbox, Duration::from_millis(10), Vec::new());
            let harness = sessions.harness().clone();
            sessions.add_spawned(harness, "s", 41, "/w", dir.path(), "", "", "", true).await;
            let killed = Said::Mark(Mark::Soon { reason: Reason::Killed, reply: None });
            sessions.tell("s", vec![killed], Read::Later).await;
            sessions.finish("s").await;
            // Its last word.
            let over = |f: &v2::Fact| matches!(&f.body, Some(Fact::State(s)) if s.ended_ms.is_some());
            while !matches!(rx.recv().await.unwrap().body, Some(Body::Event(a)) if a.event.as_ref().unwrap().facts.iter().any(over))
            {
            }
            if registry {
                let record = Record {
                    pid: 42,
                    session_id: "s".into(),
                    cwd: "/w".into(),
                    started_at: 7,
                    status: "busy".into(),
                    messaging_socket_path: String::new(),
                    claude_dir: None,
                    profile: String::new(),
                };
                sessions.apply_registry(&[record]).await;
            }
            let hook = |name: &str| serde_json::json!({"hook_event_name": name, "session_id": "s", "cwd": "/w", "prompt_id": "p"});
            sessions.apply_hook(&hook("UserPromptSubmit")).await;
            assert!(!sessions.is_spawned("s").await);
            let s = sessions.snapshot().await.remove(0);
            assert_eq!((s.launch(), s.caps.unwrap().interrupt), (Launch::Bare, false));
            let file = PathBuf::from(&s.transcript_path);
            std::fs::create_dir_all(file.parent().unwrap()).unwrap();
            let mut file = std::fs::File::create(file).unwrap();
            let wrote = now_ms();
            let at = |ms: i64| jiff::Timestamp::from_millisecond(wrote + ms).unwrap().to_string();
            for (n, line) in [
                serde_json::json!({"type": "user", "promptId": "p", "message": {"content": "go"}}),
                serde_json::json!({"type": "assistant", "message": {"id": "m", "stop_reason": "end_turn",
                    "content": [{"type": "text", "text": "did it"}]}}),
                serde_json::json!({"type": "system", "subtype": "turn_duration", "durationMs": 9}),
            ]
            .into_iter()
            .enumerate()
            {
                let mut line = line;
                (line["uuid"], line["timestamp"]) = (format!("u{n}").into(), at(n as i64 * 1_000).into());
                writeln!(file, "{line}").unwrap();
            }
            let ended = async {
                loop {
                    if let Some(Body::Event(a)) = rx.recv().await.unwrap().body {
                        let event = a.event.unwrap();
                        for f in event.facts {
                            if let Some(Fact::Turn(v2::Turn { ended: Some(e), .. })) = f.body {
                                return (e.reason(), e.reply, e.duration_ms, event.time_ms - wrote);
                            }
                        }
                    }
                }
            };
            let ended = tokio::time::timeout(Duration::from_secs(5), ended).await.expect("its lines end it");
            assert_eq!(ended, (v2::Reason::Done, "did it".into(), Some(9), 2_000), "by the registry: {registry}");
        }
    }

    #[tokio::test]
    async fn a_hook_after_session_end_reopens_the_session() {
        let dir = tempfile::tempdir().unwrap();
        let (outbox, mut rx) = Outbox::new(64);
        let sessions = Sessions::new(dir.path().to_path_buf(), outbox, Duration::from_millis(10), Vec::new());
        let hook = |name: &str| serde_json::json!({"hook_event_name": name, "session_id": "s1", "cwd": "/w"});

        sessions.apply_hook(&hook("SessionStart")).await;
        sessions.apply_hook(&hook("SessionEnd")).await;
        sessions.apply_hook(&hook("UserPromptSubmit")).await;

        let seen = drain_sessions(&mut rx);
        assert_eq!(seen.len(), 3);
        assert!(seen[1].ended_ms.is_some());
        assert!(seen[2].ended_ms.is_none());
    }
}
