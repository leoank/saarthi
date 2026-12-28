//! What a node does that is the machine's and not an app's (ADR-0080, ADR-0110): it watches what the user runs there, by Claude
//! Code's registry and `saarthi run`, runs Pi and Codex too, offers a terminal, reads the account's usage, and goes by who the machine
//! is, once it has joined a hub.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use tokio::task::JoinHandle;

use saarthi_harness::{Harness, codex::Codex, pi::Pi};

use crate::hub_client::HubClient;
use crate::link::HubAddr;
use crate::node::Place;
#[cfg(feature = "tailnet")]
use crate::node::{AuthKey, join_tailnet};
use crate::outbox::Outbox;
use crate::sessions::Sessions;
use crate::{registry, usage};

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
    pub usage: Option<Usage>,
    /// With no hub named: the file where the machine's identity is or will be, which names one (ADR-0109). Until it is there
    /// the events go to stdout too, and wait.
    pub identity: Option<PathBuf>,
    /// Pi, as the user's login shell finds it: sessions of it are run where it is. Empty for none.
    pub pi: String,
    /// The same of Codex.
    pub codex: String,
    /// Working directories whose sessions are not tracked (ADR-0028).
    pub ignore_cwd: Vec<glob::Pattern>,
    /// Keep the machine awake while a session is busy, at start (ADR-0031).
    pub keep_awake: bool,
    /// The `saarthi-node` program, by which ssh reaches a list's hosts from a sandbox.
    pub reach: Option<PathBuf>,
    /// Files that hold a token of the node's, which no sandbox may have.
    pub tokens: Vec<PathBuf>,
}

impl Machine {
    /// Of a user with this home, whose node joins nothing and polls nothing.
    pub fn of(home: &Path) -> Self {
        Self {
            home: home.into(),
            claude_dir: home.join(".claude"),
            claude_json: home.join(".claude.json"),
            registry_every: Duration::from_secs(5),
            wrapper_socket: home.join("wrapper.sock"),
            terminal: false,
            shells_socket: home.join("shells.sock"),
            usage: None,
            identity: None,
            pi: String::new(),
            codex: String::new(),
            ignore_cwd: Vec::new(),
            keep_awake: false,
            reach: None,
            tokens: Vec::new(),
        }
    }

    pub(crate) fn place(&self) -> Place {
        Place {
            own: false,
            claude_dir: self.claude_dir.clone(),
            user_claude: self.claude_dir.clone(),
            home: self.home.clone(),
            // With the usage polled the poller reports the same metrics live; Claude
            // Code's cached value, written only by /usage, would interleave hours-old
            // numbers with them.
            cached_usage: self.usage.is_none().then(|| self.claude_json.clone()),
            ignore_cwd: self.ignore_cwd.clone(),
            sockets: vec![self.wrapper_socket.clone(), self.shells_socket.clone()],
            secrets: self.tokens.iter().chain(&self.identity).cloned().collect(),
            reach: self.reach.clone(),
            terminal: self.terminal,
            shells: self.shells_socket.clone(),
            keep_awake: self.keep_awake,
            awake_every: self.registry_every,
        }
    }

    /// With Pi and Codex beside Claude Code, which are asked for later.
    pub(crate) fn with_others(&self, sessions: Sessions, shell: &Path, state: &Path) -> Sessions {
        let sessions = self.with(sessions, Arc::new(Pi), &self.pi, saarthi_harness::pi::SINCE, shell, state);
        self.with(sessions, Arc::new(Codex), &self.codex, saarthi_harness::codex::SINCE, shell, state)
    }

