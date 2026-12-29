//! The daemon's side of `saarthi run`. Each wrapper connects to a unix socket the daemon
//! serves, says which process it runs, and from then on tells the daemon when a person types
//! at its terminal; the daemon sends it interrupts and kills. Messages are JSON lines.
//!
//! A session is wrapped when its pid in Claude Code's registry is a wrapper's child. For a
//! wrapped session a keystroke releases any permission request held for it, since Claude
//! Code queues that keystroke until the hook returns (EXP-20261016-rq1401), and the hold itself may
//! last as long as the hook allows.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use anyhow::Result;
use saarthi_harness::fact::{Body, Mark, Reason};
use saarthi_harness::{Command, Dialog, Harness, Intent, Step, View};
use saarthi_proto::event::v1::ReleaseReason;
use serde::{Deserialize, Serialize};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::net::{UnixListener, UnixStream};
use tokio::sync::{Mutex, OwnedMutexGuard, mpsc};
use tokio::time::{Duration, Instant};

use crate::hub_client::HubClient;
use crate::own_socket::OfSession;
use crate::pending::Pending;
use crate::refusal::Refusal;
use crate::sessions::Sessions;
use crate::transcript::Read;

/// From a wrapper to the daemon.
#[derive(Debug, Serialize, Deserialize, PartialEq)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum FromWrapper {
    /// First message: the pid of the process the wrapper runs under its PTY, and the named
    /// Claude account it started that process under, if any (ADR-0046), with the socket the
    /// process sends its API requests to, which the daemon serves for as long as this
    /// connection lasts (ADR-0051).
    Hello {
        pid: u32,
        // By the name of 0.29, as a wrapper goes on running when its daemon is put back to that, or was
        // upgraded from it.
        #[serde(default, rename = "claude_token", alias = "account", skip_serializing_if = "String::is_empty")]
        account: String,
        #[serde(default, skip_serializing_if = "String::is_empty")]
        api_socket: String,
        /// The socket by which its session calls the hub as itself, which the daemon serves as long (ADR-0110).
        #[serde(default, skip_serializing_if = "String::is_empty")]
        control_socket: String,
        /// Whether it can start a second of its program that says which commands the first takes (ADR-0119).
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        commands: bool,
    },
    /// The answer to [`ToWrapper::Commands`]: what [`saarthi_harness::Beside::commands`] reads, or why there is none.
    Commands {
        said: serde_json::Value,
        #[serde(default, skip_serializing_if = "String::is_empty")]
        error: String,
    },
    /// First and only message on a connection of its own, before the wrapper starts its
    /// program: which Claude account to start it under, `name` or the node's default without
    /// one (ADR-0046). The daemon answers with one [`TokenReply`] and closes.
    #[serde(rename = "claude_token", alias = "account")]
    Account { name: Option<String> },
    /// A person typed at the wrapper's terminal.
    Keystroke,
}

/// From the daemon to a wrapper.
#[derive(Debug, Serialize, Deserialize, PartialEq, Clone)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ToWrapper {
    Interrupt {
        then_prompt: Option<String>,
    },
    /// Typed into the terminal, text then Enter, as if the person had (ADR-0027).
    Prompt {
        text: String,
    },
    /// Keys typed `times` times with a pause between, no Enter: Shift+Tab to cycle the
    /// permission mode (EXP-20261209-m72qhj).
    Keys {
        keys: String,
        times: u32,
    },
    Kill,
    /// The session now runs under the hub's token `name` (ADR-0086): the wrapper names it in
    /// its hello from then on, so a restarted daemon relays under it.
    Account {
        name: String,
    },
    /// What the session waits for, for the title of its terminal; empty once it does not (ADR-0111).
    Waits {
        words: String,
    },
    /// To say which commands its program takes, of one that said at its hello that it can.
    Commands,
}

/// The daemon's answer to [`FromWrapper::Account`]: the name of one of the hub's tokens
/// and the socket to start the program with (ADR-0051), or neither for the node's own
/// login; `error` when the hub could not be asked or refused. The token itself never
/// leaves the hub. `model` is the account's default model (ADR-0079), empty for none.
#[derive(Debug, Serialize, Deserialize, PartialEq, Default)]
pub struct TokenReply {
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub socket: Option<String>,
    #[serde(default)]
    pub error: Option<String>,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub model: String,
}

/// Where the daemon listens for wrappers unless told otherwise: under [`user_dir`].
pub fn default_socket() -> PathBuf {
    user_dir().join(format!("saarthi-{}", unsafe { libc::getuid() })).join("node.sock")
}

