//! A turn that was refused at a quota goes on (ADR-0111), under a real hub and node: what stands in the way is moved
//! first, and the prompt goes once.

use std::path::{Path, PathBuf};
use std::time::Duration;

use saarthi_core::{Hub, QuotaInfo, RefusedTurn, SessionInfo};
use saarthi_node::node::{self, Machine, Node, Options};
use saarthi_proto::control::v2::{self, quota};

/// A stand-in for claude that notes what it was asked.
const CLAUDE: &str = r##"#!/bin/sh
while IFS= read -r line; do
  case "$line" in *'"type":"user"'*) ;; *) continue ;; esac
  printf '%s\n' "$line" | sed 's/.*"content":"\([^"]*\)".*/\1/' >> asked
  echo '{"type":"result","subtype":"success"}'
done
"##;

fn options(home: &Path, hub: &str) -> Options {
    let claude = home.join("claude");
    std::fs::write(&claude, CLAUDE).unwrap();
    std::fs::set_permissions(&claude, std::os::unix::fs::PermissionsExt::from_mode(0o755)).unwrap();
    let mut o = Options::new("box", home.join("st"));
    o.hub = Some(node::Hub::direct(hub, "t-box".to_string()));
    o.claude = claude.to_string_lossy().into_owned();
    o.spawn_roots = vec![home.join("work")];
    o.shell = "/bin/sh".into();
    o.transcript_poll = Duration::from_millis(20);
    o.machine = Some(Machine {
        home: home.into(),
        claude_dir: home.join(".claude"),
        claude_json: home.join(".claude.json"),
        registry_every: Duration::from_secs(60),
        wrapper_socket: home.join("w.sock"),
        terminal: false,
        shells_socket: home.join("shells.sock"),
        usage: None,
    });
    o
}

struct Rig {
    hub: std::sync::Arc<Hub>,
    work: PathBuf,
    session: String,
    quota: String,
    _node: Node,
}

impl Rig {
    async fn start(home: &Path) -> Self {
        let work = home.join("work/app");
        std::fs::create_dir_all(&work).unwrap();
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = format!("http://{}", listener.local_addr().unwrap());
        let tokens = |text| saarthi_hub::tokens::Tokens::parse(text).unwrap();
        let mut cfg =
            saarthi_hub::config::Config::new(home.join("hub.db"), tokens("box t-box\n"), tokens("me t-client\n"));
        cfg.accounts = saarthi_hub::accounts::Accounts::parse("work t-work\nfamily t-family\n").unwrap();
        tokio::spawn(saarthi_hub::serve(listener, saarthi_hub::node_service::Hub::build(cfg).await.unwrap()));
        let node = Node::start(options(home, &addr)).await.unwrap();
        let hub = Hub::connect(addr, "t-client".into()).await.unwrap();
        let at = loop {
            match hub.nodes().await.unwrap().into_iter().find(|n| n.connected) {
                Some(n) => break n.id,
                None => tokio::time::sleep(Duration::from_millis(20)).await,
            }
        };
        let cwd = work.to_string_lossy().into_owned();
        let none = String::new;
        let labels = [("project".to_string(), "demo".to_string())].into();
        let work_ = Some("work".to_string());
        let session =
            hub.spawn(at, cwd, "first".into(), none(), false, none(), none(), work_, labels, none()).await.unwrap();
        let q = v2::Quota {
            account: "work".into(),
            whom: Some(quota::Whom::Label(quota::OfLabel { key: "project".into(), value: Some("demo".into()) })),
            period: quota::Period::Month.into(),
            most: 1000.0,
            ..Default::default()
        };
        let set = v2::SetQuotaRequest { quota: Some(q) };
        let quota = hub.client().ask(set, |c, r| async move { c.quotas().set(r).await }).await.unwrap().id;
        let rig = Self { hub, work, session, quota, _node: node };
        rig.was_asked(&["first"]).await;
        rig
    }

    /// Waits till claude was asked that, and a moment for what is too much.
    async fn was_asked(&self, all: &[&str]) {
        let read = || std::fs::read_to_string(self.work.join("asked")).unwrap_or_default();
        let is = all.iter().map(|l| format!("{l}\n")).collect::<String>();
        for _ in 0..500 {
            if read().len() >= is.len() {
                break;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        tokio::time::sleep(Duration::from_millis(200)).await;
        assert_eq!(read(), is);
    }

    fn turn(&self, ended_ms: i64) -> RefusedTurn {
        RefusedTurn { quota: self.quota.clone(), account: "work".into(), ended_ms }
    }

    async fn quota(&self) -> QuotaInfo {
        self.hub.quotas().await.unwrap().pop().unwrap()
    }

    async fn session(&self) -> SessionInfo {
        self.hub.sessions().await.unwrap().pop().unwrap()
    }

    async fn policy(&self, text: &str) {
        let set = v2::SetPolicyRequest { id: "no".into(), text: text.into() };
        self.hub.client().ask(set, |c, r| async move { c.admin().set_policy(r).await }).await.unwrap();
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_refused_prompt_goes_again_once_and_only_when_what_was_asked_for_first_is_done() {
    let dir = tempfile::tempdir().unwrap();
    let rig = Rig::start(dir.path()).await;
    let again = async |at: RefusedTurn, most: Option<f64>, account: Option<&str>| {
        rig.hub.send_again(rig.session.clone(), at, "go on".into(), most, account.map(String::from)).await
    };

    // Who may not raise it sends nothing with that, and an account that is not there takes nothing.
    rig.policy(r#"forbid (principal, action == Saarthi::Action::"ManageQuotas", resource);"#).await;
    assert!(!rig.quota().await.can_set);
    again(rig.turn(1), Some(2000.0), None).await.unwrap_err();
    again(rig.turn(1), None, Some("nobodys")).await.unwrap_err();
    rig.was_asked(&["first"]).await;
    assert_eq!((rig.quota().await.most, rig.session().await.claude_token.as_str()), (1000.0, "work"));

    // Raised, it goes; asked for again, as by a second touch or after an answer that was lost, it is the same one.
    rig.policy("").await;
    for _ in 0..3 {
        again(rig.turn(1), Some(2000.0), None).await.unwrap();
    }
    let (one, other) = tokio::join!(again(rig.turn(1), Some(2000.0), None), again(rig.turn(1), Some(2000.0), None));
    assert!(one.is_ok() && other.is_ok());
    assert_eq!(rig.quota().await.most, 2000.0);
    rig.was_asked(&["first", "go on"]).await;

    // Refused once more, that is another turn. Somebody raised it further meanwhile: it is not lowered.
    rig.hub.raise_quota(rig.quota.clone(), 5000.0).await.unwrap();
    again(rig.turn(2), Some(3000.0), None).await.unwrap();
    assert_eq!(rig.quota().await.most, 5000.0);
    // And of a quota that is gone nothing stands in the way.
    let gone = RefusedTurn { quota: "q_gone".into(), ..rig.turn(3) };
    again(gone, Some(3000.0), None).await.unwrap();
    rig.was_asked(&["first", "go on", "go on", "go on"]).await;

    // Under another account.
    again(rig.turn(4), None, Some("family")).await.unwrap();
    rig.was_asked(&["first", "go on", "go on", "go on", "go on"]).await;
    assert_eq!(rig.session().await.claude_token, "family");
}
