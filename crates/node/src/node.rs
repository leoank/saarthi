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

use saarthi_harness::{Harness, pi::Pi};

use crate::containment::{self, Profiles, Told};
use crate::hub_client::HubClient;
use crate::link::{self, HubAddr};
use crate::outbox::Outbox;
use crate::pending::Pending;
use crate::services::Services;
use crate::sessions::Sessions;
use crate::spawner::{self, Contained, Spawner};
#[cfg(feature = "daemon")]
use crate::usage;
use crate::wrapper::Wrappers;
use crate::{awake, health, hooks, registry, sink};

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

/// What only the machine's node does (ADR-0080): one per user per machine.
pub struct Machine {
    /// The user's home, for the health sample's disk.
    pub home: PathBuf,
    /// The user's Claude config directory, whose session registry it scans.
    pub claude_dir: PathBuf,
    /// Claude Code's global state file, whose cached usage goes with health when the usage
    /// endpoint is not polled.
    pub claude_json: PathBuf,
    pub registry_every: Duration,
    /// The socket `saarthi run` wrappers connect to.
    pub wrapper_socket: PathBuf,
    /// Whether clients may open a shell here (ADR-0054), kept by the holder on `shells`.
    pub terminal: bool,
    pub shells_socket: PathBuf,
    /// Poll the account's usage endpoint (ADR-0030).
    #[cfg(feature = "daemon")]
    pub usage: Option<Usage>,
}

#[cfg(feature = "daemon")]
pub struct Usage {
    pub store: usage::Store,
    pub url: String,
    pub every: Duration,
}

/// What a node is built from. [`Options::new`] gives an embedded node's defaults.
pub struct Options {
    /// The hub to link to; `None` writes every event to stdout as JSON lines, unless there is an `identity`.
    pub hub: Option<Hub>,
    /// With no `hub`: the file where the machine's identity is or will be, which names one (ADR-0109). Until it is there the
    /// events go to stdout too, and wait.
    pub identity: Option<PathBuf>,
    /// The name it registers under; the hub keys nodes by token, not by name.
    pub name: String,
    /// Where everything the node binds or writes lives unless given below. Two nodes may
    /// not share one.
    pub state_dir: PathBuf,
    /// The hook endpoint; port 0 takes a free one.
    pub hook_addr: SocketAddr,
    /// The claude binary, resolved by the login shell `shell`.
    pub claude: String,
    /// The same of Pi, which the machine's node runs sessions of where it is. None unless it is said.
    pub pi: String,
    pub shell: PathBuf,
    /// Directories clients may spawn sessions under (ADR-0034); none turns spawning off.
    pub spawn_roots: Vec<PathBuf>,
    pub profiles: Profiles,
    pub services: Services,
    /// The user's Claude config directory, which `claude_files` and the profiles' Claude
    /// files are linked from.
    pub user_claude: PathBuf,
    /// Entries of `user_claude` linked into an embedded node's own config directory, such
    /// as `CLAUDE.md` or `skills` (as a profile's, ADR-0038).
    pub claude_files: Vec<String>,
    /// The `saarthi-node` program, by which ssh reaches a list's hosts from a sandbox.
    pub reach: Option<PathBuf>,
    /// Files that hold a token of the node's, which no sandbox may have.
    pub tokens: Vec<PathBuf>,
    /// Working directories whose sessions are not tracked (ADR-0028).
    pub ignore_cwd: Vec<glob::Pattern>,
    pub transcript_poll: Duration,
    pub health_every: Duration,
    /// How long a permission dialog waits for the hub, for a bare session and one under
    /// `saarthi run`.
    pub hold: Duration,
    pub wrapped_hold: Duration,
    /// Unacked events kept while the hub is unreachable.
    pub buffer_events: usize,
    /// Keep the machine awake while a session is busy, at start (ADR-0031).
    pub keep_awake: bool,
    /// Ask the sessions the node starts for a suggested next prompt after each turn, as
    /// Claude Code's terminal suggests one (EXP-20261209-krtvaq): one more request per turn.
    pub prompt_suggestions: bool,
    /// The daemon's parts; `None` for an embedded node.
    pub machine: Option<Machine>,
}

