//! Which agents a machine is said to have: those that its login shell finds, also when they come or go while its node runs.

mod common;

use std::path::{Path, PathBuf};
use std::time::Duration;

use common::{HubProc, app, write_program};
use saarthi_client::On;
use saarthi_node::node::{Hub, Machine, Node, Options, Tuning};

async fn node(home: &Path, addr: &str) -> Node {
    node_by(home, addr, "").await
}

/// One whose login shell has this in its profile.
async fn node_by(home: &Path, addr: &str, profile: &str) -> Node {
    // It writes down each time that it is asked.
    let shell = format!("#!/bin/sh\necho >> '{}'\n{profile}\nexec /bin/sh \"$@\"\n", home.join("asked").display());
    write_program(home.join("sh"), shell);
    let opts = Options {
        hub: Some(Hub::direct(format!("http://{addr}"), "t-node".to_string())),
        claude: home.join("claude").to_string_lossy().into_owned(),
        spawn_roots: vec![PathBuf::from(home)],
        tuning: Tuning { shell: home.join("sh"), agents_every: Duration::from_millis(50), ..Default::default() },
        machine: Some(Machine { pi: home.join("pi").to_string_lossy().into_owned(), ..Machine::of(home) }),
        ..Options::new("test-node", home.join("state"))
    };
    Node::start(opts).await.unwrap()
}

/// Until the hub says these of it, whom nobody has asked to start one.
async fn offers(addr: &str, these: &[&str]) {
    let mut last = None;
    let said = async {
        loop {
            let nodes = app(addr).nodes().await.unwrap();
            // One that is known and has not linked yet offers nothing either.
            let names = nodes
                .first()
                .filter(|n| n.connected)
                .map(|n| n.harnesses.iter().map(|h| h.name.clone()).collect::<Vec<_>>());
            last.clone_from(&names);
            if names.is_some_and(|n| n == these) {
                return;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    };
    tokio::time::timeout(Duration::from_secs(60), said).await.ok();
    assert_eq!(last.unwrap_or_default(), these);
}

#[tokio::test(flavor = "multi_thread")]
async fn an_agent_that_comes_or_goes_while_the_node_runs_is_offered_or_not() {
    let (_tmp, home) = common::folder();
    std::fs::remove_file(home.join("claude")).unwrap();
    let (_hub, addr) = HubProc::start(&home.join("hub.db"), "127.0.0.1:0");
    let node = node(&home, &addr).await;
    let there = |program: PathBuf, version: &str| {
        write_program(home.join("new"), format!("#!/bin/sh\necho {version}\n"));
        std::fs::rename(home.join("new"), program).unwrap();
    };
    // Without Claude Code a start says why, and nothing is begun that ends at once.
    offers(&addr, &[]).await;
    let on = || On::node("test-node").dir(home.to_string_lossy());
    let why = app(&addr).start(on()).harness("claude-code").prompt("go").await.map(|_| ()).unwrap_err().to_string();
    assert!(why.contains("there is no ") && why.contains("on this machine"), "{why}");
    assert!(app(&addr).sessions(Default::default()).await.unwrap().is_empty());

    there(home.join("pi"), "1.11.0");
    offers(&addr, &["pi"]).await;
    there(home.join("claude"), "2.1.354");
    offers(&addr, &["claude-code", "pi"]).await;
    // Nothing is missing, and no shell is started any more to find that out.
    let asked = || std::fs::read_to_string(home.join("asked")).unwrap().len();
    let before = asked();
    tokio::time::sleep(Duration::from_secs(1)).await;
    assert_eq!(asked(), before, "in 20 times of asking");
    // One that goes is missed by the first start of it.
    std::fs::remove_file(home.join("claude")).unwrap();
    app(&addr).start(on()).prompt("go").await.unwrap();
    offers(&addr, &["pi"]).await;
    drop(node);
}

/// A node is there before its login shell has said what the machine has: a start that comes in between waits for that.
#[tokio::test(flavor = "multi_thread")]
async fn a_start_as_the_node_has_just_begun_waits_until_it_is_known_whether_there_is_a_claude() {
    let (_tmp, home) = common::folder();
    std::fs::remove_file(home.join("claude")).unwrap();
    let (_hub, addr) = HubProc::start(&home.join("hub.db"), "127.0.0.1:0");
    let node = node_by(&home, &addr, "sleep 1").await;
    common::linked(&app(&addr)).await;
    let start = app(&addr).start(On::node("test-node").dir(home.to_string_lossy())).prompt("go");
    let why = start.await.map(|_| ()).unwrap_err().to_string();
    assert!(why.contains("there is no ") && why.contains("on this machine"), "{why}");
    assert!(app(&addr).sessions(Default::default()).await.unwrap().is_empty());
    drop(node);
}

/// Who names no agent means Claude Code, also while it is gone for a moment: Pi, which is there, is not started for it.
#[tokio::test(flavor = "multi_thread")]
async fn no_other_agent_is_started_where_claude_was_meant() {
    let (_tmp, home) = common::folder();
    let (_hub, addr) =
        HubProc::start_relaying(&home.join("hub.db"), "127.0.0.1:0", "work t-work\n", "http://127.0.0.1:1");
    let node = node(&home, &addr).await;
    let started = home.join("pi-started");
    let pi = format!("#!/bin/sh\n[ \"$1\" = --version ] && echo 1.11.0 && exit\ntouch '{}'\n", started.display());
    write_program(home.join("pi"), pi);
    offers(&addr, &["claude-code", "pi"]).await;
    let on = || On::node("test-node").dir(home.join("work").to_string_lossy());
    std::fs::rename(home.join("claude"), home.join("away")).unwrap();
    app(&addr).start(on()).prompt("go").await.unwrap();
    offers(&addr, &["pi"]).await;
    for start in [app(&addr).start(on()), app(&addr).start(on()).account("work")] {
        let why = start.mode("bypassPermissions").prompt("go").await.map(|_| ()).unwrap_err().to_string();
        assert!(why.contains("no sessions of claude-code") && why.contains("name another"), "{why}");
    }
    assert!(!started.exists() && app(&addr).sessions(Default::default()).await.unwrap().is_empty());
    // It is there again: the next start finds it, and need not wait until it is offered.
    std::fs::rename(home.join("away"), home.join("claude")).unwrap();
    let s = app(&addr).start(on()).prompt("go").await.unwrap();
    assert_eq!(s.get().await.unwrap().harness, "claude-code");
    drop(node);
}