    fn with(
        &self,
        sessions: Sessions,
        harness: Arc<dyn Harness>,
        program: &str,
        since: (u32, u32),
        shell: &Path,
        state: &Path,
    ) -> Sessions {
        if program.is_empty() {
            return sessions;
        }
        let (shell, name, home) = (shell.to_path_buf(), program.to_string(), self.home.clone());
        // Where it was, for the next node to know its files by before it has answered.
        let kept = state.join(format!("{}-directory", harness.id()));
        let was = std::fs::read_to_string(&kept).ok().map(PathBuf::from).filter(|d| d.is_absolute());
        let likely = was.unwrap_or_else(|| harness.config(&home));
        let of = harness.clone();
        let ask: crate::sessions::Ask = Box::new(move || {
            let (shell, program, home, kept) = (shell.clone(), name.clone(), home.clone(), kept.clone());
            let of = of.clone();
            Box::pin(async move {
                let config = asked(&*of, since, &shell, &program, &home).await?;
                if let Err(e) = std::fs::write(&kept, &*config.to_string_lossy()) {
                    tracing::warn!(file = %kept.display(), error = %e, "where {} keeps its own is not kept", of.id());
                }
                Ok(config)
            })
        });
        sessions.and_harness(harness, program.to_string(), likely, ask)
    }

    /// The hub that the machine's identity names, once there is one.
    pub(crate) fn its_hub(&self, state: &Path, name: &str) -> Option<Arc<HubClient>> {
        let file = self.identity.clone()?;
        #[cfg(feature = "tailnet")]
        let (dir, name, joining) = (state.join("tailnet"), name.to_string(), Mutex::new(None::<JoinHandle<()>>));
        Some(HubClient::of_the_machine(file, move |own| {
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
        }))
    }

    /// Looks for the sessions that the user runs, and at the account's usage, for as long as the node is there.
    pub(crate) fn watches(self, sessions: &Arc<Sessions>, outbox: &Outbox, tasks: &mut Vec<JoinHandle<()>>) {
        let (scan_, every) = (sessions.clone(), self.registry_every);
        tasks.push(tokio::spawn(async move {
            let mut tick = tokio::time::interval(every);
            // The first scan ran before the link started.
            tick.tick().await;
            loop {
                tick.tick().await;
                scan_.apply_registry(&scan(&scan_).await).await;
            }
        }));
        if let Some(u) = self.usage {
            tasks.push(tokio::spawn(poll_usage(u, outbox.clone())));
        }
    }
}

pub struct Usage {
    pub store: usage::Store,
    pub url: String,
    pub every: Duration,
}

/// Asks whether the user's login shell finds `program`, as a session of it is started, or a sandbox has it among its own: `boxed`
/// are their directories.
pub(crate) fn claude(shell: &Path, program: &str, boxed: Vec<PathBuf>) -> crate::sessions::AskClaude {
    let (shell, program) = (shell.to_path_buf(), program.to_string());
    Box::new(move || {
        let mut asking = tokio::process::Command::new(&shell);
        let ask = r#"printf '\nsaarthi:%s\n' "$(command -v "$0")""#;
        crate::containment::as_in_a_terminal(&mut asking).args(["-l", "-c", ask, &program]);
        let in_a_box = boxed.iter().any(|dir| dir.join(&program).exists());
        let none = format!("there is no {program} on this machine, by its login shell");
        Box::pin(async move {
            if in_a_box {
                return Some(Ok(()));
            }
            let said = said_in_time(&mut asking).await?.ok()?;
            let found = said.lines().find_map(|l| l.strip_prefix("saarthi:"))?;
            Some(if found.is_empty() { Err(none) } else { Ok(()) })
        })
    })
}

/// How long one may take to say its version before it is asked anew.
const VERSION_WAIT: Duration = Duration::from_secs(5 * 60);

/// What a login shell writes; none when it did not end in [`VERSION_WAIT`], nor did what it started. That goes with it, also when
/// nobody waits any more: a profile that hangs is asked again and again.
async fn said_in_time(asking: &mut tokio::process::Command) -> Option<std::io::Result<String>> {
    use tokio::io::AsyncReadExt;
    struct Group(i32);
    impl Drop for Group {
        fn drop(&mut self) {
            // SAFETY: it is the group of the child, which is not waited for before this, so that its number is nobody else's.
            unsafe { libc::killpg(self.0, libc::SIGKILL) };
        }
    }
    asking.stdin(std::process::Stdio::null()).stdout(std::process::Stdio::piped()).stderr(std::process::Stdio::null());
    let mut child = match asking.process_group(0).spawn() {
        Ok(child) => child,
        Err(e) => return Some(Err(e)),
    };
    let group = child.id().map(|pid| Group(pid as i32));
    let mut said = Vec::new();
    let mut out = child.stdout.take()?;
    let read = tokio::time::timeout(VERSION_WAIT, out.read_to_end(&mut said)).await.ok();
    if read.is_some() {
        // What a profile leaves running behind itself is the person's.
        std::mem::forget(group);
    } else {
        drop(group);
    }
    let _ = child.wait().await;
    Some(read?.map(|_| String::from_utf8_lossy(&said).into_owned()))
}

