//! A node built and run by its owner (ADR-0080): `saarthi-node serve`, which is the machine's
//! node, or an app that embeds one. Everything a node binds or writes derives from its
//! state directory unless given, and nothing it holds is the process's, so several can run
//! in one process beside the machine's daemon.
//!
//! ```no_run
//! # async fn f() -> anyhow::Result<()> {
//! use saarthi_node::node::{Hub, Node, Options};
//! let mut opts = Options::new("my-app", "/tmp/my-app-node".into());
//! opts.hub = Some(Hub::direct("http://hub:7700", "node token"));
//! opts.spawn_roots = vec!["/srv/work".into()];
//! let node = Node::start(opts).await?;
//! // ... the app's clients spawn sessions on it through the hub ...
//! node.stop().await;
//! # Ok(()) }
//! ```
//!
//! An embedded node sees only the sessions it starts. They run in a Claude config directory
//! of its own, `<state>/claude`, under the hub's accounts through the node's proxy
//! (ADR-0051): the directory has no login. The machine's node ([`Machine`]) alone watches
//! the user's Claude directory, serves `saarthi run` and the terminal, and reads the usage.

use std::collections::BTreeSet;
use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use anyhow::{Context, Result, bail};
use tokio::task::JoinHandle;

use crate::containment::{self, Profiles, Told};
use crate::hub_client::HubClient;
use crate::link::{self, HubAddr};
#[cfg(feature = "daemon")]
use crate::machine;
use crate::outbox::Outbox;
use crate::pending::Pending;
use crate::services::Services;
use crate::sessions::Sessions;
use crate::spawner::{self, Contained, Spawner};
use crate::wrapper::Wrappers;
use crate::{awake, health, hooks, sink};

/// What makes a node the machine's.
#[cfg(feature = "daemon")]
pub use crate::machine::{Machine, Usage};

/// A tailnet auth key, for [`Tailnet::authkey`].
#[cfg(feature = "tailnet")]
pub use saarthi_tailnet::AuthKey;

/// Seconds Claude Code waits for a hook of the node's before giving up on it.
pub const HOOK_TIMEOUT_SECS: u32 = 600;

/// How often joining the hub's tailnet is tried again after it failed.
#[cfg(feature = "tailnet")]
const TAILNET_RETRY: Duration = Duration::from_secs(30);

/// The hub a node links to: [`Hub::direct`], then its fields as wanted.
#[non_exhaustive]
pub struct Hub {
    pub addr: HubAddr,
    /// The node's token at the hub, its identity there.
    pub token: String,
    /// How to join the tailnet when `addr` is reached through one (`HubAddr::via_tailnet`).
    #[cfg(feature = "tailnet")]
    pub tailnet: Tailnet,
}

impl Hub {
    /// A hub on the host's network.
    pub fn direct(url: impl Into<String>, token: impl Into<String>) -> Self {
        Self {
            addr: HubAddr::direct(url.into()),
            token: token.into(),
            #[cfg(feature = "tailnet")]
            tailnet: Tailnet::default(),
        }
    }
}

/// A tailnet identity of the node's own (ADR-0048).
#[cfg(feature = "tailnet")]
#[derive(Default)]
pub struct Tailnet {
    /// The auth key for the first join, and again if the tailnet logs the node out.
    pub authkey: Option<saarthi_tailnet::AuthKey>,
    /// The machine name on the tailnet; `saarthi-<name>` when `None`.
    pub hostname: Option<String>,
    /// Where the identity keeps its state; `<state>/tailnet` when `None`.
    pub state: Option<PathBuf>,
}

/// What a node is built from. [`Options::new`] gives an embedded node's defaults.
pub struct Options {
    /// The hub to link to; `None` writes every event to stdout as JSON lines, but for a machine that joins one.
    pub hub: Option<Hub>,
    /// The name it registers under; the hub keys nodes by token, not by name.
    pub name: String,
    /// Where everything the node binds or writes lives unless given below. Two nodes may
    /// not share one.
    pub state_dir: PathBuf,
    /// The hook endpoint; port 0 takes a free one.
    pub hook_addr: SocketAddr,
    /// The claude binary, as the user's login shell finds it.
    pub claude: String,
    /// Directories clients may spawn sessions under (ADR-0034); none turns spawning off.
    pub spawn_roots: Vec<PathBuf>,
    pub profiles: Profiles,
    pub services: Services,
    /// Entries of the user's `~/.claude` linked into an embedded node's own config directory, such
    /// as `CLAUDE.md` or `skills` (as a profile's, ADR-0038).
    pub claude_files: Vec<String>,
    /// Ask the sessions the node starts for a suggested next prompt after each turn, as
    /// Claude Code's terminal suggests one (EXP-20261209-krtvaq): one more request per turn.
    pub prompt_suggestions: bool,
    /// How it works, which is no app's to say: the daemon's flags and the tests set it.
    #[doc(hidden)]
    pub tuning: Tuning,
    /// The daemon's parts; `None` for an embedded node.
    #[cfg(feature = "daemon")]
    pub machine: Option<Machine>,
}

