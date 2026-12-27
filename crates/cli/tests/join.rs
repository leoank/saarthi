//! `saarthi invite` and `saarthi join` against a real hub, and a real node that waits for who its machine is.

#[path = "../../hub/tests/common/mod.rs"]
mod common;

use std::io::Write;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::time::Duration;

use common::HubProc;
use saarthi_client::v2::{
    Credential, CredentialsRequest, InviteRequest, RedeemRequest, hub_client::HubClient, invite_request,
};
use saarthi_node::identity::{FILE, Identity, JOINING, secret, write_private};
use sha2::{Digest, Sha256};

/// A hub, whose owner has a client in its token file, and somebody's home on another machine.
struct Rig {
    hub: Option<HubProc>,
    addr: String,
    home: PathBuf,
    _tmp: tempfile::TempDir,
}

impl Rig {
    fn start() -> Self {
        let (_tmp, home) = common::folder();
        std::fs::write(home.join("token"), "t-client\n").unwrap();
        let accounts = saarthi_hub::accounts::Accounts::parse("work t-work\n").unwrap();
        let cfg = saarthi_hub::config::Config { accounts, ..common::config(&home.join("hub.db")) };
        let (hub, addr) = HubProc::start_as(cfg, "127.0.0.1:0", None);
        Self { hub: Some(hub), addr: format!("http://{addr}"), home, _tmp }
    }

    /// `saarthi` in that home, with nothing in its environment that names a hub.
    fn saarthi(&self) -> Command {
        let mut c = Command::new(env!("CARGO_BIN_EXE_saarthi"));
        for name in [
            "XDG_CONFIG_HOME",
            "SAARTHI_HUB",
            "SAARTHI_TOKEN_FILE",
            "SAARTHI_DIRECT",
            "SAARTHI_IDENTITY_FILE",
            "SAARTHI_SOCKET",
        ] {
            c.env_remove(name);
        }
        c.env("HOME", &self.home).current_dir(&self.home).stdin(Stdio::null());
        c
    }

    fn run(&self, args: &[&str]) -> Output {
        self.saarthi().args(args).output().unwrap()
    }

    /// `saarthi invite …` of the owner's client: what it printed.
    fn invite(&self, args: &[&str]) -> String {
        let mut c = self.saarthi();
        c.env("SAARTHI_HUB", &self.addr)
            .env("SAARTHI_DIRECT", "true")
            .env("SAARTHI_TOKEN_FILE", self.home.join("token"));
        let out = c.arg("invite").args(args).args(["--address", &self.addr]).output().unwrap();
        assert!(out.status.success(), "{args:?}: {}", said(&out));
        String::from_utf8(out.stdout).unwrap().trim().to_string()
    }

    /// `saarthi join …` with a link from a pipe.
    fn join(&self, link: &str, args: &[&str]) -> Output {
        let mut c = self.saarthi();
        c.arg("join").args(args).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped());
        let mut child = c.spawn().unwrap();
        // It may be gone before it reads.
        let _ = writeln!(child.stdin.take().unwrap(), "{link}");
        child.wait_with_output().unwrap()
    }

    fn state(&self) -> PathBuf {
        self.home.join(".local/state/saarthi")
    }

    fn identity(&self) -> Option<Identity> {
        Identity::load(&self.state().join(FILE)).unwrap()
    }

    fn owner(&self) -> saarthi_client::Hub {
        saarthi_client::Hub::at(&self.addr, "t-client").unwrap()
    }

    async fn credentials(&self, name: &str) -> Vec<Credential> {
        let all = self.owner().ask(CredentialsRequest {}, |c, r| async move { c.admin().credentials(r).await }).await;
        all.unwrap().credentials.into_iter().filter(|c| c.name == name && c.revoked_ms == 0).collect()
    }
}

fn said(out: &Output) -> String {
    String::from_utf8_lossy(&[&out.stdout[..], &out.stderr[..]].concat()).into_owned()
}

fn fails(out: Output, with: &str) {
    assert!(!out.status.success() && said(&out).contains(with), "{with}: {}", said(&out));
}

fn code(link: &str) -> String {
    link.split('&').find_map(|p| p.strip_prefix("code=")).unwrap().to_string()
}

