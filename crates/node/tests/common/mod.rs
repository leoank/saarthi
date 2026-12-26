//! A home of a test's own, a node in it, and sessions in sandboxes whose program runs what the test says.
#![allow(dead_code)]

use std::path::{Path, PathBuf};
use std::process::{Child, Command};
use std::sync::Arc;
use std::time::{Duration, Instant};

use saarthi_node::containment::Profiles;
use saarthi_node::node::{Machine, Node, Options};
use saarthi_node::spawner::Spawner;

/// A stand-in for claude: at each prompt it runs what is in `cmd` of its directory.
const CLAUDE: &str = r#"#!/bin/sh
while IFS= read -r line; do
  case "$line" in *'"type":"user"'*)
    sh ./cmd > ./out 2>&1; echo "code=$?" >> ./out; mv ./out ./done
    echo '{"type":"result","subtype":"success"}' ;;
  esac
done
"#;

pub struct Kill(pub Child);

impl Drop for Kill {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

pub fn until<T>(what: &str, mut look: impl FnMut() -> Option<T>) -> T {
    let since = Instant::now();
    loop {
        if let Some(found) = look() {
            return found;
        }
        assert!(since.elapsed() < Duration::from_secs(60), "{what}");
        std::thread::sleep(Duration::from_millis(20));
    }
}

pub fn program(name: &str) -> PathBuf {
    let path = std::env::var_os("PATH").unwrap_or_default();
    let found = std::env::split_paths(&path).map(|d| d.join(name)).find(|p| p.exists());
    found.unwrap_or_else(|| panic!("no {name}")).canonicalize().unwrap()
}

pub struct Session<'a> {
    rt: &'a tokio::runtime::Runtime,
    spawner: &'a Arc<Spawner>,
    pub id: String,
    pub work: PathBuf,
}

impl<'a> Session<'a> {
    /// Under `profile`, in a directory of its own.
    pub fn start(world: &'a World, node: &'a Node, profile: &str, name: &str) -> Self {
        let work = world.home.join("work").join(name);
        std::fs::create_dir_all(&work).unwrap();
        let id = uuid::Uuid::new_v4().to_string();
        let (cwd, given) = (work.to_string_lossy(), Default::default());
        let started = node.spawner().spawn("", &id, &cwd, "", "", false, "", profile, None, &given);
        world.rt.block_on(started).unwrap();
        Self { rt: &world.rt, spawner: node.spawner(), id, work }
    }

    /// What `command` came to inside: its exit code, and what it said.
    pub fn run(&self, command: &str) -> (i32, String) {
        std::fs::write(self.work.join("cmd"), command).unwrap();
        self.rt.block_on(self.spawner.prompt(&self.id, "go")).unwrap();
        let done = self.work.join("done");
        let said = until(command, || std::fs::read_to_string(&done).ok());
        std::fs::remove_file(done).unwrap();
        let (said, code) = said.trim_end().rsplit_once("code=").expect("its exit code");
        (code.parse().unwrap(), said.trim().to_string())
    }
}

/// curl's code for a socket that it could not connect to; anything else came after that.
pub const NO_WAY: i32 = 7;

pub const BACKEND: &str = if cfg!(target_os = "macos") { "seatbelt" } else { "bubblewrap" };

/// One a test process, as a node finds the home in the environment.
pub struct World {
    pub home: PathBuf,
    pub state: PathBuf,
    pub holder: PathBuf,
    pub rt: tokio::runtime::Runtime,
    dir: tempfile::TempDir,
}

impl World {
    /// None where no sandbox can start; with `SAARTHI_BOXES`, as where they are what is tested, that is a failure.
    pub fn new() -> Option<Self> {
        if std::env::var_os("SAARTHI_BOXES").is_none() && !can_box() {
            eprintln!("no sandbox can start here, skipping");
            return None;
        }
        Some(Self::bare())
    }

