//! Invites (ADR-0109) through a real hub: a device or a machine joins with secrets of its own making, once, whoever else
//! tries the code at the same moment; what a stranger learns of a code; what an invite dies with; and what a machine's
//! client may not, whatever the policies say.

mod common;

use std::io::Write;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

use common::HubProc;
use saarthi_hub::config::Config;
use saarthi_hub::db::Db;
use saarthi_hub::invites::Invites;
use saarthi_hub::tokens::hash;
use saarthi_proto::control::v2::admin_client::AdminClient;
use saarthi_proto::control::v2::hub_client::HubClient;
use saarthi_proto::control::v2::labels_client::LabelsClient;
use saarthi_proto::control::v2::nodes_client::NodesClient;
use saarthi_proto::control::v2::quotas_client::QuotasClient;
use saarthi_proto::control::v2::*;
use tonic::transport::Channel;
use tonic::{Code, Request, Status};

/// All that this process logs, the hubs of these tests among it.
fn logged() -> &'static Arc<Mutex<Vec<u8>>> {
    struct To(Arc<Mutex<Vec<u8>>>);
    impl Write for To {
        fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
            self.0.lock().unwrap().write(bytes)
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }
    static LOG: OnceLock<Arc<Mutex<Vec<u8>>>> = OnceLock::new();
    LOG.get_or_init(|| {
        let log: Arc<Mutex<Vec<u8>>> = Default::default();
        let to = log.clone();
        let all = tracing_subscriber::fmt().with_max_level(tracing::Level::DEBUG).with_ansi(false);
        all.with_writer(move || To(to.clone())).init();
        log
    })
}

const POLICY: &str = "permit (principal, action, resource);";

struct Rig {
    dir: tempfile::TempDir,
    hub: Option<HubProc>,
    addr: String,
    policies: Option<String>,
}

impl Rig {
    fn start(policies: Option<&str>) -> Self {
        logged();
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("key"), "tskey-of-the-net\n").unwrap();
        let mut rig = Self { dir, hub: None, addr: String::new(), policies: policies.map(Into::into) };
        rig.begin();
        rig
    }

    fn db(&self) -> std::path::PathBuf {
        self.dir.path().join("hub.db")
    }

    fn begin(&mut self) {
        let invites = Invites::new("home".into(), Some("http://hub:7700".into()), Some(self.dir.path().join("key")));
        let policies = self.policies.clone().map(|text| (text, "a file".into()));
        let accounts = saarthi_hub::accounts::Accounts::parse("work t-work\n").unwrap();
        let cfg = Config { invites, policies, accounts, ..common::config(&self.db()) };
        let (hub, addr) = HubProc::start_as(cfg, "127.0.0.1:0", None);
        (self.hub, self.addr) = (Some(hub), addr);
    }

    fn restart(&mut self) {
        self.hub.take().unwrap().stop();
        self.begin();
    }

    fn stop(mut self) {
        self.hub.take().unwrap().stop();
    }

    async fn channel(&self) -> Channel {
        Channel::from_shared(format!("http://{}", self.addr)).unwrap().connect().await.unwrap()
    }

    async fn admin(&self) -> AdminClient<Channel> {
        AdminClient::new(self.channel().await)
    }

    async fn joins(&self) -> HubClient<Channel> {
        HubClient::new(self.channel().await)
    }

    /// Makes an invite as the owner's client, and gives its code.
    async fn invite(&self, kind: invite_request::Kind) -> (String, InviteResponse) {
        let r = self.admin().await.invite(by("t-client", ask(kind))).await.unwrap().into_inner();
        (code(&r.link), r)
    }

    async fn hello(&self, secret: &str) -> Result<HelloResponse, Status> {
        self.joins().await.hello(by(secret, HelloRequest::default())).await.map(|r| r.into_inner())
    }

    async fn credentials(&self) -> Vec<Credential> {
        let all = self.admin().await.credentials(by("t-client", CredentialsRequest {})).await.unwrap();
        all.into_inner().credentials
    }

    async fn invites(&self) -> Vec<Invited> {
        self.admin().await.invites(by("t-client", InvitesRequest {})).await.unwrap().into_inner().invites
    }
}

