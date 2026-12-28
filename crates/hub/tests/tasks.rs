//! The background shells of a session as a client looks at them: how each ended, what it wrote last, and what came since. Of a session
//! at a terminal, whose shells the node knows by their files.

mod common;

use std::time::Duration;

use common::{HubProc, app, post_hook, start_node};
use saarthi_client::v2::{TaskOutputRequest, TaskOutputResponse, TaskState};
use saarthi_harness::fact::{Body, Task, TaskNews};

#[tokio::test(flavor = "multi_thread")]
async fn how_each_shell_goes_on_is_said_and_what_it_wrote_since_a_place() {
    let dir = tempfile::tempdir().unwrap();
    let (stop, addr) = HubProc::start(&dir.path().join("hub.db"), "127.0.0.1:0");
    let node = start_node(&addr, "t-node", dir.path(), Duration::from_secs(5)).await;
    let hub = app(&addr);
    let hook = serde_json::json!({"session_id": "s1", "hook_event_name": "SessionStart", "cwd": "/w",
        "transcript_path": dir.path().join("s1.jsonl")});
    post_hook(node.hooks, hook.to_string()).await;
    let news = async |news| node.sessions.take("s1", Body::Task(news)).await;
    for (id, wrote) in [
        ("b1", "10%\r\u{1b}[32m55%\u{1b}[0m of it"),
        ("b2", "error: no such file\nmore\n\n[exited with code 3]\n"),
        ("b3", "waiting\n\n[killed]\n"),
        ("b4", ""),
    ] {
        let file = dir.path().join(format!("{id}.output"));
        std::fs::write(&file, wrote).unwrap();
        news(TaskNews::Started(Task { id: id.into(), kind: "shell".into(), ..Default::default() })).await;
        news(TaskNews::Output { id: id.into(), path: file.to_string_lossy().into_owned() }).await;
    }
    let ended =
        |id: &str, status: &str, code| TaskNews::Ended { id: id.into(), status: status.into(), at_ms: None, code };
    news(ended("b2", "failed", Some(3))).await;
    news(ended("b3", "stopped", None)).await;
    let s = hub.session("s1");
    common::until(&s, |s| s.tasks.iter().filter(|t| t.state() != TaskState::Running).count() == 2).await;
    assert_eq!(s.get().await.unwrap().tasks[1].exit_code, Some(3), "with the session itself");

    let all = s.tasks().await.unwrap();
    let of = |i: usize| (all[i].last_line.as_str(), all[i].first_error.as_str(), all[i].exit_code, all[i].wrote_ms > 0);
    assert_eq!(of(0), ("55% of it", "", None, true));
    assert_eq!(of(1), ("more", "error: no such file", Some(3), false));
    assert_eq!(of(2), ("waiting", "", None, false));
    assert_eq!(of(3), ("", "", None, false));

    let reads = async |from: &str| -> TaskOutputResponse {
        let ask = TaskOutputRequest { session: "s1".into(), task: "b1".into(), from: from.into() };
        hub.ask(ask, |c, r| async move { c.sessions().task_output(r).await }).await.unwrap()
    };
    let first = reads("").await;
    assert!(first.output.ends_with("of it") && !first.anew && !first.next.is_empty());
    let file = dir.path().join("b1.output");
    std::fs::write(&file, first.output.clone() + "\nready\n").unwrap();
    let more = reads(&first.next).await;
    assert_eq!((more.output.as_str(), more.anew, more.truncated), ("\nready\n", false, false));
    assert_eq!(reads(&more.next).await.output, "");
    std::fs::write(&file, "from the start").unwrap();
    let anew = reads(&more.next).await;
    assert_eq!((anew.output.as_str(), anew.anew), ("from the start", true));
    stop.stop();
}

/// A session can make a pipe of the file that its shell writes into, which nobody writes into: nothing waits for it.
#[tokio::test(flavor = "multi_thread")]
async fn a_pipe_in_the_place_of_the_output_holds_nobody_up() {
    let dir = tempfile::tempdir().unwrap();
    let (stop, addr) = HubProc::start(&dir.path().join("hub.db"), "127.0.0.1:0");
    let node = start_node(&addr, "t-node", dir.path(), Duration::from_secs(5)).await;
    let hub = app(&addr);
    let (pipe, file) = (dir.path().join("pipe.output"), dir.path().join("file.output"));
    assert!(std::process::Command::new("mkfifo").arg(&pipe).status().unwrap().success());
    std::fs::write(&file, "fine").unwrap();
    let hook = serde_json::json!({"session_id": "s1", "hook_event_name": "SessionStart", "cwd": "/w",
        "transcript_path": dir.path().join("s1.jsonl")});
    post_hook(node.hooks, hook.to_string()).await;
    for (id, path) in [("b1", &pipe), ("b2", &file)] {
        let news = async |news| node.sessions.take("s1", Body::Task(news)).await;
        news(TaskNews::Started(Task { id: id.into(), kind: "shell".into(), ..Default::default() })).await;
        news(TaskNews::Output { id: id.into(), path: path.to_string_lossy().into_owned() }).await;
    }
    common::until(&hub.session("s1"), |s| s.tasks.len() == 2).await;
    let reads = async |task: &str| {
        let ask = TaskOutputRequest { session: "s1".into(), task: task.into(), ..Default::default() };
        hub.ask(ask, |c, r| async move { c.sessions().task_output(r).await }).await.map(|r| r.output)
    };
    let all = async {
        // More often than the node has threads.
        for _ in 0..20 {
            assert!(reads("b1").await.unwrap_err().to_string().contains("no file"));
        }
        assert_eq!(reads("b2").await.unwrap(), "fine");
        let all = hub.session("s1").tasks().await.unwrap();
        assert_eq!((all.len(), all[1].last_line.as_str()), (2, "fine"));
    };
    let done = tokio::time::timeout(Duration::from_secs(10), all).await;
    if done.is_err() {
        // A thread that waits for good would hold up the end of the test too.
        eprintln!("the node waits for a pipe");
        std::process::exit(1);
    }
    stop.stop();
}

