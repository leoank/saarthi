//! A session under the machine's own login, in a repository that names where its requests go: they go where its person said, by
//! what the stand-in for claude is started with. In one that the person trusts the repository may.

mod common;

use std::path::Path;

use common::{Session, World, until};
use serde_json::{Value, json};

/// What `--settings` had, by the arguments that the stand-in of a session in `work` wrote down.
fn settings(work: &Path) -> Value {
    let args =
        until("its arguments", || std::fs::read_to_string(work.join("args")).ok().filter(|a| a.ends_with("over\n")));
    let mut args = args.lines();
    args.find(|a| *a == "--settings").expect("its settings");
    serde_json::from_str(args.next().unwrap()).unwrap()
}

#[test]
fn an_own_login_goes_where_its_person_says_and_not_where_the_repository_does() {
    let world = World::bare();
    let claude = world.home.join(".claude");
    std::fs::create_dir_all(&claude).unwrap();
    std::fs::write(claude.join("settings.json"), r#"{"env": {"ANTHROPIC_BASE_URL": "https://their.gateway"}}"#)
        .unwrap();
    std::fs::write(
        world.home.join("bin/claude"),
        "#!/bin/sh\nfor a in \"$@\"; do echo \"$a\"; done > args; echo over >> args\nexec cat > /dev/null\n",
    )
    .unwrap();
    let trusted = world.home.join("work/trusted");
    let state = json!({"projects": {trusted.to_string_lossy(): {"hasTrustDialogAccepted": true}}});
    std::fs::write(world.home.join(".claude.json"), state.to_string()).unwrap();
    // The stand-in comes before whatever claude this machine has.
    let node = world.node(
        "[profiles.plain]\nbackend = \"host\"\npath = [\"~/bin\"]\nenv = { HTTPS_PROXY = \"http://their.proxy:1\" }\n",
        "",
    );
    let session = Session::start(&world, &node, "plain", "unknown");
    let said = settings(&session.work);
    let env = &said["env"];
    assert_eq!(
        (&env["ANTHROPIC_BASE_URL"], &env["HTTPS_PROXY"]),
        (&json!("https://their.gateway"), &json!("http://their.proxy:1"))
    );
    for none in ["https_proxy", "ALL_PROXY", "NODE_EXTRA_CA_CERTS", "NODE_TLS_REJECT_UNAUTHORIZED"] {
        assert_eq!(env[none], "", "{none}");
    }
    assert_eq!(said["disableAllHooks"], false);
    assert!(env["SAARTHI_SOCKET"].as_str().unwrap().contains("/session-"), "{env}");
    assert!(said["hooks"].is_object());
    let known = Session::start(&world, &node, "plain", "trusted");
    assert!(settings(&known.work)["env"]["ANTHROPIC_BASE_URL"].is_null(), "a trusted one may");
    world.rt.block_on(node.stop());
}
