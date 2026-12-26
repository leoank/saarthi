//! Joining a hub by an invite with a tailnet's key: the phone leaves that tailnet again, in the middle of joining it too, and
//! nothing of its identity stays (ADR-0109).

use std::path::Path;
use std::time::{Duration, Instant};

use saarthi_client::v2::{InviteRequest, invite_request};
use saarthi_core::join::{device_secret, join_hub, join_link, look_at_invite};
use saarthi_core::tailnet::leave_tailnet;
use saarthi_core::{JoinError, TailnetLogin};

fn login(home: &Path, name: &str, key: &str) -> TailnetLogin {
    let dir = home.join(name).to_str().unwrap().to_string();
    TailnetLogin { dir, hostname: format!("saarthi-test-{name}"), authkey: Some(key.into()) }
}

/// Against a control server that takes the connection and says nothing.
#[tokio::test(flavor = "multi_thread")]
async fn a_tailnet_is_left_while_it_is_being_joined() {
    // Go reads the environment as the process starts.
    if std::env::var_os("SAARTHI_TEST_SILENT").is_none() {
        let silent = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let mut again = std::process::Command::new(std::env::current_exe().unwrap());
        again.args(["--exact", "a_tailnet_is_left_while_it_is_being_joined", "--nocapture"]);
        again.env("SAARTHI_TEST_SILENT", "1").env("TS_NO_LOGS_NO_SUPPORT", "true");
        again.env("TS_CONTROL_URL", format!("http://{}", silent.local_addr().unwrap()));
        assert!(again.status().unwrap().success());
        return;
    }
    let home = tempfile::tempdir().unwrap();
    let phone = login(home.path(), "phone", "tskey-none");
    let link = join_link("saarthi://join?v=2&hub=http%3A%2F%2Fhub%3A7700&kind=client&code=si_x").unwrap();
    let looks = tokio::spawn(look_at_invite(link, Some(phone.clone())));
    let state = Path::new(&phone.dir);
    while !state.join("tsnet.log").exists() {
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    tokio::time::sleep(Duration::from_secs(1)).await;
    // The app stops waiting, as its sheet is closed.
    looks.abort();
    let began = Instant::now();
    leave_tailnet(phone.dir.clone()).await;
    assert!(began.elapsed() < Duration::from_secs(20), "{:?}", began.elapsed());
    tokio::time::sleep(Duration::from_secs(2)).await;
    assert!(!state.exists());
}

/// On a tailnet: `spikes/20-tailnet-crate/with-headscale.sh <scratch directory> cargo test -p saarthi-core --test tailnet`.
#[tokio::test(flavor = "multi_thread")]
async fn an_invite_with_a_key_brings_the_phone_to_a_hub_on_its_tailnet() {
    let (Ok(file), None) = (std::env::var("SAARTHI_TAILNET_AUTHKEY_FILE"), std::env::var_os("SAARTHI_TEST_SILENT"))
    else {
        eprintln!("skipped: SAARTHI_TAILNET_AUTHKEY_FILE is not set");
        return;
    };
    let key = std::fs::read_to_string(&file).unwrap().trim().to_string();
    let home = tempfile::tempdir().unwrap();
    let net = saarthi_tailnet::Tailnet::start(saarthi_tailnet::Options {
        name: "home".into(),
        dir: home.path().join("hub"),
        hostname: "saarthi-test-hub".into(),
        authkey: Some(saarthi_tailnet::AuthKey::Value(key.clone())),
        ephemeral: true,
        give_up_after: None,
    })
    .await
    .unwrap();
    let tokens = |text| saarthi_hub::tokens::Tokens::parse(text).unwrap();
    let mut cfg = saarthi_hub::config::Config::new(home.path().join("hub.db"), tokens(""), tokens("me t-client\n"));
    cfg.invites = saarthi_hub::invites::Invites::new(
        "home".into(),
        Some("http://saarthi-test-hub:7700".into()),
        Some(file.into()),
    );
    let hub = saarthi_hub::node_service::Hub::build(cfg).await.unwrap();
    let here = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = format!("http://{}", here.local_addr().unwrap());
    tokio::spawn(saarthi_hub::serve(here, hub.clone()));
    tokio::spawn(async move { saarthi_hub::serve_tailnet(&net, 7700, hub).await });

    let kind = invite_request::Device { person: "owner".into(), name: "pixel-9".into(), device: "phone".into() };
    let kind = Some(invite_request::Kind::Client(kind));
    let mut r = tonic::Request::new(InviteRequest { kind, tailnet: true, ..Default::default() });
    r.metadata_mut().insert("authorization", "Bearer t-client".parse().unwrap());
    let mut admin = saarthi_client::v2::admin_client::AdminClient::connect(addr).await.unwrap();
    let link = join_link(&admin.invite(r).await.unwrap().into_inner().link).unwrap();
    assert_eq!(link.tailnet_key.as_ref(), Some(&key));

    // Its own network does not have the hub; the link's tailnet does.
    assert!(matches!(look_at_invite(link.clone(), None).await, Err(JoinError::Away { .. })));
    let phone = login(home.path(), "phone", &key);
    let info = look_at_invite(link.clone(), Some(phone.clone())).await.unwrap();
    assert_eq!(info.name, "pixel-9");
    // Not now: nothing stays, and the invite is as good as it was.
    leave_tailnet(phone.dir.clone()).await;
    tokio::time::sleep(Duration::from_secs(1)).await;
    assert!(!Path::new(&phone.dir).exists());
    look_at_invite(link.clone(), Some(phone.clone())).await.unwrap();
    let joined = join_hub(link, Some(phone), "pixel-9".into(), device_secret()).await.unwrap();
    assert_eq!(joined.name, "pixel-9");
}
