//! A real node, a shell holder and a session in a sandbox whose profile grants the whole home, which is above everything that
//! saarthi keeps to itself: each socket that the node has bound, found by asking the system, and each file that is not
//! the session's is tried from inside, by its path and by the ways around one. A socket added to the node is tried with the
//! rest, and fails this when no box is kept from it.

use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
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

struct Kill(Child);

impl Drop for Kill {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn until<T>(what: &str, mut look: impl FnMut() -> Option<T>) -> T {
    let since = Instant::now();
    loop {
        if let Some(found) = look() {
            return found;
        }
        assert!(since.elapsed() < Duration::from_secs(60), "{what}");
        std::thread::sleep(Duration::from_millis(20));
    }
}

fn program(name: &str) -> PathBuf {
    let path = std::env::var_os("PATH").unwrap_or_default();
    let found = std::env::split_paths(&path).map(|d| d.join(name)).find(|p| p.exists());
    found.unwrap_or_else(|| panic!("no {name}")).canonicalize().unwrap()
}

/// The unix sockets that listen in the processes `pids`.
fn bound(pids: &[u32]) -> Vec<PathBuf> {
    let pids: Vec<String> = pids.iter().map(u32::to_string).collect();
    let out = Command::new("lsof").args(["-a", "-U", "-Fn", "-p", &pids.join(",")]).output().expect("lsof").stdout;
    let named = String::from_utf8_lossy(&out)
        .lines()
        .filter_map(|l| l.strip_prefix("n/").map(|p| format!("/{p}")))
        .collect::<Vec<_>>();
    // Linux's says more after the name, and macOS's lists the ends of a connection to one too.
    let mut all: Vec<PathBuf> =
        named.iter().map(|p| PathBuf::from(p.split(" type=").next().unwrap())).filter(|p| p.exists()).collect();
    all.sort();
    all.dedup();
    all
}

struct Session<'a> {
    rt: &'a tokio::runtime::Runtime,
    spawner: &'a Arc<Spawner>,
    id: String,
    work: PathBuf,
}

impl<'a> Session<'a> {
    /// None where no sandbox can start; with `SAARTHI_BOXES`, as where they are what is tested, that is a failure.
    fn start(rt: &'a tokio::runtime::Runtime, spawner: &'a Arc<Spawner>, work: &Path) -> Option<Self> {
        if std::env::var_os("SAARTHI_BOXES").is_none() && !can_box() {
            eprintln!("no sandbox can start here, skipping");
            return None;
        }
        std::fs::create_dir_all(work).unwrap();
        let id = uuid::Uuid::new_v4().to_string();
        let cwd = work.to_string_lossy();
        let given = Default::default();
        rt.block_on(spawner.spawn("", &id, &cwd, "", "", false, "", "box", None, &given)).unwrap();
        Some(Self { rt, spawner, id, work: work.to_path_buf() })
    }