#[doc(hidden)]
pub struct Tuning {
    /// The user's, through which programs are found and started.
    pub shell: PathBuf,
    /// The user's Claude config directory, for an embedded node to link files from; `~/.claude`.
    pub user_claude: PathBuf,
    pub transcript_poll: Duration,
    pub health_every: Duration,
    /// How long after all have answered those agents are asked for again that are not on the machine.
    pub agents_every: Duration,
    /// How long a permission dialog waits for the hub, for a bare session and one under
    /// `saarthi run`.
    pub hold: Duration,
    pub wrapped_hold: Duration,
    /// Unacked events kept while the hub is unreachable.
    pub buffer_events: usize,
    /// After how long it is said that a session's model does not answer.
    pub quiet: crate::unanswered::Limits,
}

impl Default for Tuning {
    fn default() -> Self {
        Self {
            shell: spawner::login_shell(),
            user_claude: std::env::var_os("HOME").map(PathBuf::from).unwrap_or_default().join(".claude"),
            transcript_poll: Duration::from_millis(500),
            health_every: Duration::from_secs(30),
            agents_every: Duration::from_secs(5 * 60),
            hold: Duration::from_secs(120),
            wrapped_hold: Duration::from_secs(540),
            buffer_events: 200_000,
            quiet: Default::default(),
        }
    }
}

impl Options {
    /// An embedded node with nothing to spawn under yet.
    pub fn new(name: impl Into<String>, state_dir: PathBuf) -> Self {
        Self {
            hub: None,
            name: name.into(),
            state_dir,
            hook_addr: SocketAddr::from(([127, 0, 0, 1], 0)),
            claude: "claude".into(),
            spawn_roots: Vec::new(),
            profiles: Profiles::default(),
            services: Services::default(),
            claude_files: Vec::new(),
            prompt_suggestions: true,
            tuning: Tuning::default(),
            #[cfg(feature = "daemon")]
            machine: None,
        }
    }
}

/// What of a node is one way for the machine's and another for an app's.
pub(crate) struct Place {
    /// An app's: its sessions run in a config directory of the node's own.
    pub own: bool,
    pub claude_dir: PathBuf,
    /// The user's Claude config directory, from which files are linked.
    pub user_claude: PathBuf,
    /// Whose disk the health sample is of.
    pub home: PathBuf,
    /// Claude Code's cached usage, which goes with health.
    pub cached_usage: Option<PathBuf>,
    pub ignore_cwd: Vec<glob::Pattern>,
    /// Sockets and files that no sandbox may have.
    pub sockets: Vec<PathBuf>,
    pub secrets: Vec<PathBuf>,
    /// The `saarthi-node` program, by which ssh reaches a list's hosts from a sandbox.
    pub reach: Option<PathBuf>,
    pub terminal: bool,
    pub shells: PathBuf,
    /// Keep the machine awake while a session is busy, at start (ADR-0031), and how often that is looked at.
    pub keep_awake: bool,
    pub awake_every: Duration,
}

impl Place {
    fn of(opts: &Options) -> Self {
        #[cfg(feature = "daemon")]
        if let Some(m) = &opts.machine {
            return m.place();
        }
        let state = &opts.state_dir;
        Self {
            own: true,
            claude_dir: state.join("claude"),
            user_claude: opts.tuning.user_claude.clone(),
            home: state.clone(),
            cached_usage: None,
            ignore_cwd: Vec::new(),
            sockets: Vec::new(),
            secrets: Vec::new(),
            reach: None,
            terminal: false,
            shells: state.join("shells.sock"),
            keep_awake: false,
            awake_every: Duration::from_secs(2),
        }
    }
}

/// A running node. Dropping it leaves its tasks running; [`Node::stop`] ends them.
pub struct Node {
    hook_addr: SocketAddr,
    claude_dir: PathBuf,
    spawner: Arc<Spawner>,
    link: JoinHandle<()>,
    tasks: Vec<JoinHandle<()>>,
    outbox: Outbox,
    hub: Option<Arc<HubClient>>,
    queue: Option<Arc<crate::queue::Queue>>,
    _lock: Lock,
}