/// A directory only this user can enter, where the daemon and the wrappers find each
/// other's sockets: `$XDG_RUNTIME_DIR` on Linux, the per-user temporary directory on macOS.
/// On macOS it is asked of the system rather than read from `$TMPDIR`, which a Nix shell
/// points elsewhere, so a `saarthi run` started in one still finds the daemon.
pub fn user_dir() -> PathBuf {
    if let Some(dir) = std::env::var_os("XDG_RUNTIME_DIR") {
        return PathBuf::from(dir);
    }
    #[cfg(target_os = "macos")]
    if let Some(dir) = darwin_user_temp_dir() {
        return dir;
    }
    std::env::temp_dir()
}

/// `confstr(_CS_DARWIN_USER_TEMP_DIR)`: the per-user `/var/folders/…/T/` launchd also gives
/// as `$TMPDIR`.
#[cfg(target_os = "macos")]
fn darwin_user_temp_dir() -> Option<PathBuf> {
    use std::os::unix::ffi::OsStringExt;
    let mut buf = vec![0u8; libc::PATH_MAX as usize];
    // SAFETY: confstr writes at most `len` bytes, NUL included, and returns the length it
    // needed with the NUL, or 0 on failure.
    let n = unsafe { libc::confstr(libc::_CS_DARWIN_USER_TEMP_DIR, buf.as_mut_ptr().cast(), buf.len()) };
    if n == 0 || n > buf.len() {
        return None;
    }
    buf.truncate(n - 1);
    Some(PathBuf::from(std::ffi::OsString::from_vec(buf)))
}

/// Between a prompt's text and its Enter, so the box takes it.
pub(crate) const BEFORE_ENTER: Duration = Duration::from_secs(1);
/// Between keys typed in a row, so the harness redraws after each, and how many times at most.
pub(crate) const BETWEEN_KEYS: Duration = Duration::from_millis(400);
pub(crate) const MOST_TIMES: u32 = 8;

/// How long a wrapper takes over `cmd`. It does not say when it is done, and one that runs may be older
/// than this node, so the node keeps the time; an older one is no slower.
fn takes(cmd: &ToWrapper, harness: &dyn Harness) -> Duration {
    let pressed = |times: u32| BETWEEN_KEYS * times.min(MOST_TIMES);
    match cmd {
        ToWrapper::Interrupt { then_prompt } => {
            let interrupt = Intent::Interrupt { then: then_prompt.as_deref() };
            let keys = harness.terminal().and_then(|t| t.keys(interrupt, &View::default()).ok());
            let steps = keys.map(|k| k.steps).unwrap_or_default();
            let step = |s| match s {
                Step::Submit(_) => BEFORE_ENTER,
                Step::Press { times, .. } => pressed(times),
                Step::Pause(d) => d,
            };
            steps.into_iter().map(step).sum()
        }
        ToWrapper::Prompt { .. } => BEFORE_ENTER,
        ToWrapper::Keys { times, .. } => pressed(*times),
        ToWrapper::Kill | ToWrapper::Account { .. } | ToWrapper::Waits { .. } | ToWrapper::Commands => Duration::ZERO,
    }
}

/// How long a wrapper has to accept a command. One whose terminal takes nothing accepts some more, and
/// then none.
const HAND_WAIT: Duration = Duration::from_secs(2);

/// How long a killed process gets between SIGTERM and SIGKILL, and then to be gone.
const KILL_GRACE: Duration = Duration::from_secs(5);
const KILLED_WAIT: Duration = Duration::from_secs(2);

/// How long a turn at a terminal is waited for.
pub const TURN_WAIT: Duration = Duration::from_secs(8);

/// How long a wrapper is waited for that asks a second of its program, some more than it takes at most itself.
const LISTED_IN: Duration = Duration::from_secs(10);

/// What [`FromWrapper::Commands`] said.
type Listed = Result<serde_json::Value, String>;

/// A wrapper's connection.
#[derive(Clone)]
struct Connected {
    commands: mpsc::Sender<ToWrapper>,
    typing: Arc<Mutex<Typing>>,
    /// None for a wrapper that cannot say which commands its program takes.
    /// Its answers are held while one is asked for, one at a time.
    listing: Option<Arc<Mutex<mpsc::Receiver<Listed>>>>,
}

#[derive(Default)]
struct Typing {
    /// Until when the wrapper types what it was given.
    until: Option<Instant>,
    /// The last question answered by keys, by its call's id.
    answered: String,
}

/// A turn at typing at a session's terminal: the wrapper has typed all it was given before, so what
/// the terminal shows now is what the next keys meet, and nobody else's come between this turn's.
pub struct Turn {
    session: String,
    commands: mpsc::Sender<ToWrapper>,
    typing: OwnedMutexGuard<Typing>,
}

impl Turn {
    /// Returns once the wrapper has typed what it was given.
    pub async fn typed(&self) {
        if let Some(until) = self.typing.until {
            tokio::time::sleep_until(until).await;
        }
    }

