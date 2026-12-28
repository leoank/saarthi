//! Launch profiles and how a session that names one is held (ADR-0105, from ADR-0038 and ADR-0017). A profile is named
//! in the node's profiles file and picked at spawn time; the empty name is the host, where a session runs with the
//! user's own login. In a sandbox a session has:
//!
//! - a directory of its own in its profile's ([`Own`]): Claude's config directory, a scratch directory and a home;
//! - no token: claude there holds a dummy and sends its API requests over a unix socket to the node's proxy (ADR-0050,
//!   `claude_api`), which relays them to the hub when the session runs under one of the hub's tokens (ADR-0051), or else
//!   adds the profile's `token_file`, read at each start and never written anywhere (EXP-20261107-413q6m);
//! - the working directory read-write, `/nix/store` and the profile's paths read-only, the rest of the home directory
//!   unreadable, and nothing of saarthi's own, whatever the profile grants ([`kept`]);
//! - outbound network, no inbound and no loopback TCP: its hooks come back over a unix socket of its own
//!   (EXP-20261107-413q82).

// Each is built everywhere and runs on one system.
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
pub mod bubblewrap;
mod host;
mod kept;
mod own;
mod rules;
#[cfg_attr(not(all(target_os = "macos", feature = "sandbox")), allow(dead_code))]
mod seatbelt;
mod sweep;

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use saarthi_harness::Harness;
use serde::Deserialize;

use crate::egress::{Egress, rules::Rules};

use bubblewrap::Bubblewrap;
pub use host::Host;
pub(crate) use host::as_in_a_terminal;
pub use kept::{Kept, Told, kept};
pub use own::{HOOK_SOCKET, Own, list, may_hold, of as own_of, open, open_in, write_in};
pub use rules::{May, Rule, Start, real, rules};
use seatbelt::Seatbelt;
pub use sweep::AFTER as KEPT_FOR;

/// The base `PATH` entries every sandboxed session gets after the profile's own.
const SYSTEM_PATH: [&str; 4] = ["/usr/bin", "/bin", "/usr/sbin", "/sbin"];

/// How a session is held where it runs: not at all, or by one of the system's own ways.
#[async_trait::async_trait]
pub trait Containment: Send + Sync {
    /// Starts `program` as `at` says, its three pipes the caller's.
    async fn spawn(&self, at: &Prepared, program: &str, args: &[String]) -> Result<Child, String>;
}

/// What a session's process is started with.
#[derive(Debug, Default)]
pub struct Prepared {
    pub cwd: PathBuf,
    /// In a box all it has; on the host what is added to the node's own.
    pub env: Vec<(String, String)>,
    /// On the host: what it is not to have of the node's own environment.
    pub without: Vec<&'static str>,
    /// On the host: what goes before the login's `PATH`.
    pub path: Vec<String>,
    /// In a box: what it may do on the disk.
    pub rules: Vec<Rule>,
    /// In a box: what it reaches by itself.
    pub network: Network,
    /// What it reaches by way of the node.
    pub egress: Option<Arc<Egress>>,
}

/// What a box reaches of the network.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Network {
    /// Every host but this machine.
    #[default]
    Open,
    /// Nothing, but for the sockets it is given.
    None,
    /// What its profile lists.
    Allowlist,
}