impl Node {
    /// Builds the node and starts it on the current Tokio runtime, which must be
    /// multi-threaded (the health sampler blocks in place). Fails when the state directory
    /// is held by another node or its sockets' paths are too long, or a socket or the hook
    /// port cannot be bound.
    pub async fn start(mut opts: Options) -> Result<Node> {
        opts.profiles = tokio::task::spawn_blocking({
            let mut profiles = std::mem::take(&mut opts.profiles);
            move || {
                profiles.check();
                profiles
            }
        })
        .await?;
        let state = &opts.state_dir;
        let place = Place::of(&opts);
        // What was said in sessions waits in it for the hub: nobody else reads that, whoever may enter the home.
        let made = match place.own {
            false => crate::sockets::private_dir(state),
            // An app's own place, which may have more in it.
            true => {
                std::os::unix::fs::DirBuilderExt::mode(std::fs::DirBuilder::new().recursive(true), 0o700).create(state)
            }
        };
        made.with_context(|| format!("creating {}", state.display()))?;
        let lock = lock(state).await?;
        let own = place.own;
        let api_dir = own.then(|| state.join("api"));
        if let Some(dir) = &api_dir {
            crate::sockets::fits(&dir.join(crate::claude_api::socket_name()))?;
        }

        let claude_dir = place.claude_dir;
        // `~/.local/state/saarthi/uploads` for the daemon on its default state directory.
        let uploads = state.join("uploads");

        let (outbox, rx) = Outbox::new(1024);
        // How far the hub has each transcript, so a restart resends only what it lacks (item 20).
        outbox.remember_in(state.join("transcripts.json"));
        outbox.ids().remember_in(state.join("session-ids"));
        let sessions = Sessions::new(claude_dir.clone(), outbox.clone(), opts.tuning.transcript_poll, place.ignore_cwd);
        #[cfg(feature = "daemon")]
        let sessions = match &opts.machine {
            Some(m) => {
                let boxed: Vec<_> = opts.profiles.all().flat_map(|p| p.path.iter().map(PathBuf::from)).collect();
                let sessions =
                    sessions.looks_for_claude(crate::machine::claude(&opts.tuning.shell, &opts.claude, boxed));
                m.with_others(sessions, &opts.tuning.shell, state)
            }
            None => sessions,
        };
        let sessions = Arc::new(sessions);
        sessions.begun().remember_in(state.join("begun"));
        sessions.tell_begun().await;
        // Background shells as the transcripts show them, applied to their sessions.
        tokio::spawn(sessions.clone().follow_seen());
        let pending = Pending::new(outbox.clone());
        let asked = pending.clone();
        let joins = opts.hub.is_none();
        let hub = match &opts.hub {
            Some(h) if crate::hub_client::is_an_apps(&h.token) => {
                Some(HubClient::called(h.addr.clone(), h.token.clone(), Some(opts.name.clone())))
            }
            Some(h) => Some(HubClient::new(h.addr.clone(), h.token.clone())),
            #[cfg(feature = "daemon")]
            None => opts.machine.as_ref().and_then(|m| m.its_hub(state, &opts.name)),
            #[cfg(not(feature = "daemon"))]
            None => None,
        };
        let wrappers = Wrappers::new(sessions.clone(), pending.clone(), hub.clone());
        // Account switches of wrapped sessions, kept across a restart of this node.
        wrappers.remember_switches_in(state.join("switched-accounts.json")).await;
        let mut tasks = Vec::new();
        #[cfg(feature = "daemon")]
        if let Some(m) = &opts.machine {
            let listener = Wrappers::bind(&m.wrapper_socket)?;
            tracing::info!(socket = %m.wrapper_socket.display(), "listening for wrappers");
            tasks.push(tokio::spawn(wrappers.clone().serve(listener)));
        }

        let services = Arc::new(opts.services);
        for name in services.names() {
            tracing::info!(service = %name, "local service offered through the hub");
        }
        tasks.push(tokio::spawn(services.clone().reap_idle()));

        // The hook endpoint is bound before the spawner is made, which gives its port to
        // the sessions it starts.
        let listener = tokio::net::TcpListener::bind(opts.hook_addr)
            .await
            .with_context(|| format!("binding the hook endpoint on {}", opts.hook_addr))?;
        let hook_addr = listener.local_addr()?;
        let hooks_block = hooks::settings(hook_addr, HOOK_TIMEOUT_SECS);
        if own {
            prepare_claude_dir(&claude_dir, &place.user_claude, &opts.claude_files, &hooks_block)?;
        } else if let Err(e) = crate::claude_api::make_host_socket_dir() {
            tracing::warn!(error = %e, "the Claude API sockets' directory could not be made");
        }
        // Without what a node that was killed left there: the lock says that no other has it. It is made now, so that a
        // sandbox can be denied it.
        let lent = state.join("lent");
        let _ = std::fs::remove_dir_all(&lent);
        crate::sockets::private_dir(&lent).with_context(|| format!("making {}", lent.display()))?;
        let home = std::env::var_os("HOME").map(PathBuf::from).unwrap_or_default();
        let told = Told {
            state_dir: state.clone(),
            home,
            sockets: place.sockets.into_iter().chain(services.sockets()).collect(),
            files: place.secrets,
            harness: vec![place.user_claude.clone()],
        };
        let contained = Contained {
            quiet: opts.tuning.quiet,
            hooks: Some(hooks::socket_settings(&hooks::curl(), HOOK_TIMEOUT_SECS)),
            user_claude: place.user_claude,
            // The shell holder starts any program, the wrappers' socket would let a sandbox pose as `saarthi run`, the
            // proxies of host and terminal sessions spend the hub's tokens (ADR-0051), the local services answer the
            // owner (ADR-0052), and what sessions are lent is another's secret.
            kept: containment::kept(&told, &opts.profiles),
            profiles: opts.profiles,
            own_claude: own.then(|| claude_dir.clone()),
            api_dir,
            lent,
            state_dir: state.clone(),
            reach: place.reach,
        };
        // The hooks block `saarthi-node hooks` prints by default, so it matches the user's own
        // and Claude Code asks each hook once (EXP-20261106-qt94y4).
        let spawner = Spawner::new(
            opts.claude.clone(),
            opts.tuning.shell.clone(),
            &opts.spawn_roots,
            Some(hooks_block),
            contained,
            sessions.clone(),
            hub.clone(),
        );
        spawner.set_prompt_suggestions(opts.prompt_suggestions);
        for p in spawner.profiles().all() {
            if let Some(why) = spawner.profiles().refused(&p.name) {
                tracing::error!(profile = %p.name, "launch profile refused, no session starts under it: {why}");
                continue;
            }
            tracing::info!(profile = %p.name, backend = ?p.backend, network = p.network.name(), "launch profile");
            for what in p.void(spawner.kept()) {
                tracing::warn!(profile = %p.name, "{what}");
            }
        }
        if !opts.spawn_roots.is_empty() {
            tracing::info!(roots = ?spawner.roots(), "spawning allowed");
        }
        let keep_awake = Arc::new(AtomicBool::new(place.keep_awake));

        // The sessions running now, read before the hub link starts: the hub ends any
        // session it has as live that the registration does not report.
        #[cfg(feature = "daemon")]
        if opts.machine.is_some() {
            sessions.apply_registry(&machine::scan(&sessions).await).await;
        }
        let at_the_hub = hub.clone();
        let mut hold = None;
        let mut asking = None;
        let mut queue = None;
        let link = match hub {
            Some(hub) => {
                #[cfg(feature = "tailnet")]
                if let Some(Hub { addr, tailnet: t, .. }) = opts.hub.filter(|h| h.addr.is_via_tailnet()) {
                    let opts = saarthi_tailnet::Options {
                        name: "hub".to_string(),
                        dir: t.state.unwrap_or_else(|| state.join("tailnet")),
                        hostname: t.hostname.unwrap_or_else(|| format!("saarthi-{}", opts.name)),
                        authkey: t.authkey,
                        ephemeral: false,
                        give_up_after: None,
                    };
                    tasks.push(tokio::spawn(join_tailnet(addr, opts)));
                }
                let cfg = link::Config {
                    hub,
                    name: opts.name.clone(),
                    buffer_cap: opts.tuning.buffer_events,
                    unacked: Some(state.join("unacked")),
                    asked: Some(state.join("asked")),
                    terminal: place.terminal.then(String::new),
                    shells: place.shells,
                };
                hold = Some(hooks::Hold {
                    pending: pending.clone(),
                    duration: opts.tuning.hold,
                    wrapped_duration: opts.tuning.wrapped_hold,
                    upload_roots: vec![uploads.clone()],
                });
                spawner.hold_gates(pending.clone(), opts.tuning.wrapped_hold);
                // Spawned sessions ask their questions through the hook port (ADR-0061).
                let questions = spawner.questions();
                questions.set_url(format!("http://{hook_addr}/mcp"));
                asking = Some((questions, pending.clone()));
                let parts = Arc::new(link::Parts {
                    sessions: sessions.clone(),
                    pending,
                    wrappers,
                    spawner: spawner.clone(),
                    keep_awake: keep_awake.clone(),
                    services: services.clone(),
                    queue: crate::queue::Queue::new(sessions.clone()),
                    uploads,
                });
                tasks.push(link::run_queue(&parts));
                queue = Some(parts.queue.clone());
                let commands = Arc::new(link::commands(&cfg, &parts));
                // Of a machine that joined, or will. One with a token has no client that could be its own.
                if joins {
                    match crate::own_socket::bind(state) {
                        Ok(listener) => {
                            let (hub, parts, commands) = (cfg.hub.clone(), parts.clone(), commands.clone());
                            let local = crate::local::Local { parts, commands, hub: hub.clone() };
                            let carries = crate::own_socket::serve(listener, hub, outbox.hub(), local);
                            tasks.push(tokio::spawn(carries));
                        }
                        // The sessions and the link do without it.
                        Err(e) => tracing::error!(error = %e, "this machine has no socket of its own"),
                    }
                }
                let rx = match cfg.hub.is_known() {
                    true => rx,
                    false => {
                        let (on, to_link) = tokio::sync::mpsc::channel(1);
                        let hub = cfg.hub.clone();
                        tasks.push(tokio::spawn(sink::also_to_stdout(rx, on, move || hub.is_known())));
                        to_link
                    }
                };
                tokio::spawn(link::run_by(cfg, rx, parts, commands))
            }
            None => tokio::spawn(sink::stdout(rx)),
        };

        tasks.push(tokio::spawn(offers(sessions.clone(), spawner.clone(), opts.tuning.agents_every)));
        spawner.take_hooks(hooks::Hooks::new(outbox.clone(), sessions.clone(), hold.clone()));
        tracing::info!(name = %opts.name, addr = %hook_addr, claude_dir = %claude_dir.display(), "node serving");
        let mut app = hooks::router(outbox.clone(), sessions.clone(), hold);
        if let Some((questions, pending)) = asking {
            app = app.merge(crate::questions::router(questions, pending));
        }
        tasks.push(tokio::spawn(async move {
            let _ = crate::caller::serve(listener, app).await;
        }));
        #[cfg(feature = "daemon")]
        if let Some(m) = opts.machine {
            m.watches(&sessions, &outbox, &mut tasks);
        }
        let sweeping = spawner.clone();
        tasks.push(tokio::spawn(async move {
            let mut day = tokio::time::interval(Duration::from_secs(24 * 60 * 60));
            loop {
                day.tick().await;
                sweeping.sweep(std::time::SystemTime::now() - containment::KEPT_FOR).await;
            }
        }));
        let awake = keep_awake_parts(&sessions, asked, &keep_awake, place.awake_every, &outbox, &mut tasks).await;
        tasks.push(tokio::spawn(sample_health(
            place.home,
            place.cached_usage,
            opts.tuning.health_every,
            awake,
            outbox.clone(),
        )));

        Ok(Node {
            hook_addr,
            claude_dir,
            spawner,
            link,
            tasks,
            outbox: outbox.clone(),
            hub: at_the_hub,
            queue,
            _lock: lock,
        })
    }