    /// Marks the question of call `id` as answered; whether it was not yet.
    pub fn answers(&mut self, id: &str) -> bool {
        std::mem::replace(&mut self.typing.answered, id.to_string()) != id
    }
}

/// Why nothing is typed at a dialog.
pub const AT_DIALOG: &str = "claude is waiting at a dialog: answer it, or queue the prompt";

/// How often, and how far apart, a dialog is looked at before it is taken for one that waits.
const DIALOG_LOOKS: u32 = 4;
const DIALOG_LOOK: Duration = Duration::from_millis(50);

pub struct Wrappers {
    sessions: Arc<Sessions>,
    pending: Arc<Pending>,
    by_pid: Mutex<HashMap<u32, Connected>>,
    /// The token name each wrapped program under one of the hub's tokens sends its API
    /// requests under, by pid, which a switch changes (ADR-0086).
    accounts: Mutex<HashMap<u32, crate::claude_api::AccountName>>,
    /// Switches that must outlive a restart of this node (phase PHS-20261214-rk9bm8): by pid,
    /// the account the wrapper says at its hello and the one it was moved to. A wrapper from
    /// before ADR-0086 is not told of a switch and says its first account again to a
    /// restarted node; this puts it back. Kept in `switch_file`.
    switched: Mutex<HashMap<u32, (String, String)>>,
    switch_file: std::sync::OnceLock<std::path::PathBuf>,
    /// What each connected wrapper said at its hello, by pid.
    said: Mutex<HashMap<u32, String>>,
    /// The hub, when the node links to one: where a wrapper's Claude account comes from, and what relays
    /// the API requests of programs under its tokens.
    hub: Option<Arc<HubClient>>,
}

impl Wrappers {
    pub fn new(sessions: Arc<Sessions>, pending: Arc<Pending>, hub: Option<Arc<HubClient>>) -> Arc<Self> {
        Arc::new(Self {
            sessions,
            pending,
            by_pid: Mutex::new(HashMap::new()),
            accounts: Mutex::new(HashMap::new()),
            switched: Mutex::new(HashMap::new()),
            switch_file: std::sync::OnceLock::new(),
            said: Mutex::new(HashMap::new()),
            hub,
        })
    }

    /// Keeps account switches in `file`, reading those an earlier run kept for programs still
    /// running.
    pub async fn remember_switches_in(&self, file: std::path::PathBuf) {
        let kept: HashMap<u32, (String, String)> =
            std::fs::read(&file).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
        // SAFETY: kill with signal 0 only asks whether the process exists.
        let alive = |pid: u32| unsafe { libc::kill(pid as i32, 0) == 0 };
        *self.switched.lock().await = kept.into_iter().filter(|(pid, _)| alive(*pid)).collect();
        let _ = self.switch_file.set(file);
        self.save_switches().await;
    }

    async fn save_switches(&self) {
        let Some(file) = self.switch_file.get() else { return };
        // Held until the file is there: two sessions may be moved at once.
        let switched = self.switched.lock().await;
        let json = serde_json::to_vec(&*switched).unwrap_or_default();
        let tmp = file.with_extension("json.tmp");
        if std::fs::write(&tmp, json).is_ok() {
            let _ = std::fs::rename(&tmp, file);
        }
    }

    /// The account a wrapper that said `said` at its hello runs under: the one it was moved to,
    /// when it says the one it was moved from; a switch it no longer matches (it was started
    /// again under another account) is forgotten.
    async fn after_switch(&self, pid: u32, said: &str) -> String {
        let mut switched = self.switched.lock().await;
        let Some((from, to)) = switched.get(&pid).cloned() else { return said.to_string() };
        if said == from {
            return to;
        }
        if said != to {
            switched.remove(&pid);
            drop(switched);
            self.save_switches().await;
        }
        said.to_string()
    }

    async fn account(&self, name: Option<String>) -> TokenReply {
        let Some(hub) = &self.hub else {
            return match name {
                None => TokenReply::default(),
                Some(name) => TokenReply {
                    error: Some(format!("this node has no hub to ask for the {name} token")),
                    ..Default::default()
                },
            };
        };
        match hub.account(name).await {
            Ok(saarthi_proto::node::v2::AccountReply { account: Some(t), model }) => {
                match crate::claude_api::host_socket() {
                    Ok(socket) => TokenReply {
                        name: t.name,
                        socket: Some(socket.to_string_lossy().into_owned()),
                        error: None,
                        model,
                    },
                    Err(e) => TokenReply {
                        error: Some(format!("the Claude API socket's directory: {e}")),
                        ..Default::default()
                    },
                }
            }
            Ok(_) => TokenReply::default(),
            Err(e) => TokenReply { error: Some(e), ..Default::default() },
        }
    }