/// Where the user's harness keeps its own, asked of their login shell, or why no sessions of it are run.
async fn asked(
    harness: &dyn Harness,
    since: (u32, u32),
    shell: &Path,
    program: &str,
    home: &Path,
) -> Result<PathBuf, String> {
    let ask = format!(r#"printf '\nsaarthi:%s\n' "$("$0" --version)" "${}""#, harness.config_env(Path::new("")).0);
    let mut asking = tokio::process::Command::new(shell);
    // As a session of it is started.
    crate::containment::as_in_a_terminal(&mut asking).args(["-l", "-c", &ask, program]).env("PI_OFFLINE", "1");
    let said = loop {
        match said_in_time(&mut asking).await {
            Some(said) => break said.map_err(|e| e.to_string())?,
            None => {
                tracing::warn!("{program} has not said its version in {} s: it is asked anew", VERSION_WAIT.as_secs())
            }
        }
    };
    let mut said = said.lines().filter_map(|l| l.strip_prefix("saarthi:"));
    let version = said.next().filter(|v| !v.is_empty()).ok_or(format!("there is no {program}"))?;
    // `codex-cli 0.180.0`
    let version = version.rsplit(' ').next().unwrap_or(version);
    let mut parts = version.trim_start_matches('v').split('.').map_while(|p| p.parse::<u32>().ok());
    if (parts.next().unwrap_or(0), parts.next().unwrap_or(0)) < since {
        let (major, minor) = since;
        return Err(format!("{program} is {version}, and it takes {major}.{minor} or a later one"));
    }
    let dir = said.next().filter(|d| Path::new(d).is_absolute()).map(PathBuf::from);
    Ok(dir.unwrap_or_else(|| harness.config(home)))
}

/// The sessions the harness lists as running on the host. One in a sandbox is this node's own child, and is known by that:
/// the pid that it lists is the one it has inside, where it may have a namespace for them, and outside another process's
/// ([[EXP-20261225-bey1ps]]).
pub(crate) async fn scan(sessions: &Sessions) -> Vec<registry::Record> {
    let (harness, dir) = (sessions.harness().clone(), sessions.claude_dir().to_path_buf());
    tokio::task::spawn_blocking(move || registry::running(&*harness, &dir, None)).await.unwrap_or_default()
}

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

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test(start_paused = true)]
    async fn a_login_shell_that_hangs_goes_with_all_that_it_started() {
        let dir = tempfile::tempdir().unwrap();
        let started = dir.path().join("started");
        let mut asking = tokio::process::Command::new("/bin/sh");
        asking.args(["-c", "sleep 600 & echo $! > \"$0\"; wait"]).arg(&started);
        // The clock is let go once it hangs.
        let waits = async {
            while !std::fs::read_to_string(&started).is_ok_and(|s| s.ends_with('\n')) {
                std::thread::sleep(Duration::from_millis(5));
                tokio::task::yield_now().await;
            }
        };
        let (said, ()) = tokio::join!(said_in_time(&mut asking), waits);
        assert!(said.is_none());
        let pid: i32 = std::fs::read_to_string(&started).unwrap().trim().parse().unwrap();
        // SAFETY: it only asks whether there is such a process.
        let is_there = || unsafe { libc::kill(pid, 0) } == 0;
        for _ in 0..1000 {
            if !is_there() {
                return;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        panic!("what the shell started runs on");
    }
}
