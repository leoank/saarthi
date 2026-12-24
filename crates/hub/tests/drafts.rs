//! Draft prompts on the hub (phase PHS-20261214-rk9bm8 item 7), end to end on loopback: a
//! draft written by one client is read back and reaches every watcher; a prompt sent to the
//! session empties it everywhere; the new-session form has one of its own; one too large is
//! refused.

mod common;

use std::os::unix::fs::PermissionsExt;
use std::time::Duration;

use common::{HubProc, start_spawning_node};
use saarthi_proto::control::v1::control_service_client::ControlServiceClient;
use saarthi_proto::control::v1::*;
use tonic::transport::Channel;

const FAKE: &str = r#"#!/bin/sh
while IFS= read -r line; do
  case "$line" in
    *'"type":"user"'*) echo '{"type":"result","subtype":"success"}' ;;
  esac
done
"#;

fn req<T>(body: T) -> tonic::Request<T> {
    let mut r = tonic::Request::new(body);
    r.metadata_mut().insert("authorization", "Bearer t-client".parse().unwrap());
    r
}

async fn connected(c: &mut ControlServiceClient<Channel>) -> Node {
    loop {
        let nodes = c.list_nodes(req(ListNodesRequest {})).await.unwrap().into_inner().nodes;
        if let Some(n) = nodes.into_iter().find(|n| n.connected) {
            return n;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

/// The next draft the watch stream brings.
async fn next_draft(watch: &mut tonic::Streaming<Update>) -> Draft {
    loop {
        let u = tokio::time::timeout(Duration::from_secs(10), watch.message())
            .await
            .expect("in time")
            .unwrap()
            .expect("an update");
        if let Some(update::Body::Draft(d)) = u.body {
            return d;
        }
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_draft_is_shared_by_every_client_and_a_sent_prompt_empties_it() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("work");
    std::fs::create_dir_all(root.join("repo")).unwrap();
    let fake = dir.path().join("claude");
    std::fs::write(&fake, FAKE).unwrap();
    std::fs::set_permissions(&fake, std::fs::Permissions::from_mode(0o755)).unwrap();
    let (hub, addr) = HubProc::start(&dir.path().join("hub.db"), "127.0.0.1:0");
    let _node = start_spawning_node(
        &addr,
        "t-node",
        &dir.path().join(".claude"),
        Duration::from_secs(30),
        &fake.to_string_lossy(),
        std::slice::from_ref(&root),
        Default::default(),
    )
    .await;
    let mut c = ControlServiceClient::connect(format!("http://{addr}")).await.unwrap();
    let node = connected(&mut c).await;
    let cwd = root.canonicalize().unwrap().join("repo").to_string_lossy().into_owned();
    let id = c
        .spawn(req(SpawnRequest { node_id: node.id.clone(), cwd, ..Default::default() }))
        .await
        .unwrap()
        .into_inner()
        .session_id;
    let mut watch = c.watch(req(WatchRequest::default())).await.unwrap().into_inner();

    let set = |text: &str| SetDraftRequest { node_id: node.id.clone(), session_id: id.clone(), text: text.into() };
    let get = GetDraftRequest { node_id: node.id.clone(), session_id: id.clone() };
    assert_eq!(c.get_draft(req(get.clone())).await.unwrap().into_inner().text, "");
    let kept = c.set_draft(req(set("fix the flaky test"))).await.unwrap().into_inner();
    assert_eq!((kept.text.as_str(), kept.by.as_str()), ("fix the flaky test", "test-client"));
    let seen = next_draft(&mut watch).await;
    assert_eq!((seen.session_id.as_str(), seen.text.as_str()), (id.as_str(), "fix the flaky test"));
    assert_eq!(c.get_draft(req(get.clone())).await.unwrap().into_inner().text, "fix the flaky test");

    // Sent: empty everywhere.
    let sent = c
        .prompt(req(PromptRequest {
            node_id: node.id.clone(),
            session_id: id.clone(),
            text: "fix the flaky test".into(),
            ..Default::default()
        }))
        .await
        .unwrap()
        .into_inner();
    assert!(sent.ok, "{}", sent.error);
    assert_eq!(next_draft(&mut watch).await.text, "");
    assert_eq!(c.get_draft(req(get)).await.unwrap().into_inner().text, "");

    // The new-session form's own.
    c.set_draft(req(SetDraftRequest { text: "plan the release".into(), ..Default::default() })).await.unwrap();
    let form = next_draft(&mut watch).await;
    assert_eq!((form.node_id.as_str(), form.session_id.as_str(), form.text.as_str()), ("", "", "plan the release"));
    assert_eq!(c.get_draft(req(GetDraftRequest::default())).await.unwrap().into_inner().text, "plan the release");

    // One id alone is neither a session nor the form: refused, not left unchecked.
    for (node_id, session_id) in [(node.id.clone(), String::new()), (String::new(), id.clone())] {
        let half = c
            .set_draft(req(SetDraftRequest {
                node_id: node_id.clone(),
                session_id: session_id.clone(),
                text: "x".into(),
            }))
            .await
            .unwrap_err();
        assert_eq!(half.code(), tonic::Code::InvalidArgument);
        let half = c.get_draft(req(GetDraftRequest { node_id, session_id })).await.unwrap_err();
        assert_eq!(half.code(), tonic::Code::InvalidArgument);
    }
    let big = c.set_draft(req(set(&"x".repeat(300 * 1024)))).await.unwrap_err();
    assert_eq!(big.code(), tonic::Code::InvalidArgument);
    hub.stop();
}