/// A node that has the stand-in for claude, for a machine that has joined or will.
async fn waiting_node(home: &Path, state: &Path) -> saarthi_node::node::Node {
    std::fs::create_dir_all(state).unwrap();
    common::write_fake(&state.join("fake"), &home.join("log"), &state.join("claude"));
    use saarthi_node::node::{Machine, Node, Options, Tuning};
    let opts = Options {
        claude: state.join("fake").to_string_lossy().into_owned(),
        spawn_roots: vec![home.join("work")],
        tuning: Tuning { shell: "/bin/sh".into(), transcript_poll: Duration::from_millis(20), ..Default::default() },
        machine: Some(Machine {
            identity: Some(state.join(FILE)),
            claude_dir: state.join("claude"),
            // A home may have two.
            wrapper_socket: state.join("w.sock"),
            ..Machine::of(home)
        }),
        ..Options::new("the-host", state.to_path_buf())
    };
    Node::start(opts).await.unwrap()
}

#[tokio::test(flavor = "multi_thread")]
async fn a_machine_joins_and_its_node_and_command_line_are_in_without_a_restart() {
    let rig = Rig::start();
    let node = waiting_node(&rig.home, &rig.state()).await;
    fails(rig.run(&["ls"]), "has joined no hub: `saarthi join`");

    let link = rig.invite(&["machine", "box"]);
    assert!(link.starts_with("saarthi://join?v=2&") && !link.contains('\n'), "{link}");
    // The link is good after each of these.
    fails(rig.run(&["join", &link]), "as an argument");
    fails(rig.join(&link, &[]), "--yes");
    fails(rig.join("saarthi://pair?v=1", &["--yes"]), "no invite's link");
    assert!(rig.identity().is_none());

    let out = rig.join(&link, &["--yes"]);
    assert!(out.status.success(), "{}", said(&out));
    let own = rig.identity().unwrap();
    assert_eq!((own.name.as_str(), own.person.as_str(), &own.hub), ("box", "owner", &rig.addr));
    let secrets = [own.node.clone().unwrap(), own.client.clone().unwrap(), code(&link)];
    assert!(said(&out).contains("box") && !secrets.iter().any(|s| said(&out).contains(s)), "{}", said(&out));
    let file = rig.state().join(FILE);
    assert_eq!(std::fs::metadata(&file).unwrap().permissions().mode() & 0o777, 0o600);
    assert!(!rig.state().join(JOINING).exists());
    assert_eq!(common::linked(&rig.owner()).await.name, "box");

    // The command line there is its person's, and invites nobody.
    let ls = rig.run(&["ls", "nodes"]);
    assert!(ls.status.success() && said(&ls).contains("box"), "{}", said(&ls));
    fails(rig.run(&["invite", "client"]), "saarthi-hub invite");
    // Nor does it trust a folder, as an agent there could.
    fails(rig.run(&["trust", "box", "/tmp"]), "trust it on your phone, or in claude itself");
    assert!(said(&out).contains("Its node is linked"), "{}", said(&out));
    let spent = rig.join(&link, &["--yes"]);
    fails(spent, "used, or is over");
    // It does not become another machine by a second link.
    let other = rig.invite(&["machine", "other"]);
    fails(rig.join(&other, &["--yes"]), "box of owner's");

    // A new identity, as a secrets manager puts it there: the node goes by it at once, and the old one ends.
    let new = rig.invite(&["machine", "box", "--replace", "--identity"]);
    assert!(rig.credentials("box").await.iter().any(|c| c.waits));
    write_private(&file, &new).unwrap();
    let now = rig.identity().unwrap();
    assert!(now.node != own.node && now.name == "box" && now.hub == rig.addr);
    let mut tries = 0;
    while rig.credentials("box").await.iter().any(|c| c.kind == "node" && c.waits) {
        tries += 1;
        assert!(tries < 600, "the node did not take its new identity");
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    assert!(rig.run(&["ls"]).status.success());
    let left = rig.credentials("box").await;
    assert_eq!(left.len(), 2, "{left:?}");
    let nodes = rig.owner().nodes().await.unwrap();
    assert_eq!(nodes.len(), 1, "the same machine: {nodes:?}");
    node.stop().await;
    rig.hub.unwrap().stop();
}

#[tokio::test(flavor = "multi_thread")]
async fn a_command_line_joins_alone_and_what_it_was_configured_with_goes_first() {
    let rig = Rig::start();
    let link = rig.invite(&["client", "--for", "1h"]);
    let out = rig.join(&link, &["--yes", "--name", "pad"]);
    assert!(out.status.success(), "{}", said(&out));
    let own = rig.identity().unwrap();
    assert!(own.node.is_none() && own.client.is_some() && own.name == "pad");
    assert!(rig.run(&["ls"]).status.success());
    // A token file that is named, there or in ctl.toml, is what counts, as before.
    std::fs::write(rig.home.join("bad"), "t-nobody\n").unwrap();
    let bad = rig.home.join("bad");
    let direct = ["--direct", "--hub", &rig.addr, "--token-file", bad.to_str().unwrap()];
    assert!(!rig.run(&[&["ls"][..], &direct].concat()).status.success());
    std::fs::create_dir_all(rig.home.join(".config/saarthi")).unwrap();
    let ctl = format!("direct = true\nhub = \"{}\"\ntoken_file = \"{}\"\n", rig.addr, bad.display());
    std::fs::write(rig.home.join(".config/saarthi/ctl.toml"), ctl).unwrap();
    assert!(!rig.run(&["ls"]).status.success());
    rig.hub.unwrap().stop();
}

/// An app's token is made and printed for it, or it takes its link itself: no machine joins by that.
#[tokio::test(flavor = "multi_thread")]
async fn an_app_is_invited_with_its_grant() {
    let rig = Rig::start();
    let state = rig.state();
    assert!(rig.join(&rig.invite(&["machine", "box"]), &["--yes"]).status.success());
    let node = waiting_node(&rig.home, &state).await;
    while !rig.owner().nodes().await.unwrap().iter().any(|n| n.connected) {
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    let token = rig.invite(&["app", "notes", "--nodes", "box", "--profiles", "host", "--credential"]);
    assert!(token.starts_with("sa_"));
    let app = saarthi_client::Hub::at(&rig.addr, saarthi_client::Token::Text(token.trim().into())).unwrap();
    assert!(app.hello().await.unwrap().you.unwrap().launcher.starts_with("app:notes."));
    assert_eq!(app.nodes().await.unwrap().len(), 1);
    let link = rig.invite(&["app", "other", "--nodes", "box"]);
    fails(rig.join(&link, &["--yes"]), "is an app's");
    fails(rig.run(&["invite", "app", "more"]), "--nodes");
    node.stop().await;
}

/// The hub had taken the invite, and its answer never came: the same link brings the same machine in.
#[tokio::test(flavor = "multi_thread")]
async fn a_lost_answer_locks_nobody_out() {
    let rig = Rig::start();
    let hash = |s: &str| Sha256::digest(s.as_bytes()).iter().map(|b| format!("{b:02x}")).collect::<String>();
    for (args, name) in [(vec!["machine", "box"], ""), (vec!["client"], "pad")] {
        let link = rig.invite(&args);
        let (node, client) = (secret("sn_"), secret("sc_"));
        let joining = format!("code = \"{}\"\nnode = \"{node}\"\nclient = \"{client}\"\n", hash(&code(&link)));
        std::fs::create_dir_all(rig.state()).unwrap();
        std::fs::write(rig.state().join(JOINING), joining).unwrap();
        let machine = args[0] == "machine";
        let r = RedeemRequest {
            code: code(&link),
            name: name.into(),
            client_hash: hash(&client),
            node_hash: if machine { hash(&node) } else { String::new() },
        };
        HubClient::connect(rig.addr.clone()).await.unwrap().redeem(r).await.unwrap();

        if !machine {
            // Its time is over too: the hub answers for the invite no more, and knows the secret.
            let db = sqlx::SqlitePool::connect(&format!("sqlite:{}", rig.home.join("hub.db").display())).await.unwrap();
            sqlx::query("UPDATE invites SET expires_ms = 1").execute(&db).await.unwrap();
        }
        let out = rig.join(&link, &["--yes"]);
        assert!(out.status.success(), "{args:?}: {}", said(&out));
        let own = rig.identity().unwrap();
        assert_eq!(own.name, if machine { "box" } else { "pad" });
        assert!(own.client == Some(client) && own.node == machine.then_some(node));
        assert!(rig.run(&["ls"]).status.success());
        std::fs::remove_file(rig.state().join(FILE)).unwrap();
    }
    rig.hub.unwrap().stop();
}

/// An app with nothing but `connect()`, as a process of its own: it prints who it is.
#[tokio::test]
#[ignore = "run by the test below, as a process of its own"]
async fn an_app_that_connects() {
    match saarthi_client::connect().await {
        Ok(hub) => println!("it is {}", hub.hello().await.unwrap().you.unwrap().launcher),
        Err(e) => println!("it is nobody: {e:?}"),
    }
}

/// With nothing configured `saarthi` goes by the machine's node: as the machine's client, for all but what is an admin's,
/// and never in place of a token or a socket that was given.
#[tokio::test(flavor = "multi_thread")]
async fn a_machine_with_a_node_needs_no_configuration() {
    let mut rig = Rig::start();
    let hub = rig.hub.take().unwrap();
    let node = waiting_node(&rig.home, &rig.state()).await;
    assert!(rig.join(&rig.invite(&["machine", "box"]), &["--yes"]).status.success());
    // Another node on the same machine, with a state directory of its own.
    let attic = rig.home.join("attic");
    std::fs::create_dir(&attic).unwrap();
    let new = rig.invite(&["machine", "attic", "--identity"]);
    write_private(&attic.join(FILE), &new).unwrap();
    let other = waiting_node(&rig.home, &attic).await;
    let at_attic = saarthi_node::own_socket::path(&attic);

    let who = |vars: &[(&str, &Path)], args: &[&str]| {
        let mut c = rig.saarthi();
        c.envs(vars.iter().copied());
        let out = c.args(["whoami", "--json"]).args(args).output().unwrap();
        let v: serde_json::Value =
            serde_json::from_slice(&out.stdout).unwrap_or_else(|e| panic!("{e}: {}", said(&out)));
        match v["error"]["kind"].as_str() {
            Some(kind) => format!("fails: {kind}"),
            None => format!("{} by {}", v["launcher"].as_str().unwrap(), v["way"].as_str().unwrap()),
        }
    };
    assert_eq!(who(&[], &[]), "client:box by machine");
    let mut tries = 0;
    while who(&[("SAARTHI_SOCKET", &at_attic)], &[]) != "client:attic by machine" {
        tries += 1;
        assert!(tries < 100, "{}", who(&[("SAARTHI_SOCKET", &at_attic)], &[]));
        tokio::time::sleep(Duration::from_millis(200)).await;
    }
    // A session's own socket that is gone, a token that is not good, one that is not there: none is made up for.
    let (gone, bad, token) = (rig.home.join("gone.sock"), rig.home.join("bad"), rig.home.join("token"));
    std::fs::write(&bad, "t-nobody\n").unwrap();
    assert_eq!(who(&[("SAARTHI_SOCKET", &gone)], &[]), "fails: unreached");
    let direct = ["--direct", "--hub", &rig.addr];
    assert_eq!(who(&[("SAARTHI_TOKEN_FILE", &bad)], &direct), "fails: unauthenticated");
    assert_eq!(who(&[("SAARTHI_TOKEN_FILE", &gone)], &direct), "fails: unauthenticated");
    assert_eq!(who(&[("SAARTHI_TOKEN_FILE", &token)], &direct), "client:test-client by network");
    // The library is as strict.
    let app = |vars: &[(&str, &str)]| {
        let mut c = Command::new(std::env::current_exe().unwrap());
        for name in ["SAARTHI_HUB", "SAARTHI_TOKEN_FILE", "SAARTHI_SOCKET"] {
            c.env_remove(name);
        }
        c.args(["an_app_that_connects", "--exact", "--ignored", "--nocapture"]).env("HOME", &rig.home);
        let out = said(&c.envs(vars.iter().copied()).output().unwrap());
        out.split_once("it is ").unwrap_or_else(|| panic!("{out}")).1.lines().next().unwrap().to_string()
    };
    let (token, bad, gone) = (token.to_str().unwrap(), bad.to_str().unwrap(), gone.to_str().unwrap());
    assert_eq!(app(&[]), "client:box");
    assert_eq!(app(&[("SAARTHI_TOKEN_FILE", token)]), "client:test-client");
    assert_eq!(app(&[("SAARTHI_HUB", &rig.addr), ("SAARTHI_TOKEN_FILE", token)]), "client:test-client");
    for vars in [
        &[("SAARTHI_TOKEN_FILE", bad)][..],
        &[("SAARTHI_TOKEN_FILE", gone)],
        &[("SAARTHI_TOKEN_FILE", "")],
        &[("SAARTHI_SOCKET", gone)],
        &[("SAARTHI_SOCKET", "")],
        &[("SAARTHI_HUB", &rig.addr)],
        &[("SAARTHI_HUB", ""), ("SAARTHI_TOKEN_FILE", token)],
    ] {
        assert!(app(vars).starts_with("nobody"), "{vars:?}: {}", app(vars));
    }
    // As on a machine whose `ctl.toml` names its token.
    let ctl = rig.home.join(".config/saarthi/ctl.toml");
    std::fs::create_dir_all(ctl.parent().unwrap()).unwrap();
    std::fs::write(&ctl, format!("direct = true\nhub = \"{}\"\ntoken_file = \"~/token\"\n", rig.addr)).unwrap();
    assert_eq!(who(&[], &[]), "client:test-client by network");
    std::fs::write(&ctl, "theme = \"soot\"\n").unwrap();
    assert_eq!(who(&[], &[]), "client:box by machine");

    // A session from its start to its reply, both ways of the command line, and a stream.
    let work = rig.home.join("work/app").to_string_lossy().into_owned();
    let out = rig.run(&["start", "box", &work, "hello", "--account", "work", "--wait"]);
    assert!(out.status.success() && said(&out).contains("did: hello"), "{}", said(&out));
    let out = rig.run(&["ctl", "sessions"]);
    assert!(out.status.success() && said(&out).contains("client:box"), "{}", said(&out));
    use saarthi_client::{Failure, Hub, Token, over_socket};
    let socket = saarthi_node::own_socket::path(&rig.state());
    let own = Hub::over(over_socket(&socket), Token::None);
    let mut watch = own.watch(saarthi_client::mine());
    let first = tokio::time::timeout(Duration::from_secs(10), watch.next()).await.expect("a stream");
    assert!(matches!(first, Some(Ok(_))), "{first:?}");

    // Whoever brings a credential is that one, also with one that is empty.
    let by = async |token: &str| Hub::over(over_socket(&socket), token).hello().await;
    assert_eq!(by("t-client").await.unwrap().you.unwrap().launcher, "client:test-client");
    for bad in ["t-nobody", ""] {
        assert!(matches!(by(bad).await, Err(Failure::Unauthenticated { .. })), "{bad:?}");
    }
    // An admin's credential does no admin work there either, and gets no invite.
    for hub in [own.clone(), Hub::over(over_socket(&socket), "t-client")] {
        let no = hub.ask(CredentialsRequest {}, |c, r| async move { c.admin().credentials(r).await }).await;
        assert!(matches!(&no, Err(Failure::Refused { action, .. }) if action == "Admin.Credentials"), "{no:?}");
        let ask = saarthi_client::v2::InvitedRequest { code: "si_x".into() };
        let no = hub.ask(ask, |c, r| async move { c.hub().invited(r).await }).await;
        assert!(matches!(no, Err(Failure::Refused { .. })), "{no:?}");
    }

    // The hub away: the node answers, for this machine alone, and says so.
    hub.stop();
    let mut tries = 0;
    while !said(&rig.run(&["whoami"])).contains("client:box, for owner\nhub away: this machine only") {
        tries += 1;
        assert!(tries < 100, "{}", said(&rig.run(&["whoami"])));
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    let ls = rig.run(&["ls"]);
    assert!(ls.status.success() && said(&ls).contains("hub away") && said(&ls).contains("hello"), "{}", said(&ls));
    assert!(!String::from_utf8_lossy(&ls.stdout).contains("hub away"), "it is no line of the list");
    let no = rig.run(&["accounts", "--json"]);
    let v: serde_json::Value = serde_json::from_slice(&no.stdout).unwrap();
    assert_eq!(
        (v["error"]["kind"].as_str(), v["error"]["message"].as_str().unwrap().contains("accounts are its own")),
        (Some("away"), true)
    );
    node.stop().await;
    other.stop().await;
}

/// Whoever is onboarded can be invited, and whoever is offboarded no more. Without a word more than their name nobody is.
#[tokio::test(flavor = "multi_thread")]
async fn a_person_is_onboarded_and_offboarded_from_the_command_line() {
    let rig = Rig::start();
    std::fs::write(rig.home.join("owners"), "t-client\n").unwrap();
    let owners = rig.home.join("owners");
    let admin = |args: &[&str]| {
        let to = ["ctl", "--direct", "--hub", &rig.addr, "--token-file", owners.to_str().unwrap(), "admin"];
        rig.run(&[&to[..], args].concat())
    };
    assert!(said(&admin(&["onboard", "ana"])).contains("ana is a member here now"));
    rig.invite(&["client", "--person", "ana", "--name", "anas"]);
    fails(admin(&["offboard", "ana"]), "--yes");
    let out = admin(&["offboard", "ana", "--yes"]);
    assert!(out.status.success(), "{}", said(&out));
    let ask = InviteRequest {
        kind: Some(invite_request::Kind::Client(invite_request::Device { person: "ana".into(), ..Default::default() })),
        address: rig.addr.clone(),
        ..Default::default()
    };
    let e = rig.owner().ask(ask, |c, r| async move { c.admin().invite(r).await }).await.map(drop).unwrap_err();
    assert!(e.to_string().contains("ana"), "{e}");
    rig.hub.unwrap().stop();
}
