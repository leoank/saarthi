//! A device that is revoked, one of a person's who is offboarded, and an app whose credential is taken back hear nothing
//! more: no push goes to where they had them sent, a stream that they hold ends, and whoever is called the same later
//! begins with nothing of theirs (ADR-0110).

mod common;

use std::sync::{Arc, Mutex};
use std::time::Duration;

use saarthi_hub::tokens::hash;
use saarthi_node::identity::secret;
use saarthi_proto::control::v2::notifications_client::NotificationsClient;
use saarthi_proto::control::v2::*;
use tonic::transport::Channel;

fn with<T>(token: &str, body: T) -> tonic::Request<T> {
    let mut r = tonic::Request::new(body);
    r.metadata_mut().insert("authorization", format!("Bearer {token}").parse().unwrap());
    r
}

/// Somewhere that pushes are sent to, and the paths that got one.
async fn endpoints() -> (String, Arc<Mutex<Vec<String>>>) {
    let got: Arc<Mutex<Vec<String>>> = Default::default();
    let keep = got.clone();
    let app = axum::Router::new().fallback(move |uri: axum::http::Uri| {
        let keep = keep.clone();
        async move { keep.lock().unwrap().push(uri.path().to_string()) }
    });
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let at = format!("http://{}", listener.local_addr().unwrap());
    tokio::spawn(async move { axum::serve(listener, app).await });
    (at, got)
}

async fn joins(by: &saarthi_client::Hub, kind: invite_request::Kind) -> String {
    let token = secret(if matches!(kind, invite_request::Kind::App(_)) { "sa_" } else { "sc_" });
    let ask = InviteRequest { kind: Some(kind), address: "http://hub:7700".into(), ..Default::default() };
    let made = by.ask(ask, |c, r| async move { c.admin().invite(r).await }).await.unwrap();
    let code = made.link.split('&').find_map(|p| p.strip_prefix("code=")).unwrap().to_string();
    let r = RedeemRequest { code, client_hash: hash(&token), ..Default::default() };
    by.ask(r, |c, r| async move { c.hub().redeem(r).await }).await.unwrap();
    token
}

fn device(person: &str, name: &str) -> invite_request::Kind {
    let device = "phone".into();
    invite_request::Kind::Client(invite_request::Device { person: person.into(), name: name.into(), device })
}

async fn listens(
    n: &mut NotificationsClient<Channel>,
    token: &str,
    endpoint: String,
) -> tonic::Streaming<Notification> {
    n.register_push(with(token, RegisterPushRequest { endpoint, unregister: false })).await.unwrap();
    n.subscribe(with(token, SubscribeRequest {})).await.unwrap().into_inner()
}

async fn onboards(by: &saarthi_client::Hub, name: &str) {
    let r = OnboardRequest { name: name.into(), role: "admin".into() };
    by.ask(r, |c, r| async move { c.admin().onboard(r).await }).await.unwrap();
}

#[tokio::test(flavor = "multi_thread")]
async fn whoever_is_let_out_hears_nothing_more_and_leaves_nothing_to_the_next_of_the_name() {
    let (at, got) = endpoints().await;
    let fleet = common::Fleet::start().await;
    let owner = fleet.client();
    onboards(&owner, "mia").await;
    let node = common::linked(&owner).await.name;
    let grant =
        Grant { nodes: vec![node], profiles: vec!["host".into()], accounts: vec!["work".into()], ..Default::default() };
    let app = invite_request::NewApp { person: "owner".into(), name: "notes".into(), grant: Some(grant) };
    let mut n = NotificationsClient::connect(format!("http://{}", fleet.addr)).await.unwrap();
    let mut streams = Vec::new();
    for (name, kind) in [
        ("lost", device("owner", "lost")),
        ("mias", device("mia", "mias")),
        ("notes", invite_request::Kind::App(app)),
        ("kept", device("owner", "kept")),
    ] {
        let token = joins(&owner, kind).await;
        // Of an app the hub takes none on its own machine.
        let endpoint = if name == "notes" { "http://notes.invalid/up".into() } else { format!("{at}/{name}") };
        streams.push((name, listens(&mut n, &token, endpoint).await));
    }
    let all = owner.ask(CredentialsRequest {}, |c, r| async move { c.admin().credentials(r).await }).await.unwrap();
    for name in ["lost", "notes"] {
        let known = all.credentials.iter().find(|c| c.name.split('.').next() == Some(name)).unwrap();
        let r = RevokeCredentialRequest { id: known.id.clone(), ..Default::default() };
        owner.ask(r, |c, r| async move { c.admin().revoke_credential(r).await }).await.unwrap();
    }
    let r = OffboardRequest { name: "mia".into() };
    owner.ask(r, |c, r| async move { c.admin().offboard(r).await }).await.unwrap();
    // Nothing goes to an endpoint while its client holds a stream: the one that stays lets go itself.
    drop(streams.pop());
    for (name, stream) in &mut streams {
        let over = async { while let Ok(Some(_)) = stream.message().await {} };
        tokio::time::timeout(Duration::from_secs(5), over).await.unwrap_or_else(|_| panic!("{name} still hears"));
    }
    // Others of the same names, who have registered nothing.
    joins(&owner, device("owner", "lost")).await;
    onboards(&owner, "mia").await;
    joins(&owner, device("mia", "mias")).await;

    let s = fleet.starts("a plan of the owner's").await.unwrap();
    common::until(&s, |s| s.last_turn.is_some()).await;
    // They are gone through as they were registered, and this is the last.
    for _ in 0..200 {
        if got.lock().unwrap().iter().any(|p| p == "/kept") {
            break;
        }
        tokio::time::sleep(Duration::from_millis(25)).await;
    }
    let got: std::collections::BTreeSet<String> = got.lock().unwrap().iter().cloned().collect();
    assert_eq!(got.into_iter().collect::<Vec<_>>(), ["/kept"]);
    let db = saarthi_hub::db::Db::open(&fleet.dir.join("hub.db")).await.unwrap();
    assert_eq!(db.push_endpoints_by_client().await.unwrap(), [(format!("{at}/kept"), "kept".to_string())]);
    fleet.stop().await;
}
