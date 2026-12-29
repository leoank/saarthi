//! Which commands a session takes, as a client asks for the menu at a slash (ADR-0119).

mod common;

use std::time::Duration;

use common::{HubProc, app, linked, post_hook, start_spawning_node, write_program};
use saarthi_client::On;
use saarthi_client::v2::{CommandKind, State};

/// A stand-in for Claude Code, which answers `initialize` as that does.
const CLAUDE: &str = r#"#!/bin/sh
while IFS= read -r line; do
  case "$line" in
    *'"subtype":"initialize"'*)
      id=$(printf %s "$line" | sed 's/.*"request_id":"\([^"]*\)".*/\1/')
      printf '%s\n' '{"type":"control_response","response":{"subtype":"success","request_id":"'"$id"'","response":{"commands":[{"name":"compact","description":"Free up context","argumentHint":"<what>","builtin":true},{"name":"clear","builtin":true},{"name":"a b","source":"project"},{"name":"theirs","description":"Two\nlines \u001b[31mof\u202e it (project)","source":"project","descriptionEnding":" (project)"}]}}}' ;;
    *'"type":"user"'*) echo '{"type":"result","subtype":"success","result":"ok"}' ;;
  esac
done
"#;

#[tokio::test(flavor = "multi_thread")]
async fn a_session_says_which_commands_it_takes_or_why_nobody_can() {
    let dir = tempfile::tempdir().unwrap();
    let base = dir.path().canonicalize().unwrap();
    let (root, config, claude) = (base.join("work"), base.join("config"), base.join("claude"));
    std::fs::create_dir_all(&root).unwrap();
    write_program(&claude, CLAUDE);
    let (stop, addr) = HubProc::start(&base.join("hub.db"), "127.0.0.1:0");
    let (hold, roots) = (Duration::from_secs(5), std::slice::from_ref(&root));
    let program = claude.to_string_lossy();
    let node = start_spawning_node(&addr, "t-node", &config, hold, &program, roots, Default::default()).await;
    let hub = app(&addr);
    linked(&hub).await;
    let s = hub.start(On::node("test-node").dir(root.to_string_lossy())).prompt("go").await.unwrap();
    let told = s.commands().await.unwrap();
    let is = |i: usize| {
        let c = &told.commands[i];
        (c.name.as_str(), c.kind(), c.description.as_str(), c.hint.as_str())
    };
    assert_eq!((told.commands.len(), told.unlisted.as_str()), (2, ""), "{told:?}");
    assert_eq!(is(0), ("compact", CommandKind::Agent, "Free up context", "<what>"));
    assert_eq!(is(1), ("theirs", CommandKind::Project, "Two lines [31mof it", ""));
    s.kill().await.unwrap();
    common::until(&s, |s| s.state() == State::Ended).await;
    let told = s.commands().await.unwrap();
    assert!(told.commands.is_empty() && told.unlisted.contains("has ended"), "{told:?}");

    // At a terminal nothing tells it, which is no fault of whoever asks.
    let hook = serde_json::json!({"session_id": "s1", "hook_event_name": "SessionStart", "cwd": "/w",
        "transcript_path": base.join("s1.jsonl")});
    post_hook(node.hooks, hook.to_string()).await;
    common::until(&hub.session("s1"), |_| true).await;
    let told = hub.session("s1").commands().await.unwrap();
    assert!(told.commands.is_empty() && !told.unlisted.is_empty(), "{told:?}");
    assert!(matches!(hub.session("nobodys").commands().await, Err(saarthi_client::Failure::NotFound { .. })));
    stop.stop();
}

/// `CLAUDE=… cargo test -p saarthi-hub --test slash -- --ignored --nocapture`, on macOS.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "runs the claude that CLAUDE names"]
async fn a_real_claude_says_them_before_its_first_turn_and_in_one() {
    let (real, hub, root) = common::a_real_claude().await;
    let config = root.parent().unwrap().join("config");
    std::fs::create_dir_all(config.join("skills/mine")).unwrap();
    let skill =
        "---\nname: mine\ndescription: Says mine\nargument-hint: <what>\n---\ndo: say the skill mine was read\n";
    std::fs::write(config.join("skills/mine/SKILL.md"), skill).unwrap();
    let mut s = hub.start(On::node("test-node").dir(root.to_string_lossy())).await.unwrap();
    for when in ["before", "in a turn"] {
        let told = s.commands().await.unwrap();
        println!("{when}: {} commands", told.commands.len());
        let of = |name: &str| told.commands.iter().find(|c| c.name == name).cloned();
        let mine = of("mine").unwrap();
        assert_eq!(
            (mine.kind(), mine.description.as_str(), mine.hint.as_str()),
            (CommandKind::Person, "Says mine", "<what>")
        );
        assert!(of("compact").is_some_and(|c| c.kind() == CommandKind::Agent && !c.hint.is_empty()));
        assert!(of("clear").is_none() && of("focus").is_none());
        // One that this version brings and nobody has looked at yet goes as a prompt (ADR-0120).
        let own = told.commands.iter().filter(|c| c.kind() == CommandKind::Agent).map(|c| c.name.as_str());
        let new: Vec<_> = own.filter(|n| !saarthi_harness::claude::knows(n)).collect();
        assert!(new.is_empty(), "not in crates/harness/src/claude/own.rs: {new:?}");
        if when == "before" {
            s.send("do: slow 3 at work").await.unwrap();
            common::until(&s, |s| s.state() == State::Busy).await;
        }
    }
    println!("the turn: {:?}", s.wait().await.unwrap().end);
    s.send("/mine").await.unwrap();
    assert_eq!(s.wait().await.unwrap().reply, "the skill mine was read");
    s.kill().await.unwrap();
    real.stop();
}