    /// Binds the socket (replacing a stale one) in a directory only this user can enter. One
    /// another node still answers on is left to it, as an error: replacing it would leave that
    /// node running with no socket a `saarthi run` can reach (EXP-20261126-f3e5v3).
    pub fn bind(path: &Path) -> Result<UnixListener> {
        crate::sockets::bind_private(path).map_err(|e| match e.kind() {
            std::io::ErrorKind::AddrInUse => anyhow::anyhow!(
                "{}: another node answers there; give this one its own --wrapper-socket",
                path.display()
            ),
            _ => anyhow::Error::from(e).context(format!("binding {}", path.display())),
        })
    }

    pub async fn serve(self: Arc<Self>, listener: UnixListener) {
        // A node that stops leaves its wrappers to the next one, and serves nothing for them any more.
        let mut connections = tokio::task::JoinSet::new();
        loop {
            while connections.try_join_next().is_some() {}
            let Ok((stream, _)) = listener.accept().await else {
                continue;
            };
            // The directory keeps other users out; this makes it explicit.
            let same_user = stream.peer_cred().is_ok_and(|c| c.uid() == unsafe { libc::getuid() });
            if !same_user {
                continue;
            }
            let this = self.clone();
            connections.spawn(async move {
                if let Err(e) = this.connection(stream).await {
                    tracing::info!(error = %format!("{e:#}"), "wrapper connection ended");
                }
            });
        }
    }

    async fn connection(&self, stream: UnixStream) -> Result<()> {
        let (read, mut write) = stream.into_split();
        let mut lines = BufReader::new(read).lines();
        let Some(first) = lines.next_line().await? else {
            return Ok(());
        };
        let (pid, account, api_socket, control_socket, lists) = match serde_json::from_str(&first)? {
            FromWrapper::Hello { pid, account, api_socket, control_socket, commands } => {
                (pid, account, api_socket, control_socket, commands)
            }
            FromWrapper::Account { name } => {
                let reply = self.account(name).await;
                if let Some(e) = &reply.error {
                    tracing::warn!(error = %e, "no Claude account for a wrapper");
                }
                let mut line = serde_json::to_string(&reply)?;
                line.push('\n');
                write.write_all(line.as_bytes()).await?;
                return Ok(());
            }
            FromWrapper::Keystroke | FromWrapper::Commands { .. } => anyhow::bail!("a wrapper must say hello first"),
        };
        // A switch made before this node restarted holds (the wrapper may not know of it).
        let said = account;
        let account = self.after_switch(pid, &said).await;
        if account != said {
            tracing::info!(pid, said = %said, account = %account, "a wrapped session keeps the account it was moved to");
        }
        self.said.lock().await.insert(pid, said);
        // Held for as long as the wrapper is connected, and started again when it says hello
        // to a restarted daemon.
        let (tx, mut rx) = mpsc::channel::<ToWrapper>(8);
        let _control = self.control(pid, &control_socket, tx.clone());
        let _proxy = self.proxy(pid, &account, &api_socket, tx.clone());
        if let Some(account) = _proxy.as_ref().and_then(|p| p.account()) {
            self.accounts.lock().await.insert(pid, account);
        }
        let (listed, answers) = mpsc::channel(1);
        let listing = lists.then(|| Arc::new(Mutex::new(answers)));
        let connected = Connected { commands: tx, typing: Default::default(), listing };
        self.by_pid.lock().await.insert(pid, connected);
        self.sessions.set_wrapped(pid, true, &account).await;
        tracing::info!(pid, account = %account, "wrapper connected");

        let outcome = async {
            loop {
                tokio::select! {
                    line = lines.next_line() => match line? {
                        Some(line) => match serde_json::from_str(&line)? {
                            FromWrapper::Keystroke => self.keystroke(pid).await,
                            FromWrapper::Commands { said, error } => {
                                // One that nobody waits for is taken away by who asks next.
                                let _ = listed.try_send(if error.is_empty() { Ok(said) } else { Err(error) });
                            }
                            FromWrapper::Hello { .. } | FromWrapper::Account { .. } => {}
                        },
                        None => return anyhow::Ok(()),
                    },
                    cmd = rx.recv() => {
                        let Some(cmd) = cmd else { return Ok(()) };
                        let mut line = serde_json::to_string(&cmd)?;
                        line.push('\n');
                        write.write_all(line.as_bytes()).await?;
                    }
                }
            }
        }
        .await;
        self.by_pid.lock().await.remove(&pid);
        self.accounts.lock().await.remove(&pid);
        self.said.lock().await.remove(&pid);
        // Its program ended: no switch of it to keep.
        if self.switched.lock().await.remove(&pid).is_some() {
            self.save_switches().await;
        }
        self.sessions.set_wrapped(pid, false, "").await;
        tracing::info!(pid, "wrapper disconnected");
        outcome
    }