fn by<T>(token: &str, r: T) -> Request<T> {
    let mut r = Request::new(r);
    r.metadata_mut().insert("authorization", format!("Bearer {token}").parse().unwrap());
    r
}

fn ask(kind: invite_request::Kind) -> InviteRequest {
    InviteRequest { kind: Some(kind), ..Default::default() }
}

fn device(person: &str, name: &str) -> invite_request::Kind {
    let device = invite_request::Device { person: person.into(), name: name.into(), device: "phone".into() };
    invite_request::Kind::Client(device)
}

fn machine(person: &str, name: &str, replace: bool) -> invite_request::Kind {
    invite_request::Kind::Machine(invite_request::Machine { person: person.into(), name: name.into(), replace })
}

fn code(link: &str) -> String {
    link.split('&').find_map(|p| p.strip_prefix("code=")).unwrap().to_string()
}

fn redeem(code: &str, name: &str, client: &str, node: &str) -> RedeemRequest {
    let of = |secret: &str| if secret.is_empty() { String::new() } else { hash(secret) };
    RedeemRequest { code: code.into(), name: name.into(), client_hash: of(client), node_hash: of(node) }
}

/// It is not told what became of a code.
fn not_good<T: std::fmt::Debug>(r: Result<T, Status>) {
    let e = r.unwrap_err();
    assert_eq!((e.code(), e.message()), (Code::NotFound, "this invite was used, or is over: ask for another"));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_device_joins_once_with_a_secret_that_the_hub_never_sees() {
    let mut rig = Rig::start(None);
    let (code, made) = rig.invite(device("owner", "")).await;
    let begins = "saarthi://join?v=2&hub=http%3A%2F%2Fhub%3A7700&kind=client&code=si_";
    assert!(made.link.starts_with(begins) && !made.link.contains("tailnet"), "{}", made.link);
    let mut c = rig.joins().await;
    let what = c.invited(InvitedRequest { code: code.clone() }).await.unwrap().into_inner();
    assert_eq!((what.kind(), what.person.as_str(), what.name.as_str()), (invited_response::Kind::Client, "owner", ""));
    assert_eq!((what.hub.as_str(), what.expires_ms), ("home", made.expires_ms));

    // What makes no sense spends nothing.
    for (bad, says) in [
        (redeem(&code, "a phone", "sc_one", ""), "a name is letters"),
        (redeem(&code, "", "sc_one", ""), "a name is letters"),
        (redeem(&code, "test-client", "sc_one", ""), "there is a client called test-client already"),
        (redeem(&code, "phone", "sc_one", "sn_one"), "each secret comes as the SHA-256"),
        (redeem(&code, "phone", "", ""), "each secret comes as the SHA-256"),
        (redeem(&code, "phone", "t-client", ""), "this secret is in use"),
        (RedeemRequest { client_hash: "sc_one".into(), ..redeem(&code, "phone", "", "") }, "each secret comes as"),
    ] {
        let e = c.redeem(bad).await.unwrap_err();
        assert!(e.message().contains(says), "{e}");
    }
    let joined = c.redeem(redeem(&code, "phone", "sc_one", "")).await.unwrap().into_inner();
    assert_eq!((joined.name.as_str(), joined.person.as_str(), joined.hub.as_str()), ("phone", "owner", "home"));
    let you = rig.hello("sc_one").await.unwrap().you.unwrap();
    assert_eq!((you.launcher.as_str(), you.person.as_str()), ("client:phone", "owner"));

    // Its answer was lost: the same again is answered the same, by another hub too. Anybody else is told nothing.
    rig.restart();
    let mut c = rig.joins().await;
    assert_eq!(c.redeem(redeem(&code, "phone", "sc_one", "")).await.unwrap().into_inner(), joined);
    not_good(c.redeem(redeem(&code, "phone", "sc_two", "")).await);
    not_good(c.redeem(redeem(&code, "phone", "sc_one", "sn_two")).await);
    not_good(c.invited(InvitedRequest { code: code.clone() }).await);
    assert_eq!(rig.hello("sc_two").await.unwrap_err().code(), Code::Unauthenticated);

    let all = rig.credentials().await;
    let its: Vec<_> = all.iter().filter(|c| c.name == "phone").collect();
    assert_eq!((its.len(), its[0].invite.as_str(), its[0].device.as_str()), (1, made.id.as_str(), "phone"));
    assert!(!its[0].machine && !its[0].waits);
    let invite = &rig.invites().await[0];
    assert_eq!((invite.state(), invite.taken_as.as_str()), (invited::State::Taken, "phone"));
    assert_eq!((invite.taken_from.as_str(), &invite.credentials), ("127.0.0.1", &vec![its[0].id.clone()]));
    // Neither the code nor a secret is anywhere: not in the record, nor in what was logged.
    let file = std::fs::read(rig.db()).unwrap();
    let log = logged().lock().unwrap().clone();
    for secret in [code.as_str(), "sc_one"] {
        let has = |all: &[u8]| all.windows(secret.len()).any(|w| w == secret.as_bytes());
        assert!(!has(&file) && !has(&log), "{secret}");
    }
    assert!(String::from_utf8_lossy(&log).contains("joined"));
    rig.stop();
}

/// However many try a code at one moment, one of them has it, and all that this one asked for is done though it hangs up.
#[tokio::test(flavor = "multi_thread")]
async fn a_code_is_spent_once_under_many_tries_at_the_same_moment() {
    let rig = Rig::start(None);
    let (code, _) = rig.invite(machine("owner", "box", false)).await;
    let mut all = tokio::task::JoinSet::new();
    for n in 0..8 {
        let (channel, code) = (rig.channel().await, code.clone());
        all.spawn(async move {
            let r = redeem(&code, "", &format!("sc_{n}"), &format!("sn_{n}"));
            HubClient::new(channel).redeem(r).await.is_ok().then_some(n)
        });
    }
    let won: Vec<i32> = all.join_all().await.into_iter().flatten().collect();
    assert_eq!(won.len(), 1, "{won:?}");
    let made: Vec<_> = rig.credentials().await.into_iter().filter(|c| c.name == "box").collect();
    assert_eq!(made.len(), 2, "{made:?}");
    assert_eq!(rig.hello(&format!("sc_{}", won[0])).await.unwrap().you.unwrap().launcher, "client:box");

    let (code, _) = rig.invite(device("owner", "hasty")).await;
    let mut c = rig.joins().await;
    let _ = tokio::time::timeout(Duration::from_micros(300), c.redeem(redeem(&code, "", "sc_hasty", ""))).await;
    drop(c);
    // Whether or not it came to the hub before it hung up, it asks again and is in.
    let again = rig.joins().await.redeem(redeem(&code, "", "sc_hasty", "")).await.unwrap().into_inner();
    assert_eq!(again.name, "hasty");
    assert_eq!(rig.credentials().await.iter().filter(|c| c.name == "hasty").count(), 1);
    rig.stop();
}

/// An unknown code, a used one, one that is over and one that was taken back are answered alike, in words and in time;
/// and whoever tries many is held up.
#[tokio::test(flavor = "multi_thread")]
async fn nobody_is_told_what_became_of_a_code() {
    let rig = Rig::start(None);
    let (used, _) = rig.invite(device("owner", "one")).await;
    let mut c = rig.joins().await;
    c.redeem(redeem(&used, "", "sc_one", "")).await.unwrap();
    let (back, made) = rig.invite(device("owner", "two")).await;
    rig.admin().await.withdraw(by("t-client", WithdrawRequest { id: made.id.clone() })).await.unwrap();
    let twice = rig.admin().await.withdraw(by("t-client", WithdrawRequest { id: made.id })).await;
    assert_eq!(twice.unwrap_err().code(), Code::NotFound);
    let (over, made) = rig.invite(device("owner", "three")).await;
    let db = sqlx::SqlitePool::connect(&format!("sqlite://{}", rig.db().display())).await.unwrap();
    sqlx::query("UPDATE invites SET expires_ms = 5 WHERE id = ?1").bind(&made.id).execute(&db).await.unwrap();
    for code in [&used, &back, &over, "si_AAAAAAAAAAAAAAAAAAAAAA"] {
        let began = Instant::now();
        not_good(c.invited(InvitedRequest { code: code.to_string() }).await);
        assert!(began.elapsed() >= Duration::from_millis(300), "{:?}", began.elapsed());
        not_good(c.redeem(redeem(code, "x", "sc_x", "")).await);
    }
    not_good(c.invited(InvitedRequest::default()).await);
    not_good(c.invited(InvitedRequest { code: "x".repeat(100_000) }).await);
    // Ten from one address in a minute, and no more: a good one neither, so that this too says nothing of a code.
    let (good, _) = rig.invite(device("owner", "four")).await;
    for code in [good.as_str(), "si_no"] {
        let e = c.invited(InvitedRequest { code: code.into() }).await.unwrap_err();
        assert_eq!(e.code(), Code::ResourceExhausted, "{e}");
    }
    let states: Vec<_> = rig.invites().await.iter().map(|i| i.state()).collect();
    use invited::State::*;
    assert_eq!(states, [Open, Over, Withdrawn, Taken]);
    rig.stop();
}

/// What a machine's client may do does not go by what the policies file says: any program of that user can use it. A
/// client of the token file is none, and does under the same file what it did.
#[tokio::test(flavor = "multi_thread")]
async fn a_machines_client_does_no_admin_work_under_policies_that_permit_everything() {
    let mut rig = Rig::start(Some(POLICY));
    let (code, _) = rig.invite(machine("owner", "box", false)).await;
    rig.joins().await.redeem(redeem(&code, "ignored", "sc_box", "sn_box")).await.unwrap();
    for round in 0..2 {
        let mut admin = rig.admin().await;
        let of_the_file = admin.policies(by("t-client", PoliciesRequest {})).await.unwrap().into_inner();
        assert!(of_the_file.always.contains("a-machines-client") && of_the_file.bootstrap == POLICY);
        admin.people(by("t-client", PeopleRequest {})).await.unwrap();
        admin.invite(by("t-client", ask(device("owner", "")))).await.unwrap();
        let mut refused = vec![
            admin.people(by("sc_box", PeopleRequest {})).await.map(drop),
            admin.credentials(by("sc_box", CredentialsRequest {})).await.map(drop),
            admin.policies(by("sc_box", PoliciesRequest {})).await.map(drop),
            admin.refusals(by("sc_box", RefusalsRequest::default())).await.map(drop),
            admin.activity(by("sc_box", ActivityRequest {})).await.map(drop),
            admin.invites(by("sc_box", InvitesRequest {})).await.map(drop),
            admin.onboard(by("sc_box", OnboardRequest { name: "ana".into(), role: "admin".into() })).await.map(drop),
        ];
        for kind in [device("owner", ""), machine("owner", "more", false), invite_request::Kind::Person("owner".into())]
        {
            refused.push(admin.invite(by("sc_box", ask(kind))).await.map(drop));
        }
        let set = SetPolicyRequest { id: "p".into(), text: POLICY.into() };
        refused.push(admin.set_policy(by("sc_box", set)).await.map(drop));
        let quota = Quota {
            account: "work".into(),
            whom: Some(quota::Whom::Client("box".into())),
            period: quota::Period::Month.into(),
            most: 5.0,
            ..Default::default()
        };
        let mut quotas = QuotasClient::new(rig.channel().await);
        refused.push(quotas.set(by("sc_box", SetQuotaRequest { quota: Some(quota) })).await.map(drop));
        let labels = [("project".to_string(), "x".to_string())].into();
        let rule = Rule { id: "r".into(), cwd: "/w".into(), labels, everyone: true, ..Default::default() };
        let mut rules = LabelsClient::new(rig.channel().await);
        refused.push(rules.set_rule(by("sc_box", SetRuleRequest { rule: Some(rule), dry_run: false })).await.map(drop));
        for r in refused {
            assert_eq!(r.unwrap_err().code(), Code::PermissionDenied, "round {round}");
        }
        // And all else that its person may.
        let nodes = NodesClient::new(rig.channel().await).list(by("sc_box", ListNodesRequest {})).await;
        nodes.unwrap();
        // It is one still after a restart of the hub.
        rig.restart();
    }
    // The page's trial says why, by the rule's name.
    let entity = |r#type: &str, id: &str| Some(try_policy_request::Entity { r#type: r#type.into(), id: id.into() });
    let r = TryPolicyRequest {
        principal: entity("Client", "box"),
        action: "ManagePeople".into(),
        resource: entity("Hub", "hub"),
        ..Default::default()
    };
    let now = rig.admin().await.try_policy(by("t-client", r)).await.unwrap().into_inner().now.unwrap();
    assert_eq!((now.allowed, now.policies), (false, vec!["always: a-machines-client".to_string()]));
    rig.stop();
}

/// A new identity for a machine: the old one holds until the new is first used, with all that it may, and then ends.
#[tokio::test(flavor = "multi_thread")]
async fn a_machines_old_identity_ends_when_the_new_one_is_first_used() {
    use saarthi_proto::node::v2::{AccountRequest, node_service_client::NodeServiceClient};
    let rig = Rig::start(None);
    // One of the token files, whose node and client are called alike.
    let db = Db::open(&rig.db()).await.unwrap();
    let (node, _) = db.register_node("test-node", "0", 1).await.unwrap();
    let same = rig.admin().await.invite(by("t-client", ask(machine("owner", "test-node", false)))).await.unwrap_err();
    assert_eq!(same.code(), Code::AlreadyExists);
    let (code, _) = rig.invite(machine("owner", "test-node", true)).await;
    let what = rig.joins().await.invited(InvitedRequest { code: code.clone() }).await.unwrap().into_inner();
    assert!(what.replaces);
    rig.joins().await.redeem(redeem(&code, "", "sc_new", "sn_new")).await.unwrap();

    let account = async |token: &str| {
        let mut c = NodeServiceClient::new(rig.channel().await);
        c.account(by(token, AccountRequest { name: Some(String::new()) })).await.map(drop)
    };
    account("t-node").await.unwrap();
    let waits = async || {
        let all = rig.credentials().await;
        let its = all.iter().filter(|c| c.name == "test-node" && c.revoked_ms == 0);
        its.map(|c| (c.kind.clone(), c.from_file, c.waits)).collect::<Vec<_>>()
    };
    let is = |kind: &str, file, waits| (kind.to_string(), file, waits);
    // The machine had no client: that one is in use at once, and the node's waits.
    assert_eq!(waits().await, [is("client", false, false), is("node", true, false), is("node", false, true)]);
    // Many first calls at once, and the old one is over after each.
    let mut all = tokio::task::JoinSet::new();
    for _ in 0..6 {
        let mut c = NodeServiceClient::new(rig.channel().await);
        all.spawn(async move { c.account(by("sn_new", AccountRequest { name: Some(String::new()) })).await.is_ok() });
    }
    assert!(all.join_all().await.into_iter().all(|ok| ok));
    assert_eq!(account("t-node").await.unwrap_err().code(), Code::Unauthenticated);
    assert_eq!(waits().await, [is("client", false, false), is("node", false, false)]);
    assert_eq!(db.node_id("test-node").await.unwrap(), Some(node), "it is the same machine on the record");

    // Again, now that it has a client too: that one keeps what it may until the new one is used, by a rule of its kind.
    let (code, _) = rig.invite(machine("owner", "test-node", true)).await;
    rig.joins().await.redeem(redeem(&code, "", "sc_newer", "sn_newer")).await.unwrap();
    rig.hello("sc_new").await.unwrap();
    rig.hello("sc_newer").await.unwrap();
    assert_eq!(rig.hello("sc_new").await.unwrap_err().code(), Code::Unauthenticated);
    account("sn_new").await.unwrap();
    rig.stop();
}

/// The owner's laptop has a client in the token file and may do admin work with it. An invite in its place takes nothing
/// from it before the new one is used.
#[tokio::test(flavor = "multi_thread")]
async fn a_client_of_the_token_file_keeps_what_it_may_until_a_new_one_is_used() {
    let rig = Rig::start(None);
    let (code, _) = rig.invite(machine("owner", "test-client", true)).await;
    rig.joins().await.redeem(redeem(&code, "", "sc_new", "sn_new")).await.unwrap();
    rig.admin().await.people(by("t-client", PeopleRequest {})).await.unwrap();
    let e = rig.admin().await.people(by("sc_new", PeopleRequest {})).await.unwrap_err();
    assert_eq!(e.code(), Code::PermissionDenied);
    assert_eq!(rig.hello("t-client").await.unwrap_err().code(), Code::Unauthenticated);
    rig.stop();
}

/// An invite dies with whoever made it, and what came of one is listed and goes with its inviter when that is asked for.
#[tokio::test(flavor = "multi_thread")]
async fn an_invite_dies_with_whoever_made_it() {
    let rig = Rig::start(None);
    let mut admin = rig.admin().await;
    let join = async |name: &str, inviter: &str| {
        let r = rig.admin().await.invite(by(inviter, ask(device("owner", name)))).await.unwrap().into_inner();
        rig.joins().await.redeem(redeem(&code(&r.link), "", &format!("sc_{name}"), "")).await.unwrap();
    };
    join("a", "t-client").await;
    join("b", "sc_a").await;
    join("c", "sc_b").await;
    let open = admin.invite(by("sc_a", ask(device("owner", "")))).await.unwrap().into_inner();
    let ids: Vec<(String, String)> = rig.credentials().await.into_iter().map(|c| (c.name, c.id)).collect();
    let id = |name: &str| ids.iter().find(|(n, _)| n == name).unwrap().1.clone();
    let revoke = |id: String, invited| by("t-client", RevokeCredentialRequest { id, invited });
    let left = admin.revoke_credential(revoke(id("a"), false)).await.unwrap().into_inner().left;
    assert_eq!(left.len(), 2, "b, and c by b");
    not_good(rig.joins().await.invited(InvitedRequest { code: code(&open.link) }).await);
    rig.hello("sc_c").await.unwrap();
    assert!(admin.revoke_credential(revoke(id("b"), true)).await.unwrap().into_inner().left.is_empty());
    for gone in ["sc_a", "sc_b", "sc_c"] {
        assert_eq!(rig.hello(gone).await.unwrap_err().code(), Code::Unauthenticated, "{gone}");
    }

    // A member invites for themselves and nobody else, a machine too, and sees their own alone.
    admin.onboard(by("t-client", OnboardRequest { name: "ana".into(), role: "member".into() })).await.unwrap();
    let r = admin.invite(by("t-client", ask(device("ana", "her-phone")))).await.unwrap().into_inner();
    rig.joins().await.redeem(redeem(&code(&r.link), "", "sc_ana", "")).await.unwrap();
    for kind in [device("owner", ""), machine("owner", "x", false), invite_request::Kind::Person("ana".into())] {
        let e = admin.invite(by("sc_ana", ask(kind))).await.unwrap_err();
        assert_eq!(e.code(), Code::PermissionDenied, "{e}");
    }
    let hers = admin.invite(by("sc_ana", ask(machine("ana", "her-box", false)))).await.unwrap().into_inner();
    let seen = admin.invites(by("sc_ana", InvitesRequest {})).await.unwrap().into_inner().invites;
    assert_eq!(seen.iter().map(|i| i.person.as_str()).collect::<Vec<_>>(), ["ana", "ana"]);
    let named = admin.invite(by("sc_ana", ask(machine("ana", "test-node", true)))).await.unwrap_err();
    assert_eq!(named.code(), Code::AlreadyExists, "the owner's is not hers to take the place of");
    admin.offboard(by("t-client", OffboardRequest { name: "ana".into() })).await.unwrap();
    not_good(rig.joins().await.redeem(redeem(&code(&hers.link), "", "sc_h", "sn_h")).await);
    rig.stop();
}

/// The tailnet's key goes into a link only when that is asked for, and is in no log.
#[tokio::test(flavor = "multi_thread")]
async fn the_tailnets_key_is_in_a_link_that_asks_for_it_alone() {
    let rig = Rig::start(None);
    let mut admin = rig.admin().await;
    let r =
        InviteRequest { tailnet: true, minutes: 60, address: "http://1.2.3.4:5".into(), ..ask(device("owner", "")) };
    let made = admin.invite(by("t-client", r.clone())).await.unwrap().into_inner();
    assert!(
        made.link.contains("hub=http%3A%2F%2F1.2.3.4%3A5&") && made.link.ends_with("&tailnet_key=tskey-of-the-net")
    );
    for bad in [
        InviteRequest { minutes: 24 * 60 + 1, ..r.clone() },
        InviteRequest { address: "hub:7700".into(), ..r.clone() },
        InviteRequest { kind: Some(machine("owner", "", false)), ..r.clone() },
        InviteRequest { kind: Some(machine("owner", "a b", false)), ..r.clone() },
        InviteRequest { kind: None, ..r },
    ] {
        assert_eq!(
            admin.invite(by("t-client", bad.clone())).await.unwrap_err().code(),
            Code::InvalidArgument,
            "{bad:?}"
        );
    }
    std::fs::remove_file(rig.dir.path().join("key")).unwrap();
    let r = InviteRequest { tailnet: true, ..ask(device("owner", "")) };
    assert_eq!(admin.invite(by("t-client", r)).await.unwrap_err().code(), Code::FailedPrecondition);
    assert!(String::from_utf8_lossy(&logged().lock().unwrap()).contains("invited"));
    assert!(!String::from_utf8_lossy(&logged().lock().unwrap()).contains("tskey-of-the-net"));
    rig.stop();
}

/// A hub that went back to 0.30 and forward again, as the guide says it, still knows which clients are machines'.
#[tokio::test(flavor = "multi_thread")]
async fn a_machines_client_stays_one_over_a_way_back_and_forward() {
    let mut rig = Rig::start(None);
    let (code, _) = rig.invite(machine("owner", "box", false)).await;
    rig.joins().await.redeem(redeem(&code, "", "sc_box", "sn_box")).await.unwrap();
    rig.hub.take().unwrap().stop();
    let guide = include_str!("../../../docs/guide/src/setup/to-0.31.md");
    let steps: Vec<&str> =
        guide.lines().filter_map(|l| l.strip_prefix("$ sqlite3 hub.db '")?.strip_suffix('\'')).collect();
    assert_eq!(steps.len(), 2, "{steps:?}");
    let db = sqlx::SqlitePool::connect(&format!("sqlite://{}", rig.db().display())).await.unwrap();
    for step in steps {
        sqlx::raw_sql(sqlx::AssertSqlSafe(step)).execute(&db).await.unwrap();
    }
    db.close().await;
    rig.begin();
    rig.hello("sc_box").await.unwrap();
    let e = rig.admin().await.people(by("sc_box", PeopleRequest {})).await.unwrap_err();
    assert_eq!(e.code(), Code::PermissionDenied);
    rig.stop();
}

/// A hub with neither token file has nobody in it. Its own user makes the first invite on its machine, by the program
/// itself, and the socket for that takes nothing else.
#[cfg(feature = "admin")] // it asks for a passkey's link too
#[tokio::test(flavor = "multi_thread")]
async fn the_first_credential_of_a_hub_is_made_on_its_own_machine() {
    use std::os::unix::fs::PermissionsExt;
    use std::process::{Command, Stdio};
    struct Stopped(std::process::Child);
    impl Drop for Stopped {
        fn drop(&mut self) {
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }
    // A socket's path is short, and macOS's own folder for such is not.
    let dir = tempfile::Builder::new().prefix("i").tempdir_in("/tmp").unwrap();
    let (db, addr) = (dir.path().join("hub.db"), common::free());
    let program = env!("CARGO_BIN_EXE_saarthi-hub");
    let serve = || {
        let mut hub = Command::new(program);
        hub.args(["--listen", &addr, "--admin-origin", "http://localhost:1", "--db"]).arg(&db).stderr(Stdio::null());
        Stopped(hub.spawn().unwrap())
    };
    let invite = |args: &[&str]| Command::new(program).arg("invite").args(args).arg("--db").arg(&db).output().unwrap();
    assert!(!invite(&["client"]).status.success(), "no hub runs");
    let hub = serve();
    let socket = saarthi_hub::socket::path(&db);
    let began = Instant::now();
    while std::os::unix::net::UnixStream::connect(&socket).is_err() {
        assert!(began.elapsed() < Duration::from_secs(20), "it does not come up");
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    let mode = std::fs::metadata(&socket).unwrap().permissions().mode() & 0o777;
    let unsaid = invite(&["client"]);
    let said = String::from_utf8(unsaid.stderr).unwrap();
    assert!(!unsaid.status.success() && said.contains("say where this hub is reached"), "{said}");
    let at = format!("http://{addr}");
    let made = invite(&["client", "--name", "laptop", "--for", "30m", "--address", &at]);
    let said = String::from_utf8(made.stderr).unwrap();
    assert!(made.status.success() && said.contains("for 30 minutes"), "{said}");
    assert_eq!(mode, 0o600);
    let page = invite(&["person", "owner"]);
    let said = String::from_utf8(page.stdout).unwrap();
    assert!(said.starts_with("http://localhost:1/enrol#se_"), "{said}");
    let link = String::from_utf8(made.stdout).unwrap();
    let mut c = HubClient::connect(at.clone()).await.unwrap();
    c.redeem(redeem(&code(link.trim()), "", "sc_laptop", "")).await.unwrap();
    // Nothing else, as whoever has the socket has no name in the record.
    let mut own = saarthi_hub::socket::client(&socket).await.unwrap();
    assert_eq!(own.people(PeopleRequest {}).await.unwrap_err().code(), Code::PermissionDenied);
    let mut admin = AdminClient::connect(at.clone()).await.unwrap();
    let all = admin.invites(by("sc_laptop", InvitesRequest {})).await.unwrap().into_inner().invites;
    assert_eq!((all.len(), all[0].by.as_str(), all[0].taken_as.as_str()), (1, "hub:socket", "laptop"));
    // And with the socket of one that was killed in its place.
    drop(hub);
    assert!(socket.exists());
    let _hub = serve();
    let began = Instant::now();
    while !invite(&["machine", "box", "--address", &at]).status.success() {
        assert!(began.elapsed() < Duration::from_secs(20), "it does not come up again");
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
}
