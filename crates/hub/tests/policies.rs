//! Policies from two places (phase PHS-20261126-f3e51h item 8) and nodes under the same
//! engine (item 9), end to end on loopback. Stored policies are listed beside the bootstrap
//! set, apply at once, are refused when they do not fit the schema and outlive a restart;
//! the bootstrap file is read again when it changes. A node gets a Claude token, and its
//! sessions reach the API, only under the accounts the policies give it. Every refusal is
//! recorded for the admin, newest first, the latest 10 000 kept (item 11).

mod common;

use std::time::Duration;

use common::{HubProc, fake_claude_api, post_hook, req, start_node, through_socket};
use saarthi_proto::control::v1::control_service_client::ControlServiceClient;
use saarthi_proto::control::v1::*;
use tonic::transport::Channel;

async fn node_id(c: &mut ControlServiceClient<Channel>) -> String {
    for _ in 0..250 {
        let nodes = c.list_nodes(req(ListNodesRequest {})).await.unwrap().into_inner().nodes;
        if let Some(n) = nodes.into_iter().find(|n| n.connected) {
            return n.id;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    panic!("no node connected");
}

const NO_SHELLS: &str = r#"@id("no-shells") forbid (principal, action == Saarthi::Action::"ListShells", resource);"#;

#[tokio::test(flavor = "multi_thread")]
async fn stored_policies_apply_at_once_are_checked_and_outlive_a_restart() {
    let dir = tempfile::tempdir().unwrap();
    let db = dir.path().join("hub.db");
    let (hub, addr) = HubProc::start(&db, "127.0.0.1:0");
    let _node = start_node(&addr, "t-node", &dir.path().join(".claude"), Duration::from_secs(5)).await;
    let mut c = ControlServiceClient::connect(format!("http://{addr}")).await.unwrap();
    let node = node_id(&mut c).await;
    let shells = |c: &mut ControlServiceClient<Channel>| {
        let mut c = c.clone();
        let node = node.clone();
        async move { c.list_shells(req(ListShellsRequest { node_id: node })).await.map(|_| ()).map_err(|e| e.code()) }
    };

    let listed = c.list_policies(req(ListPoliciesRequest {})).await.unwrap().into_inner();
    assert_eq!(listed.bootstrap_source, "built in");
    assert!(listed.bootstrap.contains(r#"@id("admin")"#));
    assert!(listed.stored.is_empty());
    assert_ne!(shells(&mut c).await, Err(tonic::Code::PermissionDenied));

    // Taken, and in force for the next call.
    let set = c
        .set_policy(req(SetPolicyRequest { id: "no-shells".into(), text: NO_SHELLS.into() }))
        .await
        .unwrap()
        .into_inner();
    assert_eq!(
        set.stored.iter().map(|p| (p.id.as_str(), p.updated_by.as_str())).collect::<Vec<_>>(),
        [("no-shells", "test-client")]
    );
    assert_eq!(shells(&mut c).await, Err(tonic::Code::PermissionDenied));

    // One that does not fit the schema is refused, and nothing changes.
    let bad = SetPolicyRequest {
        id: "bad".into(),
        text: "forbid (principal, action, resource) when { resource.nope };".into(),
    };
    let e = c.set_policy(req(bad)).await.unwrap_err();
    assert_eq!(e.code(), tonic::Code::InvalidArgument);
    assert!(e.message().starts_with("policy bad:"), "{}", e.message());
    let ids = |l: ListPoliciesResponse| l.stored.into_iter().map(|p| p.id).collect::<Vec<_>>();
    assert_eq!(ids(c.list_policies(req(ListPoliciesRequest {})).await.unwrap().into_inner()), ["no-shells"]);
    let e = c.set_policy(req(SetPolicyRequest { id: "has space".into(), text: NO_SHELLS.into() })).await.unwrap_err();
    assert_eq!(e.code(), tonic::Code::InvalidArgument);

    // It outlives a restart.
    drop(c);
    hub.stop();
    let (hub, addr) = HubProc::start(&db, "127.0.0.1:0");
    let _node = start_node(&addr, "t-node", &dir.path().join(".claude"), Duration::from_secs(5)).await;
    let mut c = ControlServiceClient::connect(format!("http://{addr}")).await.unwrap();
    let node = node_id(&mut c).await;
    let shells = |c: &mut ControlServiceClient<Channel>| {
        let mut c = c.clone();
        let node = node.clone();
        async move { c.list_shells(req(ListShellsRequest { node_id: node })).await.map(|_| ()).map_err(|e| e.code()) }
    };
    assert_eq!(shells(&mut c).await, Err(tonic::Code::PermissionDenied));

    // Removed, and the call is allowed again.
    let left = c.delete_policy(req(DeletePolicyRequest { id: "no-shells".into() })).await.unwrap().into_inner();
    assert!(left.stored.is_empty());
    assert_ne!(shells(&mut c).await, Err(tonic::Code::PermissionDenied));
    let e = c.delete_policy(req(DeletePolicyRequest { id: "no-shells".into() })).await.unwrap_err();
    assert_eq!(e.code(), tonic::Code::NotFound);
    hub.stop();
}

/// On tokio's own clock, which stands still while a file is read and otherwise goes to the next
/// timer at once: the file is looked at every five seconds.
#[tokio::test(start_paused = true)]
async fn the_bootstrap_file_is_read_again_when_it_changes() {
    use saarthi_hub::authz::{Authz, DEFAULT_POLICIES, Res};
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("policies.cedar");
    std::fs::write(&file, DEFAULT_POLICIES).unwrap();
    let authz = std::sync::Arc::new(Authz::new(DEFAULT_POLICIES, ["phone"], []).unwrap());
    authz.set_node("n1", &[]).unwrap();
    authz.set_bootstrap(DEFAULT_POLICIES, &file.display().to_string()).unwrap();
    tokio::spawn(saarthi_hub::authz::watch_file(authz.clone(), file.clone()));
    let lists = || {
        authz.allows(
            &saarthi_hub::who::Who::client("phone", "owner"),
            "ListShells",
            Res::Node("n1"),
            serde_json::json!({}),
        )
    };
    assert!(lists());
    std::fs::write(&file, format!("{DEFAULT_POLICIES}\n{NO_SHELLS}")).unwrap();
    tokio::time::sleep(Duration::from_secs(6)).await;
    assert!(!lists(), "the changed file applied");
    // A broken edit is refused; the set in force stays.
    std::fs::write(&file, "permit (principal, action, resource").unwrap();
    tokio::time::sleep(Duration::from_secs(6)).await;
    assert!(!lists());
    assert!(authz.allows(
        &saarthi_hub::who::Who::client("phone", "owner"),
        "ViewNode",
        Res::Node("n1"),
        serde_json::json!({})
    ));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_node_runs_only_under_the_accounts_policies_give_it() {
    let dir = tempfile::tempdir().unwrap();
    // By the names of a hub of 0.29, in the file a person keeps.
    let not_personal = r#"
        @id("not-personal")
        forbid (principal is Saarthi::Node, action in [Saarthi::Action::"GetClaudeToken", Saarthi::Action::"UseClaudeApi"], resource)
        when { resource == Saarthi::ClaudeAccount::"personal" };
    "#;
    let policies = format!("{}\n{not_personal}", saarthi_hub::authz::DEFAULT_POLICIES);
    let (hub, addr) = HubProc::start_as(
        saarthi_hub::config::Config {
            accounts: saarthi_hub::accounts::Accounts::parse("work tok-work\npersonal tok-personal\n").unwrap(),
            upstream: fake_claude_api().await,
            policies: Some((policies, "the test".into())),
            ..common::config(&dir.path().join("hub.db"))
        },
        "127.0.0.1:0",
        None,
    );
    let _node = start_node(&addr, "t-node", &dir.path().join(".claude"), Duration::from_secs(5)).await;
    let mut c = ControlServiceClient::connect(format!("http://{addr}")).await.unwrap();
    node_id(&mut c).await;
    let node_s = saarthi_node::hub_client::HubClient::new(format!("http://{addr}").into(), "t-node".into());
    let ask = |name: &str| node_s.account(Some(name.to_string()));
    assert!(ask("work").await.unwrap().account.is_some());
    let refused = ask("personal").await.unwrap_err();
    assert!(refused.contains("not allowed: GetAccount on this account"), "{refused}");

    // Through a proxy to the hub, as a session's requests go (ADR-0051).
    let api = |name: &str| {
        let api = node_s.clone();
        let socket = dir.path().join(format!("{name}.sock"));
        let proxy = saarthi_node::claude_api::Proxy::start(
            &socket,
            saarthi_node::claude_api::Upstream::Hub {
                api,
                name: name.into(),
                of: saarthi_node::claude_api::Whose::Nobody,
            },
        )
        .unwrap();
        (proxy, socket)
    };
    let (_work, socket) = api("work");
    let (status, json) = through_socket(&socket, "/v1/messages").await;
    assert!(status.contains("200"), "{status}");
    assert_eq!(json["auth"], "Bearer tok-work");
    let (_personal, socket) = api("personal");
    let (status, _) = through_socket(&socket, "/v1/messages").await;
    assert!(!status.contains("200"), "{status}");
    hub.stop();
}

#[tokio::test(flavor = "multi_thread")]
async fn a_refused_call_is_recorded_for_the_admin() {
    let dir = tempfile::tempdir().unwrap();
    let (hub, addr) = HubProc::start(&dir.path().join("hub.db"), "127.0.0.1:0");
    let _node = start_node(&addr, "t-node", &dir.path().join(".claude"), Duration::from_secs(5)).await;
    let mut c = ControlServiceClient::connect(format!("http://{addr}")).await.unwrap();
    let node = node_id(&mut c).await;
    c.set_policy(req(SetPolicyRequest { id: "no-shells".into(), text: NO_SHELLS.into() })).await.unwrap();
    for _ in 0..3 {
        let e = c.list_shells(req(ListShellsRequest { node_id: node.clone() })).await.unwrap_err();
        assert_eq!(e.message(), "not allowed: ListShells on this node");
    }
    let list = |before_id, limit| {
        let mut c = c.clone();
        async move { c.list_refusals(req(ListRefusalsRequest { before_id, limit })).await.unwrap().into_inner().refusals }
    };
    let mut got = list(0, 0).await;
    for _ in 0..250 {
        if got.len() == 3 {
            break;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
        got = list(0, 0).await;
    }
    assert_eq!(got.len(), 3);
    let r = &got[0];
    assert_eq!(
        (r.principal.as_str(), r.action.as_str(), r.resource.as_str(), r.reason.as_str()),
        (
            r#"Saarthi::Client::"test-client""#,
            "ListShells",
            format!(r#"Saarthi::Node::"{node}""#).as_str(),
            "refused by the policies"
        )
    );
    assert!(got[0].id > got[1].id && got[0].time_ms >= got[1].time_ms);
    // A page at a time, older than the last one seen.
    let first = list(0, 2).await;
    let next = list(first[1].id, 2).await;
    assert_eq!((first.len(), next.len(), next[0].id), (2, 1, got[2].id));
    hub.stop();
}

/// A list leaves out what a client may not see without recording a refusal for it: the client
/// asked for what it may see, and every poll would add a row.
#[tokio::test(flavor = "multi_thread")]
async fn a_request_left_out_of_the_list_is_no_refusal() {
    let dir = tempfile::tempdir().unwrap();
    let (hub, addr) = HubProc::start(&dir.path().join("hub.db"), "127.0.0.1:0");
    let node = start_node(&addr, "t-node", &dir.path().join(".claude"), Duration::from_secs(30)).await;
    let mut c = ControlServiceClient::connect(format!("http://{addr}")).await.unwrap();
    let id = node_id(&mut c).await;
    for session in ["mine", "theirs"] {
        let hook = serde_json::json!({"hook_event_name": "PermissionRequest", "session_id": session, "cwd": "/w", "tool_name": "Bash", "tool_input": {"command": "ls"}});
        tokio::spawn(post_hook(node.hooks, hook.to_string()));
    }
    let list = async |c: &mut ControlServiceClient<Channel>| {
        let pending = c.list_pending(req(ListPendingRequest {})).await.unwrap().into_inner().pending;
        pending.into_iter().map(|p| p.request.unwrap().session_id).collect::<Vec<_>>()
    };
    while list(&mut c).await.len() < 2 {
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    let text = format!(
        r#"forbid (principal, action == Saarthi::Action::"ViewSession", resource == Saarthi::Session::"{id}/theirs");"#
    );
    c.set_policy(req(SetPolicyRequest { id: "not-theirs".into(), text })).await.unwrap();
    for _ in 0..3 {
        assert_eq!(list(&mut c).await, ["mine"]);
    }
    // Refusals are recorded in order: once a real one is there, so is any the list made.
    c.set_policy(req(SetPolicyRequest { id: "no-shells".into(), text: NO_SHELLS.into() })).await.unwrap();
    c.list_shells(req(ListShellsRequest { node_id: id })).await.unwrap_err();
    let refused = loop {
        let got =
            c.list_refusals(req(ListRefusalsRequest { before_id: 0, limit: 0 })).await.unwrap().into_inner().refusals;
        if got.iter().any(|r| r.action == "ListShells") {
            break got;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    };
    assert_eq!(refused.iter().map(|r| r.action.as_str()).collect::<Vec<_>>(), ["ListShells"]);
    hub.stop();
}

#[tokio::test]
async fn the_hub_keeps_the_latest_refusals() {
    let dir = tempfile::tempdir().unwrap();
    let db = saarthi_hub::db::Db::open(&dir.path().join("hub.db")).await.unwrap();
    let kept = saarthi_hub::db::KEPT_REFUSALS;
    for i in 0..kept + 5 {
        let r = saarthi_hub::authz::Refusal {
            time_ms: i,
            principal: "p".into(),
            action: "a".into(),
            resource: "r".into(),
            reason: "refused by the policies".into(),
        };
        db.record_refusal(&r).await.unwrap();
    }
    let all = db.refusals(0, kept + 10).await.unwrap();
    assert_eq!(all.len() as i64, kept);
    assert_eq!((all[0].1.time_ms, all.last().unwrap().1.time_ms), (kept + 4, 5));
}
