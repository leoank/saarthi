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
use saarthi_node::node::{Machine as Its, Node as Running, Options, Tuning};
use saarthi_proto::control::v2::*;
use saarthi_proto::event::v2::Question;
use saarthi_proto::failure::why;
use serde_json::{Value, json};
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
        claude: home.join("claude").to_string_lossy().into_owned(),
        spawn_roots: vec![home.join("work")],
        tuning: Tuning { shell: "/bin/sh".into(), transcript_poll: Duration::from_millis(20), ..Default::default() },
        machine: Some(Its {
            identity: Some(home.join("state/identity.toml")),
            claude_dir: home.join("claude-home"),
            registry_every: Duration::from_millis(100),
            wrapper_socket: home.join("wrap/node.sock"),
            terminal: true,
            ..Its::of(&home)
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
        let whom = Some(quota::Whom::Person("bittern".into()));
        let bitterns = Quota { whom, ..q.clone() };
        for q in [q, bitterns] {
            o.ask(SetQuotaRequest { quota: Some(q) }, |c, r| async move { c.quotas().set(r).await }).await.unwrap();
        }
        // Another member has it as well.
        this.shares("bittern", false).await;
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

    /// The owner shares their account with somebody, or no more.
    async fn shares(&self, person: &str, ends: bool) {
        let r = ShareAccountRequest { name: "osprey".into(), person: person.into(), ends };
        self.owner.ask(r, |c, r| async move { c.accounts().share(r).await }).await.unwrap();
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
    heard_from(r, "").await
}

/// What a watch says until it is ready, however long a busy machine takes over it, and in the moment after.
async fn watched(r: Result<Response<Streaming<Update>>, Status>) -> String {
    let said = heard_from(r, "Ready(Ready").await;
    assert!(said.contains("Ready(Ready") || said.contains("fails: "), "a watch that never was ready: {said}");
    said
}

/// What a stream says until `mark` is in it, and in the moment after.
async fn heard_from<T: std::fmt::Debug>(r: Result<Response<Streaming<T>>, Status>, mark: &str) -> String {
    let mut stream = match r {
        Ok(r) => r.into_inner(),
        Err(e) => return failed(&e),
    };
    let mut all = String::new();
    loop {
        let quiet = if all.contains(mark) { Duration::from_millis(250) } else { Duration::from_secs(30) };
        let Ok(next) = tokio::time::timeout(quiet, stream.message()).await else { return all };
        match next {
            Ok(Some(m)) => all += &format!("{m:?}\n"),
            Ok(None) => return all + "over",
            Err(e) => return all + &failed(&e),
        }
    }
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
    let labels = ["project", "job", "mcp"].map(String::from).to_vec();
    say!("Sessions.Count", x.count(CountRequest { labels, ..Default::default() }));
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
                watched(c.watch().watch(WatchRequest { filter: filter(f), ..Default::default() }).await).await,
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
    let output = TaskOutputRequest { session: s(), task: "b1".into(), ..Default::default() };
    say!("Sessions.TaskOutput", x.task_output(output));
    say!("Sessions.Tasks", x.tasks(TasksRequest { session: s() }));
    say!("Sessions.Commands", x.commands(CommandsRequest { session: s() }));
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

    said.insert("Watch.Watch".into(), watched(c.watch().watch(WatchRequest::default()).await).await);
    let known = vec![s()];
    let known = WatchRequest { known, since: "0".into(), ..Default::default() };
    said.insert("Watch.Watch known".into(), watched(c.watch().watch(known).await).await);

    let node = || of.node.clone();
    say!("Nodes.List", c.nodes().list(ListNodesRequest {}));
    say!("Nodes.Health", c.nodes().health(HealthRequest { node: node(), since_ms: 0 }));
    let awake = Some(set_node_request::Change::KeepAwake(false));
    say!("Nodes.Set", c.nodes().set(SetNodeRequest { node: node(), change: awake, ..Default::default() }));
    let usual = Some(set_node_request::Change::Account(of.account.clone()));
    say!(
        "Nodes.Set account",
        c.nodes().set(SetNodeRequest { node: "anabox".into(), change: usual, ..Default::default() })
    );
    let look = LookAtFolderRequest { node: node(), cwd: of.cwd.clone(), ..Default::default() };
    say!("Nodes.LookAtFolder", c.nodes().look_at_folder(look));
    let trust = TrustFolderRequest { node: node(), cwd: of.cwd.clone(), ..Default::default() };
    say!("Nodes.TrustFolder", c.nodes().trust_folder(trust));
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
    let (name, person) = (of.account.clone(), of.person.clone());
    say!("Accounts.Share", c.accounts().share(ShareAccountRequest { name, person, ends: false }));
    let of_account = ModelsRequest { account: of.account.clone(), ..Default::default() };
    say!("Accounts.Models", c.accounts().models(of_account));
    let of_node = ModelsRequest { node: of.node.clone(), harness: "claude-code".into(), ..Default::default() };
    say!("Accounts.Models by node", c.accounts().models(of_node));
    say!("Accounts.Models by session", c.accounts().models(ModelsRequest { session: s(), ..Default::default() }));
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
    // What a folder of hers has run is hers to trust, and to see.
    let folder = || h.dir.join("ana/work/app").to_string_lossy().into_owned();
    let look = LookAtFolderRequest { node: "anabox".into(), cwd: folder(), ..Default::default() };
    let shown = h.ana.ask(look.clone(), |c, r| async move { c.nodes().look_at_folder(r).await }).await.unwrap();
    let trust = TrustFolderRequest { node: "anabox".into(), cwd: folder(), seen: shown.seen, ..Default::default() };
    refused(app.ask(look, |c, r| async move { c.nodes().look_at_folder(r).await }).await.unwrap_err());
    refused(app.act(trust.clone(), |c, r| async move { c.nodes().trust_folder(r).await }).await.unwrap_err());
    h.ana.act(trust, |c, r| async move { c.nodes().trust_folder(r).await }).await.unwrap();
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
    // Its invite says what it was given.
    let id = launcher.strip_prefix("app:").unwrap().to_string();
    let all = h.ana.ask(InvitesRequest {}, |c, r| async move { c.admin().invites(r).await }).await.unwrap().invites;
    assert!(all.iter().any(|i| i.taken_as == id && i.grant.as_ref().is_some_and(|g| g.nodes == ["anabox"])));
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

/// What calls as a session does: its machine, with its own credential, for that session.
async fn as_session(addr: &str, credential: &str, session: &str) -> saarthi_client::Hub {
    use tower_service::Service;
    let hub = tonic::transport::Endpoint::from_shared(format!("http://{addr}")).unwrap().connect_lazy();
    let bearer: http::HeaderValue = format!("Bearer {credential}").parse().unwrap();
    let session: http::HeaderValue = session.parse().unwrap();
    let carry = move |mut r: axum::extract::Request| {
        let mut hub = hub.clone();
        r.headers_mut().insert("authorization", bearer.clone());
        r.headers_mut().insert("saarthi-session", session.clone());
        async move {
            std::future::poll_fn(|cx| hub.poll_ready(cx)).await.unwrap();
            hub.call(r.map(tonic::body::Body::new)).await.unwrap().map(axum::body::Body::new)
        }
    };
    let at = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}", at.local_addr().unwrap());
    tokio::spawn(async move { axum::serve(at, axum::Router::new().fallback(carry)).await.unwrap() });
    saarthi_client::Hub::at(&url, Token::Text("none".into())).unwrap()
}

/// The ids of the sessions that somebody has in a list, but for the ones that ended.
async fn listed(hub: &saarthi_client::Hub) -> Vec<String> {
    let r = ListRequest {
        filter: Some(Filter { life: Life::Live.into(), ..Default::default() }),
        limit: 200,
        ..Default::default()
    };
    let all = hub.ask(r, |c, r| async move { c.sessions().list(r).await }).await.unwrap().found;
    let mut all: Vec<_> = all.into_iter().map(|f| f.session.unwrap().id).collect();
    all.sort();
    all
}

/// The request that comes.
async fn asked(hub: &saarthi_client::Hub) -> OpenRequest {
    loop {
        if let Some(r) = hub.requests(Filter::default()).await.unwrap().pop() {
            return r;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

fn sorted(all: &[&str]) -> Vec<String> {
    let mut all: Vec<_> = all.iter().map(|s| s.to_string()).collect();
    all.sort();
    all
}

/// Nothing of these is told from what is nobody's, whatever is called.
async fn are_not_there(hub: &saarthi_client::Hub, others: Vec<Of>, words: &[&str]) {
    let nothing = all(hub, &nobodys(), true).await;
    are_all(&nothing);
    let mut wrong = Vec::new();
    for (n, of) in others.iter().enumerate() {
        for (call, said) in all(hub, of, true).await {
            let said = still(&as_nobodys(&said, of));
            let nobodys = still(&as_nobodys(&nothing[&call], of));
            if !["Hub.Invited", "Hub.Redeem"].contains(&call.as_str()) && said != nobodys {
                wrong.push(format!("{call}: another's {n} is told from nobody's:\n   {said}   {nobodys}"));
            }
            for word in words.iter().filter(|w| said.contains(**w)) {
                wrong.push(format!("{call}: another's {n}: {word:?} in {said}"));
            }
        }
    }
    assert!(wrong.is_empty(), "{} things:\n{}", wrong.len(), wrong.join("\n"));
}

/// Ana's own things, as of somebody that acts for her with less than she has.
impl Hub_ {
    async fn anas(&self) -> Of {
        let credentials =
            self.owner.ask(CredentialsRequest {}, |c, r| async move { c.admin().credentials(r).await }).await.unwrap();
        Of {
            session: self.own.clone(),
            account: "anas".into(),
            client: "anas-phone".into(),
            id: credentials.credentials.into_iter().find(|c| c.name == "anas-phone").unwrap().id,
            label: "mine".into(),
            ..nobodys()
        }
    }

    async fn asks<T>(
        &self,
        hub: &saarthi_client::Hub,
        call: impl AsyncFnOnce(saarthi_client::Calls) -> Result<Response<T>, Status>,
    ) -> Result<T, Status> {
        call(hub.calls().unwrap()).await.map(Response::into_inner)
    }

    fn there(&self, prompt: &str) -> StartRequest {
        StartRequest {
            cwd: self.dir.join("ana/work/app").to_string_lossy().into_owned(),
            prompt: prompt.into(),
            ..Default::default()
        }
    }

    async fn over(&self, id: &str) {
        self.ana.session(id).wait().await.unwrap();
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn an_app_learns_nothing_of_others_nor_of_its_owners_own() {
    let h = Hub_::start().await;
    let token = joins(&h.ana, app_of("ana", "notes", "anabox", &[])).await.1;
    let app = saarthi_client::Hub::at(&format!("http://{}", h.addr), Token::Text(token)).unwrap();
    let mut others = h.owners().await;
    others.push(h.anas().await);
    are_not_there(&app, others, &THEIRS[..17]).await;
    h.stop().await;
}

/// What an agent may that starts others: itself, what it started and what that did, and never more by their hand.
#[tokio::test(flavor = "multi_thread")]
async fn a_session_is_held_to_itself_and_to_what_it_started() {
    let h = Hub_::start().await;
    let denied = |r: Result<(), Status>| {
        let e = r.unwrap_err();
        assert!(matches!(e.code(), tonic::Code::PermissionDenied | tonic::Code::NotFound), "{e:?}");
        e.message().to_string()
    };
    let a_id = h.own.clone();
    let a = as_session(&h.addr, &h.node, &a_id).await;
    let you = a.hello().await.unwrap().you.unwrap();
    assert_eq!((you.launcher, you.person.as_str()), (format!("session:{a_id}"), "ana"));

    // By a machine's credential alone, and for a session of its that runs.
    let phone = as_session(&h.addr, &h.phone, &a_id).await.hello().await.map(drop).unwrap_err();
    assert!(phone.to_string().contains("a machine's to do"), "{phone}");
    let mut said = Vec::new();
    for (credential, id) in
        [("t-node", a_id.as_str()), (h.node.as_str(), h.theirs.as_str()), (h.node.as_str(), "s_none")]
    {
        let e = as_session(&h.addr, credential, id).await.hello().await.map(drop).unwrap_err();
        said.push(e.to_string());
    }
    assert!(said.iter().all(|s| *s == said[0] && s.contains("no session by this id runs")), "{said:?}");
    let bare = saarthi_client::Hub::at(&format!("http://{}", h.addr), Token::Text(h.node.clone())).unwrap();
    assert!(matches!(bare.nodes().await, Err(saarthi_client::Failure::Unauthenticated { .. })));

    // It starts another as it is itself.
    let start = async |by: &saarthi_client::Hub, r: StartRequest| {
        h.asks(by, async |c| c.sessions().start(r).await).await.map(|s| s.session)
    };
    let b_id = start(&a, h.there("one")).await.unwrap();
    h.over(&b_id).await;
    let (was, is) = (h.ana.session(&a_id).get().await.unwrap(), h.ana.session(&b_id).get().await.unwrap());
    assert_eq!(is.launched_by, format!("session:{a_id}"));
    assert_eq!((&is.node, &is.account, &is.profile, &is.mode), (&was.node, &was.account, &was.profile, &was.mode));
    // Whoever sees both is told what the first is called and who began their line; itself it knows by its id alone.
    let title = if was.title.is_empty() { "app".to_string() } else { was.title.clone() };
    assert_eq!((&is.launcher_title, &is.launched_first), (&title, &was.launched_by));
    assert_eq!((&*was.launcher_title, &was.launched_first), ("", &was.launched_by));
    let itself = as_session(&h.addr, &h.node, &b_id).await.session(&b_id).get().await.unwrap();
    assert_eq!((&*itself.launcher_title, &itself.launched_first), ("", &is.launched_by));
    // And in nothing else than it is.
    let bounds = |f: fn(&mut Bounds)| {
        let mut b = Bounds::default();
        f(&mut b);
        Some(b)
    };
    let env = HashMap::from([("A".to_string(), "b".to_string())]);
    for (what, r) in [
        ("mode", StartRequest { mode: "acceptEdits".into(), ..h.there("no") }),
        ("account", StartRequest { account: "anas".into(), ..h.there("no") }),
        ("profile", StartRequest { profile: "box".into(), ..h.there("no") }),
        ("machine", StartRequest { node: "kestrel".into(), ..h.there("no") }),
        ("tools", StartRequest { bounds: bounds(|b| b.allowed_tools = vec!["Bash".into()]), ..h.there("no") }),
        ("lent", StartRequest { extras: Some(Extras { env, ..Default::default() }), ..h.there("no") }),
    ] {
        let said = start(&a, r).await;
        assert!(said.is_err(), "{what}: {said:?}");
        denied(said.map(drop));
    }
    assert_eq!(listed(&a).await, sorted(&[&a_id, &b_id]));

    // What it forbids it hands down.
    let held = bounds(|b| (b.system_prompt, b.disallowed_tools) = ("be brief".into(), vec!["WebFetch".into()]));
    let c_id =
        start(&a, StartRequest { bounds: held.clone(), account: "local".into(), ..h.there("two") }).await.unwrap();
    h.over(&c_id).await;
    let c = as_session(&h.addr, &h.node, &c_id).await;
    let more = bounds(|b| b.disallowed_tools = vec!["WebSearch".into()]);
    let d_id = start(&c, StartRequest { bounds: more, ..h.there("three") }).await.unwrap();
    h.over(&d_id).await;
    let of_d = h.ana.session(&d_id).get().await.unwrap();
    assert_eq!((&of_d.launched_by, &of_d.launched_first), (&format!("session:{c_id}"), &was.launched_by), "two up");
    let of_d = of_d.bounds.unwrap();
    assert_eq!((of_d.system_prompt.as_str(), of_d.disallowed_tools.len()), ("be brief", 2), "{of_d:?}");

    // The mode is the one that it is in now, by the word that a start takes.
    let harness = h.ana.session(&b_id).get().await.unwrap().harness_session;
    let b = as_session(&h.addr, &h.node, &b_id).await;
    for (is, starts) in [("plan", "plan"), ("default", "manual")] {
        h.nodes[1].sessions().set_permission_mode(&harness, is).await;
        common::until(&h.ana.session(&b_id), |s| s.mode == is).await;
        let id = start(&b, h.there("in a mode")).await.unwrap();
        h.over(&id).await;
        let log = std::fs::read_to_string(h.dir.join("ana/log")).unwrap();
        let line = log.lines().rfind(|l| l.starts_with("started ")).unwrap().to_string();
        assert!(line.contains(&format!("--permission-mode {starts}")), "{line}");
        denied(start(&b, StartRequest { mode: "auto".into(), ..h.there("no") }).await.map(drop));
        h.asks(&b, async |c| c.sessions().kill(KillRequest { session: id.clone() }).await).await.unwrap();
        common::until(&h.ana.session(&id), |s| s.state() == State::Ended).await;
    }

    // One that only plans reaches no further by one that does more: that it stops and reads, and gives it no work.
    let below = start(&b, h.there("at work")).await.unwrap();
    h.over(&below).await;
    h.nodes[1].sessions().set_permission_mode(&harness, "plan").await;
    common::until(&h.ana.session(&b_id), |s| s.mode == "plan").await;
    let give = |id: &str| SendRequest { session: id.into(), text: "do it".into(), ..Default::default() };
    denied(h.asks(&b, async |c| c.sessions().send(give(&below)).await).await.map(drop));
    let breaks = SendRequest { when: When::Interrupt.into(), ..give(&below) };
    denied(h.asks(&b, async |c| c.sessions().send(breaks).await).await.map(drop));
    let can = b.session(&below).get().await.unwrap().can;
    assert!(!can.contains(&Act::Send.into()) && can.contains(&Act::Kill.into()), "{can:?}");
    let its = h.ana.session(&below).get().await.unwrap().harness_session;
    h.nodes[1].sessions().set_permission_mode(&its, "plan").await;
    common::until(&h.ana.session(&below), |s| s.mode == "plan").await;
    h.asks(&b, async |c| c.sessions().send(give(&below)).await).await.unwrap();
    h.over(&below).await;
    h.nodes[1].sessions().set_permission_mode(&its, "auto").await;
    common::until(&h.ana.session(&below), |s| s.mode == "auto").await;
    h.asks(&b, async |c| c.sessions().kill(KillRequest { session: below.clone() }).await).await.unwrap();
    common::until(&h.ana.session(&below), |s| s.state() == State::Ended).await;
    let on = ResumeRequest { session: below.clone(), ..Default::default() };
    denied(h.asks(&b, async |c| c.sessions().resume(on).await).await.map(drop));

    // Each has itself and what is below it, and none above or beside it.
    assert_eq!(listed(&a).await, sorted(&[&a_id, &b_id, &c_id, &d_id]));
    assert_eq!(listed(&c).await, sorted(&[&c_id, &d_id]));
    let own = Filter { launched_by: "me".into(), ..Default::default() };
    let own =
        h.asks(&a, async |c| c.sessions().list(ListRequest { filter: Some(own), ..Default::default() }).await).await;
    assert_eq!(own.unwrap().found.len(), 2);
    let beside = Of { session: b_id.clone(), ..h.anas().await };
    let above = Of { session: a_id.clone(), ..h.anas().await };
    let mut others = h.owners().await;
    others.extend([beside, above]);
    are_not_there(&c, others, &THEIRS[..17]).await;

    // It steers those below it, and itself not.
    let send = async |by: &saarthi_client::Hub, id: &str, text: &str| {
        let r = SendRequest { session: id.into(), text: text.into(), ..Default::default() };
        h.asks(by, async |c| c.sessions().send(r).await).await.map(drop)
    };
    let said = denied(send(&a, &a_id, "to itself").await);
    assert!(said.contains("steers those alone"), "{said}");
    denied(h.asks(&a, async |c| c.sessions().kill(KillRequest { session: a_id.clone() }).await).await.map(drop));
    let labels = |id: &str| SetLabelsRequest {
        sessions: vec![id.into()],
        set: HashMap::from([("step".into(), "2".into())]),
        ..Default::default()
    };
    for id in [&a_id, &d_id] {
        h.asks(&a, async |c| c.sessions().set_labels(labels(id)).await).await.unwrap();
    }
    // But none that a quota goes by: it would leave its own for another's, or for none.
    let whom = Some(quota::Whom::Label(quota::OfLabel { key: "mine".into(), value: Some("yes".into()) }));
    let day = quota::Period::Day.into();
    let q = Quota { account: "anas".into(), whom, period: day, most: 1e9, ..Default::default() };
    h.asks(&h.owner, async |c| c.quotas().set(SetQuotaRequest { quota: Some(q) }).await).await.unwrap();
    let mine = |value: &str| HashMap::from([("mine".to_string(), value.to_string())]);
    for id in [&a_id, &d_id] {
        for (set, remove) in [(mine("no"), vec![]), (HashMap::new(), vec!["mine".to_string()])] {
            // That one has none of it, so taking it off changes nothing.
            let changes = id == &a_id || remove.is_empty();
            let r = SetLabelsRequest { sessions: vec![id.clone()], set, remove };
            let said = h.asks(&a, async |c| c.sessions().set_labels(r).await).await.map(drop);
            assert_eq!(said.is_err(), changes, "{said:?}");
            if changes {
                assert!(denied(said).contains("the label mine"));
            }
        }
    }
    let same = SetLabelsRequest { sessions: vec![a_id.clone()], set: mine("yes"), ..Default::default() };
    h.asks(&a, async |c| c.sessions().set_labels(same).await).await.unwrap();
    assert!(denied(start(&a, StartRequest { labels: mine("no"), ..h.there("no") }).await.map(drop)).contains("mine"));
    let id = start(&a, h.there("filed")).await.unwrap();
    h.over(&id).await;
    assert_eq!(h.ana.session(&id).get().await.unwrap().labels["mine"].value, "yes");
    h.asks(&a, async |c| c.sessions().kill(KillRequest { session: id.clone() }).await).await.unwrap();
    common::until(&h.ana.session(&id), |s| s.state() == State::Ended).await;
    let other = SetLabelsRequest { sessions: vec![a_id.clone()], set: mine("no"), ..Default::default() };
    h.asks(&h.ana, async |c| c.sessions().set_labels(other).await).await.unwrap();

    // Nobody's request is its to answer, neither its own nor of one below it. What a person typed stays.
    let typed = SetDraftRequest { session: d_id.clone(), text: "half a tho".into() };
    h.asks(&h.ana, async |c| c.sessions().set_draft(typed).await).await.unwrap();
    send(&a, &d_id, "ask it").await.unwrap();
    let request = asked(&h.ana).await.id;
    let left = h.asks(&h.ana, async |c| c.sessions().get_draft(GetDraftRequest { session: d_id.clone() }).await).await;
    assert_eq!(left.unwrap().text, "half a tho");
    let d = as_session(&h.addr, &h.node, &d_id).await;
    for by in [&a, &c, &d] {
        let seen = by.requests(Filter::default()).await.unwrap();
        assert!(seen.len() == 1 && !seen[0].can_resolve, "{seen:?}");
        for decision in [resolve_request::Decision::Allow(Allow {}), resolve_request::Decision::Deny(Deny::default())] {
            let which = Some(resolve_request::Which::Request(request.clone()));
            let r = ResolveRequest { which, decision: Some(decision) };
            denied(h.asks(by, async |c| c.requests().resolve(r).await).await.map(drop));
        }
    }
    h.ana.allow(&request).await.unwrap();
    h.over(&d_id).await;
    // Nor how those below it go on: their mode, model and account; nor is one deleted.
    let s = || d_id.clone();
    let x = a.calls().unwrap();
    denied(x.sessions().set_mode(SetModeRequest { session: s(), mode: "auto".into() }).await.map(drop));
    let model = SetModelRequest { session: s(), model: "opus".into(), ..Default::default() };
    denied(x.sessions().set_model(model).await.map(drop));
    denied(x.sessions().set_account(SetAccountRequest { session: s(), account: "local".into() }).await.map(drop));
    let mut open = d.calls().unwrap().watch().watch(WatchRequest::default()).await.unwrap().into_inner();
    open.message().await.unwrap();
    h.asks(&a, async |c| c.sessions().kill(KillRequest { session: s() }).await).await.unwrap();
    common::until(&h.ana.session(&d_id), |s| s.state() == State::Ended).await;
    let over = async { while let Ok(Some(_)) = open.message().await {} };
    tokio::time::timeout(Duration::from_secs(20), over).await.unwrap();
    denied(x.sessions().delete(DeleteRequest { session: s() }).await.map(drop));
    // One that ended calls no more, and what it had open is over.
    let gone = as_session(&h.addr, &h.node, &d_id).await;
    assert!(gone.nodes().await.is_err());
    // It goes on with one below it, which is as it was; and forks itself.
    let on = ResumeRequest { session: s(), prompt: "again".into(), ..Default::default() };
    h.asks(&a, async |c| c.sessions().resume(on).await).await.unwrap();
    h.over(&d_id).await;
    let now = h.ana.session(&d_id).get().await.unwrap();
    assert_eq!((now.launched_by, now.bounds), (format!("session:{c_id}"), Some(of_d)));
    // Also when that does less by now than itself, and not when it asks for less.
    for (mode, may) in [("plan", true), ("acceptEdits", false)] {
        let its = h.ana.session(&d_id).get().await.unwrap().harness_session;
        h.nodes[1].sessions().set_permission_mode(&its, mode).await;
        common::until(&h.ana.session(&d_id), |s| s.mode == mode).await;
        h.asks(&a, async |c| c.sessions().kill(KillRequest { session: s() }).await).await.unwrap();
        common::until(&h.ana.session(&d_id), |s| s.state() == State::Ended).await;
        let on = || ResumeRequest { session: s(), prompt: "again".into(), ..Default::default() };
        let went = h.asks(&a, async |c| c.sessions().resume(on()).await).await.map(drop);
        assert_eq!(went.is_ok(), may, "{mode}: {went:?}");
        if !may {
            let said = denied(went);
            assert!(said.contains("in `acceptEdits`") && said.contains("the person can go on"), "{said}");
            h.asks(&h.ana, async |c| c.sessions().resume(on()).await).await.unwrap();
        }
        h.over(&d_id).await;
    }
    let from = Some(From { session: a_id.clone(), ..Default::default() });
    let f_id = start(&a, StartRequest { from, ..h.there("a fork") }).await.unwrap();
    h.over(&f_id).await;
    assert_eq!(h.ana.session(&f_id).get().await.unwrap().launched_by, format!("session:{a_id}"));

    // Three deep and no deeper.
    let e_id = start(&d, h.there("deep")).await.unwrap();
    h.over(&e_id).await;
    let e = as_session(&h.addr, &h.node, &e_id).await;
    let said = denied(start(&e, h.there("too deep")).await.map(drop));
    assert!(said.contains("this one would be 4 deep") && said.contains("leave those out"), "{said}");
    // And eight that live, whoever of them starts them, and however many at once.
    let live = listed(&a).await.len() - 1;
    let mut many = tokio::task::JoinSet::new();
    for by in [&a, &b, &c, &d].into_iter().cycle().take(10) {
        let (by, r) = (by.clone(), h.there("many"));
        many.spawn(async move { by.ask(r, |c, r| async move { c.sessions().start(r).await }).await.is_ok() });
    }
    assert_eq!(many.join_all().await.into_iter().filter(|ok| *ok).count(), 8 - live);
    assert_eq!(listed(&a).await.len(), 9);
    let said = denied(start(&a, h.there("one more")).await.map(drop));
    assert!(said.contains("8 live now, and this one would be 1 deep") && said.contains("saarthi kill"), "{said}");
    // One that ended makes room, for a new one or for itself.
    h.asks(&a, async |c| c.sessions().kill(KillRequest { session: e_id.clone() }).await).await.unwrap();
    common::until(&h.ana.session(&e_id), |s| s.state() == State::Ended).await;
    start(&a, h.there("in its place")).await.unwrap();
    let on = || ResumeRequest { session: e_id.clone(), ..Default::default() };
    denied(h.asks(&a, async |c| c.sessions().resume(on()).await).await.map(drop));
    // A person is held to none of that.
    h.asks(&h.ana, async |c| c.sessions().resume(on()).await).await.unwrap();

    // It knows its machine's name and no more of it, and nothing of accounts.
    let nodes = a.nodes().await.unwrap();
    assert_eq!((nodes.len(), nodes[0].name.as_str(), nodes[0].version.as_str()), (1, "anabox", ""));
    assert!(x.accounts().list(ListAccountsRequest {}).await.unwrap().into_inner().accounts.is_empty());

    // With its person it goes, though its machine is there still and it runs on.
    let mut watch = x.watch().watch(WatchRequest::default()).await.unwrap().into_inner();
    let off = OffboardRequest { name: "ana".into() };
    h.owner.ask(off, |c, r| async move { c.admin().offboard(r).await }).await.unwrap();
    tokio::time::timeout(Duration::from_secs(20), async { while let Ok(Some(_)) = watch.message().await {} })
        .await
        .unwrap();
    assert!(a.nodes().await.is_err());
    h.stop().await;
}

/// A session of an app's is held to the app as well: to its grant, and to its being there.
#[tokio::test(flavor = "multi_thread")]
async fn what_an_apps_session_starts_is_the_apps_too() {
    let h = Hub_::start().await;
    let token = joins(&h.ana, app_of("ana", "notes", "anabox", &["anas"])).await.1;
    let app = saarthi_client::Hub::at(&format!("http://{}", h.addr), Token::Text(token)).unwrap();
    let start = async |by: &saarthi_client::Hub, r: StartRequest| {
        h.asks(by, async |c| c.sessions().start(r).await).await.map(|s| s.session)
    };
    let first = start(&app, StartRequest { node: "anabox".into(), account: "anas".into(), ..h.there("one") }).await;
    let first = first.unwrap();
    h.over(&first).await;
    let its = as_session(&h.addr, &h.node, &first).await;
    let second = start(&its, h.there("two")).await.unwrap();
    h.over(&second).await;
    // The app has both, answers for both and asks on both; ana has them too.
    assert_eq!(listed(&app).await, sorted(&[&first, &second]));
    assert!(listed(&h.ana).await.contains(&second));
    app.session(&second).send("ask it").await.unwrap();
    let request = asked(&app).await;
    assert!(request.can_resolve);
    app.allow(&request.id).await.unwrap();
    let questions = vec![Question { text: "x?".into(), ..Default::default() }];
    let ask = AskRequest { session: second.clone(), questions, timeout_s: Some(0), ..Default::default() };
    h.asks(&app, async |c| c.sessions().ask(ask).await).await.unwrap();
    // The prompt that the app may not add its session may not either.
    let bounds = Some(Bounds { system_prompt: "x".into(), ..Default::default() });
    let e = start(&its, StartRequest { bounds, ..h.there("no") }).await.unwrap_err();
    assert_eq!(e.code(), tonic::Code::PermissionDenied, "{e:?}");
    // Nor what is taken from it.
    let id = apps(&h.ana).await.remove(0);
    let grant = Some(Grant { accounts: Vec::new(), ..id.grant.unwrap() });
    let r = SetGrantRequest { id: id.id.clone(), grant };
    h.asks(&h.ana, async |c| c.admin().set_grant(r).await).await.unwrap();
    assert_eq!(start(&its, h.there("no")).await.unwrap_err().code(), tonic::Code::PermissionDenied);
    assert_eq!(listed(&its).await, sorted(&[&first, &second]));
    // With it they are over.
    let r = RevokeCredentialRequest { id: id.credential, invited: false };
    h.asks(&h.ana, async |c| c.admin().revoke_credential(r).await).await.unwrap();
    assert_eq!(listed(&its).await, Vec::<String>::new());
    assert_eq!(h.ana.session(&second).get().await.unwrap().launched_by, format!("session:{first}"));
    h.stop().await;
}

/// A session runs on at a machine that is there still, for somebody who may less by now, and then nothing.
#[tokio::test(flavor = "multi_thread")]
async fn a_session_may_no_more_than_whom_it_is_for() {
    let h = Hub_::start().await;
    let r = OnboardRequest { name: "bea".into(), role: "admin".into() };
    h.asks(&h.owner, async |c| c.admin().onboard(r).await).await.unwrap();
    let token = joins(&h.owner, device("bea", "beas-phone")).await.1;
    let bea = saarthi_client::Hub::at(&format!("http://{}", h.addr), Token::Text(token)).unwrap();
    let on = saarthi_client::On::node("kestrel").dir(h.dir.join("work/merlin").to_string_lossy());
    let mut hers = bea.start(on).account("osprey").prompt("one").await.unwrap();
    hers.wait().await.unwrap();
    let it = as_session(&h.addr, "t-node", hers.id()).await;
    let start = async || {
        let cwd = h.dir.join("work/merlin").to_string_lossy().into_owned();
        h.asks(&it, async |c| c.sessions().start(StartRequest { cwd, ..Default::default() }).await).await
    };
    start().await.unwrap();
    let text = r#"forbid (principal == Saarthi::Person::"bea", action == Saarthi::Action::"Spawn", resource);"#.into();
    let r = SetPolicyRequest { id: "day".into(), text };
    h.asks(&h.owner, async |c| c.admin().set_policy(r).await).await.unwrap();
    let e = start().await.map(drop).unwrap_err();
    assert!(matches!(why(&e), Some(saarthi_proto::control::v2::failure::Why::Refused(r)) if r.reason.contains("bea")));

    let mut events = it.calls().unwrap().sessions();
    let r = EventsRequest { session: hers.id().into(), follow: true, ..Default::default() };
    let mut events = events.events(r).await.unwrap().into_inner();
    events.message().await.unwrap();
    let off = OffboardRequest { name: "bea".into() };
    h.asks(&h.owner, async |c| c.admin().offboard(off).await).await.unwrap();
    let over = async { while let Ok(Some(_)) = events.message().await {} };
    tokio::time::timeout(Duration::from_secs(20), over).await.unwrap();
    assert!(it.nodes().await.unwrap().is_empty() && listed(&it).await.is_empty());
    assert!(h.owner.session(hers.id()).get().await.unwrap().ended_ms == 0, "it runs on");
    h.stop().await;
}

/// What is done as the person themselves is taken from them alone (ADR-0120): not from an admin, who may prompt everybody's
/// sessions, nor from an agent for one that it started.
#[tokio::test(flavor = "multi_thread")]
async fn a_prompt_that_acts_as_the_person_is_taken_from_the_person_alone() {
    use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
    let h = Hub_::start().await;
    let send = async |by: &saarthi_client::Hub, id: &str, text: &str, when: When| {
        let r = SendRequest { session: id.into(), text: text.into(), when: when.into(), ..Default::default() };
        h.asks(by, async |c| c.sessions().send(r).await).await.map(drop)
    };
    let hers = |e: Status| {
        assert!(matches!(why(&e), Some(failure::Why::Refused(r)) if r.action == "ActAsPerson"), "{e:?}");
        assert!(e.message().contains("only ana may send it"), "{e:?}");
    };
    use When::{Interrupt, Queued, Unspecified as Now};

    // Headless.
    for (text, when) in [("/config verbose=true", Now), ("/settings verbose=true", Queued), ("/config", Interrupt)] {
        hers(send(&h.owner, &h.own, text, when).await.unwrap_err());
    }
    for (by, text) in [(&h.owner, "!ls"), (&h.owner, "/etc/hosts is wrong"), (&h.ana, "/config verbose=true")] {
        send(by, &h.own, text, Now).await.unwrap();
        h.over(&h.own).await;
    }
    let a = as_session(&h.addr, &h.node, &h.own).await;
    let below = h.asks(&a, async |c| c.sessions().start(h.there("one")).await).await.unwrap().session;
    h.over(&below).await;
    send(&a, &below, "go on", Now).await.unwrap();
    h.over(&below).await;
    hers(send(&a, &below, "/config verbose=true", Now).await.unwrap_err());
    let e = h.asks(&a, async |c| c.sessions().start(h.there("/config verbose=true")).await).await.unwrap_err();
    assert!(e.message().contains("`/config` writes the settings"), "{e:?}");
    assert!(e.message().contains("so no session begins with it"), "{e:?}");
    // A project's own command by a name that does nothing without a terminal is a prompt, for whoever sends it or begins with it.
    let names = h.asks(&a, async |c| c.sessions().start(h.there("/changelog for 1.2")).await).await.unwrap().session;
    h.over(&names).await;
    send(&a, &names, "/debug the failing test", Now).await.unwrap();
    h.over(&names).await;
    hers(send(&a, &names, "/insights", Now).await.unwrap_err());
    h.ana.session(&below).kill().await.unwrap();
    while h.ana.session(&below).get().await.unwrap().ended_ms == 0 {
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    let resume = ResumeRequest { session: below.clone(), prompt: "/config verbose=true".into(), ..Default::default() };
    hers(h.asks(&h.owner, async |c| c.sessions().resume(resume).await).await.unwrap_err());

    // At a terminal of hers, under `saarthi run`.
    let home = h.dir.join("ana");
    let me = std::process::id();
    let mut wrapper = tokio::net::UnixStream::connect(home.join("wrap/node.sock")).await.unwrap();
    wrapper.write_all(format!("{}\n", json!({"type": "hello", "pid": me})).as_bytes()).await.unwrap();
    std::fs::create_dir_all(home.join("claude-home/sessions")).unwrap();
    let id = "11111111-0000-4000-8000-000000000001";
    let entry = json!({"pid": me, "sessionId": id, "cwd": home.join("work/app"), "startedAt": 1, "status": "idle", "kind": "interactive"});
    std::fs::write(home.join(format!("claude-home/sessions/{me}.json")), entry.to_string()).unwrap();
    let typed = async {
        loop {
            let all = h.asks(&h.ana, async |c| c.sessions().list(ListRequest::default()).await).await.unwrap();
            if let Some(s) = all.found.into_iter().filter_map(|f| f.session).find(|s| s.origin() == Origin::Wrapped) {
                break s.id;
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    };
    let typed = tokio::time::timeout(Duration::from_secs(20), typed).await.unwrap();
    for text in [
        "!ls",
        "\t!ls",
        "/config verbose=true",
        "/conf",
        "/logout",
        "/logo",
        "/export out.txt",
        "/slack",
        "\u{feff}/config verbose=true",
    ] {
        hers(send(&h.owner, &typed, text, Now).await.unwrap_err());
    }
    let e = send(&h.ana, &typed, "abc\x15/plan", Now).await.unwrap_err();
    assert!(e.message().contains("control character"), "{e:?}");
    send(&h.owner, &typed, "what does ! do?", Now).await.unwrap();
    send(&h.ana, &typed, "!ls", Now).await.unwrap();
    let mut lines = BufReader::new(wrapper).lines();
    let mut came = Vec::new();
    while came.len() < 2 {
        let line = tokio::time::timeout(Duration::from_secs(10), lines.next_line()).await.unwrap().unwrap().unwrap();
        came.extend(serde_json::from_str::<Value>(&line).unwrap()["text"].as_str().map(str::to_string));
    }
    assert_eq!(came, ["what does ! do?", "!ls"]);

    // An admin who is to have it is given it by name.
    let text = r#"permit (principal == Saarthi::Person::"owner", action == Saarthi::Action::"ActAsPerson", resource);"#;
    let text = text.replace("principal ==", "principal in");
    let r = SetPolicyRequest { id: "for-ana".into(), text };
    h.asks(&h.owner, async |c| c.admin().set_policy(r).await).await.unwrap();
    send(&h.owner, &h.own, "/config verbose=true", Now).await.unwrap();

    // Its keys the hub refuses itself: a node of before 0.33 would type them.
    let mut h = h;
    h.nodes.pop().unwrap().stop().await;
    let r = SendRequest { session: typed, text: "abc\x15/plan".into(), ..Default::default() };
    let e = h.asks(&h.ana, async |c| c.sessions().send(r).await).await.unwrap_err();
    assert!(e.message().contains("control character"), "{e:?}");
    h.stop().await;
}

/// Who has the owner's account shared with them sees that it is there, whose, and how full, and the quotas that hold them. Of
/// what else is done under it they learn nothing: not by whom, not in what, not what others are given of it.
/// Labels and rules between an admin and a member (ADR-0117).
#[tokio::test(flavor = "multi_thread")]
async fn a_member_files_their_own_sessions_and_sees_no_rule_of_others() {
    let h = Hub_::start().await;
    let set = async |by: &saarthi_client::Hub, rule: Rule| {
        h.asks(by, async |c| c.labels().set_rule(SetRuleRequest { rule: Some(rule), dry_run: false }).await).await
    };
    let shows = async |by: &saarthi_client::Hub, key: &str| {
        let l = by.session(&h.own).get().await.unwrap().labels.remove(key).unwrap_or_default();
        (l.value.clone(), l.set(), l.by)
    };
    let rules = async |by: &saarthi_client::Hub| {
        let all = h.asks(by, async |c| c.labels().rules(RulesRequest {}).await).await.unwrap().rules;
        all.into_iter().map(|r| (r.id, r.person)).collect::<Vec<_>>()
    };
    let project = |v: &str| HashMap::from([("project".to_string(), v.to_string())]);
    let dir = h.dir.join("ana/work").to_string_lossy().into_owned();
    let everybodys =
        Rule { id: "dunlin".into(), cwd: dir.clone(), labels: project("all"), everyone: true, ..Default::default() };
    assert_eq!(set(&h.owner, everybodys.clone()).await.unwrap().filed, 1);
    assert_eq!(shows(&h.owner, "project").await, ("all".into(), Setter::Rule, "dunlin".into()));
    assert_eq!(shows(&h.ana, "project").await, ("all".into(), Setter::Rule, String::new()));
    assert_eq!(shows(&h.ana, "mine").await, ("yes".into(), Setter::Person, "client:anas-phone".into()));
    assert!(rules(&h.ana).await.is_empty());

    // Of her own she makes one, by the same id, that nobody else's sessions go by.
    let hers = Rule { labels: project("hers"), everyone: false, ..everybodys.clone() };
    assert_eq!(set(&h.ana, hers.clone()).await.unwrap().filed, 1);
    assert_eq!(rules(&h.ana).await, [("dunlin".into(), "ana".into())]);
    assert_eq!(shows(&h.ana, "project").await, ("hers".into(), Setter::Rule, "dunlin".into()));
    let all = Rule { cwd: h.dir.to_string_lossy().into_owned(), id: "wide".into(), ..hers.clone() };
    assert_eq!(set(&h.ana, all).await.unwrap().filed, 0);
    assert!(!h.owner.session(&h.theirs).get().await.unwrap().labels.contains_key("project"));
    let refused = |r: Result<SetRuleResponse, Status>| r.unwrap_err().code();
    assert_eq!(refused(set(&h.ana, everybodys.clone()).await), tonic::Code::PermissionDenied);
    let everybodys_too = everybodys;
    for person in ["owner", "bittern", "nobodys"] {
        let of = Rule { person: person.into(), ..hers.clone() };
        assert_eq!(refused(set(&h.ana, of).await), tonic::Code::PermissionDenied, "{person}");
    }
    // A session has no rules to make, for itself or others.
    let session = as_session(&h.addr, &h.node, &h.own).await;
    assert_eq!(refused(set(&session, hers).await), tonic::Code::PermissionDenied);

    let label = |v: &str| SetLabelsRequest { sessions: vec![h.own.clone()], set: project(v), remove: vec![] };
    h.asks(&h.owner, async |c| c.sessions().set_labels(label("his")).await).await.unwrap();
    assert_eq!(shows(&h.owner, "project").await, ("his".into(), Setter::Person, "client:heron".into()));
    assert_eq!(shows(&h.ana, "project").await, ("his".into(), Setter::Person, "person:owner".into()));

    // One that an admin makes for her labels her sessions and is not hers to change: she sees it, and by whom it is.
    let for_her = Rule { id: "admins".into(), person: "ana".into(), everyone: false, ..everybodys_too };
    set(&h.owner, for_her.clone()).await.unwrap();
    let seen = h.asks(&h.ana, async |c| c.labels().rules(RulesRequest {}).await).await.unwrap().rules;
    let of = |id: &str| seen.iter().find(|r| r.id == id).unwrap().set_by.clone();
    assert_eq!((of("admins"), of("wide")), ("owner".into(), "anas-phone".into()));
    let gone = h.asks(&h.ana, async |c| c.labels().delete_rule(DeleteRuleRequest { id: "admins".into() }).await).await;
    assert_eq!(gone.unwrap_err().code(), tonic::Code::PermissionDenied);
    assert_eq!(refused(set(&h.ana, Rule { person: String::new(), ..for_her }).await), tonic::Code::PermissionDenied);

    // As she goes her rules do.
    let r = OffboardRequest { name: "ana".into() };
    h.asks(&h.owner, async |c| c.admin().offboard(r).await).await.unwrap();
    assert_eq!(rules(&h.owner).await, [("dunlin".into(), String::new()), ("ruff".into(), String::new())]);
    h.stop().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn whom_an_account_is_shared_with_sees_it_and_no_more_of_others() {
    let h = Hub_::start().await;
    h.shares("ana", false).await;
    let whom = Some(quota::Whom::Person("ana".into()));
    let q =
        Quota { account: "osprey".into(), whom, period: quota::Period::Day.into(), most: 5e6, ..Default::default() };
    h.asks(&h.owner, async |c| c.quotas().set(SetQuotaRequest { quota: Some(q) }).await).await.unwrap();
    // She works under it, on her own machine.
    let r = StartRequest { node: "anabox".into(), account: "osprey".into(), ..h.there("under it") };
    let id = h.asks(&h.ana, async |c| c.sessions().start(r).await).await.unwrap().session;
    h.over(&id).await;
    assert_eq!(h.ana.session(&id).get().await.unwrap().account, "osprey");

    let accounts = h.asks(&h.ana, async |c| c.accounts().list(ListAccountsRequest {}).await).await.unwrap().accounts;
    let seen: Vec<_> =
        accounts.iter().map(|a| (&*a.name, &*a.person, a.shared_with.len(), a.can_set, a.can_share)).collect();
    assert_eq!(seen, [("anas", "ana", 0, true, true), ("osprey", "owner", 0, false, false)]);
    let quotas = h.asks(&h.ana, async |c| c.quotas().list(ListQuotasRequest {}).await).await.unwrap().quotas;
    assert_eq!(quotas.iter().map(|q| q.whom.clone().unwrap()).collect::<Vec<_>>(), [quota::Whom::Person("ana".into())]);
    // Her own account she shares and gives quotas on, and to a person that is none she cannot.
    let own = |person: &str| ShareAccountRequest { name: "anas".into(), person: person.into(), ends: false };
    let now = h.asks(&h.ana, async |c| c.accounts().share(own("bittern")).await).await.unwrap();
    assert_eq!(now.shared_with, ["bittern"]);
    assert_eq!(
        h.asks(&h.ana, async |c| c.accounts().share(own("nobodys")).await).await.unwrap_err().code(),
        tonic::Code::NotFound
    );
    let whom = Some(quota::Whom::Person("bittern".into()));
    let q = Quota { account: "anas".into(), whom, period: quota::Period::Day.into(), most: 1e6, ..Default::default() };
    let set = h.asks(&h.ana, async |c| c.quotas().set(SetQuotaRequest { quota: Some(q) }).await).await.unwrap();
    h.asks(&h.ana, async |c| c.quotas().remove(RemoveQuotaRequest { id: set.id }).await).await.unwrap();
    let its = ShareAccountRequest { name: "anas".into(), person: "bittern".into(), ends: true };
    h.asks(&h.ana, async |c| c.accounts().share(its).await).await.unwrap();

    let own = Of {
        session: id.clone(),
        node: "anabox".into(),
        account: "osprey".into(),
        client: "anas-phone".into(),
        person: "ana".into(),
        cwd: h.dir.join("ana/work/app").to_string_lossy().into_owned(),
        ..nobodys()
    };
    // The first time it changes something of her own.
    all(&h.ana, &own, false).await;
    let before = all(&h.ana, &own, false).await;
    let pushes = h.ana.calls().unwrap().notifications().subscribe(SubscribeRequest {}).await;
    h.begins("curlew").await;
    let mut wrong = Vec::new();
    // The account by its name, and what a call looks for.
    let given = ["osprey", "curlew"];
    for (call, said) in all(&h.ana, &own, false).await {
        for word in THEIRS.iter().filter(|w| !given.contains(w) && said.contains(**w)) {
            wrong.push(format!("{call}: {word:?} in {said}"));
        }
        let hers = ["Nodes.Health", "Nodes.Exec", "Nodes.Terminal", "Hub.Invited", "Hub.Redeem"];
        if !hers.contains(&call.as_str()) && !call.starts_with("Admin.Invite") && still(&said) != still(&before[&call])
        {
            wrong.push(format!("{call} changed:\n   {}   {}", still(&before[&call]), still(&said)));
        }
    }
    let said = heard(pushes).await;
    if said.contains("kind") {
        wrong.push(format!("pushes: {said}"));
    }
    assert!(wrong.is_empty(), "{} things:\n{}", wrong.len(), wrong.join("\n"));

    // Shared no more it is not there for her, as for anybody else. She hears of it, as a session of hers is under it.
    let mut hears = h.ana.calls().unwrap().notifications().subscribe(SubscribeRequest {}).await.unwrap().into_inner();
    let mut owner = h.owner.calls().unwrap().notifications().subscribe(SubscribeRequest {}).await.unwrap().into_inner();
    h.shares("ana", true).await;
    let push = pushed(&mut hears).await;
    assert_eq!(
        (&push["kind"], &push["account"], &push["session_id"]),
        (&json!("sharing"), &json!("osprey"), &json!(id))
    );
    // Her limit went with it, so it is set again. And that it is shared again, with what she may use of it, is said once,
    // however often it is shared.
    let left = h.asks(&h.owner, async |c| c.quotas().list(ListQuotasRequest {}).await).await.unwrap().quotas;
    let whom = |q: &Quota| q.whom.clone().unwrap();
    assert!(left.iter().all(|q| whom(q) != quota::Whom::Person("ana".into())), "{left:?}");
    assert!(left.iter().any(|q| whom(q) == quota::Whom::Person("bittern".into())), "nobody else's goes: {left:?}");
    let whom = Some(quota::Whom::Person("ana".into()));
    let q =
        Quota { account: "osprey".into(), whom, period: quota::Period::Day.into(), most: 5e6, ..Default::default() };
    h.asks(&h.owner, async |c| c.quotas().set(SetQuotaRequest { quota: Some(q) }).await).await.unwrap();
    h.shares("ana", false).await;
    let push = pushed(&mut hears).await;
    assert_eq!(push["title"], "owner shares osprey with you");
    assert_eq!(push["body"], "You may use 5,000,000 fresh tokens a day.");
    h.shares("ana", false).await;
    // What is said to bittern next is the first that either hears: the owner none of hers, she none of theirs.
    let quiet = tokio::time::timeout(Duration::from_millis(500), async {
        tokio::select! { a = pushed(&mut hears) => a, b = pushed(&mut owner) => b }
    });
    h.shares("bittern", true).await;
    h.shares("bittern", false).await;
    let said = quiet.await;
    assert!(said.is_err(), "{said:?}");
    h.shares("ana", true).await;
    // It is the usual one on her machine still, by the walk above: she is told what to do, and not which it is.
    let e = h
        .asks(&h.ana, async |c| c.sessions().start(StartRequest { node: "anabox".into(), ..h.there("no") }).await)
        .await;
    let e = e.unwrap_err();
    assert_eq!(e.code(), tonic::Code::PermissionDenied);
    assert!(e.message().contains("name another, or `local`") && !e.message().contains("osprey"), "{e:?}");
    let r = StartRequest { node: "anabox".into(), account: "osprey".into(), ..h.there("no") };
    let e = h.asks(&h.ana, async |c| c.sessions().start(r).await).await.unwrap_err();
    assert_eq!((e.code(), e.message()), (tonic::Code::NotFound, "the hub has no account named osprey"));
    let r = ResumeRequest { session: id.clone(), ..Default::default() };
    h.asks(&h.ana, async |c| c.sessions().kill(KillRequest { session: id.clone() }).await).await.unwrap();
    common::until(&h.ana.session(&id), |s| s.state() == State::Ended).await;
    assert_eq!(
        h.asks(&h.ana, async |c| c.sessions().resume(r).await).await.unwrap_err().code(),
        tonic::Code::PermissionDenied
    );
    let accounts = h.asks(&h.ana, async |c| c.accounts().list(ListAccountsRequest {}).await).await.unwrap().accounts;
    assert_eq!(accounts.len(), 1);
    h.stop().await;
}

/// The next that is no beat.
async fn pushed(from: &mut Streaming<Notification>) -> Value {
    loop {
        let push = from.message().await.unwrap().unwrap().push_json;
        if !push.is_empty() {
            return serde_json::from_str(&push).unwrap();
        }
    }
}

/// What ana's sessions ask rings for her, and not for the admins who may read them; and when she goes, what ran on her machine is
/// over on the record, as nobody hears of it any more.
#[tokio::test(flavor = "multi_thread")]
async fn an_admin_is_not_called_by_others_and_is_left_with_nothing_that_runs_of_who_is_gone() {
    let h = Hub_::start().await;
    let subscribe =
        async |hub: &saarthi_client::Hub| hub.calls().unwrap().notifications().subscribe(SubscribeRequest {}).await;
    let (owners, hers) = (subscribe(&h.owner).await, subscribe(&h.ana).await);
    let mut own = h.ana.session(&h.own);
    own.send("ask it").await.unwrap();
    let request = asked(&h.ana).await.id;
    assert!(h.owner.requests(Filter::default()).await.unwrap().iter().any(|r| r.id == request), "an admin sees it");
    assert_eq!(h.owner.session(&h.own).get().await.unwrap().person, "ana");
    let (owners, hers) = (heard(owners).await, heard(hers).await);
    assert!(hers.contains(&request) && !owners.contains(&request), "{owners}");
    h.ana.allow(&request).await.unwrap();
    own.wait().await.unwrap();
    let off = OffboardRequest { name: "ana".into() };
    h.asks(&h.owner, async |c| c.admin().offboard(off).await).await.unwrap();
    assert_eq!(h.owner.session(&h.own).get().await.unwrap().state(), State::Ended);
    assert_eq!(listed(&h.owner).await, std::slice::from_ref(&h.theirs));
    h.stop().await;
}

/// A node in an app's own process, by the app's credential: no other is made for it, and it is that app's alone.
#[tokio::test(flavor = "multi_thread")]
async fn an_app_links_a_node_of_its_own() {
    let h = Hub_::start().await;
    let kind = |own_node| {
        let mut kind = app_of("ana", "notes", "anabox", &["anas"]);
        if let invite_request::Kind::App(a) = &mut kind {
            a.grant = Some(Grant { nodes: Vec::new(), profiles: Vec::new(), own_node, ..a.grant.take().unwrap() });
        }
        kind
    };
    let token = joins(&h.ana, kind(true)).await.1;
    let other = joins(&h.ana, app_of("ana", "tasks", "anabox", &["anas"])).await.1;
    std::fs::create_dir_all(h.dir.join("its/work")).unwrap();
    let node = async |state: &str, token: &str| {
        let state = h.dir.join("its").join(state);
        let claude = state.with_extension("fake");
        common::write_fake(&claude, &h.dir.join("its/log"), &state.join("claude"));
        let opts = Options {
            hub: Some(saarthi_node::node::Hub::direct(format!("http://{}", h.addr), token.to_string())),
            claude: claude.to_string_lossy().into_owned(),
            spawn_roots: vec![h.dir.join("its/work")],
            tuning: Tuning {
                shell: "/bin/sh".into(),
                transcript_poll: Duration::from_millis(20),
                ..Default::default()
            },
            ..Options::new("worker", state)
        };
        Running::start(opts).await.unwrap()
    };
    let within = async |node: &Running| {
        tokio::time::timeout(Duration::from_secs(30), node.linked()).await.expect("it never came to it")
    };
    let its = node("a", &token).await;
    let id = within(&its).await.unwrap();
    let app = its.client().await.unwrap();
    let launcher = app.hello().await.unwrap().you.unwrap().launcher;
    // It sees that one, and none of ana's; she sees it as the app's.
    let there = app.nodes().await.unwrap();
    assert_eq!(there.iter().map(|n| (&n.id, &n.app)).collect::<Vec<_>>(), [(&id, &launcher)]);
    assert_eq!(there[0].name, format!("{}/worker", launcher.strip_prefix("app:").unwrap()));
    assert!(h.ana.nodes().await.unwrap().iter().any(|n| n.id == id && n.app == launcher));
    let on = || saarthi_client::On::node(id.as_str()).dir(h.dir.join("its/work").to_string_lossy());
    let mut s = app.start(on()).account("anas").prompt("go").await.unwrap();
    assert_eq!(s.wait().await.unwrap().reply, "did: go");
    assert_eq!(s.get().await.unwrap().launched_by, launcher);
    // A session there is itself by its own socket, and never the app, whose credential the node goes by.
    let sockets = std::fs::read_dir(h.dir.join("its/a/api")).unwrap().map(|f| f.unwrap().path());
    let own = sockets.filter(|p| p.file_name().unwrap().to_string_lossy().starts_with("session-"));
    let [socket] = &own.collect::<Vec<_>>()[..] else { panic!("one session has one socket of its own") };
    let itself = saarthi_client::Hub::over(saarthi_client::over_socket(socket), Token::None);
    assert_eq!(itself.hello().await.unwrap().you.unwrap().launcher, format!("session:{}", s.id()));
    let allows = saarthi_client::v2::Bounds { allowed_tools: vec!["Bash".into()], ..Default::default() };
    itself.start(on()).account("anas").bounds(allows).await.map(drop).unwrap_err();
    // Nor when the node is not said.
    let e = as_session(&h.addr, &token, s.id()).await.hello().await.unwrap_err();
    assert!(e.to_string().contains("no such node now"), "{e}");
    // Not another's account, nor on her machine, for which it was given nothing.
    app.start(on()).account("osprey").await.map(drop).unwrap_err();
    let hers = saarthi_client::On::node("anabox").dir(h.dir.join("ana/work/app").to_string_lossy());
    app.start(hers).account("anas").await.map(drop).unwrap_err();
    // Another app of hers has nothing of it.
    let tasks = saarthi_client::Hub::at(&format!("http://{}", h.addr), Token::Text(other.clone())).unwrap();
    assert!(tasks.nodes().await.unwrap().iter().all(|n| n.id != id));
    tasks.start(on()).account("anas").await.map(drop).unwrap_err();

    // Begun twice, the second hears of it, and the first goes on.
    let twice = node("b", &token).await;
    let e = within(&twice).await.unwrap_err().to_string();
    assert!(e.contains("running twice"), "{e}");
    twice.stop().await;
    s.send("on").await.unwrap();
    assert_eq!(s.wait().await.unwrap().reply, "did: on");
    // An app that was given none of its own has none.
    let none = node("c", &other).await;
    within(&none).await.unwrap_err();
    none.stop().await;

    // Started again it is the same node.
    its.stop().await;
    let its = node("a", &token).await;
    assert_eq!(within(&its).await.unwrap(), id);
    let mut s = app.start(on()).account("anas").prompt("again").await.unwrap();
    s.wait().await.unwrap();
    let away = async || {
        for _ in 0..500 {
            if h.ana.nodes().await.unwrap().iter().all(|n| n.id != id || !n.connected) {
                return;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        panic!("it is linked still");
    };
    // What is taken from the grant is over at once; and what is revoked, with what ran there.
    let it = apps(&h.ana).await.into_iter().find(|a| launcher.ends_with(&a.id)).unwrap();
    let grant = |own_node| {
        let accounts = vec!["anas".to_string()];
        let nodes = vec!["anabox".to_string()];
        SetGrantRequest { id: it.id.clone(), grant: Some(Grant { accounts, nodes, own_node, ..Default::default() }) }
    };
    h.asks(&h.ana, async |c| c.admin().set_grant(grant(false)).await).await.unwrap();
    away().await;
    itself.hello().await.unwrap_err();
    within(&its).await.unwrap_err();
    h.asks(&h.ana, async |c| c.admin().set_grant(grant(true)).await).await.unwrap();
    common::until(&h.ana.session(s.id()), |s| s.ended_ms == 0).await;
    let r = RevokeCredentialRequest { id: it.credential, invited: false };
    h.asks(&h.ana, async |c| c.admin().revoke_credential(r).await).await.unwrap();
    away().await;
    common::until(&h.ana.session(s.id()), |s| s.ended_ms > 0).await;
    its.stop().await;
    h.stop().await;
}

/// Whoever shows a credential that was good once is told that it is over, and whom to ask. Nobody else hears that there was
/// one, or anything but the words that a made-up one gets.
#[tokio::test(flavor = "multi_thread")]
async fn a_way_in_that_is_over_says_so_to_whom_it_was_alone() {
    let h = Hub_::start().await;
    let hub = |token: &str| saarthi_client::Hub::at(&format!("http://{}", h.addr), Token::Text(token.into())).unwrap();
    let told = async |token: &str| match hub(token).hello().await.map(drop).unwrap_err() {
        saarthi_client::Failure::Unauthenticated { message } => message,
        e => panic!("{e:?}"),
    };
    let laptop = joins(&h.ana, device("ana", "anas-laptop")).await.1;
    hub(&laptop).hello().await.unwrap();
    let all = h.asks(&h.owner, async |c| c.admin().credentials(CredentialsRequest {}).await).await.unwrap();
    let id = all.credentials.into_iter().find(|c| c.name == "anas-laptop").unwrap().id;
    let revoke = RevokeCredentialRequest { id, invited: false };
    h.asks(&h.ana, async |c| c.admin().revoke_credential(revoke).await).await.unwrap();
    let said = told(&laptop).await;
    assert!(said.contains("was revoked") && said.contains("ana can invite it anew"), "{said}");

    let off = OffboardRequest { name: "ana".into() };
    h.asks(&h.owner, async |c| c.admin().offboard(off).await).await.unwrap();
    for token in [&laptop, &h.phone] {
        assert_eq!(told(token).await, "ana is no more on this hub: ask owner for an invite");
    }
    let near = format!("{}x", &h.phone[..h.phone.len() - 1]);
    for made_up in ["sc_made-up", "", &near] {
        assert_eq!(told(made_up).await, "unknown client token");
    }
    // An invite's code is no token, and that is said by its form alone, of one that there is as of one that there is not.
    let kind = Some(device("owner", "tablet"));
    let ask = InviteRequest { kind, address: "http://hub:7700".into(), ..Default::default() };
    let invite = h.asks(&h.owner, async |c| c.admin().invite(ask).await).await.unwrap();
    let code = invite.link.split("code=").nth(1).unwrap().split('&').next().unwrap().to_string();
    let said = told(&code).await;
    assert!(said.contains("an invite's code") && said.contains("sc_"), "{said}");
    assert_eq!(told("si_made-up").await, said);
    // It is not away for others, but over, whatever ran there.
    let nodes = h.owner.nodes().await.unwrap();
    let is = |name: &str| nodes.iter().find(|n| n.name == name).map(|n| n.over).unwrap();
    assert!(is("anabox") && !is("kestrel"));
    // Her machine says it too, to whoever sits at it.
    let own = saarthi_client::over_socket(&h.dir.join("ana/state/run/control.sock"));
    let own = saarthi_client::Hub::over(own, Token::None);
    let hello = async {
        loop {
            let hello = own.hello().await.unwrap();
            if hello.hub_refuses {
                return hello;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    };
    let hello = tokio::time::timeout(Duration::from_secs(30), hello).await.unwrap();
    assert_eq!(hello.hub_said, "ana is no more on this hub: ask owner for an invite");
    h.stop().await;
}

/// An admin's list has everybody's, says whose each is and goes by that. A member learns nothing by naming another.
#[tokio::test(flavor = "multi_thread")]
async fn a_list_goes_by_whose_a_session_is() {
    let h = Hub_::start().await;
    let list = async |hub: &saarthi_client::Hub, person: &str| {
        let filter = Some(Filter { person: person.into(), ..Default::default() });
        let r = ListRequest { filter: filter.clone(), limit: 1, ..Default::default() };
        let all = h.asks(hub, async |c| c.sessions().list(r).await).await.unwrap();
        let first: Vec<_> = all.found.into_iter().filter_map(|f| f.session).map(|s| (s.id, s.person)).collect();
        // The statistics count the same.
        let r = StatsRequest { filter, group_by: GroupBy::Node.into(), ..Default::default() };
        let total = h.asks(hub, async |c| c.stats().query(r).await).await.unwrap().total.unwrap_or_default();
        assert_eq!(total.sessions as usize, first.len(), "{person}");
        first
    };
    let (theirs, own) = ((h.theirs.clone(), "owner".to_string()), (h.own.clone(), "ana".to_string()));
    assert_eq!(list(&h.owner, "ana").await, std::slice::from_ref(&own));
    assert_eq!(list(&h.owner, "me").await, [theirs]);
    assert_eq!(list(&h.ana, "me").await, [own]);
    for person in ["owner", "bittern", "nobody"] {
        assert_eq!(list(&h.ana, person).await, []);
    }
    h.ana.session(&h.own).send("ask it").await.unwrap();
    let request = asked(&h.ana).await;
    assert_eq!((request.session, request.person.as_str()), (h.own.clone(), "ana"));
    let of = |person: &str| h.owner.requests(Filter { person: person.into(), ..Default::default() });
    let whose = async |person: &str| of(person).await.unwrap().into_iter().map(|r| r.person).collect::<Vec<_>>();
    assert_eq!(whose("ana").await, ["ana"]);
    assert!(whose("me").await.iter().all(|p| p == "owner") && whose("").await.len() > whose("me").await.len());
    h.stop().await;
}

/// An account that was shared is used once somebody says so. Who starts without a word of it hears that it is not.
#[tokio::test(flavor = "multi_thread")]
async fn whom_an_account_is_shared_with_hears_that_it_is_not_used() {
    let h = Hub_::start().await;
    let start = async |account: &str| {
        let r = StartRequest { node: "anabox".into(), account: account.into(), ..h.there("x") };
        h.asks(&h.ana, async |c| c.sessions().start(r).await).await.unwrap().note
    };
    h.shares("ana", false).await;
    assert_eq!(start("").await, "", "she has one of her own, and knows of them");
    let gone = RevokeAccountRequest { name: "anas".into() };
    h.asks(&h.owner, async |c| c.admin().revoke_account(gone).await).await.unwrap();
    let note = start("").await;
    assert!(note.contains("anabox's own login") && note.contains("owner's osprey"), "{note}");
    assert_eq!(start("local").await, "", "she said so");
    h.shares("ana", true).await;
    assert_eq!(start("").await, "");
    h.stop().await;
}