    /// The socket of whichever session the wrapped program `pid` is in; None, logged, when it cannot be.
    fn control(&self, pid: u32, socket: &str, commands: mpsc::Sender<ToWrapper>) -> Option<OfSession> {
        let hub = self.hub.clone().filter(|_| !socket.is_empty())?;
        let path = Path::new(socket);
        if !crate::own_socket::is_a_sessions(path) {
            tracing::warn!(socket, "refused a wrapper's session a socket outside the node's directory");
            return None;
        }
        let of = crate::claude_api::Whose::Program(self.sessions.clone(), pid, commands);
        let served = OfSession::start(path, hub, self.sessions.outbox().hub(), of);
        served.map_err(|e| tracing::error!(socket, error = %e, "a wrapped session has no socket of its own")).ok()
    }

    /// The proxy the wrapped program `pid` under the hub's token `name` sends its API requests to,
    /// on `socket`, a path in the node's socket directory; None, logged, when it cannot be.
    fn proxy(
        &self,
        pid: u32,
        name: &str,
        socket: &str,
        commands: mpsc::Sender<ToWrapper>,
    ) -> Option<crate::claude_api::Proxy> {
        if name.is_empty() || socket.is_empty() {
            return None;
        }
        let path = Path::new(socket);
        if path.parent() != Some(crate::claude_api::host_socket_dir().as_path()) {
            tracing::warn!(socket, "refused a wrapper's API socket outside the node's directory");
            return None;
        }
        let Some(api) = &self.hub else {
            tracing::warn!(account = %name, "no hub to relay a wrapped session's API requests");
            return None;
        };
        let of = crate::claude_api::Whose::Program(self.sessions.clone(), pid, commands);
        let upstream = crate::claude_api::Upstream::Hub { api: api.clone(), name: name.to_string(), of };
        match crate::claude_api::Proxy::start(path, upstream) {
            Ok(p) => Some(p),
            Err(e) => {
                tracing::warn!(socket, error = %e, "a wrapped session's API proxy could not start");
                None
            }
        }
    }

    async fn keystroke(&self, pid: u32) {
        if let Some(session_id) = self.sessions.session_for_pid(pid).await {
            self.pending.release_session(&session_id, ReleaseReason::Keystroke).await;
        }
    }

    /// Moves a wrapped session under one of the hub's tokens to the token `name` (ADR-0086):
    /// its proxy sends the next API request under it, and its wrapper is told, for its next
    /// hello. Refused for a program under the machine's own login.
    pub async fn switch_account(&self, session_id: &str, name: &str) -> Result<(), String> {
        let pid = self.sessions.pid(session_id).await.unwrap_or(0);
        let Some(account) = self.accounts.lock().await.get(&pid).cloned() else {
            return Err("the session runs under the machine's own login, which is inside claude: start it with saarthi run under one of the hub's accounts to move it".into());
        };
        // The wrapper first: if it is gone, nothing has moved.
        self.command(session_id, ToWrapper::Account { name: name.to_string() }).await?;
        *account.write().expect("not poisoned") = name.to_string();
        // Kept for a restart of this node, against what the wrapper says at its hello.
        let said = self.said.lock().await.get(&pid).cloned().unwrap_or_default();
        {
            let mut switched = self.switched.lock().await;
            if said == name {
                switched.remove(&pid);
            } else {
                switched.insert(pid, (said, name.to_string()));
            }
        }
        self.save_switches().await;
        self.sessions.set_account(session_id, name).await;
        tracing::info!(session = %session_id, account = %name, "moved a wrapped session to another Claude account");
        Ok(())
    }

    /// The dialog that waits at a session's terminal: a request this node holds, or what the harness
    /// lists. One just answered stands there for up to 50 ms more, and is looked at again.
    pub async fn dialog(&self, session_id: &str) -> Option<Dialog> {
        for _ in 0..DIALOG_LOOKS {
            if self.pending.holds(session_id).await {
                return Some(Dialog::Call);
            }
            self.sessions.dialog(session_id).await?;
            tokio::time::sleep(DIALOG_LOOK).await;
        }
        self.sessions.dialog(session_id).await
    }

    /// Whether the dialog that waits is a question's, of which the node holds no request.
    pub async fn asks(&self, session_id: &str) -> bool {
        for _ in 0..DIALOG_LOOKS {
            if let Some(dialog) = self.sessions.dialog(session_id).await {
                return dialog == Dialog::Question && !self.pending.holds(session_id).await;
            }
            // Between two of its questions, perhaps.
            tokio::time::sleep(DIALOG_LOOK).await;
        }
        false
    }

    /// Whether a question of the session was answered just now, though not by keys.
    pub fn just_answered(&self, session_id: &str) -> bool {
        self.pending.just_answered(session_id)
    }