    /// The hook endpoint, with the port it was given.
    pub fn hook_addr(&self) -> SocketAddr {
        self.hook_addr
    }

    /// Its id at the hub, once that has it, however long it takes to be reached. Fails when the hub is there and does not take
    /// it: by its credential, or as an app's node that runs already under this name.
    pub async fn linked(&self) -> Result<String> {
        use crate::outbox::Hub;
        let hub = self.hub.as_ref().context("this node has no hub")?;
        let mut now = self.outbox.hub();
        let now = now.wait_for(|h| matches!(h, Hub::Here | Hub::Away { refused: true, .. })).await?;
        match *now {
            Hub::Here => Ok(hub.node()),
            Hub::Away { .. } => bail!("the hub does not take this node: {}", hub.refusal()),
        }
    }

    /// The hub as the app, for a node that links by an app's credential: to start sessions, here by [`Self::linked`]'s id,
    /// and to follow them.
    pub async fn client(&self) -> Result<saarthi_client::Hub> {
        let hub = self.hub.as_ref().context("this node has no hub")?;
        let token = hub.token().map_err(anyhow::Error::msg)?;
        if !crate::hub_client::is_an_apps(&token) {
            bail!("a node's own credential is no client's: this is for an app's (`saarthi invite app … --own-node`)");
        }
        Ok(saarthi_client::Hub::over(hub.dial().await?, token))
    }

