//! The example app (`crates/node/examples/app.rs`, phase PHS-20261126-f3e51h item 17) end to
//! end against a hub on loopback: its embedded node and its client in one process by one
//! credential, a session spawned under a hub Claude account and its reply collected
//! without the stream. Claude Code is a script that posts the hooks Claude Code posts, a
//! prompt and a Stop with the turn's last message, and answers each prompt with a result.

mod common;

#[allow(dead_code)]
#[path = "../../node/examples/app.rs"]
mod app;

use std::os::unix::fs::PermissionsExt;

use common::{HubProc, fake_claude_api};
use saarthi_proto::control::v2::{Grant, InviteRequest, RedeemRequest, invite_request};

const FAKE: &str = r#"#!/bin/sh
id=""; url=""
while [ $# -gt 0 ]; do
  case "$1" in
    --session-id|--resume) id="$2"; shift ;;
    --settings) url=$(printf '%s' "$2" | grep -o 'http://[^"]*/hook' | head -1); shift ;;
  esac
  shift
done
[ -n "$url" ] || url=$(grep -o 'http://[^"]*/hook' "$CLAUDE_CONFIG_DIR/settings.json" | head -1)
post() { curl -s -X POST -H 'Content-Type: application/json' --data-binary "$1" "$url" > /dev/null; }
while IFS= read -r line; do
  case "$line" in *'"type":"user"'*)
    post "{\"hook_event_name\":\"UserPromptSubmit\",\"session_id\":\"$id\",\"cwd\":\"$PWD\",\"prompt\":\"go\"}"
    post "{\"hook_event_name\":\"Stop\",\"session_id\":\"$id\",\"cwd\":\"$PWD\",\"last_assistant_message\":\"Summary written to failures.md in $(basename "$PWD").\"}"
    echo '{"type":"result","subtype":"success"}' ;;
  esac
done
"#;

#[tokio::test(flavor = "multi_thread")]
async fn the_example_app_runs_a_job_on_its_own_node_and_collects_the_reply() {
    let dir = tempfile::tempdir().unwrap();
    let fake = dir.path().join("claude");
    std::fs::write(&fake, FAKE).unwrap();
    std::fs::set_permissions(&fake, std::fs::Permissions::from_mode(0o755)).unwrap();
    let root = dir.path().join("work");
    std::fs::create_dir_all(&root).unwrap();
    let (hub, addr) =
        HubProc::start_relaying(&dir.path().join("hub.db"), "127.0.0.1:0", "work tok-work\n", &fake_claude_api().await);
    let token = saarthi_node::identity::secret("sa_");
    let grant = Some(Grant { own_node: true, accounts: vec!["work".into()], ..Default::default() });
    let kind =
        invite_request::Kind::App(invite_request::NewApp { person: "owner".into(), name: "reports".into(), grant });
    let ask = InviteRequest { kind: Some(kind), address: "http://hub:7700".into(), ..Default::default() };
    let owner = common::app(&addr);
    let made = owner.ask(ask, |c, r| async move { c.admin().invite(r).await }).await.unwrap();
    let code = made.link.split('&').find_map(|p| p.strip_prefix("code=")).unwrap().to_string();
    let r = RedeemRequest { code, client_hash: saarthi_hub::tokens::hash(&token), ..Default::default() };
    owner.ask(r, |c, r| async move { c.hub().redeem(r).await }).await.unwrap();
    let config = app::Config {
        hub: format!("http://{addr}"),
        token,
        state: dir.path().join("node"),
        root,
        account: "work".into(),
        job: "1234".into(),
        prompt: "Summarise yesterday's failures".into(),
        claude: fake.to_string_lossy().into_owned(),
    };
    let reply = tokio::time::timeout(std::time::Duration::from_secs(60), app::run(config)).await.unwrap().unwrap();
    assert_eq!(reply, "Summary written to failures.md in 1234.");
    hub.stop();
}
