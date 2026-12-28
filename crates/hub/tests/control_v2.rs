//! `saarthi.control.v2` (ADR-0103) as the hub serves it beside v1, over gRPC, with a real node.

mod common;

use std::path::Path;
use std::time::Duration;

use common::{
    CLIENT_TOKENS, HubProc, NodeProc, TOKENS, config, fake_claude_api, post_hook, req, start_node, start_spawning_node,
    write_fake,
};
use saarthi_hub::accounts::Accounts;
use saarthi_hub::config::Config;
use saarthi_hub::tokens::Tokens;
use saarthi_proto::control::v2::accounts_client::AccountsClient;
use saarthi_proto::control::v2::admin_client::AdminClient;
use saarthi_proto::control::v2::failure::Why;
use saarthi_proto::control::v2::hub_client::HubClient;
use saarthi_proto::control::v2::labels_client::LabelsClient;
use saarthi_proto::control::v2::nodes_client::NodesClient;
use saarthi_proto::control::v2::notifications_client::NotificationsClient;
use saarthi_proto::control::v2::requests_client::RequestsClient;
use saarthi_proto::control::v2::sessions_client::SessionsClient;
use saarthi_proto::control::v2::stats_client::StatsClient;
use saarthi_proto::control::v2::update::Body as Told;
use saarthi_proto::control::v2::watch_client::WatchClient;
use saarthi_proto::control::v2::*;
use saarthi_proto::event::v2::{Event, Reason, fact::Body as Said};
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
    let set =
        |node: &str, change| req(SetNodeRequest { node: node.into(), change: Some(change), ..Default::default() });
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

    // One that is not there is said to be away, by its name. (What it was asked as it went may have been done.)
    node_.task.abort();
    while nodes.list(req(ListNodesRequest {})).await.unwrap().into_inner().nodes[0].connected {
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    let e = nodes.set(set("test-node", set_node_request::Change::KeepAwake(true))).await.unwrap_err();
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
    connected(&mut NodesClient::new(ch.clone())).await;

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

    // Three sessions in two directories: labels, their values, and none. Each is told of once the rules were asked for
    // it: one set between its row and that would file it there, and not count it.
    let mut watch = WatchClient::new(ch.clone()).watch(req(WatchRequest::default())).await.unwrap().into_inner();
    for (s, cwd) in [("s1", "/w/app"), ("s2", "/w/app/sub"), ("s3", "/w/other")] {
        let hook = serde_json::json!({"session_id": s, "hook_event_name": "SessionStart", "cwd": cwd,
            "transcript_path": dir.path().join(format!("{s}.jsonl"))});
        post_hook(node.hooks, hook.to_string()).await;
        told(&mut watch, |t| matches!(t, Told::Session(told) if told.id == s).then_some(())).await;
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
    assert_eq!(would(&mut labels).await, 2);
    assert!(labels.rules(req(RulesRequest {})).await.unwrap().into_inner().rules.is_empty());
    let r = labels.set_rule(req(SetRuleRequest { rule: Some(rule("")), dry_run: false })).await.unwrap();
    assert_eq!(r.into_inner().filed, 2);
    // One that says less than it means is refused.
    for wrong in [
        rule("github.com/x"),
        Rule { cwd: String::new(), ..rule("") },
        Rule { cwd: "w/app".into(), ..rule("") },
        Rule { cwd: "/w/..".into(), ..rule("") },
        Rule { person: "owner".into(), ..rule("") },
        Rule { labels: Default::default(), ..rule("") },
    ] {
        let e = labels.set_rule(req(SetRuleRequest { rule: Some(wrong.clone()), dry_run: true })).await.unwrap_err();
        assert_eq!(e.code(), Code::InvalidArgument, "{wrong:?}");
    }
    let nowhere = SetRuleRequest { rule: Some(Rule { node: "nope".into(), ..rule("") }), dry_run: true };
    assert_eq!(labels.set_rule(req(nowhere)).await.unwrap_err().code(), Code::NotFound);
    let mut sessions = SessionsClient::new(ch.clone());
    until(&mut sessions, "s3", |_| true).await;
    let set = [("project".to_string(), "other".to_string())].into();
    sessions.set_labels(req(SetLabelsRequest { sessions: vec!["s3".into()], set, remove: vec![] })).await.unwrap();
    let values = labels.values(req(ValuesRequest::default())).await.unwrap().into_inner().values;
    let mut values: Vec<_> = values.into_iter().map(|v| (v.value, v.sessions)).collect();
    values.sort();
    assert_eq!(values, [("app".to_string(), 2), ("other".to_string(), 1)]);
    // Each label says who set it, and of the owner's own another rule may have the same id.
    let set = |s: Session| s.labels.into_iter().map(|(k, l)| (k, l.value, l.set, l.by)).collect::<Vec<_>>();
    let project = |v: &str, set: Setter, by: &str| vec![("project".to_string(), v.to_string(), set as i32, by.into())];
    assert_eq!(set(until(&mut sessions, "s1", |_| true).await), project("app", Setter::Rule, "app"));
    assert_eq!(set(until(&mut sessions, "s3", |_| true).await), project("other", Setter::Person, "client:test-client"));
    let own = Rule {
        cwd: String::new(),
        everyone: false,
        node: "test-node".into(),
        ..rule("https://ana@GitHub.com/x/y.git")
    };
    labels.set_rule(req(SetRuleRequest { rule: Some(own), dry_run: false })).await.unwrap();
    let rules = labels.rules(req(RulesRequest {})).await.unwrap().into_inner().rules;
    let said: Vec<_> =
        rules.iter().map(|r| (r.cwd.as_str(), r.remote.as_str(), r.person.as_str(), r.everyone)).collect();
    assert_eq!(said, [("/w/app", "", "", true), ("", "github.com/x/y", "owner", false)]);
    assert!(rules[0].node.is_empty() && !rules[1].node.is_empty() && rules[1].set_by.contains("test-client"));
    // A client of 0.31 is told of what it has words for, and what it sets is for everybody.
    let v1 = channel(&addr).await;
    let mut v1 = saarthi_proto::control::v1::control_service_client::ControlServiceClient::new(v1);
    let listed = v1.list_label_rules(req(saarthi_proto::control::v1::ListLabelRulesRequest {})).await.unwrap();
    let old = listed.into_inner().rules.remove(0);
    assert_eq!((old.id.as_str(), old.cwd_prefix.as_str()), ("app", "/w/app"));
    let set_old = saarthi_proto::control::v1::SetLabelRuleRequest {
        id: old.id,
        cwd_prefix: "/w/app/sub".into(),
        labels: old.labels,
    };
    let from_home = saarthi_proto::control::v1::SetLabelRuleRequest { cwd_prefix: "~/w".into(), ..set_old.clone() };
    assert_eq!(v1.set_label_rule(req(from_home)).await.unwrap_err().code(), Code::InvalidArgument);
    let home = Rule { id: "home".into(), cwd: "~/w".into(), ..rule("") };
    labels.set_rule(req(SetRuleRequest { rule: Some(home), dry_run: false })).await.unwrap();
    let home = saarthi_proto::control::v1::DeleteLabelRuleRequest { id: "home".into() };
    assert_eq!(v1.delete_label_rule(req(home)).await.unwrap_err().code(), Code::NotFound, "which it was not told of");
    labels.delete_rule(req(DeleteRuleRequest { id: "home".into() })).await.unwrap();
    assert_eq!(v1.set_label_rule(req(set_old)).await.unwrap().into_inner().rules.len(), 1);
    assert!(until(&mut sessions, "s1", |s| s.labels.is_empty()).await.labels.is_empty(), "it goes with its rule");
    for cleared in [0, 1] {
        let r = labels.delete_rule(req(DeleteRuleRequest { id: "app".into() })).await.unwrap().into_inner();
        assert_eq!(r.cleared, cleared, "one's own first, and then everybody's");
    }
    let e = labels.delete_rule(req(DeleteRuleRequest { id: "app".into() })).await.unwrap_err();
    assert_eq!(e.code(), Code::NotFound);
    assert_eq!(set(until(&mut sessions, "s3", |_| true).await).len(), 1);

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
    let invite = InviteRequest { kind: Some(invite_request::Kind::Person("ana".into())), ..Default::default() };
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

fn as_phone<T>(body: T) -> tonic::Request<T> {
    let mut r = tonic::Request::new(body);
    r.metadata_mut().insert("authorization", "Bearer t-phone".parse().unwrap());
    r
}

/// A hub and a node that starts that claude under `work`.
struct Machine {
    dir: tempfile::TempDir,
    addr: String,
    hub: Option<HubProc>,
    node: NodeProc,
}

impl Machine {
    async fn start() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let at = dir.path().canonicalize().unwrap();
        let (work, claude) = (at.join("work"), at.join(".claude"));
        std::fs::create_dir_all(work.join("app")).unwrap();
        std::fs::create_dir_all(work.join("other")).unwrap();
        let fake = at.join("claude");
        let q = |p: &Path| p.to_string_lossy().into_owned();
        write_fake(&fake, &at.join("log"), &claude);
        let cfg = Config {
            client_tokens: Tokens::parse("test-client t-client\nphone t-phone\n").unwrap(),
            accounts: Accounts::parse("work t-work\n").unwrap(),
            ..config(&at.join("hub.db"))
        };
        let (hub, addr) = HubProc::start_as(cfg, "127.0.0.1:0", None);
        let node = start_spawning_node(&addr, "t-node", &claude, HOLD, &q(&fake), &[work], Default::default()).await;
        connected(&mut NodesClient::new(channel(&addr).await)).await;
        Self { dir, addr, hub: Some(hub), node }
    }

    fn at(&self, path: &str) -> String {
        self.dir.path().canonicalize().unwrap().join(path).to_string_lossy().into_owned()
    }

    fn log(&self) -> String {
        std::fs::read_to_string(self.at("log")).unwrap_or_default()
    }

    async fn sessions(&self) -> SessionsClient<Channel> {
        SessionsClient::new(channel(&self.addr).await)
    }

    fn asked(&self, prompt: &str) -> StartRequest {
        StartRequest {
            node: "test-node".into(),
            cwd: self.at("work/app"),
            prompt: prompt.into(),
            account: "local".into(),
            ..Default::default()
        }
    }
}

/// The session once `f` holds of it.
async fn until(c: &mut SessionsClient<Channel>, id: &str, f: impl Fn(&Session) -> bool) -> Session {
    let mut last = None;
    for _ in 0..500 {
        let got = c.get(req(GetRequest { session: id.into() })).await;
        last = got.ok().and_then(|g| g.into_inner().session);
        if let Some(s) = last.clone().filter(|s| f(s)) {
            return s;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    panic!("it never came to it: {last:?}");
}

fn ids(all: &[&String]) -> Vec<String> {
    all.iter().map(|id| id.to_string()).collect()
}

fn seq(c: &Option<Cursor>) -> u64 {
    c.as_ref().unwrap().seq
}

async fn list(c: &mut SessionsClient<Channel>, filter: Filter) -> Vec<String> {
    let r = ListRequest { filter: Some(filter), ..Default::default() };
    let found = c.list(req(r)).await.unwrap().into_inner().found;
    found.into_iter().map(|f| f.session.unwrap().id).collect()
}

fn labels(all: &[(&str, &str)]) -> std::collections::HashMap<String, String> {
    all.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect()
}

/// The node reads which repository a session began in, and a credential in the address goes nowhere (ADR-0117).
#[tokio::test(flavor = "multi_thread")]
async fn a_session_is_filed_by_its_repository_and_the_credential_in_the_address_stays_where_it_is() {
    let m = Machine::start().await;
    std::fs::create_dir(m.at("work/app/.git")).unwrap();
    std::fs::create_dir(m.at("work/app/src")).unwrap();
    let config = "[remote \"origin\"]\n\turl = https://ana:merlin@github.com/some/app.git\n";
    std::fs::write(m.at("work/app/.git/config"), config).unwrap();
    std::fs::write(m.at("work/app/.git/HEAD"), "ref: refs/heads/main\n").unwrap();
    let mut labels = LabelsClient::new(channel(&m.addr).await);
    let rule = Rule {
        id: "app".into(),
        remote: "github.com/some".into(),
        labels: [("project".to_string(), "app".to_string())].into(),
        everyone: true,
        ..Default::default()
    };
    let set = SetRuleRequest { rule: Some(rule), dry_run: false };
    assert_eq!(labels.set_rule(req(set)).await.unwrap().into_inner().filed, 0);
    let mut sessions = m.sessions().await;
    let start = |cwd: &str| StartRequest { cwd: m.at(cwd), ..m.asked("one") };
    let there = sessions.start(req(start("work/app/src"))).await.unwrap().into_inner().session;
    let s = until(&mut sessions, &there, |s| !s.labels.is_empty()).await;
    assert_eq!((s.remote.as_str(), s.labels["project"].set()), ("github.com/some/app", Setter::Rule));
    let elsewhere = sessions.start(req(start("work/other"))).await.unwrap().into_inner().session;
    let s = until(&mut sessions, &elsewhere, |s| s.state() == State::Idle).await;
    assert!(s.remote.is_empty() && s.labels.is_empty());
    for file in ["hub.db", "hub.db-wal"] {
        let held = std::fs::read(m.at(file)).unwrap_or_default();
        assert!(!held.windows(6).any(|w| w == b"merlin"), "{file}");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_session_is_started_once_steered_and_gone_on_with() {
    let m = Machine::start().await;
    let mut c = m.sessions().await;
    let start = StartRequest { request_id: "r1".into(), labels: labels(&[("job", "7")]), ..m.asked("write the tests") };
    let mut other = m.sessions().await;
    let (one, two) = tokio::join!(c.start(req(start.clone())), other.start(req(start.clone())));
    let (one, two) = (one.unwrap().into_inner(), two.unwrap().into_inner());
    assert_eq!(one, two);
    let id = one.session;
    assert_eq!(c.start(req(start)).await.unwrap().into_inner().session, id);
    assert!(id.starts_with("s_") && seq(&one.cursor) == 0 && !one.starting);

    let s = until(&mut c, &id, |s| s.state() == State::Idle && s.last_turn.is_some()).await;
    assert_eq!(m.log().matches("started ").count(), 1);
    assert_eq!((s.origin(), s.harness.as_str(), s.profile.as_str()), (Origin::Spawned, "claude-code", "host"));
    assert_eq!((s.first_prompt.as_str(), s.last_reply.as_str()), ("write the tests", "did: write the tests"));
    assert_eq!((s.model.as_str(), s.account.as_str()), ("claude-opus-5-6", "local"));
    assert_eq!((s.launched_by.as_str(), s.labels["job"].value.as_str()), ("client:test-client", "7"));
    let can = |s: &Session| s.can().collect::<Vec<_>>();
    use Act::*;
    assert_eq!(can(&s), [Read, Send, Kill, Fork, SetModel, SetMode, SetLabels, Ask]);

    // Whoever looks once a prompt is answered for sees it at work, and one that is queued says by which id.
    let send = |text: &str, when: When, request_id: &str| {
        let (session, text) = (id.clone(), text.to_string());
        req(SendRequest { session, text, when: when.into(), request_id: request_id.into(), ..Default::default() })
    };
    let sent = c.send(send("slow", When::Unspecified, "p1")).await.unwrap().into_inner();
    assert!(sent.queued.is_empty() && seq(&sent.cursor) > 0, "{sent:?}");
    assert_eq!(c.send(send("slow", When::Unspecified, "p1")).await.unwrap().into_inner(), sent);
    let s = c.get(req(GetRequest { session: id.clone() })).await.unwrap().into_inner().session.unwrap();
    assert_eq!((s.state(), can(&s)[2]), (State::Busy, Interrupt));
    let queued = c.send(send("then this", When::Queued, "")).await.unwrap().into_inner().queued;
    assert!(!queued.is_empty());
    let take = |queued: &str| req(UnqueueRequest { session: id.clone(), queued: queued.into(), send: false });
    assert!(!c.unqueue(take(&queued)).await.unwrap().into_inner().was_gone);
    assert!(c.unqueue(take(&queued)).await.unwrap().into_inner().was_gone);
    until(&mut c, &id, |s| s.last_reply == "did: slow" && s.state() == State::Idle).await;
    assert_eq!(m.log().matches(r#"slow"#).count(), 1);

    // What a program is told when it cannot.
    let e = c.start(req(StartRequest { cwd: "/etc".into(), ..m.asked("") })).await.unwrap_err();
    assert_eq!(e.code(), Code::InvalidArgument, "{e:?}");
    let e = c.set_mode(req(SetModeRequest { session: id.clone(), mode: "sideways".into() })).await.unwrap_err();
    assert_eq!(e.code(), Code::InvalidArgument, "{e:?}");
    let local = SetAccountRequest { session: id.clone(), account: "work".into() };
    let e = c.set_account(req(local)).await.unwrap_err();
    assert!(matches!(why(&e), Some(Why::Unsupported(u)) if u.what == "account"), "{e:?}");
    let e = c.delete(req(DeleteRequest { session: id.clone() })).await.unwrap_err();
    assert_eq!(why(&e), Some(Why::State(WrongState { is: State::Idle.into() })));
    let e = c.resume(req(ResumeRequest { session: id.clone(), ..Default::default() })).await.unwrap_err();
    assert_eq!(why(&e), Some(Why::State(WrongState { is: State::Idle.into() })));
    let e = c.kill(req(KillRequest { session: "s_nope".into() })).await.unwrap_err();
    assert_eq!((e.code(), why(&e)), (Code::NotFound, None));

    // A draft is its launcher's.
    let draft = SetDraftRequest { session: id.clone(), text: "and th".into() };
    assert_eq!(c.set_draft(req(draft)).await.unwrap().into_inner().by, "client:test-client");
    assert_eq!(c.get_draft(req(GetDraftRequest { session: id.clone() })).await.unwrap().into_inner().text, "and th");

    assert!(!c.kill(req(KillRequest { session: id.clone() })).await.unwrap().into_inner().was_over);
    let s = until(&mut c, &id, |s| s.state() == State::Ended).await;
    assert_eq!(can(&s), [Read, Resume, Fork, SetAccount, SetLabels, Delete]);
    assert!(c.kill(req(KillRequest { session: id.clone() })).await.unwrap().into_inner().was_over);
    let e = c.send(send("more", When::Unspecified, "")).await.unwrap_err();
    assert_eq!(why(&e), Some(Why::State(WrongState { is: State::Ended.into() })));

    let on =
        ResumeRequest { session: id.clone(), prompt: "go on".into(), request_id: "r2".into(), ..Default::default() };
    let r = c.resume(req(on.clone())).await.unwrap().into_inner();
    assert!(r.session == id && seq(&r.cursor) > seq(&sent.cursor), "{r:?}");
    until(&mut c, &id, |s| s.last_reply == "did: go on" && s.state() == State::Idle).await;
    // Said of a prompt too, by a hub that was started since: it was kept.
    let Machine { mut hub, addr, dir, node } = m;
    hub.take().unwrap().stop();
    let (hub, _) = HubProc::start(&dir.path().canonicalize().unwrap().join("hub.db"), &addr);
    connected(&mut NodesClient::new(channel(&addr).await)).await;
    let mut c = SessionsClient::new(channel(&addr).await);
    assert_eq!(c.resume(req(on)).await.unwrap().into_inner(), r);
    let got = c.get(req(GetRequest { session: id.clone() })).await.unwrap().into_inner();
    assert!(got.held.unwrap().lines >= 6 && got.transcript.ends_with(".jsonl") && got.lineage.is_none());
    c.kill(req(KillRequest { session: id.clone() })).await.unwrap();
    until(&mut c, &id, |s| s.state() == State::Ended).await;
    c.delete(req(DeleteRequest { session: id.clone() })).await.unwrap();
    assert_eq!(c.get(req(GetRequest { session: id })).await.unwrap_err().code(), Code::NotFound);
    drop(node);
    hub.stop();
}

#[tokio::test(flavor = "multi_thread")]
async fn sessions_are_listed_by_a_filter_in_pages_and_labelled_together() {
    let m = Machine::start().await;
    let mut c = m.sessions().await;
    let mut all = Vec::new();
    for (prompt, dir, job) in
        [("the first", "work/app", "1"), ("the second", "work/other", "2"), ("the third", "work/app", "1")]
    {
        let r = StartRequest { cwd: m.at(dir), labels: labels(&[("job", job)]), ..m.asked(prompt) };
        let id = c.start(req(r)).await.unwrap().into_inner().session;
        until(&mut c, &id, |s| s.last_turn.is_some()).await;
        all.insert(0, id);
    }
    let [third, second, first] = &all[..] else { unreachable!() };
    // Forked at its last turn, into the same place, under labels of its own beside its parent's.
    // What says that an agent started it does not go to whoever forks it.
    let set = SetLabelsRequest { sessions: vec![second.clone()], set: labels(&[("mcp", "agent")]), remove: vec![] };
    c.set_labels(req(set)).await.unwrap();
    let from = Some(From { session: second.clone(), ..Default::default() });
    let r = StartRequest { from, labels: labels(&[("job", "3"), ("kind", "try")]), ..Default::default() };
    let r = c.start(req(StartRequest { prompt: "differently".into(), ..r })).await.unwrap().into_inner();
    let fork = until(&mut c, &r.session, |s| s.last_reply == "did: differently").await;
    assert_eq!((fork.cwd, &fork.parent), (m.at("work/other"), second));
    assert_eq!((fork.labels["job"].value.as_str(), fork.labels["kind"].value.as_str()), ("3", "try"));
    assert!(!fork.labels.contains_key("mcp"), "{:?}", fork.labels);
    let got = c.get(req(GetRequest { session: r.session.clone() })).await.unwrap().into_inner();
    assert_eq!(got.lineage.unwrap().at.unwrap().seq, seq(&r.cursor));
    c.kill(req(KillRequest { session: first.clone() })).await.unwrap();
    until(&mut c, first, |s| s.state() == State::Ended).await;
    let fork = &r.session;

    let any = Filter::default;
    assert_eq!(list(&mut c, any()).await, ids(&[fork, third, second, first]));
    assert_eq!(list(&mut c, Filter { life: Life::Live.into(), ..any() }).await, ids(&[fork, third, second]));
    assert_eq!(list(&mut c, Filter { life: Life::Ended.into(), ..any() }).await, ids(&[first]));
    assert_eq!(list(&mut c, Filter { cwd: m.at("work/app"), ..any() }).await, ids(&[third, first]));
    assert_eq!(list(&mut c, Filter { cwd: m.at("work/ap"), ..any() }).await, ids(&[]));
    assert_eq!(list(&mut c, Filter { labels: labels(&[("job", "1")]), ..any() }).await, ids(&[third, first]));
    assert_eq!(list(&mut c, Filter { without: vec!["kind".into()], ..any() }).await, ids(&[third, second, first]));
    assert_eq!(list(&mut c, Filter { launched_by: "me".into(), node: "test-node".into(), ..any() }).await.len(), 4);
    assert_eq!(list(&mut c, Filter { session: first.clone(), ..any() }).await, ids(&[first]));
    let found =
        c.list(req(ListRequest { filter: Some(Filter { text: "second".into(), ..any() }), ..Default::default() }));
    let found = found.await.unwrap().into_inner().found;
    assert_eq!((&found[0].session.as_ref().unwrap().id, found[0].at.as_ref().unwrap().seq > 0), (second, true));
    assert!(found[0].snippet.contains("second") && found[0].spent[0].output == 20, "{found:?}");
    let (mut page, mut paged) = (String::new(), Vec::new());
    loop {
        let r = ListRequest { page, limit: 3, ..Default::default() };
        let r = c.list(req(r)).await.unwrap().into_inner();
        paged.extend(r.found.into_iter().map(|f| f.session.unwrap().id));
        page = r.next;
        if page.is_empty() {
            break;
        }
    }
    assert_eq!(paged, ids(&[fork, third, second, first]));

    // On all or on none.
    let on = |sessions: &[&String]| {
        let sessions = sessions.iter().map(|s| s.to_string()).collect();
        req(SetLabelsRequest { sessions, set: labels(&[("project", "app")]), remove: vec!["job".into()] })
    };
    assert_eq!(c.set_labels(on(&[first, &"s_nope".to_string()])).await.unwrap_err().code(), Code::NotFound);
    assert!(list(&mut c, Filter { labels: labels(&[("project", "app")]), ..any() }).await.is_empty());
    let set = c.set_labels(on(&[first, third])).await.unwrap().into_inner().sessions;
    assert_eq!((&set[1].session, set[1].labels.len()), (third, 1));
    assert_eq!(list(&mut c, Filter { without: vec!["project".into()], ..any() }).await, ids(&[fork, second]));

    // A call that waits for a person, as an item shows it.
    let own = c.get(req(GetRequest { session: third.clone() })).await.unwrap().into_inner().session.unwrap();
    let ask = |own: &str| {
        serde_json::json!({"session_id": own, "hook_event_name": "PermissionRequest", "tool_name": "Bash",
            "cwd": "/w", "tool_input": {"command": "make all", "description": "Build"}})
        .to_string()
    };
    let hooks = m.node.hooks;
    let held = tokio::spawn(post_hook(hooks, ask(&own.harness_session)));
    let mut requests = RequestsClient::new(channel(&m.addr).await);
    let of = |s: &String| req(ListRequestsRequest { filter: Some(Filter { session: s.clone(), ..any() }) });
    let open = loop {
        if let Some(r) = requests.list(of(third)).await.unwrap().into_inner().requests.pop() {
            break r;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    };
    let tool = open.tool.clone().unwrap();
    assert_eq!((tool.name.as_str(), tool.input.as_str(), open.can_resolve), ("Bash", "make all", true));
    assert_eq!(open.tool_name, "Bash");
    assert!(requests.list(of(first)).await.unwrap().into_inner().requests.is_empty());
    let s = c.get(req(GetRequest { session: third.clone() })).await.unwrap().into_inner().session.unwrap();
    assert_eq!(s.state(), State::Waiting);
    let decide = || {
        let which = Some(resolve_request::Which::Request(open.id.clone()));
        req(ResolveRequest { which, decision: Some(resolve_request::Decision::Allow(Allow {})) })
    };
    requests.resolve(decide()).await.unwrap();
    assert!(held.await.unwrap().contains("allow"));
    let e = requests.resolve(decide()).await.unwrap_err();
    assert!(matches!(why(&e), Some(Why::Closed(c)) if c.by == "client:test-client" && c.decision == "allow"), "{e:?}");

    // One of an MCP server says whose it is.
    let mcp = ask(&own.harness_session).replace("\"Bash\"", "\"mcp__mail__send\"");
    let held = tokio::spawn(post_hook(hooks, mcp));
    let open = loop {
        if let Some(r) = requests.list(of(third)).await.unwrap().into_inner().requests.pop() {
            break r;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    };
    assert_eq!((open.tool.unwrap().name.as_str(), open.tool_name.as_str()), ("send", "mcp__mail__send"));
    held.abort();
    m.hub.unwrap().stop();
}

/// Every event a call gives, until it ends.
async fn events(c: &mut SessionsClient<Channel>, r: EventsRequest) -> Vec<Event> {
    let mut stream = c.events(req(r)).await.unwrap().into_inner();
    let mut all = Vec::new();
    while let Some(e) = tokio::time::timeout(Duration::from_secs(20), stream.message()).await.expect("in time").unwrap()
    {
        all.push(e);
    }
    all
}

fn texts(events: &[Event]) -> Vec<String> {
    let facts = events.iter().flat_map(|e| &e.facts);
    facts.filter_map(|f| if let Some(Said::Item(i)) = &f.body { Some(i.text.clone()) } else { None }).collect()
}

#[tokio::test(flavor = "multi_thread")]
async fn a_prompts_own_turn_is_waited_for_and_events_go_on_from_where_a_client_is() {
    let m = Machine::start().await;
    let mut c = m.sessions().await;
    let one = c.start(req(m.asked("one"))).await.unwrap().into_inner();
    let id = one.session.clone();
    let wait = |after: &Option<Cursor>, timeout_s| {
        req(WaitRequest { session: id.clone(), after: after.clone(), timeout_s: Some(timeout_s), or_request: true })
    };
    let reply = |w: &WaitResponse| match w.what.clone().expect("no end came") {
        wait_response::What::Turn(t) => t.ended.unwrap().reply,
        wait_response::What::Request(r) => r.id,
    };
    let first = c.wait(wait(&one.cursor, 20)).await.unwrap().into_inner();
    assert_eq!(reply(&first), "did: one");
    // Without a cursor the latest prompt's, at once; after its end the time runs out, and can be waited on from.
    assert_eq!(reply(&c.wait(wait(&None, 20)).await.unwrap().into_inner()), "did: one");
    let none = c.wait(wait(&first.cursor, 0)).await.unwrap().into_inner();
    assert!(none.what.is_none() && none.cursor == first.cursor);

    // Right after a prompt it is that prompt's own turn, though nothing of it is recorded yet.
    for text in ["slow two", "three"] {
        let sent = SendRequest { session: id.clone(), text: text.into(), ..Default::default() };
        let sent = c.send(req(sent)).await.unwrap().into_inner();
        let end = c.wait(wait(&sent.cursor, 20)).await.unwrap().into_inner();
        assert_eq!(reply(&end), format!("did: {text}"));
    }

    // Events: all, from a place, before one, the last lines, and from what a node gave.
    let of = || EventsRequest { session: id.clone(), ..Default::default() };
    let all = events(&mut c, of()).await;
    assert_eq!(texts(&all), ["one", "did: one", "slow two", "did: slow two", "three", "did: three"]);
    assert!(matches!(all[0].facts[0].body, Some(Said::Before(_))) && all[0].seq == 0);
    let place = |text: &str| {
        let at = all.iter().find(|e| texts(std::slice::from_ref(e)) == [text]).unwrap();
        (Cursor { seq: at.seq, ..Default::default() }, at.from_record.clone())
    };
    let (two, record) = place("did: slow two");
    let on = events(&mut c, EventsRequest { after: Some(two.clone()), ..of() }).await;
    assert_eq!((on[0].seq, texts(&on)), (two.seq, vec!["three".to_string(), "did: three".into()]));
    let node = Cursor { record: record.clone(), ..Default::default() };
    let on = events(&mut c, EventsRequest { after: Some(node), ..of() }).await;
    assert_eq!((on[0].from_record.as_str(), texts(&on).len()), (record.as_str(), 2));
    let elsewhere = Cursor { record: "nobody has this".into(), ..Default::default() };
    let on = events(&mut c, EventsRequest { after: Some(elsewhere), ..of() }).await;
    assert!(on[0].from_record.is_empty() && on[0].seq == 0 && texts(&on).len() == 6);
    let page = events(&mut c, EventsRequest { before: Some(two), tail: 2, ..of() }).await;
    assert_eq!(texts(&page), ["did: one", "slow two"]);
    assert_eq!(texts(&events(&mut c, EventsRequest { tail: 1, ..of() }).await), ["did: three"]);
    // One that stays hears what comes.
    let at = Some(Cursor { seq: all.last().unwrap().seq, ..Default::default() });
    let mut stream = c.events(req(EventsRequest { after: at, follow: true, ..of() })).await.unwrap().into_inner();
    c.send(req(SendRequest { session: id.clone(), text: "four".into(), ..Default::default() })).await.unwrap();
    let mut came = Vec::new();
    while !texts(&came).contains(&"did: four".to_string()) {
        came.push(stream.message().await.unwrap().unwrap());
    }

    // A request ends a wait that asked for it.
    let own = c.get(req(GetRequest { session: id.clone() })).await.unwrap().into_inner().session.unwrap();
    let last = c.wait(wait(&None, 20)).await.unwrap().into_inner();
    let ask = serde_json::json!({"session_id": own.harness_session, "hook_event_name": "PermissionRequest",
        "tool_name": "Bash", "cwd": "/w", "tool_input": {"command": "make"}});
    let held = tokio::spawn(post_hook(m.node.hooks, ask.to_string()));
    let asked = c.wait(wait(&last.cursor, 20)).await.unwrap().into_inner();
    let Some(wait_response::What::Request(r)) = asked.what else { panic!("{asked:?}") };
    assert_eq!((r.session.as_str(), asked.cursor), (id.as_str(), last.cursor.clone()));
    // Killed, its last turn and it are over: that ends a wait too.
    c.kill(req(KillRequest { session: id.clone() })).await.unwrap();
    held.abort();
    let not = WaitRequest { session: id.clone(), after: last.cursor, timeout_s: Some(20), or_request: false };
    let end = c.wait(req(not)).await.unwrap().into_inner();
    let Some(wait_response::What::Turn(t)) = end.what else { panic!("{end:?}") };
    assert_eq!(t.ended.unwrap().reason(), Reason::Ended);
    m.hub.unwrap().stop();
}

/// More streams begin at once than the hub has connections to its record, as when it is started again under clients that
/// follow many sessions: each begins, and none waits for a connection that another holds while it waits too.
#[tokio::test(flavor = "multi_thread")]
async fn many_streams_that_begin_at_once_hold_each_other_up_for_nothing() {
    let m = Machine::start().await;
    let mut c = m.sessions().await;
    let id = c.start(req(m.asked("begin"))).await.unwrap().into_inner().session;
    until(&mut c, &id, |s| s.last_turn.is_some()).await;
    for _ in 0..5 {
        let mut all = tokio::task::JoinSet::new();
        for _ in 0..60 {
            let (mut c, ask) = (c.clone(), EventsRequest { session: id.clone(), ..Default::default() });
            all.spawn(async move { events(&mut c, ask).await.len() });
        }
        let all =
            tokio::time::timeout(Duration::from_secs(20), all.join_all()).await.expect("they wait for each other");
        assert!(all.iter().all(|n| *n == all[0]));
    }
    m.hub.unwrap().stop();
}

/// What a watch says next that `f` takes something from.
async fn told<T>(w: &mut tonic::Streaming<Update>, f: impl Fn(Told) -> Option<T>) -> T {
    let next = async {
        loop {
            if let Some(t) = f(w.message().await.unwrap().expect("it ended").body.unwrap()) {
                return t;
            }
        }
    };
    tokio::time::timeout(Duration::from_secs(20), next).await.expect("never told")
}

#[tokio::test(flavor = "multi_thread")]
async fn a_watch_is_all_there_is_and_then_what_changes() {
    let m = Machine::start().await;
    let mut c = m.sessions().await;
    let start = async |c: &mut SessionsClient<Channel>, prompt: &str, job: &str| {
        let r = StartRequest { labels: labels(&[("job", job)]), ..m.asked(prompt) };
        c.start(req(r)).await.unwrap().into_inner().session
    };
    let (one, two) = (start(&mut c, "one", "1").await, start(&mut c, "two", "2").await);
    for id in [&one, &two] {
        until(&mut c, id, |s| s.last_turn.is_some() && s.state() == State::Idle).await;
    }
    c.kill(req(KillRequest { session: two.clone() })).await.unwrap();
    until(&mut c, &two, |s| s.state() == State::Ended).await;

    let mut watches = WatchClient::new(channel(&m.addr).await);
    let mut watch = async |filter: Filter| {
        watches.watch(req(WatchRequest { filter: Some(filter), ..Default::default() })).await.unwrap().into_inner()
    };
    // The whole of now: the machine, the sessions, `ready`.
    let whole = async |w: &mut tonic::Streaming<Update>| {
        let (mut nodes, mut sessions) = (0, Vec::new());
        loop {
            match w.message().await.unwrap().unwrap().body.unwrap() {
                Told::Node(n) => nodes += usize::from(n.connected),
                Told::Session(s) => sessions.push(s.id),
                Told::Ready(_) => return (nodes, sessions),
                other => panic!("{other:?}"),
            }
        }
    };
    let mut all = watch(Filter::default()).await;
    assert_eq!(whole(&mut all).await, (1, vec![one.clone()]));
    let both = Filter { life: Life::Both.into(), labels: labels(&[("job", "2")]), ..Default::default() };
    let mut of_two = watch(both).await;
    assert_eq!(whole(&mut of_two).await, (1, vec![two.clone()]));

    // By the time a prompt is answered for, the session was said to be at work.
    let sent = SendRequest { session: one.clone(), text: "slow".into(), ..Default::default() };
    c.send(req(sent)).await.unwrap();
    let session = |id: &str| {
        let id = id.to_string();
        move |t: Told| if let Told::Session(s) = t { (s.id == id).then_some(s) } else { None }
    };
    assert_eq!(told(&mut all, session(&one)).await.state(), State::Busy);
    let s = told(&mut all, |t| session(&one)(t).filter(|s| s.state() == State::Idle)).await;
    assert!(s.can().any(|a| a == Act::Send));
    // An ended one's new labels are told of, and to who watched by the old ones it has left.
    let set = SetLabelsRequest { sessions: vec![two.clone()], set: labels(&[("job", "3")]), remove: vec![] };
    c.set_labels(req(set)).await.unwrap();
    let s = told(&mut all, session(&two)).await;
    assert_eq!((s.state(), s.labels["job"].value.as_str()), (State::Ended, "3"));
    let left = |t: Told| if let Told::Left(id) = t { Some(id) } else { None };
    assert_eq!(told(&mut of_two, left).await, two);

    // A request, with the session waiting; then how it was closed.
    let own = c.get(req(GetRequest { session: one.clone() })).await.unwrap().into_inner().session.unwrap();
    let ask = serde_json::json!({"session_id": own.harness_session, "hook_event_name": "PermissionRequest",
        "tool_name": "Bash", "cwd": "/w", "tool_input": {"command": "make"}});
    let held = tokio::spawn(post_hook(m.node.hooks, ask.to_string()));
    told(&mut all, |t| session(&one)(t).filter(|s| s.state() == State::Waiting)).await;
    let asked = told(&mut all, |t| if let Told::Request(r) = t { Some(r) } else { None }).await;
    assert_eq!(asked.tool.unwrap().input, "make");
    let resolve = ResolveRequest {
        which: Some(resolve_request::Which::Request(asked.id.clone())),
        decision: Some(resolve_request::Decision::Deny(Deny { message: "no".into() })),
    };
    let mut requests = RequestsClient::new(channel(&m.addr).await);
    requests.resolve(req(resolve)).await.unwrap();
    // Whoever decided it finds it open no more, though its node may not have said so yet.
    assert!(requests.list(req(ListRequestsRequest::default())).await.unwrap().into_inner().requests.is_empty());
    assert_ne!(until(&mut c, &one, |_| true).await.state(), State::Waiting);
    held.await.unwrap();
    let closed = told(&mut all, |t| if let Told::Closed(c) = t { Some(c) } else { None }).await;
    assert_eq!((closed.id, closed.by.as_str(), closed.decision.as_str()), (asked.id, "client:test-client", "deny"));

    let draft = SetDraftRequest { session: one.clone(), text: "and th".into() };
    c.set_draft(req(draft)).await.unwrap();
    let draft = told(&mut all, |t| if let Told::Draft(d) = t { Some(d) } else { None }).await;
    assert_eq!((draft.session.as_str(), draft.text.as_str()), (one.as_str(), "and th"));

    // With the policies others, what the caller may do is said again, and what it may not see has left.
    let mut admin = AdminClient::new(channel(&m.addr).await);
    let mut forbid = async |id: &str, action: &str| {
        let text = format!(r#"forbid (principal, action == Saarthi::Action::"{action}", resource);"#);
        admin.set_policy(req(SetPolicyRequest { id: id.into(), text })).await.unwrap();
    };
    forbid("no-kill", "Kill").await;
    let s = told(&mut all, |t| session(&one)(t).filter(|s| s.state() == State::Idle)).await;
    assert!(!s.can().any(|a| a == Act::Kill) && s.can().any(|a| a == Act::Send));
    c.delete(req(DeleteRequest { session: two.clone() })).await.unwrap();
    assert_eq!(told(&mut all, left).await, two);
    forbid("no-sight", "ViewSession").await;
    assert_eq!(told(&mut all, left).await, one);
    m.hub.unwrap().stop();
}

/// What is open on a session comes with it, however late that comes into the filter, and a machine that its client may
/// not see any more is said to have left.
#[tokio::test(flavor = "multi_thread")]
async fn a_watch_says_what_a_session_brings_and_which_machine_left() {
    let m = Machine::start().await;
    let mut c = m.sessions().await;
    let id = c.start(req(m.asked("one"))).await.unwrap().into_inner().session;
    until(&mut c, &id, |s| s.last_turn.is_some() && s.state() == State::Idle).await;
    let mut watches = WatchClient::new(channel(&m.addr).await);
    let filter = Some(Filter { labels: labels(&[("job", "1")]), ..Default::default() });
    let mut of_job = watches.watch(req(WatchRequest { filter, ..Default::default() })).await.unwrap().into_inner();
    told(&mut of_job, |t| matches!(t, Told::Ready(_)).then_some(())).await;
    let question = saarthi_proto::event::v2::Question { text: "Go on?".into(), ..Default::default() };
    let ask = AskRequest { session: id.clone(), questions: vec![question], timeout_s: Some(0), ..Default::default() };
    let asked = c.ask(req(ask)).await.unwrap().into_inner().request;
    let form = SetDraftRequest { text: "begin with".into(), ..Default::default() };
    for draft in [SetDraftRequest { session: id.clone(), text: "and th".into() }, form] {
        c.set_draft(req(draft)).await.unwrap();
    }
    let set = SetLabelsRequest { sessions: vec![id.clone()], set: labels(&[("job", "1")]), remove: vec![] };
    c.set_labels(req(set)).await.unwrap();
    // In whatever order: a watcher that is behind finds the session in its filter with the first word of it.
    let mut brought = std::collections::BTreeSet::new();
    let expected = [asked.clone(), format!("{id}: and th"), ": begin with".into()].into();
    while brought != expected {
        brought.insert(
            told(&mut of_job, |t| match t {
                Told::Request(r) => Some(r.id),
                Told::Draft(d) => Some(format!("{}: {}", d.session, d.text)),
                _ => None,
            })
            .await,
        );
        assert!(brought.is_subset(&expected), "{brought:?}");
    }

    // To whoever begins, all of it is said before `ready`.
    let mut anew = watches.watch(req(WatchRequest::default())).await.unwrap().into_inner();
    let (mut requests, mut drafts) = (Vec::new(), Vec::new());
    let mark = loop {
        match anew.message().await.unwrap().unwrap().body.unwrap() {
            Told::Request(r) => requests.push(r.id),
            Told::Draft(d) => drafts.push(d.text),
            Told::Ready(ready) => break ready.mark,
            _ => {}
        }
    };
    drafts.sort();
    assert_eq!((requests, drafts), (vec![asked], vec!["and th".to_string(), "begin with".into()]));

    // Whoever knew of sessions is told of each what became of it, and else hears of those that live.
    c.kill(req(KillRequest { session: id.clone() })).await.unwrap();
    until(&mut c, &id, |s| s.state() == State::Ended).await;
    for (known, becomes) in [(vec![], None), (vec![id.clone(), "s_deleted".into()], Some(State::Ended))] {
        let watch = WatchRequest { known: known.clone(), ..Default::default() };
        let mut again = watches.watch(req(watch)).await.unwrap().into_inner();
        let (mut is, mut left) = (None, Vec::new());
        loop {
            match again.message().await.unwrap().unwrap().body.unwrap() {
                Told::Session(s) => is = Some(s.state()),
                Told::Left(id) => left.push(id),
                Told::Ready(_) => break,
                _ => {}
            }
        }
        assert_eq!((is, left), (becomes, known.into_iter().skip(1).collect::<Vec<_>>()));
    }
    // One that began and ended meanwhile, which nobody knows.
    let new = c.start(req(m.asked("two"))).await.unwrap().into_inner().session;
    c.kill(req(KillRequest { session: new.clone() })).await.unwrap();
    until(&mut c, &new, |s| s.state() == State::Ended).await;
    let since = WatchRequest { since: mark, ..Default::default() };
    let mut again = watches.watch(req(since)).await.unwrap().into_inner();
    let ended = told(&mut again, |t| match t {
        Told::Session(s) => Some((s.id.clone(), s.state())),
        Told::Ready(_) => panic!("it was not named"),
        _ => None,
    });
    assert_eq!(ended.await, (new, State::Ended));

    let node = connected(&mut NodesClient::new(channel(&m.addr).await)).await.id;
    let text = r#"forbid (principal, action == Saarthi::Action::"ViewNode", resource);"#;
    let mut admin = AdminClient::new(channel(&m.addr).await);
    admin.set_policy(req(SetPolicyRequest { id: "no-node".into(), text: text.into() })).await.unwrap();
    assert_eq!(told(&mut anew, |t| if let Told::NodeLeft(id) = t { Some(id) } else { None }).await, node);
    m.hub.unwrap().stop();
}

#[tokio::test(flavor = "multi_thread")]
async fn what_a_session_is_held_to_holds_through_a_resume_and_what_it_is_lent_is_kept_nowhere() {
    let m = Machine::start().await;
    let mut c = m.sessions().await;
    let teacher = Bounds {
        system_prompt: "Teach, and do no work.".into(),
        allowed_tools: vec!["Read".into(), "Bash(git log:*)".into()],
        disallowed_tools: vec!["Write".into()],
    };
    let server = McpServer {
        way: Some(mcp_server::Way::Http(mcp_server::Http {
            url: "http://127.0.0.1:1/mcp".into(),
            headers: labels(&[("Authorization", "Bearer s3cret")]),
        })),
    };
    let extras = Extras { env: labels(&[("LENT", "s3cret-too")]), mcp_servers: [("notes".to_string(), server)].into() };
    let start = StartRequest {
        mode: "dontAsk".into(),
        bounds: Some(teacher.clone()),
        extras: Some(extras.clone()),
        ..m.asked("begin")
    };
    let id = c.start(req(start.clone())).await.unwrap().into_inner().session;
    let s = until(&mut c, &id, |s| s.last_turn.is_some()).await;
    assert_eq!((s.bounds.as_ref(), s.mode.as_str()), (Some(&teacher), "dontAsk"));
    let started = |m: &Machine| m.log().lines().rfind(|l| l.starts_with("started")).unwrap().to_string();
    let held =
        "--allowedTools Read Bash(git log:*) --disallowedTools Write --append-system-prompt Teach, and do no work. ";
    assert!(started(&m).ends_with(held) && started(&m).contains("--permission-mode dontAsk"), "{}", started(&m));
    let lent = m.log().lines().find(|l| l.starts_with("lent")).unwrap().to_string();
    assert!(lent.starts_with("lent s3cret-too ") && lent.contains(r#""Authorization":"Bearer s3cret""#), "{lent}");
    // In no argument, which everybody on the machine reads, and in no file once the session is over.
    assert!(!started(&m).contains("s3cret"));
    let file = started(&m).split_whitespace().skip_while(|a| *a != "--mcp-config").nth(1).unwrap().to_string();
    assert!(Path::new(&file).exists());
    c.kill(req(KillRequest { session: id.clone() })).await.unwrap();
    until(&mut c, &id, |s| s.state() == State::Ended).await;
    assert!(!Path::new(&file).exists());

    // Gone on with by whoever, it is held as it was, and it is said what it has no more.
    let on = ResumeRequest { session: id.clone(), prompt: "go on".into(), ..Default::default() };
    let note = c.resume(req(on)).await.unwrap().into_inner().note;
    assert!(note.contains("without the server notes, the variable LENT"), "{note}");
    let s = until(&mut c, &id, |s| s.last_reply == "did: go on").await;
    assert_eq!((s.bounds, s.mode.as_str()), (Some(teacher.clone()), "dontAsk"));
    assert!(started(&m).ends_with(held) && started(&m).contains("--permission-mode dontAsk"), "{}", started(&m));

    // A fork has its parent's, unless it is given others.
    let from = Some(From { session: id.clone(), ..Default::default() });
    let fork = StartRequest { from: from.clone(), prompt: "as it was".into(), ..Default::default() };
    let as_it_was = c.start(req(fork)).await.unwrap().into_inner().session;
    assert_eq!(until(&mut c, &as_it_was, |s| s.last_turn.is_some()).await.bounds, Some(teacher.clone()));
    assert!(started(&m).ends_with(held), "{}", started(&m));
    let others = Bounds { system_prompt: "Do the work.".into(), ..Default::default() };
    let fork = StartRequest { from, mode: "plan".into(), bounds: Some(others.clone()), ..Default::default() };
    let other = c.start(req(fork)).await.unwrap().into_inner().session;
    let s = until(&mut c, &other, |s| s.state() == State::Idle).await;
    assert_eq!(s.bounds, Some(others));
    // With no prompt it is idle before its process has said a word.
    while !started(&m).contains(&s.harness_session) {
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    let now = started(&m);
    assert!(now.contains("--permission-mode plan") && now.ends_with("--append-system-prompt Do the work. "), "{now}");
    assert!(!now.contains("Tools"), "{now}");

    // Nor is it let out of its mode, without which its bounds hold nothing, by who may not give it tools: neither
    // itself nor as a fork, by v1 neither.
    let mut admin = AdminClient::new(channel(&m.addr).await);
    let mut may_allow = async |may: bool| {
        let effect = if may { "permit" } else { "forbid" };
        let text = format!(r#"{effect} (principal, action == Saarthi::Action::"AllowTools", resource);"#);
        admin.set_policy(req(SetPolicyRequest { id: "no-tools".into(), text })).await.unwrap();
    };
    may_allow(false).await;
    let kept =
        |e: tonic::Status| assert!(matches!(why(&e), Some(Why::Refused(r)) if r.action == "AllowTools"), "{e:?}");
    let to = |mode: &str| req(SetModeRequest { session: id.clone(), mode: mode.into() });
    kept(c.set_mode(to("acceptEdits")).await.unwrap_err());
    let mut v1 = saarthi_proto::control::v1::control_service_client::ControlServiceClient::new(channel(&m.addr).await);
    let (session_id, mode) = (id.clone(), "acceptEdits".to_string());
    let node_id = until(&mut c, &id, |s| s.state() == State::Idle).await.node;
    let set = saarthi_proto::control::v1::SetPermissionModeRequest { node_id, session_id, mode };
    kept(v1.set_permission_mode(req(set)).await.unwrap_err());
    let from = Some(From { session: id.clone(), ..Default::default() });
    let fork = |mode: &str| StartRequest { from: from.clone(), mode: mode.into(), ..Default::default() };
    kept(c.start(req(fork("plan"))).await.unwrap_err());
    c.start(req(fork("dontAsk"))).await.unwrap();
    let can = async |c: &mut SessionsClient<Channel>| {
        let get = c.get(req(GetRequest { session: id.clone() })).await.unwrap().into_inner();
        get.session.unwrap().can.contains(&Act::SetMode.into())
    };
    assert!(!can(&mut c).await);
    may_allow(true).await;
    assert!(can(&mut c).await);
    c.start(req(fork("plan"))).await.unwrap();

    // What may not be: its own account's variable, a flag for a tool, and what the policies keep.
    let lend = |name: &str| Extras { env: labels(&[(name, "x")]), ..Default::default() };
    for its_own in ["CLAUDE_CODE_OAUTH_TOKEN", "HOME", "USER", "XDG_RUNTIME_DIR"] {
        let e = c.start(req(StartRequest { extras: Some(lend(its_own)), ..m.asked("") })).await;
        assert_eq!(e.unwrap_err().code(), Code::InvalidArgument, "{its_own}");
    }
    let flag = Bounds { allowed_tools: vec!["--dangerously-skip-permissions".into()], ..Default::default() };
    let e = c.start(req(StartRequest { bounds: Some(flag), ..m.asked("") })).await;
    assert_eq!(e.unwrap_err().code(), Code::InvalidArgument);
    let text = r#"forbid (principal, action == Saarthi::Action::"LendServers", resource);"#.to_string();
    admin.set_policy(req(SetPolicyRequest { id: "no-servers".into(), text })).await.unwrap();
    let e = c.start(req(start)).await.unwrap_err();
    assert!(matches!(why(&e), Some(Why::Refused(r)) if r.action == "LendServers"), "{e:?}");
    // A mode that it is kept in is asked about as a start in it is, by whoever forks it or goes on with it and names none.
    let text =
        r#"forbid (principal, action == Saarthi::Action::"Spawn", resource) when { context.mode == "dontAsk" };"#;
    admin.set_policy(req(SetPolicyRequest { id: "asks".into(), text: text.into() })).await.unwrap();
    let not_so = |e: tonic::Status| assert!(matches!(why(&e), Some(Why::Refused(r)) if r.action == "Spawn"), "{e:?}");
    not_so(c.start(req(fork(""))).await.unwrap_err());
    c.kill(req(KillRequest { session: id.clone() })).await.unwrap();
    until(&mut c, &id, |s| s.state() == State::Ended).await;
    let on = ResumeRequest { session: id.clone(), prompt: "go on".into(), ..Default::default() };
    not_so(c.resume(req(on)).await.unwrap_err());
    c.start(req(fork("plan"))).await.unwrap();
    // Nowhere in the hub's record, but for its names.
    m.hub.unwrap().stop();
    let at = m.dir.path().canonicalize().unwrap();
    for file in
        std::fs::read_dir(&at).unwrap().flatten().filter(|f| f.file_name().to_string_lossy().starts_with("hub.db"))
    {
        // What stands beside a database goes with the last who has it open.
        let bytes = std::fs::read(file.path()).unwrap_or_default();
        assert!(!bytes.windows(6).any(|w| w == b"s3cret"), "{:?}", file.path());
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn an_app_asks_people_on_a_session_of_its_own() {
    let m = Machine::start().await;
    let mut c = m.sessions().await;
    let mut requests = RequestsClient::new(channel(&m.addr).await);
    let id = c.start(req(m.asked("begin"))).await.unwrap().into_inner().session;
    let s = until(&mut c, &id, |s| s.last_turn.is_some() && s.state() == State::Idle).await;
    assert!(s.can().any(|a| a == Act::Ask));
    let option = |label: &str| saarthi_proto::event::v2::Option { label: label.into(), description: String::new() };
    let question = saarthi_proto::event::v2::Question {
        text: "Which lesson next?".into(),
        header: "Lesson".into(),
        multi: false,
        options: vec![option("Loops"), option("Traits")],
    };
    let ask = |request_id: &str, timeout_s, open_s| {
        let questions = vec![question.clone()];
        req(AskRequest {
            request_id: request_id.into(),
            session: id.clone(),
            questions,
            timeout_s: Some(timeout_s),
            open_s,
        })
    };
    // It is a request like any other, with who asked, and the agent hears nothing.
    let put = c.ask(ask("lesson", 0, 0)).await.unwrap().into_inner();
    assert!(put.answers.is_none());
    let open = requests.list(req(ListRequestsRequest::default())).await.unwrap().into_inner().requests;
    assert_eq!((open.len(), &open[0].id, open[0].asked_by.as_str()), (1, &put.request, "client:test-client"));
    assert_eq!(open[0].tool.as_ref().unwrap().questions, std::slice::from_ref(&question));
    assert_eq!(until(&mut c, &id, |_| true).await.state(), State::Waiting);
    // It waits for its person and does no work, so there is nothing to interrupt.
    assert!(!until(&mut c, &id, |_| true).await.can().any(|a| a == Act::Interrupt));
    assert!(!m.log().contains("Which lesson"));
    // The same call again waits on for the same question.
    let decide = |request: &str, decision| {
        req(ResolveRequest { which: Some(resolve_request::Which::Request(request.into())), decision: Some(decision) })
    };
    let answers = |pick: &str| {
        let picks = Picks { values: vec![pick.into()] };
        resolve_request::Decision::Answers(Answers { answers: [("Which lesson next?".to_string(), picks)].into() })
    };
    let mut again = m.sessions().await;
    let waits = tokio::spawn({
        let r = ask("lesson", 20, 0);
        async move { again.ask(r).await }
    });
    let none = resolve_request::Decision::Answers(Answers::default());
    assert_eq!(requests.resolve(decide(&put.request, none)).await.unwrap_err().code(), Code::InvalidArgument);
    requests.resolve(decide(&put.request, answers("Traits"))).await.unwrap();
    let got = waits.await.unwrap().unwrap().into_inner();
    assert_eq!(
        (&got.request, &got.answers.as_ref().unwrap().answers["Which lesson next?"].values[..]),
        (&put.request, &["Traits".to_string()][..])
    );
    // Answered, it is told as often as it is asked, and nobody answers it twice.
    assert_eq!(c.ask(ask("lesson", 20, 0)).await.unwrap().into_inner(), got);
    let e = requests.resolve(decide(&put.request, answers("Loops"))).await.unwrap_err();
    assert!(matches!(why(&e), Some(Why::Closed(c)) if c.by == "client:test-client"), "{e:?}");
    assert_eq!(until(&mut c, &id, |_| true).await.state(), State::Idle);

    // Withdrawn, over with its time and over with its session it is a failure that says which.
    let closed = |e: tonic::Status| match why(&e) {
        Some(Why::Closed(c)) => (c.reason(), c.decision),
        _ => panic!("{e:?}"),
    };
    use saarthi_proto::event::v2::CloseReason;
    let one = c.ask(ask("two", 0, 0)).await.unwrap().into_inner().request;
    let withdraw = resolve_request::Decision::Withdraw(Withdraw {});
    requests.resolve(decide(&one, withdraw)).await.unwrap();
    assert_eq!(closed(c.ask(ask("two", 0, 0)).await.unwrap_err()), (CloseReason::Resolved, "withdrawn".to_string()));
    assert_eq!(closed(c.ask(ask("three", 30, 1)).await.unwrap_err()).0, CloseReason::Timeout);
    c.ask(ask("four", 0, 0)).await.unwrap();
    c.kill(req(KillRequest { session: id.clone() })).await.unwrap();
    assert_eq!(closed(c.ask(ask("four", 30, 0)).await.unwrap_err()).0, CloseReason::SessionEnded);
    let e = c.ask(ask("five", 0, 0)).await.unwrap_err();
    assert_eq!(why(&e), Some(Why::State(WrongState { is: State::Ended.into() })));
    // On a session begun at a machine nobody but its person asks.
    let hook = serde_json::json!({"session_id": "s1", "hook_event_name": "SessionStart", "cwd": "/w",
        "transcript_path": m.at("s1.jsonl")});
    post_hook(m.node.hooks, hook.to_string()).await;
    until(&mut c, "s1", |_| true).await;
    let theirs = AskRequest { session: "s1".into(), questions: vec![question], ..Default::default() };
    assert!(matches!(why(&c.ask(req(theirs)).await.unwrap_err()), Some(Why::Refused(r)) if r.action == "Ask"));
    m.hub.unwrap().stop();
}

/// Its person is told which app asks, and not of more questions than somebody can answer.
#[tokio::test(flavor = "multi_thread")]
async fn an_apps_question_is_pushed_in_its_name_and_only_so_many_are_open() {
    let m = Machine::start().await;
    let mut c = m.sessions().await;
    let id = c.start(req(m.asked("begin"))).await.unwrap().into_inner().session;
    until(&mut c, &id, |s| s.last_turn.is_some()).await;
    let mut pushes = NotificationsClient::new(channel(&m.addr).await);
    let mut pushes = pushes.subscribe(req(SubscribeRequest {})).await.unwrap().into_inner();
    let ask = |n: u32| {
        let options = vec![saarthi_proto::event::v2::Option { label: "Yes".into(), description: String::new() }];
        let question = saarthi_proto::event::v2::Question { text: "Go on?".into(), options, ..Default::default() };
        let questions = vec![question];
        AskRequest { request_id: n.to_string(), session: id.clone(), questions, timeout_s: Some(0), open_s: 0 }
    };
    let mut asked = tokio::task::JoinSet::new();
    for n in 0..11 {
        let (mut c, ask) = (c.clone(), ask(n));
        asked.spawn(async move { c.ask(req(ask)).await });
    }
    let all: Vec<_> = asked.join_all().await;
    let refused: Vec<_> = all.iter().filter_map(|a| a.as_ref().err()).collect();
    assert_eq!(refused.iter().map(|e| e.code()).collect::<Vec<_>>(), [Code::ResourceExhausted], "{refused:?}");
    let told = async {
        loop {
            let push = pushes.message().await.unwrap().unwrap().push_json;
            if push.contains("Go on?") {
                break push;
            }
        }
    };
    let push = tokio::time::timeout(Duration::from_secs(5), told).await.unwrap();
    assert!(push.contains("test-node: test-client asks"), "{push}");
    // One that is taken back makes room.
    let one = all.iter().find_map(|a| a.as_ref().ok()).unwrap().get_ref().request.clone();
    let (which, decision) = (resolve_request::Which::Request(one), resolve_request::Decision::Withdraw(Withdraw {}));
    let withdraw = ResolveRequest { which: Some(which), decision: Some(decision) };
    RequestsClient::new(channel(&m.addr).await).resolve(req(withdraw)).await.unwrap();
    c.ask(req(ask(20))).await.unwrap();
    m.hub.unwrap().stop();
}

/// Of two who answer at once one is taken: that is what the asker hears and what is written down, and the other is
/// told whose it was.
#[tokio::test(flavor = "multi_thread")]
async fn a_question_that_two_answer_at_once_has_one_answer() {
    let m = Machine::start().await;
    let mut c = m.sessions().await;
    let id = c.start(req(m.asked("begin"))).await.unwrap().into_inner().session;
    until(&mut c, &id, |s| s.last_turn.is_some()).await;
    let option = |label: &str| saarthi_proto::event::v2::Option { label: label.into(), description: String::new() };
    let options = vec![option("test-client"), option("phone")];
    let question =
        saarthi_proto::event::v2::Question { text: "Who?".into(), header: "Who".into(), multi: false, options };
    let (mut one, mut two) = (RequestsClient::new(channel(&m.addr).await), RequestsClient::new(channel(&m.addr).await));
    // Who watches hears of each as it is put, and then that it is over: not the other way round, as it would stay for good.
    let mut watch = WatchClient::new(channel(&m.addr).await);
    let mut told = watch.watch(req(WatchRequest::default())).await.unwrap().into_inner();
    for n in 0..30 {
        let ask = AskRequest {
            request_id: n.to_string(),
            session: id.clone(),
            questions: vec![question.clone()],
            timeout_s: Some(0),
            open_s: 0,
        };
        let mut asker = c.clone();
        let waits = tokio::spawn({
            let ask = AskRequest { timeout_s: Some(20), ..ask.clone() };
            async move { asker.ask(req(ask)).await }
        });
        let request = loop {
            let open = one.list(req(ListRequestsRequest::default())).await.unwrap().into_inner().requests;
            if let Some(r) = open.into_iter().next() {
                break r.id;
            }
        };
        let decide = |pick: &str| {
            let picks = Picks { values: vec![pick.into()] };
            let answers = Answers { answers: [("Who?".to_string(), picks)].into() };
            let which = Some(resolve_request::Which::Request(request.clone()));
            ResolveRequest { which, decision: Some(resolve_request::Decision::Answers(answers)) }
        };
        let (mine, theirs) = tokio::join!(one.resolve(req(decide("test-client"))), async {
            two.resolve(as_phone(decide("phone"))).await
        });
        let (taken, late) = match (mine, theirs) {
            (Ok(_), Err(e)) => ("test-client", e),
            (Err(e), Ok(_)) => ("phone", e),
            both => panic!("{n}: {both:?}"),
        };
        assert!(
            matches!(why(&late), Some(Why::Closed(c)) if c.by == format!("client:{taken}")),
            "{n}: {taken} {late:?}"
        );
        for got in [waits.await.unwrap(), c.ask(req(ask)).await] {
            let got = got.unwrap().into_inner().answers.unwrap();
            assert_eq!(got.answers["Who?"].values, [taken], "{n}");
        }
    }
    let (mut open, mut over) = (std::collections::HashSet::new(), 0);
    while over < 30 {
        let next = tokio::time::timeout(Duration::from_secs(10), told.message()).await.unwrap().unwrap().unwrap();
        match next.body {
            Some(Told::Request(r)) => drop(open.insert(r.id)),
            Some(Told::Closed(c)) => {
                assert!(open.remove(&c.id), "{over}: over before it was put");
                over += 1;
            }
            _ => {}
        }
    }
    m.hub.unwrap().stop();
}

/// Who hangs up while a question is put, or answered, leaves nothing half done: it is told of if it is there, and over
/// once it is decided.
#[tokio::test(flavor = "multi_thread")]
async fn a_question_whose_caller_hangs_up_is_told_of_and_over_all_the_same() {
    let m = Machine::start().await;
    let mut c = m.sessions().await;
    let id = c.start(req(m.asked("begin"))).await.unwrap().into_inner().session;
    until(&mut c, &id, |s| s.last_turn.is_some()).await;
    let mut requests = RequestsClient::new(channel(&m.addr).await);
    let mut watch = WatchClient::new(channel(&m.addr).await);
    let mut told = watch.watch(req(WatchRequest::default())).await.unwrap().into_inner();
    let mut open = std::collections::HashSet::new();
    for n in 0..120 {
        let questions = vec![saarthi_proto::event::v2::Question { text: "Go on?".into(), ..Default::default() }];
        let ask =
            AskRequest { request_id: n.to_string(), session: id.clone(), questions, timeout_s: Some(0), open_s: 0 };
        let pause = Duration::from_micros(n % 40 * 100);
        let _ = tokio::time::timeout(pause, c.ask(req(ask))).await;
        tokio::time::sleep(Duration::from_millis(20)).await;
        let there = requests.list(req(ListRequestsRequest::default())).await.unwrap().into_inner().requests;
        let picks = Picks { values: vec!["yes".into()] };
        for r in there {
            let answer = || {
                let answers = Answers { answers: [("Go on?".to_string(), picks.clone())].into() };
                let which = Some(resolve_request::Which::Request(r.id.clone()));
                ResolveRequest { which, decision: Some(resolve_request::Decision::Answers(answers)) }
            };
            let _ = tokio::time::timeout(pause, requests.resolve(req(answer()))).await;
            // Again, as somebody would who does not know: it is taken now, or was then.
            match requests.resolve(req(answer())).await {
                Ok(_) => {}
                Err(e) => assert!(matches!(why(&e), Some(Why::Closed(_))), "{n}: {e:?}"),
            }
            let over = async {
                loop {
                    match told.message().await.unwrap().unwrap().body {
                        Some(Told::Request(r)) => drop(open.insert(r.id)),
                        Some(Told::Closed(c)) if c.id == r.id => {
                            break assert!(open.remove(&c.id), "{n}: never told of");
                        }
                        _ => {}
                    }
                }
            };
            tokio::time::timeout(Duration::from_secs(5), over)
                .await
                .unwrap_or_else(|_| panic!("{n}: decided, not over"));
        }
    }
    let left = requests.list(req(ListRequestsRequest::default())).await.unwrap().into_inner().requests;
    assert!(left.is_empty() && open.is_empty(), "{left:?} {open:?}");
    m.hub.unwrap().stop();
}

/// A caller goes away at any moment, and what it asked for is done wholly or not at all: what the hub has written down is
/// what it told everybody who watches, and what it holds itself to.
#[tokio::test(flavor = "multi_thread")]
async fn what_a_caller_that_hangs_up_asked_for_is_told_of_and_in_force_or_not_there() {
    const MANY: u64 = 150;
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("hub.db");
    let guests: String = (0..MANY).map(|n| format!("guest{n} t-guest{n}\n")).collect();
    let cfg = Config {
        client_tokens: Tokens::parse(&format!("test-client t-client\n{guests}")).unwrap(),
        accounts: Accounts::parse("work t-work\n").unwrap(),
        ..config(&path)
    };
    let (hub, addr) = HubProc::start_as(cfg, "127.0.0.1:0", None);
    let _node = start_node(&addr, "t-node", &dir.path().join(".claude"), HOLD).await;
    let ch = channel(&addr).await;
    let mut nodes = NodesClient::new(ch.clone());
    let node = connected(&mut nodes).await.id;
    let db = saarthi_hub::db::Db::open(&path).await.unwrap();
    let ended = |id: String| saarthi_proto::event::v1::Session {
        id,
        harness: "claude-code".into(),
        cwd: "/w".into(),
        started_ms: 1,
        ended_ms: Some(2),
        ..Default::default()
    };
    for id in (0..MANY).map(|n| format!("s_{n}")).chain(["s_kept".into()]) {
        db.store_session(&node, &ended(id)).await.unwrap();
    }

    /// What a watcher was told last.
    #[derive(Default)]
    struct Heard {
        labels: std::collections::HashMap<String, Label>,
        draft: String,
        account: String,
        left: std::collections::HashSet<String>,
    }
    let heard = std::sync::Arc::new(std::sync::Mutex::new(Heard::default()));
    let everything =
        WatchRequest { filter: Some(Filter { life: Life::Both.into(), ..Default::default() }), ..Default::default() };
    let mut told = WatchClient::new(channel(&addr).await).watch(req(everything)).await.unwrap().into_inner();
    let (ready, is_ready) = tokio::sync::oneshot::channel();
    tokio::spawn({
        let (heard, mut ready) = (heard.clone(), Some(ready));
        async move {
            while let Ok(Some(u)) = told.message().await {
                let mut h = heard.lock().unwrap();
                match u.body {
                    Some(Told::Session(s)) if s.id == "s_kept" => h.labels = s.labels,
                    Some(Told::Draft(d)) => h.draft = d.text,
                    Some(Told::Node(n)) => h.account = n.account,
                    Some(Told::Left(id)) => drop(h.left.insert(id)),
                    Some(Told::Ready(_)) => drop(ready.take().map(|r| r.send(()))),
                    _ => {}
                }
            }
        }
    });
    is_ready.await.unwrap();

    let (mut sessions, mut admin) = (SessionsClient::new(ch.clone()), AdminClient::new(ch.clone()));
    let credentials = admin.credentials(req(CredentialsRequest {})).await.unwrap().into_inner().credentials;
    let kept = || "s_kept".to_string();
    let mut wrong: std::collections::BTreeMap<&str, u32> = Default::default();
    for n in 0..MANY {
        let word = n.to_string();
        // Hangs up after a while that is another each time, up to 1.5 ms.
        macro_rules! cut {
            ($call:expr) => {
                let _ = tokio::time::timeout(Duration::from_micros(n * 7919 % 1500), $call).await;
            };
        }
        let set = [("k".to_string(), word.clone())].into();
        cut!(sessions.set_labels(req(SetLabelsRequest { sessions: vec![kept()], set, remove: vec![] })));
        cut!(sessions.set_draft(req(SetDraftRequest { session: kept(), text: word.clone() })));
        let account = if n % 2 == 0 { "work" } else { "local" };
        let change = Some(set_node_request::Change::Account(account.into()));
        cut!(nodes.set(req(SetNodeRequest { node: node.clone(), change, ..Default::default() })));
        let gone = format!("s_{n}");
        cut!(sessions.delete(req(DeleteRequest { session: gone.clone() })));
        let guest = credentials.iter().find(|c| c.name == format!("guest{n}")).unwrap().id.clone();
        cut!(admin.revoke_credential(req(RevokeCredentialRequest { id: guest.clone(), invited: false })));
        let text = r#"forbid (principal, action == Saarthi::Action::"ViewAudit", resource);"#.to_string();
        if n % 2 == 0 {
            cut!(admin.set_policy(req(SetPolicyRequest { id: "no".into(), text })));
        } else {
            cut!(admin.delete_policy(req(DeletePolicyRequest { id: "no".into() })));
        }
        // What was cut goes on, for as long as the machine takes for it, and a watcher hears of it when it comes to it. So it
        // is looked at until the two are as one; where they stay apart nothing brings them together any more.
        for look in 0.. {
            tokio::time::sleep(Duration::from_millis(20)).await;
            let labels =
                sessions.get(req(GetRequest { session: kept() })).await.unwrap().into_inner().session.unwrap().labels;
            let draft = sessions.get_draft(req(GetDraftRequest { session: kept() })).await.unwrap().into_inner().text;
            let account = nodes.list(req(ListNodesRequest {})).await.unwrap().into_inner().nodes[0].account.clone();
            let there = sessions.get(req(GetRequest { session: gone.clone() })).await.is_ok();
            let all = admin.credentials(req(CredentialsRequest {})).await.unwrap().into_inner().credentials;
            let revoked = all.iter().any(|c| c.id == guest && c.revoked_ms > 0);
            let mut hello = tonic::Request::new(HelloRequest::default());
            hello.metadata_mut().insert("authorization", format!("Bearer t-guest{n}").parse().unwrap());
            let let_in = HubClient::new(ch.clone()).hello(hello).await.is_ok();
            let stored = admin.policies(req(PoliciesRequest {})).await.unwrap().into_inner().stored.len() == 1;
            let refused = admin.refusals(req(RefusalsRequest::default())).await.is_err();
            let apart = {
                let h = heard.lock().unwrap();
                [
                    ("labels are not as told", labels != h.labels),
                    ("a draft is not as told", draft != h.draft),
                    ("a machine's account is not as told", account != h.account),
                    ("a deleted session never left", there == h.left.contains(&gone)),
                    ("a revoked token is let in", revoked == let_in),
                    ("a policy is there and not in force, or the other way round", stored != refused),
                ]
            };
            if look == 100 || apart.iter().all(|(_, apart)| !apart) {
                apart.into_iter().for_each(|(what, apart)| *wrong.entry(what).or_default() += u32::from(apart));
                break;
            }
        }
    }
    assert!(wrong.values().all(|n| *n == 0), "of {MANY} each: {wrong:#?}");
    hub.stop();
}

/// A caller is not told what there is that it may not see: a name or an id of it is answered as one of nothing.
#[tokio::test(flavor = "multi_thread")]
async fn what_a_caller_may_not_see_is_not_there_for_it() {
    let m = Machine::start().await;
    let mut c = m.sessions().await;
    let id = c.start(req(m.asked("begin"))).await.unwrap().into_inner().session;
    let (mut nodes, mut accounts) =
        (NodesClient::new(channel(&m.addr).await), AccountsClient::new(channel(&m.addr).await));
    let node = connected(&mut nodes).await.id;
    // Setting two things is one, or none: what may not be is found before anything is written.
    let set = |model: &str| {
        let default_model = Some(model.to_string());
        req(SetAccountDefaultsRequest { name: "work".into(), expires_ms: Some(9_000_000_000_000), default_model })
    };
    assert_eq!(accounts.set(set("not a model!")).await.unwrap_err().code(), Code::InvalidArgument);
    let work = accounts.list(req(ListAccountsRequest {})).await.unwrap().into_inner().accounts.remove(0);
    assert!(!work.expiry_set, "{work:?}");

    let mut admin = AdminClient::new(channel(&m.addr).await);
    let actions = ["ViewNode", "ViewSession", "ViewAccount"].map(|a| format!(r#"Saarthi::Action::"{a}""#)).join(", ");
    let text = format!("forbid (principal, action in [{actions}], resource);");
    admin.set_policy(req(SetPolicyRequest { id: "blind".into(), text })).await.unwrap();
    let mut said = Vec::new();
    for node in [&node, "test-node", "nothing"] {
        said.push(nodes.health(req(HealthRequest { node: node.into(), since_ms: 0 })).await.unwrap_err());
    }
    for account in ["work", "nothing"] {
        said.push(
            accounts.models(req(ModelsRequest { account: account.into(), ..Default::default() })).await.unwrap_err(),
        );
        let set = SetAccountDefaultsRequest { name: account.into(), ..Default::default() };
        said.push(accounts.set(req(set)).await.unwrap_err());
    }
    for session in [&id, "s_nothing"] {
        let session = session.to_string();
        said.push(c.get(req(GetRequest { session: session.clone() })).await.unwrap_err());
        said.push(c.kill(req(KillRequest { session: session.clone() })).await.unwrap_err());
        said.push(c.wait(req(WaitRequest { session: session.clone(), ..Default::default() })).await.unwrap_err());
        said.push(c.events(req(EventsRequest { session: session.clone(), ..Default::default() })).await.unwrap_err());
        said.push(c.resume(req(ResumeRequest { session: session.clone(), ..Default::default() })).await.unwrap_err());
        let from = Some(From { session: session.clone(), ..Default::default() });
        said.push(c.start(req(StartRequest { from, ..Default::default() })).await.unwrap_err());
        let labels = SetLabelsRequest { sessions: vec![session], ..Default::default() };
        said.push(c.set_labels(req(labels)).await.unwrap_err());
    }
    for e in &said {
        assert_eq!((e.code(), why(e)), (Code::NotFound, None), "{e:?}");
        for name in ["test-node", "work", &node, &id] {
            assert!(
                !e.message().contains(name) || said.iter().any(|o| o.message() == e.message().replace(name, "nothing")),
                "{e:?}"
            );
        }
    }
    assert_eq!(c.list(req(ListRequest::default())).await.unwrap().into_inner(), ListResponse::default());
    m.hub.unwrap().stop();
}

/// What goes on for long ends with the right it was begun by, whether the policies are others or the session is.
#[tokio::test(flavor = "multi_thread")]
async fn a_stream_ends_with_the_right_to_it() {
    let m = Machine::start().await;
    let mut c = m.sessions().await;
    let mut nodes = NodesClient::new(channel(&m.addr).await);
    let mut admin = AdminClient::new(channel(&m.addr).await);
    let id = c.start(req(m.asked("begin"))).await.unwrap().into_inner().session;
    until(&mut c, &id, |s| s.last_turn.is_some() && s.state() == State::Idle).await;
    let place =
        c.wait(req(WaitRequest { session: id.clone(), ..Default::default() })).await.unwrap().into_inner().cursor;
    let mut follow = async || {
        let r = EventsRequest { session: id.clone(), follow: true, after: place.clone(), ..Default::default() };
        c.events(req(r)).await.unwrap().into_inner()
    };
    let (mut one, mut two) = (follow().await, follow().await);
    let mut waiting = m.sessions().await;
    let wait = WaitRequest { session: id.clone(), after: place.clone(), timeout_s: Some(20), or_request: false };
    let waiting = tokio::spawn(async move { waiting.wait(req(wait)).await });
    let (up, rx) = mpsc::channel(8);
    let open = exec_up::Open { node: "test-node".into(), command: "echo on; sleep 30".into() };
    up.send(ExecUp { body: Some(exec_up::Body::Open(open)) }).await.unwrap();
    let mut command = nodes.exec(req(ReceiverStream::new(rx))).await.unwrap().into_inner();
    assert!(command.message().await.unwrap().is_some());

    let refused = |e: tonic::Status, action: &str| {
        assert!(matches!(why(&e), Some(Why::Refused(r)) if r.action == action), "{e:?}");
    };
    async fn over<T>(stream: &mut tonic::Streaming<T>) -> tonic::Status {
        let end = async {
            loop {
                match stream.message().await {
                    Ok(m) => assert!(m.is_some(), "it ended as if well"),
                    Err(e) => return e,
                }
            }
        };
        tokio::time::timeout(Duration::from_secs(10), end).await.expect("it goes on")
    }
    // By a label the session was given.
    let text = r#"forbid (principal, action == Saarthi::Action::"StreamSession", resource) when { resource.hasTag("private") };"#;
    let set = |id: &str, text: &str| req(SetPolicyRequest { id: id.into(), text: text.into() });
    admin.set_policy(set("private", text)).await.unwrap();
    let label = SetLabelsRequest { sessions: vec![id.clone()], set: labels(&[("private", "yes")]), remove: vec![] };
    m.sessions().await.set_labels(req(label)).await.unwrap();
    refused(over(&mut one).await, "StreamSession");
    refused(over(&mut two).await, "StreamSession");
    // By the policies.
    let text = r#"forbid (principal, action in [Saarthi::Action::"AwaitTurn", Saarthi::Action::"Exec"], resource);"#;
    admin.set_policy(set("no", text)).await.unwrap();
    refused(waiting.await.unwrap().unwrap_err(), "AwaitTurn");
    refused(over(&mut command).await, "Exec");
    m.hub.unwrap().stop();
}

/// A hub that died before it kept what came of a call: its record knows that it was asked for, and no more.
async fn forget_the_answers(m: &Machine) {
    let pool = sqlx::SqlitePool::connect(&m.at("hub.db")).await.unwrap();
    sqlx::query("UPDATE asked SET answer = NULL").execute(&pool).await.unwrap();
    pool.close().await;
}

/// What may have been done is not done again for its node being away, or its session over, when it is asked for.
#[tokio::test(flavor = "multi_thread")]
async fn what_may_have_been_done_is_not_done_again_while_nobody_can_say() {
    let mut m = Machine::start().await;
    let mut c = m.sessions().await;
    let start = StartRequest { request_id: "r".into(), ..m.asked("write the tests") };
    let id = c.start(req(start.clone())).await.unwrap().into_inner().session;
    until(&mut c, &id, |s| s.last_turn.is_some()).await;
    let unsure = |e: tonic::Status| assert!(matches!(why(&e), Some(Why::Unsure(_))), "{e:?}");

    // A hub is back before its nodes are.
    m.hub.take().unwrap().stop();
    forget_the_answers(&m).await;
    let (hub, _) = HubProc::start(Path::new(&m.at("hub.db")), &m.addr);
    m.hub = Some(hub);
    let mut c = m.sessions().await;
    if let Err(e) = c.start(req(start.clone())).await {
        unsure(e);
    }
    connected(&mut NodesClient::new(channel(&m.addr).await)).await;
    assert_eq!(c.start(req(start)).await.unwrap().into_inner().session, id);
    assert_eq!(m.log().matches("started ").count(), 1);

    // A prompt whose session is over since.
    for (request_id, when) in [("p", When::Unspecified), ("i", When::Interrupt)] {
        until(&mut c, &id, |s| s.state() == State::Idle).await;
        let text = format!("deploy {request_id}");
        let send = SendRequest {
            request_id: request_id.into(),
            session: id.clone(),
            text: text.clone(),
            when: when.into(),
            ..Default::default()
        };
        c.send(req(send.clone())).await.unwrap();
        until(&mut c, &id, |s| s.last_reply == format!("did: {text}") && s.state() == State::Idle).await;
        forget_the_answers(&m).await;
        c.kill(req(KillRequest { session: id.clone() })).await.unwrap();
        until(&mut c, &id, |s| s.state() == State::Ended).await;
        unsure(c.send(req(send.clone())).await.unwrap_err());
        c.resume(req(ResumeRequest { session: id.clone(), ..Default::default() })).await.unwrap();
        c.send(req(send)).await.unwrap();
        tokio::time::sleep(Duration::from_millis(500)).await;
        assert_eq!(m.log().matches(&text).count(), 1, "{text}");
    }
    m.hub.unwrap().stop();
}

/// What a caller may not see counts for nothing in a list of the rest, and in no word, label or directory of a filter.
#[tokio::test(flavor = "multi_thread")]
async fn a_list_tells_nothing_of_what_is_left_out_of_it() {
    let m = Machine::start().await;
    let mut c = m.sessions().await;
    let mut all = Vec::new();
    for (prompt, of) in [("begin one", &[][..]), ("the zanzibar merger", &[("private", "acme")]), ("begin two", &[])] {
        for _ in 0..2 {
            let start = StartRequest { labels: labels(of), ..m.asked(prompt) };
            let id = c.start(req(start)).await.unwrap().into_inner().session;
            until(&mut c, &id, |s| s.last_turn.is_some()).await;
            all.push(id);
        }
    }
    let text = r#"forbid (principal, action, resource is Saarthi::Session) when { resource.hasTag("private") };"#;
    let policy = SetPolicyRequest { id: "blind".into(), text: text.into() };
    AdminClient::new(channel(&m.addr).await).set_policy(req(policy)).await.unwrap();
    let any = Filter::default;
    for hidden in [
        Filter { session: all[2].clone(), ..any() },
        Filter { labels: labels(&[("private", "acme")]), ..any() },
        Filter { cwd: m.at("work/app"), labels: labels(&[("private", "acme")]), ..any() },
        Filter { text: "zanzibar".into(), ..any() },
    ] {
        let r = c.list(req(ListRequest { filter: Some(hidden), limit: 1, ..Default::default() })).await.unwrap();
        assert_eq!(r.into_inner(), ListResponse::default());
    }
    for (text, limit, pages) in [("", 1, 4), ("", 3, 2), ("", 4, 1), ("begin", 1, 4), ("begin", 2, 2)] {
        let (mut page, mut paged, mut n) = (String::new(), Vec::new(), 0);
        while n == 0 || !page.is_empty() {
            let filter = Some(Filter { text: text.into(), ..any() });
            let r = c.list(req(ListRequest { filter, page, limit })).await.unwrap().into_inner();
            paged.extend(r.found.into_iter().map(|f| f.session.unwrap().id));
            (page, n) = (r.next, n + 1);
        }
        assert_eq!(paged.len(), 4, "{text} by {limit}");
        assert_eq!(n, pages, "{text} by {limit}");
        assert!(!paged.contains(&all[2]) && !paged.contains(&all[3]));
    }
    let mut v1 = saarthi_proto::control::v1::control_service_client::ControlServiceClient::new(channel(&m.addr).await);
    let history = saarthi_proto::control::v1::HistoryRequest { limit: 3, ..Default::default() };
    assert_eq!(v1.history(req(history)).await.unwrap().into_inner().sessions.len(), 3);
    m.hub.unwrap().stop();
}

/// What is prompted over a turn at work is waited for from that turn's end on.
#[tokio::test(flavor = "multi_thread")]
async fn a_prompt_after_an_interrupt_is_waited_for_and_not_the_turn_that_it_broke_off() {
    let m = Machine::start().await;
    let mut c = m.sessions().await;
    let id = c.start(req(m.asked("begin"))).await.unwrap().into_inner().session;
    until(&mut c, &id, |s| s.last_turn.is_some() && s.state() == State::Idle).await;
    let send = |text: &str, when: When| SendRequest {
        request_id: text.into(),
        session: id.clone(),
        text: text.into(),
        when: when.into(),
        ..Default::default()
    };
    c.send(req(send("slow one", When::Unspecified))).await.unwrap();
    until(&mut c, &id, |s| s.state() == State::Busy).await;
    let after = c.send(req(send("another", When::Interrupt))).await.unwrap().into_inner().cursor;
    let (broken, prompted) = (after.as_ref().unwrap().turn.clone(), after.clone());
    let wait = WaitRequest { session: id.clone(), after, timeout_s: Some(20), or_request: false };
    let what = c.wait(req(wait)).await.unwrap().into_inner().what;
    let Some(wait_response::What::Turn(turn)) = what else { panic!("{what:?}") };
    assert_eq!(turn.ended.as_ref().unwrap().reply, "did: another");
    // By the turn alone, as a cursor is that a node gave: after the one that was broken off, and after none.
    let mut waits = m.sessions().await;
    let mut by_turn = async |turn: &str| {
        let after = Some(Cursor { turn: turn.into(), ..Default::default() });
        let wait = WaitRequest { session: id.clone(), after, timeout_s: Some(0), or_request: false };
        waits.wait(req(wait)).await.map(|w| w.into_inner())
    };
    let after = by_turn(&broken).await.unwrap();
    assert!(matches!(&after.what, Some(wait_response::What::Turn(t)) if t.id == turn.id), "{after:?}");
    let last = after.cursor.unwrap().turn;
    assert_eq!(last, turn.id);
    assert!(by_turn(&last).await.unwrap().what.is_none());
    assert_eq!(by_turn("another's").await.unwrap_err().code(), Code::NotFound);
    // Asked again of a hub that lost what came of it, it is still where it was before the prompt.
    forget_the_answers(&m).await;
    assert_eq!(c.send(req(send("another", When::Interrupt))).await.unwrap().into_inner().cursor, prompted);
    m.hub.unwrap().stop();
}

/// One that watches and does not read holds a prompt up once, and nobody after that.
#[tokio::test(flavor = "multi_thread")]
async fn a_watcher_that_does_not_read_is_not_waited_for_again() {
    let m = Machine::start().await;
    let mut c = m.sessions().await;
    let id = c.start(req(m.asked("begin"))).await.unwrap().into_inner().session;
    until(&mut c, &id, |s| s.last_turn.is_some() && s.state() == State::Idle).await;
    let mut watch = WatchClient::new(channel(&m.addr).await);
    let _stalled = watch.watch(as_phone(WatchRequest::default())).await.unwrap();
    for _ in 0..90 {
        c.set_draft(req(SetDraftRequest { session: id.clone(), text: "y".repeat(100_000) })).await.unwrap();
    }
    let mut takes = Vec::new();
    for _ in 0..3 {
        until(&mut c, &id, |s| s.state() == State::Idle).await;
        let begun = std::time::Instant::now();
        c.send(req(SendRequest { session: id.clone(), text: "on".into(), ..Default::default() })).await.unwrap();
        takes.push(begun.elapsed());
    }
    assert!(takes[1..].iter().all(|t| *t < Duration::from_millis(700)), "{takes:?}");
    m.hub.unwrap().stop();
}