    /// The Claude config directory its sessions run in.
    pub fn claude_dir(&self) -> &Path {
        &self.claude_dir
    }

    /// What starts its sessions, for the tests of one without a hub.
    #[doc(hidden)]
    pub fn spawner(&self) -> &Arc<Spawner> {
        &self.spawner
    }

    #[doc(hidden)]
    pub fn sessions(&self) -> &Arc<Sessions> {
        self.spawner.sessions()
    }

    /// Resolves when the link to the hub (or the stdout sink) ends, which happens only when
    /// the node fails.
    pub async fn finished(&mut self) {
        let _ = (&mut self.link).await;
    }

    /// Ends the sessions it spawned (their input closes; those still running after the grace
    /// period are killed), then its tasks. Their transcripts stay in the state directory, so
    /// a node started again on it can resume them.
    pub async fn stop(self) {
        if let Some(queue) = &self.queue {
            queue.stops().await;
        }
        self.spawner.end_all().await;
        // The sessions' ends reach the hub before the link goes, when it is up.
        tokio::time::sleep(Duration::from_millis(200)).await;
        self.link.abort();
        for t in self.tasks {
            t.abort();
        }
        // What the hub acked of each transcript, for the next start.
        self.outbox.save();
    }
}

/// The state directories that nodes of this process have, as its own locks do not keep it out.
static TAKEN: Mutex<BTreeSet<PathBuf>> = Mutex::new(BTreeSet::new());