impl Network {
    pub fn name(self) -> &'static str {
        match self {
            Self::Open => "open",
            Self::None => "none",
            Self::Allowlist => "allowlist",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Backend {
    /// No containment: the user's own privileges, as for the empty profile.
    Host,
    /// macOS's.
    Seatbelt,
    /// Linux's.
    Bubblewrap,
}

impl Backend {
    /// Why this machine cannot hold a session so, in the words of what to do about it.
    fn ready(self, network: Network) -> Result<(), String> {
        match self {
            Self::Host => Ok(()),
            Self::Seatbelt if cfg!(all(target_os = "macos", feature = "sandbox")) => Ok(()),
            Self::Seatbelt if cfg!(target_os = "macos") => {
                Err("this node is built without sandboxes (saarthi-node's feature `sandbox`)".into())
            }
            Self::Seatbelt => Err("seatbelt runs only on macOS; on Linux it is bubblewrap".into()),
            Self::Bubblewrap if cfg!(target_os = "linux") => bubblewrap::ready(network),
            Self::Bubblewrap => Err("bubblewrap runs only on Linux; on macOS it is seatbelt".into()),
        }
    }

    /// How a session of a sandboxed profile is started.
    pub fn sandbox(self) -> &'static dyn Containment {
        match self {
            Self::Bubblewrap => &Bubblewrap,
            _ => &Seatbelt,
        }
    }
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Profile {
    #[serde(skip)]
    pub name: String,
    pub backend: Backend,
    /// One line for the app's chooser.
    #[serde(default)]
    pub description: String,
    /// Holds a directory for each of its sessions, and what they share ([`Own`]).
    #[serde(default)]
    pub state_dir: Option<PathBuf>,
    /// A file holding the token `claude setup-token` printed, used when the hub sends none
    /// (ADR-0039: until every node's default is set at the hub).
    #[serde(default)]
    pub token_file: Option<PathBuf>,
    /// `PATH` inside, before the system directories.
    #[serde(default)]
    pub path: Vec<String>,
    #[serde(default)]
    pub readonly: Vec<PathBuf>,
    #[serde(default)]
    pub readwrite: Vec<PathBuf>,
    #[serde(default)]
    pub denied: Vec<PathBuf>,
    /// Entries of the user's `~/.claude` linked into the profile's config directory and
    /// readable inside, such as `CLAUDE.md`, `skills`, `commands`, `agents`.
    #[serde(default)]
    pub claude_files: Vec<String>,
    /// The same of Pi's `~/.pi/agent`: `models.json`, `AGENTS.md`, and what its key is in, as its requests are its own and
    /// go through no proxy of the node's.
    #[serde(default)]
    pub pi_files: Vec<String>,
    /// The same of `~/.codex`: `config.toml`, `prompts`. Its login is told to it and is in no sandbox.
    #[serde(default)]
    pub codex_files: Vec<String>,
    #[serde(default)]
    pub network: Network,
    /// The hosts of an `allowlist`, and whether it only tells what it would refuse.
    #[serde(default)]
    pub allow: Vec<String>,
    #[serde(default)]
    pub audit: bool,
    /// Whether the Nix daemon is in reach; unless it says, only with the network open, as the daemon fetches from any host for whoever
    /// asks it and so is a way around the other two.
    #[serde(default)]
    pub nix: Option<bool>,
    /// More environment, after the node's own variables, so a profile can override them.
    #[serde(default)]
    pub env: BTreeMap<String, String>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
struct File {
    #[serde(default)]
    profiles: BTreeMap<String, Profile>,
}

/// The profiles a node offers, by name.
#[derive(Debug, Default, Clone)]
pub struct Profiles {
    all: BTreeMap<String, Profile>,
    /// Why no session is started under one of them, by its name. It is not left out: a session of it must not be taken for
    /// one of the host's, nor started there.
    refused: BTreeMap<String, String>,
}

impl Profiles {
    /// Reads a profiles file; `~/` in any path is the user's home. Refuses what could not
    /// run: an unknown field, a sandbox without a state directory, two
    /// profiles sharing a state directory (a session's profile is found again from where its
    /// transcript lives). What cannot run here, or not yet, costs its profile alone. A sandbox without
    /// `token_file` runs only under a token the hub sends.
    pub fn load(path: &Path, home: &Path) -> Result<Self, String> {
        let text = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
        Self::parse(&text, home).map_err(|e| format!("{}: {e}", path.display()))
    }

    pub fn parse(text: &str, home: &Path) -> Result<Self, String> {
        let file: File = toml::from_str(text).map_err(|e| e.to_string())?;
        let mut dirs = BTreeSet::new();
        let mut out = Self::default();
        for (name, mut p) in file.profiles {
            if name.is_empty() || !name.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_') {
                return Err(format!("profile name {name:?}: letters, digits, - and _ only"));
            }
            p.name = name.clone();
            let tilde = |p: &PathBuf| expand(p, home);
            p.state_dir = p.state_dir.as_ref().map(tilde);
            p.token_file = p.token_file.as_ref().map(tilde);
            p.readonly = p.readonly.iter().map(tilde).collect();
            p.readwrite = p.readwrite.iter().map(tilde).collect();
            p.denied = p.denied.iter().map(tilde).collect();
            p.path = p.path.iter().map(|s| expand(Path::new(s), home).to_string_lossy().into_owned()).collect();
            p.env = p
                .env
                .into_iter()
                // Else as it is written: most are no paths, and an address has two slashes.
                .map(|(k, v)| match v == "~" || v.starts_with("~/") {
                    true => (k, expand(Path::new(&v), home).to_string_lossy().into_owned()),
                    false => (k, v),
                })
                .collect();
            if p.backend != Backend::Host {
                let Some(state) = &p.state_dir else {
                    return Err(format!("profile {name}: a sandbox needs state_dir"));
                };
                if !state.is_absolute() {
                    return Err(format!("profile {name}: state_dir must be absolute"));
                }
                if !dirs.insert(state.clone()) {
                    return Err(format!("profile {name}: another profile has the same state_dir"));
                }
            }
            if let Err(why) = p.can_be() {
                out.refused.insert(name.clone(), why);
            }
            out.all.insert(name, p);
        }
        Ok(out)
    }

    /// Refuses the profiles that this machine cannot hold a session to.
    pub fn check(&mut self) {
        for p in self.all.values() {
            if let Err(why) = p.backend.ready(p.by_itself()) {
                self.refused.entry(p.name.clone()).or_insert(why);
            }
        }
    }

    /// Why no session starts under `name`, if so.
    pub fn refused(&self, name: &str) -> Option<&str> {
        self.refused.get(name).map(String::as_str)
    }

    /// The profile by name, for a session to be started under; the empty name is the host and has none.
    pub fn get(&self, name: &str) -> Result<Option<&Profile>, String> {
        if name.is_empty() {
            return Ok(None);
        }
        if let Some(why) = self.refused(name) {
            return Err(format!("the launch profile {name} is refused on this node: {why}"));
        }
        match self.all.get(name) {
            Some(p) => Ok(Some(p)),
            None => Err(format!("this node has no launch profile {name}")),
        }
    }

    pub fn all(&self) -> impl Iterator<Item = &Profile> {
        self.all.values()
    }
}

fn expand(p: &Path, home: &Path) -> PathBuf {
    match p.strip_prefix("~") {
        Ok(rest) => home.join(rest),
        Err(_) => p.to_path_buf(),
    }
    .components()
    .collect()
}

impl Profile {
    /// What it asks for that this node cannot do, with what to write instead.
    fn can_be(&self) -> Result<(), String> {
        let host = self.backend == Backend::Host;
        if host && (self.network != Network::Open || self.nix.is_some()) {
            return Err("a profile on the host has no walls: `network` and `nix` need a sandbox as its backend".into());
        }
        if self.network == Network::Allowlist {
            self.list()?;
        } else if !self.allow.is_empty() || self.audit {
            return Err("`allow` and `audit` belong to network = \"allowlist\"".into());
        }
        let paths = self.readonly.iter().chain(&self.readwrite).chain(&self.denied).chain(&self.state_dir);
        let bad = |p: &&PathBuf| !p.is_absolute() || p.components().any(|c| c == std::path::Component::ParentDir);
        match paths.into_iter().find(bad).filter(|_| !host) {
            // A rule for it would hold nothing.
            Some(p) => Err(format!("{}: write the whole path, without ..", p.display())),
            None => Ok(()),
        }
    }

    /// What of the user's own of a harness its sessions have.
    pub fn files(&self, harness: &dyn Harness) -> &[String] {
        match harness.folder() {
            "claude" => &self.claude_files,
            "pi" => &self.pi_files,
            "codex" => &self.codex_files,
            _ => &[],
        }
    }

    /// The rules that its `allow` gives.
    pub fn list(&self) -> Result<Rules, String> {
        Rules::parse(&self.allow, self.audit)
    }

    /// What of the network a session has by itself: an audit takes nothing from it.
    pub fn by_itself(&self) -> Network {
        if self.network == Network::Allowlist && self.audit { Network::Open } else { self.network }
    }

    /// How far its sessions reach, for a person.
    pub fn reach(&self) -> &'static str {
        match self.by_itself() {
            Network::Open => "reaches the hosts of the network",
            Network::None => "reaches no host at all",
            Network::Allowlist => "reaches the hosts of its list alone",
        }
    }

    /// Whether its sessions reach the Nix daemon.
    pub fn nix(&self) -> bool {
        self.nix.unwrap_or(self.by_itself() == Network::Open)
    }

    /// The state directory of one that is a sandbox.
    pub fn sandboxed(&self) -> Option<&Path> {
        self.state_dir.as_deref().filter(|_| self.backend != Backend::Host)
    }

    /// What it names that comes to nothing, for the log at the start.
    pub fn void(&self, kept: &Kept) -> Vec<String> {
        let paths = self.readonly.iter().chain(&self.readwrite);
        if self.backend == Backend::Host {
            let (own, denied) = (self.state_dir.iter().chain(&self.token_file), &self.denied);
            let all = paths.chain(denied).chain(own);
            return all.map(|p| format!("{} means nothing without a sandbox", p.display())).collect();
        }
        let shut = paths.filter_map(|p| {
            let at = p.display();
            if kept.ours.iter().any(|k| p.starts_with(k)) && !self.shares(p) {
                Some(format!("{at} is saarthi's own and stays out of reach"))
            } else if kept.secrets.contains(p) {
                Some(format!("{at} holds your own login and stays out of reach"))
            } else if kept.harness.contains(p) {
                Some(format!(
                    "{at} has every conversation in it and stays out of reach: name what of it is to be there"
                ))
            } else {
                None
            }
        });
        shut.collect()
    }

    /// The token of a session that runs under none of the hub's: the profile's token file.
    pub fn file_token(&self) -> Result<String, String> {
        let token = match &self.token_file {
            Some(f) => std::fs::read_to_string(f)
                .map_err(|e| format!("reading the profile's token file {}: {e}", f.display()))?,
            None => {
                return Err(format!(
                    "the {} sandbox needs an account: pick one, or set the node's default at the hub",
                    self.name
                ));
            }
        };
        let token = token.trim().to_string();
        if token.is_empty() || axum::http::HeaderValue::from_str(&format!("Bearer {token}")).is_err() {
            return Err(format!("the {} sandbox's Claude token is empty or not valid in a header", self.name));
        }
        Ok(token)
    }

    /// The environment inside: the node's own variables first, then the profile's. A harness that takes accounts of the
    /// hub's gets a dummy token and sends its API requests to the proxy in its own directory.
    pub fn env(&self, user: &str, own: &Own, harness: &dyn Harness) -> Vec<(String, String)> {
        let path: Vec<&str> = self.path.iter().map(String::as_str).chain(SYSTEM_PATH).collect();
        let s = |p: PathBuf| p.to_string_lossy().into_owned();
        let mut env: BTreeMap<String, String> = BTreeMap::from([
            ("PATH".into(), path.join(":")),
            ("HOME".into(), s(own.dir.join("home"))),
            ("USER".into(), user.into()),
            ("TERM".into(), "dumb".into()),
            ("LANG".into(), std::env::var("LANG").unwrap_or_else(|_| "en_US.UTF-8".into())),
            ("TMPDIR".into(), s(own.dir.join("tmp"))),
            ("XDG_CACHE_HOME".into(), s(own.dir.join("home/.cache"))),
        ]);
        env.extend(harness.needs(&own.dir).env);
        // Where there is no proxy it is a name of nothing, and nothing goes there.
        env.extend(harness.api_env(&own.api_socket()));
        env.extend(self.env.clone());
        if cfg!(target_os = "linux") && self.nix() {
            // Without it nix takes the empty directory above the daemon's socket for a store of its own.
            env.entry("NIX_REMOTE".into()).or_insert("daemon".into());
        }
        // Not the profile's to say.
        env.insert(HOOK_SOCKET.into(), s(own.hook_socket()));
        env.insert(crate::own_socket::VARIABLE.into(), s(own.control_socket()));
        env.into_iter().collect()
    }
}

/// A started session process, contained or not: its pipes, and a handle to wait on or kill.
pub struct Child {
    pub pid: u32,
    pub stdin: Box<dyn tokio::io::AsyncWrite + Send + Unpin>,
    pub stdout: Box<dyn tokio::io::AsyncRead + Send + Unpin>,
    pub stderr: Box<dyn tokio::io::AsyncRead + Send + Unpin>,
    pub proc: Proc,
}

pub enum Proc {
    Own(tokio::process::Child),
    #[cfg(all(target_os = "macos", feature = "sandbox"))]
    Seatbelt(mxc_sdk::v1::MxcProcess),
}

/// The node's ends of a program's stdin and stdout. On Linux they are sockets: whatever runs as the same user opens another
/// process's pipe by `/proc/<pid>/fd`, so a command of the session's could read what the node answers there and write answers of its
/// own (EXP-20261228-4pekn0). A socket cannot be opened so.
struct Ends {
    #[cfg(target_os = "linux")]
    stdin: tokio::net::UnixStream,
    #[cfg(target_os = "linux")]
    stdout: tokio::net::UnixStream,
}

impl Ends {
    /// Gives the other ends to a program that is about to start, and a pipe for its stderr.
    fn of(command: &mut tokio::process::Command) -> std::io::Result<Self> {
        command.stderr(std::process::Stdio::piped());
        #[cfg(target_os = "linux")]
        {
            let pair = || {
                let (ours, its) = std::os::unix::net::UnixStream::pair()?;
                ours.set_nonblocking(true)?;
                let its = std::process::Stdio::from(std::os::fd::OwnedFd::from(its));
                std::io::Result::Ok((tokio::net::UnixStream::from_std(ours)?, its))
            };
            let ((stdin, its_in), (stdout, its_out)) = (pair()?, pair()?);
            command.stdin(its_in).stdout(its_out);
            Ok(Self { stdin, stdout })
        }
        #[cfg(not(target_os = "linux"))]
        {
            command.stdin(std::process::Stdio::piped()).stdout(std::process::Stdio::piped());
            Ok(Self {})
        }
    }
}

impl Child {
    /// Of a process that was given the other ends of these. Its command has to be gone, which holds them too.
    #[cfg_attr(target_os = "linux", allow(unused_mut))]
    fn of(mut child: tokio::process::Child, ends: Ends) -> Self {
        #[cfg(target_os = "linux")]
        let Ends { stdin, stdout } = ends;
        #[cfg(not(target_os = "linux"))]
        let (Ends {}, stdin, stdout) = (ends, child.stdin.take().expect("piped"), child.stdout.take().expect("piped"));
        Self {
            pid: child.id().unwrap_or_default(),
            stdin: Box::new(stdin),
            stdout: Box::new(stdout),
            stderr: Box::new(child.stderr.take().expect("piped")),
            proc: Proc::Own(child),
        }
    }
}

impl Proc {
    /// Waits for the process to exit, and says how it ended, in words, and with which code.
    pub async fn wait(&mut self) -> (String, Option<i32>) {
        match self {
            Proc::Own(c) => {
                let ended = c.wait().await;
                (format!("{ended:?}"), ended.ok().and_then(|s| s.code()))
            }
            #[cfg(all(target_os = "macos", feature = "sandbox"))]
            Proc::Seatbelt(p) => loop {
                // mxc's wait blocks; polling keeps the handle free for a kill.
                match p.try_wait() {
                    Ok(Some(code)) => break (format!("exited {code}"), Some(code)),
                    Ok(None) => tokio::time::sleep(std::time::Duration::from_millis(200)).await,
                    Err(e) => break (format!("wait failed: {e}"), None),
                }
            },
        }
    }

