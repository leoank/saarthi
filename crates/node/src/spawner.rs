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

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::Arc;
use std::time::Duration;

use saarthi_harness::claude::LAUNCH_MODES;
use saarthi_harness::fact::{Body, Fact, Mark, Reason};
use saarthi_harness::{Answer, Control, Driver, Gate, Launch as How, Place, Restore, Signal};
use saarthi_proto::event::v1::{LaunchProfile, SessionStatus};
use saarthi_proto::node::v1::ClaudeToken;
use serde_json::Value;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::sync::{Mutex, mpsc, oneshot};

use crate::containment::{self, Child, Proc, Profile, Profiles};
use crate::pending::Pending;
use crate::sessions::Sessions;
use crate::transcript::Read;

/// A usage probe's one turn (ADR-0043): as short as a model turn gets.
const PROBE_PROMPT: &str = "Reply with the single word ok.";

/// How long a usage probe may take before it is given up.
const PROBE_TIMEOUT: Duration = Duration::from_secs(90);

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
    procs: Mutex<HashMap<String, Process>>,
    /// The token name each running session under one of the hub's tokens sends its API
    /// requests under, by id, which a switch changes (ADR-0086).
    accounts: Mutex<HashMap<String, crate::claude_api::AccountName>>,
    /// The hub, through which a session under one of its tokens reaches the Claude API
    /// (ADR-0051); set when the node links to a hub.
    hub_api: std::sync::OnceLock<Arc<crate::claude_api::HubApi>>,
    /// The question tool its sessions are given (ADR-0061).
    questions: Arc<crate::questions::Questions>,
    /// Requests waiting for their reply, by session and the name the driver gave ([`Self::ask`]).
    answers: Mutex<HashMap<(String, String), oneshot::Sender<Replied>>>,
    /// Where a tool call a stream asks about is held, and for how long.
    gates: std::sync::OnceLock<(Arc<Pending>, Duration)>,
    /// Whether its sessions suggest the next prompt after each turn (EXP-20261209-krtvaq).
    suggest: std::sync::atomic::AtomicBool,
}

/// What a request to a session came to, or why it was refused.
type Replied = Result<Answer, String>;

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
    /// Paths the node keeps from every sandbox, such as the wrappers' socket.
    pub deny: Vec<PathBuf>,
    /// The Claude config directory sessions on the host run in, an embedded node's own
    /// (ADR-0080); `None` leaves them the user's. It has no login, so every session in it
    /// runs under one of the hub's tokens.
    pub own_claude: Option<PathBuf>,
    /// Where the Claude API proxies of sessions on the host listen; `None` for the per-user
    /// [`crate::claude_api::host_socket_dir`].
    pub api_dir: Option<PathBuf>,
}

