//! `saarthi.control.v2` (ADR-0103) as the hub serves it beside v1, over gRPC, with a real node.

mod common;

use std::time::Duration;

use common::{CLIENT_TOKENS, HubProc, TOKENS, fake_claude_api, post_hook, req, start_node};
use saarthi_hub::accounts::Accounts;
use saarthi_hub::config::Config;
use saarthi_hub::tokens::Tokens;
use saarthi_proto::control::v1::{SetLabelsRequest, control_service_client::ControlServiceClient};
use saarthi_proto::control::v2::accounts_client::AccountsClient;
use saarthi_proto::control::v2::admin_client::AdminClient;
use saarthi_proto::control::v2::failure::Why;
use saarthi_proto::control::v2::hub_client::HubClient;
use saarthi_proto::control::v2::labels_client::LabelsClient;
use saarthi_proto::control::v2::nodes_client::NodesClient;
use saarthi_proto::control::v2::notifications_client::NotificationsClient;
use saarthi_proto::control::v2::stats_client::StatsClient;
use saarthi_proto::control::v2::*;
use saarthi_proto::failure::why;
use tokio::sync::mpsc;
use tokio_stream::wrappers::ReceiverStream;
use tonic::Code;
use tonic::transport::Channel;

const HOLD: Duration = Duration::from_secs(30);

async fn channel(addr: &str) -> Channel {
    Channel::from_shared(format!("http://{addr}")).unwrap().connect().await.unwrap()
}