    /// Kills the process and the process groups of its tools, which claude starts as group
    /// leaders and which a kill of claude alone leaves running (EXP-20261107-413q82).
    pub fn kill(&mut self, pid: u32) {
        let groups = tool_groups(pid);
        match self {
            Proc::Own(c) => {
                let _ = c.start_kill();
            }
            #[cfg(all(target_os = "macos", feature = "sandbox"))]
            Proc::Seatbelt(p) => {
                let _ = p.kill();
            }
        }
        for g in groups {
            // SAFETY: a plain syscall on a group id read from the process table.
            unsafe { libc::killpg(g, libc::SIGKILL) };
        }
    }
}

/// The process groups of `pid`'s descendants, other than the node's own.
pub fn tool_groups(pid: u32) -> Vec<libc::pid_t> {
    use sysinfo::{Pid, ProcessRefreshKind, ProcessesToUpdate, System};
    let mut sys = System::new();
    sys.refresh_processes_specifics(ProcessesToUpdate::All, true, ProcessRefreshKind::nothing().without_tasks());
    let mut found = vec![Pid::from_u32(pid)];
    let mut i = 0;
    while i < found.len() {
        let parent = found[i];
        found.extend(sys.processes().iter().filter(|(_, p)| p.parent() == Some(parent)).map(|(child, _)| *child));
        i += 1;
    }
    // SAFETY: getpgrp and getpgid only read.
    let own = unsafe { libc::getpgrp() };
    let mut groups: Vec<libc::pid_t> = found[1..]
        .iter()
        .map(|p| unsafe { libc::getpgid(p.as_u32() as libc::pid_t) })
        .filter(|g| *g > 0 && *g != own)
        .collect();
    groups.sort();
    groups.dedup();
    groups
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use saarthi_harness::claude::Claude;

    const FILE: &str = r#"
[profiles.sandbox]
backend = "seatbelt"
description = "confined"
state_dir = "~/.local/state/saarthi/sandbox"
token_file = "~/.config/saarthi/claude-oauth-token"
path = ["~/.nix-profile/bin", "/etc/profiles/per-user/me/bin"]
readonly = ["~/.config/git"]
claude_files = ["CLAUDE.md", "skills"]
env = { GIT_CONFIG_GLOBAL = "~/.config/git/config", INDEX = "https://pypi.example/simple/" }

[profiles.plain]
backend = "host"
"#;

    #[test]
    fn a_profiles_file_parses_with_home_expanded() {
        let home = Path::new("/home/me");
        let mut p = Profiles::parse(FILE, home).unwrap();
        p.check();
        if !cfg!(all(target_os = "macos", feature = "sandbox")) {
            // It costs that profile and not the file.
            assert!(p.get("sandbox").unwrap_err().contains("is refused on this node"));
            assert!(p.get("plain").unwrap().is_some());
            return;
        }
        let s = p.get("sandbox").unwrap().unwrap();
        assert_eq!(s.backend, Backend::Seatbelt);
        assert_eq!(s.state_dir.as_deref(), Some(Path::new("/home/me/.local/state/saarthi/sandbox")));
        let own = s.own("0a1b2c3d-4e5f-4789-8abc-def012345678").unwrap();
        assert_eq!(own.claude(), Path::new("/home/me/.local/state/saarthi/sandbox/s/0a1b2c3d4e5f4789/claude"));
        assert_eq!(s.path[0], "/home/me/.nix-profile/bin");
        assert_eq!(s.env["GIT_CONFIG_GLOBAL"], "/home/me/.config/git/config");
        assert_eq!(s.env["INDEX"], "https://pypi.example/simple/");
        assert!(p.get("").unwrap().is_none(), "the empty name is the host");
        assert!(p.get("plain").unwrap().unwrap().own("x").is_none());
        assert!(p.get("nope").is_err());
    }

    #[test]
    fn profiles_that_could_not_run_are_refused() {
        let home = Path::new("/h");
        let bad = |t: &str| Profiles::parse(t, home).unwrap_err();
        assert!(bad("[profiles.x]\nbackend = \"host\"\nbogus = 1\n").contains("bogus"));
        assert!(bad("[profiles.\"a b\"]\nbackend = \"host\"\n").contains("letters"));
        if cfg!(target_os = "macos") {
            assert!(bad("[profiles.x]\nbackend = \"seatbelt\"\ntoken_file = \"/t\"\n").contains("state_dir"));
            // Without a token file a sandbox loads, and runs only under a token from the hub.
            let tokenless =
                Profiles::parse("[profiles.x]\nbackend = \"seatbelt\"\nstate_dir = \"/s\"\n", home).unwrap();
            let x = tokenless.get("x").unwrap().unwrap();
            assert!(x.file_token().unwrap_err().contains("needs an account"));
            let two = "[profiles.a]\nbackend = \"seatbelt\"\nstate_dir = \"/s\"\ntoken_file = \"/t\"\n\
                       [profiles.b]\nbackend = \"seatbelt\"\nstate_dir = \"/s\"\ntoken_file = \"/t\"\n";
            assert!(bad(two).contains("same state_dir"));
        }
    }

    /// One that this node cannot hold to what it says is refused by its name, and never started with less.
    #[test]
    fn a_profile_that_asks_for_what_is_not_there_is_refused_with_what_to_write() {
        let backend = if cfg!(target_os = "macos") { "seatbelt" } else { "bubblewrap" };
        let of = |more: &str| {
            let text = format!("[profiles.x]\nbackend = \"{backend}\"\nstate_dir = \"/s\"\n{more}\n");
            Profiles::parse(&text, Path::new("/h")).unwrap()
        };
        for (more, why) in [
            ("network = \"allowlist\"\nallow = [\"github.com\"]", "write a host with its port"),
            ("allow = [\"github.com:443\"]", "belong to network"),
            ("denied = [\"~/a/../b\"]", "without .."),
            ("readonly = [\"b\"]", "the whole path"),
        ] {
            let refused = of(more).get("x").unwrap_err();
            assert!(refused.contains(why), "{refused}");
        }
        let host = Profiles::parse("[profiles.x]\nbackend = \"host\"\nnetwork = \"none\"\n", Path::new("/h")).unwrap();
        assert!(host.get("x").unwrap_err().contains("no walls"));

        let nix = |more: &str| of(more).get("x").unwrap().unwrap().nix();
        assert!(nix("") && nix("network = \"open\"") && nix("network = \"none\"\nnix = true"));
        assert!(!nix("network = \"none\"") && !nix("nix = false"));
    }

    #[test]
    fn the_sandbox_sees_its_state_the_work_and_the_store_but_not_other_sessions() {
        let dir = tempfile::tempdir().unwrap();
        let token = dir.path().join("token");
        std::fs::write(&token, "tok-123\n").unwrap();
        let text = format!(
            "[profiles.s]\nbackend = \"seatbelt\"\nstate_dir = \"{}\"\ntoken_file = \"{}\"\n\
             path = [\"/p/bin\"]\nclaude_files = [\"CLAUDE.md\"]\nenv = {{ TERM = \"xterm\", SAARTHI_SOCKET = \"/another\" }}\n",
            dir.path().join("state").display(),
            token.display()
        );
        let p = Profiles::parse(&text, dir.path()).unwrap();
        let s = p.get("s").unwrap().unwrap();
        assert_eq!(s.file_token().unwrap(), "tok-123");
        std::fs::write(&token, "a\nb").unwrap();
        assert!(s.file_token().unwrap_err().contains("not valid"));
        let own = s.own("0a1b2c3d-4e5f").unwrap();
        let env: BTreeMap<_, _> = s.env("me", &own, &Claude).into_iter().collect();
        // The token never goes inside: a dummy, and the proxy's socket.
        assert_eq!(env["CLAUDE_CODE_OAUTH_TOKEN"], crate::claude_api::DUMMY_TOKEN);
        assert_eq!(env["ANTHROPIC_UNIX_SOCKET"], own.api_socket().to_string_lossy());
        assert_eq!(env[HOOK_SOCKET], own.hook_socket().to_string_lossy());
        assert_eq!(env["SAARTHI_SOCKET"], own.control_socket().to_string_lossy());
        assert_eq!(env["ANTHROPIC_BASE_URL"], "http://api.anthropic.com");
        assert!(!env.values().any(|v| v.contains("tok-123")));
        assert_eq!(env["PATH"], "/p/bin:/usr/bin:/bin:/usr/sbin:/sbin");
        assert_eq!(env["CLAUDE_CONFIG_DIR"], own.claude().to_string_lossy());
        assert_eq!(env["TMPDIR"], own.dir.join("tmp").to_string_lossy());
        assert_eq!(env["TERM"], "xterm", "the profile's environment wins");
        let user_claude = dir.path().join("uc");
        std::fs::create_dir_all(&user_claude).unwrap();
        std::fs::write(user_claude.join("CLAUDE.md"), "be kind").unwrap();
        let files = ["CLAUDE.md".to_string()];
        own.prepare(&Claude, &files, &user_claude).unwrap();
        own.prepare(&Claude, &files, &user_claude).unwrap();
        assert_eq!(std::fs::read_to_string(own.claude().join("CLAUDE.md")).unwrap(), "be kind");

        // One memory for a project's sessions, each with a link to it.
        let records = Claude.records().unwrap();
        let memory = own.remember(records, Path::new("/work/app")).unwrap().unwrap();
        assert_eq!(memory, dir.path().join("state/claude/projects/-work-app/memory"));
        std::fs::write(memory.join("a.md"), "known").unwrap();
        let other = s.own("ffff").unwrap();
        other.prepare(&Claude, &files, &user_claude).unwrap();
        other.remember(records, Path::new("/work/app")).unwrap();
        let read = std::fs::read_to_string(other.claude().join("projects/-work-app/memory/a.md"));
        assert_eq!(read.unwrap(), "known");

        // What a session put in the place of its own directories leads the node nowhere.
        let elsewhere = dir.path().join("elsewhere");
        std::fs::create_dir(&elsewhere).unwrap();
        std::fs::rename(own.claude(), own.dir.join("was")).unwrap();
        std::os::unix::fs::symlink(&elsewhere, own.claude()).unwrap();
        assert!(own.prepare(&Claude, &files, &user_claude).unwrap_err().contains("is a link"));
        assert!(own.make(&own.claude().join("projects/x")).unwrap_err().contains("leads out"));
        assert_eq!(std::fs::read_dir(&elsewhere).unwrap().count(), 0);
    }

    /// What is the session's own lies in what is kept from the others, and what the profile denies it does not have,
    /// however it was granted.
    #[test]
    fn the_last_rule_of_a_path_is_the_one_that_is_meant() {
        let p: Profile = toml::from_str(
            "backend = \"seatbelt\"\nstate_dir = \"/h/st/box\"\nreadonly = [\"/h/w/ref\", \"/h\", \"/h/.claude\", \"/h/.claude/projects\", \"/h/.claude/.credentials.json\"]\n\
             readwrite = [\"/h/w\", \"/h/st\", \"/h/st/box/caches\"]\ndenied = [\"/h/w/ref/key\"]\nclaude_files = [\"CLAUDE.md\"]\n",
        )
        .unwrap();
        let kept = Kept {
            ours: vec!["/h/st".into()],
            harness: vec!["/h/.claude".into()],
            secrets: vec!["/h/.claude/.credentials.json".into(), "/h/.claude.json".into()],
        };
        let start = |cwd: &'static str| Start {
            cwd: Path::new(cwd),
            own: Path::new("/h/st/box/s/1"),
            memory: Some(Path::new("/h/st/box/claude/projects/-h-w/memory")),
            files: vec!["/u/.claude/CLAUDE.md".into()],
            kept: &kept,
        };
        let all = rules(&p, &start("/h/w/app")).unwrap();
        let may = |path: &str| all.iter().rev().find(|r| Path::new(path).starts_with(&r.path)).map(|r| r.may);
        for (path, is) in [
            ("/h/x", Some(May::Read)),
            ("/h/w/a", Some(May::Write)),
            ("/h/w/ref/a", Some(May::Read)),
            ("/h/w/ref/key", Some(May::Nothing)),
            ("/h/st/run/control.sock", Some(May::Never)),
            ("/h/.claude/history.jsonl", Some(May::Never)),
            ("/h/.claude/projects/-w/x.jsonl", Some(May::Read)),
            ("/h/.claude/.credentials.json", Some(May::Never)),
            ("/h/.claude.json", Some(May::Never)),
            ("/h/st/box/s/1/claude/x", Some(May::Write)),
            ("/h/st/box/s/2/claude/x", Some(May::Never)),
            ("/h/st/box/claude/projects/-h-w/x.jsonl", Some(May::Never)),
            ("/h/st/box/claude/projects/-h-w/memory/a.md", Some(May::Write)),
            ("/h/st/box/caches/npm", Some(May::Write)),
            ("/h/st/box/token", Some(May::Never)),
            ("/u/.claude/CLAUDE.md", Some(May::Read)),
            ("/u/.claude/history.jsonl", None),
            ("/nix/var/nix/daemon-socket/socket", Some(May::Connect)),
        ] {
            assert_eq!(may(path), is, "{path}");
        }
        let void = p.void(&kept);
        assert_eq!(void.len(), 3, "{void:?}");
        assert!(void[0].contains("every conversation") && void[1].contains("your own login"), "{void:?}");
        assert_eq!(void[2], "/h/st is saarthi's own and stays out of reach");
        let host = Profile { backend: Backend::Host, ..p.clone() };
        assert_eq!(host.void(&kept).len(), 10);
        assert!(rules(&p, &start("/h/st/uploads")).unwrap_err().contains("start the session elsewhere"));
        assert!(rules(&p, &start("/h/.claude")).unwrap_err().contains("start the session elsewhere"));
    }

