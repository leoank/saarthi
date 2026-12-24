//! A command with no way to the hub says so at once: the agent that would carry it
//! (ADR-0085) cannot start, so there is nothing to wait for.

use std::process::Command;
use std::time::{Duration, Instant};

#[test]
fn a_command_with_no_route_fails_at_once_and_says_why() {
    let dir = tempfile::tempdir().unwrap();
    let token = dir.path().join("token");
    std::fs::write(&token, "t").unwrap();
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