/// A spawn root as a canonical directory, created when missing; None, logged, when it
/// cannot be made or is not a directory.
fn resolve_root(root: &Path) -> Option<PathBuf> {
    if !root.exists() {
        match std::fs::create_dir_all(root) {
            Ok(()) => tracing::info!(root = %root.display(), "created a missing spawn root"),
            Err(e) => {
                tracing::error!(root = %root.display(), error = %e, "spawn root left out: cannot create it");
                return None;
            }
        }
    }
    match root.canonicalize() {
        Ok(dir) if dir.is_dir() => Some(dir),
        Ok(_) => {
            tracing::error!(root = %root.display(), "spawn root left out: not a directory");
            None
        }
        Err(e) => {
            tracing::error!(root = %root.display(), error = %e, "spawn root left out");
            None
        }
    }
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
    ) -> Arc<Self> {
        let roots = roots.iter().filter_map(|r| resolve_root(r)).collect();
        Arc::new(Self {
            claude,
            shell,
            roots,
            hooks: hooks.map(|h| h.to_string()),
            contained,
            sessions,
            procs: Mutex::new(HashMap::new()),
            accounts: Mutex::new(HashMap::new()),
            answers: Mutex::new(HashMap::new()),
            suggest: std::sync::atomic::AtomicBool::new(true),
            hub_api: std::sync::OnceLock::new(),
            gates: std::sync::OnceLock::new(),
            questions: Default::default(),
        })
    }

    /// The question tool its sessions are given (ADR-0061); it works once it has a URL.
    pub fn questions(&self) -> Arc<crate::questions::Questions> {
        self.questions.clone()
    }

    /// Holds in `pending`, for at most `hold`, what a harness asks about in its stream.
    pub fn hold_gates(&self, pending: Arc<Pending>, hold: Duration) {
        let _ = self.gates.set((pending, hold));
    }

    /// The hub that relays the Claude API for sessions under its tokens.
    pub fn set_hub_api(&self, api: Arc<crate::claude_api::HubApi>) {
        let _ = self.hub_api.set(api);
    }

    /// Where the API requests of a session under the hub's token `name` go.
    fn via_hub(&self, name: &str) -> Result<crate::claude_api::Upstream, String> {
        let api =
            self.hub_api.get().ok_or_else(|| format!("this node has no hub to run under the {name} token through"))?;
        Ok(crate::claude_api::Upstream::Hub { api: api.clone(), name: name.to_string() })
    }

    pub fn profiles(&self) -> &Profiles {
        &self.contained.profiles
    }

    /// Claude's config directories of the sandboxed profiles, with their profiles' names,
    /// whose registries and transcripts the node watches beside its own.
    pub fn claude_dirs(&self) -> Vec<(String, PathBuf)> {
        self.contained.profiles.all().filter_map(|p| Some((p.name.clone(), p.claude_dir()?))).collect()
    }

    /// The launch profiles, as the node registers them for the app to offer.
    pub fn launch_profiles(&self) -> Vec<LaunchProfile> {
        self.contained
            .profiles
            .all()
            .map(|p| LaunchProfile {
                name: p.name.clone(),
                description: p.description.clone(),
                sandboxed: p.claude_dir().is_some(),
            })
            .collect()
    }

    pub fn roots(&self) -> Vec<String> {
        self.roots.iter().map(|r| r.to_string_lossy().into_owned()).collect()
    }

    /// The directory a session may be spawned in: a directory under a root, after `~` and
    /// symlinks are resolved. With `create`, the missing part of the path is made, once its
    /// nearest existing parent is known to be under a root and the rest is plain names.
    fn allowed(&self, cwd: &str, create: bool) -> Result<PathBuf, String> {
        if self.roots.is_empty() {
            return Err("spawning is off on this node: start it with --spawn-root".into());
        }
        let expanded = match cwd.strip_prefix("~/") {
            Some(rest) => std::env::var_os("HOME").map(|h| PathBuf::from(h).join(rest)).ok_or("HOME is not set")?,
            None => PathBuf::from(cwd),
        };
        if !expanded.is_absolute() {
            return Err(format!("{cwd} is not an absolute path"));
        }
        let base = expanded.ancestors().find(|a| a.exists()).ok_or_else(|| format!("{cwd}: no part of it exists"))?;
        let missing = expanded.strip_prefix(base).expect("an ancestor").to_path_buf();
        if !missing.as_os_str().is_empty() {
            if !create {
                return Err(format!("{cwd} does not exist"));
            }
            if !missing.components().all(|c| matches!(c, std::path::Component::Normal(_))) {
                return Err(format!("{cwd}: a directory to create may not contain . or .."));
            }
            let base = base.canonicalize().map_err(|e| format!("{cwd}: {e}"))?;
            if !self.roots.iter().any(|r| base.starts_with(r)) {
                return Err(format!("{cwd} is not under a spawn root of this node"));
            }
            std::fs::create_dir_all(base.join(&missing)).map_err(|e| format!("creating {cwd}: {e}"))?;
            tracing::info!(dir = %base.join(&missing).display(), "created a directory to spawn in");
        }
        let dir = expanded.canonicalize().map_err(|e| format!("{cwd}: {e}"))?;
        if !dir.is_dir() {
            return Err(format!("{cwd} is not a directory"));
        }
        if !self.roots.iter().any(|r| dir.starts_with(r)) {
            return Err(format!("{cwd} is not under a spawn root of this node"));
        }
        Ok(dir)
    }

    /// Starts a session with `id` in `cwd`, creating the directory first when `create` asks,
    /// and sends it its first prompt if there is one; without, it waits idle for a prompt.
    /// An empty `mode` leaves the permission mode to the user's settings; an empty
    /// `profile` runs it on the host.
    #[allow(clippy::too_many_arguments)]
    pub async fn spawn(
        self: &Arc<Self>,
        id: &str,
        cwd: &str,
        prompt: &str,
        model: &str,
        create: bool,
        mode: &str,
        profile: &str,
        claude_token: Option<&ClaudeToken>,
    ) -> Result<(), String> {
        if uuid::Uuid::parse_str(id).is_err() {
            return Err("the session id is not a UUID".into());
        }
        // Anything else is refused, so a client cannot pass other flags through it.
        if !mode.is_empty() && !LAUNCH_MODES.contains(&mode) {
            return Err(format!("{mode} is not a permission mode claude knows"));
        }
        let profile = self.contained.profiles.get(profile)?.cloned();
        let dir = self.allowed(cwd, create)?;
        self.start(id, &dir, prompt, model, mode, false, profile.as_ref(), claude_token).await
    }

    /// Continues the finished session `id` headless in its directory `cwd`, in place: the
    /// same id and transcript, its context kept (EXP-20261106-62st4b). Refused while the
    /// session runs, and when this node has no transcript of it there. It runs under the
    /// profile whose config directory holds its transcript, so a sandboxed session stays one.
    ///
    /// The hub names the last line it holds (`last_line_id`, ADR-0066): a transcript here that
    /// lacks it catches up from the hub's copy, or, when the two diverged, the session forks
    /// into a new one from the hub's copy, whose id comes back; this transcript is left as it
    /// was. Lines of two copies are never merged.
    #[allow(clippy::too_many_arguments)]
    pub async fn resume(
        self: &Arc<Self>,
        id: &str,
        cwd: &str,
        prompt: &str,
        model: &str,
        claude_token: Option<&ClaudeToken>,
        ran_in: &str,
        last_line_id: &str,
    ) -> Result<Option<String>, String> {
        if uuid::Uuid::parse_str(id).is_err() {
            return Err("the session id is not a UUID".into());
        }
        if self.sessions.is_live(id).await || self.procs.lock().await.contains_key(id) {
            return Err("the session is still running".into());
        }
        let dir = self.allowed(cwd, false)?;
        let has = |claude_dir: &Path| crate::sessions::transcript_path(claude_dir, &dir.to_string_lossy(), id).exists();
        let local = if has(self.sessions.claude_dir()) {
            Some(None)
        } else {
            self.contained.profiles.all().find(|p| p.claude_dir().is_some_and(|d| has(&d))).map(|p| Some(p.clone()))
        };
        let profile = match local {
            Some(profile) => {
                let claude_dir = profile
                    .as_ref()
                    .and_then(|p| p.claude_dir())
                    .unwrap_or_else(|| self.sessions.claude_dir().to_path_buf());
                if let Some(fork) = self.reconcile(id, &dir, &claude_dir, last_line_id).await? {
                    self.start(&fork, &dir, prompt, model, "", true, profile.as_ref(), claude_token).await?;
                    return Ok(Some(fork));
                }
                profile
            }
            None => self.restore(id, &dir, ran_in).await?,
        };
        self.start(id, &dir, prompt, model, "", true, profile.as_ref(), claude_token).await.map(|()| None)
    }

    /// This node's claude config directories: its own, then each sandboxed profile's.
    fn config_dirs(&self) -> impl Iterator<Item = PathBuf> {
        std::iter::once(self.sessions.claude_dir().to_path_buf()).chain(self.claude_dirs().into_iter().map(|(_, d)| d))
    }

    /// The transcript of session `id`, which ran in `cwd`, if this node has it.
    fn transcript_here(&self, cwd: &str, id: &str) -> Option<PathBuf> {
        self.config_dirs().map(|d| crate::sessions::transcript_path(&d, cwd, id)).find(|p| p.exists())
    }

    /// The project memory of the directory `cwd`, from the config directory a session there
    /// ran in: this node's own, else a sandboxed profile's that has one (ADR-0087).
    pub fn read_memory(&self, cwd: &str) -> Vec<saarthi_proto::node::v1::MemoryFile> {
        let (harness, root) = (self.sessions.harness(), crate::fork::memory_root(Path::new(cwd)));
        let Some(records) = harness.records() else { return Vec::new() };
        let dir = self.config_dirs().filter_map(|d| records.memory(&d, &root)).find(|d| d.is_dir());
        dir.map(|d| crate::fork::read_memory(&d)).unwrap_or_default()
    }

    /// The last line of session `id`'s transcript that the hub is sent, by its uuid, for a
    /// fork to wait for (ADR-0096); empty when this node has no transcript of it.
    pub fn last_line_id(&self, id: &str, cwd: &str) -> String {
        let last = |p: PathBuf| crate::transcript::last_kept(self.sessions.harness().records()?, &p).ok();
        self.transcript_here(cwd, id).and_then(last).unwrap_or_default()
    }

    /// Starts the new session `id` in `f.cwd`, forked from another session, here or on another
    /// node (ADR-0087, ADR-0096): the hub's copy of its conversation written as `id`'s
    /// transcript, moved to this place by its harness, the old project's memory
    /// added to this one's, then resumed on the host. Where the session itself ran, the lines
    /// are written as they are: claude keeps its thinking and its prompt cache only while nothing
    /// before them changed. Returns a note of what was carried.
    pub async fn fork(self: &Arc<Self>, id: &str, f: &saarthi_proto::node::v1::Fork) -> Result<String, String> {
        if uuid::Uuid::parse_str(id).is_err() || uuid::Uuid::parse_str(&f.from_session_id).is_err() {
            return Err("a session id is not a UUID".into());
        }
        let dir = self.allowed(&f.cwd, f.create)?;
        let claude_dir = self.sessions.claude_dir().to_path_buf();
        let path = crate::sessions::transcript_path(&claude_dir, &dir.to_string_lossy(), id);
        if path.exists() {
            return Err("a session with that id is already here".into());
        }
        let api = self.hub_api.get().ok_or("this node has no hub to fork from")?;
        let lines = api
            .transcript_of(&f.from_node_id, &f.from_session_id)
            .await
            .map_err(|e| format!("the hub's copy of the session did not come: {e}"))?;
        let harness = self.sessions.harness().clone();
        let records = harness.records().ok_or("its harness keeps no records to fork from")?;
        // The session's own transcript is only where it ran: this machine, this directory and
        // this config directory.
        let same_place = path.with_file_name(format!("{}.jsonl", f.from_session_id)).exists();
        let root = crate::fork::memory_root(&dir);
        let here = Place {
            machine: "here".into(),
            session: id.into(),
            cwd: dir.to_string_lossy().into_owned(),
            home: std::env::var("HOME").unwrap_or_default(),
            project: root.to_string_lossy().into_owned(),
        };
        let there = Place {
            machine: "there".into(),
            session: f.from_session_id.clone(),
            cwd: f.from_cwd.clone(),
            home: f.from_home.clone(),
            project: lines.iter().find_map(|l| records.project(l)).unwrap_or_default(),
        };
        let mut restore = records.restore(here.clone());
        restore.from(if same_place { &here } else { &there });
        let transcript = written(&mut *restore, &lines);
        if transcript.is_empty() {
            return Err("the hub holds no conversation of that session to fork".into());
        }
        let memory = records.memory(&claude_dir, &root);
        let write = async {
            if let Some(parent) = path.parent() {
                tokio::fs::create_dir_all(parent).await?;
            }
            tokio::fs::write(&path, transcript.as_bytes()).await
        };
        write.await.map_err(|e| format!("could not write the forked transcript {}: {e}", path.display()))?;
        let carried = match &memory {
            Some(memory) => crate::fork::add_memory(memory, &f.memory, |t| restore.text(t))
                .map_err(|e| format!("could not add the project's memory in {}: {e}", memory.display()))?,
            None => 0,
        };
        tracing::info!(session = %id, from = %f.from_session_id, cwd = %dir.display(), lines = transcript.lines().count(),
            memory = carried, "forked a session here");
        self.start(id, &dir, &f.prompt, &f.model, "", true, None, f.claude_token.as_ref()).await?;
        Ok(match (f.memory.len(), carried) {
            (0, _) => "forked; the old project had no memory to carry".into(),
            (n, 0) => format!("forked; the project here already had the {n} memory files"),
            (n, k) => format!("forked, with {k} of the old project's {n} memory files added here"),
        })
    }

    /// Brings this node's transcript of `id` level with the hub's before a resume (ADR-0066):
    /// nothing when it has the hub's last line; the hub's later lines appended when it is
    /// behind; when the copies diverged, the hub's copy written as a new session, whose id
    /// it returns.
    async fn reconcile(
        &self,
        id: &str,
        dir: &Path,
        claude_dir: &Path,
        last_line_id: &str,
    ) -> Result<Option<String>, String> {
        if last_line_id.is_empty() {
            return Ok(None);
        }
        let path = crate::sessions::transcript_path(claude_dir, &dir.to_string_lossy(), id);
        let local = tokio::fs::read_to_string(&path)
            .await
            .map_err(|e| format!("could not read the transcript {}: {e}", path.display()))?;
        let harness = self.sessions.harness().clone();
        let Some(records) = harness.records() else { return Ok(None) };
        if local.lines().any(|l| crate::transcript::is_record(records, l, last_line_id)) {
            return Ok(None);
        }
        let Some(api) = self.hub_api.get() else {
            return Ok(None);
        };
        let lines = api
            .session_transcript(id)
            .await
            .map_err(|e| format!("this node's transcript is behind the hub's, and the hub's did not come: {e}"))?;
        // Never written while a process has it open.
        if self.sessions.is_live(id).await || self.procs.lock().await.contains_key(id) {
            return Err("the session is running".into());
        }
        let last = crate::transcript::last_id(records, &local);
        match crate::transcript::catch_up(records, &lines, last.as_deref()) {
            crate::transcript::CatchUp::From(from) => {
                let mut more = String::new();
                for line in &lines[from..] {
                    more.push_str(line);
                    more.push('\n');
                }
                let mut text = local;
                if !text.is_empty() && !text.ends_with('\n') {
                    text.push('\n');
                }
                text.push_str(&more);
                tokio::fs::write(&path, text).await.map_err(|e| format!("could not catch the transcript up: {e}"))?;
                tracing::info!(session = %id, lines = lines.len() - from, "caught a transcript up with the hub's to resume");
                Ok(None)
            }
            crate::transcript::CatchUp::Fork => {
                let fork = uuid::Uuid::new_v4().to_string();
                let to = crate::sessions::transcript_path(claude_dir, &dir.to_string_lossy(), &fork);
                tokio::fs::write(&to, written(&mut *records.restore(Place::default()), &lines))
                    .await
                    .map_err(|e| format!("could not write the forked transcript {}: {e}", to.display()))?;
                tracing::info!(session = %id, %fork, "this node's transcript and the hub's diverged; resuming the hub's as a new session");
                Ok(Some(fork))
            }
        }
    }

    /// Writes the transcript of session `id` in `dir` from the hub's copy, for a node that
    /// no longer has it (wiped, or a fresh disk), where the launch profile it ran under keeps
    /// its transcripts; returns that profile, `None` for the host.
    async fn restore(&self, id: &str, dir: &Path, ran_in: &str) -> Result<Option<Profile>, String> {
        let profile = match ran_in {
            "" => None,
            name => match self.contained.profiles.all().find(|p| p.name == name) {
                Some(p) => Some(p.clone()),
                None => {
                    return Err(format!(
                        "the session ran under the launch profile {name}, which this node does not have"
                    ));
                }
            },
        };
        let claude_dir = match profile.as_ref().and_then(|p| p.claude_dir()) {
            Some(d) => d,
            None => self.sessions.claude_dir().to_path_buf(),
        };
        let api = self.hub_api.get().ok_or("this node has no transcript of the session, and no hub to ask for one")?;
        let lines = api
            .session_transcript(id)
            .await
            .map_err(|e| format!("this node has no transcript of the session, and the hub's did not come: {e}"))?;
        let harness = self.sessions.harness().clone();
        let records = harness.records().ok_or("its harness keeps no records to restore")?;
        let transcript = written(&mut *records.restore(Place::default()), &lines);
        if transcript.is_empty() {
            return Err("neither this node nor the hub has a transcript of the session".into());
        }
        let path = crate::sessions::transcript_path(&claude_dir, &dir.to_string_lossy(), id);
        let write = async {
            if let Some(parent) = path.parent() {
                tokio::fs::create_dir_all(parent).await?;
            }
            tokio::fs::write(&path, transcript.as_bytes()).await
        };
        write.await.map_err(|e| format!("could not write the restored transcript {}: {e}", path.display()))?;
        tracing::info!(session = %id, path = %path.display(), lines = transcript.lines().count(),
            "restored a transcript from the hub to resume");
        Ok(profile)
    }

    /// Starts the harness for session `id` in `dir`, as a new session or a resumed one, and sends
    /// the first prompt if there is one. Under one of the hub's tokens it holds a dummy, which wins
    /// over the machine's own login (EXP-20261111-q6sgt8), and its API requests go through the hub,
    /// which adds the token (ADR-0051).
    #[allow(clippy::too_many_arguments)]
    async fn start(
        self: &Arc<Self>,
        id: &str,
        dir: &Path,
        prompt: &str,
        model: &str,
        mode: &str,
        resume: bool,
        profile: Option<&Profile>,
        claude_token: Option<&ClaudeToken>,
    ) -> Result<(), String> {
        let harness = self.sessions.harness().clone();
        let hub = match claude_token.filter(|t| !t.name.is_empty()) {
            Some(t) => Some(self.via_hub(&t.name)?),
            None => None,
        };
        let contained = profile.filter(|p| p.claude_dir().is_some());
        if contained.is_none() && hub.is_none() && self.contained.own_claude.is_some() {
            return Err("this node runs its sessions only under the hub's Claude tokens: name one, or set the node's default at the hub".into());
        }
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
        let launch = How {
            id,
            cwd: &cwd,
            resume,
            model,
            mode,
            settings: hooks.as_deref(),
            ask: bearer.as_deref().and_then(|b| self.questions.tool(b)),
            proxied: hub.is_some(),
            suggest: self.suggests(),
        };
        let (invocation, mut driver) = (harness.invocation(&launch), harness.driver(&launch));
        let first = !prompt.trim().is_empty();
        let mut opening = driver.open();
        if first {
            opening.extend(driver.encode(Control::Prompt(prompt))?.lines);
        }
        let child = match contained {
            // Inside, claude is found on the profile's PATH; no login shell runs there.
            Some(p) => containment::spawn_seatbelt(
                p,
                hub,
                &self.claude,
                &invocation.args,
                dir,
                &self.contained.user_claude,
                &self.contained.deny,
            )?,
            None => self.host(&invocation, dir, hub)?,
        };
        let Child { pid, mut stdin, stdout, stderr, proc: mut child } = child;
        let profile_name = profile.map(|p| p.name.as_str()).unwrap_or("");
        let token_name = claude_token.map(|t| t.name.as_str()).unwrap_or("");
        tracing::info!(session = %id, pid, cwd = %dir.display(), profile = profile_name,
            claude_token = token_name, "spawned a session");
        let claude_dir =
            contained.and_then(Profile::claude_dir).unwrap_or_else(|| self.sessions.claude_dir().to_path_buf());

        let (tx, mut lines) = mpsc::channel::<String>(64);
        for line in opening {
            tx.send(line).await.expect("just made");
        }
        // Weak, so the input still closes when every other sender is gone.
        let control = tx.downgrade();
        let process = Process { input: tx, driver: Arc::new(std::sync::Mutex::new(driver)) };
        let driver = process.driver.clone();
        self.procs.lock().await.insert(id.to_string(), process);
        if let Some(account) = child.account() {
            self.accounts.lock().await.insert(id.to_string(), account);
        }
        self.sessions.add_spawned(id, pid, &dir.to_string_lossy(), &claude_dir, profile_name, token_name, first).await;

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
        let sid = id.to_string();
        tokio::spawn(async move {
            let mut err = BufReader::new(stderr).lines();
            while let Ok(Some(line)) = err.next_line().await {
                tracing::info!(session = %sid, "claude: {line}");
            }
        });
        let this = self.clone();
        let sid = id.to_string();
        tokio::spawn(async move {
            let mut out = BufReader::new(stdout).lines();
            let reader = async {
                while let Ok(Some(line)) = out.next_line().await {
                    let said = driver.lock().unwrap().decode(&line);
                    for signal in said {
                        match signal {
                            Signal::Fact(f) => this.sessions.take(&sid, f.body).await,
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
                                tokio::spawn(this.clone().gate(sid.clone(), gate));
                            }
                            // One that names its own sessions waits for v2's two ids.
                            Signal::Ready { .. } => {}
                        }
                    }
                }
            };
            let killer = async {
                if closed.await.is_ok() {
                    tokio::time::sleep(KILL_GRACE).await;
                    true
                } else {
                    false
                }
            };
            tokio::select! {
                _ = reader => {}
                true = killer => {
                    tracing::info!(session = %sid, "the session outlived its closed input; killing it");
                    child.kill(pid);
                }
            }
            let status = child.wait().await;
            tracing::info!(session = %sid, ?status, "spawned session exited");
            this.procs.lock().await.remove(&sid);
            this.accounts.lock().await.remove(&sid);
            this.answers.lock().await.retain(|(session, _), _| *session != sid);
            this.questions.forget(&sid).await;
            this.sessions.finish(&sid).await;
        });
        Ok(())
    }

    /// One throwaway turn under `claude_token`, for its account's quota windows (ADR-0043), on the
    /// harness's cheapest model: through the login shell in a fresh temporary directory, with
    /// an empty config directory there, so no settings, hooks or session of the node's see
    /// it; the directory is removed afterwards. Its request goes through the hub, as every
    /// session's under the hub's tokens (ADR-0051). Returns what the turn said of the windows as
    /// JSON. Only a node that runs headless sessions (spawn roots) takes probes.
    pub async fn probe(&self, claude_token: Option<&ClaudeToken>) -> Result<String, String> {
        let Some(token) = claude_token.filter(|t| !t.name.is_empty()) else {
            return Err("a usage probe needs a Claude token".into());
        };
        if self.roots.is_empty() {
            return Err("this node does not run headless sessions (no --spawn-root)".into());
        }
        let model = self.sessions.harness().probe_model().ok_or("this harness does not tell its account's windows")?;
        let state = std::env::temp_dir().join(format!("saarthi-probe-{}", uuid::Uuid::new_v4().simple()));
        let made = ["claude", "tmp", "work"].iter().try_for_each(|d| std::fs::create_dir_all(state.join(d)));
        let outcome = match made {
            Ok(()) => match self.via_hub(&token.name) {
                Ok(hub) => self.probe_in(hub, model, &state).await,
                Err(e) => Err(e),
            },
            Err(e) => Err(format!("making {}: {e}", state.display())),
        };
        let _ = std::fs::remove_dir_all(&state);
        outcome
    }

    async fn probe_in(&self, hub: crate::claude_api::Upstream, model: &str, state: &Path) -> Result<String, String> {
        let socket = self.api_socket().map_err(|e| format!("the probe's API socket: {e}"))?;
        let proxy = crate::claude_api::Proxy::start(&socket, hub)
            .map_err(|e| format!("starting the probe's Claude API proxy: {e}"))?;
        let (harness, work) = (self.sessions.harness(), state.join("work"));
        let (id, cwd) = (uuid::Uuid::new_v4().to_string(), work.to_string_lossy());
        let launch = How { id: &id, cwd: &cwd, model, ..Default::default() };
        let (invocation, mut driver) = (harness.invocation(&launch), harness.driver(&launch));
        let mut child = tokio::process::Command::new(&self.shell)
            .arg("-l")
            .arg("-c")
            .arg(r#"exec "$0" "$@""#)
            .arg(&self.claude)
            .args(invocation.args)
            .envs(invocation.env)
            .envs(harness.needs(state).env)
            .envs(harness.api_env(proxy.path()))
            .current_dir(&work)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .kill_on_drop(true)
            .spawn()
            .map_err(|e| format!("starting {}: {e}", self.shell.display()))?;
        let (mut stdin, stdout) = (child.stdin.take(), child.stdout.take().expect("piped"));
        let mut say = driver.open();
        say.extend(driver.encode(Control::Prompt(PROBE_PROMPT))?.lines);
        let (mut windows, mut failed) = (None, None);
        let mut lines = BufReader::new(stdout).lines();
        let mut until = tokio::time::Instant::now() + PROBE_TIMEOUT;
        loop {
            // One that is gone already has said what it had to on its output.
            for line in say.drain(..) {
                if let Some(input) = &mut stdin {
                    let _ = input.write_all((line + "\n").as_bytes()).await;
                }
            }
            let line = match tokio::time::timeout_at(until, lines.next_line()).await {
                Ok(Ok(Some(line))) => line,
                Err(_) if stdin.is_some() => return Err("the probe turn did not finish in time".into()),
                _ => break,
            };
            for signal in driver.decode(&line) {
                match signal {
                    Signal::Say(line) => say.push(line),
                    Signal::Fact(Fact { body: Body::Windows(w), .. }) => windows = Some(w.to_string()),
                    Signal::Fact(Fact { body: Body::Mark(Mark::End { reason, reply, .. }), .. }) => {
                        if reason != Reason::Done {
                            failed = Some(reply.unwrap_or_else(|| "the turn failed".into()));
                        }
                        // Its input closed, it says what is left and ends, or is killed.
                        stdin = None;
                        until = tokio::time::Instant::now() + KILL_GRACE;
                    }
                    _ => {}
                }
            }
        }
        match (windows, failed) {
            (Some(windows), _) => Ok(windows),
            (None, Some(why)) => Err(format!("the probe turn failed: {why}")),
            (None, None) => Err("the probe turn reported no rate limits".into()),
        }
    }

    /// Starts claude on the host through the user's login shell, for a terminal's PATH;
    /// under one of the hub's tokens with a dummy and a proxy to the hub, which the
    /// returned process holds.
    fn host(
        &self,
        invocation: &saarthi_harness::Invocation,
        dir: &Path,
        hub: Option<crate::claude_api::Upstream>,
    ) -> Result<Child, String> {
        let mut command = tokio::process::Command::new(&self.shell);
        command.envs(invocation.env.iter().map(|(k, v)| (k, v)));
        let proxy = match hub {
            Some(hub) => {
                let socket = self.api_socket().map_err(|e| format!("the session's API socket: {e}"))?;
                let proxy = crate::claude_api::Proxy::start(&socket, hub)
                    .map_err(|e| format!("starting the Claude API proxy: {e}"))?;
                command.envs(self.sessions.harness().api_env(proxy.path()));
                Some(proxy)
            }
            None => {
                // Not one the node itself was started with, nor a proxy it inherited.
                command.env_remove(saarthi_harness::claude::TOKEN);
                for name in self.sessions.harness().proxied(&|name| std::env::var(name).ok()) {
                    command.env_remove(name);
                }
                None
            }
        };
        if let Some(own) = &self.contained.own_claude {
            command.envs([self.sessions.harness().config_env(own)]);
        }
        let mut child = command
            .arg("-l")
            .arg("-c")
            .arg(r#"exec "$0" "$@""#)
            .arg(&self.claude)
            .args(&invocation.args)
            .current_dir(dir)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|e| format!("starting {}: {e}", self.shell.display()))?;
        Ok(Child {
            pid: child.id().unwrap_or_default(),
            stdin: Box::new(child.stdin.take().expect("piped")),
            stdout: Box::new(child.stdout.take().expect("piped")),
            stderr: Box::new(child.stderr.take().expect("piped")),
            proc: Proc::Host(child, proxy),
        })
    }

    /// A new socket path for a host session's Claude API proxy, in the node's API directory.
    fn api_socket(&self) -> std::io::Result<PathBuf> {
        match &self.contained.api_dir {
            Some(dir) => {
                use std::os::unix::fs::PermissionsExt;
                std::fs::create_dir_all(dir)?;
                std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o700))?;
                Ok(dir.join(crate::claude_api::socket_name()))
            }
            None => crate::claude_api::host_socket(),
        }
    }

    /// Says `control` to a session, in its harness's words; the name its reply will have, if any.
    async fn say(&self, id: &str, control: Control<'_>) -> Result<Option<String>, String> {
        let gone = || "the spawned session is not running".to_string();
        let process = self.procs.lock().await.get(id).cloned().ok_or_else(gone)?;
        let sent = process.driver.lock().unwrap().encode(control)?;
        for line in sent.lines {
            process.input.send(line).await.map_err(|_| gone())?;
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

    pub async fn prompt(&self, id: &str, text: &str) -> Result<(), String> {
        if text.trim().is_empty() {
            return Err("the prompt is empty".into());
        }
        self.sessions.set_suggestion(id, "").await;
        self.say(id, Control::Prompt(text)).await?;
        self.sessions.set_status(id, SessionStatus::Busy).await;
        Ok(())
    }

    /// Switches a running session's model and effort; the next reply is the new model's, at the new effort.
    pub async fn set_model(&self, id: &str, model: &str, effort: &str) -> Result<(), String> {
        self.say(id, Control::Model { model, effort }).await.map(|_| ())
    }

    /// Whether the sessions it starts suggest the next prompt (on unless the node says not).
    pub fn set_prompt_suggestions(&self, on: bool) {
        self.suggest.store(on, std::sync::atomic::Ordering::Relaxed);
    }

    fn suggests(&self) -> bool {
        self.suggest.load(std::sync::atomic::Ordering::Relaxed)
    }

    /// Asks something of a session and waits for its reply, or why the session refused it.
    async fn ask(&self, id: &str, control: Control<'_>) -> Result<Answer, String> {
        let gone = || "the spawned session is not running".to_string();
        let process = self.procs.lock().await.get(id).cloned().ok_or_else(gone)?;
        let sent = process.driver.lock().unwrap().encode(control)?;
        let Some(name) = sent.reply else { return Err("the session gives no answer to that".into()) };
        let (tx, rx) = oneshot::channel();
        // Before it is asked, as the reply may outrun this.
        let key = (id.to_string(), name);
        self.answers.lock().await.insert(key.clone(), tx);
        for line in sent.lines {
            if process.input.send(line).await.is_err() {
                self.answers.lock().await.remove(&key);
                return Err(gone());
            }
        }
        // Not kept while waiting: it would hold the session's input open.
        drop(process);
        match tokio::time::timeout(ASK_WAIT, rx).await {
            Ok(Ok(answer)) => answer,
            Ok(Err(_)) => Err("the spawned session ended".into()),
            Err(_) => {
                self.answers.lock().await.remove(&key);
                Err("the session did not answer".into())
            }
        }
    }

    /// Moves a running session to the hub's token `name` (ADR-0086): its proxy sends the next
    /// API request under it; claude, holding only the dummy, neither knows nor needs to
    /// ([[EXP-20261214-rkr4j5]]). Refused for a session under the machine's own login or a
    /// token the node holds.
    pub async fn switch_account(&self, id: &str, name: &str) -> Result<(), String> {
        let Some(account) = self.accounts.lock().await.get(id).cloned() else {
            return Err("the session runs under the machine's own login (or a token the node holds), which is inside claude: resume it under one of the hub's Claude tokens to move it".into());
        };
        *account.write().expect("not poisoned") = name.to_string();
        self.sessions.set_claude_token(id, name).await;
        tracing::info!(session = %id, claude_token = %name, "moved a session to another Claude account");
        Ok(())
    }

    /// Switches the session's permission mode; Claude Code refuses bypass unless started with it.
    pub async fn set_permission_mode(&self, id: &str, mode: &str) -> Result<(), String> {
        if let Answer::Mode(now) = self.ask(id, Control::Mode(mode)).await? {
            self.sessions.set_permission_mode(id, &now).await;
        }
        Ok(())
    }

    /// The end of what a background shell has written, and whether more came before it.
    pub async fn task_output(&self, id: &str, task_id: &str) -> Result<(String, bool), String> {
        let Answer::Output { text, cut } = self.ask(id, Control::TaskOutput(task_id)).await? else {
            return Err("the session gave no output".into());
        };
        let (output, more) = crate::tasks::tail(&text);
        Ok((output, more || cut))
    }

    /// Stops a background shell; the stream reports its end.
    pub async fn stop_task(&self, id: &str, task_id: &str) -> Result<(), String> {
        self.ask(id, Control::StopTask(task_id)).await.map(|_| ())
    }

    /// Stops the running turn; a follow-up prompt, if any, starts the next one.
    pub async fn interrupt(&self, id: &str, then_prompt: Option<&str>) -> Result<(), String> {
        self.say(id, Control::Interrupt).await?;
        if let Some(text) = then_prompt.filter(|t| !t.trim().is_empty()) {
            self.prompt(id, text).await?;
        }
        Ok(())
    }

    /// Interrupts the running turn and closes the session's input, which ends it; the
    /// process is killed if it lingers. Without the interrupt, claude finishes the turn
    /// before it reads the end of its input.
    pub async fn kill(&self, id: &str) -> Result<(), String> {
        let killed = Mark::Soon { reason: Reason::Killed, reply: None };
        self.sessions.tell(id, vec![Body::Mark(killed)], Read::Later).await;
        let sent = self.say(id, Control::Interrupt).await;
        self.procs.lock().await.remove(id);
        sent.map(|_| ())
    }

    /// Ends every session this node started, as [`Self::kill`] does each, and waits until
    /// all have exited; one that lingers is killed after the grace period.
    pub async fn end_all(&self) {
        let ids: Vec<String> = self.procs.lock().await.keys().cloned().collect();
        for id in &ids {
            let _ = self.kill(id).await;
        }
        let deadline = tokio::time::Instant::now() + KILL_GRACE + Duration::from_secs(2);
        while tokio::time::Instant::now() < deadline {
            let mut running = false;
            for id in &ids {
                running |= self.sessions.is_live(id).await;
            }
            if !running {
                break;
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    }
}

/// A conversation as `restore` writes it.
fn written(restore: &mut dyn Restore, lines: &[String]) -> String {
    lines.iter().filter_map(|l| restore.line(l)).map(|l| l + "\n").collect()
}

/// How long a request waits for the session's answer.
const ASK_WAIT: Duration = Duration::from_secs(20);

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
    use saarthi_proto::event::v1::Launch;
    use saarthi_proto::node::v1::node_message::Body;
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
        rx: mpsc::Receiver<saarthi_proto::node::v1::NodeMessage>,
    }

    fn fixture() -> Fixture {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("work");
        std::fs::create_dir_all(root.join("repo")).unwrap();
        let log = dir.path().join("log");
        let fake = dir.path().join("claude");
        let script = FAKE.replace("LOG", &format!("'{}'", log.display()));
        std::fs::write(&fake, script).unwrap();
        std::fs::set_permissions(&fake, std::fs::Permissions::from_mode(0o755)).unwrap();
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
        );
        Fixture { root: root.canonicalize().unwrap(), _dir: dir, log, spawner, sessions, rx }
    }

    async fn log_has(log: &Path, text: &str) -> String {
        for _ in 0..200 {
            let s = std::fs::read_to_string(log).unwrap_or_default();
            if s.contains(text) {
                return s;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        panic!("{text:?} never reached {}", log.display());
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
        f.spawner.spawn(&id, &cwd.to_string_lossy(), "hello", "haiku", false, "", "", None).await.unwrap();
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
        f.spawner.spawn(&id, &cwd.to_string_lossy(), "please suggest", "", false, "", "", None).await.unwrap();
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
        f.spawner.spawn(&id, &cwd.to_string_lossy(), "start a shell", "", false, "", "", None).await.unwrap();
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
        f.spawner.spawn(&id, &cwd.to_string_lossy(), "", "", false, "", "", None).await.unwrap();
        assert_eq!(f.spawner.set_permission_mode(&id, "plan").await, Ok(()));
        assert_eq!(f.sessions.permission_mode(&id).await, "plan");
        let refused = f.spawner.set_permission_mode(&id, "bypassPermissions").await.unwrap_err();
        assert!(refused.contains("dangerously-skip-permissions"), "{refused}");
        assert_eq!(f.sessions.permission_mode(&id).await, "plan", "unchanged");
    }

    #[tokio::test]
    async fn the_node_hooks_and_a_permission_mode_reach_claude_and_other_modes_are_refused() {
        let f = fixture();
        let hooked = Spawner::new(
            f.spawner.claude.clone(),
            PathBuf::from("/bin/sh"),
            std::slice::from_ref(&f.root),
            Some(json!({"hooks": {"PermissionRequest": "node"}})),
            Contained::default(),
            f.sessions.clone(),
        );
        let cwd = f.root.join("repo").to_string_lossy().into_owned();
        let id = uuid::Uuid::new_v4().to_string();
        let err = hooked.spawn(&id, &cwd, "", "", false, "--model", "", None).await.unwrap_err();
        assert!(err.contains("permission mode"), "{err}");
        hooked.spawn(&id, &cwd, "hello", "", false, "bypassPermissions", "", None).await.unwrap();
        let log = log_has(&f.log, "hello").await;
        let args = log.lines().next().unwrap();
        assert!(
            args.contains(r#"--settings {"hooks":{"PermissionRequest":"node"}} --permission-mode bypassPermissions"#),
            "{args}"
        );
        hooked.kill(&id).await.unwrap();
    }

    #[tokio::test]
    async fn only_directories_under_a_root_are_allowed() {
        let f = fixture();
        let id = uuid::Uuid::new_v4().to_string();
        let outside = f.root.parent().unwrap().to_string_lossy().into_owned();
        let escape = format!("{}/repo/../..", f.root.display());
        for cwd in [outside.as_str(), escape.as_str(), "relative/path", "/no/such/dir"] {
            assert!(f.spawner.spawn(&id, cwd, "hi", "", true, "", "", None).await.is_err(), "{cwd}");
        }
        assert!(f.spawner.spawn("not-a-uuid", &f.root.to_string_lossy(), "hi", "", false, "", "", None).await.is_err());
        let off = Spawner::new("claude".into(), "/bin/sh".into(), &[], None, Contained::default(), f.sessions.clone());
        let err = off.spawn(&id, &f.root.to_string_lossy(), "hi", "", false, "", "", None).await.unwrap_err();
        assert!(err.contains("--spawn-root"), "{err}");
    }

    #[tokio::test]
    async fn a_missing_directory_is_made_only_when_asked_and_only_under_a_root() {
        let f = fixture();
        let new = f.root.join("new/deeper");
        let path = new.to_string_lossy().into_owned();
        let id = uuid::Uuid::new_v4().to_string();
        let err = f.spawner.spawn(&id, &path, "", "", false, "", "", None).await.unwrap_err();
        assert!(err.contains("does not exist"), "{err}");
        assert!(!new.exists());

        let outside = f.root.parent().unwrap().join("elsewhere/new");
        let err = f.spawner.spawn(&id, &outside.to_string_lossy(), "", "", true, "", "", None).await.unwrap_err();
        assert!(err.contains("spawn root"), "{err}");
        assert!(!outside.parent().unwrap().exists());
        let sneaky = format!("{}/new/../../elsewhere", f.root.display());
        assert!(f.spawner.spawn(&id, &sneaky, "", "", true, "", "", None).await.is_err());

        // Made, then started idle with no prompt: nothing written to its input.
        f.spawner.spawn(&id, &path, "", "", true, "", "", None).await.unwrap();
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
        use std::os::unix::fs::PermissionsExt;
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
        std::fs::write(bin.join("claude"), script).unwrap();
        std::fs::set_permissions(bin.join("claude"), std::fs::Permissions::from_mode(0o755)).unwrap();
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
        );
        assert_eq!(spawner.claude_dirs(), [("box".to_string(), base.join("state/claude"))]);
        assert_eq!(
            spawner.launch_profiles(),
            [LaunchProfile { name: "box".into(), description: String::new(), sandboxed: true }]
        );
        let cwd = f.root.join("repo").to_string_lossy().into_owned();
        let id = uuid::Uuid::new_v4().to_string();
        let err = spawner.spawn(&id, &cwd, "", "", false, "", "nope", None).await.unwrap_err();
        assert!(err.contains("no launch profile nope"), "{err}");

        spawner.spawn(&id, &cwd, "hello", "", false, "", "box", None).await.unwrap();
        let text = log_has(&log, "hello").await;
        let mut lines = text.lines();
        let args = lines.next().unwrap();
        assert!(args.contains(r#"--settings {"hooks":"socket"}"#), "the socket hooks, not the TCP ones: {args}");
        let env = lines.next().unwrap();
        // Inside, a dummy; the token stays with the node's proxy (ADR-0050).
        assert!(env.contains(&format!("token={}", crate::claude_api::DUMMY_TOKEN)), "{env}");
        assert!(!text.contains("tok-abc"), "the token reached the sandbox: {text}");
        assert!(env.contains(&format!("config={}/state/claude", base.display())), "{env}");
        assert!(env.contains(&format!("home={}/state/home", base.display())), "{env}");
        let read = lines.next().unwrap();
        assert!(read.contains("Operation not permitted"), "the sandbox read the secret: {read}");
        let api = lines.next().unwrap();
        let socket = api.split_whitespace().next().unwrap().trim_start_matches("socket=").to_string();
        assert!(socket.starts_with(&*base.join("state/tmp").to_string_lossy()), "{api}");
        assert!(api.ends_with("base=http://api.anthropic.com"), "{api}");
        // The sandbox reaches the proxy, which forwards only the API's /v1/.
        assert_eq!(lines.next().unwrap(), "proxy=403", "{text}");
        let s = f.sessions.snapshot().await;
        let s = s.iter().find(|s| s.id == id).unwrap();
        assert!(s.transcript_path.starts_with(&*base.join("state/claude/projects").to_string_lossy()));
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

        // Its transcript is in the profile's config directory, so the resume runs there too.
        let transcript = crate::sessions::transcript_path(&base.join("state/claude"), &cwd, &id);
        std::fs::create_dir_all(transcript.parent().unwrap()).unwrap();
        std::fs::write(&transcript, "").unwrap();
        std::fs::remove_file(&log).unwrap();
        spawner.resume(&id, &cwd, "go on", "", None, "", "").await.unwrap();
        let text = log_has(&log, "go on").await;
        assert!(text.contains(&format!("--resume {id}")), "{text}");
        assert!(text.contains("proxy=403"), "resumed inside the sandbox, with its proxy: {text}");
        spawner.kill(&id).await.unwrap();
    }

    #[tokio::test]
    async fn a_finished_session_resumes_in_place_and_only_when_finished() {
        let f = fixture();
        let id = uuid::Uuid::new_v4().to_string();
        let cwd = f.root.join("repo");
        let cwd_s = cwd.to_string_lossy().into_owned();
        let err = f.spawner.resume(&id, &cwd_s, "", "", None, "", "").await.unwrap_err();
        assert!(err.contains("no transcript"), "{err}");

        let transcript = crate::sessions::transcript_path(f.sessions.claude_dir(), &cwd_s, &id);
        std::fs::create_dir_all(transcript.parent().unwrap()).unwrap();
        std::fs::write(&transcript, "").unwrap();
        f.spawner.resume(&id, &cwd_s, "go on", "", None, "", "").await.unwrap();
        let log = log_has(&f.log, "go on").await;
        let args = log.lines().next().unwrap();
        assert!(args.contains(&format!("--resume {id}")), "{args}");
        assert!(!args.contains("--session-id"), "{args}");
        assert!(f.sessions.is_spawned(&id).await);

        let err = f.spawner.resume(&id, &cwd_s, "", "", None, "", "").await.unwrap_err();
        assert!(err.contains("still running"), "{err}");
        f.spawner.kill(&id).await.unwrap();
    }
}
