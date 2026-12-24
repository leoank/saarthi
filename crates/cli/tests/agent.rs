//! A command with no way to the hub says so at once: the agent that would carry it
//! (ADR-0085) cannot start, so there is nothing to wait for.

use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::UnixListener;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

#[test]
fn a_command_with_no_route_fails_at_once_and_says_why() {
    let dir = tempfile::tempdir().unwrap();
    let token = dir.path().join("token");
    std::fs::write(&token, "t").unwrap();
    // The first start of a newly built program is macOS's to look over: 0.8 s and more for a Nix
    // build's user, where the command itself takes 0.2.
    Command::new(env!("CARGO_BIN_EXE_saarthi")).arg("--version").output().unwrap();
    // A user with no ctl.toml, no auth key and no agent.
    let asked = Instant::now();
    let out = Command::new(env!("CARGO_BIN_EXE_saarthi"))
        .env_remove("SAARTHI_HUB")
        .env_remove("SAARTHI_DIRECT")
        .env("HOME", dir.path())
        .env("XDG_STATE_HOME", dir.path().join("state"))
        .env("XDG_CONFIG_HOME", dir.path().join("config"))
        .args(["ctl", "--token-file"])
        .arg(&token)
        .arg("nodes")
        .output()
        .unwrap();
    let took = asked.elapsed();
    let said = String::from_utf8_lossy(&out.stderr);
    assert!(!out.status.success());
    assert!(took < Duration::from_secs(2), "said so after {took:?}: {said}");
    assert!(said.contains("tailnet_authkey_file") && said.contains("--direct"), "{said}");
}

/// The agent's first join may take most of a minute, and the command waits for it: here the
/// test is the agent, holding its lock, so that the one the command starts leaves, and it comes
/// up after longer than a connection to the hub may take (6 s).
#[test]
fn a_command_waits_for_the_agent_s_first_join() {
    let dir = tempfile::tempdir().unwrap();
    let (token, key) = (dir.path().join("token"), dir.path().join("key"));
    std::fs::write(&token, "t").unwrap();
    std::fs::write(&key, "k").unwrap();
    std::fs::create_dir_all(dir.path().join("config/saarthi")).unwrap();
    std::fs::write(
        dir.path().join("config/saarthi/ctl.toml"),
        format!("tailnet_authkey_file = \"{}\"\n", key.display()),
    )
    .unwrap();
    let state = dir.path().join("state/saarthi/cli");
    std::fs::create_dir_all(&state).unwrap();
    let lock = std::fs::File::create(state.join("agent.lock")).unwrap();
    lock.lock().unwrap();

    let command = Command::new(env!("CARGO_BIN_EXE_saarthi"))
        .env_remove("SAARTHI_HUB")
        .env_remove("SAARTHI_DIRECT")
        .env("HOME", dir.path())
        .env("XDG_STATE_HOME", dir.path().join("state"))
        .env("XDG_CONFIG_HOME", dir.path().join("config"))
        .args(["ctl", "--token-file"])
        .arg(&token)
        .arg("nodes")
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    std::thread::sleep(Duration::from_secs(7));
    let agent = UnixListener::bind(state.join("agent.sock")).unwrap();
    std::thread::spawn(move || {
        for conn in agent.incoming() {
            let mut conn = BufReader::new(conn.unwrap());
            let mut asked = String::new();
            // The command may only look whether the agent is there.
            if conn.read_line(&mut asked).unwrap_or(0) > 0 {
                conn.get_mut().write_all(format!("error the agent was asked to {asked}").as_bytes()).unwrap();
            }
        }
    });
    let out = command.wait_with_output().unwrap();
    let said = String::from_utf8_lossy(&out.stderr);
    assert!(said.contains("the agent was asked to dial"), "{said}");
}
