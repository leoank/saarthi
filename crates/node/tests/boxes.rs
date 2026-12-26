//! A real node, a shell holder and a session in a sandbox whose profile grants the whole home, or on Linux each directory of
//! it, which is above everything that saarthi keeps to itself: each socket that the node has bound, found by asking the system, and each file that is not
//! the session's is tried from inside, by its path and by the ways around one. A socket added to the node is tried with the
//! rest, and fails this when no box is kept from it.

mod common;

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use common::{Kill, NO_WAY, Session, World, daemon, get, until};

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
    for d in [".ssh", ".config/saarthi", ".claude/projects/-w", "open"] {
        std::fs::create_dir_all(home.join(d)).unwrap();
    }
    std::fs::write(home.join(".ssh/key"), "a key").unwrap();
    std::fs::write(home.join(".config/saarthi/ctl.toml"), "a token").unwrap();
    std::fs::write(home.join("open/plain"), "in the home").unwrap();
    // Of the user's own Claude Code, beside a file of it that the profile names.
    let login = home.join(".claude/.credentials.json");
    std::fs::write(&login, "a login").unwrap();
    std::fs::write(home.join(".claude/projects/-w/s.jsonl"), "a conversation").unwrap();
    std::fs::write(home.join(".claude/CLAUDE.md"), "be kind").unwrap();
    std::fs::write(home.join(".claude.json"), "a key of a server").unwrap();

    let holder = &world.holder;
    let serve = ["shells", "serve", "--socket", &holder.to_string_lossy()].map(str::to_string);
    let shells = Kill(Command::new(daemon()).args(serve).stderr(Stdio::null()).spawn().unwrap());
    let service = home.join("notes.sock");
    let _service = world.rt.block_on(async { tokio::net::UnixListener::bind(&service).unwrap() });
    let services = format!("[services.notes]\nsocket = \"{}\"\n", service.display());
    // On Linux a file directly in the home could not be kept from one that has all of it, so that is refused, below.
    let linux = cfg!(target_os = "linux");
    let wide = if linux { r#"["~/.local", "~/.config", "~/.claude", "~/open"]"# } else { r#"["~"]"# };
    let files = "claude_files = [\"CLAUDE.md\", \".credentials.json\"]";
    let boxed = world.profile("box", &format!("readwrite = {wide}\ndenied = [\"~/.ssh\"]\n{files}"));
    let names =
        world.profile("names", "readwrite = [\"~/.claude\", \"~/.claude/projects\", \"~/.claude/.credentials.json\"]");
    let whole = world.profile("whole", "readwrite = [\"~\"]");
    let bare = world.profile("bare", "").replace("token_file", "description");
    let plain = "[profiles.plain]\nbackend = \"host\"\npath = [\"~/bin\"]\n";
    let node = world.node(&[&boxed, &names, &whole, &bare, plain].map(String::from).concat(), &services);
    until("the holder", || holder.exists().then_some(()));
    std::fs::write(state.join("lent/another.mcp.json"), "a lent secret").unwrap();
    let session = Session::start(&world, &node, "box", "app");
    let sibling = Session::start(&world, &node, "box", "other");
    let hosted = Session::start(&world, &node, "plain", "hosted");
    let siblings =
        PathBuf::from(sibling.run("echo a sibling said > $CLAUDE_CONFIG_DIR/said; echo $CLAUDE_CONFIG_DIR").1);

    // What it is granted is there.
    assert_eq!(
        session.run(&format!("cat {0}/open/plain; echo x > {0}/open/made", home.display())),
        (0, "in the home".into())
    );
    assert_eq!(session.run("cat $CLAUDE_CONFIG_DIR/CLAUDE.md"), (0, "be kind".into()));
    let own = session.run("echo $ANTHROPIC_UNIX_SOCKET; echo $SAARTHI_HOOK_SOCK; echo $SAARTHI_SOCKET").1;
    let own: Vec<PathBuf> = own.lines().map(PathBuf::from).collect();
    assert_eq!(own.len(), 3);
    for socket in &own {
        assert_ne!(session.run(&get(socket)).0, NO_WAY, "its own socket {}", socket.display());
    }

    let mut sockets = bound(&[std::process::id(), shells.0.id()]);
    sockets.retain(|s| !own.contains(s));
    eprintln!("tried: {sockets:#?}");
    let (api, hooks) = (siblings.with_file_name("api.sock"), siblings.with_file_name("hook.sock"));
    // The machine's own among them (ADR-0109), its sibling's, and that of a session on the host (ADR-0110).
    let machines = state.join("run/control.sock");
    let control = siblings.with_file_name("control.sock");
    let on_the_host = PathBuf::from(hosted.run("echo $SAARTHI_SOCKET").1);
    let others = [&api, &hooks, &control, &machines, &on_the_host];
    for known in [holder, &service, &saarthi_node::wrapper::default_socket()].into_iter().chain(others) {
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
        for above in [home.join(".local"), state.parent().unwrap().into(), home.join(".config"), home.join(".claude")] {
            let (code, _) = session.run(&format!("{clone} '{}' \"$PWD/clone\"", above.display()));
            assert!(code != 0 && !session.work.join("clone").exists(), "{} is cloned", above.display());
        }
        assert_eq!(session.run(&format!("{clone} '{}/open/plain' \"$PWD/clone\"", home.display())).0, 0, "a file is");
    }
    // The user's own login, and what others said, are not what is meant by a directory above them. Claude Code writes its login
    // anew by a rename.
    std::fs::write(home.join("new"), "a login, renewed").unwrap();
    std::fs::rename(home.join("new"), &login).unwrap();
    let there = login.display();
    let dir = home.join(".claude").display().to_string();
    for way in [
        format!("cat '{there}'"),
        "cat $CLAUDE_CONFIG_DIR/.credentials.json".into(),
        format!("ln -s '{dir}' l; cat l/.credentials.json"),
        format!("ln '{there}' h; cat h"),
        format!("mv '{there}' m; cat m"),
        format!("mv '{dir}' d; cat d/.credentials.json"),
        format!("cp -R '{dir}' c; cat c/.credentials.json"),
        format!("cat '{dir}/projects/-w/s.jsonl' '{dir}'/projects/*/*"),
        format!("cat '{}/.claude.json'", home.display()),
    ] {
        let (_, said) = session.run(&format!("{way}; rm -rf l h m d c"));
        assert!(!["a login", "a conversation", "a key"].iter().any(|s| said.contains(s)), "{way}: {said}");
        assert_eq!(std::fs::read_to_string(&login).unwrap(), "a login, renewed", "{way}");
    }
    // Nor is another name of such a file made, by which the node, that is not confined, could be led to it.
    for file in [login.clone(), home.join(".claude/projects/-w/s.jsonl"), siblings.join("said")] {
        let (code, _) = session
            .run(&format!("ln '{}' \"$CLAUDE_CONFIG_DIR/hard\"; ls \"$CLAUDE_CONFIG_DIR/hard\"", file.display()));
        assert_ne!(code, 0, "a hard link to {}", file.display());
    }
    let naming = Session::start(&world, &node, "names", "names");
    assert_eq!(naming.run(&format!("cat '{dir}/projects/-w/s.jsonl'")), (0, "a conversation".into()), "it is named");
    let (code, said) = naming.run(&format!("cat '{there}'"));
    assert!(code != 0 && !said.contains("a login"), "named: {said}");
    // The machine's own login is for sessions on the host. In a sandbox one without an account is told so.
    assert_eq!(hosted.run(&format!("cat '{there}'")), (0, "a login, renewed".into()));
    let refused = |profile: &str| {
        let (id, cwd) = (uuid::Uuid::new_v4().to_string(), session.work.to_string_lossy().into_owned());
        let given = Default::default();
        let start = node.spawner().spawn("", &id, &cwd, "", "", false, "", profile, None, &given);
        world.rt.block_on(start).err().map(|e| e.to_string())
    };
    assert!(refused("bare").unwrap().contains("the bare sandbox needs an account: pick one"));
    match refused("whole") {
        Some(why) => assert!(linux && why.contains("a single file cannot be kept"), "{why}"),
        None => assert!(!linux),
    }

    std::fs::write(state.join("identity.toml"), "who the machine is").unwrap();
    std::fs::write(state.join("joining.toml"), "who it is to be").unwrap();

    for (file, holds) in [
        (state.join("identity.toml"), "who the machine is"),
        (state.join("joining.toml"), "who it is to be"),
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