    /// Whether a seatbelt sandbox can start here: not inside another one, such as the
    /// profile Nix runs builders under on macOS even without its own sandbox.
    #[cfg(all(target_os = "macos", feature = "sandbox"))]
    pub fn seatbelt_available() -> bool {
        use mxc_sdk::v1::{self, ContainerRequest, Containment};
        let request = ContainerRequest {
            containment: Containment::Seatbelt(Default::default()),
            ..ContainerRequest::new("/usr/bin/true")
        };
        match v1::run(request, Default::default()) {
            Ok(_) => true,
            Err(e) => {
                eprintln!("seatbelt is not available here, skipping: {e}");
                false
            }
        }
    }

    #[tokio::test]
    async fn a_kill_reaches_the_tool_process_groups() {
        // A stand-in for claude with a tool below it, in a process group that is not the
        // node's, as claude's tools are; a kill of the stand-in alone would leave the tool.
        let dir = tempfile::tempdir().unwrap();
        let marker = dir.path().join("tool.pid");
        let script = format!("sleep 300 & echo $! > '{}'; wait", marker.display());
        let child = tokio::process::Command::new("/bin/sh").arg("-c").arg(script).process_group(0).spawn().unwrap();
        let pid = child.id().unwrap();
        let tool = loop {
            if let Ok(s) = std::fs::read_to_string(&marker)
                && let Ok(p) = s.trim().parse::<i32>()
            {
                break p;
            }
            tokio::time::sleep(std::time::Duration::from_millis(20)).await;
        };
        assert_eq!(tool_groups(pid), vec![pid as libc::pid_t]);
        let mut proc = Proc::Own(child);
        proc.kill(pid);
        proc.wait().await;
        let gone = |p: i32| unsafe { libc::kill(p, 0) } != 0;
        for _ in 0..50 {
            if gone(tool) {
                return;
            }
            tokio::time::sleep(std::time::Duration::from_millis(20)).await;
        }
        panic!("the tool outlived the kill");
    }
}
