//! Headless sessions the node starts itself (ADR-0034): `claude -p` with stream-json input
//! and output, in a directory under one of the node's spawn roots, through the user's login
//! shell so it gets a terminal's PATH. The node owns the process's stdin and stdout: a
//! prompt is a `user` line, an interrupt the SDK's `control_request`, kill closes stdin and
//! kills the process if it lingers. Busy and idle come from the stream, since the registry
//! keeps such a session `busy` (EXP-20261106-37f79k); everything else about the session
//! (its transcript, hooks, registry entry) is tracked as for any other. The node's hooks go
//! to the process with `--settings` too, so its permission requests reach the node even when
//! the user's settings file lacks them: without a PermissionRequest hook `claude -p` refuses
//! every tool that needs approval (EXP-20261106-qt94y4).
//!
//! A spawn may name a launch profile (ADR-0038): a sandboxed one runs claude under seatbelt
//! with its own config directory and the profile's token, its hooks coming back over the
//! node's unix socket as command hooks, since loopback TCP is closed inside.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::Arc;
use std::time::Duration;

use saarthi_proto::event::v1::{LaunchProfile, SessionStatus};
use saarthi_proto::node::v1::ClaudeToken;
use serde_json::{Value, json};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::sync::{Mutex, mpsc};

use crate::containment::{self, Child, Proc, Profile, Profiles};
use crate::sessions::Sessions;

/// A usage probe's one turn (ADR-0043): as short as a model turn gets.
const PROBE_PROMPT: &str = "Reply with the single word ok.";

/// How long a usage probe may take before it is given up.
const PROBE_TIMEOUT: Duration = Duration::from_secs(90);

/// How long a killed session has to exit after its input closes before it is killed.
const KILL_GRACE: Duration = Duration::from_secs(5);

/// The values claude's `--permission-mode` takes; anything else is refused, so a client
/// cannot pass other flags through it.
const PERMISSION_MODES: [&str; 6] = ["acceptEdits", "auto", "bypassPermissions", "manual", "dontAsk", "plan"];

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
    /// The token name each running session under one of the hub's tokens sends its API
    /// requests under, by id, which a switch changes (ADR-0086).
    accounts: Mutex<HashMap<String, crate::claude_api::AccountName>>,
    /// The hub, through which a session under one of its tokens reaches the Claude API
    /// (ADR-0051); set when the node links to a hub.
    hub_api: std::sync::OnceLock<Arc<crate::claude_api::HubApi>>,
    /// The question tool its sessions are given (ADR-0061).
    questions: Arc<crate::questions::Questions>,
    /// Control requests waiting for their `control_response`, by request id ([`Self::ask`]).
    answers: Mutex<HashMap<String, tokio::sync::oneshot::Sender<Value>>>,
    /// Whether its sessions suggest the next prompt after each turn (EXP-20261209-krtvaq).
    suggest: std::sync::atomic::AtomicBool,
}

