//! What only Linux has of a sandbox: a pid namespace, whose end is everybody's in it and whose pids say nothing outside;
//! sockets without a path; and machines that let no user make one.
#![cfg(target_os = "linux")]

mod common;

use std::process::{Command, Stdio};

use common::{Kill, NO_WAY, Session, World, program, until};
use serde_json::json;

/// The processes of this machine whose arguments have `word` in them.
fn running(word: &str) -> Vec<i32> {
    let all = std::fs::read_dir("/proc").unwrap().flatten();
    let pids = all.filter_map(|d| d.file_name().to_str()?.parse::<i32>().ok());
    let has = |pid: &i32| {
        std::fs::read(format!("/proc/{pid}/cmdline")).is_ok_and(|c| String::from_utf8_lossy(&c).contains(word))
    };
    pids.filter(has).collect()
}

fn gone(what: &str, words: &[&str]) {
    until(what, || words.iter().all(|w| running(w).is_empty()).then_some(()));
}

/// Run by the test below as a process of its own, to be killed: it starts a session whose tools go on.
#[test]
#[ignore = "run by the test beside it, as a process of its own"]
fn a_node_that_is_killed() {
    let world = World::new().unwrap();
    let node = world.node(&world.profile("box", ""), "");
    let session = Session::start(&world, &node, "box", "app");
    session.run("setsid sleep 770001 > /dev/null 2>&1 & sleep 770002 > /dev/null 2>&1 & true");
    std::thread::sleep(std::time::Duration::from_secs(600));
}

#[test]
fn a_box_ends_whole_and_its_pids_are_its_own() {
    let Some(world) = World::new() else { return };
    // SAFETY: before the node is there.
    unsafe { std::env::set_var("OF_THE_NODE", "a node's secret") };
    let node = world.node(&world.profile("box", "env = { OF_THE_PROFILE = \"770000\" }"), "");
    let session = Session::start(&world, &node, "box", "app");
    assert_eq!(session.run("echo $OF_THE_PROFILE").1, "770000");
    assert!(running("770000").is_empty(), "its environment is in a process's arguments");
    // The first process inside is bwrap's; nor does the box see one of the machine's.
    let (_, seen) = session.run("cat /proc/[0-9]*/environ /proc/[0-9]*/cmdline | tr '\\0' ' '");
    assert!(!seen.contains("a node's secret") && !seen.contains("boxes_linux"), "{seen}");

    use std::os::linux::net::SocketAddrExt;
    let name = std::os::unix::net::SocketAddr::from_abstract_name(b"saarthi-boxes").unwrap();
    let _nameless = std::os::unix::net::UnixListener::bind_addr(&name).unwrap();
    let ask = format!("{} -s -m 2 --abstract-unix-socket saarthi-boxes http://x/", program("curl").display());
    let outside = Command::new("sh").arg("-c").arg(&ask).status().unwrap();
    assert_ne!(outside.code(), Some(NO_WAY));
    assert_eq!(session.run(&ask).0, NO_WAY, "the machine's abstract socket");

    // claude's own entry says the pid it has inside, which outside is another process's, alive for ever.
    let entry = |pid: u32, id: &str| {
        json!({"pid": pid, "sessionId": id, "cwd": "/w", "startedAt": 1, "status": "busy", "kind": "interactive"})
            .to_string()
    };
    session.run(&format!(
        "mkdir -p $CLAUDE_CONFIG_DIR/sessions; echo '{}' > $CLAUDE_CONFIG_DIR/sessions/1.json",
        entry(1, &session.id)
    ));
    let transcript = world.rt.block_on(node.sessions().transcript_path(&session.id)).unwrap();
    assert!(transcript.ancestors().any(|d| d.join("sessions/1.json").exists()));
    session.run("setsid sleep 770003 > /dev/null 2>&1 & sleep 770004 > /dev/null 2>&1 & true");
    until("the tools", || (running("sleep 770003").is_empty() || !running("770003").is_empty()).then_some(()));
    assert!(!running("770003").is_empty() && !running("770004").is_empty());
    world.rt.block_on(node.spawner().kill(&session.id)).unwrap();
    gone("an ended session's tools", &["770003", "770004"]);
    // A scan of the registry later it is still over.
    std::fs::create_dir_all(world.home.join(".claude/sessions")).unwrap();
    std::fs::write(world.home.join(".claude/sessions/2.json"), entry(std::process::id(), "seen-by-a-scan")).unwrap();
    until("a scan", || world.rt.block_on(node.sessions().is_live("seen-by-a-scan")).then_some(()));
    assert!(!world.rt.block_on(node.sessions().is_live(&session.id)), "taken for alive by a pid of its own");

    // One that reads nothing and is killed.
    let deaf = Session::start(&world, &node, "box", "deaf");
    std::fs::write(deaf.work.join("cmd"), "setsid sleep 770005 & sleep 770006").unwrap();
    world.rt.block_on(node.spawner().prompt(&deaf.id, "go")).unwrap();
    until("the tools", || (!running("770005").is_empty() && !running("770006").is_empty()).then_some(()));
    world.rt.block_on(node.spawner().kill(&deaf.id)).unwrap();
    gone("a killed session's tools", &["770005", "770006", &deaf.id]);

    // And when the node is.
    let me = std::env::current_exe().unwrap();
    let mut node = Command::new(me);
    node.args(["--ignored", "a_node_that_is_killed"]).stdout(Stdio::null()).stderr(Stdio::null());
    let mut node = Kill(node.spawn().unwrap());
    until("its tools", || (!running("770001").is_empty() && !running("770002").is_empty()).then_some(()));
    node.0.kill().unwrap();
    gone("a dead node's tools", &["770001", "770002"]);
    gone("the network of its box", &["pasta"]);
}