/// A state directory's lock, for as long as it is there.
struct Lock {
    state: PathBuf,
    file: Option<std::fs::File>,
}

impl Drop for Lock {
    fn drop(&mut self) {
        // First: closing it later would undo the lock of the next one here.
        drop(self.file.take());
        TAKEN.lock().unwrap().remove(&self.state);
    }
}

/// Whether this process has the lock of an open file now.
fn take(file: std::os::fd::RawFd) -> bool {
    // SAFETY: all zeroes is a lock of the whole file, which fcntl reads.
    unsafe {
        let mut whole: libc::flock = std::mem::zeroed();
        (whole.l_type, whole.l_whence) = (libc::F_WRLCK as _, libc::SEEK_SET as _);
        libc::fcntl(file, libc::F_SETLK, &whole) == 0
    }
}

/// Takes the state directory's lock.
///
/// The lock is the process's (`fcntl`) and not the open file's (`flock`): that one a node which was killed while it
/// started a session left to the child it had forked, for as long as that was not the session's program yet, and the
/// next node was refused.
async fn lock(state: &Path) -> Result<Lock> {
    use std::os::fd::AsRawFd;
    let another = || format!("{}: another node runs on this state directory; give this one its own", state.display());
    let state = state.canonicalize().with_context(|| format!("finding {}", state.display()))?;
    let path = state.join("node.lock");
    let deadline = tokio::time::Instant::now() + Duration::from_millis(500);
    // One that is stopping may take a moment.
    while !TAKEN.lock().unwrap().insert(state.clone()) {
        if tokio::time::Instant::now() >= deadline {
            bail!(another());
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    let mut lock = Lock { state, file: None };
    let file = std::fs::OpenOptions::new().create(true).truncate(false).write(true).open(&path);
    let file = lock.file.insert(file.with_context(|| format!("opening {}", path.display()))?);
    while !take(file.as_raw_fd()) {
        if tokio::time::Instant::now() >= deadline {
            bail!(another());
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    Ok(lock)
}

/// Asks for the harnesses that have a program of their own, which nothing waits for: a login shell may hang, and a machine that
/// has just started is slow. The hub is told of each that is found, then or later, and what its sessions wrote is read. Those that
/// are not there may be installed while the node runs, and are asked for again: what is not offered nobody would ask to start.
async fn offers(sessions: Arc<Sessions>, spawner: Arc<Spawner>, every: Duration) {
    let (mut answered, asking) = (sessions.answered(), sessions.clone());
    let mut offered = sessions.harnesses();
    let answers = async {
        let mut first = true;
        while answered.changed().await.is_ok() {
            let now = sessions.harnesses();
            let more = now != offered;
            if more {
                offered.clone_from(&now);
                sessions.outbox().harnesses(now).await;
            }
            if more || std::mem::take(&mut first) {
                sessions.catch_up_again(spawner.boxed_dirs());
            }
        }
    };
    let asks = async {
        asking.ask_all(true).await;
        loop {
            tokio::time::sleep(every).await;
            asking.ask_all(false).await;
        }
    };
    tokio::join!(asks, answers);
}

/// Makes an embedded node's Claude config directory: the user's files it was told to link,
/// and its hooks in `settings.json`, so a session started there reaches this node and no
/// other. A `settings.json` linked from the user's is left alone.
fn prepare_claude_dir(dir: &Path, user_claude: &Path, files: &[String], hooks: &serde_json::Value) -> Result<()> {
    std::fs::create_dir_all(dir).with_context(|| format!("creating {}", dir.display()))?;
    for f in files {
        let (from, to) = (user_claude.join(f), dir.join(f));
        if from.exists() && std::fs::symlink_metadata(&to).is_err() {
            std::os::unix::fs::symlink(&from, &to).with_context(|| format!("linking {}", to.display()))?;
        }
    }
    let settings = dir.join("settings.json");
    if std::fs::symlink_metadata(&settings).is_ok_and(|m| m.file_type().is_symlink()) {
        tracing::warn!(path = %settings.display(), "settings.json is linked from the user's; the node's hooks reach its sessions by --settings only");
        return Ok(());
    }
    std::fs::write(&settings, serde_json::to_string_pretty(hooks)?)
        .with_context(|| format!("writing {}", settings.display()))
}

/// Joins the hub's tailnet, again every 30 s until it works: the auth key may arrive after
/// the node starts (on macOS nothing orders the node's launchd agent after agenix's). Until
/// then the link retries; a tailnet that cannot be joined costs the link, not the node
/// (ADR-0044). Once the tailnet logs the identity out, it is joined again as soon as there is a
/// key to do it with.
#[cfg(feature = "tailnet")]
pub(crate) async fn join_tailnet(hub: HubAddr, opts: saarthi_tailnet::Options) {
    let mut last = None::<String>;
    loop {
        match saarthi_tailnet::Tailnet::start(opts.clone()).await {
            Ok(t) => {
                last = None;
                hub.tailnet_up(t.clone());
                t.logged_out().await;
                tracing::error!(
                    "the hub's tailnet has logged this node out; it joins again with the auth key, once there is one"
                );
                while !opts.authkey.as_ref().is_some_and(AuthKey::is_there) {
                    tokio::time::sleep(TAILNET_RETRY).await;
                }
                hub.tailnet_down();
                t.leave().await;
            }
            Err(e) => {
                let e = format!("{e:#}");
                if last.as_ref() != Some(&e) {
                    tracing::error!(error = %e, "the hub's tailnet could not be joined; trying again every 30 s");
                    last = Some(e);
                }
                tokio::time::sleep(TAILNET_RETRY).await;
            }
        }
    }
}

/// The keep-awake switch and whether the machine is held, when it can be held at all.
type Awake = Option<(Arc<AtomicBool>, awake::Held)>;

async fn keep_awake_parts(
    sessions: &Arc<Sessions>,
    pending: Arc<Pending>,
    enabled: &Arc<AtomicBool>,
    every: Duration,
    outbox: &Outbox,
    tasks: &mut Vec<JoinHandle<()>>,
) -> Awake {
    let hold = awake::Hold::detect().await?;
    let held: awake::Held = Arc::new(AtomicBool::new(false));
    tasks.push(tokio::spawn(awake::keep(
        hold,
        sessions.clone(),
        pending,
        enabled.clone(),
        held.clone(),
        every.max(Duration::from_secs(1)),
        Some(outbox.clone()),
    )));
    Some((enabled.clone(), held))
}

async fn sample_health(home: PathBuf, cached: Option<PathBuf>, every: Duration, awake: Awake, outbox: Outbox) {
    let mut sampler = health::Sampler::new(home, cached);
    let mut tick = tokio::time::interval(every);
    // The first tick is immediate; skip it so CPU usage has an interval to measure.
    tick.tick().await;
    loop {
        tick.tick().await;
        let mut sample = tokio::task::block_in_place(|| sampler.sample());
        let flag = |b: &AtomicBool| if b.load(Ordering::Relaxed) { 1.0 } else { 0.0 };
        // Only where the machine can be held up: a client shows the switch when the metric
        // is there, so a node that cannot hold offers none.
        if let Some((enabled, held)) = &awake {
            sample.metrics.push(saarthi_proto::event::v1::Metric { name: "node.keep_awake".into(), value: flag(held) });
            sample.metrics.push(saarthi_proto::event::v1::Metric {
                name: "node.keep_awake_enabled".into(),
                value: flag(enabled),
            });
        }
        outbox.health(sample).await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn options(state: &Path) -> Options {
        let mut o = Options::new("t", state.to_path_buf());
        o.claude = "no claude here".into();
        o.tuning.user_claude = state.join("no-user-claude");
        o
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_state_directory_holds_one_node() {
        let dir = tempfile::tempdir().unwrap();
        let state = dir.path().join("s");
        let first = Node::start(options(&state)).await.unwrap();
        let second = Node::start(options(&state)).await.err().expect("refused");
        assert!(format!("{second:#}").contains("another node runs on this state directory"), "{second:#}");
        let other = Node::start(options(&dir.path().join("t"))).await.unwrap();
        assert_ne!(first.hook_addr(), other.hook_addr());
        first.stop().await;
        // Free again once the first has stopped.
        Node::start(options(&state)).await.unwrap().stop().await;
        other.stop().await;
    }

    /// What waits for the hub there has what was said in it.
    #[tokio::test(flavor = "multi_thread")]
    async fn a_state_directory_is_its_users_alone() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        let mode = |d: &Path| std::fs::metadata(d).unwrap().permissions().mode() & 0o777;
        let state = dir.path().join("s");
        Node::start(options(&state)).await.unwrap().stop().await;
        assert_eq!(mode(&state), 0o700);
        // The machine's own of before too; an app's that was there is as the app has it.
        #[cfg(feature = "daemon")]
        for (machine, is) in [(Some(crate::machine::Machine::of(dir.path())), 0o700), (None, 0o755)] {
            std::fs::set_permissions(&state, PermissionsExt::from_mode(0o755)).unwrap();
            Node::start(Options { machine, ..options(&state) }).await.unwrap().stop().await;
            assert_eq!(mode(&state), is);
        }
    }

    /// One that was killed while it started a session leaves a copy of itself that has not become the session's program
    /// yet, and may not for long: it has all that the node had open, and not its place.
    #[tokio::test(flavor = "multi_thread")]
    async fn a_node_s_place_is_not_held_by_what_it_was_starting() {
        use std::os::unix::process::CommandExt;
        let dir = tempfile::tempdir().unwrap();
        let first = lock(dir.path()).await.unwrap();
        let file = std::os::fd::AsRawFd::as_raw_fd(first.file.as_ref().unwrap());
        let starting = std::thread::spawn(move || {
            let mut slow = std::process::Command::new("true");
            let and_sleep = move || {
                // Another process does not get it meanwhile, though it has the file open.
                if take(file) {
                    return Err(std::io::Error::other("taken"));
                }
                unsafe { libc::sleep(3) };
                Ok(())
            };
            // SAFETY: two system calls alone, between fork and exec.
            unsafe { slow.pre_exec(and_sleep) };
            slow.status().unwrap()
        });
        tokio::time::sleep(Duration::from_millis(500)).await;
        drop(first);
        lock(dir.path()).await.unwrap();
        assert!(!starting.is_finished());
        assert!(starting.join().unwrap().success());
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_state_directory_too_long_for_its_sockets_is_refused() {
        let dir = tempfile::tempdir().unwrap();
        let state = dir.path().join("x".repeat(90));
        let e = Node::start(options(&state)).await.err().expect("refused");
        assert!(format!("{e:#}").contains("choose a shorter state directory"), "{e:#}");
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn an_embedded_node_keeps_its_sessions_in_a_claude_dir_of_its_own() {
        let dir = tempfile::tempdir().unwrap();
        let user = dir.path().join("user-claude");
        std::fs::create_dir_all(&user).unwrap();
        std::fs::write(user.join("CLAUDE.md"), "be kind").unwrap();
        let state = dir.path().join("s");
        let mut o = options(&state);
        o.tuning.user_claude = user.clone();
        o.claude_files = vec!["CLAUDE.md".into(), "skills".into()];
        let node = Node::start(o).await.unwrap();
        assert_eq!(node.claude_dir(), state.join("claude"));
        assert_eq!(std::fs::read_link(state.join("claude/CLAUDE.md")).unwrap(), user.join("CLAUDE.md"));
        // Missing in the user's dir, so not linked.
        assert!(std::fs::symlink_metadata(state.join("claude/skills")).is_err());
        let settings = std::fs::read_to_string(state.join("claude/settings.json")).unwrap();
        assert!(settings.contains(&format!("http://{}/hook", node.hook_addr())), "{settings}");
        node.stop().await;
    }
}
