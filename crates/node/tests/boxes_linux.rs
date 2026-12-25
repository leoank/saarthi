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