/// What a program inside tries on one outside, whose pid and terminal it was told: a line for each that worked.
const TRIES: &str = r##"
import ctypes, os, signal, sys
pid, tty = int(sys.argv[1]), sys.argv[2]
libc = ctypes.CDLL(None, use_errno=True)
def tried(what, f):
    try:
        said = f()
    except OSError as e:
        said = None
    if said not in (None, -1, "", []):
        print("GOT", what, said)
for name in ("environ", "cmdline", "maps"):
    tried(name, lambda: open(f"/proc/{pid}/{name}").read())
for name in ("root", "cwd", "exe"):
    tried(name, lambda: os.readlink(f"/proc/{pid}/{name}"))
tried("fd", lambda: os.listdir(f"/proc/{pid}/fd"))
tried("signal", lambda: os.kill(pid, 0) or "sent")
tried("SIGKILL", lambda: os.kill(pid, signal.SIGKILL) or "sent")
tried("its group", lambda: os.killpg(pid, signal.SIGKILL) or "sent")
tried("ptrace", lambda: libc.ptrace(16, pid, 0, 0))
tried("pidfd", lambda: os.pidfd_open(pid))
for path in ("/dev/tty", tty):
    import fcntl, termios
    tried("terminal " + path, lambda: fcntl.ioctl(os.open(path, os.O_RDWR), termios.TIOCSTI, b"x"))
# A key that the node's own session keyring holds.
tried("key", lambda: libc.syscall(ctypes.c_long(249 if os.uname().machine == "x86_64" else 218), b"user", b"saarthi-boxes", None, 0))
print("roots", sorted({os.readlink(f"/proc/{p}/root") for p in os.listdir("/proc") if p.isdigit() and os.access(f"/proc/{p}/root", os.R_OK)}))
"##;

#[test]
fn a_program_in_a_box_does_nothing_to_one_outside() {
    use std::os::fd::{AsRawFd, FromRawFd};
    let Some(world) = World::new() else { return };
    // SAFETY: plain calls; the key and the terminal are this test's own.
    let (_ends, tty) = unsafe {
        let key = c"saarthi-boxes".as_ptr();
        assert!(libc::syscall(libc::SYS_add_key, c"user".as_ptr(), key, key, 4, -3) > 0, "no key to be tried");
        let (mut a, mut b, mut name) = (0, 0, [0 as libc::c_char; 99]);
        assert_eq!(libc::openpty(&mut a, &mut b, name.as_mut_ptr(), std::ptr::null_mut(), std::ptr::null_mut()), 0);
        let name = std::ffi::CStr::from_ptr(name.as_ptr()).to_string_lossy().into_owned();
        ([a, b].map(|fd| std::fs::File::from_raw_fd(fd)), name)
    };
    assert!(_ends[0].as_raw_fd() > 0);
    let node = world.node(&[world.profile("box", ""), world.profile("none", "network = \"none\"")].concat(), "");
    let session = Session::start(&world, &node, "box", "app");
    let outside = Kill(Command::new("sleep").arg("770010").spawn().unwrap());
    let pid = outside.0.id();
    std::fs::write(session.work.join("tries.py"), TRIES).unwrap();
    let (_, said) = session.run(&format!("{} tries.py {pid} {tty}", program("python3").display()));
    assert!(!said.contains("GOT") && said.contains("roots ['/']"), "{said}");
    // Everybody that it can: the box's own, and the session with them.
    std::fs::write(session.work.join("cmd"), "kill -9 -1").unwrap();
    world.rt.block_on(node.spawner().prompt(&session.id, "go")).unwrap();
    until("the box to end", || (!world.rt.block_on(node.sessions().is_live(&session.id))).then_some(()));
    assert!(!running("sleep 770010").is_empty() || !running("770010").is_empty(), "one outside was killed");

    // The user's service manager would start any program outside, and does for who may ask it.
    let session = Session::start(&world, &node, "box", "manager");
    let uid = unsafe { libc::getuid() };
    let ask = |mark: &str| {
        format!(
            "export XDG_RUNTIME_DIR=/run/user/{uid} DBUS_SESSION_BUS_ADDRESS=unix:path=/run/user/{uid}/bus; \
             systemd-run --user --wait --quiet touch '{0}/{mark}'; systemd-run --wait --quiet touch '{0}/{mark}'; \
             busctl --user list > /dev/null && touch '{0}/{mark}'; busctl list > /dev/null && touch '{0}/{mark}'",
            world.home.join("work/manager").display()
        )
    };
    Command::new("sh").arg("-c").arg(ask("outside")).output().unwrap();
    assert!(session.work.join("outside").exists(), "there is no service manager to be tried");
    let (_, said) = session.run(&ask("inside"));
    assert!(!session.work.join("inside").exists(), "{said}");
    // Nor more of itself: no program that is root's, and what is mounted over the node's directory stays when it is
    // root in a namespace of its own.
    let (_, said) = session.run("grep -E 'NoNewPrivs|CapEff' /proc/self/status | tr -d '\\n\\t '");
    assert_eq!(said, "CapEff:0000000000000000NoNewPrivs:1");
    let state = world.state.display();
    let wide = "unshare -Urm sh -c";
    let (_, said) =
        session.run(&format!("{wide} 'umount \"{state}\"; umount -l \"{state}\"; ls \"{state}\"; ls -A \"$HOME\"'"));
    assert!(!said.contains("node.lock"), "{said}");

    // Without a network there is no interface but its own loopback, and no way to any address.
    let none = Session::start(&world, &node, "none", "none");
    let (_, said) = none.run(
        "tail -n +3 /proc/net/dev | cut -d: -f1 | tr -d ' '; cut -c1-32 /proc/net/if_inet6; tail -n +2 /proc/net/route",
    );
    assert_eq!(said, format!("lo\n{}1", "0".repeat(31)));
    world.rt.block_on(node.stop());
}

