//! Headless sessions the node starts itself (ADR-0034), in a directory under one of the node's
//! spawn roots, through the user's login shell so each gets a terminal's PATH. The node owns the
//! process's stdin and stdout, and what goes over them is the harness's to say
//! ([`saarthi_harness::Driver`]): a prompt, an interrupt, a request and its reply. Kill interrupts,
//! closes stdin and kills the process if it lingers. Busy and idle come from the stream, since the
//! registry keeps such a session `busy` (EXP-20261106-37f79k); everything else about the session
//! (its transcript, hooks, registry entry) is tracked as for any other. The node's hooks go to the
//! process with its settings too, so its permission requests reach the node even when the user's
//! settings file lacks them: without a hook every tool that needs approval is refused
//! (EXP-20261106-qt94y4).
//!
//! A spawn may name a launch profile (ADR-0038): a sandboxed one runs under seatbelt with its own
//! config directory and the profile's token, its hooks coming back over the node's unix socket as
//! command hooks, since loopback TCP is closed inside.

mod copies;
mod given;
mod models;
mod probe;
mod roots;

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use saarthi_harness::claude::held;
use saarthi_harness::fact::{Body, Mark, Reason};
use saarthi_harness::{
    Answer, Boxed, COMPLETIONS, Command, Control, Driver, Gate, Harness, Launch as How, MESSAGES, Served as At,
    ServedModel, Signal, Takes,
};
use saarthi_proto::control::v2::{self, State};
use saarthi_proto::event::v1::{LaunchProfile, SessionStatus};
use saarthi_proto::event::v2::{self as said, Fact, Item, Role, fact};
use saarthi_proto::node::v2::{self as node, Account};
use serde_json::Value;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::sync::{Mutex, mpsc, oneshot};

pub use copies::{Carried, ForFork, Resumed};

use crate::claude_api::{Proxy, Upstream, Whose};
use crate::containment::{
    Child, Containment, Host, Kept, May, Network, Own, Prepared, Profile, Profiles, Rule, Start, rules,
};
use crate::egress::{Egress, Whose as For};
use crate::hooks::{Hooks, Served};
use crate::hub_client::HubClient;
use crate::own_socket::{self, OfSession};
use crate::pending::Pending;
use crate::refusal::Refusal;
use crate::sessions::Sessions;
use crate::transcript::Read;
use crate::trust::{Stands, Trust};
use crate::unanswered::{self, Watch};

pub use given::Given;
use given::Private;

/// How long a killed session has to exit after its input closes before it is killed.
const KILL_GRACE: Duration = Duration::from_secs(5);

pub struct Spawner {
    /// The claude binary, resolved by the login shell when it is a bare name.
    claude: String,
    /// The shell that starts it: the user's `$SHELL`, run as a login shell.
    shell: PathBuf,
    /// Canonical directories a session may be spawned under.
    roots: Vec<PathBuf>,
    /// The node's hooks block, passed to every session it starts as `--settings`.
    hooks: Option<String>,
    contained: Contained,
    sessions: Arc<Sessions>,
    /// Running spawned sessions by id.
    procs: Mutex<HashMap<String, Running>>,
    /// Those whose process is still there, which is longer than they are said to run: a session's last hook ends it, and a
    /// kill takes it from `procs`.
    there: std::sync::Mutex<HashSet<String>>,
    /// Held while a sandboxed session is made ready and until it is among those, and by who deletes what one left.
    homes: tokio::sync::RwLock<()>,
    /// The token name each running session under one of the hub's tokens sends its API
    /// requests under, by id, which a switch changes (ADR-0086).
    accounts: Mutex<HashMap<String, crate::claude_api::AccountName>>,
    asked_models: models::Asked,
    /// The hub, when the node links to one: through it a session under one of its tokens reaches the
    /// Claude API (ADR-0051), and from it a transcript comes that this node lacks.
    hub: Option<Arc<HubClient>>,
    /// The question tool its sessions are given (ADR-0061).
    questions: Arc<crate::questions::Questions>,
    /// The folders whose own settings its sessions follow (ADR-0114).
    trust: Arc<Trust>,
    /// Requests waiting for their reply, by session and the name the driver gave ([`Self::ask`]).
    answers: Mutex<HashMap<(String, String), oneshot::Sender<Replied>>>,
    /// What takes the hooks of its sandboxed sessions, each on a socket of its own.
    hooked: std::sync::OnceLock<Hooks>,
    /// Where a tool call a stream asks about is held, and for how long.
    gates: std::sync::OnceLock<(Arc<Pending>, Duration)>,
    /// Whether its sessions suggest the next prompt after each turn (EXP-20261209-krtvaq).
    suggest: std::sync::atomic::AtomicBool,
}

/// What a request to a session came to, or why it was refused.
type Replied = Result<Answer, String>;

struct Running {
    ends: Process,
    /// Starts the grace period of a kill, whatever the writer is at: one whose line the process does
    /// not read never comes to the end of the input.
    kill: oneshot::Sender<()>,
}

/// A session's ways to its node but for the API's, for as long as it is there: its own to the hub, and of a sandboxed one what
/// takes its hooks, and what carries it to its list of hosts.
#[derive(Default)]
struct Ways {
    _control: Option<OfSession>,
    _hooks: Option<Served>,
    _egress: Option<Arc<Egress>>,
}

/// A session's two ends.
#[derive(Clone)]
struct Process {
    /// The line writer for its stdin. Dropping every one closes the input, which ends the session.
    input: mpsc::Sender<String>,
    /// What the harness makes of either end: both, as a request and its reply are one's to match.
    driver: Arc<std::sync::Mutex<Box<dyn Driver>>>,
}

/// Where sessions run besides the spawn roots: what sandboxed ones need besides their
/// profile, and an embedded node's own config directory (ADR-0080).
#[derive(Default)]
pub struct Contained {
    pub profiles: Profiles,
    /// The node's hooks block for a sandboxed session: command hooks posting to the unix
    /// socket.
    pub hooks: Option<Value>,
    /// The user's own Claude config directory, which the profiles' Claude files come from.
    pub user_claude: PathBuf,
    /// What no sandbox may have ([`crate::containment::kept`]).
    pub kept: Kept,
    /// The Claude config directory sessions on the host run in, an embedded node's own
    /// (ADR-0080); `None` leaves them the user's. It has no login, so every session in it
    /// runs under one of the hub's tokens.
    pub own_claude: Option<PathBuf>,
    /// Where the Claude API proxies of sessions on the host listen; `None` for the per-user
    /// [`crate::claude_api::host_socket_dir`].
    pub api_dir: Option<PathBuf>,
    /// Where what sessions are lent is written, this node's alone.
    pub lent: PathBuf,
    /// Where it is written what the sandboxed ones reached.
    pub state_dir: PathBuf,
    /// `saarthi-node`, by whose `reach` ssh in a sandbox goes through its proxy.
    pub reach: Option<PathBuf>,
    /// After how long it is said that a session's model does not answer.
    pub quiet: unanswered::Limits,
}

/// Looks through a folder where that holds up nobody: it takes a part of a second in a big one, and of one that was made to take long
/// all the time that it is given ([`crate::found::Budget`]).
async fn looking<T: Send + 'static>(look: impl FnOnce() -> T + Send + 'static) -> T {
    tokio::task::spawn_blocking(look).await.expect("a look does not panic")
}

/// The next that is said there; never, where nobody can say more.
async fn changes(waiting: &mut Option<tokio::sync::watch::Receiver<usize>>) -> usize {
    if let Some(n) = waiting
        && n.changed().await.is_ok()
    {
        return *n.borrow_and_update();
    }
    std::future::pending().await
}

/// The models of an account at a server of somebody's own, as a harness has them.
fn served(a: &Account) -> Vec<ServedModel> {
    let model = |m: &node::ServedModel| ServedModel {
        id: m.id.clone(),
        context: m.context,
        output: m.output,
        images: m.images,
        efforts: m.efforts.clone().into_iter().collect(),
    };
    a.models.iter().map(model).collect()
}

impl Spawner {
    /// A root that does not exist is created; one that cannot be is left out with an error in
    /// the log, so a bad root costs that root and never the node (ADR-0044).
    /// `hooks` is the settings block that points Claude Code's hooks at this node.
    pub fn new(
        claude: String,
        shell: PathBuf,
        roots: &[PathBuf],
        hooks: Option<Value>,
        contained: Contained,
        sessions: Arc<Sessions>,
        hub: Option<Arc<HubClient>>,
    ) -> Arc<Self> {
        let roots = roots.iter().filter_map(|r| roots::resolve_root(r)).collect();
        let kept = Some(&contained.state_dir).filter(|d| !d.as_os_str().is_empty());
        let trust = Arc::new(Trust::kept_in(kept.map(|d| d.join("trusted.json"))));
        Arc::new(Self {
            claude,
            shell,
            roots,
            hooks: hooks.map(|h| h.to_string()),
            contained,
            sessions,
            procs: Mutex::new(HashMap::new()),
            there: Default::default(),
            homes: Default::default(),
            accounts: Mutex::new(HashMap::new()),
            asked_models: Default::default(),
            answers: Mutex::new(HashMap::new()),
            suggest: std::sync::atomic::AtomicBool::new(true),
            hub,
            hooked: std::sync::OnceLock::new(),
            gates: std::sync::OnceLock::new(),
            questions: Default::default(),
            trust,
        })
    }