/// The real Claude Code that `CLAUDE` names, the program itself and not a wrapper: confined, with no host but loopback, and a stand-in for
/// the model. `CLAUDE=… cargo test -p saarthi-hub --test tasks -- --ignored --nocapture`, on macOS.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "runs the claude that CLAUDE names"]
async fn a_real_shell_is_stopped() {
    use saarthi_client::v2::StopTaskRequest;
    let real = std::env::var("CLAUDE").expect("it names the program");
    let dir = tempfile::Builder::new().prefix("x").tempdir_in("/private/tmp").unwrap();
    let base = dir.path().canonicalize().unwrap();
    let (root, config, claude) = (base.join("work"), base.join("config"), base.join("claude"));
    for d in [&root, &config, &base.join("tmp")] {
        std::fs::create_dir_all(d).unwrap();
    }
    let spikes = concat!(env!("CARGO_MANIFEST_DIR"), "/../../spikes/35-pi");
    let log = base.join("model.jsonl");
    let mut model =
        std::process::Command::new("python3").args([&format!("{spikes}/model.py"), "0"]).arg(&log).spawn().unwrap();
    let port = loop {
        let port = std::fs::read_to_string(base.join("model.jsonl.port")).unwrap_or_default();
        if !port.trim().is_empty() {
            break port.trim().to_string();
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    };
    let accepted = r#"{"hasCompletedOnboarding": true, "bypassPermissionsModeAccepted": true}"#;
    std::fs::write(config.join(".claude.json"), accepted).unwrap();
    std::fs::copy(format!("{spikes}/confine.sb"), base.join("confine.sb")).unwrap();
    let at = base.display();
    common::write_program(
        &claude,
        format!(
            "#!/bin/sh\nexport CLAUDE_CONFIG_DIR={at}/config CLAUDE_CODE_OAUTH_TOKEN=none ANTHROPIC_BASE_URL=http://127.0.0.1:{port} \
             DISABLE_AUTOUPDATER=1 CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC=1 CLAUDE_CODE_TMPDIR={at}/tmp TMPDIR={at}/tmp HOME={at}\n\
             exec /usr/bin/sandbox-exec -D ROOT={at} -f {at}/confine.sb {real} \"$@\"\n"
        ),
    );
    let (stop, addr) = HubProc::start(&base.join("hub.db"), "127.0.0.1:0");
    let (hold, roots) = (Duration::from_secs(30), std::slice::from_ref(&root));
    let program = claude.to_string_lossy();
    let _node = common::start_spawning_node(&addr, "t-node", &config, hold, &program, roots, Default::default()).await;
    let hub = app(&addr);
    common::linked(&hub).await;
    // One that nothing else on the machine is called like, with a child of its own.
    let word = format!("{}", 700_000 + std::process::id());
    let running = || {
        let out = std::process::Command::new("pgrep").args(["-f", &format!("sleep {word}")]).output().unwrap();
        String::from_utf8(out.stdout).unwrap().lines().count()
    };
    let command = format!("echo TICK; sleep {word} & sleep {word}; echo never");
    let call = serde_json::json!({"command": command, "description": "x", "run_in_background": true});
    let on = saarthi_client::On::node("test-node").dir(root.to_string_lossy());
    let start = hub.start(on).mode("bypassPermissions").prompt(format!("do: tool Bash {call} ;; say started"));
    let mut s = start.await.unwrap();
    println!("the turn: {:?}", s.wait().await.unwrap().reply);
    common::until(&s, |s| s.tasks.len() == 1).await;
    tokio::time::sleep(Duration::from_secs(1)).await;
    let task = s.get().await.unwrap().tasks[0].id.clone();
    println!("runs: {} processes; {:?}", running(), s.tasks().await.unwrap());
    let stops = async || {
        let r = StopTaskRequest { session: s.id().into(), task: task.clone() };
        hub.ask(r, |c, r| async move { c.sessions().stop_task(r).await }).await
    };
    let began = std::time::Instant::now();
    println!("stopped: {:?}", stops().await);
    while running() > 0 && began.elapsed() < Duration::from_secs(20) {
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    println!("{} processes after {:?}", running(), began.elapsed());
    for wait in [0, 3] {
        tokio::time::sleep(Duration::from_secs(wait)).await;
        println!("{wait} s on, the session: {:?}", s.get().await.unwrap().tasks);
        println!("  the list: {:?}", s.tasks().await.unwrap());
        let ask = TaskOutputRequest { session: s.id().into(), task: task.clone(), ..Default::default() };
        let out = hub.ask(ask, |c, r| async move { c.sessions().task_output(r).await }).await;
        println!("  its output: {:?}", out.map(|r| r.output));
    }
    println!("again: {:?}", stops().await);
    s.send("do: say still here").await.unwrap();
    println!("the next turn: {:?}", s.wait().await.unwrap().reply);
    let is = s.get().await.unwrap().tasks[0].clone();
    s.kill().await.unwrap();
    model.kill().unwrap();
    model.wait().unwrap();
    assert_eq!((running(), is.state(), is.exit_code), (0, TaskState::Stopped, None));
    stop.stop();
}