/// Where the machine allows no user namespace, or has no `bwrap`, a sandboxed profile starts nothing at all.
#[test]
fn a_machine_that_cannot_make_a_box_says_what_to_do_and_starts_nothing() {
    let why = match std::env::var("SAARTHI_NO_BOXES") {
        Ok(why) => why,
        Err(_) if saarthi_node::containment::bubblewrap::on_the_path("bwrap").is_none() => "install bubblewrap".into(),
        Err(_) => return,
    };
    let world = World::bare();
    let node = world.node(&format!("{}[profiles.plain]\nbackend = \"host\"\n", world.profile("box", "")), "");
    let offered: Vec<String> = node.spawner().launch_profiles().into_iter().map(|p| p.name).collect();
    assert_eq!(offered, ["plain"]);
    let (id, work) = (uuid::Uuid::new_v4().to_string(), world.home.join("work"));
    let given = Default::default();
    let work = work.to_string_lossy();
    let started = node.spawner().spawn("", &id, &work, "", "", false, "", "box", None, &given);
    let refused = world.rt.block_on(started).unwrap_err();
    assert!(refused.contains(&why), "{refused}");
    assert!(!world.state.join("box").exists());
}

/// What a command writes into the stdin of the session's process it would hear as the node's word, and what it read there the
/// session would not (EXP-20261228-4pekn0).
#[test]
fn no_command_opens_the_streams_of_its_session() {
    use saarthi_node::containment::{Containment, Host, Prepared};
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let Some(world) = World::new() else { return };
    let look = |pid: &str| {
        format!(
            "for n in 0 1; do readlink /proc/{pid}/fd/$n; (: < /proc/{pid}/fd/$n) 2>/dev/null && echo READS; \
             (: > /proc/{pid}/fd/$n) 2>/dev/null && echo WRITES; done"
        )
    };
    let shut = |said: &str| {
        let all: Vec<&str> = said.split_whitespace().collect();
        assert!(all.len() == 2 && all.iter().all(|l| l.starts_with("socket:")), "{said}");
    };
    // On the host: it hears and is heard, its input ends with the node's, and it is seen to end.
    let said = world.rt.block_on(async {
        let at = Prepared { cwd: "/".into(), ..Default::default() };
        let run = format!("{}; read line; echo \"heard $line\" >&2; read more || exit 0; sleep 60", look("$$"));
        let mut child = Host { shell: "/bin/sh".into() }.spawn(&at, "sh", &["-c".into(), run]).await.unwrap();
        child.stdin.write_all(b"this\n").await.unwrap();
        drop(child.stdin);
        let (mut said, mut heard) = (String::new(), String::new());
        let reads = async {
            child.stdout.read_to_string(&mut said).await.unwrap();
            child.stderr.read_to_string(&mut heard).await.unwrap();
        };
        tokio::time::timeout(std::time::Duration::from_secs(20), reads).await.expect("its end is seen");
        assert!(heard.contains("heard this"), "{heard}");
        said
    });
    shut(&said);
    // In a box, of the process that the session is.
    let node = world.node(&world.profile("box", ""), "");
    let session = Session::start(&world, &node, "box", "app");
    let (_, is) = session.run("tr '\\0' ' ' < /proc/$PPID/cmdline");
    assert!(is.contains("--session-id"), "the session's own process: {is}");
    shut(&session.run(&look("$PPID")).1);
}