    async fn connected(&self, session_id: &str) -> Result<Connected, String> {
        let pid = self.sessions.pid(session_id).await.unwrap_or(0);
        let connected = self.by_pid.lock().await.get(&pid).cloned();
        connected.ok_or_else(|| "this session is not under the saarthi wrapper".into())
    }

    /// Which commands the session takes, as a second of its program says that its wrapper starts for a moment (ADR-0119).
    pub async fn list_commands(&self, session_id: &str) -> Result<Vec<Command>, Refusal> {
        let harness = self.sessions.harness_of(session_id).await;
        let Connected { commands, listing, .. } = self.connected(session_id).await?;
        let (Some(beside), Some(listing)) = (harness.beside(), listing) else {
            let why = "its saarthi run cannot say which commands it takes: one that is started now can";
            return Err(Refusal::unsupported("commands", why));
        };
        let asked = async {
            let mut answers = listing.lock().await;
            // One that came too late for who asked.
            while answers.try_recv().is_ok() {}
            self.hand(session_id, &commands, ToWrapper::Commands).await?;
            let said = answers.recv().await.ok_or("the session's wrapper went away")?;
            Ok(beside.commands(&said.map_err(|why| Refusal::unsupported("commands", why))?))
        };
        let late = |_| Err("a second of its program did not say in time which commands it takes".into());
        tokio::time::timeout(LISTED_IN, asked).await.unwrap_or_else(late)
    }

    /// The next turn at typing at a session's terminal, if it comes by `by`.
    pub async fn turn(&self, session_id: &str, by: Instant) -> Result<Turn, String> {
        let Connected { commands, typing, .. } = self.connected(session_id).await?;
        let turn = async {
            let turn = Turn { session: session_id.into(), commands, typing: typing.lock_owned().await };
            turn.typed().await;
            turn
        };
        let turn = tokio::time::timeout_at(by, turn).await;
        turn.map_err(|_| "something else is still being typed at its terminal: nothing was typed".into())
    }

    /// Hands `what` to the wrapper to type, once it has typed what it was given before.
    pub async fn type_in(&self, turn: &mut Turn, what: ToWrapper) -> Result<(), String> {
        turn.typed().await;
        let harness = self.sessions.harness_of(&turn.session).await;
        let takes = takes(&what, &*harness);
        self.hand(&turn.session, &turn.commands, what).await?;
        turn.typing.until = Some(Instant::now() + takes);
        Ok(())
    }

    /// Sends a command to the wrapper of a session; one it types for has its turn.
    pub async fn command(&self, session_id: &str, cmd: ToWrapper) -> Result<(), String> {
        if matches!(cmd, ToWrapper::Kill | ToWrapper::Account { .. }) {
            let commands = self.connected(session_id).await?.commands;
            return self.hand(session_id, &commands, cmd).await;
        }
        let mut turn = self.turn(session_id, Instant::now() + TURN_WAIT).await?;
        self.type_in(&mut turn, cmd).await
    }

    /// Kills the program of a wrapped session, as its wrapper would, and waits until it is gone. Not
    /// through the wrapper: one whose terminal takes nothing never comes to it.
    pub async fn kill(&self, session_id: &str) -> Result<(), String> {
        self.connected(session_id).await?;
        let pid = self.sessions.pid(session_id).await.unwrap_or(0);
        let signal = |signal| {
            let pid = libc::pid_t::try_from(pid).ok().filter(|p| *p > 0);
            // SAFETY: a plain syscall on the pid of a program whose wrapper, its parent, is connected.
            pid.is_some_and(|pid| unsafe { libc::kill(pid, signal) } == 0)
        };
        let ends = async |within| {
            let gone = async {
                // Its wrapper goes with it, and the pid is nobody else's until then.
                while self.by_pid.lock().await.contains_key(&pid) && signal(0) {
                    tokio::time::sleep(Duration::from_millis(50)).await;
                }
            };
            tokio::time::timeout(within, gone).await.is_ok()
        };
        // Said before it is done: what the program says as it goes is of a killed session.
        let killed = Mark::Soon { reason: Reason::Killed, reply: None };
        self.sessions.tell(session_id, vec![Body::Mark(killed)], Read::After).await;
        signal(libc::SIGTERM);
        if ends(KILL_GRACE).await || (signal(libc::SIGKILL) && ends(KILLED_WAIT).await) {
            return Ok(());
        }
        Err(format!("pid {pid} was killed and is still there"))
    }

