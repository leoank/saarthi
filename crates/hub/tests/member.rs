//! What a member learns who has one machine on a hub where others work: every call of control v2 is made as they, with what
//! is theirs, with what is another's and with what is nobody's. No answer has a word, a name, an id or a number of
//! another's; another's is answered as nobody's; and nothing that they read changes with what others do.

mod common;

use std::collections::{BTreeMap, HashMap};
use std::path::Path;
use std::time::Duration;

use common::{HubProc, node_of};
use saarthi_client::Token;
use saarthi_node::identity::{Identity, secret};
use saarthi_node::node::{Machine as Its, Node as Running, Options};
use saarthi_proto::control::v2::*;
use saarthi_proto::event::v2::Question;
use saarthi_proto::failure::why;
use tonic::{Response, Status, Streaming};

/// The words of others that no answer to a member has: of the owner, and of another member.
const THEIRS: [&str; 18] = [
    "jackdaw",
    "kestrel",
    "heron",
    "plover",
    "osprey",
    "merlin",
    "tern",
    "swift",
    "curlew",
    "dunlin",
    "ruff",
    "knot",
    "stilt",
    "avocet",
    "bittern",
    "sanderling",
    "test-node",
    "godwit",
];

struct Hub_ {
    hub: HubProc,
    addr: String,
    phone: String,
    node: String,
    dir: std::path::PathBuf,
    owner: saarthi_client::Hub,
    ana: saarthi_client::Hub,
    nodes: Vec<Running>,
    /// The owner's session, and ana's.
    theirs: String,
    own: String,
    _tmp: tempfile::TempDir,
}

/// Joins the hub by an invite that `by` makes.
async fn joins(by: &saarthi_client::Hub, kind: invite_request::Kind) -> (String, String) {
    let ask = InviteRequest { kind: Some(kind.clone()), address: "http://hub:7700".into(), ..Default::default() };
    let made = by.ask(ask, |c, r| async move { c.admin().invite(r).await }).await.unwrap();
    let code = made.link.split('&').find_map(|p| p.strip_prefix("code=")).unwrap().to_string();
    let (node, client, hash) = (secret("sn_"), secret("sc_"), saarthi_hub::tokens::hash);
    let machine = matches!(kind, invite_request::Kind::Machine(_));
    let client = if matches!(kind, invite_request::Kind::App(_)) { secret("sa_") } else { client };
    let node_hash = if machine { hash(&node) } else { String::new() };
    let r = RedeemRequest { code, client_hash: hash(&client), node_hash, ..Default::default() };
    by.ask(r, |c, r| async move { c.hub().redeem(r).await }).await.unwrap();
    (node, client)
}

fn device(person: &str, name: &str) -> invite_request::Kind {
    invite_request::Kind::Client(invite_request::Device {
        person: person.into(),
        name: name.into(),
        ..Default::default()
    })
}

/// An app of somebody's that may use a machine, in the profile `host`, under these accounts.
fn app_of(person: &str, name: &str, node: &str, accounts: &[&str]) -> invite_request::Kind {
    let grant = Some(Grant {
        nodes: vec![node.into()],
        profiles: vec!["host".into()],
        accounts: accounts.iter().map(|a| a.to_string()).collect(),
        ..Default::default()
    });
    invite_request::Kind::App(invite_request::NewApp { person: person.into(), name: name.into(), grant })
}