    /// The directory in which the person keeps their own of a harness, whatever its sessions here run in.
    fn own_config<'a>(&'a self, harness: &dyn Harness) -> &'a Path {
        match harness.id() == self.sessions.harness().id() {
            true => &self.contained.user_claude,
            false => self.sessions.config_of(harness),
        }
    }

    /// What `cwd` would have a session run, and whether that is trusted; with `seen`, once that is trusted by `by`, or with an
    /// empty one is not any more.
    pub async fn folder(&self, harness: &str, cwd: &str, seen: Option<&str>, by: &str) -> Result<v2::Folder, Refusal> {
        let harness = self.sessions.harness_called(harness).map_err(Refusal::invalid)?;
        let dir = self.allowed(cwd, false, None).map_err(|e| Refusal::invalid(e.message))?;
        let config = self.own_config(&*harness).to_path_buf();
        let (trust, at) = (self.trust.clone(), dir.clone());
        let given = seen.map(|seen| (seen.to_string(), by.to_string()));
        let stands = looking(move || match given {
            Some((seen, by)) => trust.give(&*harness, &at, &config, &seen, &by).map(Some),
            None => Ok(trust.of(&*harness, &at, &config)),
        })
        .await?;
        if seen.is_some() {
            tracing::info!(folder = %dir.display(), by, trusted = seen != Some(""), "which folders are trusted has changed");
        }
        Ok(stands.map(|s| s.shown()).unwrap_or_default())
    }

    /// The question tool its sessions are given (ADR-0061); it works once it has a URL.
    pub fn questions(&self) -> Arc<crate::questions::Questions> {
        self.questions.clone()
    }

    /// Holds in `pending`, for at most `hold`, what a harness asks about in its stream.
    pub fn hold_gates(&self, pending: Arc<Pending>, hold: Duration) {
        let _ = self.gates.set((pending, hold));
    }

    /// Has `hooks` take what its sandboxed sessions post.
    pub fn take_hooks(&self, hooks: Hooks) {
        let _ = self.hooked.set(hooks);
    }

    /// Where the API requests of `of` under the hub's token `name` go.
    fn via_hub(&self, name: &str, of: Whose) -> Result<Upstream, String> {
        let api =
            self.hub.as_ref().ok_or_else(|| format!("this node has no hub to run under the {name} token through"))?;
        Ok(Upstream::Hub { api: api.clone(), name: name.to_string(), of })
    }

    pub fn profiles(&self) -> &Profiles {
        &self.contained.profiles
    }

    pub fn sessions(&self) -> &Arc<Sessions> {
        &self.sessions
    }

    pub fn kept(&self) -> &Kept {
        &self.contained.kept
    }

    /// The harnesses' directories of the sandboxed profiles' sessions, with their profiles' names, whose transcripts
    /// the node reads beside its own.
    pub fn boxed_dirs(&self) -> Vec<(String, PathBuf)> {
        let of = |p: &Profile| {
            let dirs: Vec<_> = self.sessions.ever().flat_map(|h| p.dirs_of(&**h)).collect();
            dirs.into_iter().map(|d| (p.name.clone(), d)).collect::<Vec<_>>()
        };
        self.contained.profiles.all().flat_map(of).collect()
    }

    /// The launch profiles, as the node registers them for the app to offer: those that a session can be started under.
    pub fn launch_profiles(&self) -> Vec<LaunchProfile> {
        self.contained
            .profiles
            .all()
            .filter(|p| self.contained.profiles.refused(&p.name).is_none())
            .map(|p| LaunchProfile {
                name: p.name.clone(),
                description: p.description.clone(),
                sandboxed: p.sandboxed().is_some(),
                network: p.sandboxed().map(|_| p.network.name().to_string()).unwrap_or_default(),
                nix: p.sandboxed().is_some() && p.nix(),
                audit: p.audit,
            })
            .collect()
    }

    /// Starts a session with `id` in `cwd`, creating the directory first when `create` asks,
    /// and sends it its first prompt if there is one; without, it waits idle for a prompt.
    /// An empty `harness` is the node's first, and an empty `mode` leaves the permission mode to the user's settings; an empty
    /// `profile` runs it on the host.
    #[allow(clippy::too_many_arguments)]
    pub async fn spawn(
        self: &Arc<Self>,
        harness: &str,
        id: &str,
        cwd: &str,
        prompt: &str,
        model: &str,
        create: bool,
        mode: &str,
        profile: &str,
        account: Option<&Account>,
        given: &Given,
    ) -> Result<(), Refusal> {
        if uuid::Uuid::parse_str(id).is_err() {
            return Err(Refusal::invalid("the session id is not a UUID"));
        }
        let harness = self.sessions.harness_wanted(harness).await?;
        let profile = self.contained.profiles.get(profile).map_err(Refusal::invalid)?.cloned();
        let dir = self.allowed(cwd, create, given.within.as_deref());
        let dir = dir.map_err(|e| if e.why.is_none() { Refusal::invalid(e.message) } else { e })?;
        self.start(harness, id, &dir, prompt, model, mode, false, profile.as_ref(), account, given).await
    }

    /// Starts the harness for session `id` in `dir`, as a new session or a resumed one, and sends
    /// the first prompt if there is one. Under one of the hub's tokens it holds a dummy, which wins
    /// over the machine's own login (EXP-20261111-q6sgt8), and its API requests go through the hub,
    /// which adds the token (ADR-0051).
    #[allow(clippy::too_many_arguments)]
    async fn start(
        self: &Arc<Self>,
        harness: Arc<dyn Harness>,
        id: &str,
        dir: &Path,
        prompt: &str,
        model: &str,
        mode: &str,
        resume: bool,
        profile: Option<&Profile>,
        account: Option<&Account>,
        given: &Given,
    ) -> Result<(), Refusal> {
        // The end of one before it would be taken for this one's, and its sockets are at the same paths.
        self.gone(id).await?;
        // Anything else is refused, so a client cannot pass other flags through it.
        if !mode.is_empty() && !harness.starts_in().contains(&mode) {
            return Err(Refusal::invalid(format!("{mode} is not a permission mode its harness starts in")));
        }
        let models = account.map(served).unwrap_or_default();
        let server = account.filter(|a| !a.provider.is_empty()).map(|a| At { name: &a.provider, models: &models });
        let takes = match server {
            Some(_) => harness.takes(COMPLETIONS, "api-key"),
            None => harness.takes(MESSAGES, "oauth-token"),
        };
        if let Some(a) = account.filter(|a| !a.name.is_empty() && !takes) {
            return Err(Refusal::unsupported(
                "account",
                format!(
                    "{} does not run under an account of this kind, so not under {}: pick another, or the machine's own \
                     login (`local`), and start it again",
                    harness.id(),
                    a.name
                ),
            ));
        }
        if let Some(server) = &server {
            server.model(model)?;
        }
        let hub = match account.filter(|t| !t.name.is_empty()) {
            Some(t) => Some(self.via_hub(&t.name, Whose::Session(self.sessions.clone(), id.into()))?),
            None => None,
        };
        if let Some(p) = profile {
            // One that was found by where its session's transcript is, too.
            self.contained.profiles.get(&p.name).map_err(Refusal::invalid)?;
        }
        let contained = profile.and_then(|p| Some((p, p.own(id)?)));
        if contained.is_none() && hub.is_none() && self.contained.own_claude.is_some() {
            return Err("this node runs its sessions only under the hub's accounts: name one, or set the node's default at the hub".into());
        }
        if harness.only_boxed() && contained.is_none() {
            return Err(Refusal::unsupported(
                "profile",
                format!(
                    "{} is run in a sandbox alone, as it asks by its own rules: start it under a sandboxed profile of this \
                     machine's, or write one for it",
                    harness.id()
                ),
            ));
        }
        given.check(&*harness, contained.is_some())?;
        let hooks = match contained {
            Some(_) => self.contained.hooks.as_ref().map(Value::to_string),
            None => self.hooks.clone(),
        };
        // A question tool in place of the one it lacks in this mode (ADR-0061); on the host only,
        // where the hook port is in reach.
        let bearer = match contained {
            None => self.questions.register(id).await,
            Some(_) => None,
        };
        let cwd = dir.to_string_lossy();
        let servers = given.servers();
        let config = match contained.as_ref() {
            Some((_, own)) => own.config(&*harness),
            None => self.sessions.config_of(&*harness).to_path_buf(),
        };
        // Whose word a session with nobody at a terminal goes by ([`crate::trust`]).
        let (trust, of, at) = (self.trust.clone(), harness.clone(), dir.to_path_buf());
        let own = self.own_config(&*harness).to_path_buf();
        let folder = looking(move || trust.at_a_start(&*of, &at, &own)).await;
        let alone = folder.as_ref().is_some_and(Stands::alone);
        // Whether our hooks are called is not for a project to say.
        let read = |file: PathBuf| std::fs::read_to_string(file).unwrap_or_default();
        let person = read(config.join("settings.json"));
        let hooks = hooks.map(|ours| {
            let of = [dir.to_path_buf(), crate::fork::memory_root(dir)];
            let of =
                of.iter().flat_map(|d| ["settings.json", "settings.local.json"].map(|f| d.join(".claude").join(f)));
            held::hooks_stay(&ours, &person, &of.map(read).collect::<Vec<_>>())
        });
        let beside = match contained.as_ref() {
            // In the same place as what else the node writes of it, where no session may ([`Own::begin`]).
            Some((_, own)) => own.dir.clone(),
            None => self.contained.lent.join(id),
        };
        let login = harness.login().map(|file| self.sessions.config_of(&*harness).join(file));
        let has_login = login.as_ref().is_some_and(|f| f.exists());
        let project = harness.project_file().map(|file| of_project(dir, file));
        let text = |p: &Path| p.to_string_lossy().into_owned();
        let records = harness.records().map(|r| text(&r.path(&config, &cwd, id))).unwrap_or_default();
        let launch = How {
            id,
            cwd: &cwd,
            resume,
            model,
            mode,
            settings: hooks.as_deref(),
            ask: bearer.as_deref().and_then(|b| self.questions.tool(b)),
            proxied: hub.is_some(),
            server,
            alone,
            suggest: self.suggests(),
            prompt: &given.bounds.system_prompt,
            allowed: &given.bounds.allowed_tools,
            disallowed: &given.bounds.disallowed_tools,
            servers: &servers,
            beside: &text(&beside),
            records: &records,
            word: &uuid::Uuid::new_v4().simple().to_string(),
            secret: &uuid::Uuid::new_v4().simple().to_string(),
            now: &jiff::Timestamp::now().to_string(),
            login: &login.map(read).unwrap_or_default(),
            project: &project.unwrap_or_default(),
            boxed: contained.as_ref().map(|(p, _)| Boxed {
                profile: &p.name,
                files: p.files(&*harness),
                reach: p.reach(),
            }),
        };
        if resume {
            self.tell_anew(&harness, &harness.added(&launch), &config, &cwd, id).await?;
        }
        let (mut invocation, mut driver) = (harness.invocation(&launch), harness.driver(&launch));
        let first = !prompt.trim().is_empty();
        let mut opening = driver.open();
        let shakes = !opening.is_empty();
        if first {
            opening.extend(driver.encode(Control::Prompt(prompt))?.lines);
        }
        let making = match contained {
            Some(_) => Some(self.homes.read().await),
            None => None,
        };
        let (mut at, proxy, ways) = match &contained {
            Some((p, own)) => self.boxed(&*harness, id, p, own, dir, hub).await?,
            None => self.on_the_host(&*harness, id, &invocation, profile, &given.extras.env, dir, hub)?,
        };
        let lent = |(path, text): &(PathBuf, String)| {
            Private::write(path, text).map_err(|e| format!("what the session is lent could not be written: {e}"))
        };
        if contained.is_none() && !invocation.files.is_empty() {
            let dir = &self.contained.lent;
            crate::sockets::private_dir(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
        }
        let private = invocation.files.iter().map(lent).collect::<Result<Vec<_>, _>>()?;
        if contained.is_some() {
            let its: Vec<_> =
                invocation.env.iter().filter(|(k, _)| !at.env.iter().any(|(n, _)| n == k)).cloned().collect();
            at.env.extend(its);
            at.rules.extend(invocation.files.iter().map(|(path, _)| Rule { path: path.clone(), may: May::Read }));
        }
        if let Some((path, text)) = &invocation.begins {
            begin(path, text, contained.as_ref().map(|(_, own)| own))?;
        }
        let way: &dyn Containment = match contained {
            // Inside, claude is found on the profile's PATH; no login shell runs there.
            Some((p, _)) => p.backend.sandbox(),
            None => &Host { shell: self.shell.clone() },
        };
        // Its own socket is the one that its commands go by, whatever a project puts in the variable's place.
        let own = at.env.iter().rfind(|(name, _)| name == own_socket::VARIABLE).cloned();
        if invocation.args.iter().any(|a| a == "--settings") {
            held::say(&mut invocation.args, own);
        }
        // A session that may write there may have put a link in its place since it was looked at.
        if contained.is_some() && dir.canonicalize().ok().as_deref() != Some(dir) {
            return Err(Refusal::invalid(format!("{} is not the directory any more that it was", dir.display())));
        }
        let child = way.spawn(&at, self.program(&*harness), &invocation.args).await?;
        let Child { pid, mut stdin, stdout, stderr, proc: mut child } = child;
        let mut out = BufReader::new(stdout).lines();
        let (name, words) = (harness.id(), LastWords::of(id, harness.id(), stderr));
        // What it said before it was a session, which is the first that is heard of it.
        let mut early = Vec::new();
        if shakes {
            let greeted = greet(&mut *driver, &mut stdin, &mut out, std::mem::take(&mut opening), &mut early);
            let late = || Err(format!("it did not say within {} s that it is ready", START_WAIT.as_secs()));
            if let Err(why) = tokio::time::timeout(START_WAIT, greeted).await.unwrap_or_else(|_| late()) {
                child.kill(pid);
                child.wait().await;
                let words = words.all().await;
                let told = harness.failed_to_start(words.trim(), &launch);
                return Err(format!("{name} did not start: {}", told.unwrap_or(why + &words)).into());
            }
        }
        let profile_name = profile.map(|p| p.name.as_str()).unwrap_or("");
        let token_name = account.map(|t| t.name.as_str()).unwrap_or("");
        tracing::info!(session = %id, pid, cwd = %dir.display(), profile = profile_name,
            account = token_name, "spawned a session");

        let (tx, mut lines) = mpsc::channel::<String>(64);
        for line in opening {
            tx.send(line).await.expect("just made");
        }
        // Weak, so the input still closes when every other sender is gone.
        let control = tx.downgrade();
        let process = Process { input: tx, driver: Arc::new(std::sync::Mutex::new(driver)) };
        let driver = process.driver.clone();
        let (kill, killed) = oneshot::channel::<()>();
        self.procs.lock().await.insert(id.to_string(), Running { ends: process, kill });
        self.there.lock().unwrap().insert(id.to_string());
        drop(making);
        let own = contained.map(|(_, own)| own);
        let mut waiting = proxy.as_ref().map(|p| p.waiting());
        if let Some(account) = proxy.as_ref().and_then(|p| p.account()) {
            self.accounts.lock().await.insert(id.to_string(), account);
        }
        self.sessions
            .add_spawned(harness, id, pid, &dir.to_string_lossy(), &config, profile_name, token_name, mode, first)
            .await;

        if let Some(folder) = &folder {
            self.sessions.outbox().said(id, not_followed(folder, resume)).await;
        }
        // A run that was killed, or whose node died, left it as it was.
        if resume {
            self.sessions.outbox().said(id, vec![unanswered::none()]).await;
        }
        // The person's own word stands, and a refusal that nobody hears of would be a riddle.
        if held::are_off(&person) {
            let file = config.join("settings.json");
            self.sessions.outbox().said(id, vec![hooks_off(&file)]).await;
        }
        if has_login && !resume && memory_is_read() {
            self.sessions.outbox().said(id, vec![notice(IN_MEMORY.into())]).await;
        }

        // The writer: lines to stdin until every sender is gone, then the input closes and a
        // process that does not exit within the grace period is killed.
        let (closed_tx, closed) = tokio::sync::oneshot::channel::<()>();
        tokio::spawn(async move {
            while let Some(line) = lines.recv().await {
                let line = line + "\n";
                if stdin.write_all(line.as_bytes()).await.is_err() || stdin.flush().await.is_err() {
                    break;
                }
            }
            drop(stdin);
            let _ = closed_tx.send(());
        });
        let this = self.clone();
        let sid = id.to_string();
        tokio::spawn(async move {
            // Read once, but by a server that is started again later too. Its sockets go with it.
            let its_own = (private, proxy, ways);
            // The calls that its stream asked about. Dropped with their turn or with the process they are let go
            // ([`Pending::hold`]): nobody there waits for an answer any more.
            let mut gates = tokio::task::JoinSet::new();
            // Whether it came to be as it must not be used, and is to be ended.
            let reader = async {
                let mut said = early;
                let mut watch = Watch::new(this.contained.quiet);
                loop {
                    for signal in said {
                        match signal {
                            Signal::Fact(f) => {
                                if matches!(f.body, Body::Mark(Mark::End { .. })) {
                                    gates.shutdown().await;
                                }
                                this.sessions.take(&sid, f.body).await
                            }
                            Signal::Say(line) => {
                                if let Some(tx) = control.upgrade() {
                                    let _ = tx.send(line).await;
                                }
                            }
                            Signal::Reply { to, result } => {
                                if let Some(waiting) = this.answers.lock().await.remove(&(sid.clone(), to)) {
                                    let _ = waiting.send(result);
                                }
                            }
                            Signal::Gate(gate) => {
                                while gates.try_join_next().is_some() {}
                                gates.spawn(this.clone().gate(sid.clone(), gate));
                            }
                            Signal::Free(call) => {
                                if let Some((pending, _)) = this.gates.get() {
                                    pending.frees(&sid, &call).await;
                                }
                            }
                            Signal::Note(text) => this.sessions.outbox().said(&sid, vec![notice(text)]).await,
                            // One that names its own sessions waits for v2's two ids.
                            Signal::Ready { .. } => {}
                            Signal::Unfit(why) => {
                                this.sessions.outbox().said(&sid, vec![notice(why)]).await;
                                return true;
                            }
                            Signal::Model(is) => {
                                if let Some(over) = watch.hears(is) {
                                    this.sessions.outbox().said(&sid, vec![over]).await;
                                }
                            }
                        }
                    }
                    let line = loop {
                        tokio::select! {
                            line = out.next_line() => break line,
                            quiet = watch.due() => this.sessions.outbox().said(&sid, vec![quiet]).await,
                            held = changes(&mut waiting) => {
                                if let Some(over) = watch.holds(held > 0) {
                                    this.sessions.outbox().said(&sid, vec![over]).await;
                                }
                            }
                        }
                    };
                    let Ok(Some(line)) = line else { return false };
                    said = driver.lock().unwrap().decode(&line);
                }
            };
            let killer = async {
                tokio::select! {
                    Ok(()) = closed => {}
                    Ok(()) = killed => {}
                    else => std::future::pending().await,
                }
                tokio::time::sleep(KILL_GRACE).await;
            };
            tokio::select! {
                unfit = reader => {
                    if unfit {
                        tracing::warn!(session = %sid, "the session is as it must not be used; killing it");
                        child.kill(pid);
                    }
                }
                _ = killer => {
                    tracing::info!(session = %sid, "the session outlived its closed input or its kill; killing it");
                    child.kill(pid);
                }
            }
            let (status, code) = child.wait().await;
            tracing::info!(session = %sid, ?status, "spawned session exited");
            // By these a shell says that there is no such program, by its name or, in bash, by its path. There was, or it had not
            // been started.
            if matches!(code, Some(126 | 127)) {
                let sessions = this.sessions.clone();
                tokio::spawn(async move { sessions.look_for_claude().await });
            }
            this.procs.lock().await.remove(&sid);
            this.accounts.lock().await.remove(&sid);
            this.answers.lock().await.retain(|(session, _), _| *session != sid);
            this.questions.forget(&sid).await;
            gates.shutdown().await;
            this.sessions.finish(&sid).await;
            drop(its_own);
            // From here on its time runs, after which its scratch and home go.
            if let Some(own) = own {
                own.still_there();
            }
            this.there.lock().unwrap().remove(&sid);
        });
        Ok(())
    }

    /// What a session on the host is started with, a terminal's environment and what its launch profile adds; under one of
    /// the hub's tokens a dummy and a proxy to the hub, which lives as long as what is returned, as its own socket does.
    #[allow(clippy::too_many_arguments)]
    fn on_the_host(
        &self,
        harness: &dyn Harness,
        id: &str,
        invocation: &saarthi_harness::Invocation,
        profile: Option<&Profile>,
        lent: &HashMap<String, String>,
        dir: &Path,
        hub: Option<Upstream>,
    ) -> Result<(Prepared, Option<Proxy>, Ways), String> {
        let mut at = Prepared { cwd: dir.to_path_buf(), ..Default::default() };
        if let Some(p) = profile {
            at.path.clone_from(&p.path);
            at.env.extend(p.env.clone());
        }
        at.env.extend(lent.clone());
        at.env.extend(invocation.env.iter().map(|(k, v)| (k.to_string(), v.to_string())));
        let proxy = match hub {
            Some(hub) => {
                let socket = self.new_socket(crate::claude_api::socket_name());
                let socket = socket.map_err(|e| format!("the session's API socket: {e}"))?;
                let proxy = Proxy::start(&socket, hub).map_err(|e| format!("starting the Claude API proxy: {e}"))?;
                at.env.extend(harness.api_env(proxy.path()));
                Some(proxy)
            }
            None => {
                // Not one the node itself was started with, nor a proxy it inherited.
                at.without.push(saarthi_harness::claude::TOKEN);
                at.without.extend(harness.proxied(&|name| std::env::var(name).ok()));
                None
            }
        };
        if let Some(own) = &self.contained.own_claude {
            at.env.push(harness.config_env(own));
        }
        at.without.extend(own_socket::OTHER_WAYS.iter().filter(|w| !at.env.iter().any(|(name, _)| name == *w)));
        let socket = self.new_socket(own_socket::name()).map_err(|e| format!("the session's own socket: {e}"))?;
        // The last word on it. When nothing answers there the session calls as nobody, and not as this machine's owner.
        at.env.push((own_socket::VARIABLE.into(), socket.to_string_lossy().into_owned()));
        let control = self.control(id, &socket).unwrap_or_else(|e| {
            tracing::error!(session = %id, error = %e, "a session has no socket of its own");
            None
        });
        Ok((at, proxy, Ways { _control: control, ..Default::default() }))
    }

    /// What session `id` is started with in a sandbox, its API's proxy, and its other ways to the node.
    async fn boxed(
        &self,
        harness: &dyn Harness,
        id: &str,
        p: &Profile,
        own: &Own,
        dir: &Path,
        hub: Option<Upstream>,
    ) -> Result<(Prepared, Option<Proxy>, Ways), String> {
        let (files, user) = (p.files(harness), self.users(harness));
        own.clear(harness)?;
        own.prepare(harness, files, user)?;
        own.begin(dir)?;
        let memory = match harness.records() {
            Some(records) => own.remember(records, &crate::fork::memory_of(dir, true))?,
            None => None,
        };
        // Where its login is only the login shell may have said, which is where the node reads it for the session: it is in no
        // sandbox, whatever a profile names.
        let logins: Vec<_> = self.sessions.logins();
        let files = files.iter().map(|f| user.join(f)).filter(|f| !logins.contains(f)).collect();
        let start = Start { cwd: dir, own: &own.dir, memory: memory.as_deref(), files, kept: &self.contained.kept };
        let mut rules = rules(p, &start)?;
        rules.extend(logins.into_iter().map(|path| Rule { path, may: May::Never }));
        let upstream = match hub {
            Some(hub) => Some(hub),
            // It has a key of its own there, or none.
            None if !harness.takes(MESSAGES, "oauth-token") => None,
            #[cfg(feature = "sandbox")]
            None => Some(Upstream::Direct { base: crate::claude_api::UPSTREAM.into(), token: p.file_token()? }),
            #[cfg(not(feature = "sandbox"))]
            None => return Err(p.file_token().err().unwrap_or("this node is built without sandboxes".into())),
        };
        let proxy = upstream.map(|to| Proxy::start(&own.api_socket(), to)).transpose();
        let proxy = proxy.map_err(|e| format!("starting the Claude API proxy: {e}"))?;
        let hooked = self.hooked.get().map(|h| h.serve_only(id, own.clone())).transpose();
        let hooked = hooked.map_err(|e| format!("the session's hook socket: {e}"))?;
        let control = self.control(id, &own.control_socket()).map_err(|e| format!("the session's own socket: {e}"))?;
        let mut env = p.env(&std::env::var("USER").unwrap_or_default(), own, harness);
        let mut egress = None;
        if p.network == Network::Allowlist {
            let whose = For { id, profile: &p.name, cwd: dir, state_dir: &self.contained.state_dir };
            let started = Egress::start(p.list()?, whose, self.sessions.outbox().clone()).await;
            let started = started.map_err(|e| format!("the session's way to its list of hosts: {e}"))?;
            let reach = self.contained.reach.as_deref();
            for (name, value) in started.env(reach) {
                // The profile may have an ssh of its own, and no other proxy.
                let its = env.iter_mut().find(|(n, _)| *n == name);
                match its {
                    Some((_, v)) if name.to_ascii_lowercase().ends_with("_proxy") => *v = value,
                    Some(_) => {}
                    None => env.push((name, value)),
                }
            }
            // On Linux ssh needs none.
            let reach = reach.filter(|_| started.port().is_some());
            rules.extend(reach.map(|p| Rule { path: p.into(), may: May::Read }));
            egress = Some(Arc::new(started));
        }
        let at = Prepared {
            cwd: dir.to_path_buf(),
            env,
            rules,
            network: p.by_itself(),
            egress: egress.clone(),
            ..Default::default()
        };
        Ok((at, proxy, Ways { _control: control, _hooks: hooked, _egress: egress }))
    }

    /// What starts a harness, as the login shell or the box's `PATH` finds it.
    fn program(&self, harness: &dyn Harness) -> &str {
        self.sessions.program_of(harness).unwrap_or(&self.claude)
    }

    /// The user's own directory of a harness, of which a profile's sessions have some files.
    fn users(&self, harness: &dyn Harness) -> &Path {
        match self.sessions.program_of(harness) {
            Some(_) => self.sessions.config_of(harness),
            None => &self.contained.user_claude,
        }
    }

    /// Where the socket `name` of a session on the host is, in the node's directory for those.
    fn new_socket(&self, name: String) -> std::io::Result<PathBuf> {
        match &self.contained.api_dir {
            Some(dir) => {
                crate::sockets::private_dir(dir)?;
                Ok(dir.join(name))
            }
            None => Ok(crate::claude_api::make_host_socket_dir()?.join(name)),
        }
    }

    /// Session `id`'s own way to the hub, when there is one.
    fn control(&self, id: &str, socket: &Path) -> std::io::Result<Option<OfSession>> {
        let of = Whose::Session(self.sessions.clone(), id.into());
        let start = |hub: &Arc<HubClient>| OfSession::start(socket, hub.clone(), self.sessions.outbox().hub(), of);
        self.hub.as_ref().map(start).transpose()
    }

    /// Says `control` to a session, in its harness's words; the name its reply will have, if any.
    async fn say(&self, id: &str, control: Control<'_>) -> Result<Option<String>, Refusal> {
        let gone = || Refusal::state(State::Ended, "the spawned session is not running");
        let process = self.procs.lock().await.get(id).map(|p| p.ends.clone()).ok_or_else(gone)?;
        let sent = process.driver.lock().unwrap().encode(control)?;
        for line in sent.lines {
            send(&process.input, line).await?;
        }
        Ok(sent.reply)
    }

    /// Holds a call the session's stream asked about, and says there what was decided.
    async fn gate(self: Arc<Self>, id: String, gate: Gate) {
        let decision = match self.gates.get() {
            // It has no terminal to fall through to (ADR-0034).
            Some((pending, hold)) => pending.hold(&id, &gate, *hold, false).await,
            None => saarthi_harness::Decision::Leave,
        };
        if let Err(e) = self.say(&id, Control::Decide { gate: &gate, decision: &decision }).await {
            tracing::info!(session = %id, error = %e, "a decision did not reach its session");
        }
    }

    pub async fn prompt(&self, id: &str, text: &str) -> Result<(), Refusal> {
        if text.trim().is_empty() {
            return Err(Refusal::invalid("the prompt is empty"));
        }
        self.sessions.set_suggestion(id, "").await;
        match self.takes(id, text).await {
            Takes::Now => {}
            Takes::Never(why) => return Err(Refusal::invalid(why)),
            Takes::Later => return Err(Refusal::state(State::Busy, "it cannot take this before what runs is over")),
        }
        // Before it is said, as what is no turn may be over at once.
        self.sessions.set_status(id, SessionStatus::Busy).await;
        self.say(id, Control::Prompt(text)).await?;
        Ok(())
    }

    /// Whether a session takes this prompt as it is now. What becomes of one that this does not drive is not said here.
    pub async fn takes(&self, id: &str, text: &str) -> Takes {
        let process = self.procs.lock().await.get(id).map(|p| p.ends.clone());
        process.map_or(Takes::Now, |p| p.driver.lock().unwrap().takes(text))
    }

    /// Whether what runs in a session is told of as a turn only when it is over ([`saarthi_harness::Driver::hidden`]).
    pub async fn hidden(&self, id: &str) -> bool {
        let process = self.procs.lock().await.get(id).map(|p| p.ends.clone());
        process.is_some_and(|p| p.driver.lock().unwrap().hidden())
    }

    /// Switches a running session's model and effort; the next reply is the new model's, at the new effort.
    pub async fn set_model(&self, id: &str, model: &str, effort: &str) -> Result<(), Refusal> {
        self.exchange(id, Control::Model { model, effort }).await.map(|_| ())
    }

    /// Whether the sessions it starts suggest the next prompt (on unless the node says not).
    pub fn set_prompt_suggestions(&self, on: bool) {
        self.suggest.store(on, std::sync::atomic::Ordering::Relaxed);
    }

    fn suggests(&self) -> bool {
        self.suggest.load(std::sync::atomic::Ordering::Relaxed)
    }

    /// Asks something of a session and waits for its reply, or why the session refused it.
    async fn ask(&self, id: &str, control: Control<'_>) -> Result<Answer, Refusal> {
        self.exchange(id, control).await?.ok_or_else(|| "the session gives no answer to that".into())
    }

    /// Says something to a session and waits for its reply, if it gives one to that.
    async fn exchange(&self, id: &str, control: Control<'_>) -> Result<Option<Answer>, Refusal> {
        let gone = || Refusal::state(State::Ended, "the spawned session is not running");
        let process = self.procs.lock().await.get(id).map(|p| p.ends.clone()).ok_or_else(gone)?;
        let sent = process.driver.lock().unwrap().encode(control)?;
        let Some(name) = sent.reply else {
            for line in sent.lines {
                send(&process.input, line).await?;
            }
            return Ok(None);
        };
        let (tx, rx) = oneshot::channel();
        // Before it is asked, as the reply may outrun this.
        let key = (id.to_string(), name);
        self.answers.lock().await.insert(key.clone(), tx);
        for line in sent.lines {
            if let Err(e) = send(&process.input, line).await {
                self.answers.lock().await.remove(&key);
                return Err(e.into());
            }
        }
        // Not kept while waiting: it would hold the session's input open.
        drop(process);
        match tokio::time::timeout(ASK_WAIT, rx).await {
            Ok(Ok(answer)) => answer.map(Some).map_err(Refusal::from),
            Ok(Err(_)) => Err(Refusal::state(State::Ended, "the spawned session ended")),
            Err(_) => {
                self.answers.lock().await.remove(&key);
                Err(Refusal::unsure("the session did not answer"))
            }
        }
    }

    /// Moves a running session to the hub's token `name` (ADR-0086): its proxy sends the next
    /// API request under it; claude, holding only the dummy, neither knows nor needs to
    /// ([[EXP-20261214-rkr4j5]]). Refused for a session under the machine's own login or a
    /// token the node holds.
    pub async fn switch_account(&self, id: &str, name: &str) -> Result<(), Refusal> {
        let Some(account) = self.accounts.lock().await.get(id).cloned() else {
            return Err(Refusal::unsupported(
                "account",
                "the session runs under the machine's own login (or a token the node holds), which is inside claude: \
                 resume it under one of the hub's accounts to move it",
            ));
        };
        *account.write().expect("not poisoned") = name.to_string();
        self.sessions.set_account(id, name).await;
        tracing::info!(session = %id, account = %name, "moved a session to another Claude account");
        Ok(())
    }

    /// Switches the session's permission mode; Claude Code refuses bypass unless started with it.
    pub async fn set_permission_mode(&self, id: &str, mode: &str) -> Result<(), Refusal> {
        if let Answer::Mode(now) = self.ask(id, Control::Mode(mode)).await? {
            self.sessions.set_permission_mode(id, &now).await;
        }
        Ok(())
    }

    /// The end of what a background shell has written, and whether more came before it.
    pub async fn task_output(&self, id: &str, task_id: &str) -> Result<(String, bool), Refusal> {
        let Answer::Output { text, cut } = self.ask(id, Control::TaskOutput(task_id)).await? else {
            return Err("the session gave no output".into());
        };
        let (output, more) = crate::tasks::tail(&text);
        Ok((output, more || cut))
    }

    /// Which commands it takes now, as it says itself.
    pub async fn commands(&self, id: &str) -> Result<Vec<Command>, Refusal> {
        match self.ask(id, Control::Commands).await? {
            Answer::Commands(all) => Ok(all),
            _ => Err("the session did not say which commands it takes".into()),
        }
    }

    /// Stops a background shell; the stream reports its end.
    pub async fn stop_task(&self, id: &str, task_id: &str) -> Result<(), Refusal> {
        self.ask(id, Control::StopTask(task_id)).await.map(|_| ())
    }

    /// Stops the running turn; a follow-up prompt, if any, starts the next one.
    pub async fn interrupt(&self, id: &str, then_prompt: Option<&str>) -> Result<(), Refusal> {
        self.say(id, Control::Interrupt).await?;
        if let Some(text) = then_prompt.filter(|t| !t.trim().is_empty()) {
            self.prompt(id, text).await?;
        }
        Ok(())
    }

    /// Interrupts the running turn and closes the session's input, which ends it; the
    /// process is killed if it lingers. Without the interrupt, claude finishes the turn
    /// before it reads the end of its input. Returns once it has ended.
    pub async fn kill(&self, id: &str) -> Result<(), Refusal> {
        // One already killed is waited for all the same.
        if !self.end(id).await && !self.sessions.is_live(id).await {
            return Err(Refusal::state(State::Ended, "the spawned session is not running"));
        }
        let ended = async {
            while self.sessions.is_live(id).await || self.is_there(id) {
                tokio::time::sleep(Duration::from_millis(50)).await;
            }
        };
        let ended = tokio::time::timeout(KILL_GRACE + Duration::from_secs(2), ended).await;
        ended.map_err(|_| "the session was killed and its process is still there".into())
    }

    fn is_there(&self, id: &str) -> bool {
        self.there.lock().unwrap().contains(id)
    }

    /// Waits for the process of a session that is over, for as long as a kill may take.
    pub(super) async fn gone(&self, id: &str) -> Result<(), Refusal> {
        let over = async {
            while self.is_there(id) {
                tokio::time::sleep(Duration::from_millis(20)).await;
            }
        };
        let over = tokio::time::timeout(KILL_GRACE + Duration::from_secs(2), over).await;
        over.map_err(|_| "the session's process is still there".into())
    }

    /// Deletes the scratch and the home of the sandboxed sessions that were last there before `then`
    /// ([`crate::containment::KEPT_FOR`]), and says of those that are there that they are.
    pub async fn sweep(&self, then: std::time::SystemTime) {
        for p in self.contained.profiles.all() {
            let mut theirs: Vec<Own> = Vec::new();
            theirs.extend(self.there.lock().unwrap().iter().filter_map(|id| p.own(id)));
            theirs.iter().for_each(Own::still_there);
            for own in p.last_there_before(then) {
                let _alone = self.homes.write().await;
                // It may have been started, or have ended, since it was looked for.
                let there = self.there.lock().unwrap().iter().any(|id| p.own(id).is_some_and(|o| o.dir == own.dir));
                if there || !p.last_there_before(then).iter().any(|o| o.dir == own.dir) {
                    continue;
                }
                match own.put_aside() {
                    Ok(()) => {
                        tracing::info!(dir = %own.dir.display(), "the home and scratch of a session long over go")
                    }
                    Err(e) => tracing::warn!(dir = %own.dir.display(), error = %e, "a session's home was not deleted"),
                }
            }
            let of = p.clone();
            if let Ok(Err(e)) = tokio::task::spawn_blocking(move || of.empty()).await {
                tracing::warn!(profile = %p.name, error = %e, "something of an ended session could not be deleted");
            }
        }
    }

    /// Starts the end of a session; whether it was running.
    async fn end(&self, id: &str) -> bool {
        let Some(running) = self.procs.lock().await.remove(id) else { return false };
        let killed = Mark::Soon { reason: Reason::Killed, reply: None };
        self.sessions.tell(id, vec![Body::Mark(killed)], Read::Later).await;
        let interrupt = running.ends.driver.lock().unwrap().encode(Control::Interrupt);
        for line in interrupt.map(|sent| sent.lines).unwrap_or_default() {
            let _ = running.ends.input.try_send(line);
        }
        let _ = running.kill.send(());
        true
    }

    /// Ends every session this node started, as [`Self::kill`] does each, and waits until
    /// all have exited; one that lingers is killed after the grace period.
    pub async fn end_all(&self) {
        let ids: Vec<String> = self.procs.lock().await.keys().cloned().collect();
        for id in &ids {
            self.end(id).await;
        }
        let deadline = tokio::time::Instant::now() + KILL_GRACE + Duration::from_secs(2);
        while tokio::time::Instant::now() < deadline {
            let mut running = false;
            for id in &ids {
                running |= self.sessions.is_live(id).await || self.is_there(id);
            }
            if !running {
                break;
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    }
}

/// What a session is told whose person has turned every hook off.
fn hooks_off(file: &Path) -> Fact {
    let text = format!(
        "Your own settings turn every hook off (`disableAllHooks` in {}), and with them the one by which saarthi hears what a \
         session asks. What this one would ask about is refused, and nobody is asked.",
        file.display()
    );
    notice(text)
}

/// Something for a session's person to read in it.
pub(crate) fn notice(text: String) -> Fact {
    let id = format!("note-{}", uuid::Uuid::new_v4().simple());
    let item = Item { id, role: Role::Notice.into(), text, ..Default::default() };
    Fact { body: Some(fact::Body::Item(item)) }
}

/// That a session goes by its person's settings alone, or no more, for whoever shows it; and in words, of one that is new or
/// that did follow its folder before that changed.
fn not_followed(stands: &Stands, resumed: bool) -> Vec<Fact> {
    let folder = stands.unfollowed();
    let state = said::State { unfollowed: Some(folder.clone()), ..Default::default() };
    let mut facts = vec![Fact { body: Some(fact::Body::State(state)) }];
    if folder.folder.is_empty() || (resumed && !folder.changed) {
        return facts;
    }
    let why = match () {
        () if folder.changed => "has changed since it was trusted",
        () if stands.elsewhere() => {
            "is trusted in the harness itself, but its settings say where the requests go or with which key, which nobody has seen here"
        }
        () => "is not trusted",
    };
    let text = format!(
        "{} {why}, so this session goes by your own settings alone, without what is there: {}. Once you have looked at what it \
         would run and trust it, the next start follows it.",
        folder.folder,
        folder.lacks.join(", ")
    );
    facts.push(notice(text));
    facts
}

/// How much of a project's file for the agent it is told, which is as much as Codex reads by itself.
const PROJECT_BYTES: u64 = 32 * 1024;

/// The project's own words for the agent, from the directory itself and from nowhere that a link in it leads to: the node reads
/// more than the session may.
fn of_project(dir: &Path, file: &str) -> String {
    let path = dir.join(file);
    let its = path.canonicalize().ok().filter(|p| p.is_file() && crate::fork::within(dir, p));
    let mut text = Vec::new();
    if let Some(file) = its.and_then(|p| std::fs::File::open(p).ok()) {
        let _ = std::io::Read::read_to_end(&mut std::io::Read::take(file, PROJECT_BYTES), &mut text);
    }
    String::from_utf8_lossy(&text).into_owned()
}

const IN_MEMORY: &str = "This machine lets a program read the memory of another one of the same user: \
    `kernel.yama.ptrace_scope` is not 1 or more. So a command that you allow in this session could read the API key that it \
    works with.";

/// Whether the kernel lets one program of a user read the memory of another that it did not start, which no sandbox of ours
/// parts within itself. macOS does not.
fn memory_is_read() -> bool {
    let scope = std::fs::read_to_string("/proc/sys/kernel/yama/ptrace_scope");
    cfg!(target_os = "linux") && scope.map_or(true, |s| s.trim() == "0")
}

/// How long a harness may take to shake hands: less than the hub waits for a start.
const START_WAIT: Duration = Duration::from_secs(12);

/// Shakes hands with a harness that was just started, up to when it is ready. What it said besides goes to `early`, what
/// is to be answered then too.
async fn greet(
    driver: &mut dyn Driver,
    stdin: &mut (impl tokio::io::AsyncWrite + Unpin),
    out: &mut tokio::io::Lines<impl tokio::io::AsyncBufRead + Unpin>,
    mut say: Vec<String>,
    early: &mut Vec<Signal>,
) -> Result<(), String> {
    loop {
        for line in say.drain(..) {
            // One that is gone already has said on its output or its errors why.
            let _ = stdin.write_all((line + "\n").as_bytes()).await;
            let _ = stdin.flush().await;
        }
        let Ok(Some(line)) = out.next_line().await else { return Err("it ended".into()) };
        let mut ready = false;
        for signal in driver.decode(&line) {
            match signal {
                Signal::Ready { .. } => ready = true,
                Signal::Unfit(why) => return Err(why),
                Signal::Say(line) if !ready => say.push(line),
                other => early.push(other),
            }
        }
        if ready {
            return Ok(());
        }
    }
}

/// What a process writes to its errors: to the log, and the last of it for whoever it did not start for.
struct LastWords {
    last: Arc<std::sync::Mutex<std::collections::VecDeque<String>>>,
    task: tokio::task::JoinHandle<()>,
}

impl LastWords {
    fn of(id: &str, name: &'static str, stderr: impl tokio::io::AsyncRead + Send + Unpin + 'static) -> Self {
        let last: Arc<std::sync::Mutex<std::collections::VecDeque<String>>> = Default::default();
        let (id, its) = (id.to_string(), last.clone());
        let task = tokio::spawn(async move {
            let mut err = BufReader::new(stderr).lines();
            while let Ok(Some(line)) = err.next_line().await {
                tracing::info!(session = %id, "{name}: {line}");
                let mut last = its.lock().unwrap();
                last.push_back(line.chars().take(300).collect());
                if last.len() > 5 {
                    last.pop_front();
                }
            }
        });
        Self { last, task }
    }

    /// Those of a process that is gone, though a child of it may still have its end of the pipe.
    async fn all(self) -> String {
        let _ = tokio::time::timeout(Duration::from_secs(1), self.task).await;
        self.last.lock().unwrap().iter().fold(String::new(), |all, line| all + "\n" + line)
    }
}

/// Begins the records of a session, unless they have begun; in a box where it keeps its own and nowhere else.
fn begin(path: &Path, text: &str, own: Option<&Own>) -> Result<(), String> {
    let failed = |e: std::io::Error| format!("could not begin the transcript {}: {e}", path.display());
    let dir = path.parent().expect("in its directory");
    match own {
        Some(own) => own.make(dir)?,
        None => std::fs::create_dir_all(dir).map_err(failed)?,
    }
    match crate::restore::create(path) {
        Ok(mut file) => std::io::Write::write_all(&mut file, text.as_bytes()).map_err(failed),
        Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => Ok(()),
        Err(e) => Err(failed(e)),
    }
}

/// How long a line waits for room among those a session has yet to read.
const SEND_WAIT: Duration = Duration::from_secs(2);

/// One that reads nothing fills its pipe, and then the lines that wait for it.
async fn send(input: &mpsc::Sender<String>, line: String) -> Result<(), String> {
    match tokio::time::timeout(SEND_WAIT, input.send(line)).await {
        Ok(sent) => sent.map_err(|_| "the spawned session is not running".to_string()),
        Err(_) => Err("the session reads nothing that is sent to it".into()),
    }
}

/// How long a control request waits for the session's answer: less than a command may take
/// (`commands.rs`), so that the person hears that it was the session.
const ASK_WAIT: Duration = Duration::from_secs(8);

/// The login shell to start sessions through: `$SHELL`, else `/bin/sh`.
pub fn login_shell() -> PathBuf {
    std::env::var_os("SHELL")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .unwrap_or_else(|| Path::new("/bin/sh").to_path_buf())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::outbox::Outbox;
    use crate::program::write_program;
    use saarthi_proto::event::v1::Launch;
    use saarthi_proto::node::v2::node_message::Body;
    use serde_json::json;

    /// A stand-in for claude: logs its arguments and every input line, answers each `user`
    /// line with a `result`, and exits when its input closes.
    const FAKE: &str = r#"#!/bin/sh
echo "$@" > LOG
while IFS= read -r line; do
  echo "$line" >> LOG
  case "$line" in
    *'please suggest'*) echo '{"type":"result","subtype":"success"}'; echo '{"type":"prompt_suggestion","suggestion":"commit this"}' ;;
    *'start a shell'*) echo '{"type":"system","subtype":"task_started","task_id":"b1","task_type":"local_bash","description":"ticks"}'; echo '{"type":"result","subtype":"success"}' ;;
    *'"get_task_output"'*)
      rid=$(echo "$line" | sed -n 's/.*"request_id":"\([^"]*\)".*/\1/p')
      echo '{"type":"control_response","response":{"subtype":"success","request_id":"'"$rid"'","response":{"output":"tick 1","total_bytes":6,"truncated":false}}}' ;;
    *'"stop_task"'*)
      rid=$(echo "$line" | sed -n 's/.*"request_id":"\([^"]*\)".*/\1/p')
      echo '{"type":"control_response","response":{"subtype":"success","request_id":"'"$rid"'","response":{}}}'
      echo '{"type":"system","subtype":"task_updated","task_id":"b1","patch":{"status":"killed","end_time":5}}' ;;
    *'"type":"user"'*) echo '{"type":"result","subtype":"success"}' ;;
    *'"set_permission_mode"'*)
      rid=$(echo "$line" | sed -n 's/.*"request_id":"\([^"]*\)".*/\1/p')
      mode=$(echo "$line" | sed -n 's/.*"mode":"\([^"]*\)".*/\1/p')
      if [ "$mode" = bypassPermissions ]; then
        echo '{"type":"control_response","response":{"subtype":"error","request_id":"'"$rid"'","error":"Cannot set permission mode to bypassPermissions because the session was not launched with --dangerously-skip-permissions"}}'
      else
        echo '{"type":"control_response","response":{"subtype":"success","request_id":"'"$rid"'","response":{"mode":"'"$mode"'"}}}'
        echo '{"type":"system","subtype":"status","permissionMode":"'"$mode"'"}'
      fi ;;
  esac
