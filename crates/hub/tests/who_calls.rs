//! Who calls is found once, before every call (ADR-0110): each call of both control services, and each of the admin page
//! that is made for somebody, is refused by the layer when nobody it knows makes it, whatever is done behind that.

mod common;

use std::path::Path;

use common::HubProc;
use saarthi_hub::{admin, node_service::Hub};
use tonic::Code;
use tonic::codegen::http;

/// Every call that the definitions have, `/saarthi.control.v2.Sessions/Start`.
fn calls() -> Vec<String> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../proto/proto/saarthi/control");
    let mut out = Vec::new();
    for version in ["v1", "v2"] {
        for file in std::fs::read_dir(root.join(version)).unwrap() {
            let mut service = String::new();
            for line in std::fs::read_to_string(file.unwrap().path()).unwrap().lines() {
                let mut words = line.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty());
                match (words.next(), words.next()) {
                    (Some("service"), Some(name)) => service = name.into(),
                    (Some("rpc"), Some(name)) => out.push(format!("/saarthi.control.{version}.{service}/{name}")),
                    _ => {}
                }
            }
        }
    }
    out
}

/// Calls with an empty message, and says how it was answered.
async fn called(addr: &str, path: &str, token: Option<&str>) -> (Code, String) {
    let channel = tonic::transport::Endpoint::from_shared(format!("http://{addr}")).unwrap().connect().await.unwrap();
    let mut client = tonic::client::Grpc::new(channel);
    client.ready().await.unwrap();
    let mut request = tonic::Request::new(());
    if let Some(token) = token {
        request.metadata_mut().insert("authorization", format!("Bearer {token}").parse().unwrap());
    }
    let path = http::uri::PathAndQuery::try_from(path.to_string()).unwrap();
    // Of a stream too: its first word is the answer.
    let codec = tonic_prost::ProstCodec::<(), ()>::default();
    match client.server_streaming(request, path, codec).await {
        Ok(_) => (Code::Ok, String::new()),
        Err(e) => (e.code(), e.message().to_string()),
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn no_call_of_control_is_answered_before_it_is_known_who_makes_it() {
    let dir = tempfile::tempdir().unwrap();
    let (hub, addr) = HubProc::start(&dir.path().join("hub.db"), "127.0.0.1:0");
    let mut all = calls();
    assert!(all.len() > 80 && all.iter().any(|c| c == "/saarthi.control.v2.Quotas/Set"), "{all:?}");
    // One that nobody serves is refused all the same: it is the layer that says so.
    all.push("/saarthi.control.v2.Sessions/NoSuchCall".into());
    // But the two by which somebody joins whom it cannot know yet (ADR-0109), which know a code or nothing.
    let joins = ["/saarthi.control.v2.Hub/Invited", "/saarthi.control.v2.Hub/Redeem"];
    for path in joins {
        assert!(all.iter().any(|c| c == path));
        let said = called(&addr, path, None).await;
        assert_eq!(said, (Code::NotFound, "this invite was used, or is over: ask for another".into()), "{path}");
    }
    for path in all.iter().filter(|c| !joins.contains(&c.as_str())) {
        // A node's is no client's.
        for token in [None, Some("nobody's"), Some("t-node")] {
            let said = called(&addr, path, token).await;
            assert_eq!(said, (Code::Unauthenticated, "unknown client token".into()), "{path} {token:?}");
        }
    }
    let known = called(&addr, all.last().unwrap(), Some("t-client")).await;
    assert_eq!(known.0, Code::Unimplemented, "one that it knows comes through");
    hub.stop();
}

/// Those of the page's calls that somebody makes who is not signed in yet, or is no more.
const OPEN: [&str; 6] = [
    "/api/enrol/whom",
    "/api/enrol/start",
    "/api/enrol/finish",
    "/api/signin/start",
    "/api/signin/finish",
    "/api/signout",
];

#[tokio::test(flavor = "multi_thread")]
async fn no_call_of_the_page_is_answered_before_it_is_known_who_is_signed_in() {
    let dir = tempfile::tempdir().unwrap();
    let hub = Hub::build(common::config(&dir.path().join("hub.db"))).await.unwrap();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let origin = format!("http://localhost:{}", listener.local_addr().unwrap().port());
    let page = admin::Admin::new(hub, &admin::origin(&origin).unwrap()).unwrap();
    tokio::spawn(admin::serve(listener, page, None));

    let source = include_str!("../src/admin/mod.rs");
    let routes = source.split(".route(").skip(1).filter_map(|r| {
        let path = r.split('"').nth(1).filter(|p| p.starts_with("/api/"))?;
        let how = r.split(".route(").next()?.lines().next()?;
        let of = |name: &str| how.contains(&format!("{name}("));
        let methods = [("GET", "get"), ("POST", "post"), ("PUT", "put"), ("DELETE", "delete")];
        Some((path, methods.into_iter().filter(|(_, m)| of(m)).map(|(m, _)| m).collect::<Vec<_>>()))
    });
    let (http, mut seen) = (reqwest::Client::new(), 0);
    for (path, methods) in routes {
        assert!(!methods.is_empty(), "{path}");
        for method in methods {
            let url = format!("{origin}{}", path.replace(['{', '}'], ""));
            let call = http.request(method.parse().unwrap(), url).header("origin", &origin);
            let status = call.header("cookie", "saarthi_admin=nobodys").send().await.unwrap().status();
            assert_eq!(status == 401, !OPEN.contains(&path), "{method} {path}: {status}");
            seen += 1;
        }
    }
    assert!(seen > 25, "{seen}");
}
