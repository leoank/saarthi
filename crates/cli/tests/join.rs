//! `saarthi invite` and `saarthi join` against a real hub, and a real node that waits for who its machine is.

#[path = "../../hub/tests/common/mod.rs"]
mod common;

use std::io::Write;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::time::Duration;

use common::HubProc;
use saarthi_client::v2::{Credential, CredentialsRequest, RedeemRequest, hub_client::HubClient};
use saarthi_node::identity::{FILE, Identity, JOINING, secret, write_private};
use sha2::{Digest, Sha256};

/// A hub, whose owner has a client in its token file, and somebody's home on another machine.
struct Rig {
    hub: HubProc,
    addr: String,
    home: PathBuf,
    _tmp: tempfile::TempDir,
}

impl Rig {
    fn start() -> Self {
        let (_tmp, home) = common::folder();
        std::fs::write(home.join("token"), "t-client\n").unwrap();
        let (hub, addr) = HubProc::start_as(common::config(&home.join("hub.db")), "127.0.0.1:0", None);
        Self { hub, addr: format!("http://{addr}"), home, _tmp }
    }

    /// `saarthi` in that home, with nothing in its environment that names a hub.
    fn saarthi(&self) -> Command {
        let mut c = Command::new(env!("CARGO_BIN_EXE_saarthi"));
        for name in ["XDG_CONFIG_HOME", "SAARTHI_HUB", "SAARTHI_TOKEN_FILE", "SAARTHI_DIRECT", "SAARTHI_IDENTITY_FILE"]
        {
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

async fn waiting_node(state: &Path) -> saarthi_node::node::Node {
    use saarthi_node::node::{Node, Options};
    let opts = Options {
        identity: Some(state.join(FILE)),
        user_claude: state.join("nobody's"),
        ..Options::new("the-host", state.to_path_buf())
    };
    Node::start(opts).await.unwrap()
}

#[tokio::test(flavor = "multi_thread")]
async fn a_machine_joins_and_its_node_and_command_line_are_in_without_a_restart() {
    let rig = Rig::start();
    let node = waiting_node(&rig.state()).await;
    fails(rig.run(&["ls"]), "ctl.toml");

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
    rig.hub.stop();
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
    rig.hub.stop();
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
    rig.hub.stop();
}
