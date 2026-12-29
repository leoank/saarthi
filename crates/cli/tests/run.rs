//! `saarthi run` against a daemon's wrapper socket, with a shell script in place of Claude
//! Code that records the bytes it receives on its terminal: a key typed at the wrapper
//! reaches the program and releases a request held for its session, an interrupt types
//! Escape, Ctrl-U and the follow-up prompt, and a kill ends the program; a wrapper whose
//! daemon restarts says hello to the new one. Each wrapper starts without `SAARTHI_RUN`, so
//! the tests run the same from inside a `saarthi run` session.

#[path = "../../node/tests/common/program.rs"]
mod program;

use std::io::{BufRead, Write};
use std::process::{Command, Stdio};
use std::sync::Arc;
use std::time::{Duration, Instant};

use saarthi_node::control::Controls;
use saarthi_node::outbox::Outbox;
use saarthi_node::pending::Pending;
use saarthi_node::registry::Record;
use saarthi_node::sessions::Sessions;
use saarthi_node::spawner::{Contained, Spawner};
use saarthi_node::wrapper::{ToWrapper, Wrappers};

async fn until(what: &str, mut done: impl AsyncFnMut() -> bool) {
    let start = Instant::now();
    while !done().await {
        assert!(start.elapsed() < Duration::from_secs(20), "never {what}");
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn the_wrapper_types_interrupts_reports_keystrokes_and_kills() {
    let dir = tempfile::tempdir().unwrap();
    let (outbox, _rx) = Outbox::new(1024);
    let sessions =
        Arc::new(Sessions::new(dir.path().to_path_buf(), outbox.clone(), Duration::from_millis(10), Vec::new()));
    let pending = Pending::new(outbox.clone());
    let wrappers = Wrappers::new(sessions.clone(), pending.clone(), None);
    let socket = dir.path().join("w/node.sock");
    tokio::spawn(wrappers.clone().serve(Wrappers::bind(&socket).unwrap()));

    let (pid_file, got) = (dir.path().join("pid"), dir.path().join("got"));
    let script = format!(
        "echo $$ > {pid}; stty raw -echo; dd bs=1 count=6 of={got} 2>/dev/null; exec sleep 60",
        pid = pid_file.display(),
        got = got.display()
    );
    let mut wrapper = Command::new(env!("CARGO_BIN_EXE_saarthi"))
        .env_remove("SAARTHI_RUN")
        .args(["run", "--command", "sh", "--wrapper-socket"])
        .arg(&socket)
        .args(["--", "-c", &script])
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .spawn()
        .unwrap();

    let pid = async || std::fs::read_to_string(&pid_file).ok().and_then(|s| s.trim().parse::<u32>().ok());
    until("the program started", async || pid().await.is_some()).await;
    let record = Record {
        pid: pid().await.unwrap(),
        session_id: "s1".into(),
        cwd: "/w".into(),
        started_at: 1,
        status: "busy".into(),
        messaging_socket_path: String::new(),
        claude_dir: None,
        profile: String::new(),
    };
    sessions.apply_registry(&[record]).await;
    until("the wrapper said hello", async || sessions.is_wrapped("s1").await).await;

    // A person types while a request is held: the key reaches the program and the hold ends.
    let gate = saarthi_harness::Gate { tool: "Bash".into(), ..Default::default() };
    let hold = {
        let pending = pending.clone();
        tokio::spawn(async move { pending.hold("s1", &gate, Duration::from_secs(30), true).await })
    };
    until("the request was held", async || !pending.snapshot().await.is_empty()).await;
    let mut stdin = wrapper.stdin.take().unwrap();
    stdin.write_all(b"x").unwrap();
    stdin.flush().unwrap();
    assert_eq!(hold.await.unwrap(), saarthi_harness::Decision::Leave);

    let interrupt = ToWrapper::Interrupt { then_prompt: Some("hi".into()) };
    wrappers.command("s1", interrupt).await.unwrap();
    until("the program got six bytes", async || std::fs::metadata(&got).is_ok_and(|m| m.len() == 6)).await;
    assert_eq!(std::fs::read(&got).unwrap(), b"x\x1b\x15hi\r");

    wrappers.command("s1", ToWrapper::Kill).await.unwrap();
    let start = Instant::now();
    while wrapper.try_wait().unwrap().is_none() {
        assert!(start.elapsed() < Duration::from_secs(10), "the wrapper outlived the kill");
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    until("the wrapper disconnected", async || !sessions.is_wrapped("s1").await).await;
    assert!(wrappers.command("s1", ToWrapper::Kill).await.is_err());
}

#[tokio::test(flavor = "multi_thread")]
async fn a_model_switch_is_typed_confirmed_with_no_prompt_among_its_keys_and_leaves_the_users_default_alone() {
    let dir = tempfile::tempdir().unwrap();
    let (outbox, _rx) = Outbox::new(1024);
    let sessions =
        Arc::new(Sessions::new(dir.path().to_path_buf(), outbox.clone(), Duration::from_millis(10), Vec::new()));
    let pending = Pending::new(outbox.clone());
    let wrappers = Wrappers::new(sessions.clone(), pending.clone(), None);
    let socket = dir.path().join("w/node.sock");
    tokio::spawn(wrappers.clone().serve(Wrappers::bind(&socket).unwrap()));

    // `/model claude-opus-5-6` and Enter, an Enter for "Switch model?", `/effort low` and Enter, and only
    // then the prompt sent as the switch began.
    let want: &[u8] = b"/model claude-opus-5-6\r\r/effort low\rgo on\r";
    let (pid_file, got) = (dir.path().join("pid"), dir.path().join("got"));
    let script = format!(
        "echo $$ > {pid}; stty raw -echo; dd bs=1 count={n} of={got} 2>/dev/null; exec sleep 60",
        pid = pid_file.display(),
        n = want.len(),
        got = got.display()
    );
    let mut wrapper = Command::new(env!("CARGO_BIN_EXE_saarthi"))
        .env_remove("SAARTHI_RUN")
        .args(["run", "--command", "sh", "--wrapper-socket"])
        .arg(&socket)
        .args(["--", "-c", &script])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .spawn()
        .unwrap();
    let pid = || std::fs::read_to_string(&pid_file).ok().and_then(|s| s.trim().parse::<u32>().ok());
    until("the program started", async || pid().is_some()).await;
    let record = Record {
        pid: pid().unwrap(),
        session_id: "s1".into(),
        cwd: "/w".into(),
        started_at: 1,
        status: "idle".into(),
        messaging_socket_path: String::new(),
        claude_dir: None,
        profile: String::new(),
    };
    sessions.apply_registry(&[record]).await;
    until("the wrapper said hello", async || sessions.is_wrapped("s1").await).await;

    let settings = dir.path().join("settings.json");
    std::fs::write(&settings, "{\n  \"model\": \"opus\",\n  \"theme\": \"dark\"\n}\n").unwrap();
    let spawner =
        Spawner::new("no claude here".into(), "sh".into(), &[], None, Contained::default(), sessions.clone(), None);
    let control = Controls { sessions: sessions.clone(), spawner, wrappers: wrappers.clone() };
    let control = control.of("s1", tokio::time::Instant::now() + Duration::from_secs(9)).await;
    assert_eq!(control.set_model("claude-opus-5-6", "low").await, Ok(String::new()));
    let prompt = tokio::spawn(async move { control.prompt("go on").await });
    // What Claude Code saves on the typed commands, "as your default for new sessions".
    std::fs::write(
        &settings,
        "{\n  \"model\": \"claude-opus-5-6\",\n  \"theme\": \"dark\",\n  \"effortLevel\": \"low\"\n}\n",
    )
    .unwrap();
    until("the program got the switch", async || std::fs::metadata(&got).is_ok_and(|m| m.len() == want.len() as u64))
        .await;
    assert_eq!(std::fs::read(&got).unwrap(), want);
    assert_eq!(prompt.await.unwrap(), Ok(String::new()));
    until("the defaults were put back", async || {
        std::fs::read_to_string(&settings).unwrap() == "{\n  \"model\": \"opus\",\n  \"theme\": \"dark\"\n}\n"
    })
    .await;
    wrapper.kill().unwrap();
    wrapper.wait().unwrap();
}

#[tokio::test(flavor = "multi_thread")]
async fn a_wrapper_says_hello_again_to_a_restarted_daemon() {
    let dir = tempfile::tempdir().unwrap();
    let socket = dir.path().join("w/node.sock");
    std::fs::create_dir_all(socket.parent().unwrap()).unwrap();

    // The first daemon takes the hello and goes away, as a node does when it restarts.
    let first = std::os::unix::net::UnixListener::bind(&socket).unwrap();
    let pid_file = dir.path().join("pid");
    let script = format!("echo $$ > {}; exec sleep 60", pid_file.display());
    // The machine's own login, so the first message is the hello.
    let mut wrapper = Command::new(env!("CARGO_BIN_EXE_saarthi"))
        .env_remove("SAARTHI_RUN")
        .args(["run", "--own-login", "--command", "sh", "--wrapper-socket"])
        .arg(&socket)
        .args(["--", "-c", &script])
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let (stream, _) = first.accept().unwrap();
    let mut hello = String::new();
    std::io::BufReader::new(&stream).read_line(&mut hello).unwrap();
    assert!(hello.contains("hello"), "{hello}");
    drop(stream);
    drop(first);

    // The new daemon on the same path.
    let (outbox, _rx) = Outbox::new(1024);
    let sessions =
        Arc::new(Sessions::new(dir.path().to_path_buf(), outbox.clone(), Duration::from_millis(10), Vec::new()));
    let pending = Pending::new(outbox.clone());
    let wrappers = Wrappers::new(sessions.clone(), pending, None);
    // A child another test forks holds a copy of the first's descriptor until it execs.
    let mut second = None;
    until("the socket was free", async || {
        second = Wrappers::bind(&socket).ok();
        second.is_some()
    })
    .await;
    tokio::spawn(wrappers.clone().serve(second.unwrap()));
    let pid = || std::fs::read_to_string(&pid_file).ok().and_then(|s| s.trim().parse::<u32>().ok());
    until("the program started", async || pid().is_some()).await;
    let record = Record {
        pid: pid().unwrap(),
        session_id: "s1".into(),
        cwd: "/w".into(),
        started_at: 1,
        status: "idle".into(),
        messaging_socket_path: String::new(),
        claude_dir: None,
        profile: String::new(),
    };
    sessions.apply_registry(&[record]).await;
    until("the wrapper said hello to the new daemon", async || sessions.is_wrapped("s1").await).await;

    wrappers.command("s1", ToWrapper::Kill).await.unwrap();
    let start = Instant::now();
    while wrapper.try_wait().unwrap().is_none() {
        assert!(start.elapsed() < Duration::from_secs(10), "the wrapper outlived the kill");
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
}

/// `saarthi run` asks the daemon for the node's default Claude account before it starts the
/// program (ADR-0046), runs the program with a dummy token and the daemon's socket in its
/// environment (ADR-0051), with the account's default model as `ANTHROPIC_MODEL` unless the
/// environment names one (ADR-0079), and names the account and the socket in its hello; a
/// named account the daemon cannot give stops it before it starts.
#[test]
fn the_wrapper_runs_its_program_under_the_account_the_daemon_gives() {
    let dir = tempfile::tempdir().unwrap();
    let socket = dir.path().join("w/node.sock");
    std::fs::create_dir_all(socket.parent().unwrap()).unwrap();
    let daemon = std::os::unix::net::UnixListener::bind(&socket).unwrap();
    let got = dir.path().join("got");
    let script = format!(
        "printf '%s %s %s %s' \"$CLAUDE_CODE_OAUTH_TOKEN\" \"$ANTHROPIC_UNIX_SOCKET\" \"$ANTHROPIC_BASE_URL\" \"${{ANTHROPIC_MODEL:-none}}\" > {}; exec sleep 60",
        got.display()
    );
    // Once with the environment naming no model, once with it naming one of its own.
    for (exported, seen) in [(None, "opus"), (Some("sonnet"), "sonnet")] {
        let _ = std::fs::remove_file(&got);
        let mut command = Command::new(env!("CARGO_BIN_EXE_saarthi"));
        command.env_remove("SAARTHI_RUN");
        match exported {
            Some(m) => command.env("ANTHROPIC_MODEL", m),
            None => command.env_remove("ANTHROPIC_MODEL"),
        };
        let mut wrapper = command
            .args(["run", "--command", "sh", "--wrapper-socket"])
            .arg(&socket)
            .args(["--", "-c", &script])
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();

        let (asked, _) = daemon.accept().unwrap();
        let mut line = String::new();
        std::io::BufReader::new(&asked).read_line(&mut line).unwrap();
        assert_eq!(line.trim(), r#"{"type":"claude_token","name":null}"#);
        (&asked).write_all(b"{\"name\":\"work\",\"socket\":\"/run/api.sock\",\"model\":\"opus\"}\n").unwrap();
        drop(asked);

        let (hello, _) = daemon.accept().unwrap();
        let mut line = String::new();
        std::io::BufReader::new(&hello).read_line(&mut line).unwrap();
        assert!(line.contains(r#""claude_token":"work","api_socket":"/run/api.sock""#), "{line}");
        let want = format!("saarthi-proxied /run/api.sock http://api.anthropic.com {seen}");
        let start = Instant::now();
        while std::fs::read_to_string(&got).unwrap_or_default() != want {
            assert!(start.elapsed() < Duration::from_secs(10), "the program never saw {want:?}");
            std::thread::sleep(Duration::from_millis(20));
        }
        let _ = wrapper.kill();
        let _ = wrapper.wait();
        drop(hello);
    }

    // A named account the daemon refuses: the wrapper exits without starting the program.
    let refused = std::thread::spawn(move || {
        let (asked, _) = daemon.accept().unwrap();
        let mut line = String::new();
        std::io::BufReader::new(&asked).read_line(&mut line).unwrap();
        assert!(line.contains(r#""name":"nope""#), "{line}");
        (&asked).write_all(b"{\"error\":\"the hub has no account named nope\"}\n").unwrap();
    });
    let out = Command::new(env!("CARGO_BIN_EXE_saarthi"))
        .env_remove("SAARTHI_RUN")
        .args(["run", "--account", "nope", "--command", "sh", "--wrapper-socket"])
        .arg(&socket)
        .args(["--", "-c", "echo started"])
        .stdin(Stdio::null())
        .output()
        .unwrap();
    refused.join().unwrap();
    assert!(!out.status.success());
    assert!(String::from_utf8_lossy(&out.stderr).contains("no account nope"));
    assert!(!String::from_utf8_lossy(&out.stdout).contains("started"));
}

#[test]
fn a_nested_saarthi_run_execs_directly_without_rewrapping() {
    // When SAARTHI_RUN is already in the environment, saarthi run execs the command
    // directly without attempting to connect to a wrapper socket or allocate a second PTY.
    let out = Command::new(env!("CARGO_BIN_EXE_saarthi"))
        .env("SAARTHI_RUN", "1")
        .args(["run", "--command", "sh", "--", "-c", "echo directly-executed"])
        .output()
        .unwrap();
    assert!(out.status.success());
    assert_eq!(String::from_utf8_lossy(&out.stdout).trim(), "directly-executed");
}

/// In the place of Claude Code: at a terminal it waits, and beside that it is [`the_second_itself`], which answers as `says`.
fn stand_in(dir: &std::path::Path, says: &str) -> std::path::PathBuf {
    let (file, d) = (dir.join("claude"), dir.display());
    std::fs::write(dir.join("says"), says).unwrap();
    let test = std::env::current_exe().unwrap();
    let script = format!(
        r#"#!/bin/sh
case "$*" in
  *--strict-mcp-config*) ;;
  *) echo $$ > {d}/pid; exec sleep 60 ;;
esac
echo "$PWD|$*|$CLAUDE_OF_ANOTHER|$CLAUDE_CODE_OAUTH_TOKEN" >> {d}/started
STAND_IN={d} exec {} --ignored --exact the_second_itself --nocapture
"#,
        test.display()
    );
    program::write_program(&file, script);
    file
}

#[test]
#[ignore = "started by the tests beside it"]
fn the_second_itself() {
    let Some(dir) = std::env::var_os("STAND_IN").map(std::path::PathBuf::from) else { return };
    let writes = |line: &str| {
        let mut f = std::fs::OpenOptions::new().append(true).create(true).open(dir.join("done")).unwrap();
        writeln!(f, "{line}").unwrap();
    };
    std::fs::create_dir(dir.join("one")).unwrap_or_else(|_| writes("two at once"));
    writes(&format!("pid {}", std::process::id()));
    std::fs::write(std::path::Path::new(&std::env::var_os("CLAUDE_CODE_TMPDIR").unwrap()).join("file"), "").unwrap();
    // As a hook, a server or a helper would be started, by whatever thread.
    let started = std::thread::spawn(|| Command::new("/bin/sh").args(["-c", "exit 0"]).status());
    writes(&format!("a child: {}", if started.join().unwrap().is_ok() { "RAN" } else { "none" }));
    std::io::stdin().lock().read_line(&mut String::new()).unwrap();
    std::thread::sleep(Duration::from_millis(300));
    std::fs::remove_dir(dir.join("one")).unwrap();
    println!("\n{}", std::fs::read_to_string(dir.join("says")).unwrap());
    std::thread::sleep(Duration::from_secs(60));
}

/// A session of `program` under `saarthi run`, with `args`.
async fn wrapped(
    dir: &std::path::Path,
    program: &std::path::Path,
    args: &[&str],
) -> (std::process::Child, Arc<Sessions>, Controls) {
    let (outbox, _rx) = Outbox::new(1024);
    let sessions = Arc::new(Sessions::new(dir.to_path_buf(), outbox.clone(), Duration::from_millis(10), Vec::new()));
    let wrappers = Wrappers::new(sessions.clone(), Pending::new(outbox), None);
    let socket = dir.join("w/node.sock");
    tokio::spawn(wrappers.clone().serve(Wrappers::bind(&socket).unwrap()));
    let wrapper = Command::new(env!("CARGO_BIN_EXE_saarthi"))
        .env_remove("SAARTHI_RUN")
        .env("CLAUDE_OF_ANOTHER", "x")
        .current_dir(dir)
        .args(["run", "--own-login", "--command"])
        .arg(program)
        .arg("--wrapper-socket")
        .arg(&socket)
        .arg("--")
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .spawn()
        .unwrap();
    let pid = || std::fs::read_to_string(dir.join("pid")).ok().and_then(|s| s.trim().parse::<u32>().ok());
    until("the program started", async || pid().is_some()).await;
    let record = Record {
        pid: pid().unwrap(),
        session_id: "s1".into(),
        cwd: "/w".into(),
        started_at: 1,
        status: "idle".into(),
        messaging_socket_path: String::new(),
        claude_dir: None,
        profile: String::new(),
    };
    sessions.apply_registry(&[record]).await;
    until("the wrapper said hello", async || sessions.is_wrapped("s1").await).await;
    let spawner =
        Spawner::new("no claude here".into(), "sh".into(), &[], None, Contained::default(), sessions.clone(), None);
    (wrapper, sessions.clone(), Controls { sessions, spawner, wrappers })
}

/// ADR-0119: the session itself cannot say which commands it takes, so a second one is started where it runs, asked and ended.
#[tokio::test(flavor = "multi_thread")]
async fn a_second_one_says_the_commands_of_a_session_at_a_terminal_and_can_start_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let dir = dir.path().canonicalize().unwrap();
    let says = r#"{"type":"control_response","response":{"response":{"commands":[{"name":"mine","description":"Says mine","source":"user"},{"name":"compact","builtin":true}]}}}"#;
    let program = stand_in(&dir, says);
    let (mut wrapper, _sessions, controls) = wrapped(&dir, &program, &["--model", "opus", "--add-dir", "../b"]).await;
    let ask = async || {
        let control = controls.of("s1", tokio::time::Instant::now() + Duration::from_secs(9)).await;
        control.commands().await.map(|all| all.into_iter().map(|c| c.name).collect::<Vec<_>>())
    };
    // Left by one that was killed, and that of one that lives.
    let (left, lives) = (dir.join("w/beside-999999999"), dir.join(format!("w/beside-{}", std::process::id())));
    std::fs::create_dir_all(left.join("in")).unwrap();
    std::fs::create_dir_all(&lives).unwrap();
    let (one, two) = tokio::join!(ask(), ask());
    assert_eq!(one.as_deref(), Ok(["mine", "compact", "plan", "subtask"].map(String::from).as_slice()));
    assert_eq!((ask().await, two), (one.clone(), one));

    let started = std::fs::read_to_string(dir.join("started")).unwrap();
    assert_eq!(started.lines().count(), 3, "{started}");
    let done = std::fs::read_to_string(dir.join("done")).unwrap();
    let is = |what: &str| done.lines().filter(|l| *l == what).count();
    assert_eq!((is("a child: none"), is("two at once")), (3, 0), "{done}");
    let line = started.lines().next().unwrap();
    assert!(line.starts_with(&format!("{}|--add-dir ../b -p ", dir.display())), "{line}");
    assert!(line.ends_with("||none") && !line.contains("opus"), "{line}");
    // SAFETY: kill with signal 0 only asks whether the process exists.
    let there = |pid: &str| unsafe { libc::kill(pid.parse().unwrap(), 0) == 0 };
    until("each was gone", async || !done.lines().filter_map(|l| l.strip_prefix("pid ")).any(there)).await;
    assert!(lives.is_dir() && !left.exists());
    assert_eq!(std::fs::read_dir(dir.join("w")).unwrap().count(), 2, "that, and the socket");
    assert!(wrapper.try_wait().unwrap().is_none());
    wrapper.kill().unwrap();
    wrapper.wait().unwrap();
}

/// Claude Code that does not take one of our settings drops them all, and runs everybody's hooks.
#[tokio::test(flavor = "multi_thread")]
async fn a_second_one_that_runs_hooks_is_never_started_again() {
    let dir = tempfile::tempdir().unwrap();
    let dir = dir.path().canonicalize().unwrap();
    let program = stand_in(&dir, r#"{"type":"system","subtype":"hook_started"}"#);
    let (mut wrapper, _sessions, controls) = wrapped(&dir, &program, &[]).await;
    for _ in 0..2 {
        let control = controls.of("s1", tokio::time::Instant::now() + Duration::from_secs(9)).await;
        let e = control.commands().await.unwrap_err();
        assert!(e.message.contains("would run hooks"), "{e:?}");
    }
    assert_eq!(std::fs::read_to_string(dir.join("started")).unwrap().lines().count(), 1);
    wrapper.kill().unwrap();
    wrapper.wait().unwrap();
}
