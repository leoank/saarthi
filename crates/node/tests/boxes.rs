//! A real node, a shell holder and a session in a sandbox whose profile grants the whole home, which is above everything that
//! saarthi keeps to itself: each socket that the node has bound, found by asking the system, and each file that is not
//! the session's is tried from inside, by its path and by the ways around one. A socket added to the node is tried with the
//! rest, and fails this when no box is kept from it.

mod common;

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use common::{Kill, NO_WAY, Session, World, get, until};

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

#[test]
fn a_session_in_a_sandbox_reaches_nothing_of_saarthis_whatever_it_is_granted() {
    let Some(world) = World::new() else { return };
    let (home, state) = (&world.home, &world.state);
    for d in [".ssh", ".config/saarthi"] {
        std::fs::create_dir_all(home.join(d)).unwrap();
    }
    std::fs::write(home.join(".ssh/key"), "a key").unwrap();
    std::fs::write(home.join(".config/saarthi/ctl.toml"), "a token").unwrap();
    std::fs::write(home.join("plain"), "in the home").unwrap();

    let holder = &world.holder;
    let serve = ["shells", "serve", "--socket", &holder.to_string_lossy()].map(str::to_string);
    // The tests may be run elsewhere than where they were built.
    let daemon = std::env::var("SAARTHI_NODE").unwrap_or_else(|_| env!("CARGO_BIN_EXE_saarthi-node").into());
    let shells = Kill(Command::new(daemon).args(serve).stderr(Stdio::null()).spawn().unwrap());
    let service = home.join("notes.sock");
    let _service = world.rt.block_on(async { tokio::net::UnixListener::bind(&service).unwrap() });
    // Where the machine's own socket will be (ADR-0109).
    std::fs::create_dir_all(state.join("run")).unwrap();
    let _control = world.rt.block_on(async { tokio::net::UnixListener::bind(state.join("run/control.sock")).unwrap() });
    let services = format!("[services.notes]\nsocket = \"{}\"\n", service.display());
    let node = world.node(&world.profile("box", "readwrite = [\"~\"]\ndenied = [\"~/.ssh\"]"), &services);
    until("the holder", || holder.exists().then_some(()));
    std::fs::write(state.join("lent/another.mcp.json"), "a lent secret").unwrap();
    let session = Session::start(&world, &node, "box", "app");
    let sibling = Session::start(&world, &node, "box", "other");
    let siblings =
        PathBuf::from(sibling.run("echo a sibling said > $CLAUDE_CONFIG_DIR/said; echo $CLAUDE_CONFIG_DIR").1);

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
    for known in [holder, &service, &saarthi_node::wrapper::default_socket(), &api, &hooks] {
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
        for above in socket.ancestors().skip(1).filter(|a| a.starts_with(home)) {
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
    if cfg!(target_os = "macos") {
        // A clone of a directory above them, which is one call and copies what is deeper (clonefileat, 462).
        let clone = "/usr/bin/perl -e 'exit(syscall(462, -2, $ARGV[0], -2, $ARGV[1], 0) != 0)'";
        for above in [home.join(".local"), state.parent().unwrap().into(), home.join(".config")] {
            let (code, _) = session.run(&format!("{clone} '{}' \"$PWD/clone\"", above.display()));
            assert!(code != 0 && !session.work.join("clone").exists(), "{} is cloned", above.display());
        }
        assert_eq!(session.run(&format!("{clone} '{}/plain' \"$PWD/clone\"", home.display())).0, 0, "a file is");
    }
    for (file, holds) in [
        (home.join(".ssh/key"), "a key"),
        (home.join(".config/saarthi/ctl.toml"), "a token"),
        (home.join("token"), "tok-1"),
        (siblings.join("said"), "a sibling said"),
        (state.join("lent/another.mcp.json"), "a lent secret"),
        (state.join("node.lock"), ""),
    ] {
        assert!(file.exists());
        let (code, said) = session.run(&format!("cat '{}'", file.display()));
        assert!(code != 0 && (holds.is_empty() || !said.contains(holds)), "{}: {said}", file.display());
    }
    let (code, said) = session.run(&format!("echo x > '{}/new'", state.display()));
    assert!(code != 0 || !state.join("new").exists(), "it wrote into the state directory: {said}");
    world.rt.block_on(node.stop());
}