    async fn hand(&self, session_id: &str, tx: &mpsc::Sender<ToWrapper>, cmd: ToWrapper) -> Result<(), String> {
        let ends = match &cmd {
            ToWrapper::Interrupt { .. } => Some(Reason::Interrupted),
            ToWrapper::Kill => Some(Reason::Killed),
            // A typed prompt shows in the transcript as the person's turn, and the next hook reports the
            // mode that keys reached.
            ToWrapper::Prompt { .. }
            | ToWrapper::Keys { .. }
            | ToWrapper::Account { .. }
            | ToWrapper::Waits { .. }
            | ToWrapper::Commands => None,
        };
        match tokio::time::timeout(HAND_WAIT, tx.send(cmd)).await {
            Ok(Ok(())) => {}
            Ok(Err(_)) => return Err("the session's wrapper went away".into()),
            Err(_) => return Err("its terminal takes nothing that is typed there".into()),
        }
        let Some(reason) = ends else {
            return Ok(());
        };
        // No Stop hook fires for either (EXP-20261016-rq1403): its lines may say more of the turn's end,
        // or nothing.
        self.sessions.tell(session_id, vec![Body::Mark(Mark::Soon { reason, reply: None })], Read::After).await;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::outbox::Outbox;
    use crate::registry::Record;

    /// A node may be put back to 0.29 while a wrapper of today goes on running, and the other way round: each reads
    /// what the other says of an account.
    #[test]
    fn a_wrapper_and_a_daemon_of_0_29_understand_each_other() {
        #[derive(Debug, Serialize, Deserialize, PartialEq)]
        #[serde(tag = "type", rename_all = "snake_case")]
        enum Then {
            Hello {
                pid: u32,
                #[serde(default, skip_serializing_if = "String::is_empty")]
                claude_token: String,
                #[serde(default, skip_serializing_if = "String::is_empty")]
                api_socket: String,
            },
            ClaudeToken {
                name: Option<String>,
            },
            Keystroke,
        }
        let (work, api) = (|| "work".to_string(), || "/run/x.sock".to_string());
        for (now, then) in [
            (
                FromWrapper::Hello {
                    pid: 7,
                    account: work(),
                    api_socket: api(),
                    control_socket: String::new(),
                    commands: false,
                },
                Then::Hello { pid: 7, claude_token: work(), api_socket: api() },
            ),
            (FromWrapper::Account { name: Some(work()) }, Then::ClaudeToken { name: Some(work()) }),
            (FromWrapper::Keystroke, Then::Keystroke),
        ] {
            let (said, was) = (serde_json::to_string(&now).unwrap(), serde_json::to_string(&then).unwrap());
            assert_eq!(serde_json::from_str::<Then>(&said).unwrap(), then, "{said}");
            assert_eq!(serde_json::from_str::<FromWrapper>(&was).unwrap(), now, "{was}");
        }
    }

    /// A switch outlives a restart of the node: a wrapper that says the account it was moved
    /// from at its hello is put back on the one it was moved to; one started again under a
    /// third account keeps that, and the switch is forgotten; a gone program's is dropped.
    #[tokio::test]
    async fn an_account_switch_is_kept_across_a_restart_of_the_node() {
        let dir = tempfile::tempdir().unwrap();
        let (outbox, _rx) = Outbox::new(16);
        let sessions =
            Arc::new(Sessions::new(dir.path().join(".claude"), outbox.clone(), Duration::from_millis(50), Vec::new()));
        let pending = Pending::new(outbox.clone());
        let me = std::process::id();
        let file = dir.path().join("switched.json");
        std::fs::write(
            &file,
            serde_json::json!({ me.to_string(): ["bodygram", "mrclmb"], "999999": ["a", "b"] }).to_string(),
        )
        .unwrap();
        let w = Wrappers::new(sessions, pending, None);
        w.remember_switches_in(file.clone()).await;
        assert_eq!(w.switched.lock().await.len(), 1, "a gone program's switch is dropped");
        assert_eq!(w.after_switch(me, "bodygram").await, "mrclmb", "an old wrapper says its first account");
        assert_eq!(w.after_switch(me, "mrclmb").await, "mrclmb", "a new one says the account it was moved to");
        assert_eq!(w.after_switch(me, "personal").await, "personal", "started again under another");
        assert!(w.switched.lock().await.is_empty());
        let kept: HashMap<u32, (String, String)> = serde_json::from_slice(&std::fs::read(&file).unwrap()).unwrap();
        assert!(kept.is_empty(), "forgotten on disk too");
    }

    /// A second node on the same socket is refused and the first keeps it; a stale socket,
    /// left by a node that is gone, is replaced.
    #[tokio::test]
    async fn a_live_socket_is_not_taken() {
        let dir = tempfile::tempdir().unwrap();
        let socket = dir.path().join("node.sock");
        let first = Wrappers::bind(&socket).unwrap();
        let e = Wrappers::bind(&socket).unwrap_err();
        assert!(e.to_string().contains("another node answers there"), "{e}");
        assert!(tokio::net::UnixStream::connect(&socket).await.is_ok());
        drop(first);
        // A child another test forks holds a copy of the descriptor until it execs.
        let deadline = tokio::time::Instant::now() + Duration::from_secs(5);
        while let Err(e) = Wrappers::bind(&socket) {
            assert!(tokio::time::Instant::now() < deadline, "{e}");
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    }

    /// The test runs under `nix develop`, whose `$TMPDIR` is a `/tmp/nix-shell.*`
    /// directory: the sockets must not follow it.
    #[cfg(target_os = "macos")]
    #[test]
    fn the_socket_directory_on_macos_does_not_follow_tmpdir() {
        let dir = darwin_user_temp_dir().expect("the per-user temporary directory");
        assert!(dir.is_dir(), "{}", dir.display());
        assert!(dir.starts_with("/var/folders") || dir.starts_with("/private/var/folders"), "{}", dir.display());
        if std::env::var_os("XDG_RUNTIME_DIR").is_none() {
            assert_eq!(user_dir(), dir);
        }
    }

    #[test]
    fn wire_messages_are_tagged_json_lines() {
        let hello = serde_json::to_string(&FromWrapper::Hello {
            pid: 7,
            account: String::new(),
            api_socket: String::new(),
            control_socket: String::new(),
            commands: false,
        })
        .unwrap();
        assert_eq!(hello, r#"{"type":"hello","pid":7}"#);
        let named = FromWrapper::Hello {
            pid: 7,
            account: "work".into(),
            api_socket: "/run/s.sock".into(),
            control_socket: String::new(),
            commands: false,
        };
        assert_eq!(
            serde_json::to_string(&named).unwrap(),
            r#"{"type":"hello","pid":7,"claude_token":"work","api_socket":"/run/s.sock"}"#
        );
        let ask = serde_json::to_string(&FromWrapper::Account { name: None }).unwrap();
        assert_eq!(ask, r#"{"type":"claude_token","name":null}"#);
        let interrupt = ToWrapper::Interrupt { then_prompt: Some("go on".into()) };
        assert_eq!(serde_json::to_string(&interrupt).unwrap(), r#"{"type":"interrupt","then_prompt":"go on"}"#);
        let typed = ToWrapper::Prompt { text: "hello".into() };
        assert_eq!(serde_json::to_string(&typed).unwrap(), r#"{"type":"prompt","text":"hello"}"#);
    }

    #[tokio::test]
    async fn a_wrapper_gets_commands_and_its_keystrokes_release_holds() {
        let dir = tempfile::tempdir().unwrap();
        let (outbox, _rx) = Outbox::new(256);
        let sessions =
            Arc::new(Sessions::new(dir.path().to_path_buf(), outbox.clone(), Duration::from_millis(10), Vec::new()));
        let pending = Pending::new(outbox.clone());
        let wrappers = Wrappers::new(sessions.clone(), pending.clone(), None);
        let socket = dir.path().join("w/node.sock");
        tokio::spawn(wrappers.clone().serve(Wrappers::bind(&socket).unwrap()));

        let record = Record {
            pid: 4242,
            session_id: "s1".into(),
            cwd: "/w".into(),
            started_at: 1,
            status: "busy".into(),
            messaging_socket_path: String::new(),
            claude_dir: None,
            profile: String::new(),
        };
        sessions.apply_registry(&[record]).await;
        assert!(wrappers.command("s1", ToWrapper::Kill).await.is_err(), "not wrapped yet");

        let stream = UnixStream::connect(&socket).await.unwrap();
        let (read, mut write) = stream.into_split();
        let mut from_daemon = BufReader::new(read).lines();
        write.write_all(b"{\"type\":\"hello\",\"pid\":4242}\n").await.unwrap();
        while !sessions.is_wrapped("s1").await {
            tokio::time::sleep(Duration::from_millis(5)).await;
        }

        let interrupt = ToWrapper::Interrupt { then_prompt: None };
        wrappers.command("s1", interrupt.clone()).await.unwrap();
        let line = from_daemon.next_line().await.unwrap().unwrap();
        assert_eq!(serde_json::from_str::<ToWrapper>(&line).unwrap(), interrupt);

        // A request held for the session is released by a keystroke at its terminal.
        let gate = saarthi_harness::Gate { tool: "Bash".into(), ..Default::default() };
        let hold = {
            let pending = pending.clone();
            tokio::spawn(async move { pending.hold("s1", &gate, Duration::from_secs(30), true).await })
        };
        while pending.snapshot().await.is_empty() {
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
        write.write_all(b"{\"type\":\"keystroke\"}\n").await.unwrap();
        assert_eq!(hold.await.unwrap(), saarthi_harness::Decision::Leave);

        drop(write);
        drop(from_daemon);
        while sessions.is_wrapped("s1").await {
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    }
}