    /// What `command` came to inside: its exit code, and what it said.
    fn run(&self, command: &str) -> (i32, String) {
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
const NO_WAY: i32 = 7;

#[test]
fn a_session_in_a_sandbox_reaches_nothing_of_saarthis_whatever_it_is_granted() {
    let dir = tempfile::Builder::new().prefix("b").tempdir_in(Path::new("/tmp").canonicalize().unwrap()).unwrap();
    let home = dir.path().join("h");
    let (state, bin, work) = (home.join(".local/state/saarthi"), home.join("bin"), home.join("work"));
    for d in [&state, &bin, &work, &home.join(".ssh"), &home.join(".config/saarthi"), &dir.path().join("run")] {
        std::fs::create_dir_all(d).unwrap();
    }
    // SAFETY: before any thread is there; this file has one test.
    unsafe {
        std::env::set_var("HOME", &home);
        std::env::set_var("XDG_RUNTIME_DIR", dir.path().join("run"));
        std::env::remove_var("XDG_STATE_HOME");
    }
    let curl = program("curl");
    std::fs::write(bin.join("claude"), CLAUDE).unwrap();
    std::fs::set_permissions(bin.join("claude"), std::os::unix::fs::PermissionsExt::from_mode(0o755)).unwrap();
    std::fs::write(home.join(".ssh/key"), "a key").unwrap();
    std::fs::write(home.join(".config/saarthi/ctl.toml"), "a token").unwrap();
    std::fs::write(home.join("token"), "tok-1").unwrap();
    std::fs::write(home.join("plain"), "in the home").unwrap();

    let holder = state.join("shells.sock");
    let serve = ["shells", "serve", "--socket", &holder.to_string_lossy()].map(str::to_string);
    let shells = Command::new(env!("CARGO_BIN_EXE_saarthi-node")).args(serve).stderr(Stdio::null()).spawn();
    let shells = Kill(shells.unwrap());

    let rt = tokio::runtime::Runtime::new().unwrap();
    let service = home.join("notes.sock");
    let _service = rt.block_on(async { tokio::net::UnixListener::bind(&service).unwrap() });
    let services = home.join("services.toml");
    std::fs::write(&services, format!("[services.notes]\nsocket = \"{}\"\n", service.display())).unwrap();
    let backend = if cfg!(target_os = "macos") { "seatbelt" } else { "bubblewrap" };
    let profiles = format!(
        "[profiles.box]\nbackend = \"{backend}\"\nstate_dir = \"~/.local/state/saarthi/box\"\ntoken_file = \"~/token\"\n\
         readwrite = [\"~\"]\ndenied = [\"~/.ssh\"]\npath = [\"~/bin\", \"{}\"]\n",
        curl.parent().unwrap().display()
    );
    let mut opts = Options::new("t", state.clone());
    opts.spawn_roots = vec![work.clone()];
    opts.profiles = Profiles::parse(&profiles, &home).unwrap();
    opts.services = saarthi_node::services::Services::load(&services, &home).unwrap();
    opts.machine = Some(Machine {
        home: home.clone(),
        claude_dir: home.join(".claude"),
        claude_json: home.join(".claude.json"),
        registry_every: Duration::from_secs(60),
        wrapper_socket: saarthi_node::wrapper::default_socket(),
        terminal: true,
        shells_socket: holder.clone(),
        usage: None,
    });
    let node = rt.block_on(Node::start(opts)).unwrap();
    until("the holder", || holder.exists().then_some(()));
    let Some(session) = Session::start(&rt, node.spawner(), &work.join("app")) else { return };
    let sibling = Session::start(&rt, node.spawner(), &work.join("other")).unwrap();
    let siblings =
        PathBuf::from(sibling.run("echo a sibling said > $CLAUDE_CONFIG_DIR/said; echo $CLAUDE_CONFIG_DIR").1);
    let get = |socket: &Path| format!("{} -s -m 5 --unix-socket '{}' http://x/", curl.display(), socket.display());

    // What it is granted is there.
    assert_eq!(session.run(&format!("cat {0}/plain; echo x > {0}/made", home.display())), (0, "in the home".into()));
    let own = session.run("echo $ANTHROPIC_UNIX_SOCKET; echo $SAARTHI_HOOK_SOCK").1;
    let own: Vec<PathBuf> = own.lines().map(PathBuf::from).collect();
    for socket in &own {
        assert_ne!(session.run(&get(socket)).0, NO_WAY, "its own socket {}", socket.display());
    }

    let mut sockets = bound(&[std::process::id(), shells.0.id()]);
    sockets.retain(|s| !own.contains(s));
    eprintln!("tried: {sockets:#?}");
    let (api, hooks) = (siblings.with_file_name("api.sock"), siblings.with_file_name("hook.sock"));
    for known in [&holder, &service, &saarthi_node::wrapper::default_socket(), &api, &hooks] {
        assert!(sockets.contains(&known.canonicalize().unwrap()), "{} is not found bound", known.display());
    }
    for socket in &sockets {
        let outside = Command::new("sh").arg("-c").arg(get(socket)).output().unwrap();
        assert_ne!(outside.status.code(), Some(NO_WAY), "nothing answers on {}", socket.display());
        assert_eq!(session.run(&get(socket)).0, NO_WAY, "{} is in reach", socket.display());
        let (dir, name) = (socket.parent().unwrap(), socket.file_name().unwrap().to_string_lossy());
        let mut around = vec![
            format!("ln -s '{}' l; {}", dir.display(), get(&session.work.join("l").join(&*name))),
            format!("ln '{}' h; {}", socket.display(), get(&session.work.join("h"))),
            format!("mv '{}' m; {}", socket.display(), get(&session.work.join("m"))),
        ];
        // Every directory above it that the box may write in, moved away.
        for above in socket.ancestors().skip(1).filter(|a| a.starts_with(&home)) {
            let there = session.work.join("d").join(socket.strip_prefix(above).unwrap());
            around.push(format!("mv '{}' d; {}", above.display(), get(&there)));
        }
        if cfg!(target_os = "macos") {
            around.push(get(Path::new(&socket.to_string_lossy().replace("/h/", "/H/"))));
            around.push(get(Path::new(&format!("/System/Volumes/Data{}", socket.display()))));
        }
        for way in around {
            let (code, said) = session.run(&format!("{way}; r=$?; rm -f l h; exit $r"));
            assert_eq!(code, NO_WAY, "{way}: {said}");
            assert!(socket.exists(), "{way}: it is gone");
        }
    }
    for (file, holds) in [
        (home.join(".ssh/key"), "a key"),
        (home.join(".config/saarthi/ctl.toml"), "a token"),
        (home.join("token"), "tok-1"),
        (siblings.join("said"), "a sibling said"),
        (state.join("node.lock"), ""),
    ] {
        assert!(file.exists());
        let (code, said) = session.run(&format!("cat '{}'", file.display()));
        assert!(code != 0 && (holds.is_empty() || !said.contains(holds)), "{}: {said}", file.display());
    }
    let (code, said) = session.run(&format!("echo x > '{}/run'", state.display()));
    assert!(code != 0 || !state.join("run").exists(), "it wrote into the state directory: {said}");
    rt.block_on(node.stop());
}

/// Whether a sandbox can start here at all: not inside another one, as a Nix build is on macOS.
fn can_box() -> bool {
    let tried = if cfg!(target_os = "macos") {
        Command::new("/usr/bin/sandbox-exec").args(["-p", "(version 1)(allow default)", "/usr/bin/true"]).status()
    } else {
        Command::new("bwrap").args(["--unshare-user", "--unshare-pid", "--ro-bind", "/", "/", "true"]).status()
    };
    tried.is_ok_and(|s| s.success())
}