struct Running {
    /// The line writer for its stdin. Dropping it closes the input, which ends the session.
    lines: mpsc::Sender<String>,
    /// Starts the grace period of a kill, whatever the writer is at: one whose line the process does
    /// not read never comes to the end of the input.
    kill: tokio::sync::oneshot::Sender<()>,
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
            questions: Default::default(),
        })
    }

    /// The question tool its sessions are given (ADR-0061); it works once it has a URL.
    pub fn questions(&self) -> Arc<crate::questions::Questions> {
        self.questions.clone()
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
        if !mode.is_empty() && !PERMISSION_MODES.contains(&mode) {
            return Err(format!("{mode} is not a permission mode claude knows"));
        }
        let profile = self.contained.profiles.get(profile)?.cloned();
        let dir = self.allowed(cwd, create)?;
        self.start(id, &dir, prompt, model, mode, "--session-id", profile.as_ref(), claude_token).await
    }

    /// Continues the finished session `id` headless in the directory its transcript belongs to,
    /// where claude looks for it, or, that gone, in `cwd`, where it was last. In place: the same
    /// id and transcript, its context kept (EXP-20261106-62st4b). Refused while the session runs,
    /// and when neither this node nor the hub has a transcript of it. It runs under the profile
    /// whose config directory holds its transcript, so a sandboxed session stays one.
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
        let own = self.belongs_here(cwd, id).await.and_then(|(path, own)| {
            let own = self.allowed(&own, false).ok()?;
            // Where claude would find it, and no other.
            path.parent()?.ends_with(crate::sessions::project_name(&own.to_string_lossy())).then_some(own)
        });
        let dir = own.map_or_else(|| self.allowed(cwd, false), Ok)?;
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
                    self.start(&fork, &dir, prompt, model, "", "--resume", profile.as_ref(), claude_token).await?;
                    return Ok(Some(fork));
                }
                profile
            }
            None => self.restore(id, &dir, ran_in).await?,
        };
        self.start(id, &dir, prompt, model, "", "--resume", profile.as_ref(), claude_token).await.map(|()| None)
    }

    /// This node's claude config directories: its own, then each sandboxed profile's.
    fn config_dirs(&self) -> impl Iterator<Item = PathBuf> {
        std::iter::once(self.sessions.claude_dir().to_path_buf()).chain(self.claude_dirs().into_iter().map(|(_, d)| d))
    }

    /// The transcript of session `id`, if this node has it: where its hooks say, or, of one it
    /// has not seen since it started, in the project of its last directory `cwd` or, as a `cd`
    /// changes that and not where the transcript is, in any.
    async fn transcript_here(&self, cwd: &str, id: &str) -> Option<PathBuf> {
        if let Some(path) = self.sessions.transcript_path(id).await.filter(|p| p.exists()) {
            return Some(path);
        }
        let in_cwd = self.config_dirs().map(|d| crate::sessions::transcript_path(&d, cwd, id)).find(|p| p.exists());
        in_cwd.or_else(|| {
            let projects = self.config_dirs().filter_map(|d| std::fs::read_dir(d.join("projects")).ok()).flatten();
            projects.flatten().map(|p| p.path().join(format!("{id}.jsonl"))).find(|p| p.exists())
        })
    }

    /// What a fork needs of session `id`, last in `cwd`, from the node it ran on: its project's
    /// memory, and the last line of its transcript that the hub is sent, by its uuid, to wait for
    /// (ADR-0096); that is empty when this node has no transcript of it.
    pub async fn for_a_fork(&self, id: &str, cwd: &str) -> (Vec<saarthi_proto::node::v1::MemoryFile>, String) {
        let Some((path, own)) = self.belongs_here(cwd, id).await else {
            return (self.read_memory(cwd), String::new());
        };
        (self.read_memory(&own), crate::transcript::last_kept(&path).unwrap_or_default())
    }

    /// The transcript of session `id`, last in `cwd`, if this node has it, and the directory it
    /// belongs to, `cwd` when its lines name none.
    async fn belongs_here(&self, cwd: &str, id: &str) -> Option<(PathBuf, String)> {
        let path = self.transcript_here(cwd, id).await?;
        let project = path.parent().and_then(|d| d.file_name()).unwrap_or_default().to_string_lossy().into_owned();
        let lines = std::fs::File::open(&path).map(std::io::BufReader::new).ok();
        let lines = lines.into_iter().flat_map(|f| std::io::BufRead::lines(f).map_while(Result::ok));
        let own = crate::fork::own_dir(lines, &project).unwrap_or_else(|| cwd.to_string());
        Some((path, own))
    }

    /// The project memory of the directory `cwd`, from the config directory a session there
    /// ran in: this node's own, else a sandboxed profile's that has one (ADR-0087).
    fn read_memory(&self, cwd: &str) -> Vec<saarthi_proto::node::v1::MemoryFile> {
        let dir = self.config_dirs().map(|d| crate::fork::memory_dir(&d, Path::new(cwd))).find(|d| d.is_dir());
        dir.map(|d| crate::fork::read_memory(&d)).unwrap_or_default()
    }

    /// Starts the new session `id` in `f.cwd`, forked from another session, here or on another
    /// node (ADR-0087, ADR-0096): the hub's copy of its conversation written as `id`'s
    /// transcript, moved to this place ([`crate::fork::Relocation`]), the old project's memory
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
        let home = std::env::var("HOME").unwrap_or_default();
        let to_cwd = dir.to_string_lossy();
        let from_cwd = crate::fork::own_dir(&lines, &f.from_project).unwrap_or_else(|| f.from_cwd.clone());
        let goes_to = crate::fork::goes_to(&from_cwd, &f.from_cwd, &dir).to_string_lossy();
        let mut moves = crate::fork::moves(&from_cwd, &goes_to, &f.from_home, &home);
        moves.extend(crate::fork::name_moves(
            crate::fork::recorded_memory(&lines).as_deref(),
            &crate::fork::memory_root(&dir),
            (&from_cwd, &f.from_session_id),
            (&to_cwd, id),
        ));
        // The session's own transcript is only where it ran: this machine, this directory and
        // this config directory.
        let same_place = path.with_file_name(format!("{}.jsonl", f.from_session_id)).exists();
        let transcript = if same_place {
            crate::transcript::rebuild(&lines)
        } else {
            let mut to_here = crate::fork::Relocation::new(&moves);
            crate::transcript::rebuild(&lines.iter().filter_map(|l| to_here.line(l)).collect::<Vec<_>>())
        };
        if transcript.is_empty() {
            return Err("the hub holds no conversation of that session to fork".into());
        }
        let memory = crate::fork::memory_dir(&claude_dir, &dir);
        let write = async {
            if let Some(parent) = path.parent() {
                tokio::fs::create_dir_all(parent).await?;
            }
            tokio::fs::write(&path, transcript.as_bytes()).await
        };
        write.await.map_err(|e| format!("could not write the forked transcript {}: {e}", path.display()))?;
        let carried = crate::fork::add_memory(&memory, &f.memory, &moves)
            .map_err(|e| format!("could not add the project's memory in {}: {e}", memory.display()))?;
        tracing::info!(session = %id, from = %f.from_session_id, cwd = %dir.display(), lines = transcript.lines().count(),
            memory = carried, "forked a session here");
        self.start(id, &dir, &f.prompt, &f.model, "", "--resume", None, f.claude_token.as_ref()).await?;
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
        if local.contains(&format!("\"uuid\":\"{last_line_id}\"")) {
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
        match crate::transcript::catch_up(&lines, crate::transcript::last_uuid(&local)) {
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
                tokio::fs::write(&to, crate::transcript::rebuild(&lines))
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
        let transcript = crate::transcript::rebuild(&lines);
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

    /// Starts claude for session `id` in `dir`, as a new session (`--session-id`) or a
    /// resumed one (`--resume`), and sends the first prompt if there is one. Under one of
    /// the hub's tokens claude holds a dummy (as `CLAUDE_CODE_OAUTH_TOKEN`, which wins over
    /// the keychain login, EXP-20261111-q6sgt8) and its API requests go through the hub,
    /// which adds the token (ADR-0051); without a mode it runs in auto, the default the
    /// dummy cannot read from the account ([[EXP-20261114-d82rcz]]).
    #[allow(clippy::too_many_arguments)]
    async fn start(
        self: &Arc<Self>,
        id: &str,
        dir: &Path,
        prompt: &str,
        model: &str,
        mode: &str,
        how: &str,
        profile: Option<&Profile>,
        claude_token: Option<&ClaudeToken>,
    ) -> Result<(), String> {
        let hub = match claude_token.filter(|t| !t.name.is_empty()) {
            Some(t) => Some(self.via_hub(&t.name)?),
            None => None,
        };
        let mode = if mode.is_empty() && hub.is_some() { "auto" } else { mode };
        let contained = profile.filter(|p| p.claude_dir().is_some());
        if contained.is_none() && hub.is_none() && self.contained.own_claude.is_some() {
            return Err("this node runs its sessions only under the hub's Claude tokens: name one, or set the node's default at the hub".into());
        }
        let hooks = match contained {
            Some(_) => self.contained.hooks.as_ref().map(Value::to_string),
            None => self.hooks.clone(),
        };
        let mut args =
            vec!["-p", "--input-format", "stream-json", "--output-format", "stream-json", "--verbose", how, id];
        if let Some(hooks) = &hooks {
            args.extend(["--settings", hooks]);
        }
        if !mode.is_empty() {
            args.extend(["--permission-mode", mode]);
        }
        if !model.is_empty() {
            args.extend(["--model", model]);
        }
        // A suggested next prompt after each turn, as a `prompt_suggestion` message; Claude
        // Code makes one only with CLAUDE_CODE_ENABLE_PROMPT_SUGGESTION set (EXP-20261209-krtvaq).
        if self.suggests() {
            args.push("--prompt-suggestions");
        }
        // A question tool in place of the AskUserQuestion `-p` lacks (ADR-0061); on the host
        // only, where the hook port is in reach.
        let mcp = match contained {
            None => self.questions.register(id).await,
            Some(_) => None,
        };
        if let Some(config) = &mcp {
            args.extend([
                "--mcp-config",
                config,
                "--allowedTools",
                crate::questions::TOOL,
                "--append-system-prompt",
                crate::questions::PROMPT,
            ]);
        }
        let child = match contained {
            // Inside, claude is found on the profile's PATH; no login shell runs there.
            Some(p) => containment::spawn_seatbelt(
                p,
                hub,
                &self.claude,
                &args.iter().map(|a| a.to_string()).collect::<Vec<_>>(),
                dir,
                &self.contained.user_claude,
                &self.contained.deny,
            )?,
            None => self.host(&args, dir, hub, mcp.is_some())?,
        };
        let Child { pid, mut stdin, stdout, stderr, proc: mut child } = child;
        let profile_name = profile.map(|p| p.name.as_str()).unwrap_or("");
        let token_name = claude_token.map(|t| t.name.as_str()).unwrap_or("");
        tracing::info!(session = %id, pid, cwd = %dir.display(), profile = profile_name,
            claude_token = token_name, "spawned a session");
        let claude_dir =
            contained.and_then(Profile::claude_dir).unwrap_or_else(|| self.sessions.claude_dir().to_path_buf());

        let (tx, mut lines) = mpsc::channel::<String>(64);
        let first = !prompt.trim().is_empty();
        if first {
            tx.send(user_line(prompt)).await.expect("just made");
        }
        // Weak, so the input still closes when every other sender is gone.
        let control = tx.downgrade();
        let (kill, killed) = tokio::sync::oneshot::channel::<()>();
        self.procs.lock().await.insert(id.to_string(), Running { lines: tx, kill });
        if let Some(account) = child.account() {
            self.accounts.lock().await.insert(id.to_string(), account);
        }
        self.sessions.add_spawned(id, pid, &dir.to_string_lossy(), &claude_dir, profile_name, token_name, first).await;

        // The writer: lines to stdin until every sender is gone, then the input closes and a
        // process that does not exit within the grace period is killed.
        let (closed_tx, closed) = tokio::sync::oneshot::channel::<()>();
        tokio::spawn(async move {
            while let Some(line) = lines.recv().await {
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
                    let Ok(msg) = serde_json::from_str::<Value>(&line) else {
                        continue;
                    };
                    // The end of a turn is its `result`; a stream retry's `message_stop`
                    // only comes with partial messages, which are not asked for.
                    if msg["type"] == "result" {
                        this.sessions.set_status(&sid, SessionStatus::Idle).await;
                        // How full the context is now, for the person (ADR-0061).
                        if let Some(tx) = control.upgrade() {
                            let _ = tx.send(context_line()).await;
                        }
                    } else if msg["type"] == "control_response" {
                        if let Some(usage) = context_usage(&msg) {
                            this.sessions.daemon_event(&sid, "context", usage.to_string()).await;
                        } else if let Some(rid) = msg["response"]["request_id"].as_str()
                            && let Some(waiting) = this.answers.lock().await.remove(rid)
                        {
                            let _ = waiting.send(msg["response"].clone());
                        }
                    } else if msg["type"] == "system"
                        && matches!(
                            msg["subtype"].as_str(),
                            Some("background_tasks_changed" | "task_started" | "task_updated" | "task_notification")
                        )
                    {
                        // Its background shells (EXP-20261209-m72qv9).
                        this.sessions.task_message(&sid, &msg).await;
                    } else if msg["type"] == "system"
                        && let Some(mode) = msg["permissionMode"].as_str()
                    {
                        // `init` names the mode it starts in, `status` each change
                        // (EXP-20261209-m72qhj).
                        this.sessions.set_permission_mode(&sid, mode).await;
                    } else if msg["type"] == "prompt_suggestion" {
                        let text = msg["suggestion"].as_str().unwrap_or_default();
                        this.sessions.set_suggestion(&sid, text).await;
                    } else if msg["type"] == "rate_limit_event" {
                        // The account's windows, from the API's response headers: the hub
                        // keeps them per Claude token (ADR-0042).
                        let info = msg["rate_limit_info"].to_string();
                        this.sessions.daemon_event(&sid, "rate_limit", info).await;
                    }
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
                _ = reader => {}
                _ = killer => {
                    tracing::info!(session = %sid, "the session outlived its closed input or its kill; killing it");
                    child.kill(pid);
                }
            }
            let status = child.wait().await;
            tracing::info!(session = %sid, ?status, "spawned session exited");
            this.procs.lock().await.remove(&sid);
            this.accounts.lock().await.remove(&sid);
            this.questions.forget(&sid).await;
            this.sessions.finish(&sid).await;
        });
        Ok(())
    }

    /// One throwaway Haiku turn under `claude_token`, for its account's rate-limit windows
    /// (ADR-0043): claude runs through the login shell in a fresh temporary directory, with
    /// an empty config directory there, so no settings, hooks or session of the node's see
    /// it; the directory is removed afterwards. Its request goes through the hub, as every
    /// session's under the hub's tokens (ADR-0051). Returns the turn's `rate_limit_info` as
    /// JSON. Only a node that runs headless sessions (spawn roots) takes probes.
    pub async fn probe(&self, claude_token: Option<&ClaudeToken>) -> Result<String, String> {
        let Some(token) = claude_token.filter(|t| !t.name.is_empty()) else {
            return Err("a usage probe needs a Claude token".into());
        };
        if self.roots.is_empty() {
            return Err("this node does not run headless sessions (no --spawn-root)".into());
        }
        let dir = std::env::temp_dir().join(format!("saarthi-probe-{}", uuid::Uuid::new_v4().simple()));
        let (cfg, work) = (dir.join("claude"), dir.join("work"));
        let made = std::fs::create_dir_all(&cfg).and_then(|()| std::fs::create_dir_all(&work));
        let outcome = match made {
            Ok(()) => match self.via_hub(&token.name) {
                Ok(hub) => self.probe_in(hub, &cfg, &work).await,
                Err(e) => Err(e),
            },
            Err(e) => Err(format!("making {}: {e}", dir.display())),
        };
        let _ = std::fs::remove_dir_all(&dir);
        outcome
    }

    async fn probe_in(&self, hub: crate::claude_api::Upstream, cfg: &Path, work: &Path) -> Result<String, String> {
        let socket = self.api_socket().map_err(|e| format!("the probe's API socket: {e}"))?;
        let proxy = crate::claude_api::Proxy::start(&socket, hub)
            .map_err(|e| format!("starting the probe's Claude API proxy: {e}"))?;
        let mut child = tokio::process::Command::new(&self.shell)
            .arg("-l")
            .arg("-c")
            .arg(r#"exec "$0" "$@""#)
            .arg(&self.claude)
            .args(["-p", PROBE_PROMPT, "--model", "haiku", "--output-format", "stream-json", "--verbose"])
            .env("CLAUDE_CONFIG_DIR", cfg)
            .envs(crate::claude_api::env(proxy.path()))
            .current_dir(work)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .kill_on_drop(true)
            .spawn()
            .map_err(|e| format!("starting {}: {e}", self.shell.display()))?;
        let stdout = child.stdout.take().expect("piped");
        let read = async {
            let mut lines = BufReader::new(stdout).lines();
            let (mut info, mut failed) = (None, None);
            while let Ok(Some(line)) = lines.next_line().await {
                let Ok(msg) = serde_json::from_str::<Value>(&line) else {
                    continue;
                };
                if msg["type"] == "rate_limit_event" {
                    info = Some(msg["rate_limit_info"].to_string());
                } else if msg["type"] == "result" && msg["is_error"] == true {
                    failed = Some(msg["result"].as_str().unwrap_or("the turn failed").to_string());
                }
            }
            (info, failed)
        };
        let (info, failed) = tokio::time::timeout(PROBE_TIMEOUT, read)
            .await
            .map_err(|_| "the probe turn did not finish in time".to_string())?;
        let _ = child.wait().await;
        match (info, failed) {
            (Some(info), _) => Ok(info),
            (None, Some(why)) => Err(format!("the probe turn failed: {why}")),
            (None, None) => Err("the probe turn reported no rate limits".into()),
        }
    }

    /// Starts claude on the host through the user's login shell, for a terminal's PATH;
    /// under one of the hub's tokens with a dummy and a proxy to the hub, which the
    /// returned process holds.
    fn host(
        &self,
        args: &[&str],
        dir: &Path,
        hub: Option<crate::claude_api::Upstream>,
        asks: bool,
    ) -> Result<Child, String> {
        let mut command = tokio::process::Command::new(&self.shell);
        if asks {
            command.envs(crate::questions::env());
        }
        if self.suggests() {
            command.env("CLAUDE_CODE_ENABLE_PROMPT_SUGGESTION", "1");
        }
        let proxy = match hub {
            Some(hub) => {
                let socket = self.api_socket().map_err(|e| format!("the session's API socket: {e}"))?;
                let proxy = crate::claude_api::Proxy::start(&socket, hub)
                    .map_err(|e| format!("starting the Claude API proxy: {e}"))?;
                command.envs(crate::claude_api::env(proxy.path()));
                Some(proxy)
            }
            None => {
                // Not one the node itself was started with, nor a proxy it inherited.
                command.env_remove("CLAUDE_CODE_OAUTH_TOKEN");
                for name in crate::claude_api::inherited() {
                    command.env_remove(name);
                }
                None
            }
        };
        if let Some(own) = &self.contained.own_claude {
            command.env("CLAUDE_CONFIG_DIR", own);
        }
        let mut child = command
            .arg("-l")
            .arg("-c")
            .arg(r#"exec "$0" "$@""#)
            .arg(&self.claude)
            .args(args)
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

    async fn send(&self, id: &str, line: String) -> Result<(), String> {
        let tx = self.procs.lock().await.get(id).map(|p| p.lines.clone());
        let Some(tx) = tx else {
            return Err("the spawned session is not running".into());
        };
        // One that reads nothing fills its pipe, and then the lines that wait for it.
        match tokio::time::timeout(SEND_WAIT, tx.send(line)).await {
            Ok(sent) => sent.map_err(|_| "the spawned session is not running".to_string()),
            Err(_) => Err("the session reads nothing that is sent to it".into()),
        }
    }

    pub async fn prompt(&self, id: &str, text: &str) -> Result<(), String> {
        if text.trim().is_empty() {
            return Err("the prompt is empty".into());
        }
        self.sessions.set_suggestion(id, "").await;
        self.send(id, user_line(text)).await?;
        self.sessions.set_status(id, SessionStatus::Busy).await;
        Ok(())
    }

    /// Stops the running turn; a follow-up prompt, if any, starts the next one.
    /// Switches a running session's model and effort through the SDK's control requests
    /// (EXP-20261118-298ryc); the next reply is the new model's, at the new effort.
    pub async fn set_model(&self, id: &str, model: &str, effort: &str) -> Result<(), String> {
        let request = |body: serde_json::Value| {
            let line = json!({"type": "control_request", "request_id": format!("model-{}", uuid::Uuid::new_v4().simple()), "request": body});
            format!("{line}\n")
        };
        if !model.is_empty() {
            self.send(id, request(json!({"subtype": "set_model", "model": model}))).await?;
        }
        if !effort.is_empty() {
            self.send(id, request(json!({"subtype": "apply_flag_settings", "settings": {"effortLevel": effort}})))
                .await?;
        }
        Ok(())
    }

    /// Whether the sessions it starts suggest the next prompt (on unless the node says not).
    pub fn set_prompt_suggestions(&self, on: bool) {
        self.suggest.store(on, std::sync::atomic::Ordering::Relaxed);
    }

    fn suggests(&self) -> bool {
        self.suggest.load(std::sync::atomic::Ordering::Relaxed)
    }

    /// Sends a control request and waits for its answer: the response's body, or why the
    /// session refused it (its `error`).
    pub async fn ask(&self, id: &str, request: Value) -> Result<Value, String> {
        let rid = format!("ask-{}", uuid::Uuid::new_v4().simple());
        let (tx, rx) = tokio::sync::oneshot::channel();
        self.answers.lock().await.insert(rid.clone(), tx);
        let line = json!({"type": "control_request", "request_id": rid, "request": request});
        if let Err(e) = self.send(id, format!("{line}\n")).await {
            self.answers.lock().await.remove(&rid);
            return Err(e);
        }
        match tokio::time::timeout(ASK_WAIT, rx).await {
            Ok(Ok(r)) if r["subtype"] == "success" => Ok(r["response"].clone()),
            Ok(Ok(r)) => Err(r["error"].as_str().unwrap_or("the session refused it").to_string()),
            Ok(Err(_)) => Err("the spawned session ended".into()),
            Err(_) => {
                self.answers.lock().await.remove(&rid);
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

    /// Switches the session's permission mode through the SDK's `set_permission_mode`
    /// (EXP-20261209-m72qhj); bypass is refused unless the session was started with it.
    pub async fn set_permission_mode(&self, id: &str, mode: &str) -> Result<(), String> {
        let answer = self.ask(id, json!({"subtype": "set_permission_mode", "mode": mode})).await?;
        let now = answer["mode"].as_str().unwrap_or(mode).to_string();
        self.sessions.set_permission_mode(id, &now).await;
        Ok(())
    }

    /// The end of what a background shell has written, by the SDK's `get_task_output`
    /// (EXP-20261209-m72qv9), and whether more came before it.
    pub async fn task_output(&self, id: &str, task_id: &str) -> Result<(String, bool), String> {
        let answer = self.ask(id, json!({"subtype": "get_task_output", "task_id": task_id})).await?;
        let (output, cut) = crate::tasks::tail(answer["output"].as_str().unwrap_or_default());
        Ok((output, cut || answer["truncated"].as_bool().unwrap_or(false)))
    }

    /// Stops a background shell by the SDK's `stop_task`; the stream reports its end.
    pub async fn stop_task(&self, id: &str, task_id: &str) -> Result<(), String> {
        self.ask(id, json!({"subtype": "stop_task", "task_id": task_id})).await.map(|_| ())
    }

    pub async fn interrupt(&self, id: &str, then_prompt: Option<&str>) -> Result<(), String> {
        self.send(id, interrupt_line()).await?;
        if let Some(text) = then_prompt.filter(|t| !t.trim().is_empty()) {
            self.prompt(id, text).await?;
        }
        Ok(())
    }

    /// Interrupts the running turn and closes the session's input, which ends it; the
    /// process is killed if it lingers. Without the interrupt, claude finishes the turn
    /// before it reads the end of its input. Returns once it has ended.
    pub async fn kill(&self, id: &str) -> Result<(), String> {
        // One already killed is waited for all the same.
        if !self.end(id).await && !self.sessions.is_live(id).await {
            return Err("the spawned session is not running".into());
        }
        let ended = async {
            while self.sessions.is_live(id).await {
                tokio::time::sleep(Duration::from_millis(50)).await;
            }
        };
        let ended = tokio::time::timeout(KILL_GRACE + Duration::from_secs(2), ended).await;
        ended.map_err(|_| "the session was killed and its process is still there".into())
    }

    /// Starts the end of a session; whether it was running.
    async fn end(&self, id: &str) -> bool {
        let Some(running) = self.procs.lock().await.remove(id) else { return false };
        let _ = running.lines.try_send(interrupt_line());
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
                running |= self.sessions.is_live(id).await;
            }
            if !running {
                break;
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    }
}

/// The SDK's interrupt: ends the running turn and its tool (EXP-20261106-37f79k).
fn interrupt_line() -> String {
    let request = json!({
        "type": "control_request",
        "request_id": uuid::Uuid::new_v4().simple().to_string(),
        "request": {"subtype": "interrupt"},
    });
    format!("{request}\n")
}

/// Asks claude how full the session's context is (the SDK's `get_context_usage`, its
/// summary); the answer is a `control_response` read by [`context_usage`].
fn context_line() -> String {
    let request = json!({
        "type": "control_request",
        "request_id": format!("{CONTEXT_REQUEST}{}", uuid::Uuid::new_v4().simple()),
        "request": {"subtype": "get_context_usage", "detail": "summary"},
    });
    format!("{request}\n")
}

/// How long a line waits for room among those a session has yet to read.
const SEND_WAIT: Duration = Duration::from_secs(2);

/// How long a control request waits for the session's answer: less than a command may take
/// (`commands.rs`), so that the person hears that it was the session.
const ASK_WAIT: std::time::Duration = std::time::Duration::from_secs(8);

const CONTEXT_REQUEST: &str = "context-";

/// The context in use, its size before auto-compaction and the share used, from the answer
/// to [`context_line`]; anything else is not ours.
fn context_usage(msg: &Value) -> Option<Value> {
    let r = &msg["response"];
    if !r["request_id"].as_str()?.starts_with(CONTEXT_REQUEST) || r["subtype"] != "success" {
        return None;
    }
    let body = &r["response"];
    let (used, max) = (body["totalTokens"].as_u64()?, body["maxTokens"].as_u64()?);
    Some(json!({"total_tokens": used, "max_tokens": max, "percentage": body["percentage"].as_f64().unwrap_or(0.0)}))
}

#[cfg(test)]
#[test]
fn claudes_context_answer_is_read_and_others_are_not() {
    let ours = json!({"type": "control_response", "response": {"subtype": "success", "request_id": "context-1",
        "response": {"totalTokens": 16804, "maxTokens": 1_000_000, "percentage": 2}}});
    assert_eq!(context_usage(&ours), Some(json!({"total_tokens": 16804, "max_tokens": 1_000_000, "percentage": 2.0})));
    let other =
        json!({"type": "control_response", "response": {"subtype": "success", "request_id": "x", "response": {}}});
    assert_eq!(context_usage(&other), None);
}

fn user_line(text: &str) -> String {
    let line = json!({"type": "user", "message": {"role": "user", "content": text}});
    format!("{line}\n")
}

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

    /// The hub names the directory a session was last in; on a node started since, which knows no
    /// more of it, its transcript says where it belongs. That gone, the last one is what is left.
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
            let resumed = f.spawner.resume(&id, &last_s, "go on", "", None, "", "").await;
            if gone {
                // As ever: from the hub's copy, which this node has no hub to ask for.
                assert!(resumed.unwrap_err().contains("no hub to ask"));
                continue;
            }
            resumed.unwrap();
            log_has(&f.log, "go on").await;
            assert_eq!(f.sessions.snapshot().await[0].cwd, own_s);
            assert!(!at(&last_s).exists());
            f.spawner.kill(&id).await.unwrap();
        }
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
        f.spawner.resume(&id, &last_s, "go on", "", None, "", "").await.unwrap();
        assert_eq!(f.sessions.snapshot().await[0].cwd, last_s);
        f.spawner.kill(&id).await.unwrap();
    }

    /// A process that no longer reads its input, with a prompt on its way to it that the pipe does not
    /// hold, is killed, and the kill says so once it is gone.
    #[tokio::test]
    async fn a_session_that_reads_nothing_is_killed() {
        use std::os::unix::fs::PermissionsExt;
        let f = fixture();
        let deaf = f._dir.path().join("deaf");
        std::fs::write(&deaf, "#!/bin/sh\nexec sleep 60\n").unwrap();
        std::fs::set_permissions(&deaf, std::fs::Permissions::from_mode(0o755)).unwrap();
        let spawner = Spawner::new(
            deaf.to_string_lossy().into_owned(),
            PathBuf::from("/bin/sh"),
            std::slice::from_ref(&f.root),
            None,
            Contained::default(),
            f.sessions.clone(),
        );
        let id = uuid::Uuid::new_v4().to_string();
        let cwd = f.root.join("repo").to_string_lossy().into_owned();
        spawner.spawn(&id, &cwd, &"x".repeat(200 << 10), "", false, "", "", None).await.unwrap();
        tokio::time::sleep(Duration::from_millis(300)).await;
        let pid = f.sessions.pid(&id).await.unwrap() as i32;
        let (first, second) = tokio::join!(spawner.kill(&id), async {
            tokio::time::sleep(Duration::from_millis(100)).await;
            spawner.kill(&id).await
        });
        assert_eq!((first, second), (Ok(()), Ok(())), "a second one waits for the same end");
        assert_ne!(unsafe { libc::kill(pid, 0) }, 0, "the process lives");
        assert!(!f.sessions.is_live(&id).await);
        assert!(spawner.kill(&id).await.unwrap_err().contains("not running"));
    }
}