/// Ana's machine, with a login of its own.
async fn anas(dir: &Path, addr: &str, node: &str) -> Running {
    let home = dir.join("ana");
    std::fs::create_dir_all(home.join("work/app")).unwrap();
    std::fs::create_dir_all(home.join("state")).unwrap();
    common::write_fake(&home.join("claude"), &home.join("log"), &home.join("claude-home"));
    std::fs::create_dir_all(home.join("claude-home")).unwrap();
    let is = Identity {
        hub: format!("http://{addr}"),
        name: "anabox".into(),
        person: "ana".into(),
        node: Some(node.into()),
        ..Default::default()
    };
    is.save(&home.join("state/identity.toml")).unwrap();
    let opts = Options {
        identity: Some(home.join("state/identity.toml")),
        claude: home.join("claude").to_string_lossy().into_owned(),
        shell: "/bin/sh".into(),
        spawn_roots: vec![home.join("work")],
        transcript_poll: Duration::from_millis(20),
        machine: Some(Its {
            home: home.clone(),
            claude_dir: home.join("claude-home"),
            claude_json: home.join(".claude.json"),
            registry_every: Duration::from_millis(100),
            wrapper_socket: home.join("wrap/node.sock"),
            terminal: true,
            shells_socket: home.join("shells.sock"),
            usage: None,
        }),
        ..Options::new("anabox", home.join("state"))
    };
    let node = Running::start(opts).await.unwrap();
    // Where the stand-in looks for its hooks.
    let hooks = format!(r#"{{"hooks":"http://{}/hook"}}"#, node.hook_addr());
    std::fs::write(home.join("claude-home/settings.json"), hooks).unwrap();
    node
}

impl Hub_ {
    async fn start() -> Self {
        let (_tmp, dir) = common::folder();
        std::fs::create_dir_all(dir.join("work/merlin")).unwrap();
        let tokens = |text: &str| saarthi_hub::tokens::Tokens::parse(text).unwrap();
        let cfg = saarthi_hub::config::Config {
            accounts: saarthi_hub::accounts::Accounts::parse("osprey t-work\n").unwrap(),
            quiet: Some(Default::default()),
            secrets_key: Some(saarthi_hub::people::SecretsKey::parse(&"7".repeat(64)).unwrap()),
            ..saarthi_hub::config::Config::new(
                dir.join("hub.db"),
                tokens("kestrel t-node\n"),
                tokens("heron t-client\nplover t-phone\n"),
            )
        };
        let (hub, addr) = HubProc::start_as(cfg, "127.0.0.1:0", None);
        let owner = common::app(&addr);
        for name in ["ana", "bittern"] {
            let r = OnboardRequest { name: name.into(), role: "member".into() };
            owner.ask(r, |c, r| async move { c.admin().onboard(r).await }).await.unwrap();
        }
        let phone = joins(&owner, device("ana", "anas-phone")).await.1;
        joins(&owner, device("bittern", "avocet")).await;
        let add = AddAccountRequest {
            name: "anas".into(),
            secret: "t-anas".into(),
            person: "ana".into(),
            ..Default::default()
        };
        owner.ask(add, |c, r| async move { c.admin().add_account(r).await }).await.unwrap();
        let ana = saarthi_client::Hub::at(&format!("http://{addr}"), Token::Text(phone.clone())).unwrap();
        let machine = invite_request::Machine { person: "ana".into(), name: "anabox".into(), replace: false };
        // A member adds a machine of their own.
        let node = joins(&ana, invite_request::Kind::Machine(machine)).await.0;
        let nodes = vec![node_of(&dir, &addr).await, anas(&dir, &addr, &node).await];
        let mut this =
            Self { hub, addr, phone, node, owner, ana, nodes, theirs: String::new(), own: String::new(), dir, _tmp };
        while this.owner.nodes().await.unwrap().iter().filter(|n| n.connected).count() < 2 {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        joins(&this.owner, app_of("owner", "jackdaw", "kestrel", &["osprey"])).await;
        this.theirs = this.begins("curlew").await;
        let on = saarthi_client::On::node("anabox").dir(this.dir.join("ana/work/app").to_string_lossy());
        let mut own = this.ana.start(on).account("local").prompt("mine").label("mine", "yes").await.unwrap();
        own.wait().await.unwrap();
        this.own = own.id().into();
        // What an admin keeps.
        let o = &this.owner;
        let rule = Rule {
            id: "ruff".into(),
            cwd: "/x/knot".into(),
            labels: HashMap::from([("tern".into(), "swift".into())]),
            everyone: true,
            ..Default::default()
        };
        o.ask(SetRuleRequest { rule: Some(rule), dry_run: false }, |c, r| async move { c.labels().set_rule(r).await })
            .await
            .unwrap();
        let text = r#"forbid (principal == Saarthi::Client::"sanderling", action, resource);"#.to_string();
        o.ask(SetPolicyRequest { id: "stilt".into(), text }, |c, r| async move { c.admin().set_policy(r).await })
            .await
            .unwrap();
        let whom = Some(quota::Whom::Label(quota::OfLabel { key: "tern".into(), value: Some("swift".into()) }));
        let q = Quota {
            account: "osprey".into(),
            whom,
            period: quota::Period::Day.into(),
            most: 1e6,
            ..Default::default()
        };
        o.ask(SetQuotaRequest { quota: Some(q) }, |c, r| async move { c.quotas().set(r).await }).await.unwrap();
        o.ask(SetDraftRequest { session: this.theirs.clone(), text: "dunlin".into() }, |c, r| async move {
            c.sessions().set_draft(r).await
        })
        .await
        .unwrap();
        o.ask(SetDraftRequest { text: "dunlin".into(), ..Default::default() }, |c, r| async move {
            c.sessions().set_draft(r).await
        })
        .await
        .unwrap();
        this
    }

    /// The owner does more: another session, which asks for something, an invite that waits.
    async fn begins(&self, prompt: &str) -> String {
        let on = saarthi_client::On::node("kestrel").dir(self.dir.join("work/merlin").to_string_lossy());
        let mut s = self.owner.start(on).account("osprey").prompt(prompt).label("tern", "swift").await.unwrap();
        s.wait().await.unwrap();
        s.send("ask godwit").await.unwrap();
        let _ = tokio::time::timeout(Duration::from_secs(30), s.wait_or_asked()).await.expect("held").unwrap();
        let kind = Some(device("owner", "sanderling"));
        let invite = InviteRequest { kind, address: "http://hub:7700".into(), ..Default::default() };
        self.owner.ask(invite, |c, r| async move { c.admin().invite(r).await }).await.unwrap();
        s.id().into()
    }

    async fn stop(self) {
        for node in self.nodes {
            node.stop().await;
        }
        self.hub.stop();
    }
}

/// An answer as text, with all that a failure says.
fn told<T: std::fmt::Debug>(r: Result<Response<T>, Status>) -> String {
    match r {
        Ok(r) => format!("{:?}", r.into_inner()),
        Err(e) => failed(&e),
    }
}

fn failed(e: &Status) -> String {
    format!("fails: {:?} {:?} {:?}", e.code(), e.message(), why(e))
}

/// What a stream says in a moment.
async fn heard<T: std::fmt::Debug>(r: Result<Response<Streaming<T>>, Status>) -> String {
    let mut stream = match r {
        Ok(r) => r.into_inner(),
        Err(e) => return failed(&e),
    };
    let mut all = String::new();
    while let Ok(next) = tokio::time::timeout(Duration::from_millis(250), stream.message()).await {
        match next {
            Ok(Some(m)) => all += &format!("{m:?}\n"),
            Ok(None) => return all + "over",
            Err(e) => return all + &failed(&e),
        }
    }
    all
}

/// The names of things that a call is made with.
#[derive(Clone)]
struct Of {
    session: String,
    node: String,
    account: String,
    request: String,
    client: String,
    person: String,
    id: String,
    name: String,
    /// In whose directory, by which label.
    cwd: String,
    label: String,
}

type Said = BTreeMap<String, String>;

/// Every call of control v2 by `hub`, about `of`: what it is told, by the call's name. The ones that do something to what is
/// one's own are made with `does`.
async fn all(hub: &saarthi_client::Hub, of: &Of, does: bool) -> Said {
    let c = hub.calls().unwrap();
    let mut said = Said::new();
    let filter = |f: Filter| Some(f);
    macro_rules! say {
        ($name:literal, $call:expr) => {
            assert!(said.insert($name.to_string(), told($call.await)).is_none(), $name)
        };
    }
    macro_rules! hear {
        ($name:literal, $call:expr) => {
            assert!(said.insert($name.to_string(), heard($call.await).await).is_none(), $name)
        };
    }
    let s = || of.session.clone();
    let any = Filter::default;
    say!("Hub.Hello", c.hub().hello(HelloRequest::default()));
    say!("Hub.Invited", c.hub().invited(InvitedRequest { code: "si_x".into() }));
    say!("Hub.Redeem", c.hub().redeem(RedeemRequest { code: "si_x".into(), ..Default::default() }));

    let mut x = c.sessions();
    say!("Sessions.List", x.list(ListRequest::default()));
    for (name, f) in [
        ("words", Filter { text: "curlew".into(), ..any() }),
        ("node", Filter { node: of.node.clone(), ..any() }),
        ("by", Filter { launched_by: format!("client:{}", of.client), ..any() }),
        ("label", Filter { labels: HashMap::from([(of.label.clone(), "swift".into())]), ..any() }),
        ("cwd", Filter { cwd: of.cwd.clone(), ..any() }),
        ("session", Filter { session: s(), ..any() }),
    ] {
        said.insert(
            format!("Sessions.List by {name}"),
            told(x.list(ListRequest { filter: filter(f.clone()), ..Default::default() }).await),
        );
        if name != "words" {
            said.insert(
                format!("Requests.List by {name}"),
                told(c.requests().list(ListRequestsRequest { filter: filter(f.clone()) }).await),
            );
            let ask =
                StatsRequest { filter: filter(f.clone()), group_by: GroupBy::Account.into(), ..Default::default() };
            said.insert(format!("Stats.Query by {name}"), told(c.stats().query(ask).await));
            said.insert(
                format!("Watch.Watch by {name}"),
                heard(c.watch().watch(WatchRequest { filter: filter(f), ..Default::default() }).await).await,
            );
        }
    }
    say!("Sessions.Get", x.get(GetRequest { session: s() }));
    hear!("Sessions.Events", x.events(EventsRequest { session: s(), follow: true, ..Default::default() }));
    say!(
        "Sessions.Wait",
        x.wait(WaitRequest { session: s(), timeout_s: Some(0), or_request: true, ..Default::default() })
    );
    let turn = Some(Cursor { turn: "none".into(), ..Default::default() });
    say!(
        "Sessions.Wait after",
        x.wait(WaitRequest { session: s(), after: turn, timeout_s: Some(0), ..Default::default() })
    );
    say!("Sessions.TaskOutput", x.task_output(TaskOutputRequest { session: s(), task: "b1".into() }));
    say!("Sessions.GetDraft", x.get_draft(GetDraftRequest { session: s() }));
    if does {
        let start = |r: StartRequest| StartRequest { cwd: of.cwd.clone(), node: of.node.clone(), ..r };
        say!("Sessions.Start", x.start(start(StartRequest { account: of.account.clone(), ..Default::default() })));
        say!("Sessions.Start usual", x.start(start(StartRequest::default())));
        say!(
            "Sessions.Start here",
            x.start(StartRequest {
                node: "anabox".into(),
                cwd: "/none".into(),
                account: of.account.clone(),
                ..Default::default()
            })
        );
        let from = Some(From { session: s(), ..Default::default() });
        say!("Sessions.Start from", x.start(StartRequest { from, ..Default::default() }));
        say!(
            "Sessions.Resume",
            x.resume(ResumeRequest { session: s(), account: of.account.clone(), ..Default::default() })
        );
        say!("Sessions.Send", x.send(SendRequest { session: s(), text: "x".into(), ..Default::default() }));
        say!("Sessions.Unqueue", x.unqueue(UnqueueRequest { session: s(), queued: "q".into(), send: false }));
        say!("Sessions.Interrupt", x.interrupt(InterruptRequest { session: s() }));
        say!(
            "Sessions.SetModel",
            x.set_model(SetModelRequest { session: s(), model: "opus".into(), ..Default::default() })
        );
        say!("Sessions.SetMode", x.set_mode(SetModeRequest { session: s(), mode: "plan".into() }));
        say!("Sessions.SetAccount", x.set_account(SetAccountRequest { session: s(), account: of.account.clone() }));
        say!("Sessions.StopTask", x.stop_task(StopTaskRequest { session: s(), task: "b1".into() }));
        say!("Sessions.SetLabels", x.set_labels(SetLabelsRequest { sessions: vec![s()], ..Default::default() }));
        say!("Sessions.SetDraft", x.set_draft(SetDraftRequest { session: s(), text: "x".into() }));
        let questions = vec![Question { text: "x?".into(), ..Default::default() }];
        say!("Sessions.Ask", x.ask(AskRequest { session: s(), questions, timeout_s: Some(0), ..Default::default() }));
        say!("Sessions.Kill", x.kill(KillRequest { session: s() }));
        say!("Sessions.Delete", x.delete(DeleteRequest { session: s() }));
    }

    say!("Requests.List", c.requests().list(ListRequestsRequest::default()));
    let allow = Some(resolve_request::Decision::Allow(Allow {}));
    let which = Some(resolve_request::Which::Request(of.request.clone()));
    say!("Requests.Resolve", c.requests().resolve(ResolveRequest { which, decision: allow }));
    let withdraw = Some(resolve_request::Decision::Withdraw(Withdraw {}));
    let which = Some(resolve_request::Which::Request(of.request.clone()));
    say!("Requests.Resolve withdraw", c.requests().resolve(ResolveRequest { which, decision: withdraw }));
    let which = Some(resolve_request::Which::Session(s()));
    let answers = Some(resolve_request::Decision::Answers(Answers::default()));
    say!("Requests.Resolve session", c.requests().resolve(ResolveRequest { which, decision: answers }));

    hear!("Watch.Watch", c.watch().watch(WatchRequest::default()));
    let known = vec![s()];
    hear!("Watch.Watch known", c.watch().watch(WatchRequest { known, since: "0".into(), ..Default::default() }));

    let node = || of.node.clone();
    say!("Nodes.List", c.nodes().list(ListNodesRequest {}));
    say!("Nodes.Health", c.nodes().health(HealthRequest { node: node(), since_ms: 0 }));
    let awake = Some(set_node_request::Change::KeepAwake(false));
    say!("Nodes.Set", c.nodes().set(SetNodeRequest { node: node(), change: awake }));
    let usual = Some(set_node_request::Change::Account(of.account.clone()));
    say!("Nodes.Set account", c.nodes().set(SetNodeRequest { node: "anabox".into(), change: usual }));
    say!("Nodes.Shells", c.nodes().shells(ShellsRequest { node: node() }));
    say!("Nodes.KillShell", c.nodes().kill_shell(KillShellRequest { node: node(), shell: "1".into() }));
    let open = terminal_up::Open { node: node(), shell: "none".into(), ..Default::default() };
    let up = TerminalUp { body: Some(terminal_up::Body::Open(open)) };
    hear!("Nodes.Terminal", c.nodes().terminal(tokio_stream::iter([up])));
    let open = exec_up::Open { node: node(), command: "exit 3".into() };
    let up = ExecUp { body: Some(exec_up::Body::Open(open)) };
    hear!("Nodes.Exec", c.nodes().exec(tokio_stream::iter([up])));
    let open = service_up::Open { node: node(), service: "none".into(), ..Default::default() };
    let up = ServiceUp { body: Some(service_up::Body::Open(open)) };
    hear!("Nodes.Service", c.nodes().service(tokio_stream::iter([up])));

    say!("Accounts.List", c.accounts().list(ListAccountsRequest {}));
    let set = SetAccountDefaultsRequest {
        name: of.account.clone(),
        default_model: Some("opus".into()),
        ..Default::default()
    };
    say!("Accounts.Set", c.accounts().set(set));
    say!("Accounts.Models", c.accounts().models(ModelsRequest { account: of.account.clone() }));
    say!("Accounts.Models any", c.accounts().models(ModelsRequest::default()));
    say!("Quotas.List", c.quotas().list(ListQuotasRequest {}));
    let whom = Some(quota::Whom::Client(of.client.clone()));
    let q = Quota {
        id: of.id.clone(),
        account: of.account.clone(),
        whom,
        period: quota::Period::Day.into(),
        most: 5.0,
        ..Default::default()
    };
    say!("Quotas.Set", c.quotas().set(SetQuotaRequest { quota: Some(q) }));
    say!("Quotas.Remove", c.quotas().remove(RemoveQuotaRequest { id: of.id.clone() }));
    for (name, group_by) in [("label", 0), ("node", 1), ("account", 2), ("model", 3), ("directory", 4), ("launcher", 5)]
    {
        let ask = StatsRequest { group_by, label: "tern".into(), ..Default::default() };
        said.insert(format!("Stats.Query of {name}"), told(c.stats().query(ask).await));
    }
    say!("Stats.Query", c.stats().query(StatsRequest::default()));
    say!("Labels.Rules", c.labels().rules(RulesRequest {}));
    let rule = Rule {
        id: of.name.clone(),
        cwd: "/".into(),
        labels: HashMap::from([("a".into(), "b".into())]),
        everyone: true,
        ..Default::default()
    };
    say!("Labels.SetRule", c.labels().set_rule(SetRuleRequest { rule: Some(rule), dry_run: true }));
    say!("Labels.DeleteRule", c.labels().delete_rule(DeleteRuleRequest { id: of.name.clone() }));
    say!("Labels.Values", c.labels().values(ValuesRequest { label: of.label.clone() }));
    hear!("Notifications.Subscribe", c.notifications().subscribe(SubscribeRequest {}));
    let push = RegisterPushRequest { endpoint: "nothing".into(), unregister: false };
    say!("Notifications.RegisterPush", c.notifications().register_push(push));
    let push = RegisterPushRequest { endpoint: "http://127.0.0.1:1/up".into(), unregister: false };
    say!("Notifications.RegisterPush here", c.notifications().register_push(push));

    let mut a = c.admin();
    say!("Admin.People", a.people(PeopleRequest {}));
    say!("Admin.Onboard", a.onboard(OnboardRequest { name: of.person.clone(), role: "admin".into() }));
    say!("Admin.Offboard", a.offboard(OffboardRequest { name: of.person.clone() }));
    let invite = |kind| InviteRequest { kind: Some(kind), address: "http://hub:7700".into(), ..Default::default() };
    say!("Admin.Invite person", a.invite(invite(invite_request::Kind::Person(of.person.clone()))));
    say!("Admin.Invite", a.invite(invite(device(&of.person, "nobodys"))));
    let machine = invite_request::Machine { person: of.person.clone(), name: "nobodys".into(), replace: true };
    say!("Admin.Invite machine", a.invite(invite(invite_request::Kind::Machine(machine))));
    let kind = Some(device(&of.person, ""));
    say!(
        "Admin.Invite tailnet",
        a.invite(InviteRequest { kind, tailnet: true, address: "http://hub".into(), ..Default::default() })
    );
    let kind = app_of(&of.person, "nobodys", &of.node, &[&of.account]);
    say!("Admin.Invite app", a.invite(invite(kind)));
    say!("Admin.Apps", a.apps(AppsRequest {}));
    say!("Admin.SetGrant", a.set_grant(SetGrantRequest { id: of.id.clone(), grant: None }));
    say!("Admin.Invites", a.invites(InvitesRequest {}));
    say!("Admin.Withdraw", a.withdraw(WithdrawRequest { id: of.id.clone() }));
    say!("Admin.Credentials", a.credentials(CredentialsRequest {}));
    say!("Admin.RevokeCredential", a.revoke_credential(RevokeCredentialRequest { id: of.id.clone(), invited: true }));
    let add = AddAccountRequest { name: of.account.clone(), secret: "x".into(), ..Default::default() };
    say!("Admin.AddAccount", a.add_account(add));
    say!("Admin.RevokeAccount", a.revoke_account(RevokeAccountRequest { name: of.account.clone() }));
    say!("Admin.Policies", a.policies(PoliciesRequest {}));
    say!("Admin.SetPolicy", a.set_policy(SetPolicyRequest { id: of.name.clone(), text: String::new() }));
    say!("Admin.DeletePolicy", a.delete_policy(DeletePolicyRequest { id: of.name.clone() }));
    let one = |kind: &str, id: &str| Some(try_policy_request::Entity { r#type: kind.into(), id: id.into() });
    let try_ = TryPolicyRequest {
        principal: one("Client", &of.client),
        action: "ViewNode".into(),
        resource: one("Node", &of.node),
        ..Default::default()
    };
    say!("Admin.TryPolicy", a.try_policy(try_));
    say!("Admin.Refusals", a.refusals(RefusalsRequest::default()));
    say!("Admin.Activity", a.activity(ActivityRequest {}));
    said
}

/// Every call that the protos have is walked.
fn are_all(said: &Said) {
    for file in std::fs::read_dir("../proto/proto/saarthi/control/v2").unwrap() {
        let mut service = String::new();
        for line in std::fs::read_to_string(file.unwrap().path()).unwrap().lines() {
            if let Some(s) = line.strip_prefix("service ") {
                service = s.trim_end_matches(" {").into();
            } else if let Some(c) = line.trim_start().strip_prefix("rpc ") {
                let call = format!("{service}.{}", c.split_once('(').unwrap().0);
                assert!(said.keys().any(|k| k.split(' ').next() == Some(&call)), "{call} is not walked");
            }
        }
    }
}

fn nobodys() -> Of {
    let no = |s: &str| s.to_string();
    Of {
        session: no("s_000000000000000000000000"),
        node: no("nobodys"),
        account: no("nobodys"),
        request: no("nobodys"),
        client: no("nobodys"),
        person: no("nobodys"),
        id: no("nobodys"),
        name: no("nobodys"),
        cwd: no("/nobodys"),
        label: no("nobodys"),
    }
}

impl Hub_ {
    /// The owner's things, by the names and ids that an outsider could have heard.
    async fn owners(&self) -> Vec<Of> {
        let o = &self.owner;
        let node = o.nodes().await.unwrap().into_iter().find(|n| n.name == "kestrel").unwrap().id;
        let request = o.requests(Filter::default()).await.unwrap().remove(0).id;
        let quota = o
            .ask(ListQuotasRequest {}, |c, r| async move { c.quotas().list(r).await })
            .await
            .unwrap()
            .quotas
            .remove(0)
            .id;
        let of = Of {
            session: self.theirs.clone(),
            node: node.clone(),
            account: "osprey".into(),
            request,
            client: "heron".into(),
            person: "owner".into(),
            id: quota,
            name: "ruff".into(),
            cwd: self.dir.join("work/merlin").to_string_lossy().into_owned(),
            label: "tern".into(),
        };
        let invites = o.ask(InvitesRequest {}, |c, r| async move { c.admin().invites(r).await }).await.unwrap().invites;
        let credentials =
            o.ask(CredentialsRequest {}, |c, r| async move { c.admin().credentials(r).await }).await.unwrap();
        let invite = invites.into_iter().find(|i| i.name == "sanderling").unwrap().id;
        let credential = credentials.credentials.into_iter().find(|c| c.name == "avocet").unwrap().id;
        let app = apps(o).await.remove(0);
        vec![
            Of { id: app.id, ..of.clone() },
            Of { id: app.credential, ..of.clone() },
            Of { id: invite, node: "kestrel".into(), person: "bittern".into(), name: "stilt".into(), ..of.clone() },
            Of { id: credential, ..of.clone() },
            of,
        ]
    }
}

async fn apps(hub: &saarthi_client::Hub) -> Vec<App> {
    hub.ask(AppsRequest {}, |c, r| async move { c.admin().apps(r).await }).await.unwrap().apps
}

/// With every name of `of` as nobody's, so that two answers can be told apart by nothing else.
fn as_nobodys(text: &str, of: &Of) -> String {
    let no = nobodys();
    let mut names = [
        (&of.session, &no.session),
        (&of.cwd, &no.cwd),
        (&of.node, &no.node),
        (&of.account, &no.account),
        (&of.request, &no.request),
        (&of.client, &no.client),
        (&of.person, &no.person),
        (&of.id, &no.id),
        (&of.name, &no.name),
        (&of.label, &no.label),
    ];
    names.sort_by_key(|(name, _)| std::cmp::Reverse(name.len()));
    names.iter().fold(text.to_string(), |text, (name, no)| text.replace(*name, no))
}

/// What changes by itself of a member's own.
fn still(text: &str) -> String {
    let mut out = String::new();
    for line in text.lines() {
        let mut line = line.to_string();
        for field in ["last_seen_ms: ", "windows_ms: "] {
            let mut from = 0;
            while let Some(at) = line[from..].find(field).map(|at| from + at + field.len()) {
                let digits = line[at..].chars().take_while(char::is_ascii_digit).count();
                line.replace_range(at..at + digits, "0");
                from = at;
            }
        }
        out += &(line + "\n");
    }
    out
}

#[tokio::test(flavor = "multi_thread")]
async fn a_member_learns_nothing_of_others() {
    let h = Hub_::start().await;
    let ids: Vec<String> = {
        let of = h.owners().await;
        of.iter().flat_map(|o| [o.session.clone(), o.node.clone(), o.request.clone(), o.id.clone()]).collect()
    };
    let own = Of {
        session: h.own.clone(),
        node: "anabox".into(),
        account: "local".into(),
        client: "anas-phone".into(),
        person: "ana".into(),
        cwd: h.dir.join("ana/work/app").to_string_lossy().into_owned(),
        label: "mine".into(),
        ..nobodys()
    };
    let mut wrong = Vec::new();
    let look = |wrong: &mut Vec<String>, what: &str, call: &str, said: &str, given: &[&str]| {
        for word in THEIRS.iter().copied().chain(ids.iter().map(String::as_str)) {
            if said.contains(word) && !given.contains(&word) {
                wrong.push(format!("{what} {call}: {word:?} in {}", said.chars().take(600).collect::<String>()));
            }
        }
    };
    let mine = all(&h.ana, &own, false).await;
    are_all(&all(&h.ana, &nobodys(), true).await);
    for (call, said) in &mine {
        look(&mut wrong, "one's own", call, said, &["curlew"]);
    }
    let nothing = all(&h.ana, &nobodys(), true).await;
    for (n, of) in h.owners().await.iter().enumerate() {
        for (call, said) in all(&h.ana, of, true).await {
            let said = still(&as_nobodys(&said, of));
            look(&mut wrong, &format!("another's {n}"), &call, &said, &["curlew"]);
            // Of these she has more each time that she asks for one, and too many codes that are none.
            let hers = ["Admin.Invites", "Hub.Invited", "Hub.Redeem"].contains(&call.as_str());
            if !hers && said != still(&nothing[&call]) {
                wrong.push(format!("{call}: another's {n} is told from nobody's:\n   {said}   {}", nothing[&call]));
            }
        }
    }
    // The others go on, and nothing that she reads tells of it, nor is she told of any of it.
    let pushes = h.ana.calls().unwrap().notifications().subscribe(SubscribeRequest {}).await;
    let watches = tokio::spawn({
        let calls = saarthi_client::Client::connect(&format!("http://{}", h.addr), &h.phone).await.unwrap();
        async move { heard(calls.clone().watch(saarthi_client::control::WatchRequest::default()).await).await }
    });
    h.begins("curlew").await;
    let request = h.owner.requests(Filter::default()).await.unwrap().remove(0).id;
    h.owner.allow(&request).await.unwrap();
    // The owner's account is nearly used up.
    let usage = saarthi_proto::event::v1::HealthSample {
        metrics: [("usage.five_hour_pct", 96.0), ("usage.five_hour_resets_s", 4_000_000_000.0)]
            .map(|(name, value)| saarthi_proto::event::v1::Metric { name: name.into(), value })
            .to_vec(),
        ..Default::default()
    };
    h.nodes[0].sessions().outbox().health(usage).await;
    tokio::time::sleep(Duration::from_millis(300)).await;
    for (what, said) in [("pushes", heard(pushes).await), ("v1 watch", watches.await.unwrap())] {
        look(&mut wrong, "the others go on:", what, &said, &[]);
        if said.contains("kind") || said.contains("PendingClosed") {
            wrong.push(format!("{what}: {said}"));
        }
    }
    for (call, now) in all(&h.ana, &own, false).await {
        // Of her own machine, and with what she did herself in between: her invites, and codes that were none.
        let hers = ["Nodes.Health", "Nodes.Exec", "Nodes.Terminal", "Hub.Invited", "Hub.Redeem"];
        if hers.contains(&call.as_str()) || call.starts_with("Admin.Invite") {
            continue;
        }
        if still(&now) != still(&mine[&call]) {
            wrong.push(format!("{call} changed:\n   {}   {}", still(&mine[&call]), still(&now)));
        }
    }
    h.stop().await;
    assert!(wrong.is_empty(), "{} things:\n{}", wrong.len(), wrong.join("\n"));
}

/// Her machine is hers to do with as she likes, its node too: by what that says nothing is another's.
#[tokio::test(flavor = "multi_thread")]
async fn a_members_machine_speaks_for_its_own_alone() {
    use saarthi_proto::node::v2::{AccountRequest, SessionTranscriptRequest, node_service_client::NodeServiceClient};
    let h = Hub_::start().await;
    let mut node = NodeServiceClient::connect(format!("http://{}", h.addr)).await.unwrap();
    fn by<T>(token: &str, r: T) -> tonic::Request<T> {
        let mut r = tonic::Request::new(r);
        r.metadata_mut().insert("authorization", format!("Bearer {token}").parse().unwrap());
        r
    }
    let mut said = Vec::new();
    for name in ["osprey", "nobodys"] {
        let e = node.account(by(&h.node, AccountRequest { name: Some(name.into()) })).await.unwrap_err();
        said.push(failed(&e).replace(name, ""));
    }
    for id in [h.theirs.as_str(), "s_000000000000000000000000"] {
        let ask = SessionTranscriptRequest { session_id: id.into() };
        said.push(failed(&node.session_transcript(by(&h.node, ask)).await.map(drop).unwrap_err()));
    }
    assert_eq!((&said[0], &said[2]), (&said[1], &said[3]));

    // A session of hers that is said to run under the owner's account.
    let by_account = async || {
        let ask = StatsRequest { group_by: GroupBy::Account.into(), ..Default::default() };
        let all = h.owner.ask(ask, |c, r| async move { c.stats().query(r).await }).await.unwrap().groups;
        all.into_iter().map(|g| (g.key, g.sessions)).collect::<BTreeMap<_, _>>()
    };
    let before = by_account().await;
    let harness = h.owner.session(&h.own).get().await.unwrap().harness_session;
    h.nodes[1].sessions().set_account(&harness, "osprey").await;
    let mut own = h.ana.session(&h.own);
    own.send("again").await.unwrap();
    own.wait().await.unwrap();
    assert_eq!(h.owner.session(&h.own).get().await.unwrap().account, "local");
    assert_eq!(by_account().await, before);
    h.stop().await;
}

/// What a program may that ana lets act for her: its grant, and never more than she may herself on the day.
#[tokio::test(flavor = "multi_thread")]
async fn an_app_is_held_to_its_grant_and_to_its_owner() {
    let h = Hub_::start().await;
    let refused = |e: saarthi_client::Failure| match e {
        saarthi_client::Failure::Refused { .. } | saarthi_client::Failure::NotFound { .. } => e.to_string(),
        e => panic!("{e:?}"),
    };
    let make = async |kind| {
        let ask = InviteRequest { kind: Some(kind), address: "http://hub:7700".into(), ..Default::default() };
        h.ana.ask(ask, |c, r| async move { c.admin().invite(r).await }).await.map(drop)
    };
    // There is no grant of everything, and none of what is another's, which is not there for her.
    let none = make(app_of("ana", "notes", "", &[])).await.unwrap_err().to_string();
    let Some(invite_request::Kind::App(mut all)) = Some(app_of("ana", "notes", "x", &[])) else { unreachable!() };
    all.grant = Some(Grant::default());
    let all = make(invite_request::Kind::App(all)).await.unwrap_err().to_string();
    assert!(none.contains("no machine") && all.contains("no grant of everything"), "{none}\n{all}");
    for (another, nobodys) in [
        (app_of("ana", "notes", "kestrel", &[]), app_of("ana", "notes", "nobodys", &[])),
        (app_of("ana", "notes", "anabox", &["osprey"]), app_of("ana", "notes", "anabox", &["nobodys"])),
    ] {
        let said = [make(another).await, make(nobodys).await].map(|e| e.unwrap_err().to_string());
        assert_eq!(said[0].replace("kestrel", "nobodys").replace("osprey", "nobodys"), said[1]);
    }
    make(app_of("owner", "notes", "kestrel", &[])).await.unwrap_err();

    let hub = |token: &str| saarthi_client::Hub::at(&format!("http://{}", h.addr), Token::Text(token.into())).unwrap();
    let joined = async |accounts: &[&str]| {
        let token = joins(&h.ana, app_of("ana", "notes", "anabox", accounts)).await.1;
        let app = hub(&token);
        let you = app.hello().await.unwrap().you.unwrap();
        assert_eq!(you.person, "ana");
        (app, you.launcher)
    };
    let (app, launcher) = joined(&["anas"]).await;
    let on = || saarthi_client::On::node("anabox").dir(h.dir.join("ana/work/app").to_string_lossy());
    let mut s = app.start(on()).account("anas").prompt("notes").await.unwrap();
    s.wait().await.unwrap();
    // It has that one and none of hers; she has both, and it goes by its id.
    let list = async |hub: &saarthi_client::Hub| {
        let all =
            hub.ask(ListRequest::default(), |c, r| async move { c.sessions().list(r).await }).await.unwrap().found;
        let mut all: Vec<_> = all.into_iter().map(|f| f.session.unwrap()).map(|s| (s.id, s.launched_by)).collect();
        all.sort();
        all
    };
    let its = (s.id().to_string(), launcher.clone());
    assert_eq!(list(&app).await, std::slice::from_ref(&its));
    assert!(launcher.starts_with("app:notes.") && list(&h.ana).await.contains(&its) && list(&h.ana).await.len() == 2);
    // It answers what its session asks, and puts questions on it.
    s.send("ask it").await.unwrap();
    let _ = s.wait_or_asked().await.unwrap();
    let request = app.requests(Filter::default()).await.unwrap().remove(0).id;
    app.allow(&request).await.unwrap();
    s.wait().await.unwrap();
    let closed = h.ana.ask(EventsRequest { session: s.id().into(), ..Default::default() }, |c, r| async move {
        c.sessions().events(r).await
    });
    let mut events = closed.await.unwrap();
    let mut by = Vec::new();
    while let Some(e) = events.message().await.unwrap() {
        by.extend(e.facts.into_iter().filter_map(|f| match f.body {
            Some(saarthi_proto::event::v2::fact::Body::Closed(c)) => Some(c.by),
            _ => None,
        }));
    }
    assert_eq!(by, std::slice::from_ref(&launcher));
    let questions = vec![Question { text: "x?".into(), ..Default::default() }];
    let ask = AskRequest { session: s.id().into(), questions, timeout_s: Some(0), ..Default::default() };
    app.ask(ask, |c, r| async move { c.sessions().ask(r).await }).await.unwrap();

    // Not under the machine's own login, nor with what its grant does not say, nor a shell, nor a word that she types.
    refused(app.start(on()).account("local").await.map(drop).unwrap_err());
    refused(
        app.start(on())
            .account("anas")
            .bounds(Bounds { system_prompt: "x".into(), ..Default::default() })
            .await
            .map(drop)
            .unwrap_err(),
    );
    let c = app.calls().unwrap();
    let open = exec_up::Open { node: "anabox".into(), command: "true".into() };
    let up = ExecUp { body: Some(exec_up::Body::Open(open)) };
    let e = c.nodes().exec(tokio_stream::iter([up])).await.map(drop).unwrap_err();
    assert_eq!(e.code(), tonic::Code::PermissionDenied);
    let e = c.sessions().get_draft(GetDraftRequest::default()).await.map(drop).unwrap_err();
    assert_eq!(e.code(), tonic::Code::PermissionDenied);
    // Nor by what was there before there were apps.
    let id = launcher.strip_prefix("app:").unwrap().to_string();
    // Nobody changes its grant, or sees it, but she and an admin.
    let grant = |accounts: &[&str]| match app_of("ana", "notes", "anabox", accounts) {
        invite_request::Kind::App(a) => SetGrantRequest { id: id.clone(), grant: a.grant },
        _ => unreachable!(),
    };
    let set = |hub: &saarthi_client::Hub, r: SetGrantRequest| {
        let hub = hub.clone();
        async move { hub.ask(r, |c, r| async move { c.admin().set_grant(r).await }).await }
    };
    let e = set(&app, grant(&["anas"])).await.map(drop).unwrap_err();
    assert!(matches!(e, saarthi_client::Failure::NotFound { .. }), "{e:?}");
    // What is taken from it is gone from its next call on; what it began is its own still.
    set(&h.ana, grant(&[])).await.unwrap();
    refused(app.start(on()).account("anas").await.map(drop).unwrap_err());
    s.send("on").await.unwrap();
    s.wait().await.unwrap();
    set(&h.ana, grant(&["anas"])).await.unwrap();
    app.start(on()).account("anas").await.unwrap();
    // What she may not, it may not.
    let policy = async |text: &str| {
        let r = SetPolicyRequest { id: "day".into(), text: text.into() };
        h.owner.ask(r, |c, r| async move { c.admin().set_policy(r).await }).await.unwrap();
    };
    policy(r#"forbid (principal == Saarthi::Person::"ana", action == Saarthi::Action::"Spawn", resource);"#).await;
    let said = refused(app.start(on()).account("anas").await.map(drop).unwrap_err());
    assert!(said.contains("Spawn"), "{said}");
    policy(r#"forbid (principal == Saarthi::Client::"none", action, resource);"#).await;
    app.start(on()).account("anas").await.unwrap();

    // Revoked, it is over, and what it watched; another of its name has nothing of it.
    let mut watch = c.watch().watch(WatchRequest::default()).await.unwrap().into_inner();
    let it = apps(&h.ana).await.remove(0);
    assert_eq!((it.id.as_str(), it.person.as_str(), it.ended_ms), (id.as_str(), "ana", 0));
    let revoke = RevokeCredentialRequest { id: it.credential, invited: false };
    h.ana.ask(revoke, |c, r| async move { c.admin().revoke_credential(r).await }).await.unwrap();
    while let Ok(Some(_)) = watch.message().await {}
    assert!(app.nodes().await.is_err());
    let (other, now) = joined(&["anas"]).await;
    assert_ne!(now, launcher);
    assert_eq!(list(&other).await, []);
    let e = other.session(s.id()).get().await.map(drop).unwrap_err();
    assert!(matches!(e, saarthi_client::Failure::NotFound { .. }), "{e:?}");
    // With her it goes.
    other.start(on()).account("anas").await.unwrap();
    let off = OffboardRequest { name: "ana".into() };
    h.owner.ask(off, |c, r| async move { c.admin().offboard(r).await }).await.unwrap();
    assert!(other.nodes().await.is_err());
    let all = apps(&h.owner).await;
    assert_eq!(all.iter().filter(|a| a.person == "ana" && a.ended_ms > 0 && a.credential.is_empty()).count(), 2);
    h.stop().await;
}