done
echo closed >> LOG
"#;

    struct Fixture {
        _dir: tempfile::TempDir,
        root: PathBuf,
        log: PathBuf,
        spawner: Arc<Spawner>,
        sessions: Arc<Sessions>,
        rx: mpsc::Receiver<saarthi_proto::node::v2::NodeMessage>,
    }

    fn fixture() -> Fixture {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("work");
        std::fs::create_dir_all(root.join("repo")).unwrap();
        let log = dir.path().join("log");
        let fake = dir.path().join("claude");
        crate::fate::listen();
        let script = FAKE.replace("LOG", &format!("'{}'", log.display()));
        write_program(&fake, script);
        let (outbox, rx) = Outbox::new(256);
        let sessions =
            Arc::new(Sessions::new(dir.path().join(".claude"), outbox, Duration::from_millis(20), Vec::new()));
        let spawner = Spawner::new(
            fake.to_string_lossy().into_owned(),
            PathBuf::from("/bin/sh"),
            std::slice::from_ref(&root),
            None,
            Contained::default(),
            sessions.clone(),
            None,
        );
        Fixture { root: root.canonicalize().unwrap(), _dir: dir, log, spawner, sessions, rx }
    }

    async fn log_has(log: &Path, text: &str) -> String {
        // Half a minute: a shell takes seconds to begin on a machine that is busy with others.
        for _ in 0..1500 {
            let s = std::fs::read_to_string(log).unwrap_or_default();
            if s.contains(text) {
                return s;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        panic!("{text:?} never reached {}{}", log.display(), crate::fate::fate_by(log));
    }

    /// Whoever waits in vain is told of the sessions of its test what there is to know.
    #[tokio::test]
    async fn what_became_of_a_session_is_told() {
        let f = fixture();
        let refused = f._dir.path().join("refused");
        write_program(&refused, "#!/bin/sh\necho 'claude: Text file busy' >&2\nexit 126\n");
        let refused = Spawner::new(
            refused.to_string_lossy().into_owned(),
            PathBuf::from("/bin/sh"),
            std::slice::from_ref(&f.root),
            None,
            Contained::default(),
            f.sessions.clone(),
            None,
        );
        assert!(crate::fate::fate_by(&f.log).contains("no session was started"));
        let dir = f.root.join("repo").to_string_lossy().into_owned();
        let (runs, gone) = (uuid::Uuid::new_v4().to_string(), uuid::Uuid::new_v4().to_string());
        f.spawner.spawn("", &runs, &dir, "hello", "", false, "", "", None, &Default::default()).await.unwrap();
        log_has(&f.log, "hello").await;
        let fate = crate::fate::fate_by(&f.log);
        assert!(fate.contains(&runs) && fate.contains("still runs") && fate.contains("hello"), "{fate}");
        refused.spawn("", &gone, &dir, "hello", "", false, "", "", None, &Default::default()).await.unwrap();
        let mut fate = String::new();
        for _ in 0..500 {
            fate = crate::fate::fate_by(&f.log);
            if fate.contains("spawned session exited") {
                break;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        let of_it = &fate[fate.find(&format!("session {gone}")).unwrap()..];
        assert!(of_it.contains("is gone") && of_it.contains("claude: Text file busy"), "{fate}");
    }

    async fn status_of(sessions: &Sessions, id: &str) -> (SessionStatus, bool) {
        let s = sessions.snapshot().await;
        let s = s.iter().find(|s| s.id == id).unwrap();
        (s.status(), s.ended_ms.is_some())
    }

    #[tokio::test]
    async fn a_spawned_session_takes_prompts_interrupts_and_a_kill_over_its_input() {
        let mut f = fixture();
        let id = uuid::Uuid::new_v4().to_string();
        let cwd = f.root.join("repo");
        f.spawner
            .spawn("", &id, &cwd.to_string_lossy(), "hello", "haiku", false, "", "", None, &Default::default())
            .await
            .unwrap();
        let log = log_has(&f.log, "hello").await;
        let args = log.lines().next().unwrap();
        assert!(args.contains(&format!("--session-id {id}")), "{args}");
        assert!(args.contains("--input-format stream-json --output-format stream-json"));
        assert!(args.contains("--model haiku"), "{args}");

        let first = loop {
            match f.rx.recv().await.unwrap().body {
                Some(Body::Session(s)) => break s,
                _ => continue,
            }
        };
        assert_eq!(first.launch(), Launch::Spawned);
        assert_eq!(first.cwd, cwd.to_string_lossy());

        // The fake answers each turn with a result, which marks the session idle.
        for _ in 0..100 {
            if status_of(&f.sessions, &id).await.0 == SessionStatus::Idle {
                break;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        assert_eq!(status_of(&f.sessions, &id).await.0, SessionStatus::Idle);
        assert!(f.sessions.is_spawned(&id).await);

        f.spawner.prompt(&id, "second").await.unwrap();
        f.spawner.interrupt(&id, Some("third")).await.unwrap();
        let log = log_has(&f.log, "third").await;
        // After each turn's result the node asks how full the context is.
        assert!(log.contains("get_context_usage"), "{log}");
        let context = log.lines().filter(|l| !l.contains("get_context_usage"));
        let interrupt = context.clone().find(|l| l.contains("control_request")).unwrap();
        let v: Value = serde_json::from_str(interrupt).unwrap();
        assert_eq!(v["request"]["subtype"], "interrupt");
        assert!(log.find("second").unwrap() < log.find(interrupt).unwrap());

        f.spawner.kill(&id).await.unwrap();
        let log = log_has(&f.log, "closed").await;
        let last_two: Vec<_> = log.lines().filter(|l| !l.contains("get_context_usage")).rev().take(2).collect();
        assert!(last_two[1].contains("interrupt"), "a kill interrupts first: {last_two:?}");
        for _ in 0..100 {
            if status_of(&f.sessions, &id).await.1 {
                break;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        assert!(status_of(&f.sessions, &id).await.1, "ended once the process exited");
        assert!(f.spawner.prompt(&id, "late").await.is_err());
    }

    #[tokio::test]
    async fn a_spawned_session_is_asked_for_suggestions_and_its_suggestion_goes_at_the_next_prompt() {
        let f = fixture();
        let id = uuid::Uuid::new_v4().to_string();
        let cwd = f.root.join("repo");
        f.spawner
            .spawn("", &id, &cwd.to_string_lossy(), "please suggest", "", false, "", "", None, &Default::default())
            .await
            .unwrap();
        let args = log_has(&f.log, "please suggest").await;
        assert!(args.lines().next().unwrap().contains("--prompt-suggestions"), "{args}");
        let suggested = || async {
            f.sessions
                .snapshot()
                .await
                .into_iter()
                .find(|s| s.id == id)
                .map(|s| s.prompt_suggestion)
                .unwrap_or_default()
        };
        for _ in 0..100 {
            if suggested().await == "commit this" {
                break;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        assert_eq!(suggested().await, "commit this");
        f.spawner.prompt(&id, "commit this").await.unwrap();
        assert_eq!(suggested().await, "", "gone with the next prompt");
    }

    #[tokio::test]
    async fn a_spawned_sessions_background_shell_is_listed_read_and_stopped_by_control_requests() {
        let f = fixture();
        let id = uuid::Uuid::new_v4().to_string();
        let cwd = f.root.join("repo");
        f.spawner
            .spawn("", &id, &cwd.to_string_lossy(), "start a shell", "", false, "", "", None, &Default::default())
            .await
            .unwrap();
        // Started, which on a busy machine alone can take longer than the wait below.
        log_has(&f.log, "start a shell").await;
        let tasks = || async {
            f.sessions.snapshot().await.into_iter().find(|s| s.id == id).map(|s| s.background_tasks).unwrap_or_default()
        };
        for _ in 0..100 {
            if !tasks().await.is_empty() {
                break;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        let listed = tasks().await;
        assert_eq!(
            (listed[0].id.as_str(), listed[0].kind.as_str(), listed[0].status.as_str()),
            ("b1", "shell", "running")
        );
        assert_eq!(f.spawner.task_output(&id, "b1").await, Ok(("tick 1".to_string(), false)));
        assert_eq!(f.spawner.stop_task(&id, "b1").await, Ok(()));
        for _ in 0..100 {
            if tasks().await[0].status == "killed" {
                break;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        assert_eq!(tasks().await[0].status, "killed");
    }

    #[tokio::test]
    async fn a_spawned_sessions_mode_switches_by_control_request_and_bypass_is_refused() {
        let f = fixture();
        let id = uuid::Uuid::new_v4().to_string();
        let cwd = f.root.join("repo");
        f.spawner
            .spawn("", &id, &cwd.to_string_lossy(), "", "", false, "", "", None, &Default::default())
            .await
            .unwrap();
        assert_eq!(f.spawner.set_permission_mode(&id, "plan").await, Ok(()));
        assert_eq!(f.sessions.permission_mode(&id).await, "plan");
        let refused = f.spawner.set_permission_mode(&id, "bypassPermissions").await.unwrap_err();
        assert!(refused.contains("dangerously-skip-permissions"), "{refused}");
        assert_eq!(f.sessions.permission_mode(&id).await, "plan", "unchanged");
    }

    #[tokio::test]
    async fn the_node_hooks_and_a_permission_mode_reach_claude_and_other_modes_are_refused() {
        let mut f = fixture();
        let hooked = Spawner::new(
            f.spawner.claude.clone(),
            PathBuf::from("/bin/sh"),
            std::slice::from_ref(&f.root),
            Some(json!({"hooks": {"PermissionRequest": "node"}})),
            Contained::default(),
            f.sessions.clone(),
            None,
        );
        let cwd = f.root.join("repo").to_string_lossy().into_owned();
        let id = uuid::Uuid::new_v4().to_string();
        let err =
            hooked.spawn("", &id, &cwd, "", "", false, "--model", "", None, &Default::default()).await.unwrap_err();
        assert!(err.contains("permission mode"), "{err}");
        hooked
            .spawn("", &id, &cwd, "hello", "", false, "bypassPermissions", "", None, &Default::default())
            .await
            .unwrap();
        let log = log_has(&f.log, "hello").await;
        let args = log.lines().next().unwrap();
        assert!(
            args.contains(
                r#"--settings {"hooks":{"PermissionRequest":"node"},"disableAllHooks":false,"env":{"SAARTHI_SOCKET""#
            ) && args.contains("--permission-mode bypassPermissions"),
            "{args}"
        );
        hooked.kill(&id).await.unwrap();

        // The person's own word that no hook runs stands, and the session says what comes of it.
        let config = f.sessions.claude_dir();
        std::fs::create_dir_all(config).unwrap();
        std::fs::write(config.join("settings.json"), r#"{"disableAllHooks": true}"#).unwrap();
        let id = uuid::Uuid::new_v4().to_string();
        hooked.spawn("", &id, &cwd, "quiet", "", false, "plan", "", None, &Default::default()).await.unwrap();
        let log = log_has(&f.log, "quiet").await;
        assert!(log.contains(r#"--settings {"hooks":{"PermissionRequest":"node"},"env""#), "{log}");
        let told = async {
            while let Some(m) = f.rx.recv().await {
                if format!("{m:?}").contains("nobody is asked") {
                    return;
                }
            }
            panic!("nobody was told");
        };
        tokio::time::timeout(Duration::from_secs(20), told).await.unwrap();
    }

    #[tokio::test]
    async fn only_directories_under_a_root_are_allowed() {
        let f = fixture();
        let id = uuid::Uuid::new_v4().to_string();
        let outside = f.root.parent().unwrap().to_string_lossy().into_owned();
        let escape = format!("{}/repo/../..", f.root.display());
        for cwd in [outside.as_str(), escape.as_str(), "relative/path", "/no/such/dir"] {
            assert!(
                f.spawner.spawn("", &id, cwd, "hi", "", true, "", "", None, &Default::default()).await.is_err(),
                "{cwd}"
            );
        }
        assert!(
            f.spawner
                .spawn("", "not-a-uuid", &f.root.to_string_lossy(), "hi", "", false, "", "", None, &Default::default())
                .await
                .is_err()
        );
        let off = Spawner::new(
            "no claude here".into(),
            "/bin/sh".into(),
            &[],
            None,
            Contained::default(),
            f.sessions.clone(),
            None,
        );
        let err = off
            .spawn("", &id, &f.root.to_string_lossy(), "hi", "", false, "", "", None, &Default::default())
            .await
            .unwrap_err();
        assert!(err.contains("--spawn-root"), "{err}");
    }

    #[tokio::test]
    async fn a_missing_directory_is_made_only_when_asked_and_only_under_a_root() {
        let f = fixture();
        let new = f.root.join("new/deeper");
        let path = new.to_string_lossy().into_owned();
        let id = uuid::Uuid::new_v4().to_string();
        let err = f.spawner.spawn("", &id, &path, "", "", false, "", "", None, &Default::default()).await.unwrap_err();
        assert!(err.contains("does not exist"), "{err}");
        assert!(!new.exists());

        let outside = f.root.parent().unwrap().join("elsewhere/new");
        let err = f
            .spawner
            .spawn("", &id, &outside.to_string_lossy(), "", "", true, "", "", None, &Default::default())
            .await
            .unwrap_err();
        assert!(err.contains("spawn root"), "{err}");
        assert!(!outside.parent().unwrap().exists());
        let sneaky = format!("{}/new/../../elsewhere", f.root.display());
        assert!(f.spawner.spawn("", &id, &sneaky, "", "", true, "", "", None, &Default::default()).await.is_err());

        // Made, then started idle with no prompt: nothing written to its input.
        f.spawner.spawn("", &id, &path, "", "", true, "", "", None, &Default::default()).await.unwrap();
        assert!(new.is_dir());
        let log = log_has(&f.log, "--session-id").await;
        assert_eq!(log.lines().count(), 1, "no first prompt: {log}");
        assert_eq!(status_of(&f.sessions, &id).await.0, SessionStatus::Idle);
        f.spawner.kill(&id).await.unwrap();
    }

    /// A stand-in for claude inside a sandbox: logs its arguments, what it can see, and every
    /// input line, as FAKE does.
    #[cfg(all(target_os = "macos", feature = "sandbox"))]
    const FAKE_INSIDE: &str = r#"#!/bin/sh
{ echo "$@"; echo "token=$CLAUDE_CODE_OAUTH_TOKEN config=$CLAUDE_CONFIG_DIR home=$HOME";
  cat SECRET 2>&1 || true
  echo "socket=$ANTHROPIC_UNIX_SOCKET base=$ANTHROPIC_BASE_URL"
  /usr/bin/curl -s -o /dev/null -w 'proxy=%{http_code}\n' --unix-socket "$ANTHROPIC_UNIX_SOCKET" http://x/api/elsewhere; } > LOG
while IFS= read -r line; do
  echo "$line" >> LOG
  case "$line" in
    *'"type":"user"'*) echo '{"type":"result","subtype":"success"}' ;;
    *'"set_permission_mode"'*)
      rid=$(echo "$line" | sed -n 's/.*"request_id":"\([^"]*\)".*/\1/p')
      mode=$(echo "$line" | sed -n 's/.*"mode":"\([^"]*\)".*/\1/p')
      if [ "$mode" = bypassPermissions ]; then
        echo '{"type":"control_response","response":{"subtype":"error","request_id":"'"$rid"'","error":"Cannot set permission mode to bypassPermissions because the session was not launched with --dangerously-skip-permissions"}}'
      else
        echo '{"type":"control_response","response":{"subtype":"success","request_id":"'"$rid"'","response":{"mode":"'"$mode"'"}}}'
        echo '{"type":"system","subtype":"status","permissionMode":"'"$mode"'"}'
      fi ;;
  esac
done
echo closed >> LOG
"#;

    #[cfg(all(target_os = "macos", feature = "sandbox"))]
    #[tokio::test]
    async fn a_sandboxed_profile_runs_confined_with_its_token_hooks_and_config_dir_and_resumes_in_it() {
        if !crate::containment::tests::seatbelt_available() {
            return;
        }
        let f = fixture();
        let base = f._dir.path().canonicalize().unwrap();
        let (bin, logs) = (base.join("bin"), base.join("logs"));
        std::fs::create_dir_all(&bin).unwrap();
        std::fs::create_dir_all(&logs).unwrap();
        let (log, secret) = (logs.join("log"), base.join("secret"));
        std::fs::write(&secret, "the owner's secret").unwrap();
        let script = FAKE_INSIDE
            .replace("LOG", &format!("'{}'", log.display()))
            .replace("SECRET", &format!("'{}'", secret.display()));
        write_program(bin.join("claude"), script);
        std::fs::write(base.join("token"), "tok-abc\n").unwrap();
        let profiles = Profiles::parse(
            &format!(
                "[profiles.box]\nbackend = \"seatbelt\"\nstate_dir = \"{0}/state\"\ntoken_file = \"{0}/token\"\n\
                 path = [\"{0}/bin\"]\nreadonly = [\"{0}/bin\"]\nreadwrite = [\"{0}/logs\"]\n",
                base.display()
            ),
            &base,
        )
        .unwrap();
        let spawner = Spawner::new(
            "claude".into(),
            PathBuf::from("/bin/sh"),
            std::slice::from_ref(&f.root),
            Some(json!({"hooks": "tcp"})),
            Contained {
                profiles,
                hooks: Some(json!({"hooks": "socket"})),
                user_claude: base.join(".claude"),
                ..Default::default()
            },
            f.sessions.clone(),
            None,
        );
        assert_eq!(spawner.boxed_dirs(), [("box".to_string(), base.join("state/claude"))]);
        assert_eq!(
            spawner.launch_profiles(),
            [LaunchProfile {
                name: "box".into(),
                sandboxed: true,
                network: "open".into(),
                nix: true,
                ..Default::default()
            }]
        );
        let cwd = f.root.join("repo").to_string_lossy().into_owned();
        let id = uuid::Uuid::new_v4().to_string();
        let err = spawner.spawn("", &id, &cwd, "", "", false, "", "nope", None, &Default::default()).await.unwrap_err();
        assert!(err.contains("no launch profile nope"), "{err}");

        spawner.spawn("", &id, &cwd, "hello", "", false, "", "box", None, &Default::default()).await.unwrap();
        let text = log_has(&log, "hello").await;
        let mut lines = text.lines();
        let args = lines.next().unwrap();
        assert!(
            args.contains(r#"--settings {"hooks":"socket","disableAllHooks":false,"env""#),
            "the socket hooks, not the TCP ones: {args}"
        );
        let env = lines.next().unwrap();
        // Inside, a dummy; the token stays with the node's proxy (ADR-0050).
        assert!(env.contains(&format!("token={}", crate::claude_api::DUMMY_TOKEN)), "{env}");
        assert!(!text.contains("tok-abc"), "the token reached the sandbox: {text}");
        let own = |id: &str| base.join("state/s").join(id.replace('-', "").get(..16).unwrap());
        assert!(env.contains(&format!("config={}/claude", own(&id).display())), "{env}");
        assert!(env.contains(&format!("home={}/home", own(&id).display())), "{env}");
        let read = lines.next().unwrap();
        assert!(read.contains("Operation not permitted"), "the sandbox read the secret: {read}");
        let api = lines.next().unwrap();
        let socket = api.split_whitespace().next().unwrap().trim_start_matches("socket=").to_string();
        assert_eq!(Path::new(&socket), own(&id).join("api.sock"), "{api}");
        assert!(api.ends_with("base=http://api.anthropic.com"), "{api}");
        // The sandbox reaches the proxy, which forwards only the API's /v1/.
        assert_eq!(lines.next().unwrap(), "proxy=403", "{text}");
        let s = f.sessions.snapshot().await;
        let s = s.iter().find(|s| s.id == id).unwrap();
        let transcript = crate::sessions::transcript_path(&own(&id).join("claude"), &cwd, &id);
        assert_eq!(s.transcript_path, transcript.to_string_lossy());
        spawner.kill(&id).await.unwrap();
        log_has(&log, "closed").await;
        for _ in 0..100 {
            if status_of(&f.sessions, &id).await.1 {
                break;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        for _ in 0..100 {
            if !Path::new(&socket).exists() {
                break;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        assert!(!Path::new(&socket).exists(), "the proxy outlived its session");

        // Its transcript is in the profile's directory, so the resume runs in the sandbox too.
        std::fs::create_dir_all(transcript.parent().unwrap()).unwrap();
        std::fs::write(&transcript, "").unwrap();
        std::fs::remove_file(&log).unwrap();
        spawner.resume("", &id, &cwd, "go on", "", None, "", "", "", &Default::default()).await.unwrap();
        let text = log_has(&log, "go on").await;
        assert!(text.contains(&format!("--resume {id}")), "{text}");
        assert!(text.contains("proxy=403"), "resumed inside the sandbox, with its proxy: {text}");
        spawner.kill(&id).await.unwrap();

        // A fork of it is written in a directory of its own in the profile's and runs inside too, with the memory of the
        // project there and not of the host's project of the same name.
        std::fs::write(
            &transcript,
            format!("{}\n", json!({"type": "user", "uuid": "u1", "cwd": cwd, "sessionId": id})),
        )
        .unwrap();
        for (dir, text) in [
            (f.sessions.claude_dir().to_path_buf(), "host"),
            (base.join("state/claude"), "box"),
            (own(&id).join("claude"), "box"),
        ] {
            let memory = crate::sessions::transcript_path(&dir, &cwd, "x").with_file_name("memory");
            std::fs::create_dir_all(&memory).unwrap();
            std::fs::write(memory.join("a.md"), text).unwrap();
        }
        let wanted = spawner.for_a_fork(&id, &cwd, false).await;
        assert_eq!((wanted.last_line.as_str(), wanted.memory.len()), ("u1", 1));
        assert_eq!(wanted.memory[0].content, b"box");
        assert_eq!(wanted.standing.changed, None, "git is not asked in a directory a sandboxed session writes");
        std::fs::remove_file(&log).unwrap();
        let fork = saarthi_proto::node::v2::Fork {
            cwd: cwd.clone(),
            prompt: "another way".into(),
            profile: "box".into(),
            last_line_id: "u1".into(),
            source: Some(saarthi_proto::node::v2::Author {
                here: true,
                harness_session: id.clone(),
                cwd: cwd.clone(),
                ..Default::default()
            }),
            ..Default::default()
        };
        let new = uuid::Uuid::new_v4().to_string();
        assert!(spawner.fork(&id, &fork, None).await.unwrap_err().contains("already here"));
        spawner.fork(&new, &fork, None).await.unwrap();
        let text = log_has(&log, "another way").await;
        assert!(text.contains(&format!("--resume {new}")) && text.contains("proxy=403"), "{text}");
        let copy = crate::sessions::transcript_path(&own(&new).join("claude"), &cwd, &new);
        let copy = std::fs::read_to_string(copy).unwrap();
        assert!(copy.lines().count() == 2 && !copy.contains(&id), "{copy}");
        spawner.kill(&new).await.unwrap();

        // What a session leaves in its directory does not lead it, or another, into a directory it was not started in.
        let elsewhere = f.root.join("elsewhere");
        std::fs::create_dir_all(&elsewhere).unwrap();
        let there = crate::sessions::transcript_path(&own(&id).join("claude"), &elsewhere.to_string_lossy(), &id);
        let planted = there.with_file_name(format!("{}.jsonl", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(there.parent().unwrap()).unwrap();
        let line = format!("{}\n", json!({"type": "user", "uuid": "u1", "cwd": elsewhere}));
        std::fs::write(&there, &line).unwrap();
        std::fs::write(&planted, &line).unwrap();
        std::fs::remove_file(&log).unwrap();
        let last = elsewhere.to_string_lossy();
        spawner.resume("", &id, &last, "where am I", "", None, "", "", "", &Default::default()).await.unwrap();
        log_has(&log, "where am I").await;
        assert_eq!(f.sessions.snapshot().await.iter().find(|s| s.id == id).unwrap().cwd, cwd);
        spawner.kill(&id).await.unwrap();
        let other = planted.file_stem().unwrap().to_string_lossy();
        let resumed = spawner.resume("", &other, &last, "", "", None, "", "", "", &Default::default()).await;
        assert!(resumed.unwrap_err().contains("no transcript"));

        // One of the time when a profile's sessions shared a directory goes on, and has one of its own then, with what
        // its subagents said; a link that lies there in the place of a transcript is not taken along.
        let (old, linked) = (uuid::Uuid::new_v4().to_string(), uuid::Uuid::new_v4().to_string());
        let shared = |id: &str| crate::sessions::transcript_path(&base.join("state/claude"), &cwd, id);
        std::fs::create_dir_all(shared(&old).with_extension("").join("subagents")).unwrap();
        std::fs::write(shared(&old).with_extension("").join("subagents/agent-a.jsonl"), "a").unwrap();
        std::fs::write(shared(&old), format!("{}\n", json!({"type": "user", "uuid": "u1", "cwd": cwd}))).unwrap();
        std::os::unix::fs::symlink(&secret, shared(&linked)).unwrap();
        f.sessions.outbox().holds(&shared(&old), 7);
        std::fs::remove_file(&log).unwrap();
        spawner.resume("", &old, &cwd, "as before", "", None, "box", "", "", &Default::default()).await.unwrap();
        let text = log_has(&log, "as before").await;
        assert!(
            text.contains(&format!("config={}/claude", own(&old).display())) && text.contains("proxy=403"),
            "{text}"
        );
        let moved = crate::sessions::transcript_path(&own(&old).join("claude"), &cwd, &old);
        assert!(moved.exists() && !shared(&old).exists());
        assert!(moved.with_extension("").join("subagents/agent-a.jsonl").exists());
        assert!(f.sessions.outbox().acked_to(&moved) >= 7);
        spawner.kill(&old).await.unwrap();
        let resumed = spawner.resume("", &linked, &cwd, "", "", None, "box", "", "", &Default::default()).await;
        assert!(resumed.unwrap_err().contains("no transcript"));
    }

    #[tokio::test]
    async fn a_finished_session_resumes_in_place_and_only_when_finished() {
        let f = fixture();
        let id = uuid::Uuid::new_v4().to_string();
        let cwd = f.root.join("repo");
        let cwd_s = cwd.to_string_lossy().into_owned();
        let err = f.spawner.resume("", &id, &cwd_s, "", "", None, "", "", "", &Default::default()).await.unwrap_err();
        assert!(err.contains("no transcript"), "{err}");

        let transcript = crate::sessions::transcript_path(f.sessions.claude_dir(), &cwd_s, &id);
        std::fs::create_dir_all(transcript.parent().unwrap()).unwrap();
        std::fs::write(&transcript, "").unwrap();
        f.spawner.resume("", &id, &cwd_s, "go on", "", None, "", "", "", &Default::default()).await.unwrap();
        let log = log_has(&f.log, "go on").await;
        let args = log.lines().next().unwrap();
        assert!(args.contains(&format!("--resume {id}")), "{args}");
        assert!(!args.contains("--session-id"), "{args}");
        assert!(f.sessions.is_spawned(&id).await);

        let err = f.spawner.resume("", &id, &cwd_s, "", "", None, "", "", "", &Default::default()).await.unwrap_err();
        assert!(err.contains("still running"), "{err}");
        f.spawner.kill(&id).await.unwrap();
    }

    /// What a harness calls its session is a word of the program's line.
    #[tokio::test]
    async fn a_session_whose_id_would_be_an_option_is_not_resumed() {
        let f = fixture();
        let cwd = f.root.join("repo").to_string_lossy().into_owned();
        let id = "--dangerously-skip-permissions";
        let transcript = crate::sessions::transcript_path(f.sessions.claude_dir(), &cwd, id);
        std::fs::create_dir_all(transcript.parent().unwrap()).unwrap();
        std::fs::write(&transcript, "").unwrap();
        let err = f.spawner.resume("", id, &cwd, "", "", None, "", "", "", &Default::default()).await.unwrap_err();
        assert!(err.contains("not a UUID"), "{err}");
    }

    /// A session's last hook says that it is over while its process is still there. One that is resumed then does not end
    /// with it.
    #[tokio::test]
    async fn a_session_resumed_as_soon_as_it_is_over_outlives_its_first_process() {
        let f = fixture();
        let slow = std::fs::read_to_string(&f.spawner.claude).unwrap() + "sleep 0.5\n";
        std::fs::write(&f.spawner.claude, slow).unwrap();
        let (id, cwd) = (uuid::Uuid::new_v4().to_string(), f.root.join("repo").to_string_lossy().into_owned());
        let transcript = crate::sessions::transcript_path(f.sessions.claude_dir(), &cwd, &id);
        std::fs::create_dir_all(transcript.parent().unwrap()).unwrap();
        std::fs::write(&transcript, "").unwrap();
        f.spawner.spawn("", &id, &cwd, "first", "", false, "", "", None, &Default::default()).await.unwrap();
        log_has(&f.log, "first").await;
        let first = f.sessions.pid(&id).await.unwrap() as i32;
        assert!(f.spawner.end(&id).await);
        f.sessions.apply_hook(&json!({"session_id": id, "hook_event_name": "SessionEnd", "cwd": cwd})).await;
        f.spawner.resume("", &id, &cwd, "again", "", None, "", "", "", &Default::default()).await.unwrap();
        assert_ne!(unsafe { libc::kill(first, 0) }, 0, "two processes of one session");
        log_has(&f.log, "again").await;
        assert!(f.sessions.is_live(&id).await);
        f.spawner.kill(&id).await.unwrap();
    }

    /// The hub names the directory a session was last in; on a node started since, which knows no
    /// more of it, its transcript says where it belongs. That gone, the session cannot go on under its own
    /// id, as a second transcript of it would have to be written where it was last: it is forked there.
    #[tokio::test]
    async fn a_session_of_before_a_restart_resumes_where_its_transcript_is() {
        for gone in [false, true] {
            let f = fixture();
            let id = uuid::Uuid::new_v4().to_string();
            let (own, last) = (f.root.join("own"), f.root.join("repo"));
            let (own_s, last_s) = (own.to_string_lossy(), last.to_string_lossy());
            let at = |cwd: &str| crate::sessions::transcript_path(f.sessions.claude_dir(), cwd, &id);
            std::fs::create_dir_all(at(&own_s).parent().unwrap()).unwrap();
            let lines = [&own_s, &last_s].map(|cwd| format!("{}\n", json!({"type": "user", "uuid": "u", "cwd": cwd})));
            std::fs::write(at(&own_s), lines.concat()).unwrap();
            if !gone {
                std::fs::create_dir_all(&own).unwrap();
            }
            let resumed = f.spawner.resume("", &id, &last_s, "go on", "", None, "", "", "", &Default::default()).await;
            if gone {
                let Resumed::Fork { cwd, why } = resumed.unwrap() else { panic!("resumed in place") };
                assert!(cwd == last_s && why.contains(&*own_s), "{cwd}: {why}");
                assert!(!at(&last_s).exists());
                continue;
            }
            assert_eq!(resumed.unwrap(), Resumed::InPlace);
            log_has(&f.log, "go on").await;
            assert_eq!(f.sessions.snapshot().await[0].cwd, own_s);
            assert!(!at(&last_s).exists());
            f.spawner.kill(&id).await.unwrap();
        }
    }

    /// What a fork is told of a directory. In a sandboxed session's nothing is run that its repository's
    /// configuration names: here a filter, which git runs to see whether a file changed.
    #[tokio::test]
    async fn how_a_directory_stands_is_what_git_says_and_a_sandboxed_one_runs_nothing_of_its_own() {
        let f = fixture();
        // One that does not read the login's profile: macOS's puts /usr/bin first, whose git is a stub that
        // does nothing in the checks' sandbox.
        let shell = f._dir.path().join("sh");
        write_program(&shell, "#!/bin/sh\nshift\nexec /bin/sh \"$@\"\n");
        let roots = std::slice::from_ref(&f.root);
        let spawner =
            Spawner::new("no claude here".into(), shell, roots, None, Contained::default(), f.sessions.clone(), None);
        let (repo, ran) = (f.root.join("repo"), f.root.join("ran"));
        assert_eq!(spawner.standing(&repo, false).await.changed, None, "no repository");
        let git = |args: &[&str]| {
            let who = ["-c", "user.name=x", "-c", "user.email=x@x", "-c", "commit.gpgsign=false"];
            let done = std::process::Command::new("git").current_dir(&repo).args(who).args(args).output().unwrap();
            assert!(done.status.success(), "{}", String::from_utf8_lossy(&done.stderr));
            String::from_utf8_lossy(&done.stdout).trim().to_string()
        };
        git(&["init", "-q", "-b", "trunk"]);
        std::fs::write(repo.join("a"), "a").unwrap();
        git(&["add", "a"]);
        git(&["commit", "-qm", "a"]);
        assert_eq!(spawner.standing(&repo, false).await.changed, Some(0));
        std::fs::write(repo.join(".gitattributes"), "a filter=f\n").unwrap();
        git(&["config", "filter.f.clean", &format!("touch '{}'; cat", ran.display())]);
        std::fs::write(repo.join("a"), "b").unwrap();
        let boxed = spawner.standing(&repo, true).await;
        assert_eq!((boxed.branch.as_str(), boxed.changed, ran.exists()), ("trunk", None, false));
        let now = spawner.standing(&repo, false).await;
        assert_eq!((now.commit, now.changed), (git(&["rev-parse", "--short", "HEAD"]), Some(2)));
        assert!(ran.exists(), "which counting the changes does run");
    }

    /// What a session in a sandbox writes of where it is, a transcript or a repository's `.git`, brings no other project's memory
    /// into it by way of its fork.
    #[tokio::test]
    async fn a_sandboxed_session_forks_with_the_memory_of_its_own_project() {
        let f = fixture();
        let base = f._dir.path().canonicalize().unwrap();
        let backend = if cfg!(target_os = "macos") { "seatbelt" } else { "bubblewrap" };
        let profiles = format!("[profiles.box]\nbackend = \"{backend}\"\nstate_dir = \"{}/state\"\n", base.display());
        let profiles = Profiles::parse(&profiles, &base).unwrap();
        let profile = profiles.all().next().unwrap().clone();
        let roots = std::slice::from_ref(&f.root);
        let contained = Contained { profiles, ..Default::default() };
        let spawner = Spawner::new("none".into(), "/bin/sh".into(), roots, None, contained, f.sessions.clone(), None);
        let (own, other) = (f.root.join("repo"), f.root.join("other"));
        let put = |file: PathBuf, text: String| {
            std::fs::create_dir_all(file.parent().unwrap()).unwrap();
            std::fs::write(file, text).unwrap();
        };
        let memory = |project: &Path| {
            let file = crate::sessions::transcript_path(&base.join("state/claude"), &project.to_string_lossy(), "x");
            file.with_file_name("memory").join("MEMORY.md")
        };
        put(other.join(".git/HEAD"), String::new());
        put(memory(&own), "its own".into());
        put(memory(&other), "another's".into());
        let has = async |id: &str| {
            let memory = spawner.for_a_fork(id, &own.to_string_lossy(), false).await.memory;
            memory.into_iter().map(|m| String::from_utf8(m.content).unwrap()).collect::<Vec<_>>()
        };
        let begins = |filed: &Path| {
            let id = uuid::Uuid::new_v4().to_string();
            let its = profile.own(&id).unwrap();
            let line = json!({"type": "user", "uuid": "u", "cwd": filed}).to_string();
            put(crate::sessions::transcript_path(&its.claude(), &filed.to_string_lossy(), &id), line);
            its.begin(&own).unwrap();
            id
        };
        assert_eq!(has(&begins(&own)).await, ["its own"]);
        assert_eq!(has(&begins(&other)).await, ["its own"], "filed as if it were there");
        put(own.join(".git"), "gitdir: ./made\n".into());
        put(own.join("made/commondir"), other.join(".git").display().to_string());
        assert_eq!(has(&begins(&own)).await, ["its own"], "as if it were a worktree of that");
    }

    /// A transcript that names only another directory than the one it is filed under is resumed
    /// where it is.
    #[tokio::test]
    async fn a_transcript_whose_lines_name_another_directory_resumes_where_it_is() {
        let f = fixture();
        let id = uuid::Uuid::new_v4().to_string();
        std::fs::create_dir_all(f.root.join("own")).unwrap();
        let (other, last) = (f.root.join("own"), f.root.join("repo"));
        let last_s = last.to_string_lossy();
        let transcript = crate::sessions::transcript_path(f.sessions.claude_dir(), &last_s, &id);
        std::fs::create_dir_all(transcript.parent().unwrap()).unwrap();
        std::fs::write(&transcript, format!("{}\n", json!({"type": "user", "uuid": "u", "cwd": other}))).unwrap();
        f.spawner.resume("", &id, &last_s, "go on", "", None, "", "", "", &Default::default()).await.unwrap();
        assert_eq!(f.sessions.snapshot().await[0].cwd, last_s);
        f.spawner.kill(&id).await.unwrap();
    }

    /// A process that no longer reads its input, with a prompt on its way to it that the pipe does not
    /// hold, is killed, and the kill says so once it is gone.
    #[tokio::test]
    async fn a_session_that_reads_nothing_is_killed() {
        use saarthi_proto::event::v2::{self, fact};
        use saarthi_proto::node::v2::node_message::Body as Said;
        let mut f = fixture();
        let deaf = f._dir.path().join("deaf");
        write_program(&deaf, "#!/bin/sh\nexec sleep 60\n");
        let spawner = Spawner::new(
            deaf.to_string_lossy().into_owned(),
            PathBuf::from("/bin/sh"),
            std::slice::from_ref(&f.root),
            None,
            Contained::default(),
            f.sessions.clone(),
            None,
        );
        let id = uuid::Uuid::new_v4().to_string();
        let cwd = f.root.join("repo").to_string_lossy().into_owned();
        spawner
            .spawn("", &id, &cwd, &"x".repeat(200 << 10), "", false, "", "", None, &Default::default())
            .await
            .unwrap();
        tokio::time::sleep(Duration::from_millis(300)).await;
        let pid = f.sessions.pid(&id).await.unwrap() as i32;
        // Its turn, as the prompt's hook would say.
        let hook = json!({"session_id": id, "hook_event_name": "UserPromptSubmit", "cwd": cwd, "prompt": "x",
            "prompt_id": "p1"});
        f.sessions.apply_hook(&hook).await;
        let (first, second) = tokio::join!(spawner.kill(&id), async {
            tokio::time::sleep(Duration::from_millis(100)).await;
            spawner.kill(&id).await
        });
        assert_eq!((first, second), (Ok(()), Ok(())), "a second one waits for the same end");
        assert_ne!(unsafe { libc::kill(pid, 0) }, 0, "the process lives");
        assert!(!f.sessions.is_live(&id).await);
        assert!(spawner.kill(&id).await.unwrap_err().contains("not running"));
        // The kills, the interrupt they say and the process's end are one end of its turn.
        let mut turns = Vec::new();
        while let Ok(Some(said)) = tokio::time::timeout(Duration::from_secs(3), f.rx.recv()).await {
            let Some(Said::Event(e)) = said.body else { continue };
            for fact in e.event.unwrap_or_default().facts {
                if let Some(fact::Body::Turn(t)) = fact.body {
                    turns.extend(t.ended.map(|e| (t.id, e.reason())));
                }
            }
        }
        assert_eq!(turns, [("p1".to_string(), v2::Reason::Killed)]);
    }
}