impl Options {
    /// An embedded node with nothing to spawn under yet. `user_claude` is `~/.claude` when
    /// `$HOME` is set.
    pub fn new(name: impl Into<String>, state_dir: PathBuf) -> Self {
        let home = std::env::var_os("HOME").map(PathBuf::from).unwrap_or_default();
        Self {
            hub: None,
            identity: None,
            name: name.into(),
            state_dir,
            hook_addr: SocketAddr::from(([127, 0, 0, 1], 0)),
            claude: "claude".into(),
            pi: String::new(),
            shell: spawner::login_shell(),
            spawn_roots: Vec::new(),
            profiles: Profiles::default(),
            services: Services::default(),
            user_claude: home.join(".claude"),
            claude_files: Vec::new(),
            reach: None,
            tokens: Vec::new(),
            ignore_cwd: Vec::new(),
            transcript_poll: Duration::from_millis(500),
            health_every: Duration::from_secs(30),
            hold: Duration::from_secs(120),
            wrapped_hold: Duration::from_secs(540),
            buffer_events: 200_000,
            keep_awake: false,
            prompt_suggestions: true,
            machine: None,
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
        std::fs::create_dir_all(state).with_context(|| format!("creating {}", state.display()))?;
        let lock = lock(state).await?;
        let own = opts.machine.is_none();
        let api_dir = own.then(|| state.join("api"));
        if let Some(dir) = &api_dir {
            crate::sockets::fits(&dir.join(crate::claude_api::socket_name()))?;
        }

        let claude_dir = match &opts.machine {
            Some(m) => m.claude_dir.clone(),
            None => state.join("claude"),
        };
        // `~/.local/state/saarthi/uploads` for the daemon on its default state directory.
        let uploads = state.join("uploads");

        let (outbox, rx) = Outbox::new(1024);
        // How far the hub has each transcript, so a restart resends only what it lacks (item 20).
        outbox.remember_in(state.join("transcripts.json"));
        outbox.ids().remember_in(state.join("session-ids"));
        let mut sessions =
            Sessions::new(claude_dir.clone(), outbox.clone(), opts.transcript_poll, opts.ignore_cwd.clone());
        if let Some(m) = opts.machine.as_ref().filter(|_| !opts.pi.is_empty()) {
            let (shell, program, home) = (opts.shell.clone(), opts.pi.clone(), m.home.clone());
            // Where it was, for the next node to know its files by before it has answered.
            let kept = state.join("pi-directory");
            let was = std::fs::read_to_string(&kept).ok().map(PathBuf::from).filter(|d| d.is_absolute());
            let likely = was.unwrap_or_else(|| Pi.config(&home));
            let ask: crate::sessions::Ask = Box::new(move || {
                let (shell, program, home, kept) = (shell.clone(), program.clone(), home.clone(), kept.clone());
                Box::pin(async move {
                    let config = pi(&shell, &program, &home).await?;
                    if let Err(e) = std::fs::write(&kept, &*config.to_string_lossy()) {
                        tracing::warn!(file = %kept.display(), error = %e, "where Pi keeps its own is not kept");
                    }
                    Ok(config)
                })
            });
            sessions = sessions.and_harness(Arc::new(Pi), opts.pi.clone(), likely, ask);
        }
        let sessions = Arc::new(sessions);
        sessions.begun().remember_in(state.join("begun"));
        sessions.tell_begun().await;
        // Background shells as the transcripts show them, applied to their sessions.
        tokio::spawn(sessions.clone().follow_seen());
        let pending = Pending::new(outbox.clone());
        let asked = pending.clone();
        let of_the_machine = |file: PathBuf| {
            #[cfg(feature = "tailnet")]
            let (dir, name, joining) = (state.join("tailnet"), opts.name.clone(), Mutex::new(None::<JoinHandle<()>>));
            HubClient::of_the_machine(file, move |own| {
                #[cfg(feature = "tailnet")]
                {
                    // The identity of before leaves the tailnet with its task.
                    let mut joining = joining.lock().expect("not poisoned");
                    if let Some(before) = joining.take() {
                        before.abort();
                    }
                    if let Some(key) = &own.tailnet_key {
                        let addr = HubAddr::via_tailnet(&*own.hub);
                        let name = if own.name.is_empty() { &name } else { &own.name };
                        let opts = saarthi_tailnet::Options {
                            name: "hub".to_string(),
                            dir: dir.clone(),
                            hostname: format!("saarthi-{name}"),
                            authkey: Some(AuthKey::Value(key.clone())),
                            ephemeral: false,
                            give_up_after: None,
                        };
                        *joining = Some(tokio::spawn(join_tailnet(addr.clone(), opts)));
                        return addr;
                    }
                }
                HubAddr::direct(&*own.hub)
            })
        };
        let joins = opts.hub.is_none();
        let hub = match &opts.hub {
            Some(h) if crate::hub_client::is_an_apps(&h.token) => {
                Some(HubClient::called(h.addr.clone(), h.token.clone(), Some(opts.name.clone())))
            }
            Some(h) => Some(HubClient::new(h.addr.clone(), h.token.clone())),
            None => opts.identity.clone().map(of_the_machine),
        };
        let wrappers = Wrappers::new(sessions.clone(), pending.clone(), hub.clone());
        // Account switches of wrapped sessions, kept across a restart of this node.
        wrappers.remember_switches_in(state.join("switched-accounts.json")).await;
        let mut tasks = Vec::new();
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
            prepare_claude_dir(&claude_dir, &opts.user_claude, &opts.claude_files, &hooks_block)?;
        } else if let Err(e) = crate::claude_api::make_host_socket_dir() {
            tracing::warn!(error = %e, "the Claude API sockets' directory could not be made");
        }
        // Without what a node that was killed left there: the lock says that no other has it. It is made now, so that a
        // sandbox can be denied it.
        let lent = state.join("lent");
        let _ = std::fs::remove_dir_all(&lent);
        crate::sockets::private_dir(&lent).with_context(|| format!("making {}", lent.display()))?;
        let home = std::env::var_os("HOME").map(PathBuf::from).unwrap_or_default();
        let machine = opts.machine.iter().flat_map(|m| [m.wrapper_socket.clone(), m.shells_socket.clone()]);
        let told = Told {
            state_dir: state.clone(),
            home,
            sockets: machine.chain(services.sockets()).collect(),
            files: opts.tokens.iter().chain(&opts.identity).cloned().collect(),
            harness: vec![opts.user_claude.clone()],
        };
        let contained = Contained {
            hooks: Some(hooks::socket_settings(&hooks::curl(), HOOK_TIMEOUT_SECS)),
            user_claude: opts.user_claude.clone(),
            // The shell holder starts any program, the wrappers' socket would let a sandbox pose as `saarthi run`, the
            // proxies of host and terminal sessions spend the hub's tokens (ADR-0051), the local services answer the
            // owner (ADR-0052), and what sessions are lent is another's secret.
            kept: containment::kept(&told, &opts.profiles),
            profiles: opts.profiles,
            own_claude: own.then(|| claude_dir.clone()),
            api_dir,
            lent,
            state_dir: state.clone(),
            reach: opts.reach.clone(),
        };
        // The hooks block `saarthi-node hooks` prints by default, so it matches the user's own
        // and Claude Code asks each hook once (EXP-20261106-qt94y4).
        let spawner = Spawner::new(
            opts.claude.clone(),
            opts.shell.clone(),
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
        let keep_awake = Arc::new(AtomicBool::new(opts.keep_awake));

        // The sessions running now, read before the hub link starts: the hub ends any
        // session it has as live that the registration does not report.
        if opts.machine.is_some() {
            sessions.apply_registry(&scan_registry(&sessions).await).await;
        }
        let at_the_hub = hub.clone();
        let mut hold = None;
        let mut asking = None;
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
                    buffer_cap: opts.buffer_events,
                    unacked: Some(state.join("unacked")),
                    asked: Some(state.join("asked")),
                    terminal: opts.machine.as_ref().and_then(|m| m.terminal.then(String::new)),
                    shells: match &opts.machine {
                        Some(m) => m.shells_socket.clone(),
                        None => state.join("shells.sock"),
                    },
                };
                hold = Some(hooks::Hold {
                    pending: pending.clone(),
                    duration: opts.hold,
                    wrapped_duration: opts.wrapped_hold,
                    upload_roots: vec![uploads.clone()],
                });
                spawner.hold_gates(pending.clone(), opts.wrapped_hold);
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

        tasks.push(tokio::spawn(offers(sessions.clone(), spawner.clone())));
        spawner.take_hooks(hooks::Hooks::new(outbox.clone(), sessions.clone(), hold.clone()));
        tracing::info!(name = %opts.name, addr = %hook_addr, claude_dir = %claude_dir.display(), "node serving");
        let mut app = hooks::router(outbox.clone(), sessions.clone(), hold);
        if let Some((questions, pending)) = asking {
            app = app.merge(crate::questions::router(questions, pending));
        }
        tasks.push(tokio::spawn(async move {
            let _ = axum::serve(listener, app).await;
        }));
        let (home, mut cached_usage, awake_every) = match &opts.machine {
            Some(m) => (m.home.clone(), None, m.registry_every),
            None => (state.clone(), None, Duration::from_secs(2)),
        };
        if let Some(m) = opts.machine {
            let scan = sessions.clone();
            let every = m.registry_every;
            tasks.push(tokio::spawn(async move {
                let mut tick = tokio::time::interval(every);
                // The first scan ran before the link started.
                tick.tick().await;
                loop {
                    tick.tick().await;
                    scan.apply_registry(&scan_registry(&scan).await).await;
                }
            }));
            // With the usage polled the poller reports the same metrics live; Claude
            // Code's cached value, written only by /usage, would interleave hours-old
            // numbers with them.
            cached_usage = Some(m.claude_json);
            #[cfg(feature = "daemon")]
            if let Some(u) = m.usage {
                cached_usage = None;
                tasks.push(tokio::spawn(poll_usage(u, outbox.clone())));
            }
        }
        let sweeping = spawner.clone();
        tasks.push(tokio::spawn(async move {
            let mut day = tokio::time::interval(Duration::from_secs(24 * 60 * 60));
            loop {
                day.tick().await;
                sweeping.sweep(std::time::SystemTime::now() - containment::KEPT_FOR).await;
            }
        }));
        let awake = keep_awake_parts(&sessions, asked, &keep_awake, awake_every, &outbox, &mut tasks).await;
        tasks.push(tokio::spawn(sample_health(home, cached_usage, opts.health_every, awake, outbox.clone())));

        Ok(Node { hook_addr, claude_dir, spawner, link, tasks, outbox: outbox.clone(), hub: at_the_hub, _lock: lock })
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
/// has just started is slow. The hub is told of each that is found, then or later, and what its sessions wrote is read.
async fn offers(sessions: Arc<Sessions>, spawner: Arc<Spawner>) {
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
    tokio::join!(asking.ask_all(), answers);
}

/// How long Pi may take to say its version before it is asked anew.
const PI_WAIT: Duration = Duration::from_secs(5 * 60);

/// Where the user's Pi keeps its own, asked of their login shell, or why no sessions of it are run.
async fn pi(shell: &Path, program: &str, home: &Path) -> Result<PathBuf, String> {
    const ASK: &str = r#"printf '\nsaarthi:%s\n' "$("$0" --version)" "$PI_CODING_AGENT_DIR""#;
    let mut asking = tokio::process::Command::new(shell);
    // As a session of it is started.
    crate::containment::as_in_a_terminal(&mut asking).args(["-l", "-c", ASK, program]).env("PI_OFFLINE", "1");
    asking.stdin(std::process::Stdio::null()).kill_on_drop(true);
    let said = loop {
        match tokio::time::timeout(PI_WAIT, asking.output()).await {
            Ok(said) => break said.map_err(|e| e.to_string())?,
            Err(_) => tracing::warn!("{program} has not said its version in {} s: it is asked anew", PI_WAIT.as_secs()),
        }
    };
    let said = String::from_utf8_lossy(&said.stdout).into_owned();
    let mut said = said.lines().filter_map(|l| l.strip_prefix("saarthi:"));
    let version = said.next().filter(|v| !v.is_empty()).ok_or(format!("there is no {program}"))?;
    let mut parts = version.trim_start_matches('v').split('.').map_while(|p| p.parse::<u32>().ok());
    if (parts.next().unwrap_or(0), parts.next().unwrap_or(0)) < saarthi_harness::pi::SINCE {
        let (major, minor) = saarthi_harness::pi::SINCE;
        return Err(format!("{program} is {version}, and it takes {major}.{minor} or a later one"));
    }
    let dir = said.next().filter(|d| Path::new(d).is_absolute()).map(PathBuf::from);
    Ok(dir.unwrap_or_else(|| Pi.config(home)))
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
async fn join_tailnet(hub: HubAddr, opts: saarthi_tailnet::Options) {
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

/// The sessions the harness lists as running on the host. One in a sandbox is this node's own child, and is known by that:
/// the pid that it lists is the one it has inside, where it may have a namespace for them, and outside another process's
/// ([[EXP-20261225-bey1ps]]).
async fn scan_registry(sessions: &Sessions) -> Vec<registry::Record> {
    let (harness, dir) = (sessions.harness().clone(), sessions.claude_dir().to_path_buf());
    tokio::task::spawn_blocking(move || registry::running(&*harness, &dir, None)).await.unwrap_or_default()
}

#[cfg(feature = "daemon")]
async fn poll_usage(u: Usage, outbox: Outbox) {
    let client = reqwest::Client::new();
    let mut wait = u.every;
    loop {
        match usage::poll(&client, &u.store, &u.url).await {
            Ok(sample) => {
                outbox.health(sample).await;
                wait = u.every;
            }
            Err(e) => match e.downcast_ref::<usage::TooMany>() {
                Some(usage::TooMany(after)) => {
                    wait = usage::backoff(u.every, wait, *after);
                    tracing::warn!(wait_s = wait.as_secs(), "usage endpoint refused, too many requests; backing off");
                }
                None => tracing::warn!(error = %format!("{e:#}"), "usage poll failed"),
            },
        }
        tokio::time::sleep(wait).await;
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
        o.user_claude = state.join("no-user-claude");
        o.claude = "no claude here".into();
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
        o.user_claude = user.clone();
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
