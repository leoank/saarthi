//! An app joins a hub by an invite's link (ADR-0109), against a real hub.

use std::path::Path;

use saarthi_client::v2::admin_client::AdminClient;
use saarthi_client::v2::{InviteRequest, WithdrawRequest, invite_request};
use saarthi_core::join::{device_secret, join_hub, join_link, look_at_invite};
use saarthi_core::{Hub, JoinError, JoinLink};

struct Rig {
    addr: String,
    hub: tokio::task::JoinHandle<()>,
}

impl Rig {
    async fn start(home: &Path) -> Self {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = format!("http://{}", listener.local_addr().unwrap());
        let tokens = |text| saarthi_hub::tokens::Tokens::parse(text).unwrap();
        let mut cfg = saarthi_hub::config::Config::new(home.join("hub.db"), tokens(""), tokens("me t-client\n"));
        cfg.invites = saarthi_hub::invites::Invites::new("home".into(), Some(addr.clone()), None);
        let hub = saarthi_hub::node_service::Hub::build(cfg).await.unwrap();
        Self { addr, hub: tokio::spawn(async move { saarthi_hub::serve(listener, hub).await.unwrap() }) }
    }

    /// Asks as the owner's client.
    async fn admin<T>(&self, r: T) -> (AdminClient<tonic::transport::Channel>, tonic::Request<T>) {
        let mut r = tonic::Request::new(r);
        r.metadata_mut().insert("authorization", "Bearer t-client".parse().unwrap());
        (AdminClient::connect(self.addr.clone()).await.unwrap(), r)
    }

    /// An invite for a device that says its own name, and its id.
    async fn invite(&self) -> (JoinLink, String) {
        let kind = invite_request::Device { person: "owner".into(), device: "phone".into(), ..Default::default() };
        let r = InviteRequest { kind: Some(invite_request::Kind::Client(kind)), ..Default::default() };
        let (mut admin, r) = self.admin(r).await;
        let made = admin.invite(r).await.unwrap().into_inner();
        (join_link(&made.link).unwrap(), made.id)
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn an_app_joins_once_by_a_secret_of_its_own_however_often_it_asks() {
    let home = tempfile::tempdir().unwrap();
    let rig = Rig::start(home.path()).await;
    let (link, _) = rig.invite().await;

    // To look spends nothing, and says whose it is and that the device is to say its name.
    let info = look_at_invite(link.clone(), None).await.unwrap();
    assert_eq!(look_at_invite(link.clone(), None).await.unwrap(), info);
    assert!(!info.person.is_empty() && info.name.is_empty() && info.expires_ms > 0, "{info:?}");

    let secret = device_secret();
    let joins = |name: &str, secret: &str| join_hub(link.clone(), None, name.into(), secret.into());
    let joined = joins("pixel-9", &secret).await.unwrap();
    assert_eq!((joined.name.as_str(), &joined.person), ("pixel-9", &info.person));
    // Its answer was lost, for all it knows.
    assert_eq!(joins("pixel-9", &secret).await.unwrap(), joined);
    // Used, and nobody else is told more than that.
    assert!(matches!(joins("other", &device_secret()).await, Err(JoinError::Over { .. })));
    assert!(matches!(look_at_invite(link, None).await, Err(JoinError::Over { .. })));

    // The secret opens the hub as any app's token does.
    let hub = Hub::connect(rig.addr.clone(), secret).await.unwrap();
    assert!(hub.nodes().await.unwrap().is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn a_name_that_is_held_a_withdrawn_invite_and_a_hub_that_is_away_are_told_apart() {
    let home = tempfile::tempdir().unwrap();
    let rig = Rig::start(home.path()).await;
    let (link, _) = rig.invite().await;
    join_hub(link, None, "pixel-9".into(), device_secret()).await.unwrap();

    let (link, id) = rig.invite().await;
    let held = join_hub(link.clone(), None, "pixel-9".into(), device_secret()).await.unwrap_err();
    assert!(matches!(&held, JoinError::Refused { reason } if reason.contains("pixel-9")), "{held:?}");
    // The invite is as good as it was, until it is withdrawn.
    look_at_invite(link.clone(), None).await.unwrap();
    let (mut admin, r) = rig.admin(WithdrawRequest { id }).await;
    admin.withdraw(r).await.unwrap();
    assert!(matches!(look_at_invite(link.clone(), None).await, Err(JoinError::Over { .. })));

    drop(admin);
    rig.hub.abort();
    let _ = rig.hub.await;
    let away = join_hub(link, None, "pixel-9".into(), device_secret()).await.unwrap_err();
    assert!(matches!(away, JoinError::Away { .. } | JoinError::NoAnswer { .. }), "{away:?}");
}