    /// One whether they can or not.
    pub fn bare() -> Self {
        let dir = tempfile::Builder::new().prefix("b").tempdir_in(Path::new("/tmp").canonicalize().unwrap()).unwrap();
        let home = dir.path().join("h");
        let state = home.join(".local/state/saarthi");
        for d in [&state, &home.join("bin"), &home.join("work"), &dir.path().join("run")] {
            std::fs::create_dir_all(d).unwrap();
        }
        // SAFETY: before any thread is there that reads them.
        unsafe {
            std::env::set_var("HOME", &home);
            std::env::set_var("XDG_RUNTIME_DIR", dir.path().join("run"));
            std::env::remove_var("XDG_STATE_HOME");
        }
        std::fs::write(home.join("bin/claude"), CLAUDE).unwrap();
        let may = std::os::unix::fs::PermissionsExt::from_mode(0o755);
        std::fs::set_permissions(home.join("bin/claude"), may).unwrap();
        std::fs::write(home.join("token"), "tok-1").unwrap();
        // Outside a sandbox it is found by this home's login shell, before the one that the machine has.
        std::fs::write(home.join(".profile"), format!("PATH=\"{}:$PATH\"\n", home.join("bin").display())).unwrap();
        let rt = tokio::runtime::Runtime::new().unwrap();
        Self { holder: state.join("shells.sock"), home, state, rt, dir }
    }

    /// A sandbox's profile, with what the test adds.
    pub fn profile(&self, name: &str, more: &str) -> String {
        let path = std::env::var_os("PATH").unwrap_or_default();
        let path: Vec<_> = std::env::split_paths(&path).map(|d| format!("{:?}", d.to_string_lossy())).collect();
        format!(
            "[profiles.{name}]\nbackend = \"{BACKEND}\"\nstate_dir = \"~/.local/state/saarthi/{name}\"\n\
             token_file = \"~/token\"\nreadonly = [\"~/bin\"]\npath = [\"~/bin\", {}]\n{more}\n",
            path.join(", ")
        )
    }

    pub fn node(&self, profiles: &str, services: &str) -> Node {
        let mut opts = Options::new("t", self.state.clone());
        opts.spawn_roots = vec![self.home.join("work")];
        opts.shell = "/bin/sh".into();
        opts.profiles = Profiles::parse(profiles, &self.home).unwrap();
        let file = self.home.join("services.toml");
        std::fs::write(&file, services).unwrap();
        opts.services = saarthi_node::services::Services::load(&file, &self.home).unwrap();
        opts.reach = Some(daemon());
        // That of the flake, and not one that this machine may have; the dev shell and the checks name it.
        opts.pi = std::env::var("SAARTHI_TEST_PI").unwrap_or("no pi here".into());
        // As a machine that has yet to join, which has its own socket already.
        opts.identity = Some(self.state.join("identity.toml"));
        opts.machine = Some(Machine {
            home: self.home.clone(),
            claude_dir: self.home.join(".claude"),
            claude_json: self.home.join(".claude.json"),
            registry_every: Duration::from_millis(100),
            wrapper_socket: saarthi_node::wrapper::default_socket(),
            terminal: true,
            shells_socket: self.holder.clone(),
            usage: None,
        });
        self.rt.block_on(Node::start(opts)).unwrap()
    }
}

/// The `saarthi-node` program; the tests may be run elsewhere than where they were built.
pub fn daemon() -> PathBuf {
    std::env::var_os("SAARTHI_NODE").map_or_else(|| env!("CARGO_BIN_EXE_saarthi-node").into(), PathBuf::from)
}

/// Asks what listens on `socket`.
pub fn get(socket: &Path) -> String {
    format!("{} -s --noproxy '*' -m 5 --unix-socket '{}' http://x/", program("curl").display(), socket.display())
}

/// Whether a sandbox can start here at all: not inside another one, as a Nix build is on macOS.
fn can_box() -> bool {
    // Inside another sandbox, as a Nix build is on macOS, one that allows all starts and one that denies does not.
    const DENIES: &str = "(version 1)(deny default)(allow process*)(allow file-read*)";
    if cfg!(target_os = "linux") {
        return saarthi_node::containment::bubblewrap::ready(saarthi_node::containment::Network::Open).is_ok();
    }
    let mut tried = Command::new("/usr/bin/sandbox-exec");
    tried.args(["-p", DENIES, "/usr/bin/true"]).status().is_ok_and(|s| s.success())
}