/// Waits until the hub has the one node, and what it says of it.
async fn connected(c: &mut NodesClient<Channel>) -> Node {
    for _ in 0..500 {
        let nodes = c.list(req(ListNodesRequest {})).await.unwrap().into_inner().nodes;
        if let Some(n) = nodes.into_iter().find(|n| n.connected) {
            return n;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    panic!("no node connected");
}

#[tokio::test(flavor = "multi_thread")]
async fn machines_are_listed_reached_and_set() {
    let dir = tempfile::tempdir().unwrap();
    let (hub, addr) = HubProc::start(&dir.path().join("hub.db"), "127.0.0.1:0");
    let node_ = start_node(&addr, "t-node", &dir.path().join(".claude"), HOLD).await;
    let ch = channel(&addr).await;

    let hello = HubClient::new(ch.clone()).hello(req(HelloRequest::default())).await.unwrap().into_inner();
    let you = hello.you.unwrap();
    assert_eq!((hello.revision, you.launcher.as_str(), you.person.as_str()), (REVISION, "client:test-client", "owner"));
    let stranger = HubClient::new(ch.clone()).hello(HelloRequest::default()).await.unwrap_err();
    assert_eq!(stranger.code(), Code::Unauthenticated);

    let mut nodes = NodesClient::new(ch);
    let node = connected(&mut nodes).await;
    assert_eq!((node.name.as_str(), node.account.as_str()), ("test-node", "local"));
    assert_eq!(node.harnesses[0].name, "claude-code");
    assert!(node.harnesses[0].caps.as_ref().unwrap().modes.iter().any(|m| m == "plan"));
    // It takes no sessions, as it has no roots, and serves nothing.
    let can: Vec<NodeAct> = node.can().collect();
    assert_eq!(can, [NodeAct::Shell, NodeAct::KeepAwake, NodeAct::SetAccount]);

    // By its name as well as by its id; another is no machine, and one said by nothing is none either.
    let set = |node: &str, change| req(SetNodeRequest { node: node.into(), change: Some(change) });
    nodes.set(set("test-node", set_node_request::Change::KeepAwake(true))).await.unwrap();
    nodes.set(set(&node.id, set_node_request::Change::Account("local".into()))).await.unwrap();
    let e = nodes.set(set("rogue", set_node_request::Change::KeepAwake(true))).await.unwrap_err();
    assert_eq!(e.code(), Code::NotFound);
    let e = nodes.set(set("", set_node_request::Change::KeepAwake(true))).await.unwrap_err();
    assert_eq!(e.code(), Code::InvalidArgument);
    let e = nodes.set(set("test-node", set_node_request::Change::Account("work".into()))).await.unwrap_err();
    assert_eq!(e.code(), Code::NotFound);

    // A command: what comes out, apart, and its end.
    let (up, rx) = mpsc::channel(8);
    let say = |body| ExecUp { body: Some(body) };
    let command = "cat; echo no >&2; exit 7".to_string();
    up.send(say(exec_up::Body::Open(exec_up::Open { node: "test-node".into(), command }))).await.unwrap();
    up.send(say(exec_up::Body::Stdin(b"in".to_vec()))).await.unwrap();
    up.send(say(exec_up::Body::Eof(exec_up::Eof {}))).await.unwrap();
    let mut down = nodes.exec(req(ReceiverStream::new(rx))).await.unwrap().into_inner();
    let (mut out, mut err, mut code) = (Vec::new(), Vec::new(), None);
    while let Some(m) = down.message().await.unwrap() {
        match m.body.unwrap() {
            exec_down::Body::Stdout(b) => out.extend(b),
            exec_down::Body::Stderr(b) => err.extend(b),
            exec_down::Body::Exited(c) => code = Some(c),
        }
    }
    assert_eq!((&out[..], &err[..], code), (&b"in"[..], &b"no\n"[..], Some(7)));

    // A shell, which is listed, and ended; attaching to one that is gone is the call's failure.
    let open = |shell: String| TerminalUp {
        body: Some(terminal_up::Body::Open(terminal_up::Open {
            node: node.id.clone(),
            shell,
            size: Some(Size { cols: 80, rows: 24, ..Default::default() }),
        })),
    };
    let (up, rx) = mpsc::channel(8);
    up.send(open(String::new())).await.unwrap();
    let mut down = nodes.terminal(req(ReceiverStream::new(rx))).await.unwrap().into_inner();
    let Some(terminal_down::Body::Attached(shell)) = down.message().await.unwrap().unwrap().body else {
        panic!("not attached first");
    };
    let on = || req(ShellsRequest { node: "test-node".into() });
    let listed = nodes.shells(on()).await.unwrap().into_inner().shells;
    assert_eq!((listed.len(), &listed[0].id, listed[0].size.unwrap().cols), (1, &shell, 80));
    nodes.kill_shell(req(KillShellRequest { node: node.id.clone(), shell: shell.clone() })).await.unwrap();
    let gone = req(KillShellRequest { node: node.id.clone(), shell: "nope".into() });
    assert_eq!(nodes.kill_shell(gone).await.unwrap_err().code(), Code::NotFound);
    let (up, rx) = mpsc::channel(8);
    up.send(open("nope".into())).await.unwrap();
    let mut down = nodes.terminal(req(ReceiverStream::new(rx))).await.unwrap().into_inner();
    assert_eq!(down.message().await.unwrap_err().code(), Code::FailedPrecondition);

    // One that is not there is said to be away, by its name.
    node_.task.abort();
    let e = loop {
        match nodes.set(set("test-node", set_node_request::Change::KeepAwake(true))).await {
            Err(e) => break e,
            Ok(_) => tokio::time::sleep(Duration::from_millis(20)).await,
        }
    };
    let away = Away { hub: false, node: "test-node".into() };
    assert_eq!((e.code(), why(&e)), (Code::Unavailable, Some(Why::Away(away))));
    hub.stop();
}

#[tokio::test(flavor = "multi_thread")]
async fn accounts_labels_and_people_are_read_and_set() {
    let dir = tempfile::tempdir().unwrap();
    let tokens = |text| Tokens::parse(text).unwrap();
    let cfg = Config {
        accounts: Accounts::parse("work t-work\n").unwrap(),
        upstream: fake_claude_api().await,
        admin_origin: Some("https://hub.example".parse().unwrap()),
        ..Config::new(dir.path().join("hub.db"), tokens(TOKENS), tokens(CLIENT_TOKENS))
    };
    let (hub, addr) = HubProc::start_as(cfg, "127.0.0.1:0", None);
    let node = start_node(&addr, "t-node", &dir.path().join(".claude"), HOLD).await;
    let ch = channel(&addr).await;
    let id = connected(&mut NodesClient::new(ch.clone())).await.id;

    let mut accounts = AccountsClient::new(ch.clone());
    let set = SetAccountDefaultsRequest {
        name: "work".into(),
        expires_ms: Some(9_000_000_000_000),
        default_model: Some("opus".into()),
    };
    let set = accounts.set(req(set)).await.unwrap().into_inner();
    let listed = accounts.list(req(ListAccountsRequest {})).await.unwrap().into_inner().accounts;
    assert_eq!(listed, [set]);
    let a = &listed[0];
    assert_eq!((a.provider.as_str(), a.kind(), a.person.as_str()), ("anthropic", account::Kind::OauthToken, "owner"));
    assert_eq!((a.expires_ms, a.expiry_set, a.default_model.as_str()), (9_000_000_000_000, true, "opus"));
    assert!(a.can_set && a.windows.is_none());
    let models = accounts.models(req(ModelsRequest::default())).await.unwrap().into_inner();
    assert_eq!((models.account.as_str(), models.models[0].id.as_str()), ("work", "claude-opus-5-6"));

    // Three sessions in two directories: labels, their values, and none.
    for (s, cwd) in [("s1", "/w/app"), ("s2", "/w/app/sub"), ("s3", "/w/other")] {
        let hook = serde_json::json!({"session_id": s, "hook_event_name": "SessionStart", "cwd": cwd,
            "transcript_path": dir.path().join(format!("{s}.jsonl"))});
        post_hook(node.hooks, hook.to_string()).await;
    }
    let mut labels = LabelsClient::new(ch.clone());
    let rule = |remote: &str| Rule {
        id: "app".into(),
        cwd: "/w/app".into(),
        remote: remote.into(),
        labels: [("project".to_string(), "app".to_string())].into(),
        everyone: true,
        ..Default::default()
    };
    let would = async |labels: &mut LabelsClient<Channel>| {
        let r = SetRuleRequest { rule: Some(rule("")), dry_run: true };
        labels.set_rule(req(r)).await.unwrap().into_inner().filed
    };
    while would(&mut labels).await < 2 {
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    assert!(labels.rules(req(RulesRequest {})).await.unwrap().into_inner().rules.is_empty());
    let r = labels.set_rule(req(SetRuleRequest { rule: Some(rule("")), dry_run: false })).await.unwrap();
    assert_eq!(r.into_inner().filed, 2);
    let e = labels.set_rule(req(SetRuleRequest { rule: Some(rule("github.com/x")), dry_run: false })).await;
    assert!(matches!(why(&e.unwrap_err()), Some(Why::Unsupported(u)) if u.what == "rule.remote"));
    let mut v1 = ControlServiceClient::new(ch.clone());
    let set = [("project".to_string(), "other".to_string())].into();
    let r = SetLabelsRequest { node_id: id, session_id: "s3".into(), set, remove: vec![] };
    v1.set_labels(req(r)).await.unwrap();
    let values = labels.values(req(ValuesRequest::default())).await.unwrap().into_inner().values;
    let mut values: Vec<_> = values.into_iter().map(|v| (v.value, v.sessions)).collect();
    values.sort();
    assert_eq!(values, [("app".to_string(), 2), ("other".to_string(), 1)]);
    labels.delete_rule(req(DeleteRuleRequest { id: "app".into() })).await.unwrap();

    // What a filter cannot be judged by is refused.
    let mut stats = StatsClient::new(ch.clone());
    let of = |filter| StatsRequest { filter: Some(filter), group_by: GroupBy::Account.into(), ..Default::default() };
    let all = stats.query(req(of(Filter { launched_by: "me".into(), ..Default::default() }))).await.unwrap();
    assert!(all.into_inner().groups.is_empty());
    let e = stats.query(req(of(Filter { remote: "x".into(), ..Default::default() }))).await.unwrap_err();
    assert!(matches!(why(&e), Some(Why::Unsupported(u)) if u.what == "filter.remote"));

    let mut push = NotificationsClient::new(ch.clone());
    let mut held = push.subscribe(req(SubscribeRequest {})).await.unwrap().into_inner();
    assert_eq!(held.message().await.unwrap().unwrap().push_json, "");
    let endpoint = |endpoint: &str| req(RegisterPushRequest { endpoint: endpoint.into(), unregister: false });
    push.register_push(endpoint("https://push.example/1")).await.unwrap();
    assert_eq!(push.register_push(endpoint("ftp://x")).await.unwrap_err().code(), Code::InvalidArgument);

    let mut admin = AdminClient::new(ch);
    admin.onboard(req(OnboardRequest { name: "ana".into(), role: "member".into() })).await.unwrap();
    let invite = InviteRequest { kind: Some(invite_request::Kind::Person("ana".into())) };
    assert!(admin.invite(req(invite)).await.unwrap().into_inner().link.starts_with("https://hub.example/enrol#"));
    let people = admin.people(req(PeopleRequest {})).await.unwrap().into_inner().people;
    let people: Vec<_> = people.iter().map(|p| (p.name.as_str(), p.role.as_str(), p.owner)).collect();
    assert_eq!(people, [("owner", "admin", true), ("ana", "member", false)]);
    let tokens = admin.credentials(req(CredentialsRequest {})).await.unwrap().into_inner().credentials;
    assert!(tokens.iter().any(|t| t.kind == "client" && t.name == "test-client" && t.from_file));
    let policy = r#"@id("ana-reads") permit (principal == Saarthi::Person::"ana", action in Saarthi::Action::"read", resource);"#;
    admin.set_policy(req(SetPolicyRequest { id: "ana".into(), text: policy.into() })).await.unwrap();
    let entity = |r#type: &str, id: &str| Some(try_policy_request::Entity { r#type: r#type.into(), id: id.into() });
    let ask = TryPolicyRequest {
        principal: entity("Person", "ana"),
        action: "ViewLabelRules".into(),
        resource: entity("Hub", "hub"),
        change: Some(try_policy_request::Change {
            id: "no".into(),
            text: Some("forbid (principal, action, resource);".into()),
        }),
        ..Default::default()
    };
    let tried = admin.try_policy(req(ask)).await.unwrap().into_inner();
    assert!(tried.now.as_ref().unwrap().policies.contains(&"ana: ana-reads".to_string()), "{tried:?}");
    assert!(tried.now.unwrap().allowed && !tried.changed.unwrap().allowed);
    admin.delete_policy(req(DeletePolicyRequest { id: "ana".into() })).await.unwrap();
    let stored = admin.policies(req(PoliciesRequest {})).await.unwrap().into_inner();
    assert!(stored.stored.is_empty() && !stored.bootstrap.is_empty());
    let used = admin.activity(req(ActivityRequest {})).await.unwrap().into_inner();
    let me = used.callers.iter().find(|c| c.launcher == "client:test-client").unwrap();
    assert!(me.last_call == "Activity" && me.calls.iter().sum::<u32>() > 10, "{me:?}");
    // What is refused says to a program what it was.
    admin.offboard(req(OffboardRequest { name: "ana".into() })).await.unwrap();
    let forbid = r#"forbid (principal, action == Saarthi::Action::"ViewAudit", resource);"#;
    admin.set_policy(req(SetPolicyRequest { id: "no".into(), text: forbid.into() })).await.unwrap();
    let e = admin.refusals(req(RefusalsRequest::default())).await.unwrap_err();
    assert_eq!(e.code(), Code::PermissionDenied);
    assert!(matches!(why(&e), Some(Why::Refused(r)) if r.action == "ViewAudit"));
    admin.delete_policy(req(DeletePolicyRequest { id: "no".into() })).await.unwrap();
    let refused = admin.refusals(req(RefusalsRequest::default())).await.unwrap().into_inner().refusals;
    assert_eq!(refused[0].action, "ViewAudit");
    hub.stop();
}
